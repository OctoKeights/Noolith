//! X-Ray's fog over the level where Solari lights it: the port of Unreal's
//! height fog as NoolithEnvironment.cpp set it from the weather. Bevy's own
//! lighting draws the fog itself (its distance fog, set in
//! `environment.rs`), but Solari's doesn't, so here a full-screen pass
//! (`shaders/fog.wesl`) blends it over what Solari lit, by the depth its
//! prepass left, before Ray Reconstruction denoises it (as Bevy's volumetric
//! fog does). It is the same linear fog, and the sky has none. Where DLSS
//! draws the level smaller and scales it up, the fog goes over the part of
//! the view the level was drawn in.

use bevy::asset::{embedded_asset, load_embedded_asset};
use bevy::camera::MainPassResolutionOverride;
use bevy::core_pipeline::FullscreenShader;
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::render_resource::binding_types::{texture_depth_2d, uniform_buffer};
use bevy::render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BlendState,
    CachedRenderPipelineId, ColorTargetState, ColorWrites, FragmentState, LoadOp, Operations,
    PipelineCache, RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor,
    ShaderStages, ShaderType, StoreOp, TextureFormat, UniformBuffer,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::sync_world::RenderEntity;
use bevy::render::view::ViewTarget;
use bevy::render::{Extract, ExtractSchedule, RenderApp, RenderStartup};

/// The view Solari draws into.
const VIEW_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// The fog on a camera that Solari lights.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct GameFog {
    /// The fog's colour, as the view's light (exposed).
    pub colour: Vec3,
    /// Where it starts and where it is full (metres from the camera).
    pub start: f32,
    pub end: f32,
    /// The camera's near plane.
    pub near: f32,
    /// Its projection's x and y scales.
    pub scale: Vec2,
}

/// The fog as the shader has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
struct FogUniform {
    colour: Vec3,
    start: f32,
    end: f32,
    near: f32,
    scale: Vec2,
    /// The size of the part of the view the level was drawn in (pixels).
    viewport: Vec2,
}

pub struct FogPlugin;

impl Plugin for FogPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/fog.wesl");
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, init_fog_pipeline)
            .add_systems(ExtractSchedule, extract_fog)
            .add_systems(
                Core3d,
                draw_fog
                    .after(Core3dSystems::MainPass)
                    .before(Core3dSystems::EarlyPostProcess),
            );
    }
}

#[derive(Resource)]
struct FogPipeline {
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedRenderPipelineId,
}

fn init_fog_pipeline(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    fullscreen: Res<FullscreenShader>,
    pipeline_cache: Res<PipelineCache>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "noolith_fog",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (texture_depth_2d(), uniform_buffer::<FogUniform>(false)),
        ),
    );
    let pipeline = pipeline_cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("noolith_fog".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: load_embedded_asset!(asset_server.as_ref(), "shaders/fog.wesl"),
            targets: vec![Some(ColorTargetState {
                format: VIEW_FORMAT,
                blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(FogPipeline { layout, pipeline });
}

/// The cameras, as the render world has them, with their fogs.
type FogCameras<'w, 's> = Extract<
    'w,
    's,
    Query<'static, 'static, (RenderEntity, Option<&'static GameFog>), With<Camera3d>>,
>;

/// Each camera's fog, or none.
fn extract_fog(mut commands: Commands, cameras: FogCameras) {
    for (entity, fog) in &cameras {
        match fog {
            Some(fog) => commands.entity(entity).try_insert(*fog),
            None => commands.entity(entity).try_remove::<GameFog>(),
        };
    }
}

/// The view, its prepass's depth and its fog, and the size DLSS has the
/// level drawn at, if it does.
type FogView<'w, 's> = ViewQuery<
    'w,
    's,
    (
        &'static ViewTarget,
        &'static ViewPrepassTextures,
        &'static GameFog,
        Option<&'static MainPassResolutionOverride>,
    ),
>;

/// Blends the fog over the view, by the depth of its prepass.
fn draw_fog(
    view: FogView,
    pipeline: Option<Res<FogPipeline>>,
    pipeline_cache: Res<PipelineCache>,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
    mut render_context: RenderContext,
) {
    let (target, prepass, fog, drawn_at) = view.into_inner();
    let Some(pipeline) = pipeline else {
        return;
    };
    let (Some(render_pipeline), Some(depth)) = (
        pipeline_cache.get_render_pipeline(pipeline.pipeline),
        prepass.depth_only_view(),
    ) else {
        return;
    };
    if target.main_texture_format() != VIEW_FORMAT {
        return;
    }
    let viewport = drawn_at.map_or(
        UVec2::new(prepass.size.width, prepass.size.height),
        |size| size.0,
    );
    let mut uniform = UniformBuffer::from(FogUniform {
        colour: fog.colour,
        start: fog.start,
        end: fog.end,
        near: fog.near,
        scale: fog.scale,
        viewport: viewport.as_vec2(),
    });
    uniform.write_buffer(&render_device, &render_queue);
    let group = render_device.create_bind_group(
        "noolith_fog",
        &pipeline_cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((depth, &uniform)),
    );
    let mut pass = render_context
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("noolith_fog"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: target.main_texture_view(),
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    pass.set_viewport(0.0, 0.0, viewport.x as f32, viewport.y as f32, 0.0, 1.0);
    pass.set_pipeline(render_pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
}
