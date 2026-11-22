//! Drawing the UI core's [`DrawQuad`] list and `.ogm` videos over Bevy's view:
//! the rendering half of `SNoolithGameUi` (Unreal's NoolithGameUi.cpp, on the
//! `unreal-last` branch).
//!
//! Each frame's quads (in X-Ray's `1024x768` UI space) are batched in the main
//! world by [`noolith_game::game_ui::build_quad_batches`], extracted to the
//! render world, and drawn in a single render pass over the active camera's
//! post-processed target (`Core2d` on the launcher's camera, `Core3d` over a
//! level), right before Bevy's own `ui_pass` so Noolith's loading screen,
//! settings overlay and status lines stay above it.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use bevy::asset::{AssetId, Assets, RenderAssetUsages, embedded_asset, load_embedded_asset};
use bevy::core_pipeline::schedule::{Core2d, Core2dSystems, Core3d, Core3dSystems};
use bevy::image::{Image, ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::VertexBufferLayout;
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{sampler, texture_2d};
use bevy::render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BlendComponent,
    BlendFactor, BlendOperation, BlendState, Buffer, BufferInitDescriptor, BufferUsages,
    CachedRenderPipelineId, ColorTargetState, ColorWrites, Extent3d, FragmentState, IndexFormat,
    PipelineCache, RenderPassDescriptor, RenderPipelineDescriptor, Sampler, SamplerBindingType,
    SamplerDescriptor, ShaderStages, SpecializedRenderPipeline, SpecializedRenderPipelines,
    TextureDimension, TextureFormat, TextureSampleType, VertexFormat, VertexState, VertexStepMode,
};
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::ViewTarget;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::shader::Shader;
use bevy::ui_render::ui_pass;

use noolith_data::text::lower;
use noolith_data::texture::read_ntex;
use noolith_data::ui::core::{DrawQuad, Rect};
use noolith_data::video::TheoraVideo;
use noolith_game::game_ui::{QuadVertex, build_quad_batches, scissor_pixels};

use crate::textures;

/// One batch of quads ready for the render world.
#[derive(Clone, Debug)]
pub struct RenderQuadBatch {
    pub image: AssetId<Image>,
    pub additive: bool,
    pub scissor: Option<Rect>,
    pub indices: Range<u32>,
}

/// The main world's prepared UI geometry for this frame. Empty when neither
/// the game's main menu nor the in-level HUD / dialogs are shown.
#[derive(Resource, Clone, Default)]
pub struct GameUiDrawList {
    pub vertices: Vec<QuadVertex>,
    pub indices: Vec<u32>,
    pub batches: Vec<RenderQuadBatch>,
}

impl GameUiDrawList {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.batches.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.batches.is_empty() || self.indices.is_empty()
    }
}

struct VideoSurface {
    video: TheoraVideo,
    start_secs: f64,
    shown_secs: f64,
}

struct UiTextureEntry {
    id: u32,
    handle: Handle<Image>,
    size: [f32; 2],
    /// Wrapped in a `Mutex` because `theora_nrp::DecCtx` is `Send` + `!Sync`.
    video: Option<Mutex<VideoSurface>>,
}

/// Loads and caches converted UI textures (`textures/*.ntex`), `$white`, and
/// Theora `.ogm` video surfaces (`SNoolithGameUi::Find` and `UpdateVideo`).
#[derive(Resource, Default)]
pub struct UiTextures {
    game_dir: Option<PathBuf>,
    white: Option<(u32, Handle<Image>)>,
    entries: HashMap<String, Option<UiTextureEntry>>,
    by_id: Vec<AssetId<Image>>,
}

