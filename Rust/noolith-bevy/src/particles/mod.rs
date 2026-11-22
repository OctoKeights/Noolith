//! The games' particle effects (`particles.xr`) in Bevy: the port of
//! `UNoolithParticleSubsystem` and `ANoolithParticles` (`NoolithParticles.cpp`,
//! on the `unreal-last` branch), `FNoolithGpuParticles` (`NoolithGpuParticles.cpp`),
//! and sprite materials from `NoolithMaterialBuilder.cpp` (`M_NoolithParticle`,
//! `M_NoolithParticleAdd`, `M_NoolithGpuParticle`, `M_NoolithGpuParticleAdd`).
//!
//! Particle sprites are unlit two-sided quads (`NotShadowCaster`, no
//! `RaytracingMesh3d` so Solari never traces them as solid cards), drawn with
//! premultiplied alpha for both normal alpha-blended (`particles\blend`) and
//! additive (`particles\add`, `particles\alpha_add`) shaders; heat-haze
//! distortion effects (`distort`) are left out. Effects simulate on the GPU
//! (`particles/gpu.rs`, `shaders/particles_sim.wesl`) when
//! `noolith.GpuParticles` is on and the render device supports compute shaders,
//! falling back to the CPU simulator (`noolith_data::particles::ParticlePlayer`)
//! otherwise. Effects pause and hide when `noolith.Particles` is off, while the
//! game is paused, or beyond `noolith.ParticleDistance` from the camera;
//! one-shot effects despawn once finished, while `level.ps_static` effects
//! (`keep = true`) stay silent in place as X-Ray leaves them.

pub mod gpu;

use std::collections::HashMap;
use std::f32::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bevy::asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path};
use bevy::camera::visibility::{NoFrustumCulling, VisibilitySystems};
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;

use noolith_data::level_spawn::StaticParticle;
use noolith_data::particles::{PVec, ParticleLibrary, ParticlePlayer};
use noolith_data::particles_gpu::{
    CMD_ON_FRAME, CMD_PLAY, CMD_STOP, CMD_STOP_DEFERRED, CMD_UPDATE_PARENT,
    ParticleCollisionRegion, ParticlePlayerLayout, region_ray_pick,
};
use noolith_data::texture::read_ntex;
use noolith_game::particles::{
    FrameClock, INITIAL_PLAY_MS, REGION_HALF_HEIGHT, REGION_HALF_SIZE, REGION_REFRESH, SpriteBatch,
    SpriteLook, collides, position_seed, quad_indices, read_library, sprite_look,
};

use crate::game_menu::GameMenu;
use crate::game_ui::GamePaused;
use crate::level::{LevelPart, SUN_LUX};
use crate::loading::LevelChoice;
use crate::shell::Shell;
use crate::sound::LevelSurfaces;
use crate::{AppState, space, textures};

use self::gpu::{GpuParticleSim, GpuParticlesPlugin, GpuParticlesSupported};

pub const FLAG_ADDITIVE: u32 = 1;
pub const FLAG_USE_ALPHA: u32 = 2;
pub const FLAG_GPU: u32 = 4;

const SKY_LUMINANCE: f32 = SUN_LUX / PI;

/// Uniform parameters read by `shaders/particle.wesl`.
#[derive(Clone, Copy, Debug, Default, ShaderType, Reflect)]
pub struct ParticleUniform {
    pub luminance: f32,
    pub flags: u32,
    pub slot_base: u32,
    pub _pad: u32,
}

/// Unlit two-sided particle sprite material (`M_NoolithParticle` /
/// `M_NoolithParticleAdd` / `M_NoolithGpuParticle`).
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, Default)]
pub struct ParticleMaterial {
    #[uniform(0)]
    pub uniform: ParticleUniform,
    #[texture(1)]
    #[sampler(2)]
    pub base_texture: Option<Handle<Image>>,
    #[texture(3, sample_type = "float", filterable = false)]
    pub render_data: Option<Handle<Image>>,
}

impl Material for ParticleMaterial {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("../shaders/particle.wesl"))
                .with_source("embedded"),
        )
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("../shaders/particle.wesl"))
                .with_source("embedded"),
        )
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// Static level particles read from `levels/<name>/level.ps_static`, spawned on
/// entering `AppState::Playing`.
#[derive(Resource)]
pub struct LevelStaticParticles(pub Vec<StaticParticle>);

/// Requests playing a named particle effect or group (`ANoolithParticles::Play`).
#[derive(Message, Clone, Debug)]
pub struct PlayParticles {
    pub effect: String,
    pub transform: Transform,
    /// Static level effects stay (hidden) after finishing rather than despawning.
    pub keep: bool,
    /// Optional target whose `GlobalTransform` this emitter follows each frame.
    pub follow: Option<Entity>,
    /// Optional caller-spawned entity to host the effect so the caller can move,
    /// stop or despawn it directly.
    pub entity: Option<Entity>,
    /// Optional script `particles_object` handle to notify when a one-shot ends.
    pub script_handle: Option<u32>,
}

impl PlayParticles {
    pub fn at(effect: &str, transform: Transform) -> Self {
        PlayParticles {
            effect: effect.to_owned(),
            transform,
            keep: false,
            follow: None,
            entity: None,
            script_handle: None,
        }
    }
}

