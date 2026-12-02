//! X-Ray particle effects (`particles.xr`) on Monorok: simulates effects and
//! groups via [`ParticlePlayer`] (`noolith_data::particles`), binds `Surfaces`
//! level collision regions (`region_ray_pick`) for colliding effects, expands
//! camera-facing and path/world-aligned sprites grouped by [`SpriteLook`] via
//! [`SpriteBatch`], and uploads batched dynamic [`RuntimeMeshAsset`]s +
//! [`RuntimeMaterialDesc`]s in `ctx.world`. Port of `UNoolithParticleSubsystem`
//! and `ANoolithParticles` (`NoolithParticles.cpp` on `unreal-last`) and
//! `particles/` (on `bevy-last`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use monorok::core::Vec3;
use monorok::ecs::{Entity, Renderable, Transform};
use monorok::{
    EngineContext, GpuXrayParticleCollisionTables, GpuXrayParticleDispatch,
    GpuXrayParticlePoolClear, GpuXrayParticleQuadSpan, GpuXrayParticleStaticTables,
    RuntimeMaterialDesc, RuntimeMeshAsset,
};
use noolith_data::level_spawn::StaticParticle;
use noolith_data::particles::{PVec, ParticleLibrary, ParticlePlayer};
use noolith_data::particles_gpu::{
    CMD_ON_FRAME, CMD_PLAY, CMD_STOP, CMD_STOP_DEFERRED, CMD_UPDATE_PARENT,
    ParticleCollisionRegion, ParticleCollisionTables, ParticlePlayerLayout, ParticleTables,
    region_ray_pick,
};
use noolith_game::particles::{
    FrameClock, GpuParticles, INITIAL_PLAY_MS, REGION_HALF_HEIGHT, REGION_HALF_SIZE,
    REGION_REFRESH, ScriptParticleAction, SpriteBatch, SpriteLook, collides, position_seed,
    quad_indices, read_library, sprite_look,
};
use noolith_game::surfaces::Surfaces;

use crate::anomalies::AnomalyParticleCmd;
use crate::script_effects::ParticleBoard;
use crate::shell::Shell;
use crate::{log_debug, log_info, space, textures};

/// Caches parsed `particles.xr` [`ParticleLibrary`] instances per game folder.
#[derive(Default)]
pub struct ParticleCache {
    libraries: HashMap<PathBuf, Option<Arc<ParticleLibrary>>>,
}

impl ParticleCache {
    pub fn clear(&mut self) {
        self.libraries.clear();
    }

    pub fn get(&mut self, game_dir: &Path) -> Option<Arc<ParticleLibrary>> {
        if let Some(cached) = self.libraries.get(game_dir) {
            return cached.clone();
        }
        let loaded = match read_library(game_dir) {
            Ok(lib) => Some(Arc::new(lib)),
            Err(problem) => {
                log_debug!("Noolith: {problem}");
                None
            }
        };
        self.libraries
            .insert(game_dir.to_path_buf(), loaded.clone());
        loaded
    }
}

/// Request to start a particle effect or group at `transform`.
#[derive(Clone, Debug)]
pub struct PlayParticles {
    pub effect: String,
    pub transform: Transform,
    /// `true` for `level.ps_static` emitters so they remain registered on the
    /// level rather than being dropped if finished.
    pub keep: bool,
    pub anomaly_owner: Option<u64>,
    pub script_handle: Option<u32>,
}

impl PlayParticles {
    #[must_use]
    pub fn one_shot(effect: impl Into<String>, transform: Transform) -> Self {
        Self {
            effect: effect.into(),
            transform,
            keep: false,
            anomaly_owner: None,
            script_handle: None,
        }
    }
}

struct ActiveParticleEmitter {
    player: ParticlePlayer,
    clock: FrameClock,
    just_started: bool,
    keep: bool,
    finished: bool,
    transform: Transform,
    applied_matrix: [f32; 16],
    applied_pos: Vec3,
    collides: bool,
    region_centre: Option<[f32; 3]>,
    anomaly_owner: Option<u64>,
    script_handle: Option<u32>,
}

/// Fixed quad capacity per deformable particle pool slot (`4,096` vertices) so
/// GPU compute (`csParticleExpandQuads`) and CPU fallback update via fast
/// `BLAS` refits without incrementing `EngineAssetStore::topology_generation()`.
const POOL_QUADS: usize = 1_024;

/// Pre-allocated deformable mesh + material pool slots so newly triggered
/// anomaly, campfire, and combat particle `SpriteLook`s reuse existing GPU
/// `BLAS`es and material descriptors at zero `topology_generation` cost.
const PARTICLE_SLOTS: usize = 32;

/// Fallback atlas tile cap reserved for `textures/pfx/*.ntex` and `textures/fx/*.ntex`
/// particle sprite sheets when all `2,040` bindless texture slots are full.
const PARTICLE_TEXTURE_CAP: usize = 928;

struct ActiveGpuEmitter {
    layout: ParticlePlayerLayout,
    clock: FrameClock,
    just_started: bool,
    keep: bool,
    finished: bool,
    transform: Transform,
    applied_matrix: [f32; 16],
    applied_pos: Vec3,
    region_centre: Option<[f32; 3]>,
    anomaly_owner: Option<u64>,
    script_handle: Option<u32>,
}

fn build_pool_mesh() -> RuntimeMeshAsset {
    let v_count = POOL_QUADS * 4;
    let positions = vec![[0.0, -10_000.0, 0.0]; v_count];
    let normals = vec![[0.0, 1.0, 0.0]; v_count];
    let mut uvs = Vec::with_capacity(v_count);
    for _ in 0..POOL_QUADS {
        uvs.extend_from_slice(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    }
    let indices = quad_indices(POOL_QUADS);
    RuntimeMeshAsset {
        positions,
        normals,
        uvs,
        indices,
        deformable: true,
    }
}

struct ParticlePoolSlot {
    mesh_id: u32,
    material_slot: u32,
    entity: Option<Entity>,
    assigned_look: Option<SpriteLook>,
    refit_accum_s: f32,
}

impl ParticlePoolSlot {
    fn alloc(ctx: &mut EngineContext) -> Self {
        let mesh_id = ctx.assets.register_mesh(build_pool_mesh());
        let material_slot = ctx.assets.register_material(RuntimeMaterialDesc {
            alpha_cutoff: 0.0,
            roughness: 1.0,
            ..RuntimeMaterialDesc::default()
        });
        Self {
            mesh_id,
            material_slot,
            entity: None,
            assigned_look: None,
            refit_accum_s: 1.0,
        }
    }

    fn hide(&self, ctx: &mut EngineContext) {
        if let Some(ent) = self.entity
            && ctx.world.renderables.get(ent).is_some_and(|r| r.visible)
            && let Some(r) = ctx.world.renderables.get_mut_tracked(ent, ctx.world.tick)
        {
            r.visible = false;
        }
    }
}

fn collect_pfx_ntex_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            subdirs.push(path);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("ntex"))
        {
            out.push(path);
        }
    }
    subdirs.sort();
    for sub in subdirs {
        collect_pfx_ntex_files(&sub, out);
    }
}

fn quantize_region_cell(xray_pos: [f32; 3]) -> [i32; 3] {
    [
        (xray_pos[0] * 0.25).round() as i32,
        (xray_pos[1] * 0.25).round() as i32,
        (xray_pos[2] * 0.25).round() as i32,
    ]
}