impl UiTextures {
    /// Releases cached UI textures (`noolith.ClearCache`).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.by_id.clear();
        if let Some((_, ref handle)) = self.white {
            self.by_id.push(handle.id());
            self.white = Some((0, handle.clone()));
        }
    }

    /// Sets the converted game folder UI textures are read from, clearing any
    /// previous game's cached textures while keeping `$white`.
    pub fn set_game_dir(&mut self, game_dir: Option<&Path>) {
        if self.game_dir.as_deref() == game_dir {
            return;
        }
        self.game_dir = game_dir.map(Path::to_path_buf);
        self.entries.clear();
        self.by_id.clear();
        if let Some((_, ref handle)) = self.white {
            self.by_id.push(handle.id());
            self.white = Some((0, handle.clone()));
        }
    }

    fn alloc_id(&mut self, handle: &Handle<Image>) -> u32 {
        let id = self.by_id.len() as u32;
        self.by_id.push(handle.id());
        id
    }

    fn ensure_white(&mut self, images: &mut Assets<Image>) -> (u32, [f32; 2]) {
        if let Some((id, _)) = self.white {
            return (id, [1.0, 1.0]);
        }
        let mut img = Image::new(
            Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            vec![255, 255, 255, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        img.sampler = clamped_sampler();
        let handle = images.add(img);
        let id = self.alloc_id(&handle);
        self.white = Some((id, handle));
        (id, [1.0, 1.0])
    }

    /// Resolves `name` to `(texture_id, [width, height])`, loading it into
    /// `images` on first sight.
    pub fn resolve(
        &mut self,
        name: &str,
        now_secs: f64,
        images: &mut Assets<Image>,
    ) -> Option<(u32, [f32; 2])> {
        if name.is_empty() {
            return None;
        }
        if name == "$white" {
            return Some(self.ensure_white(images));
        }
        if let Some(cached) = self.entries.get(name) {
            return cached.as_ref().map(|entry| (entry.id, entry.size));
        }
        let game_dir = self.game_dir.clone()?;
        let loaded =
            load_ui_entry(&game_dir, name, now_secs, images).map(|(handle, size, video)| {
                let id = self.alloc_id(&handle);
                UiTextureEntry {
                    id,
                    handle,
                    size,
                    video: video.map(Mutex::new),
                }
            });
        let out = loaded.as_ref().map(|entry| (entry.id, entry.size));
        self.entries.insert(name.to_owned(), loaded);
        out
    }

    /// Advances any `.ogm` videos referenced by `quads` and builds this frame's
    /// [`GameUiDrawList`]. `tutorial_video` names a non-looping tutorial film
    /// when `CUISequencer` is playing one.
    pub fn build_draw_list(
        &mut self,
        quads: &[DrawQuad],
        now_secs: f64,
        tutorial_video: Option<&str>,
        images: &mut Assets<Image>,
        out: &mut GameUiDrawList,
    ) {
        out.clear();
        if quads.is_empty() {
            return;
        }
        let (vertices, indices, batches) =
            build_quad_batches(quads, |name| self.resolve(name, now_secs, images));

        // Advance each visible video at most once this frame.
        let mut updated = HashSet::new();
        for quad in quads {
            let Some(Some(entry)) = self.entries.get_mut(&quad.texture) else {
                continue;
            };
            let Some(video_mutex) = entry.video.as_mut() else {
                continue;
            };
            if !updated.insert(entry.id) {
                continue;
            }
            let Ok(video) = video_mutex.get_mut() else {
                continue;
            };
            if now_secs - video.shown_secs > 0.5 {
                video.start_secs += now_secs - video.shown_secs;
            }
            video.shown_secs = now_secs;
            let time_ms = ((now_secs - video.start_secs).max(0.0) * 1000.0) as u32;
            let looped = tutorial_video != Some(quad.texture.as_str());
            if video.video.update(time_ms, looped)
                && let Some(mut image) = images.get_mut(&entry.handle)
            {
                let pixels = video.video.bgra();
                match image.data.as_mut() {
                    Some(data) if data.len() == pixels.len() => data.copy_from_slice(pixels),
                    _ => image.data = Some(pixels.to_vec()),
                }
            }
        }

        out.batches = batches
            .into_iter()
            .filter_map(|batch| {
                let image = *self.by_id.get(batch.texture_id as usize)?;
                Some(RenderQuadBatch {
                    image,
                    additive: batch.additive,
                    scissor: batch.scissor,
                    indices: batch.indices,
                })
            })
            .collect();
        out.vertices = vertices;
        out.indices = indices;
    }
}

fn clamped_sampler() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        address_mode_w: ImageAddressMode::ClampToEdge,
        ..ImageSamplerDescriptor::linear()
    })
}

