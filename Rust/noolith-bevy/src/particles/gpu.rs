//! GPU compute particle simulation: the Bevy render-world port of
//! `FNoolithGpuParticles` (`NoolithGpuParticles.cpp`) and the GPU path of
//! `UNoolithParticleSubsystem` / `ANoolithParticles` (`NoolithParticles.cpp`,
//! on the `unreal-last` branch).
//!
//! Frame uploads and command lists are built in `noolith_game::particles::GpuParticles`.
//! In `RenderGraph` (before `camera_driver`), `particles_prep.wesl` and
//! `particles_sim.wesl` step the live players and emitters and write their
//! billboard sprite parameters into the `Rgba32Float` `render_data` texture
//! read by `shaders/particle.wesl`. Player completion flags are copied into a
//! ring of 4 staging buffers and mapped asynchronously in
//! `RenderSystems::Cleanup`.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use bevy::asset::{RenderAssetUsages, embedded_asset, load_embedded_asset};
use bevy::core_pipeline::schedule::camera_driver;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{
    storage_buffer_read_only_sized, storage_buffer_sized, texture_storage_2d, uniform_buffer,
};
use bevy::render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer, BufferDescriptor,
    BufferInitDescriptor, BufferUsages, CachedComputePipelineId, CommandEncoder,
    ComputePassDescriptor, ComputePipelineDescriptor, Extent3d, MapMode, PipelineCache,
    ShaderStages, ShaderType, StorageTextureAccess, TextureDimension, TextureFormat, TextureUsages,
    UniformBuffer,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderGraph, RenderQueue};
use bevy::render::texture::GpuImage;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};

use noolith_data::particles_gpu::{
    EMITTER_DWORDS, ITEM_DWORDS, PARTICLE_VECS, PLAYER_DWORDS, POOL_DWORDS,
    ParticleCollisionTables, ParticleTables, RENDER_TEXELS, RENDER_WIDTH,
};
use noolith_game::particles::{GpuParticleFrame, GpuParticles};

const READBACK_SLOTS: usize = 4;
const MAX_PENDING_FRAMES: usize = 4096;

/// Whether the active render device supports the GPU particle compute shaders.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct GpuParticlesSupported(pub bool);

/// Latest player completion snapshot read back from the GPU (`FState::Status`).
#[derive(Default)]
pub struct GpuStatusReport {
    pub epoch: u64,
    pub frame: u64,
    pub status: Vec<u32>,
}

/// One frame's GPU particle work queued from the main world for the render world.
#[derive(Clone)]
pub struct GpuFrameSubmission {
    pub epoch: u64,
    pub target: Handle<Image>,
    pub frame: GpuParticleFrame,
}

/// Main-world state for GPU particle simulation (`UNoolithParticleSubsystem::Gpu`
/// and `DataTexture`).
#[derive(Resource)]
pub struct GpuParticleSim {
    pub gpu: GpuParticles,
    pub render_data: Option<Handle<Image>>,
    pub render_rows: u32,
    pub force_render: bool,
    pub epoch: u64,
    pub live_players: HashMap<Entity, (u32, Vec<Entity>)>,
    pub outbound: Arc<Mutex<Vec<GpuFrameSubmission>>>,
    pub status_report: Arc<Mutex<GpuStatusReport>>,
}

impl Default for GpuParticleSim {
    fn default() -> Self {
        GpuParticleSim {
            gpu: GpuParticles::new(),
            render_data: None,
            render_rows: 0,
            force_render: false,
            epoch: 1,
            live_players: HashMap::new(),
            outbound: Arc::new(Mutex::new(Vec::new())),
            status_report: Arc::new(Mutex::new(GpuStatusReport {
                epoch: 1,
                frame: 0,
                status: Vec::new(),
            })),
        }
    }
}