/// Stops an active particle entity (`ANoolithParticles::Stop`). With
/// `deferred = true`, already-emitted particles live out their lifetime before
/// the entity despawns.
#[derive(Message, Clone, Copy, Debug)]
pub struct StopParticles {
    pub entity: Entity,
    pub deferred: bool,
}

/// Emitted when an effect carrying a `script_handle` finishes naturally.
#[derive(Message, Clone, Copy, Debug)]
pub struct ScriptParticleFinished(pub u32);

type CachedLibrary = Option<(PathBuf, Option<Arc<ParticleLibrary>>)>;

/// Shared cache of parsed `particles.xr` libraries across level loads and the
/// script host.
#[derive(Resource, Default, Clone)]
pub struct ParticleCache {
    inner: Arc<Mutex<CachedLibrary>>,
}

impl ParticleCache {
    pub fn get(&self, game_dir: &Path) -> Option<Arc<ParticleLibrary>> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((cached_dir, cached_lib)) = guard.as_ref()
            && cached_dir == game_dir
        {
            return cached_lib.clone();
        }
        let loaded = match read_library(game_dir) {
            Ok(lib) => {
                info!(
                    "Noolith: particles.xr: {} effects, {} groups",
                    lib.effect_count(),
                    lib.group_count()
                );
                Some(Arc::new(lib))
            }
            Err(problem) => {
                debug!("Noolith: no particles.xr ({problem})");
                None
            }
        };
        *guard = Some((game_dir.to_path_buf(), loaded.clone()));
        loaded
    }

    /// Looks up or initializes the game's `ParticleLibrary` from a `&mut World`
    /// (for `scripts.rs` host setup).
    pub fn of(world: &mut World, game_dir: &Path) -> Option<Arc<ParticleLibrary>> {
        let cache = world.get_resource_or_init::<ParticleCache>().clone();
        cache.get(game_dir)
    }

    /// Clears the cached `particles.xr` library (`noolith.ClearCache`).
    pub fn clear(&self) {
        *self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }
}

/// Cached particle `.ntex` textures, static GPU quad-pool meshes, and CPU
/// `ParticleMaterial` handles for the current game.
#[derive(Resource, Default)]
pub struct ParticleAssets {
    game_dir: PathBuf,
    textures: HashMap<String, Option<Handle<Image>>>,
    cpu_materials: HashMap<SpriteLook, Handle<ParticleMaterial>>,
    quad_meshes: HashMap<u32, Handle<Mesh>>,
}

impl ParticleAssets {
    fn reset_if_needed(&mut self, game_dir: &Path) {
        if self.game_dir != game_dir {
            self.game_dir = game_dir.to_path_buf();
            self.textures.clear();
            self.cpu_materials.clear();
        }
    }

    /// Releases cached particle textures and materials (`noolith.ClearCache`).
    pub fn clear(&mut self) {
        self.game_dir.clear();
        self.textures.clear();
        self.cpu_materials.clear();
        self.quad_meshes.clear();
    }

    pub fn texture(
        &mut self,
        game_dir: &Path,
        key: &str,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        self.reset_if_needed(game_dir);
        if let Some(found) = self.textures.get(key) {
            return found.clone();
        }
        let path = game_dir.join(format!("{key}.ntex"));
        let handle = fs::read(&path)
            .ok()
            .and_then(|bytes| read_ntex(&bytes).ok())
            .and_then(textures::image)
            .map(|image| images.add(image));
        if handle.is_none() {
            debug!("Noolith: particle texture {key} not found");
        }
        self.textures.insert(key.to_owned(), handle.clone());
        handle
    }

    fn cpu_material(
        &mut self,
        game_dir: &Path,
        look: &SpriteLook,
        images: &mut Assets<Image>,
        materials: &mut Assets<ParticleMaterial>,
    ) -> Handle<ParticleMaterial> {
        self.reset_if_needed(game_dir);
        if let Some(found) = self.cpu_materials.get(look) {
            return found.clone();
        }
        let base_texture = self.texture(game_dir, &look.texture_key, images);
        let mut flags = 0;
        if look.additive {
            flags |= FLAG_ADDITIVE;
        }
        if look.use_alpha {
            flags |= FLAG_USE_ALPHA;
        }
        let handle = materials.add(ParticleMaterial {
            uniform: ParticleUniform {
                luminance: SKY_LUMINANCE,
                flags,
                slot_base: 0,
                _pad: 0,
            },
            base_texture,
            render_data: None,
        });
        self.cpu_materials.insert(look.clone(), handle.clone());
        handle
    }

    fn gpu_material(
        &mut self,
        game_dir: &Path,
        look: &SpriteLook,
        slot_base: u32,
        render_data: Handle<Image>,
        images: &mut Assets<Image>,
        materials: &mut Assets<ParticleMaterial>,
    ) -> Handle<ParticleMaterial> {
        let base_texture = self.texture(game_dir, &look.texture_key, images);
        let mut flags = FLAG_GPU;
        if look.additive {
            flags |= FLAG_ADDITIVE;
        }
        if look.use_alpha {
            flags |= FLAG_USE_ALPHA;
        }
        materials.add(ParticleMaterial {
            uniform: ParticleUniform {
                luminance: SKY_LUMINANCE,
                flags,
                slot_base,
                _pad: 0,
            },
            base_texture,
            render_data: Some(render_data),
        })
    }