fn load_ui_entry(
    game_dir: &Path,
    texture: &str,
    now_secs: f64,
    images: &mut Assets<Image>,
) -> Option<(Handle<Image>, [f32; 2], Option<VideoSurface>)> {
    let key = lower(&texture.replace('\\', "/"));
    let key = key.trim_start_matches('/');
    if key.is_empty() {
        return None;
    }
    let base = game_dir.join("textures").join(key);
    let ogm = base.with_extension("ogm");
    if TheoraVideo::supported()
        && let Ok(bytes) = std::fs::read(&ogm)
    {
        let mut video = TheoraVideo::new();
        match video.open(&bytes) {
            Ok(()) => {
                let alpha_path = game_dir.join("textures").join(format!("{key}#alpha.ogm"));
                if let Ok(alpha) = std::fs::read(alpha_path) {
                    video.open_alpha(&alpha);
                }
                let w = video.surface_width().max(1) as u32;
                let h = video.surface_height().max(1) as u32;
                let mut img = Image::new(
                    Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                    TextureDimension::D2,
                    video.bgra().to_vec(),
                    TextureFormat::Bgra8UnormSrgb,
                    RenderAssetUsages::all(),
                );
                img.sampler = clamped_sampler();
                let handle = images.add(img);
                let surface = VideoSurface {
                    video,
                    start_secs: now_secs,
                    shown_secs: now_secs,
                };
                return Some((handle, [w as f32, h as f32], Some(surface)));
            }
            Err(error) => {
                debug!("Noolith: UI video {}: {error}", ogm.display());
            }
        }
    }

    let ntex_path = base.with_extension("ntex");
    let bytes = match std::fs::read(&ntex_path) {
        Ok(bytes) => bytes,
        Err(_) => {
            debug!(
                "Noolith: UI texture {texture} not found at {}",
                ntex_path.display()
            );
            return None;
        }
    };
    let ntex = match read_ntex(&bytes) {
        Ok(ntex) => ntex,
        Err(error) => {
            debug!("Noolith: UI texture {texture}: {error}");
            return None;
        }
    };
    let size = [ntex.image.width as f32, ntex.image.height as f32];
    let mut img = textures::image(ntex)?;
    img.sampler = clamped_sampler();
    Some((images.add(img), size, None))
}

// ---- Render-world pipeline and pass ----

pub struct GameUiRenderPlugin;

impl Plugin for GameUiRenderPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "../shaders/game_ui.wesl");
        app.init_resource::<UiTextures>()
            .init_resource::<GameUiDrawList>();

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<ExtractedGameUi>()
            .init_resource::<SpecializedRenderPipelines<GameUiPipeline>>()
            .add_systems(RenderStartup, init_game_ui_pipeline)
            .add_systems(ExtractSchedule, extract_game_ui)
            .add_systems(
                Render,
                prepare_game_ui.in_set(RenderSystems::PrepareBindGroups),
            )
            .add_systems(
                Core2d,
                draw_game_ui
                    .after(Core2dSystems::PostProcess)
                    .before(ui_pass),
            )
            .add_systems(
                Core3d,
                draw_game_ui
                    .after(Core3dSystems::PostProcess)
                    .before(ui_pass),
            );
    }
}

#[derive(Resource, Default)]
struct ExtractedGameUi(GameUiDrawList);

#[derive(Resource)]
struct GameUiPipeline {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    shader: Handle<Shader>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct GameUiPipelineKey {
    format: TextureFormat,
    additive: bool,
}

impl SpecializedRenderPipeline for GameUiPipeline {
    type Key = GameUiPipelineKey;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        let vertex_layout = VertexBufferLayout::from_vertex_formats(
            VertexStepMode::Vertex,
            vec![
                VertexFormat::Float32x2,
                VertexFormat::Float32x2,
                VertexFormat::Float32x4,
            ],
        );
        let blend = if key.additive {
            BlendState {
                color: BlendComponent {
                    src_factor: BlendFactor::SrcAlpha,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Add,
                },
                alpha: BlendComponent::OVER,
            }
        } else {
            BlendState::ALPHA_BLENDING
        };
        RenderPipelineDescriptor {
            label: Some("noolith_game_ui".into()),
            layout: vec![self.layout.clone()],
            vertex: VertexState {
                shader: self.shader.clone(),
                entry_point: Some("vertex".into()),
                buffers: vec![vertex_layout],
                ..default()
            },
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                entry_point: Some("fragment".into()),
                targets: vec![Some(ColorTargetState {
                    format: key.format,
                    blend: Some(blend),
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        }
    }
}

struct PreparedBatch {
    bind_group: usize,
    additive: bool,
    scissor: Option<Rect>,
    indices: Range<u32>,
}

#[derive(Resource)]
struct PreparedGameUi {
    vertex_buffer: Buffer,
    index_buffer: Buffer,
    bind_groups: Vec<BindGroup>,
    batches: Vec<PreparedBatch>,
    pipelines: HashMap<GameUiPipelineKey, CachedRenderPipelineId>,
}

fn init_game_ui_pipeline(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    render_device: Res<RenderDevice>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "noolith_game_ui",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
            ),
        ),
    );
    let ui_sampler = render_device.create_sampler(&SamplerDescriptor {
        label: Some("noolith_game_ui_sampler"),
        address_mode_u: bevy::render::render_resource::AddressMode::ClampToEdge,
        address_mode_v: bevy::render::render_resource::AddressMode::ClampToEdge,
        address_mode_w: bevy::render::render_resource::AddressMode::ClampToEdge,
        mag_filter: bevy::render::render_resource::FilterMode::Linear,
        min_filter: bevy::render::render_resource::FilterMode::Linear,
        mipmap_filter: bevy::render::render_resource::MipmapFilterMode::Linear,
        ..default()
    });
    commands.insert_resource(GameUiPipeline {
        layout,
        sampler: ui_sampler,
        shader: load_embedded_asset!(asset_server.as_ref(), "../shaders/game_ui.wesl"),
    });
}

