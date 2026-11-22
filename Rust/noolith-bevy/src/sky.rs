//! The game's sky made on the GPU: the port of M_NoolithSky
//! (NoolithMaterialBuilder.cpp, CreateSkyMaterial, on the `unreal-last`
//! branch), X-Ray's sky2.ps and clouds.ps. Each frame a compute shader
//! (`shaders/sky.wesl`) draws the sky into two cube maps:
//!
//! - the one the camera sees round the level (Bevy's `Skybox`), as large as
//!   the screen needs;
//! - a small one that lights the level (a `GeneratedEnvironmentMapLight`,
//!   which Solari also traces its rays into).
//!
//! The sky in both is the two hours' cube maps blended by the weather, times
//! its sky colour, turned by its sky rotation, with its clouds over it. Unreal
//! drew it on a dome round the camera and captured it for its sky light; here
//! the same drawing makes both. `environment.rs` says what is drawn.

use bevy::asset::{embedded_asset, load_embedded_asset};
use bevy::core_pipeline::schedule::camera_driver;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{
    sampler, texture_2d, texture_cube, texture_storage_2d_array, uniform_buffer,
};
use bevy::render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
    CachedComputePipelineId, ComputePassDescriptor, ComputePipelineDescriptor, PipelineCache,
    SamplerBindingType, ShaderStages, ShaderType, StorageTextureAccess, TextureFormat,
    TextureSampleType, TextureViewDescriptor, TextureViewDimension, UniformBuffer,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderGraph, RenderQueue};
use bevy::render::texture::{FallbackImage, GpuImage};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};

/// The cube maps' format: the compute shader writes it.
pub const SKY_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// The shader's threads in each direction of a group.
const WORKGROUP: u32 = 8;

/// What the sky is drawn with, for one of the cube maps.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct SkyUniform {
    /// The weather's `sky_color`.
    pub colour: Vec3,
    /// How far the sky has blended from the first hour's cube map to the
    /// second's.
    pub blend: f32,
    /// The weather's `clouds_color` (a = cover); nought for no clouds.
    pub clouds: Vec4,
    /// What a sky of 1 is in this cube map: cd/m², coloured for the light.
    pub scale: Vec3,
    /// The weather's `sky_rotation` (radians).
    pub rotation: f32,
    /// Seconds, for the clouds' drift with the wind.
    pub time: f32,
}

/// The sky to draw this frame, while a level with the game's sky is played.
/// The same in the render world.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct GameSky {
    /// The cube map the camera sees, and the one lighting the level.
    pub display: Handle<Image>,
    pub light: Handle<Image>,
    /// The two hours' sky cube maps.
    pub skies: [Handle<Image>; 2],
    /// Their cloud textures, if any.
    pub clouds: [Option<Handle<Image>>; 2],
    pub display_sky: SkyUniform,
    pub light_sky: SkyUniform,
}

pub struct SkyPlugin;

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/sky.wesl");
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<LastSky>()
            .add_systems(RenderStartup, init_sky_pipeline)
            .add_systems(ExtractSchedule, extract_sky)
            .add_systems(Render, prepare_sky.in_set(RenderSystems::PrepareBindGroups))
            .add_systems(RenderGraph, draw_sky.before(camera_driver));
    }
}

#[derive(Resource)]
struct SkyPipeline {
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedComputePipelineId,
}

/// The last sky drawn into the cube maps, so unchanged or paused frames skip
/// the compute pass.
#[derive(Resource, Default)]
struct LastSky(Option<GameSky>);

/// This frame's work: each cube map's bind group and face size.
#[derive(Resource, Default)]
struct SkyBindGroups(Vec<(BindGroup, u32)>);

fn init_sky_pipeline(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    pipeline_cache: Res<PipelineCache>,
) {
    let colour = TextureSampleType::Float { filterable: true };
    let layout = BindGroupLayoutDescriptor::new(
        "noolith_sky",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                texture_storage_2d_array(SKY_FORMAT, StorageTextureAccess::WriteOnly),
                texture_cube(colour),
                texture_cube(colour),
                sampler(SamplerBindingType::Filtering),
                texture_2d(colour),
                texture_2d(colour),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<SkyUniform>(false),
            ),
        ),
    );
    let pipeline = pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some("noolith_sky".into()),
        layout: vec![layout.clone()],
        shader: load_embedded_asset!(asset_server.as_ref(), "shaders/sky.wesl"),
        ..default()
    });
    commands.insert_resource(SkyPipeline { layout, pipeline });
}