    /// Static power-of-two quad pool mesh (`UNoolithParticleSubsystem::GetQuadMesh`)
    /// encoding `(corner, quad_index)` in `ATTRIBUTE_UV_0`.
    fn quad_mesh(&mut self, quads: u32, meshes: &mut Assets<Mesh>) -> Handle<Mesh> {
        let count = quads.max(16).next_power_of_two();
        if let Some(found) = self.quad_meshes.get(&count) {
            return found.clone();
        }
        let verts = (count as usize) * 4;
        let normals = vec![[0.0f32, 1.0, 0.0]; verts];
        let colors = vec![[1.0f32, 1.0, 1.0, 1.0]; verts];
        let mut positions = Vec::with_capacity(verts);
        let mut uvs = Vec::with_capacity(verts);
        let r = 100.0f32;
        for q in 0..count {
            for c in 0..4u32 {
                positions.push([
                    if c & 1 != 0 { r } else { -r },
                    if c & 2 != 0 { r } else { -r },
                    if q & 1 != 0 { r } else { -r },
                ]);
                uvs.push([c as f32, q as f32]);
            }
        }
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
            .with_inserted_indices(Indices::U32(quad_indices(count as usize)));
        mesh.enable_raytracing = false;
        let handle = meshes.add(mesh);
        self.quad_meshes.insert(count, handle.clone());
        handle
    }
}

/// One sprite draw section belonging to a `CpuParticleEffect`.
struct CpuSection {
    def_name: String,
    entity: Option<Entity>,
    mesh: Option<Handle<Mesh>>,
    material: Option<Handle<ParticleMaterial>>,
    quad_capacity: usize,
    batch: SpriteBatch,
}

/// An active particle effect or group simulated on the CPU
/// (`ANoolithParticles` CPU path).
#[derive(Component)]
struct CpuParticleEffect {
    player: ParticlePlayer,
    clock: FrameClock,
    just_started: bool,
    keep: bool,
    finished: bool,
    hidden: bool,
    follow: Option<Entity>,
    script_handle: Option<u32>,
    applied_matrix: [f32; 16],
    applied_pos: Vec3,
    collides: bool,
    region_centre: Option<[f32; 3]>,
    sections: Vec<CpuSection>,
}

impl CpuParticleEffect {
    fn despawn_sections(&mut self, commands: &mut Commands) {
        for section in &mut self.sections {
            if let Some(entity) = section.entity.take() {
                commands.entity(entity).try_despawn();
            }
        }
    }
}

/// One static quad-pool draw section belonging to a `GpuParticleEffect`.
struct GpuSection {
    entity: Entity,
    material: Handle<ParticleMaterial>,
}

/// An active particle effect or group simulated on the GPU
/// (`ANoolithParticles` GPU path).
#[derive(Component)]
struct GpuParticleEffect {
    layout: ParticlePlayerLayout,
    clock: FrameClock,
    just_started: bool,
    frames_played: u32,
    keep: bool,
    finished: bool,
    hidden: bool,
    follow: Option<Entity>,
    script_handle: Option<u32>,
    applied_matrix: [f32; 16],
    applied_pos: Vec3,
    region_centre: Option<[f32; 3]>,
    sections: Vec<GpuSection>,
}

impl GpuParticleEffect {
    fn despawn_sections(&mut self, commands: &mut Commands) {
        for section in self.sections.drain(..) {
            commands.entity(section.entity).try_despawn();
        }
    }
}

/// System set for particle spawning and simulation in `PostUpdate`.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParticlesSystems;

pub struct ParticlesPlugin;

impl Plugin for ParticlesPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "../shaders/particle.wesl");
        app.add_plugins((
            MaterialPlugin::<ParticleMaterial>::default(),
            GpuParticlesPlugin,
        ))
        .init_resource::<ParticleCache>()
        .init_resource::<ParticleAssets>()
        .add_message::<PlayParticles>()
        .add_message::<StopParticles>()
        .add_message::<ScriptParticleFinished>()
        .add_systems(
            OnExit(AppState::Playing),
            (cleanup_particles, |mut commands: Commands| {
                commands.remove_resource::<LevelStaticParticles>();
            }),
        )
        .add_systems(
            PostUpdate,
            (
                spawn_level_particles,
                start_particles,
                stop_particles,
                follow_targets,
                tick_cpu_particles,
                tick_gpu_particles,
                reap_dropped_gpu_players,
                flush_gpu_particles,
            )
                .chain()
                .in_set(ParticlesSystems)
                .after(TransformSystems::Propagate)
                .before(VisibilitySystems::VisibilityPropagate)
                .run_if(in_state(AppState::Playing)),
        );
    }
}