fn bind_collision_region_cached(
    player: &mut ParticlePlayer,
    surfaces: &mut Surfaces,
    region_cache: &mut HashMap<[i32; 3], Arc<ParticleCollisionRegion>>,
    xray_pos: [f32; 3],
) -> [f32; 3] {
    let cell = quantize_region_cell(xray_pos);
    let region = region_cache
        .entry(cell)
        .or_insert_with(|| {
            let centre = [
                cell[0] as f32 * 4.0,
                cell[1] as f32 * 4.0,
                cell[2] as f32 * 4.0,
            ];
            Arc::new(surfaces.gather_particle_region(centre, REGION_HALF_SIZE, REGION_HALF_HEIGHT))
        })
        .clone();
    player.set_ray_pick(Some(Arc::new(move |start: PVec, dir: PVec, range: f32| {
        region_ray_pick(&region, start, dir, range)
    })));
    xray_pos
}

fn load_particle_texture(
    game_dir: &Path,
    texture_key: &str,
    ctx: &mut EngineContext,
) -> Option<u32> {
    let direct = game_dir.join(format!("{texture_key}.ntex"));
    let path = if direct.is_file() {
        direct
    } else {
        game_dir
            .join("textures")
            .join(format!("{texture_key}.ntex"))
    };
    let tex = textures::read_ntex_file_compressed(&path, true, textures::MAX_HERO_TEXTURE_SIDE)?;
    textures::register_bindless_or_fallback(&mut ctx.assets, tex, PARTICLE_TEXTURE_CAP)
}

fn pack_gpu_static_tables(epoch: u64, tables: &ParticleTables) -> GpuXrayParticleStaticTables {
    let total_words = tables.defs.len()
        + tables.actions.len() * 4
        + tables.noise_perm.len()
        + tables.noise_grad.len() * 4;
    let mut words = Vec::with_capacity(total_words);
    words.extend_from_slice(&tables.defs);
    let actions_offset = words.len() as u32;
    for vec4 in &tables.actions {
        words.extend_from_slice(vec4);
    }
    let noise_perm_offset = words.len() as u32;
    for &p in &tables.noise_perm {
        words.push(p as u32);
    }
    let noise_grad_offset = words.len() as u32;
    for g in &tables.noise_grad {
        words.extend(g.map(f32::to_bits));
    }
    GpuXrayParticleStaticTables {
        epoch,
        actions_offset,
        noise_perm_offset,
        noise_grad_offset,
        words,
    }
}

fn pack_gpu_collision_tables(
    epoch: u64,
    col: &ParticleCollisionTables,
) -> GpuXrayParticleCollisionTables {
    let total_words =
        col.regions.len() + col.cells.len() * 2 + col.cell_tris.len() + col.tris.len() * 4;
    let mut words = Vec::with_capacity(total_words);
    words.extend_from_slice(&col.regions);
    let cells_offset = words.len() as u32;
    for pair in &col.cells {
        words.extend_from_slice(pair);
    }
    let cell_tris_offset = words.len() as u32;
    words.extend_from_slice(&col.cell_tris);
    let tris_offset = words.len() as u32;
    for v in &col.tris {
        words.extend(v.map(f32::to_bits));
    }
    GpuXrayParticleCollisionTables {
        epoch,
        cells_offset,
        cell_tris_offset,
        tris_offset,
        words,
    }
}

#[must_use]
const fn blend_mode_of(look: &SpriteLook) -> u8 {
    if !look.additive {
        1
    } else if look.use_alpha {
        3
    } else {
        2
    }
}

fn particle_material(tex_id: Option<u32>, blend_mode: u8) -> RuntimeMaterialDesc {
    match (tex_id, blend_mode) {
        (Some(_), 1) => RuntimeMaterialDesc::particle_alpha(tex_id, [1.0, 1.0, 1.0, 1.0], 1.0),
        (Some(_), 3) => {
            RuntimeMaterialDesc::particle_additive(tex_id, [1.0, 1.0, 1.0, 1.0], 1.75, true)
        }
        (Some(_), _) => {
            RuntimeMaterialDesc::particle_additive(tex_id, [1.0, 1.0, 1.0, 1.0], 1.75, false)
        }
        (None, 1) => RuntimeMaterialDesc::particle_alpha(None, [0.85, 0.85, 0.85, 0.35], 0.85),
        (None, _) => {
            RuntimeMaterialDesc::particle_additive(None, [1.0, 0.85, 0.65, 0.35], 0.65, true)
        }
    }
}

fn collect_effect_texture_keys(
    lib: &ParticleLibrary,
    name: &str,
    depth: u8,
    out: &mut std::collections::HashSet<String>,
) {
    if name.is_empty() || depth > 4 {
        return;
    }
    if let Some(def) = lib.find_effect(name) {
        if let Some(look) = sprite_look(def) {
            out.insert(look.texture_key.replace('\\', "/").to_ascii_lowercase());
        }
        return;
    }
    if let Some(group) = lib.find_group(name) {
        for item in &group.items {
            for child in [
                &item.effect,
                &item.on_play_child,
                &item.on_birth_child,
                &item.on_dead_child,
            ] {
                collect_effect_texture_keys(lib, child, depth + 1, out);
            }
        }
    }
}

fn is_priority_pfx_key(key: &str) -> bool {
    let stem = key.rsplit('/').next().unwrap_or(key);
    [
        "pfx_flame",
        "pfx_fire",
        "pfx_smoke",
        "pfx_mz",
        "pfx_flash",
        "pfx_spark",
        "pfx_expl",
        "pfx_blood",
        "pfx_anomaly",
        "pfx_lig",
        "pfx_el",
        "pfx_burn",
        "pfx_acid",
        "pfx_teleport",
        "pfx_gravi",
        "pfx_leave",
        "pfx_dust",
        "pfx_water",
    ]
    .iter()
    .any(|prefix| stem.starts_with(prefix))
}

/// Manages all active particle emitters (`level.ps_static`, anomalies, scripts,
/// weapon shots, bullet impacts, physics debris) and their batched sprite draws
/// on an active level.
#[derive(Default)]
pub struct LevelParticles {
    pending: Vec<PlayParticles>,
    emitters: Vec<ActiveParticleEmitter>,
    gpu_emitters: Vec<ActiveGpuEmitter>,
    gpu: GpuParticles,
    gpu_static_epoch: u64,
    gpu_collision_epoch: u64,
    gpu_last_frame: u64,
    gpu_active_quads: usize,
    gpu_reset_needed: bool,
    batches: HashMap<SpriteLook, SpriteBatch>,
    slots: Vec<ParticlePoolSlot>,
    textures: HashMap<String, Option<u32>>,
    materials_by_tex: HashMap<(Option<u32>, u8), u32>,
    effect_looks: Vec<Option<SpriteLook>>,
    effect_looks_lib_ptr: usize,
    region_cache: HashMap<[i32; 3], Arc<ParticleCollisionRegion>>,
    warmed_up: bool,
}

fn register_material_modes(
    materials_by_tex: &mut HashMap<(Option<u32>, u8), u32>,
    tex_id: Option<u32>,
    ctx: &mut EngineContext,
) {
    for blend_mode in [1u8, 2u8, 3u8] {
        materials_by_tex
            .entry((tex_id, blend_mode))
            .or_insert_with(|| {
                ctx.assets
                    .register_material(particle_material(tex_id, blend_mode))
            });
    }
}

impl LevelParticles {
    #[must_use]
    pub fn active_emitter_count(&self) -> usize {
        self.emitters.len() + self.gpu_emitters.len()
    }

    #[must_use]
    pub fn live_quad_count(&self) -> usize {
        let cpu_quads: usize = self.batches.values().map(SpriteBatch::quad_count).sum();
        cpu_quads + self.gpu_active_quads
    }

