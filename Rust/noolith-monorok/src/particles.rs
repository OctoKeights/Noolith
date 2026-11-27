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
use monorok::{EngineContext, RuntimeMaterialDesc, RuntimeMeshAsset};
use noolith_data::level_spawn::StaticParticle;
use noolith_data::particles::{PVec, ParticleLibrary, ParticlePlayer};
use noolith_data::particles_gpu::{ParticleCollisionRegion, region_ray_pick};
use noolith_game::particles::{
    FrameClock, REGION_HALF_HEIGHT, REGION_HALF_SIZE, REGION_REFRESH, ScriptParticleAction,
    SpriteBatch, SpriteLook, collides, position_seed, quad_indices, read_library, sprite_look,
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

/// Fixed quad capacity per deformable particle pool slot so per-frame
/// particle motion updates via fast GPU `BLAS` refits (`update_deformable_mesh`)
/// without incrementing `EngineAssetStore::topology_generation()`.
const POOL_QUADS: usize = 256;

/// Pre-allocated deformable mesh + material pool slots so newly triggered
/// anomaly, campfire, and combat particle `SpriteLook`s reuse existing GPU
/// `BLAS`es and material descriptors at zero `topology_generation` cost.
const PARTICLE_SLOTS: usize = 20;

/// Atlas tile cap reserved for pre-warmed `textures/pfx/*.ntex` uploads so
/// `PbrAtlasPacker` leaves generous room for UI atlases and HUD/NPC textures.
const PARTICLE_TEXTURE_CAP: usize = 472;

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

fn bind_collision_region(
    player: &mut ParticlePlayer,
    surfaces: &mut Surfaces,
    xray_pos: [f32; 3],
) -> [f32; 3] {
    let region: Arc<ParticleCollisionRegion> =
        Arc::new(surfaces.gather_particle_region(xray_pos, REGION_HALF_SIZE, REGION_HALF_HEIGHT));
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
    let decoded =
        textures::decode_ntex_file_srgb_to_linear_rgba8(&path, textures::MAX_SCENE_TEXTURE_SIDE)?;
    textures::register_texture_capped(
        &mut ctx.assets,
        decoded.width,
        decoded.height,
        decoded.rgba8,
        995,
    )
}

fn material_for_batch(
    look: &SpriteLook,
    tex_id: Option<u32>,
    colors: &[[f32; 4]],
) -> RuntimeMaterialDesc {
    let inv = if colors.is_empty() {
        0.0
    } else {
        1.0 / (colors.len() as f32)
    };
    let mut sum = [0.0f32; 4];
    for c in colors {
        sum[0] += c[0];
        sum[1] += c[1];
        sum[2] += c[2];
        sum[3] += c[3];
    }
    let avg = if colors.is_empty() {
        [1.0, 1.0, 1.0, 1.0]
    } else {
        [sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv]
    };

    if look.additive {
        let glow = if look.use_alpha {
            avg[3].clamp(0.15, 1.0)
        } else {
            1.0
        };
        RuntimeMaterialDesc {
            base_color: [
                (avg[0] * glow).clamp(0.05, 2.0),
                (avg[1] * glow).clamp(0.05, 2.0),
                (avg[2] * glow).clamp(0.05, 2.0),
                1.0,
            ],
            emissive: [
                avg[0] * glow * 2.4,
                avg[1] * glow * 2.4,
                avg[2] * glow * 2.4,
            ],
            metallic: 0.0,
            roughness: 1.0,
            alpha_cutoff: if tex_id.is_some() { 0.18 } else { 0.0 },
            albedo_texture: tex_id,
            ..RuntimeMaterialDesc::default()
        }
    } else {
        RuntimeMaterialDesc {
            base_color: [
                avg[0].clamp(0.05, 1.5),
                avg[1].clamp(0.05, 1.5),
                avg[2].clamp(0.05, 1.5),
                1.0,
            ],
            emissive: [avg[0] * 0.18, avg[1] * 0.18, avg[2] * 0.18],
            metallic: 0.0,
            roughness: 1.0,
            alpha_cutoff: if tex_id.is_some() { 0.22 } else { 0.0 },
            albedo_texture: tex_id,
            ..RuntimeMaterialDesc::default()
        }
    }
}

fn prewarmed_particle_material(tex_id: Option<u32>, additive: bool) -> RuntimeMaterialDesc {
    if additive {
        RuntimeMaterialDesc {
            base_color: [1.0, 0.92, 0.80, 1.0],
            emissive: [1.10, 0.95, 0.78],
            metallic: 0.0,
            roughness: 1.0,
            alpha_cutoff: if tex_id.is_some() { 0.18 } else { 0.0 },
            albedo_texture: tex_id,
            ..RuntimeMaterialDesc::default()
        }
    } else {
        RuntimeMaterialDesc {
            base_color: [0.85, 0.85, 0.85, 1.0],
            emissive: [0.06, 0.06, 0.06],
            metallic: 0.0,
            roughness: 1.0,
            alpha_cutoff: if tex_id.is_some() { 0.22 } else { 0.0 },
            albedo_texture: tex_id,
            ..RuntimeMaterialDesc::default()
        }
    }
}

/// Manages all active particle emitters (`level.ps_static`, anomalies, scripts,
/// weapon shots, bullet impacts, physics debris) and their batched sprite draws
/// on an active level.
#[derive(Default)]
pub struct LevelParticles {
    pending: Vec<PlayParticles>,
    emitters: Vec<ActiveParticleEmitter>,
    batches: HashMap<SpriteLook, SpriteBatch>,
    slots: Vec<ParticlePoolSlot>,
    textures: HashMap<String, Option<u32>>,
    materials_by_tex: HashMap<(Option<u32>, bool), u32>,
    warmed_up: bool,
}

impl LevelParticles {
    #[must_use]
    pub fn active_emitter_count(&self) -> usize {
        self.emitters.len()
    }

    #[must_use]
    pub fn live_quad_count(&self) -> usize {
        self.batches.values().map(SpriteBatch::quad_count).sum()
    }

    fn ensure_material_pair(&mut self, tex_id: Option<u32>, ctx: &mut EngineContext) {
        for additive in [false, true] {
            self.materials_by_tex
                .entry((tex_id, additive))
                .or_insert_with(|| {
                    ctx.assets
                        .register_material(prewarmed_particle_material(tex_id, additive))
                });
        }
    }

    /// Pre-allocates the fixed deformable sprite pool (`PARTICLE_SLOTS`) and
    /// pre-uploads `textures/pfx/*.ntex` + immutable `(tex_id, additive)`
    /// materials during level load so particle rendering never calls
    /// `update_material` or bumps `EngineAssetStore::topology_generation`.
    pub fn warm_up(&mut self, game_dir: &Path, ctx: &mut EngineContext) {
        self.ensure_material_pair(None, ctx);
        let pfx_root = game_dir.join("textures").join("pfx");
        let mut pfx_files = Vec::new();
        collect_pfx_ntex_files(&pfx_root, &mut pfx_files);
        pfx_files.sort();

        let budget = PARTICLE_TEXTURE_CAP.saturating_sub(ctx.assets.texture_count());
        let mut jobs: Vec<(String, PathBuf)> = Vec::new();
        for path in pfx_files {
            if jobs.len() >= budget {
                break;
            }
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
            if key.contains("distort")
                || self.textures.contains_key(key)
                || jobs.iter().any(|(k, _)| k == key)
            {
                continue;
            }
            jobs.push((key.to_owned(), path));
        }

        let job_paths: Vec<PathBuf> = jobs.iter().map(|(_, p)| p.clone()).collect();
        let decoded_list =
            crate::scene::parallel_decode_srgb_files(&job_paths, textures::MAX_SCENE_TEXTURE_SIDE);
        for ((key, _), maybe_decoded) in jobs.into_iter().zip(decoded_list) {
            if ctx.assets.texture_count() >= PARTICLE_TEXTURE_CAP {
                break;
            }
            let id = maybe_decoded.and_then(|decoded| {
                textures::register_texture_capped(
                    &mut ctx.assets,
                    decoded.width,
                    decoded.height,
                    decoded.rgba8,
                    PARTICLE_TEXTURE_CAP,
                )
            });
            if id.is_some() {
                self.ensure_material_pair(id, ctx);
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
        self.batches.clear();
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
                    } else {
                        self.emitters.retain(|em| em.anomaly_owner != Some(owner));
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
                    } else {
                        self.emitters.retain(|em| em.script_handle != Some(handle));
                    }
                }
                ScriptParticleAction::Remove { handle } => {
                    self.pending.retain(|p| p.script_handle != Some(handle));
                    self.emitters.retain(|em| em.script_handle != Some(handle));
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
                        em.region_centre =
                            Some(bind_collision_region(&mut em.player, surf, xray_pos));
                    }
                }

                ms = em.clock.step(dt);
                if ms > 0 {
                    step_jobs += 1;
                }
            }
            step_plan[idx] = (near, will_check_finish, ms);
        }

        if step_jobs >= 8 && emit_len >= 8 {
            let workers = std::thread::available_parallelism()
                .map_or(4, std::num::NonZeroUsize::get)
                .clamp(2, 8);
            let chunk_len = emit_len.div_ceil(workers).max(1);
            std::thread::scope(|scope| {
                for (em_chunk, plan_chunk) in self
                    .emitters
                    .chunks_mut(chunk_len)
                    .zip(step_plan.chunks(chunk_len))
                {
                    scope.spawn(move || {
                        for (em, &(_, _, ms)) in em_chunk.iter_mut().zip(plan_chunk.iter()) {
                            if ms > 0 {
                                em.player.on_frame(ms);
                            }
                        }
                    });
                }
            });
        } else if step_jobs > 0 {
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
            let tex_id = if self.warmed_up {
                self.textures.get(&norm_key).copied().flatten()
            } else if let Some(&cached) = self.textures.get(&norm_key) {
                cached
            } else {
                let loaded = load_particle_texture(game_dir, &norm_key, ctx);
                self.textures.insert(norm_key, loaded);
                loaded
            };

            let mat_slot = if let Some(&pre) = self.materials_by_tex.get(&(tex_id, look.additive)) {
                pre
            } else if self.warmed_up {
                self.materials_by_tex
                    .get(&(None, look.additive))
                    .copied()
                    .unwrap_or(self.slots[slot_idx].material_slot)
            } else {
                let mat_desc = material_for_batch(&look, tex_id, &batch.colors);
                ctx.assets
                    .update_material(self.slots[slot_idx].material_slot, mat_desc);
                self.slots[slot_idx].material_slot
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
                || (slot.refit_accum_s >= 0.030 && crate::models::try_take_blas_refit_budget(1));

            if need_refit {
                let drawn_quads = batch.quad_count().min(POOL_QUADS);
                let drawn_verts = drawn_quads * 4;
                let mut positions = Vec::with_capacity(pool_verts);
                for &p in &batch.positions[..drawn_verts] {
                    let m = space::from_xray_position(p);
                    positions.push([m.x, m.y, m.z]);
                }
                positions.resize(pool_verts, [0.0, -10_000.0, 0.0]);
                let normals = vec![normal; pool_verts];
                ctx.assets
                    .update_deformable_mesh(slot.mesh_id, positions, normals);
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
}