fn cleanup_particles(
    mut commands: Commands,
    mut cpu_effects: Query<(Entity, &mut CpuParticleEffect)>,
    mut gpu_effects: Query<(Entity, &mut GpuParticleEffect)>,
    mut gpu_sim: ResMut<GpuParticleSim>,
) {
    for (entity, mut effect) in &mut cpu_effects {
        effect.despawn_sections(&mut commands);
        commands.entity(entity).try_despawn();
    }
    for (entity, mut effect) in &mut gpu_effects {
        effect.despawn_sections(&mut commands);
        commands.entity(entity).try_despawn();
    }
    for (_, (_, sections)) in gpu_sim.live_players.drain() {
        for sec in sections {
            commands.entity(sec).try_despawn();
        }
    }
    gpu_sim.reset();
}

/// Queues static level particles (`level.ps_static`) once a level is entered.
fn spawn_level_particles(
    mut commands: Commands,
    statics: Option<Res<LevelStaticParticles>>,
    mut play: MessageWriter<PlayParticles>,
) {
    let Some(statics) = statics else {
        return;
    };
    let count = statics.0.len();
    for item in &statics.0 {
        if item.effect.is_empty() {
            continue;
        }
        play.write(PlayParticles {
            effect: item.effect.clone(),
            transform: space::instance(&item.transform),
            keep: true,
            follow: None,
            entity: None,
            script_handle: None,
        });
    }
    if count > 0 {
        info!("Noolith: {count} static particle effects");
    }
    commands.remove_resource::<LevelStaticParticles>();
}

fn gather_region(surfaces: &mut LevelSurfaces, xray_pos: [f32; 3]) -> ParticleCollisionRegion {
    surfaces
        .surfaces()
        .gather_particle_region(xray_pos, REGION_HALF_SIZE, REGION_HALF_HEIGHT)
}

fn bind_cpu_region(
    player: &mut ParticlePlayer,
    surfaces: &mut LevelSurfaces,
    xray_pos: [f32; 3],
) -> [f32; 3] {
    let region: Arc<ParticleCollisionRegion> = Arc::new(gather_region(surfaces, xray_pos));
    player.set_ray_pick(Some(Arc::new(move |start: PVec, dir: PVec, range: f32| {
        region_ray_pick(&region, start, dir, range)
    })));
    xray_pos
}