fn extract_game_ui(
    draw_list: Extract<Option<Res<GameUiDrawList>>>,
    mut extracted: ResMut<ExtractedGameUi>,
) {
    match draw_list.as_ref() {
        Some(list) if !list.is_empty() => extracted.0 = (*list).clone(),
        _ => extracted.0.clear(),
    }
}

fn vertex_bytes(vertices: &[QuadVertex]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(vertices.len() * 32);
    for v in vertices {
        for f in [
            v.position[0],
            v.position[1],
            v.uv[0],
            v.uv[1],
            v.color[0],
            v.color[1],
            v.color[2],
            v.color[3],
        ] {
            bytes.extend_from_slice(&f.to_ne_bytes());
        }
    }
    bytes
}

fn index_bytes(indices: &[u32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(indices.len() * 4);
    for &i in indices {
        bytes.extend_from_slice(&i.to_ne_bytes());
    }
    bytes
}

#[allow(clippy::too_many_arguments)]
fn prepare_game_ui(
    mut commands: Commands,
    extracted: Res<ExtractedGameUi>,
    pipeline: Res<GameUiPipeline>,
    mut pipelines: ResMut<SpecializedRenderPipelines<GameUiPipeline>>,
    pipeline_cache: Res<PipelineCache>,
    render_device: Res<RenderDevice>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    targets: Query<&ViewTarget>,
) {
    if extracted.0.is_empty() {
        commands.remove_resource::<PreparedGameUi>();
        return;
    }

    let mut specialized = HashMap::new();
    for target in &targets {
        let format = target.main_texture_format();
        for additive in [false, true] {
            let key = GameUiPipelineKey { format, additive };
            specialized
                .entry(key)
                .or_insert_with(|| pipelines.specialize(&pipeline_cache, &pipeline, key));
        }
    }

    let layout = pipeline_cache.get_bind_group_layout(&pipeline.layout);
    let mut bind_groups: Vec<BindGroup> = Vec::new();
    let mut group_of: HashMap<AssetId<Image>, usize> = HashMap::new();
    let mut batches: Vec<PreparedBatch> = Vec::new();

    for batch in &extracted.0.batches {
        let group_index = match group_of.get(&batch.image) {
            Some(&idx) => idx,
            None => {
                let Some(gpu_image) = gpu_images.get(batch.image) else {
                    continue;
                };
                let idx = bind_groups.len();
                bind_groups.push(render_device.create_bind_group(
                    "noolith_game_ui",
                    &layout,
                    &BindGroupEntries::sequential((&gpu_image.texture_view, &pipeline.sampler)),
                ));
                group_of.insert(batch.image, idx);
                idx
            }
        };
        batches.push(PreparedBatch {
            bind_group: group_index,
            additive: batch.additive,
            scissor: batch.scissor,
            indices: batch.indices.clone(),
        });
    }

    if batches.is_empty() {
        commands.remove_resource::<PreparedGameUi>();
        return;
    }

    let vertex_buffer = render_device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("noolith_game_ui_vertices"),
        contents: &vertex_bytes(&extracted.0.vertices),
        usage: BufferUsages::VERTEX,
    });
    let index_buffer = render_device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("noolith_game_ui_indices"),
        contents: &index_bytes(&extracted.0.indices),
        usage: BufferUsages::INDEX,
    });

    commands.insert_resource(PreparedGameUi {
        vertex_buffer,
        index_buffer,
        bind_groups,
        batches,
        pipelines: specialized,
    });
}