    fn ensure_material_modes(&mut self, tex_id: Option<u32>, ctx: &mut EngineContext) {
        register_material_modes(&mut self.materials_by_tex, tex_id, ctx);
    }

    /// Pre-allocates the fixed deformable sprite pool (`PARTICLE_SLOTS`) and
    /// pre-uploads active `level.ps_static` + priority `textures/pfx/*.ntex`
    /// sheets during level load.
    pub fn warm_up(
        &mut self,
        game_dir: &Path,
        library: Option<&ParticleLibrary>,
        statics: &[StaticParticle],
        ctx: &mut EngineContext,
    ) {
        self.ensure_material_modes(None, ctx);

        let mut needed_keys = std::collections::HashSet::new();
        if let Some(lib) = library {
            for item in statics {
                collect_effect_texture_keys(lib, &item.effect, 0, &mut needed_keys);
            }
        }

        let mut pfx_files = Vec::new();
        for sub in ["pfx", "fx"] {
            collect_pfx_ntex_files(&game_dir.join("textures").join(sub), &mut pfx_files);
        }

        let mut candidates: Vec<(u8, String, PathBuf)> = Vec::with_capacity(pfx_files.len());
        for path in pfx_files {
            let Ok(rel) = path.strip_prefix(game_dir) else {
                continue;
            };
            let rel_str = rel
                .to_string_lossy()
                .replace('\\', "/")
                .to_ascii_lowercase();
            let Some(key) = rel_str.strip_suffix(".ntex") else {
                continue;
            };
            if key.contains("distort") || self.textures.contains_key(key) {
                continue;
            }
            let tier = if needed_keys.contains(key) {
                0
            } else if is_priority_pfx_key(key) {
                1
            } else {
                2
            };
            candidates.push((tier, key.to_owned(), path));
        }
        candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let bindless_room =
            textures::MAX_BINDLESS_TEXTURES.saturating_sub(ctx.assets.compressed_texture_count());
        let atlas_room = PARTICLE_TEXTURE_CAP.saturating_sub(ctx.assets.texture_count());
        let budget = bindless_room.max(atlas_room);
        let mut jobs: Vec<(String, PathBuf)> = Vec::with_capacity(budget.min(candidates.len()));
        for (_, key, path) in candidates {
            if jobs.len() >= budget {
                break;
            }
            if !jobs.iter().any(|(k, _)| k == &key) {
                jobs.push((key, path));
            }
        }

        let job_paths: Vec<PathBuf> = jobs.iter().map(|(_, p)| p.clone()).collect();
        let compressed_list = crate::scene::parallel_read_compressed_srgb_files(
            &job_paths,
            textures::MAX_HERO_TEXTURE_SIDE,
        );
        for ((key, _), maybe_tex) in jobs.into_iter().zip(compressed_list) {
            if ctx.assets.compressed_texture_count() >= textures::MAX_BINDLESS_TEXTURES
                && ctx.assets.texture_count() >= PARTICLE_TEXTURE_CAP
            {
                break;
            }
            let id = maybe_tex.and_then(|tex| {
                textures::register_bindless_or_fallback(&mut ctx.assets, tex, PARTICLE_TEXTURE_CAP)
            });
            if id.is_some() {
                self.ensure_material_modes(id, ctx);
            }
            if let Some(short) = key.strip_prefix("textures/") {
                self.textures.insert(short.to_owned(), id);
            }
            self.textures.insert(key, id);
        }

        while self.slots.len() < PARTICLE_SLOTS {
            self.slots.push(ParticlePoolSlot::alloc(ctx));
        }
        self.warmed_up = true;
    }

    pub fn clear(&mut self, ctx: &mut EngineContext) {
        self.pending.clear();
        self.emitters.clear();
        self.gpu_emitters.clear();
        self.gpu = GpuParticles::new();
        self.gpu_active_quads = 0;
        self.gpu_reset_needed = true;
        self.batches.clear();
        self.region_cache.clear();
        for slot in &mut self.slots {
            if let Some(ent) = slot.entity.take() {
                ctx.world.despawn(ent);
            }
            slot.assigned_look = None;
            slot.refit_accum_s = 1.0;
        }
    }

    pub fn enqueue(&mut self, req: PlayParticles) {
        if !req.effect.is_empty() {
            self.pending.push(req);
        }
    }

    /// Queues all `level.ps_static` emitters when entering a level.
    pub fn spawn_static_particles(&mut self, statics: &[StaticParticle]) {
        let mut count = 0usize;
        for item in statics {
            if item.effect.is_empty() {
                continue;
            }
            self.pending.push(PlayParticles {
                effect: item.effect.clone(),
                transform: space::instance(&item.transform),
                keep: true,
                anomaly_owner: None,
                script_handle: None,
            });
            count += 1;
        }
        if count > 0 {
            log_info!("Noolith: {count} static particle effects");
        }
    }

    /// Applies per-frame particle start/move/stop commands emitted by
    /// `anomalies.rs`.
    pub fn apply_anomaly_commands(&mut self, cmds: Vec<AnomalyParticleCmd>) {
        for cmd in cmds {
            match cmd {
                AnomalyParticleCmd::Start {
                    owner,
                    effect,
                    transform,
                } => {
                    self.emitters.retain(|em| em.anomaly_owner != Some(owner));
                    let mut killed_gpu = Vec::new();
                    self.gpu_emitters.retain(|em| {
                        if em.anomaly_owner == Some(owner) {
                            killed_gpu.push(em.layout.player);
                            false
                        } else {
                            true
                        }
                    });
                    for p in killed_gpu {
                        self.gpu.destroy_player(p);
                    }
                    self.pending.retain(|p| p.anomaly_owner != Some(owner));
                    self.enqueue(PlayParticles {
                        effect,
                        transform,
                        keep: false,
                        anomaly_owner: Some(owner),
                        script_handle: None,
                    });
                }
                AnomalyParticleCmd::OneShot { effect, transform } => {
                    self.enqueue(PlayParticles::one_shot(effect, transform));
                }
                AnomalyParticleCmd::Move { owner, position } => {
                    for em in &mut self.emitters {
                        if em.anomaly_owner == Some(owner) {
                            em.transform.position = position;
                        }
                    }
                    for em in &mut self.gpu_emitters {
                        if em.anomaly_owner == Some(owner) {
                            em.transform.position = position;
                        }
                    }
                    for req in &mut self.pending {
                        if req.anomaly_owner == Some(owner) {
                            req.transform.position = position;
                        }
                    }
                }
                AnomalyParticleCmd::Stop { owner, deferred } => {
                    self.pending.retain(|p| p.anomaly_owner != Some(owner));
                    if deferred {
                        for em in &mut self.emitters {
                            if em.anomaly_owner == Some(owner) {
                                em.player.stop(true);
                            }
                        }
                        for em in &mut self.gpu_emitters {
                            if em.anomaly_owner == Some(owner) {
                                self.gpu.command(
                                    em.layout.player,
                                    CMD_STOP | CMD_STOP_DEFERRED,
                                    0,
                                    &em.applied_matrix,
                                    [0.0; 3],
                                );
                            }
                        }
                    } else {
                        self.emitters.retain(|em| em.anomaly_owner != Some(owner));
                        let mut killed_gpu = Vec::new();
                        self.gpu_emitters.retain(|em| {
                            if em.anomaly_owner == Some(owner) {
                                killed_gpu.push(em.layout.player);
                                false
                            } else {
                                true
                            }
                        });
                        for p in killed_gpu {
                            self.gpu.destroy_player(p);
                        }
                    }
                }
            }
        }
    }