/// Starts requested particle effects (`PlayParticles`), preferring the GPU
/// compute simulation when `noolith.GpuParticles` is enabled and supported.
#[allow(clippy::too_many_arguments)]
fn start_particles(
    mut commands: Commands,
    choice: Option<Res<LevelChoice>>,
    shell: Res<Shell>,
    gpu_supported: Res<GpuParticlesSupported>,
    cache: Res<ParticleCache>,
    mut gpu_sim: ResMut<GpuParticleSim>,
    mut particle_assets: ResMut<ParticleAssets>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ParticleMaterial>>,
    mut surfaces: Option<ResMut<LevelSurfaces>>,
    mut requests: MessageReader<PlayParticles>,
    mut finished_scripts: MessageWriter<ScriptParticleFinished>,
    transforms: Query<&GlobalTransform>,
) {
    let Some(choice) = choice else {
        requests.clear();
        return;
    };
    let requests_vec: Vec<PlayParticles> = requests.read().cloned().collect();
    if requests_vec.is_empty() {
        return;
    }
    let Some(library) = cache.get(&choice.game_dir) else {
        for req in requests_vec {
            if let Some(handle) = req.script_handle {
                finished_scripts.write(ScriptParticleFinished(handle));
            }
            if let Some(entity) = req.entity
                && !req.keep
            {
                commands.entity(entity).try_despawn();
            }
        }
        return;
    };

    let use_gpu = gpu_supported.0 && shell.settings.is_on("noolith.GpuParticles");
    if use_gpu {
        gpu_sim.gpu.set_library(Some(library.clone()));
    }

    for req in requests_vec {
        if req.effect.is_empty() {
            continue;
        }
        let initial_transform = req
            .follow
            .and_then(|target| transforms.get(target).ok().copied())
            .unwrap_or_else(|| GlobalTransform::from(req.transform));
        let local_transform = initial_transform.compute_transform();
        let xray_pos = space::xray_position(initial_transform.translation());
        let seed = position_seed(xray_pos);
        let matrix = space::to_xray_matrix(&initial_transform);

        if use_gpu && let Some(layout) = gpu_sim.gpu.create_player(&req.effect, seed) {
            let (data_handle, _) = gpu_sim.ensure_render_data(&mut images);
            let mut sections = Vec::with_capacity(layout.batches.len());
            let mut section_entities = Vec::with_capacity(layout.batches.len());
            for batch in &layout.batches {
                let def = library.effect_at(batch.def as usize);
                let Some(look) = sprite_look(def) else {
                    continue;
                };
                let mat_handle = particle_assets.gpu_material(
                    &choice.game_dir,
                    &look,
                    batch.slot_first,
                    data_handle.clone(),
                    &mut images,
                    &mut materials,
                );
                let mesh_handle = particle_assets.quad_mesh(batch.slots, &mut meshes);
                let sec_entity = commands
                    .spawn((
                        Mesh3d(mesh_handle),
                        MeshMaterial3d(mat_handle.clone()),
                        Transform::IDENTITY,
                        Visibility::Hidden,
                        NotShadowCaster,
                        NoFrustumCulling,
                        DespawnOnExit(AppState::Playing),
                    ))
                    .id();
                section_entities.push(sec_entity);
                sections.push(GpuSection {
                    entity: sec_entity,
                    material: mat_handle,
                });
            }

            gpu_sim.gpu.command(
                layout.player,
                CMD_UPDATE_PARENT | CMD_PLAY | CMD_ON_FRAME,
                INITIAL_PLAY_MS,
                &matrix,
                [0.0; 3],
            );
            let region_centre = if layout.collides {
                surfaces.as_deref_mut().map(|s| {
                    let region = gather_region(s, xray_pos);
                    gpu_sim.gpu.set_region(layout.player, Some(region));
                    xray_pos
                })
            } else {
                None
            };

            let player_id = layout.player;
            let component = GpuParticleEffect {
                layout,
                clock: FrameClock::default(),
                just_started: true,
                frames_played: 0,
                keep: req.keep,
                finished: false,
                hidden: true,
                follow: req.follow,
                script_handle: req.script_handle,
                applied_matrix: matrix,
                applied_pos: initial_transform.translation(),
                region_centre,
                sections,
            };
            let host_entity = match req.entity {
                Some(entity) => {
                    commands.entity(entity).try_insert((
                        local_transform,
                        initial_transform,
                        component,
                        DespawnOnExit(AppState::Playing),
                    ));
                    entity
                }
                None => commands
                    .spawn((
                        local_transform,
                        initial_transform,
                        component,
                        DespawnOnExit(AppState::Playing),
                    ))
                    .id(),
            };
            gpu_sim
                .live_players
                .insert(host_entity, (player_id, section_entities));
            continue;
        }

        // CPU fallback (`ANoolithParticles::PlayCpu`).
        let mut player = ParticlePlayer::default();
        if !player.create(&library, &req.effect, seed) {
            debug!("Noolith: no particle effect or group {}", req.effect);
            if let Some(handle) = req.script_handle {
                finished_scripts.write(ScriptParticleFinished(handle));
            }
            if let Some(entity) = req.entity
                && !req.keep
            {
                commands.entity(entity).try_despawn();
            }
            continue;
        }

        let effect_collides = collides(&library, &req.effect);
        let region_centre = if effect_collides {
            surfaces
                .as_deref_mut()
                .map(|s| bind_cpu_region(&mut player, s, xray_pos))
        } else {
            None
        };

        player.update_parent(&matrix, PVec::default());
        player.play(); // steps the initial 33 ms immediately, as CParticlesObject::Play

        let component = CpuParticleEffect {
            player,
            clock: FrameClock::default(),
            just_started: true,
            keep: req.keep,
            finished: false,
            hidden: false,
            follow: req.follow,
            script_handle: req.script_handle,
            applied_matrix: matrix,
            applied_pos: initial_transform.translation(),
            collides: effect_collides,
            region_centre,
            sections: Vec::new(),
        };

        match req.entity {
            Some(entity) => {
                commands.entity(entity).try_insert((
                    local_transform,
                    initial_transform,
                    component,
                    DespawnOnExit(AppState::Playing),
                ));
            }
            None => {
                commands.spawn((
                    local_transform,
                    initial_transform,
                    component,
                    DespawnOnExit(AppState::Playing),
                ));
            }
        }
    }
}

/// Applies `StopParticles` messages to active CPU and GPU effects.
fn stop_particles(
    mut commands: Commands,
    mut stops: MessageReader<StopParticles>,
    mut cpu_effects: Query<&mut CpuParticleEffect>,
    mut gpu_effects: Query<(&GlobalTransform, &mut GpuParticleEffect)>,
    mut visibilities: Query<&mut Visibility>,
    mut gpu_sim: ResMut<GpuParticleSim>,
) {
    for stop in stops.read() {
        if let Ok(mut effect) = cpu_effects.get_mut(stop.entity) {
            effect.player.stop(stop.deferred);
            if !stop.deferred && !effect.keep {
                effect.despawn_sections(&mut commands);
                commands.entity(stop.entity).try_despawn();
            }
        } else if let Ok((global, mut effect)) = gpu_effects.get_mut(stop.entity) {
            if !stop.deferred && !effect.keep {
                gpu_sim.gpu.destroy_player(effect.layout.player);
                gpu_sim.live_players.remove(&stop.entity);
                effect.despawn_sections(&mut commands);
                commands.entity(stop.entity).try_despawn();
            } else {
                let matrix = space::to_xray_matrix(global);
                let ops = CMD_STOP | if stop.deferred { CMD_STOP_DEFERRED } else { 0 };
                gpu_sim
                    .gpu
                    .command(effect.layout.player, ops, 0, &matrix, [0.0; 3]);
                if !stop.deferred {
                    effect.finished = true;
                    effect.hidden = true;
                    set_gpu_sections_visibility(&effect.sections, &mut visibilities, true);
                }
            }
        } else if !stop.deferred {
            commands.entity(stop.entity).try_despawn();
        }
    }
}