impl GpuParticleSim {
    /// Resets GPU particle allocations on leaving a level.
    pub fn reset(&mut self) {
        self.gpu = GpuParticles::new();
        self.render_data = None;
        self.render_rows = 0;
        self.force_render = false;
        self.live_players.clear();
        self.epoch = self.epoch.wrapping_add(1).max(1);
        self.outbound
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        let mut report = self
            .status_report
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        report.epoch = self.epoch;
        report.frame = 0;
        report.status.clear();
    }

    /// Ensures the `Rgba32Float` `render_data` texture holds at least
    /// `max(1, slot_count) * 6` texels (`UNoolithParticleSubsystem::EnsureDataTexture`).
    /// Returns `(handle, changed)`.
    pub fn ensure_render_data(&mut self, images: &mut Assets<Image>) -> (Handle<Image>, bool) {
        let texels = self.gpu.slot_count().max(1).saturating_mul(RENDER_TEXELS);
        let rows = texels.div_ceil(RENDER_WIDTH).max(64).next_power_of_two();
        if let Some(ref existing) = self.render_data
            && self.render_rows >= rows
        {
            return (existing.clone(), false);
        }
        if self.render_data.is_some() {
            self.force_render = true;
        }
        let mut pixel = [0u8; 16];
        pixel[12..16].copy_from_slice(&(-1.0f32).to_le_bytes());
        let mut image = Image::new_fill(
            Extent3d {
                width: RENDER_WIDTH,
                height: rows,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &pixel,
            TextureFormat::Rgba32Float,
            RenderAssetUsages::all(),
        );
        image.sampler = ImageSampler::nearest();
        image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING
            | TextureUsages::STORAGE_BINDING
            | TextureUsages::COPY_DST;
        let handle = images.add(image);
        self.render_data = Some(handle.clone());
        self.render_rows = rows;
        (handle, true)
    }

    /// Returns the latest `(status_frame, status)` reported for the current epoch.
    pub fn latest_status(&self) -> (u64, Vec<u32>) {
        let report = self
            .status_report
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if report.epoch != self.epoch {
            return (0, Vec::new());
        }
        (report.frame, report.status.clone())
    }

    /// Flushes this frame's GPU work into the outbound queue for `RenderApp`.
    pub fn flush_to_render(&mut self, images: &mut Assets<Image>) -> Option<Handle<Image>> {
        if self.gpu.library().is_none() && self.gpu.live_count() == 0 {
            return None;
        }
        let (target, changed) = self.ensure_render_data(images);
        let force = self.force_render;
        self.force_render = false;
        let frame = self.gpu.flush(force);
        if frame.has_work {
            self.outbound
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(GpuFrameSubmission {
                    epoch: self.epoch,
                    target: target.clone(),
                    frame,
                });
        }
        changed.then_some(target)
    }
}

pub struct GpuParticlesPlugin;

impl Plugin for GpuParticlesPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "../shaders/particles_prep.wesl");
        embedded_asset!(app, "../shaders/particles_sim.wesl");
        app.init_resource::<GpuParticlesSupported>()
            .init_resource::<GpuParticleSim>();
    }

    fn finish(&self, app: &mut App) {
        let shared_report = app
            .world()
            .resource::<GpuParticleSim>()
            .status_report
            .clone();
        let supported = app
            .get_sub_app(RenderApp)
            .and_then(|render_app| render_app.world().get_resource::<RenderDevice>())
            .is_some_and(|device| {
                let limits = device.limits();
                limits.max_compute_workgroup_storage_size >= 16_384
                    && limits.max_storage_buffers_per_shader_stage >= 8
                    && limits.max_storage_textures_per_shader_stage >= 1
                    && limits.max_compute_invocations_per_workgroup >= 64
            });
        app.insert_resource(GpuParticlesSupported(supported));
        if !supported {
            debug!("Noolith: GPU particle compute limits unavailable; using CPU simulation");
            return;
        }
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .insert_resource(GpuParticleRenderState::new(shared_report))
            .init_resource::<ExtractedSubmissions>()
            .add_systems(RenderStartup, init_gpu_particle_pipelines)
            .add_systems(ExtractSchedule, extract_gpu_particles)
            .add_systems(RenderGraph, run_gpu_particles.before(camera_driver))
            .add_systems(
                Render,
                map_gpu_particle_readbacks.in_set(RenderSystems::Cleanup),
            );
    }
}