    fn apply_script_board(&mut self, board: &ParticleBoard) {
        for action in board.take_actions() {
            match action {
                ScriptParticleAction::Start {
                    handle,
                    name,
                    position,
                } => {
                    self.enqueue(PlayParticles {
                        effect: name,
                        transform: Transform::from_position(space::from_xray_position(position)),
                        keep: false,
                        anomaly_owner: None,
                        script_handle: Some(handle),
                    });
                }
                ScriptParticleAction::Move { handle, position } => {
                    let pos = space::from_xray_position(position);
                    for em in &mut self.emitters {
                        if em.script_handle == Some(handle) {
                            em.transform.position = pos;
                        }
                    }
                    for em in &mut self.gpu_emitters {
                        if em.script_handle == Some(handle) {
                            em.transform.position = pos;
                        }
                    }
                    for req in &mut self.pending {
                        if req.script_handle == Some(handle) {
                            req.transform.position = pos;
                        }
                    }
                }
                ScriptParticleAction::Stop { handle, deferred } => {
                    self.pending.retain(|p| p.script_handle != Some(handle));
                    if deferred {
                        for em in &mut self.emitters {
                            if em.script_handle == Some(handle) {
                                em.player.stop(true);
                            }
                        }
                        for em in &mut self.gpu_emitters {
                            if em.script_handle == Some(handle) {
                                self.gpu.command(
                                    em.layout.player,
                                    CMD_STOP | CMD_STOP_DEFERRED,
                                    0,
                                    &em.applied_matrix,
                                    [0.0; 3],
                                );
                            }
                        }
                    } else {
                        self.emitters.retain(|em| em.script_handle != Some(handle));
                        let mut killed_gpu = Vec::new();
                        self.gpu_emitters.retain(|em| {
                            if em.script_handle == Some(handle) {
                                killed_gpu.push(em.layout.player);
                                false
                            } else {
                                true
                            }
                        });
                        for p in killed_gpu {
                            self.gpu.destroy_player(p);
                        }
                    }
                }
                ScriptParticleAction::Remove { handle } => {
                    self.pending.retain(|p| p.script_handle != Some(handle));
                    self.emitters.retain(|em| em.script_handle != Some(handle));
                    let mut killed_gpu = Vec::new();
                    self.gpu_emitters.retain(|em| {
                        if em.script_handle == Some(handle) {
                            killed_gpu.push(em.layout.player);
                            false
                        } else {
                            true
                        }
                    });
                    for p in killed_gpu {
                        self.gpu.destroy_player(p);
                    }
                }
            }
        }
    }

    fn start_pending(
        &mut self,
        library: Option<&Arc<ParticleLibrary>>,
        mut surfaces: Option<&mut Surfaces>,
        script_board: Option<&ParticleBoard>,
    ) {
        if self.pending.is_empty() {
            return;
        }
        let queued = std::mem::take(&mut self.pending);
        let Some(lib) = library else {
            if let Some(board) = script_board {
                for req in queued {
                    if let Some(h) = req.script_handle {
                        board.finished(h);
                    }
                }
            }
            return;
        };

        for req in queued {
            let xray_pos = space::xray_position(req.transform.position);
            let seed = position_seed(xray_pos);
            let matrix = space::to_xray_matrix(&req.transform);
            let mut player = ParticlePlayer::default();
            if !player.create(lib, &req.effect, seed) {
                log_debug!("Noolith: no particle effect or group {}", req.effect);
                if let (Some(board), Some(h)) = (script_board, req.script_handle) {
                    board.finished(h);
                }
                continue;
            }
            let effect_collides = collides(lib, &req.effect);
            let _ = &mut surfaces;
            player.update_parent(&matrix, PVec::default());
            player.play(); // advances initial 33 ms immediately, matching CParticlesObject::Play
            self.emitters.push(ActiveParticleEmitter {
                player,
                clock: FrameClock::default(),
                just_started: true,
                keep: req.keep,
                finished: false,
                transform: req.transform,
                applied_matrix: matrix,
                applied_pos: req.transform.position,
                collides: effect_collides,
                region_centre: None,
                anomaly_owner: req.anomaly_owner,
                script_handle: req.script_handle,
            });
        }
    }