/// Moves followed particle emitters to their target entity's current
/// `GlobalTransform` (or stops them deferred if the target despawned).
fn follow_targets(
    mut cpu_effects: Query<
        (&mut Transform, &mut GlobalTransform, &mut CpuParticleEffect),
        Without<GpuParticleEffect>,
    >,
    mut gpu_effects: Query<
        (&mut Transform, &mut GlobalTransform, &mut GpuParticleEffect),
        Without<CpuParticleEffect>,
    >,
    targets: Query<&GlobalTransform, (Without<CpuParticleEffect>, Without<GpuParticleEffect>)>,
    mut gpu_sim: ResMut<GpuParticleSim>,
) {
    for (mut local, mut global, mut effect) in &mut cpu_effects {
        let Some(target) = effect.follow else {
            continue;
        };
        match targets.get(target) {
            Ok(&target_global) => {
                *global = target_global;
                *local = target_global.compute_transform();
            }
            Err(_) => {
                effect.follow = None;
                effect.player.stop(true);
            }
        }
    }
    for (mut local, mut global, mut effect) in &mut gpu_effects {
        let Some(target) = effect.follow else {
            continue;
        };
        match targets.get(target) {
            Ok(&target_global) => {
                *global = target_global;
                *local = target_global.compute_transform();
            }
            Err(_) => {
                effect.follow = None;
                let matrix = space::to_xray_matrix(&global);
                gpu_sim.gpu.command(
                    effect.layout.player,
                    CMD_STOP | CMD_STOP_DEFERRED,
                    0,
                    &matrix,
                    [0.0; 3],
                );
            }
        }
    }
}