// ---- Render-world pipelines & state -----------------------------------------

#[derive(Clone, Copy, Debug, Default, ShaderType)]
struct PrepUniform {
    actions_offset: u32,
    write_count: u32,
    commands_offset: u32,
    command_count: u32,
    players_offset: u32,
    player_list_count: u32,
    _pad0: u32,
    _pad1: u32,
}

#[derive(Clone, Copy, Debug, Default, ShaderType)]
struct SimUniform {
    actions_offset: u32,
    noise_perm_offset: u32,
    noise_grad_offset: u32,
    cells_offset: u32,
    cell_tris_offset: u32,
    tris_offset: u32,
    effects_offset: u32,
    effect_count: u32,
    children_offset: u32,
    child_count: u32,
    force_render: u32,
    _pad0: u32,
}

#[derive(Resource)]
struct GpuParticlePipelines {
    prep_layout: BindGroupLayoutDescriptor,
    sim_layout: BindGroupLayoutDescriptor,
    write_cs: CachedComputePipelineId,
    player_cs: CachedComputePipelineId,
    player_finish_cs: CachedComputePipelineId,
    effect_main_cs: CachedComputePipelineId,
    effect_child_cs: CachedComputePipelineId,
}

#[derive(Resource, Default)]
struct ExtractedSubmissions {
    epoch: u64,
    items: Vec<GpuFrameSubmission>,
}

struct PackedStaticTables {
    buffer: Buffer,
    actions_offset: u32,
    noise_perm_offset: u32,
    noise_grad_offset: u32,
}

struct PackedCollisionTables {
    buffer: Buffer,
    cells_offset: u32,
    cell_tris_offset: u32,
    tris_offset: u32,
}

struct GrowableBuffer {
    buffer: Buffer,
    elems: u32,
}