    fn start_pending_gpu(
        &mut self,
        library: Option<&Arc<ParticleLibrary>>,
        script_board: Option<&ParticleBoard>,
    ) {
        self.gpu.set_library(library.cloned());
        if self.pending.is_empty() {
            return;
        }
        let queued = std::mem::take(&mut self.pending);
        if library.is_none() {
            if let Some(board) = script_board {
                for req in queued {
                    if let Some(h) = req.script_handle {
                        board.finished(h);
                    }
                }
            }
            return;
        }
        for req in queued {
            let xray_pos = space::xray_position(req.transform.position);
            let seed = position_seed(xray_pos);
            let matrix = space::to_xray_matrix(&req.transform);
            let Some(layout) = self.gpu.create_player(&req.effect, seed) else {
                log_debug!("Noolith: no particle effect or group {}", req.effect);
                if let (Some(board), Some(h)) = (script_board, req.script_handle) {
                    board.finished(h);
                }
                continue;
            };
            self.gpu.command(
                layout.player,
                CMD_UPDATE_PARENT | CMD_PLAY | CMD_ON_FRAME,
                INITIAL_PLAY_MS,
                &matrix,
                [0.0; 3],
            );
            self.gpu_emitters.push(ActiveGpuEmitter {
                layout,
                clock: FrameClock::default(),
                just_started: true,
                keep: req.keep,
                finished: false,
                transform: req.transform,
                applied_matrix: matrix,
                applied_pos: req.transform.position,
                region_centre: None,
                anomaly_owner: req.anomaly_owner,
                script_handle: req.script_handle,
            });
        }
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn step_gpu(
        &mut self,
        dt: f32,
        paused: bool,
        game_dir: &Path,
        shell: &Shell,
        cam_tf: &Transform,
        library: Option<&Arc<ParticleLibrary>>,
        mut surfaces: Option<&mut Surfaces>,
        script_board: Option<&ParticleBoard>,
        ctx: &mut EngineContext,
    ) {
        self.start_pending_gpu(library, script_board);

        let show = shell.settings.is_on("noolith.Particles");
        if !show || library.is_none() {
            self.gpu_active_quads = 0;
            for slot in &self.slots {
                slot.hide(ctx);
            }
            return;
        }
        let Some(lib) = library else {
            return;
        };
        let lib_ptr = Arc::as_ptr(lib) as usize;
        if self.effect_looks_lib_ptr != lib_ptr {
            self.effect_looks.clear();
            let count = lib.effect_count();
            self.effect_looks.reserve(count);
            for idx in 0..count {
                let mut look = sprite_look(lib.effect_at(idx));
                if let Some(ref mut l) = look {
                    l.texture_key = l.texture_key.replace('\\', "/").to_ascii_lowercase();
                }
                self.effect_looks.push(look);
            }
            self.effect_looks_lib_ptr = lib_ptr;
        }

        let status_hit: Option<(u64, Vec<u32>)> = (0..=8u64).find_map(|lag| {
            self.gpu_last_frame.checked_sub(lag).and_then(|ep| {
                ctx.assets
                    .latest_xray_particle_status(ep)
                    .map(|st| (ep, st.to_vec()))
            })
        });
        if let Some((status_frame, ref status_words)) = status_hit {
            let mut finished_players = Vec::new();
            let mut remove_indices = Vec::new();
            for (idx, em) in self.gpu_emitters.iter_mut().enumerate() {
                if em.finished {
                    continue;
                }
                if !self
                    .gpu
                    .is_playing(em.layout.player, status_frame, status_words)
                {
                    if let (Some(board), Some(h)) = (script_board, em.script_handle.take()) {
                        board.finished(h);
                    }
                    if em.keep {
                        em.finished = true;
                    } else {
                        finished_players.push(em.layout.player);
                        remove_indices.push(idx);
                    }
                }
            }
            for idx in remove_indices.into_iter().rev() {
                self.gpu_emitters.swap_remove(idx);
            }
            for p in finished_players {
                self.gpu.destroy_player(p);
            }
        }

        let max_dist = shell.settings.get("noolith.ParticleDistance").max(5.0);
        let max_dist_sq = max_dist * max_dist;
        let cam_eye = cam_tf.position;
        let cam_right_xray = space::to_xray_direction(cam_tf.right());
        let cam_up_xray = space::to_xray_direction(cam_tf.up());
        let cam_fwd_xray = space::to_xray_direction(cam_tf.forward());

        let mut look_spans: HashMap<SpriteLook, Vec<(u32, u32)>> = HashMap::new();
        for em in &mut self.gpu_emitters {
            if em.finished {
                continue;
            }
            let started_now = std::mem::replace(&mut em.just_started, false);
            let to_em = em.transform.position - cam_eye;
            let dist_sq = to_em.length_sq();
            let near =
                dist_sq <= max_dist_sq && (dist_sq <= 64.0 || to_em.dot(cam_tf.forward()) > -2.5);
            if !near && em.script_handle.is_none() {
                continue;
            }

            if !paused && !started_now {
                let mut ops = 0u32;
                let mut vel = [0.0f32; 3];
                let matrix = space::to_xray_matrix(&em.transform);
                if matrix != em.applied_matrix {
                    ops |= CMD_UPDATE_PARENT;
                    if dt > 1e-6 {
                        vel =
                            space::to_xray_direction((em.transform.position - em.applied_pos) / dt);
                    }
                    em.applied_matrix = matrix;
                    em.applied_pos = em.transform.position;
                }

                if em.layout.collides
                    && let Some(surf) = surfaces.as_deref_mut()
                {
                    let xray_pos = space::xray_position(em.transform.position);
                    let refresh = em.region_centre.is_none_or(|c| {
                        let dx = xray_pos[0] - c[0];
                        let dy = xray_pos[1] - c[1];
                        let dz = xray_pos[2] - c[2];
                        dx * dx + dy * dy + dz * dz > REGION_REFRESH * REGION_REFRESH
                    });
                    if refresh {
                        let cell = quantize_region_cell(xray_pos);
                        let reg = self
                            .region_cache
                            .entry(cell)
                            .or_insert_with(|| {
                                let centre = [
                                    cell[0] as f32 * 4.0,
                                    cell[1] as f32 * 4.0,
                                    cell[2] as f32 * 4.0,
                                ];
                                Arc::new(surf.gather_particle_region(
                                    centre,
                                    REGION_HALF_SIZE,
                                    REGION_HALF_HEIGHT,
                                ))
                            })
                            .as_ref()
                            .clone();
                        self.gpu.set_region(em.layout.player, Some(reg));
                        em.region_centre = Some(xray_pos);
                    }
                }

                let ms = em.clock.step(dt);
                if ms > 0 {
                    ops |= CMD_ON_FRAME;
                }
                if ops != 0 {
                    self.gpu
                        .command(em.layout.player, ops, ms, &em.applied_matrix, vel);
                }
            }

            if near {
                for batch in &em.layout.batches {
                    if batch.slots == 0 {
                        continue;
                    }
                    let Some(look) = self
                        .effect_looks
                        .get(batch.def as usize)
                        .and_then(Option::clone)
                    else {
                        continue;
                    };
                    look_spans
                        .entry(look)
                        .or_default()
                        .push((batch.slot_first, batch.slots));
                }
            }
        }

        let mut active_looks: Vec<(SpriteLook, usize)> = look_spans
            .iter()
            .map(|(look, spans)| {
                let total: usize = spans.iter().map(|&(_, n)| n as usize).sum();
                (look.clone(), total)
            })
            .filter(|&(_, total)| total > 0)
            .collect();
        active_looks.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| a.0.texture_key.cmp(&b.0.texture_key))
                .then_with(|| a.0.additive.cmp(&b.0.additive))
                .then_with(|| a.0.use_alpha.cmp(&b.0.use_alpha))
        });
        active_looks.truncate(PARTICLE_SLOTS);

        while !self.warmed_up && self.slots.len() < active_looks.len() {
            self.slots.push(ParticlePoolSlot::alloc(ctx));
        }

        let slot_count = self.slots.len();
        let mut slot_used = vec![false; slot_count];
        let mut unassigned = Vec::new();
        let mut assignments: Vec<(usize, SpriteLook)> = Vec::with_capacity(active_looks.len());

        for (look, _) in active_looks {
            if let Some(pos) = (0..slot_count)
                .find(|&i| !slot_used[i] && self.slots[i].assigned_look.as_ref() == Some(&look))
            {
                slot_used[pos] = true;
                assignments.push((pos, look));
            } else {
                unassigned.push(look);
            }
        }
        for look in unassigned {
            if let Some(pos) = (0..slot_count).find(|&i| !slot_used[i]) {
                slot_used[pos] = true;
                assignments.push((pos, look));
            }
        }

        for (i, used) in slot_used.iter().copied().enumerate() {
            if !used {
                self.slots[i].hide(ctx);
            }
        }

        let tick = ctx.world.tick;
        let pool_cap_u32 = POOL_QUADS as u32;
        let mut quad_spans = Vec::new();
        let mut pool_clears = Vec::new();
        let mut total_gpu_quads = 0usize;

        for (slot_idx, look) in assignments {
            let Some(spans) = look_spans.get(&look) else {
                continue;
            };
            let tex_id = if let Some(&cached) = self.textures.get(look.texture_key.as_str()) {
                cached
            } else {
                let norm_key = look.texture_key.replace('\\', "/").to_ascii_lowercase();
                let loaded = load_particle_texture(game_dir, &norm_key, ctx);
                if loaded.is_some() {
                    register_material_modes(&mut self.materials_by_tex, loaded, ctx);
                }
                if let Some(short) = norm_key.strip_prefix("textures/") {
                    self.textures.insert(short.to_owned(), loaded);
                }
                self.textures.insert(norm_key, loaded);
                loaded
            };

            let blend_mode = blend_mode_of(&look);
            let mat_slot = if let Some(&pre) = self.materials_by_tex.get(&(tex_id, blend_mode)) {
                pre
            } else {
                register_material_modes(&mut self.materials_by_tex, tex_id, ctx);
                self.materials_by_tex
                    .get(&(tex_id, blend_mode))
                    .copied()
                    .unwrap_or(self.slots[slot_idx].material_slot)
            };

            let slot = &mut self.slots[slot_idx];
            slot.assigned_look = Some(look);
            let mut quad_cursor = 0u32;
            for &(slot_first, count) in spans {
                if quad_cursor >= pool_cap_u32 {
                    break;
                }
                let take = count.min(pool_cap_u32 - quad_cursor);
                if take > 0 {
                    quad_spans.push(GpuXrayParticleQuadSpan {
                        mesh_id_or_slot: slot.mesh_id,
                        quad_offset: quad_cursor,
                        slot_first,
                        slot_count: take,
                        total_quads: pool_cap_u32,
                    });
                    quad_cursor += take;
                }
            }
            total_gpu_quads += quad_cursor as usize;
            pool_clears.push(GpuXrayParticlePoolClear {
                mesh_id_or_slot: slot.mesh_id,
                active_quads: quad_cursor,
                total_quads: pool_cap_u32,
            });

            match slot.entity {
                Some(ent) => {
                    let want_vis = quad_cursor > 0;
                    let needs_write = ctx.world.renderables.get(ent).is_some_and(|r| {
                        r.meshlet_asset_id != slot.mesh_id
                            || r.material_slot != mat_slot
                            || r.visible != want_vis
                    });
                    if needs_write && let Some(r) = ctx.world.renderables.get_mut_tracked(ent, tick)
                    {
                        r.meshlet_asset_id = slot.mesh_id;
                        r.material_slot = mat_slot;
                        r.visible = want_vis;
                    }
                }
                None if quad_cursor > 0 => {
                    let ent = ctx.world.spawn();
                    ctx.world
                        .transforms
                        .insert_tracked(ent, Transform::IDENTITY, tick);
                    ctx.world.renderables.insert_tracked(
                        ent,
                        Renderable {
                            meshlet_asset_id: slot.mesh_id,
                            material_slot: mat_slot,
                            cast_shadows: false,
                            visible: true,
                            culled: false,
                        },
                        tick,
                    );
                    slot.entity = Some(ent);
                }
                None => {}
            }
        }

        self.gpu_active_quads = total_gpu_quads;
        let frame = self.gpu.flush(false);
        self.gpu_last_frame = frame.frame;
        if !frame.has_work && quad_spans.is_empty() && pool_clears.is_empty() {
            return;
        }

        let static_tables = frame.tables.as_ref().map(|t| {
            self.gpu_static_epoch = self.gpu_static_epoch.wrapping_add(1).max(1);
            pack_gpu_static_tables(self.gpu_static_epoch, t)
        });
        let collision_tables = frame.regions.as_ref().map(|r| {
            self.gpu_collision_epoch = self.gpu_collision_epoch.wrapping_add(1).max(1);
            pack_gpu_collision_tables(self.gpu_collision_epoch, r)
        });

        let mut frame_input_words = Vec::with_capacity(
            frame.writes.len() * 4
                + frame.commands.len() * 4
                + frame.effects.len()
                + frame.children.len()
                + frame.players.len(),
        );
        let write_count = frame.writes.len() as u32;
        for w in &frame.writes {
            frame_input_words.extend_from_slice(w);
        }
        let commands_offset = frame_input_words.len() as u32;
        let command_count = (frame.commands.len() / 6) as u32;
        for c in &frame.commands {
            frame_input_words.extend_from_slice(c);
        }
        let effects_offset = frame_input_words.len() as u32;
        let effect_count = frame.effects.len() as u32;
        frame_input_words.extend_from_slice(&frame.effects);
        let children_offset = frame_input_words.len() as u32;
        let child_count = frame.children.len() as u32;
        frame_input_words.extend_from_slice(&frame.children);
        let players_offset = frame_input_words.len() as u32;
        let player_list_count = frame.players.len() as u32;
        frame_input_words.extend_from_slice(&frame.players);

        let reset_state = std::mem::replace(&mut self.gpu_reset_needed, false);
        ctx.assets
            .queue_xray_particle_dispatch(GpuXrayParticleDispatch {
                epoch: frame.frame,
                reset_state,
                emitter_capacity: frame.emitters.max(1),
                action_state_dwords: frame.action_states.max(1),
                particle_capacity: frame.slots.max(1),
                player_capacity: frame.player_records.max(1),
                item_capacity: frame.items.max(1),
                pool_capacity: frame.pools.max(1),
                static_tables,
                collision_tables,
                write_count,
                commands_offset,
                command_count,
                effects_offset,
                effect_count,
                children_offset,
                child_count,
                players_offset,
                player_list_count,
                force_render: u32::from(frame.force_render),
                frame_input_words,
                cam_right_xray,
                cam_up_xray,
                cam_fwd_xray,
                quad_spans,
                pool_clears,
            });
    }

    /// Simulates all active emitters with an explicit [`ParticleLibrary`] and
    /// uploads batched sprite meshes into `ctx.world`.
    #[allow(clippy::too_many_arguments)]
    pub fn step_with_library(
        &mut self,
        dt: f32,
        paused: bool,
        game_dir: &Path,
        shell: &Shell,
        cam_tf: &Transform,
        library: Option<&Arc<ParticleLibrary>>,
        mut surfaces: Option<&mut Surfaces>,
        script_board: Option<&ParticleBoard>,
        ctx: &mut EngineContext,
    ) {
        if let Some(board) = script_board {
            self.apply_script_board(board);
        }

        let use_gpu = shell.settings.is_on("noolith.GpuParticles")
            && ctx.assets.xray_particles_gpu_supported();
        if use_gpu {
            if !self.emitters.is_empty() {
                for em in self.emitters.drain(..) {
                    if !em.finished
                        && let (Some(board), Some(h)) = (script_board, em.script_handle)
                    {
                        board.finished(h);
                    }
                }
                self.batches.clear();
            }
            self.step_gpu(
                dt,
                paused,
                game_dir,
                shell,
                cam_tf,
                library,
                surfaces,
                script_board,
                ctx,
            );
            return;
        }
        if !self.gpu_emitters.is_empty() {
            for em in self.gpu_emitters.drain(..) {
                if !em.finished
                    && let (Some(board), Some(h)) = (script_board, em.script_handle)
                {
                    board.finished(h);
                }
            }
            self.gpu = GpuParticles::new();
            self.gpu_active_quads = 0;
            self.gpu_reset_needed = true;
        }

        self.start_pending(library, surfaces.as_deref_mut(), script_board);

        let show = shell.settings.is_on("noolith.Particles");
        if !show {
            for slot in &self.slots {
                slot.hide(ctx);
            }
            return;
        }

        for batch in self.batches.values_mut() {
            batch.clear();
        }

        let max_dist = shell.settings.get("noolith.ParticleDistance").max(5.0);
        let max_dist_sq = max_dist * max_dist;
        let cam_eye = cam_tf.position;
        let cam_right_xray = space::to_xray_direction(cam_tf.right());
        let cam_up_xray = space::to_xray_direction(cam_tf.up());
        let cam_fwd_xray = space::to_xray_direction(cam_tf.forward());

        let emit_len = self.emitters.len();
        let mut step_plan: Vec<(bool, bool, u32)> = vec![(false, false, 0); emit_len];
        let mut step_jobs = 0usize;
        for (idx, em) in self.emitters.iter_mut().enumerate() {
            if em.finished {
                continue;
            }
            let started_now = std::mem::replace(&mut em.just_started, false);
            let to_em = em.transform.position - cam_eye;
            let dist_sq = to_em.length_sq();
            let near =
                dist_sq <= max_dist_sq && (dist_sq <= 64.0 || to_em.dot(cam_tf.forward()) > -2.5);
            if !near && em.script_handle.is_none() {
                continue;
            }

            let mut ms = 0u32;
            let will_check_finish = !paused && !started_now;
            if will_check_finish {
                let matrix = space::to_xray_matrix(&em.transform);
                if matrix != em.applied_matrix {
                    let vel = if dt > 1e-6 {
                        let d =
                            space::to_xray_direction((em.transform.position - em.applied_pos) / dt);
                        PVec::new(d[0], d[1], d[2])
                    } else {
                        PVec::default()
                    };
                    em.player.update_parent(&matrix, vel);
                    em.applied_matrix = matrix;
                    em.applied_pos = em.transform.position;
                }

                if em.collides
                    && let Some(surf) = surfaces.as_deref_mut()
                {
                    let xray_pos = space::xray_position(em.transform.position);
                    let refresh = em.region_centre.is_none_or(|c| {
                        let dx = xray_pos[0] - c[0];
                        let dy = xray_pos[1] - c[1];
                        let dz = xray_pos[2] - c[2];
                        dx * dx + dy * dy + dz * dz > REGION_REFRESH * REGION_REFRESH
                    });
                    if refresh {
                        em.region_centre = Some(bind_collision_region_cached(
                            &mut em.player,
                            surf,
                            &mut self.region_cache,
                            xray_pos,
                        ));
                    }
                }

                ms = em.clock.step(dt);
                if ms > 0 {
                    step_jobs += 1;
                }
            }
            step_plan[idx] = (near, will_check_finish, ms);
        }

        if step_jobs > 0 {
            for (em, &(_, _, ms)) in self.emitters.iter_mut().zip(step_plan.iter()) {
                if ms > 0 {
                    em.player.on_frame(ms);
                }
            }
        }

        let mut remove_indices = Vec::new();
        for (idx, (em, &(near, check_finish, _))) in
            self.emitters.iter_mut().zip(step_plan.iter()).enumerate()
        {
            if em.finished {
                continue;
            }
            if check_finish && !em.player.is_playing() {
                if let (Some(board), Some(h)) = (script_board, em.script_handle.take()) {
                    board.finished(h);
                }
                if em.keep {
                    em.finished = true;
                    continue;
                }
                remove_indices.push(idx);
                continue;
            }
            if !near {
                continue;
            }
            let batches = &mut self.batches;
            em.player.for_each_effect(&mut |effect, _item_idx| {
                if effect.particles().is_empty() {
                    return;
                }
                let Some(look) = sprite_look(effect.def()) else {
                    return;
                };
                batches.entry(look).or_default().append_effect(
                    effect,
                    cam_right_xray,
                    cam_up_xray,
                    cam_fwd_xray,
                );
            });
        }

        for idx in remove_indices.into_iter().rev() {
            self.emitters.swap_remove(idx);
        }

        let normal = {
            let back = -cam_tf.forward();
            if back == Vec3::ZERO {
                [0.0, 1.0, 0.0]
            } else {
                [back.x, back.y, back.z]
            }
        };

        let mut active_looks: Vec<SpriteLook> = self
            .batches
            .iter()
            .filter(|(_, b)| !b.is_empty())
            .map(|(look, _)| look.clone())
            .collect();
        active_looks.sort_by(|a, b| {
            let qa = self.batches.get(a).map_or(0, SpriteBatch::quad_count);
            let qb = self.batches.get(b).map_or(0, SpriteBatch::quad_count);
            qb.cmp(&qa)
                .then_with(|| a.texture_key.cmp(&b.texture_key))
                .then_with(|| a.additive.cmp(&b.additive))
                .then_with(|| a.use_alpha.cmp(&b.use_alpha))
        });
        active_looks.truncate(PARTICLE_SLOTS);

        while !self.warmed_up && self.slots.len() < active_looks.len() {
            self.slots.push(ParticlePoolSlot::alloc(ctx));
        }

        let slot_count = self.slots.len();
        let mut slot_used = vec![false; slot_count];
        let mut unassigned = Vec::new();
        let mut assignments: Vec<(usize, SpriteLook)> = Vec::with_capacity(active_looks.len());

        for look in active_looks {
            if let Some(pos) = (0..slot_count)
                .find(|&i| !slot_used[i] && self.slots[i].assigned_look.as_ref() == Some(&look))
            {
                slot_used[pos] = true;
                assignments.push((pos, look));
            } else {
                unassigned.push(look);
            }
        }
        for look in unassigned {
            if let Some(pos) = (0..slot_count).find(|&i| !slot_used[i]) {
                slot_used[pos] = true;
                assignments.push((pos, look));
            }
        }

        for (i, used) in slot_used.iter().copied().enumerate() {
            if !used {
                self.slots[i].hide(ctx);
            }
        }

        let tick = ctx.world.tick;
        let pool_verts = POOL_QUADS * 4;

        for (slot_idx, look) in assignments {
            let Some(batch) = self.batches.get(&look) else {
                continue;
            };
            let norm_key = look.texture_key.replace('\\', "/").to_ascii_lowercase();
            let tex_id = if let Some(&cached) = self.textures.get(&norm_key) {
                cached
            } else {
                let loaded = load_particle_texture(game_dir, &norm_key, ctx);
                if loaded.is_some() {
                    register_material_modes(&mut self.materials_by_tex, loaded, ctx);
                }
                if let Some(short) = norm_key.strip_prefix("textures/") {
                    self.textures.insert(short.to_owned(), loaded);
                }
                self.textures.insert(norm_key, loaded);
                loaded
            };

            let blend_mode = blend_mode_of(&look);
            let mat_slot = if let Some(&pre) = self.materials_by_tex.get(&(tex_id, blend_mode)) {
                pre
            } else {
                register_material_modes(&mut self.materials_by_tex, tex_id, ctx);
                self.materials_by_tex
                    .get(&(tex_id, blend_mode))
                    .copied()
                    .unwrap_or(self.slots[slot_idx].material_slot)
            };

            let slot = &mut self.slots[slot_idx];
            slot.refit_accum_s += dt;
            let was_hidden = slot
                .entity
                .and_then(|ent| ctx.world.renderables.get(ent))
                .is_none_or(|r| !r.visible);
            let look_changed = slot.assigned_look.as_ref() != Some(&look);
            let need_refit = look_changed
                || was_hidden
                || (slot.refit_accum_s >= 0.016 && crate::models::try_take_blas_refit_budget(1));

            if need_refit {
                let drawn_quads = batch.quad_count().min(POOL_QUADS);
                let drawn_verts = drawn_quads * 4;
                let mut positions = Vec::with_capacity(pool_verts);
                let mut uvs = Vec::with_capacity(pool_verts);
                let mut packed_colors = Vec::with_capacity(pool_verts);
                for vi in 0..drawn_verts {
                    let m = space::from_xray_position(batch.positions[vi]);
                    positions.push([m.x, m.y, m.z]);
                    uvs.push(batch.uvs.get(vi).copied().unwrap_or([0.0, 0.0]));
                    let col = batch.colors.get(vi).copied().unwrap_or([1.0; 4]);
                    packed_colors.push(monorok::EngineAssetStore::pack_linear_rgba_vertex_color(
                        col,
                    ));
                }
                let collapsed_anchor = positions.first().copied().unwrap_or([0.0, -10_000.0, 0.0]);
                positions.resize(pool_verts, collapsed_anchor);
                uvs.resize(pool_verts, [0.0, 0.0]);
                packed_colors.resize(pool_verts, 1u32);
                let normals = vec![normal; pool_verts];
                ctx.assets.update_deformable_mesh_with_uvs_and_colors(
                    slot.mesh_id,
                    positions,
                    normals,
                    uvs,
                    packed_colors,
                );
                slot.refit_accum_s = 0.0;
                slot.assigned_look = Some(look.clone());
            }

            match slot.entity {
                Some(ent) => {
                    if let Some(r) = ctx.world.renderables.get_mut_tracked(ent, tick) {
                        r.meshlet_asset_id = slot.mesh_id;
                        r.material_slot = mat_slot;
                        r.visible = true;
                    }
                }
                None => {
                    let ent = ctx.world.spawn();
                    ctx.world
                        .transforms
                        .insert_tracked(ent, Transform::IDENTITY, tick);
                    ctx.world.renderables.insert_tracked(
                        ent,
                        Renderable {
                            meshlet_asset_id: slot.mesh_id,
                            material_slot: mat_slot,
                            cast_shadows: false,
                            visible: true,
                            culled: false,
                        },
                        tick,
                    );
                    slot.entity = Some(ent);
                }
            }
        }
    }

    /// Convenience wrapper looking up `game_dir`'s [`ParticleLibrary`] in
    /// `cache` before calling [`Self::step_with_library`].
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        dt: f32,
        paused: bool,
        game_dir: &Path,
        shell: &Shell,
        cam_tf: &Transform,
        cache: &mut ParticleCache,
        surfaces: Option<&mut Surfaces>,
        script_board: Option<&ParticleBoard>,
        ctx: &mut EngineContext,
    ) {
        let library = cache.get(game_dir);
        self.step_with_library(
            dt,
            paused,
            game_dir,
            shell,
            cam_tf,
            library.as_ref(),
            surfaces,
            script_board,
            ctx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::particles::{PA_KILL_OLD, PA_MOVE, PA_SOURCE, PD_POINT, ParticleEffectDef};

    fn push_u32(b: &mut Vec<u8>, v: u32) {
        b.extend_from_slice(&v.to_le_bytes());
    }
    fn push_f32(b: &mut Vec<u8>, v: f32) {
        b.extend_from_slice(&v.to_le_bytes());
    }
    fn push_chunk(to: &mut Vec<u8>, id: u32, data: &[u8]) {
        push_u32(to, id);
        push_u32(to, data.len() as u32);
        to.extend_from_slice(data);
    }
    fn push_point(b: &mut Vec<u8>, p: [f32; 3]) {
        push_u32(b, PD_POINT);
        for v in p.into_iter().chain([0.0; 13]) {
            push_f32(b, v);
        }
    }

    fn make_test_library() -> Arc<ParticleLibrary> {
        let mut list = Vec::new();
        push_u32(&mut list, 3);
        for kind in [PA_SOURCE, PA_MOVE, PA_KILL_OLD] {
            push_u32(&mut list, kind);
            push_u32(&mut list, 0);
            push_u32(&mut list, kind);
            match kind {
                PA_SOURCE => {
                    push_point(&mut list, [0.0, 0.0, 0.0]);
                    push_point(&mut list, [0.0, 1.0, 0.0]);
                    push_point(&mut list, [0.0, 0.0, 0.0]);
                    push_point(&mut list, [0.4, 0.4, 0.4]);
                    push_point(&mut list, [1.0, 0.6, 0.2]);
                    for v in [0.9, 120.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] {
                        push_f32(&mut list, v);
                    }
                }
                PA_KILL_OLD => {
                    push_f32(&mut list, 0.12);
                    push_u32(&mut list, 0);
                }
                _ => {}
            }
        }
        let mut body = Vec::new();
        push_chunk(&mut body, 1, &1u16.to_le_bytes());
        push_chunk(&mut body, 2, b"pfx\\spark_burst\0");
        push_chunk(&mut body, 3, &32u32.to_le_bytes());
        push_chunk(&mut body, 4, &list);
        let flags = ParticleEffectDef::SPRITE | ParticleEffectDef::TIME_LIMIT;
        push_chunk(&mut body, 5, &flags.to_le_bytes());
        push_chunk(&mut body, 7, b"particles\\alpha_add\0pfx\\pfx_spark\0");
        push_chunk(&mut body, 8, &0.08f32.to_le_bytes());

        let mut effects = Vec::new();
        push_chunk(&mut effects, 0, &body);
        let mut file = Vec::new();
        push_chunk(&mut file, 3, &effects);

        let mut lib = ParticleLibrary::default();
        lib.load(&file);
        Arc::new(lib)
    }

    #[test]
    fn particle_burst_expands_into_monorok_mesh_and_notifies_script_board_on_finish() {
        let lib = make_test_library();
        let board = ParticleBoard::default();
        board.set_library(Some(lib.clone()));

        let handle = board.start("pfx\\spark_burst", [0.0, 1.5, 4.0]);
        assert!(handle > 0);
        assert!(board.playing(handle));

        let mut ctx = EngineContext::default();
        let fake_dir = PathBuf::from("/tmp/noolith_particles_test");
        let shell = Shell::new(None, fake_dir.clone());
        let cam_tf = Transform::from_xyz(0.0, 1.5, 0.0);
        let mut lp = LevelParticles::default();

        // Frame 0: starts the script particle effect and uploads a batched sprite mesh!
        lp.step_with_library(
            1.0 / 30.0,
            false,
            &fake_dir,
            &shell,
            &cam_tf,
            Some(&lib),
            None,
            Some(&board),
            &mut ctx,
        );
        assert_eq!(lp.active_emitter_count(), 1);
        assert!(lp.live_quad_count() >= 2);
        assert_eq!(ctx.world.renderables.len(), 1);

        // Advance past the 0.08s time limit + 0.12s particle max age so the one-shot finishes.
        for _ in 0..12 {
            lp.step_with_library(
                0.04,
                false,
                &fake_dir,
                &shell,
                &cam_tf,
                Some(&lib),
                None,
                Some(&board),
                &mut ctx,
            );
        }
        assert_eq!(lp.active_emitter_count(), 0);
        assert!(!board.playing(handle));

        lp.clear(&mut ctx);
        assert_eq!(ctx.world.renderables.len(), 0);
    }

    #[test]
    fn gpu_particle_mode_enqueues_compute_dispatch_and_retires_finished_status() {
        let lib = make_test_library();
        let board = ParticleBoard::default();
        board.set_library(Some(lib.clone()));
        let handle = board.start("pfx\\spark_burst", [0.0, 1.5, 4.0]);

        let mut ctx = EngineContext::default();
        ctx.assets.set_xray_particles_gpu_supported(true);
        let fake_dir = PathBuf::from("/tmp/noolith_gpu_particles_test");
        let shell = Shell::new(None, fake_dir.clone());
        let cam_tf = Transform::from_xyz(0.0, 1.5, 0.0);
        let mut lp = LevelParticles::default();

        lp.step_with_library(
            1.0 / 60.0,
            false,
            &fake_dir,
            &shell,
            &cam_tf,
            Some(&lib),
            None,
            Some(&board),
            &mut ctx,
        );
        assert_eq!(lp.active_emitter_count(), 1);
        assert!(lp.live_quad_count() >= 32);

        let mut queued = Vec::new();
        ctx.assets.drain_xray_particle_dispatches_into(&mut queued);
        assert_eq!(queued.len(), 1);
        assert!(queued[0].static_tables.is_some());
        assert_eq!(queued[0].quad_spans.len(), 1);

        // Simulate frame 2 completion reporting player 0 finished (`0`).
        lp.step_with_library(
            1.0 / 60.0,
            false,
            &fake_dir,
            &shell,
            &cam_tf,
            Some(&lib),
            None,
            Some(&board),
            &mut ctx,
        );
        ctx.assets.set_xray_particle_status(2, &[0]);
        lp.step_with_library(
            1.0 / 60.0,
            false,
            &fake_dir,
            &shell,
            &cam_tf,
            Some(&lib),
            None,
            Some(&board),
            &mut ctx,
        );
        assert_eq!(lp.active_emitter_count(), 0);
        assert!(!board.playing(handle));
    }
}