fn set_sections_visibility(
    sections: &[CpuSection],
    visibilities: &mut Query<&mut Visibility>,
    hidden: bool,
) {
    let wanted = if hidden {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for section in sections {
        if let Some(entity) = section.entity
            && let Ok(mut vis) = visibilities.get_mut(entity)
        {
            vis.set_if_neq(wanted);
        }
    }
}

fn set_gpu_sections_visibility(
    sections: &[GpuSection],
    visibilities: &mut Query<&mut Visibility>,
    hidden: bool,
) {
    let wanted = if hidden {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for section in sections {
        if let Ok(mut vis) = visibilities.get_mut(section.entity) {
            vis.set_if_neq(wanted);
        }
    }
}

/// Advances CPU particle simulations and updates their world-space billboard
/// sprite meshes (`ANoolithParticles::TickCpu` and `DrawCpu`).
#[allow(clippy::too_many_arguments)]
fn tick_cpu_particles(
    mut commands: Commands,
    time: Res<Time>,
    choice: Option<Res<LevelChoice>>,
    shell: Res<Shell>,
    menu: Option<Res<GameMenu>>,
    paused: Option<Res<GamePaused>>,
    mut surfaces: Option<ResMut<LevelSurfaces>>,
    mut particle_assets: ResMut<ParticleAssets>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ParticleMaterial>>,
    cameras: Query<&GlobalTransform, (With<Camera3d>, With<LevelPart>)>,
    mut effects: Query<(Entity, &GlobalTransform, &mut CpuParticleEffect)>,
    mut visibilities: Query<&mut Visibility>,
    mut finished_scripts: MessageWriter<ScriptParticleFinished>,
) {
    let Some(choice) = choice else {
        return;
    };
    let show = shell.settings.is_on("noolith.Particles");
    let max_dist = shell.settings.get("noolith.ParticleDistance");
    let max_dist_sq = max_dist * max_dist;
    let game_paused = menu.is_some_and(|m| m.open) || paused.is_some_and(|p| p.0);

    let camera = cameras.iter().next().copied();
    let (cam_pos, cam_right, cam_up, cam_fwd) = match camera {
        Some(cam) => {
            let t = cam.compute_transform();
            (
                Some(t.translation),
                space::to_xray_direction(*t.right()),
                space::to_xray_direction(*t.up()),
                space::to_xray_direction(*t.forward()),
            )
        }
        None => (None, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
    };

    let dt = time.delta_secs();
    for (entity, global, mut effect) in &mut effects {
        if effect.finished {
            continue;
        }
        let started_now = std::mem::replace(&mut effect.just_started, false);
        let pos = global.translation();
        let near = cam_pos.is_none_or(|eye| eye.distance_squared(pos) <= max_dist_sq);
        let hidden = !show || !near;
        if effect.hidden != hidden {
            effect.hidden = hidden;
            set_sections_visibility(&effect.sections, &mut visibilities, hidden);
        }
        if hidden {
            continue;
        }

        if !game_paused && !started_now {
            let matrix = space::to_xray_matrix(global);
            if matrix != effect.applied_matrix {
                let vel = if dt > 1e-6 {
                    let delta = (pos - effect.applied_pos) / dt;
                    let v = space::to_xray_direction(delta);
                    PVec::new(v[0], v[1], v[2])
                } else {
                    PVec::default()
                };
                effect.applied_matrix = matrix;
                effect.applied_pos = pos;
                effect.player.update_parent(&matrix, vel);

                if effect.collides
                    && let Some(surfaces) = surfaces.as_deref_mut()
                {
                    let xray_pos = space::xray_position(pos);
                    let refresh = effect.region_centre.is_none_or(|c| {
                        let dx = xray_pos[0] - c[0];
                        let dy = xray_pos[1] - c[1];
                        let dz = xray_pos[2] - c[2];
                        dx * dx + dy * dy + dz * dz > REGION_REFRESH * REGION_REFRESH
                    });
                    if refresh {
                        effect.region_centre =
                            Some(bind_cpu_region(&mut effect.player, surfaces, xray_pos));
                    }
                }
            }
            let ms = effect.clock.step(dt);
            if ms > 0 {
                effect.player.on_frame(ms);
            }
        }

        // Expand live particles into per-definition sprite sections.
        for section in &mut effect.sections {
            section.batch.clear();
        }
        let game_dir = &choice.game_dir;
        {
            let CpuParticleEffect {
                ref player,
                ref mut sections,
                ..
            } = *effect;
            player.for_each_effect(&mut |pe, _| {
                let def = pe.def();
                let index = match sections.iter().position(|s| s.def_name == def.name) {
                    Some(idx) => idx,
                    None => {
                        let material = sprite_look(def).map(|look| {
                            particle_assets.cpu_material(
                                game_dir,
                                &look,
                                &mut images,
                                &mut materials,
                            )
                        });
                        sections.push(CpuSection {
                            def_name: def.name.clone(),
                            entity: None,
                            mesh: None,
                            material,
                            quad_capacity: 0,
                            batch: SpriteBatch::default(),
                        });
                        sections.len() - 1
                    }
                };
                if sections[index].material.is_some() {
                    sections[index]
                        .batch
                        .append_effect(pe, cam_right, cam_up, cam_fwd);
                }
            });
        }

        let is_hidden = effect.hidden;
        for section in &mut effect.sections {
            let Some(ref mat_handle) = section.material else {
                continue;
            };
            let used_quads = section.batch.quad_count();
            if used_quads == 0 {
                if let Some(sec_entity) = section.entity
                    && let Ok(mut vis) = visibilities.get_mut(sec_entity)
                {
                    vis.set_if_neq(Visibility::Hidden);
                }
                continue;
            }

            let target_quads = used_quads.max(16).next_power_of_two();
            let rebuild_indices = section.quad_capacity < used_quads
                || section.quad_capacity > target_quads * 2
                || section.mesh.is_none();
            if rebuild_indices {
                section.quad_capacity = target_quads;
            }
            let total_verts = section.quad_capacity * 4;
            let collapsed = space::from_xray_position(section.batch.positions[0]).to_array();

            let mut bevy_positions: Vec<[f32; 3]> = Vec::with_capacity(total_verts);
            for &p in &section.batch.positions {
                bevy_positions.push(space::from_xray_position(p).to_array());
            }
            bevy_positions.resize(total_verts, collapsed);

            let mut uvs = section.batch.uvs.clone();
            uvs.resize(total_verts, [0.0, 0.0]);

            let mut colors = section.batch.colors.clone();
            colors.resize(total_verts, [0.0, 0.0, 0.0, 0.0]);

            let normals = vec![[0.0f32, 1.0, 0.0]; total_verts];

            match &section.mesh {
                Some(handle) if !rebuild_indices => {
                    if let Some(mut mesh) = meshes.get_mut(handle) {
                        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, bevy_positions);
                        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
                        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
                        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
                    }
                }
                _ => {
                    let mut mesh = Mesh::new(
                        PrimitiveTopology::TriangleList,
                        RenderAssetUsages::default(),
                    )
                    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, bevy_positions)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
                    .with_inserted_indices(Indices::U32(quad_indices(section.quad_capacity)));
                    mesh.enable_raytracing = false;
                    let handle = match &section.mesh {
                        Some(existing) => {
                            if let Some(mut slot) = meshes.get_mut(existing) {
                                *slot = mesh;
                            }
                            existing.clone()
                        }
                        None => meshes.add(mesh),
                    };
                    section.mesh = Some(handle);
                }
            }

            let wanted_vis = if is_hidden {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
            match section.entity {
                Some(sec_entity) => {
                    if let Ok(mut vis) = visibilities.get_mut(sec_entity) {
                        vis.set_if_neq(wanted_vis);
                    }
                }
                None => {
                    if let Some(ref mesh_handle) = section.mesh {
                        let sec_entity = commands
                            .spawn((
                                Mesh3d(mesh_handle.clone()),
                                MeshMaterial3d(mat_handle.clone()),
                                Transform::IDENTITY,
                                wanted_vis,
                                NotShadowCaster,
                                NoFrustumCulling,
                                DespawnOnExit(AppState::Playing),
                            ))
                            .id();
                        section.entity = Some(sec_entity);
                    }
                }
            }
        }

        if !effect.player.is_playing() {
            if let Some(handle) = effect.script_handle.take() {
                finished_scripts.write(ScriptParticleFinished(handle));
            }
            if !effect.keep {
                effect.despawn_sections(&mut commands);
                commands.entity(entity).try_despawn();
            } else {
                effect.finished = true;
                set_sections_visibility(&effect.sections, &mut visibilities, true);
            }
        }
    }
}

/// Queues per-frame GPU particle commands and retires completed GPU players
/// (`ANoolithParticles::TickGpu`).
#[allow(clippy::too_many_arguments)]
fn tick_gpu_particles(
    mut commands: Commands,
    time: Res<Time>,
    shell: Res<Shell>,
    menu: Option<Res<GameMenu>>,
    paused: Option<Res<GamePaused>>,
    mut surfaces: Option<ResMut<LevelSurfaces>>,
    mut gpu_sim: ResMut<GpuParticleSim>,
    cameras: Query<&GlobalTransform, (With<Camera3d>, With<LevelPart>)>,
    mut effects: Query<(Entity, &GlobalTransform, &mut GpuParticleEffect)>,
    mut visibilities: Query<&mut Visibility>,
    mut finished_scripts: MessageWriter<ScriptParticleFinished>,
) {
    if effects.is_empty() {
        return;
    }
    let show = shell.settings.is_on("noolith.Particles");
    let max_dist = shell.settings.get("noolith.ParticleDistance");
    let max_dist_sq = max_dist * max_dist;
    let game_paused = menu.is_some_and(|m| m.open) || paused.is_some_and(|p| p.0);
    let cam_pos = cameras.iter().next().map(GlobalTransform::translation);
    let (status_frame, status) = gpu_sim.latest_status();
    let dt = time.delta_secs();

    for (entity, global, mut effect) in &mut effects {
        if effect.finished {
            continue;
        }
        let started_now = std::mem::replace(&mut effect.just_started, false);
        let pos = global.translation();
        let near = cam_pos.is_none_or(|eye| eye.distance_squared(pos) <= max_dist_sq);
        let hidden = !show || !near;
        if effect.hidden != hidden {
            effect.hidden = hidden;
            set_gpu_sections_visibility(&effect.sections, &mut visibilities, hidden);
        }
        if hidden {
            continue;
        }

        if !game_paused && !started_now {
            let ms = effect.clock.step(dt);
            let mut ops = CMD_ON_FRAME;
            let mut vel = [0.0f32; 3];
            let matrix = space::to_xray_matrix(global);
            if matrix != effect.applied_matrix {
                if dt > 1e-6 {
                    let delta = (pos - effect.applied_pos) / dt;
                    vel = space::to_xray_direction(delta);
                }
                effect.applied_matrix = matrix;
                effect.applied_pos = pos;
                ops |= CMD_UPDATE_PARENT;
            }
            gpu_sim
                .gpu
                .command(effect.layout.player, ops, ms, &matrix, vel);

            if effect.layout.collides
                && let Some(surfaces) = surfaces.as_deref_mut()
            {
                let xray_pos = space::xray_position(pos);
                let refresh = effect.region_centre.is_none_or(|c| {
                    let dx = xray_pos[0] - c[0];
                    let dy = xray_pos[1] - c[1];
                    let dz = xray_pos[2] - c[2];
                    dx * dx + dy * dy + dz * dz > REGION_REFRESH * REGION_REFRESH
                });
                if refresh {
                    let region = gather_region(surfaces, xray_pos);
                    gpu_sim.gpu.set_region(effect.layout.player, Some(region));
                    effect.region_centre = Some(xray_pos);
                }
            }

            effect.frames_played = effect.frames_played.saturating_add(1);
            if effect.frames_played > 4
                && !gpu_sim
                    .gpu
                    .is_playing(effect.layout.player, status_frame, &status)
            {
                if let Some(handle) = effect.script_handle.take() {
                    finished_scripts.write(ScriptParticleFinished(handle));
                }
                if !effect.keep {
                    gpu_sim.gpu.destroy_player(effect.layout.player);
                    gpu_sim.live_players.remove(&entity);
                    effect.despawn_sections(&mut commands);
                    commands.entity(entity).try_despawn();
                } else {
                    effect.finished = true;
                    effect.hidden = true;
                    set_gpu_sections_visibility(&effect.sections, &mut visibilities, true);
                }
            }
        }
    }
}

/// Frees GPU player slots and sprite sections for any `GpuParticleEffect`
/// entity despawned outside `stop_particles` (`ANoolithParticles::EndPlay`).
fn reap_dropped_gpu_players(
    mut commands: Commands,
    mut gpu_sim: ResMut<GpuParticleSim>,
    live_query: Query<(), With<GpuParticleEffect>>,
) {
    let mut dropped = Vec::new();
    for &entity in gpu_sim.live_players.keys() {
        if live_query.get(entity).is_err() {
            dropped.push(entity);
        }
    }
    for entity in dropped {
        if let Some((player, sections)) = gpu_sim.live_players.remove(&entity) {
            gpu_sim.gpu.destroy_player(player);
            for sec in sections {
                commands.entity(sec).try_despawn();
            }
        }
    }
}

/// Flushes queued GPU particle writes and commands for the render world and
/// rebinds `render_data` on sprite materials if the texture grew
/// (`UNoolithParticleSubsystem::Tick`).
fn flush_gpu_particles(
    mut gpu_sim: ResMut<GpuParticleSim>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<ParticleMaterial>>,
    effects: Query<&GpuParticleEffect>,
) {
    if let Some(new_target) = gpu_sim.flush_to_render(&mut images) {
        for effect in &effects {
            for section in &effect.sections {
                if let Some(mut mat) = materials.get_mut(&section.material) {
                    mat.render_data = Some(new_target.clone());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