/// The sky goes with the level: no resource, nothing drawn.
fn extract_sky(
    mut commands: Commands,
    sky: Extract<Option<Res<GameSky>>>,
    mut current: Option<ResMut<GameSky>>,
) {
    match sky.as_ref() {
        Some(sky) => match current.as_mut() {
            Some(current) => {
                current.set_if_neq(GameSky::clone(sky));
            }
            None => commands.insert_resource(GameSky::clone(sky)),
        },
        None if current.is_some() => commands.remove_resource::<GameSky>(),
        None => {}
    }
}

/// The bind groups for this frame's sky, once its textures are on the GPU.
#[allow(clippy::too_many_arguments)]
fn prepare_sky(
    mut commands: Commands,
    sky: Option<Res<GameSky>>,
    mut last: ResMut<LastSky>,
    pipeline: Res<SkyPipeline>,
    pipeline_cache: Res<PipelineCache>,
    images: Res<RenderAssets<GpuImage>>,
    fallback: Res<FallbackImage>,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
) {
    let mut groups = SkyBindGroups::default();
    let Some(sky) = sky.as_deref() else {
        last.0 = None;
        commands.insert_resource(groups);
        return;
    };
    if last.0.as_ref() == Some(sky) {
        commands.insert_resource(groups);
        return;
    }
    let skies = images.get(&sky.skies[0]).zip(images.get(&sky.skies[1]));
    let targets = images.get(&sky.display).zip(images.get(&sky.light));
    if let (Some((sky_a, sky_b)), Some((display_target, light_target))) = (skies, targets) {
        let clouds = |handle: &Option<Handle<Image>>| {
            handle
                .as_ref()
                .and_then(|handle| images.get(handle))
                .unwrap_or(&fallback.d2)
        };
        let (clouds_a, clouds_b) = (clouds(&sky.clouds[0]), clouds(&sky.clouds[1]));
        let layout = pipeline_cache.get_bind_group_layout(&pipeline.layout);
        for (target, values) in [
            (display_target, sky.display_sky),
            (light_target, sky.light_sky),
        ] {
            // Written face by face.
            let faces = target.texture.create_view(&TextureViewDescriptor {
                dimension: Some(TextureViewDimension::D2Array),
                ..default()
            });
            let mut uniform = UniformBuffer::from(values);
            uniform.write_buffer(&render_device, &render_queue);
            let group = render_device.create_bind_group(
                "noolith_sky",
                &layout,
                &BindGroupEntries::sequential((
                    &faces,
                    &sky_a.texture_view,
                    &sky_b.texture_view,
                    &sky_a.sampler,
                    &clouds_a.texture_view,
                    &clouds_b.texture_view,
                    &clouds_a.sampler,
                    &uniform,
                )),
            );
            groups.0.push((group, target.texture_descriptor.size.width));
        }
        last.0 = Some(sky.clone());
    }
    commands.insert_resource(groups);
}

/// Draws the sky's cube maps before the cameras draw with them.
fn draw_sky(
    mut render_context: RenderContext,
    groups: Option<Res<SkyBindGroups>>,
    pipeline: Option<Res<SkyPipeline>>,
    pipeline_cache: Res<PipelineCache>,
) {
    let (Some(groups), Some(pipeline)) = (groups, pipeline) else {
        return;
    };
    let Some(compute) = pipeline_cache.get_compute_pipeline(pipeline.pipeline) else {
        return;
    };
    if groups.0.is_empty() {
        return;
    }
    let mut pass = render_context
        .command_encoder()
        .begin_compute_pass(&ComputePassDescriptor {
            label: Some("noolith_sky"),
            timestamp_writes: None,
        });
    pass.set_pipeline(compute);
    for (group, size) in &groups.0 {
        let groups_across = size.div_ceil(WORKGROUP);
        pass.set_bind_group(0, group, &[]);
        pass.dispatch_workgroups(groups_across, groups_across, 6);
    }
}