fn draw_game_ui(
    view: ViewQuery<(&ViewTarget, &ExtractedCamera)>,
    prepared: Option<Res<PreparedGameUi>>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let Some(prepared) = prepared else {
        return;
    };
    let (target, camera) = view.into_inner();
    if camera.order != 0 {
        return;
    }
    let format = target.main_texture_format();
    let normal_pipe = prepared
        .pipelines
        .get(&GameUiPipelineKey {
            format,
            additive: false,
        })
        .and_then(|&id| pipeline_cache.get_render_pipeline(id));
    let additive_pipe = prepared
        .pipelines
        .get(&GameUiPipelineKey {
            format,
            additive: true,
        })
        .and_then(|&id| pipeline_cache.get_render_pipeline(id));
    if normal_pipe.is_none() && additive_pipe.is_none() {
        return;
    }

    let size = target.main_texture().size();
    let target_size = [size.width, size.height];
    let viewport = match camera.viewport.as_ref() {
        Some(vp) => [
            vp.physical_position.x,
            vp.physical_position.y,
            vp.physical_size.x,
            vp.physical_size.y,
        ],
        None => [0, 0, size.width, size.height],
    };
    if viewport[2] == 0 || viewport[3] == 0 || size.width == 0 || size.height == 0 {
        return;
    }
    let full_scissor = [
        viewport[0].min(size.width.saturating_sub(1)),
        viewport[1].min(size.height.saturating_sub(1)),
        viewport[2].min(size.width.saturating_sub(viewport[0])),
        viewport[3].min(size.height.saturating_sub(viewport[1])),
    ];
    if full_scissor[2] == 0 || full_scissor[3] == 0 {
        return;
    }

    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("noolith_game_ui"),
        color_attachments: &[Some(target.get_unsampled_color_attachment())],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    if let Some(vp) = camera.viewport.as_ref() {
        pass.set_camera_viewport(vp);
    }
    pass.set_vertex_buffer(0, prepared.vertex_buffer.slice(..));
    pass.set_index_buffer(prepared.index_buffer.slice(..), IndexFormat::Uint32);

    let mut current_additive: Option<bool> = None;
    for batch in &prepared.batches {
        let Some(pipe) = (if batch.additive {
            additive_pipe
        } else {
            normal_pipe
        }) else {
            continue;
        };
        let scissor = match batch.scissor {
            Some(rect) => {
                let Some(px) = scissor_pixels(rect, viewport, target_size) else {
                    continue;
                };
                px
            }
            None => full_scissor,
        };
        if current_additive != Some(batch.additive) {
            pass.set_render_pipeline(pipe);
            current_additive = Some(batch.additive);
        }
        pass.set_scissor_rect(scissor[0], scissor[1], scissor[2], scissor[3]);
        pass.set_bind_group(0, &prepared.bind_groups[batch.bind_group], &[]);
        pass.draw_indexed(batch.indices.clone(), 0, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::texture::{NtexMip, PixelFormat, TextureImage, TextureRole, write_ntex};

    #[test]
    fn ui_textures_loads_white_and_ntex_into_draw_list() {
        let dir = std::env::temp_dir().join(format!("noolith_bevy_ui_tex_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("textures/ui")).unwrap();
        let tex = TextureImage {
            format: PixelFormat::Rgba8,
            width: 64,
            height: 32,
            mips: vec![NtexMip {
                width: 64,
                height: 32,
                depth: 1,
                reserved: 0,
                data_size: 64 * 32 * 4,
            }],
            data: vec![255; 64 * 32 * 4],
            ..TextureImage::default()
        };
        std::fs::write(
            dir.join("textures/ui/ui_common.ntex"),
            write_ntex(&tex, TextureRole::Ui),
        )
        .unwrap();

        let mut images = Assets::<Image>::default();
        let mut cache = UiTextures::default();
        cache.set_game_dir(Some(&dir));

        let quads = [
            DrawQuad {
                texture: "$white".into(),
                screen: Rect::new(0.0, 0.0, 10.0, 10.0),
                texels: Rect::new(0.0, 0.0, -1.0, -1.0),
                ..DrawQuad::default()
            },
            DrawQuad {
                texture: "ui\\ui_common".into(),
                screen: Rect::new(20.0, 20.0, 84.0, 52.0),
                texels: Rect::new(0.0, 0.0, 32.0, 16.0),
                additive: true,
                ..DrawQuad::default()
            },
        ];
        let mut out = GameUiDrawList::default();
        cache.build_draw_list(&quads, 1.0, None, &mut images, &mut out);
        assert_eq!(out.batches.len(), 2);
        assert!(!out.batches[0].additive);
        assert!(out.batches[1].additive);
        assert_eq!(out.vertices.len(), 8);
        assert_eq!(out.vertices[6].uv, [0.5, 0.5]);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