impl GrowableBuffer {
    fn ensure(
        slot: &mut Option<Self>,
        device: &RenderDevice,
        encoder: &mut CommandEncoder,
        min_elems: u32,
        stride: u64,
        label: &'static str,
    ) -> Buffer {
        let needed = min_elems.max(1);
        if let Some(existing) = slot.as_ref()
            && existing.elems >= needed
        {
            return existing.buffer.clone();
        }
        let prev_elems = slot.as_ref().map_or(0, |b| b.elems);
        let new_elems = needed.max(if prev_elems == 0 {
            1024
        } else {
            prev_elems.saturating_mul(2)
        });
        let new_buffer = device.create_buffer(&BufferDescriptor {
            label: Some(label),
            size: u64::from(new_elems) * stride,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        encoder.clear_buffer(&new_buffer, 0, None);
        if let Some(old) = slot.as_ref() {
            encoder.copy_buffer_to_buffer(
                &old.buffer,
                0,
                &new_buffer,
                0,
                u64::from(old.elems) * stride,
            );
        }
        *slot = Some(GrowableBuffer {
            buffer: new_buffer.clone(),
            elems: new_elems,
        });
        new_buffer
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReadbackPhase {
    Idle,
    Copied { epoch: u64, frame: u64, count: u32 },
    Mapping { epoch: u64, frame: u64, count: u32 },
}

struct ReadbackSlot {
    buffer: Buffer,
    capacity_elems: u32,
    phase: ReadbackPhase,
    /// `0` = waiting, `1` = mapped ok, `2` = map failed.
    ready: Arc<AtomicU8>,
}

#[derive(Resource)]
struct GpuParticleRenderState {
    epoch: u64,
    pending: VecDeque<GpuFrameSubmission>,
    static_tables: Option<PackedStaticTables>,
    collision_tables: Option<PackedCollisionTables>,
    emitters: Option<GrowableBuffer>,
    action_states: Option<GrowableBuffer>,
    particles: Option<GrowableBuffer>,
    players: Option<GrowableBuffer>,
    items: Option<GrowableBuffer>,
    pools: Option<GrowableBuffer>,
    status: Option<GrowableBuffer>,
    readbacks: [Option<ReadbackSlot>; READBACK_SLOTS],
    next_readback: usize,
    shared_report: Arc<Mutex<GpuStatusReport>>,
}

impl GpuParticleRenderState {
    fn new(shared_report: Arc<Mutex<GpuStatusReport>>) -> Self {
        GpuParticleRenderState {
            epoch: 0,
            pending: VecDeque::new(),
            static_tables: None,
            collision_tables: None,
            emitters: None,
            action_states: None,
            particles: None,
            players: None,
            items: None,
            pools: None,
            status: None,
            readbacks: std::array::from_fn(|_| None),
            next_readback: 0,
            shared_report,
        }
    }

    fn poll_completed_readbacks(&mut self) {
        for slot in self.readbacks.iter_mut().flatten() {
            let ReadbackPhase::Mapping {
                epoch,
                frame,
                count,
            } = slot.phase
            else {
                continue;
            };
            let state = slot.ready.load(Ordering::Acquire);
            if state == 0 {
                continue;
            }
            if state == 1 {
                let bytes = u64::from(count) * 4;
                if let Ok(view) = slot.buffer.slice(..bytes).get_mapped_range() {
                    let mut report = self
                        .shared_report
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    if epoch == report.epoch && frame > report.frame {
                        report.status.clear();
                        report.status.reserve(count as usize);
                        for chunk in view.as_chunks::<4>().0.iter().take(count as usize) {
                            report.status.push(u32::from_le_bytes(*chunk));
                        }
                        report.frame = frame;
                    }
                }
                slot.buffer.unmap();
            }
            slot.ready.store(0, Ordering::Release);
            slot.phase = ReadbackPhase::Idle;
        }
    }
}

fn u32_bytes(words: &[u32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(words.len().max(1) * 4);
    if words.is_empty() {
        bytes.extend_from_slice(&0u32.to_le_bytes());
    } else {
        for &w in words {
            bytes.extend_from_slice(&w.to_le_bytes());
        }
    }
    bytes
}

fn pack_static_tables(device: &RenderDevice, tables: &ParticleTables) -> PackedStaticTables {
    let mut words = Vec::with_capacity(
        tables.defs.len()
            + tables.actions.len() * 4
            + tables.noise_perm.len()
            + tables.noise_grad.len() * 4,
    );
    words.extend_from_slice(&tables.defs);
    let actions_offset = words.len() as u32;
    for vec in &tables.actions {
        words.extend_from_slice(vec);
    }
    let noise_perm_offset = words.len() as u32;
    for &perm in &tables.noise_perm {
        words.push(perm as u32);
    }
    let noise_grad_offset = words.len() as u32;
    for grad in &tables.noise_grad {
        for &lane in grad {
            words.push(lane.to_bits());
        }
    }
    let bytes = u32_bytes(&words);
    let buffer = device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("noolith_particle_static_tables"),
        contents: &bytes,
        usage: BufferUsages::STORAGE,
    });
    PackedStaticTables {
        buffer,
        actions_offset,
        noise_perm_offset,
        noise_grad_offset,
    }
}

fn pack_collision_tables(
    device: &RenderDevice,
    regions: &ParticleCollisionTables,
) -> PackedCollisionTables {
    let mut words = Vec::with_capacity(
        regions.regions.len()
            + regions.cells.len() * 2
            + regions.cell_tris.len()
            + regions.tris.len() * 4,
    );
    words.extend_from_slice(&regions.regions);
    let cells_offset = words.len() as u32;
    for cell in &regions.cells {
        words.extend_from_slice(cell);
    }
    let cell_tris_offset = words.len() as u32;
    words.extend_from_slice(&regions.cell_tris);
    let tris_offset = words.len() as u32;
    for v in &regions.tris {
        for &lane in v {
            words.push(lane.to_bits());
        }
    }
    let bytes = u32_bytes(&words);
    let buffer = device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("noolith_particle_collision_tables"),
        contents: &bytes,
        usage: BufferUsages::STORAGE,
    });
    PackedCollisionTables {
        buffer,
        cells_offset,
        cell_tris_offset,
        tris_offset,
    }
}

fn init_gpu_particle_pipelines(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    pipeline_cache: Res<PipelineCache>,
) {
    let prep_layout = BindGroupLayoutDescriptor::new(
        "noolith_particles_prep",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                storage_buffer_read_only_sized(false, None),
                storage_buffer_read_only_sized(false, None),
                storage_buffer_sized(false, None),
                storage_buffer_sized(false, None),
                storage_buffer_sized(false, None),
                storage_buffer_sized(false, None),
                storage_buffer_sized(false, None),
                storage_buffer_sized(false, None),
                uniform_buffer::<PrepUniform>(false),
            ),
        ),
    );
    let sim_layout = BindGroupLayoutDescriptor::new(
        "noolith_particles_sim",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                storage_buffer_read_only_sized(false, None),
                storage_buffer_read_only_sized(false, None),
                storage_buffer_read_only_sized(false, None),
                storage_buffer_sized(false, None),
                storage_buffer_sized(false, None),
                storage_buffer_sized(false, None),
                storage_buffer_read_only_sized(false, None),
                storage_buffer_read_only_sized(false, None),
                texture_storage_2d(TextureFormat::Rgba32Float, StorageTextureAccess::WriteOnly),
                uniform_buffer::<SimUniform>(false),
            ),
        ),
    );

    let prep_shader = load_embedded_asset!(asset_server.as_ref(), "../shaders/particles_prep.wesl");
    let sim_shader = load_embedded_asset!(asset_server.as_ref(), "../shaders/particles_sim.wesl");

    let queue_entry = |label: &'static str,
                       layout: &BindGroupLayoutDescriptor,
                       shader: Handle<Shader>,
                       entry: &'static str| {
        pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(label.into()),
            layout: vec![layout.clone()],
            shader,
            entry_point: Some(entry.into()),
            ..default()
        })
    };

    commands.insert_resource(GpuParticlePipelines {
        write_cs: queue_entry(
            "noolith_particles_write",
            &prep_layout,
            prep_shader.clone(),
            "write_cs",
        ),
        player_cs: queue_entry(
            "noolith_particles_player",
            &prep_layout,
            prep_shader.clone(),
            "player_cs",
        ),
        player_finish_cs: queue_entry(
            "noolith_particles_player_finish",
            &prep_layout,
            prep_shader,
            "player_finish_cs",
        ),
        effect_main_cs: queue_entry(
            "noolith_particles_effect_main",
            &sim_layout,
            sim_shader.clone(),
            "effect_main_cs",
        ),
        effect_child_cs: queue_entry(
            "noolith_particles_effect_child",
            &sim_layout,
            sim_shader,
            "effect_child_cs",
        ),
        prep_layout,
        sim_layout,
    });
}

fn extract_gpu_particles(
    sim: Extract<Option<Res<GpuParticleSim>>>,
    mut extracted: ResMut<ExtractedSubmissions>,
) {
    extracted.items.clear();
    let Some(sim) = sim.as_ref() else {
        return;
    };
    extracted.epoch = sim.epoch;
    let mut outbound = sim.outbound.lock().unwrap_or_else(PoisonError::into_inner);
    extracted.items.append(&mut *outbound);
}

#[allow(clippy::too_many_arguments)]
fn run_gpu_particles(
    mut render_context: RenderContext,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
    pipeline_cache: Res<PipelineCache>,
    pipelines: Option<Res<GpuParticlePipelines>>,
    images: Res<RenderAssets<GpuImage>>,
    mut extracted: ResMut<ExtractedSubmissions>,
    mut state: ResMut<GpuParticleRenderState>,
) {
    state.poll_completed_readbacks();

    if extracted.epoch != 0 && state.epoch != extracted.epoch {
        state.epoch = extracted.epoch;
        state.pending.clear();
        state.static_tables = None;
        state.collision_tables = None;
    }
    for mut sub in extracted.items.drain(..) {
        if sub.epoch == state.epoch {
            // Upload static library and collision tables immediately on arrival so
            // shader compilation warmup never loses them.
            if let Some(ref tables) = sub.frame.tables.take() {
                state.static_tables = Some(pack_static_tables(&render_device, tables));
            }
            if let Some(ref regions) = sub.frame.regions.take() {
                state.collision_tables = Some(pack_collision_tables(&render_device, regions));
            }
            if state.pending.len() >= MAX_PENDING_FRAMES {
                state.pending.pop_front();
            }
            state.pending.push_back(sub);
        }
    }
    if state.pending.is_empty() {
        return;
    }

    let Some(pipelines) = pipelines else {
        return;
    };
    let (Some(write_pipe), Some(player_pipe), Some(finish_pipe), Some(main_pipe), Some(child_pipe)) = (
        pipeline_cache.get_compute_pipeline(pipelines.write_cs),
        pipeline_cache.get_compute_pipeline(pipelines.player_cs),
        pipeline_cache.get_compute_pipeline(pipelines.player_finish_cs),
        pipeline_cache.get_compute_pipeline(pipelines.effect_main_cs),
        pipeline_cache.get_compute_pipeline(pipelines.effect_child_cs),
    ) else {
        return;
    };

    let prep_layout = pipeline_cache.get_bind_group_layout(&pipelines.prep_layout);
    let sim_layout = pipeline_cache.get_bind_group_layout(&pipelines.sim_layout);

    while let Some(front) = state.pending.front() {
        let Some(target_image) = images.get(&front.target) else {
            // Wait until `PrepareAssets` has uploaded the `render_data` texture.
            break;
        };
        let sub = state.pending.pop_front().expect("checked front");
        let frame = &sub.frame;

        if state.static_tables.is_none() {
            continue;
        }
        if state.collision_tables.is_none() {
            state.collision_tables = Some(pack_collision_tables(
                &render_device,
                &ParticleCollisionTables::default(),
            ));
        }

        // Pack frame transient inputs (`writes`, `commands`, `effects`, `children`, `players`).
        let mut frame_words = Vec::with_capacity(
            frame.writes.len() * 4
                + frame.commands.len() * 4
                + frame.effects.len()
                + frame.children.len()
                + frame.players.len(),
        );
        for w in &frame.writes {
            frame_words.extend_from_slice(w);
        }
        let write_count = frame.writes.len() as u32;
        let commands_offset = frame_words.len() as u32;
        for c in &frame.commands {
            frame_words.extend_from_slice(c);
        }
        let command_count = (frame.commands.len() / 6) as u32;
        let effects_offset = frame_words.len() as u32;
        frame_words.extend_from_slice(&frame.effects);
        let effect_count = frame.effects.len() as u32;
        let children_offset = frame_words.len() as u32;
        frame_words.extend_from_slice(&frame.children);
        let child_count = frame.children.len() as u32;
        let players_offset = frame_words.len() as u32;
        frame_words.extend_from_slice(&frame.players);
        let player_list_count = frame.players.len() as u32;

        let frame_bytes = u32_bytes(&frame_words);
        let frame_buffer = render_device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("noolith_particle_frame_inputs"),
            contents: &frame_bytes,
            usage: BufferUsages::STORAGE,
        });

        let (
            emitters_buf,
            action_states_buf,
            particles_buf,
            players_buf,
            items_buf,
            pools_buf,
            status_buf,
        ) = {
            let state_ref = &mut *state;
            let encoder = render_context.command_encoder();
            let emitters = GrowableBuffer::ensure(
                &mut state_ref.emitters,
                &render_device,
                encoder,
                frame.emitters.saturating_mul(EMITTER_DWORDS),
                4,
                "noolith_particle_emitters",
            );
            let action_states = GrowableBuffer::ensure(
                &mut state_ref.action_states,
                &render_device,
                encoder,
                frame.action_states,
                4,
                "noolith_particle_action_states",
            );
            let particles = GrowableBuffer::ensure(
                &mut state_ref.particles,
                &render_device,
                encoder,
                frame.slots.saturating_mul(PARTICLE_VECS),
                16,
                "noolith_particles",
            );
            let players = GrowableBuffer::ensure(
                &mut state_ref.players,
                &render_device,
                encoder,
                frame.player_records.saturating_mul(PLAYER_DWORDS),
                4,
                "noolith_particle_players",
            );
            let items = GrowableBuffer::ensure(
                &mut state_ref.items,
                &render_device,
                encoder,
                frame.items.saturating_mul(ITEM_DWORDS),
                4,
                "noolith_particle_items",
            );
            let pools = GrowableBuffer::ensure(
                &mut state_ref.pools,
                &render_device,
                encoder,
                frame.pools.saturating_mul(POOL_DWORDS),
                4,
                "noolith_particle_pools",
            );
            let status = GrowableBuffer::ensure(
                &mut state_ref.status,
                &render_device,
                encoder,
                frame.player_records,
                4,
                "noolith_particle_status",
            );
            (
                emitters,
                action_states,
                particles,
                players,
                items,
                pools,
                status,
            )
        };

        let static_tables = state.static_tables.as_ref().expect("static tables ready");
        let collision_tables = state
            .collision_tables
            .as_ref()
            .expect("collision tables ready");

        let mut prep_uniform = UniformBuffer::from(PrepUniform {
            actions_offset: static_tables.actions_offset,
            write_count,
            commands_offset,
            command_count,
            players_offset,
            player_list_count,
            _pad0: 0,
            _pad1: 0,
        });
        prep_uniform.write_buffer(&render_device, &render_queue);

        let mut sim_uniform = UniformBuffer::from(SimUniform {
            actions_offset: static_tables.actions_offset,
            noise_perm_offset: static_tables.noise_perm_offset,
            noise_grad_offset: static_tables.noise_grad_offset,
            cells_offset: collision_tables.cells_offset,
            cell_tris_offset: collision_tables.cell_tris_offset,
            tris_offset: collision_tables.tris_offset,
            effects_offset,
            effect_count,
            children_offset,
            child_count,
            force_render: u32::from(frame.force_render),
            _pad0: 0,
        });
        sim_uniform.write_buffer(&render_device, &render_queue);

        let prep_group = render_device.create_bind_group(
            "noolith_particles_prep",
            &prep_layout,
            &BindGroupEntries::sequential((
                static_tables.buffer.as_entire_binding(),
                frame_buffer.as_entire_binding(),
                emitters_buf.as_entire_binding(),
                action_states_buf.as_entire_binding(),
                players_buf.as_entire_binding(),
                items_buf.as_entire_binding(),
                pools_buf.as_entire_binding(),
                status_buf.as_entire_binding(),
                &prep_uniform,
            )),
        );

        let sim_group = render_device.create_bind_group(
            "noolith_particles_sim",
            &sim_layout,
            &BindGroupEntries::sequential((
                static_tables.buffer.as_entire_binding(),
                collision_tables.buffer.as_entire_binding(),
                frame_buffer.as_entire_binding(),
                emitters_buf.as_entire_binding(),
                action_states_buf.as_entire_binding(),
                particles_buf.as_entire_binding(),
                items_buf.as_entire_binding(),
                pools_buf.as_entire_binding(),
                &target_image.texture_view,
                &sim_uniform,
            )),
        );

        {
            let mut pass =
                render_context
                    .command_encoder()
                    .begin_compute_pass(&ComputePassDescriptor {
                        label: Some("noolith_particles"),
                        timestamp_writes: None,
                    });
            if write_count > 0 {
                pass.set_pipeline(write_pipe);
                pass.set_bind_group(0, &prep_group, &[]);
                pass.dispatch_workgroups(write_count.div_ceil(64), 1, 1);
            }
            if command_count > 0 {
                pass.set_pipeline(player_pipe);
                pass.set_bind_group(0, &prep_group, &[]);
                pass.dispatch_workgroups(command_count.div_ceil(64), 1, 1);
            }
            if effect_count > 0 {
                pass.set_pipeline(main_pipe);
                pass.set_bind_group(0, &sim_group, &[]);
                pass.dispatch_workgroups(
                    effect_count.min(65_535),
                    effect_count.div_ceil(65_535),
                    1,
                );
            }
            if child_count > 0 {
                pass.set_pipeline(child_pipe);
                pass.set_bind_group(0, &sim_group, &[]);
                pass.dispatch_workgroups(child_count.min(65_535), child_count.div_ceil(65_535), 1);
            }
            if player_list_count > 0 {
                pass.set_pipeline(finish_pipe);
                pass.set_bind_group(0, &prep_group, &[]);
                pass.dispatch_workgroups(player_list_count.div_ceil(64), 1, 1);
            }
        }

        // Copy `status` into the next idle readback staging buffer if all pending frames
        // for this render tick have now run.
        if state.pending.is_empty() && frame.player_records > 0 {
            let slot_idx = state.next_readback;
            let can_use = state.readbacks[slot_idx]
                .as_ref()
                .is_none_or(|s| s.phase == ReadbackPhase::Idle);
            if can_use {
                let needed_elems = frame.player_records;
                let recreate = state.readbacks[slot_idx]
                    .as_ref()
                    .is_none_or(|s| s.capacity_elems < needed_elems);
                if recreate {
                    let cap = needed_elems.max(256).next_power_of_two();
                    let staging = render_device.create_buffer(&BufferDescriptor {
                        label: Some("noolith_particle_status_readback"),
                        size: u64::from(cap) * 4,
                        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
                    state.readbacks[slot_idx] = Some(ReadbackSlot {
                        buffer: staging,
                        capacity_elems: cap,
                        phase: ReadbackPhase::Idle,
                        ready: Arc::new(AtomicU8::new(0)),
                    });
                }
                let slot = state.readbacks[slot_idx].as_mut().expect("created above");
                render_context.command_encoder().copy_buffer_to_buffer(
                    &status_buf,
                    0,
                    &slot.buffer,
                    0,
                    u64::from(needed_elems) * 4,
                );
                slot.phase = ReadbackPhase::Copied {
                    epoch: sub.epoch,
                    frame: frame.frame,
                    count: needed_elems,
                };
                state.next_readback = (slot_idx + 1) % READBACK_SLOTS;
            }
        }
    }
}

/// Runs in `RenderSystems::Cleanup` after `RenderGraph` command buffers have
/// been submitted to `RenderQueue`, so `map_async` never races an unsubmitted
/// `copy_buffer_to_buffer`.
fn map_gpu_particle_readbacks(mut state: ResMut<GpuParticleRenderState>) {
    for slot in state.readbacks.iter_mut().flatten() {
        let ReadbackPhase::Copied {
            epoch,
            frame,
            count,
        } = slot.phase
        else {
            continue;
        };
        let bytes = u64::from(count) * 4;
        let ready = slot.ready.clone();
        slot.ready.store(0, Ordering::Release);
        slot.phase = ReadbackPhase::Mapping {
            epoch,
            frame,
            count,
        };
        slot.buffer
            .slice(..bytes)
            .map_async(MapMode::Read, move |res| {
                ready.store(if res.is_ok() { 1 } else { 2 }, Ordering::Release);
            });
    }
    state.poll_completed_readbacks();
}
