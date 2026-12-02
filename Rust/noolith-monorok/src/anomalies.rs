//! Anomalous zones, campfires, gravitational telekinesis (`ZoneLift`), blowout
//! wind & `.ppe` camera effectors, `lanims.xr` dynamic lights, and blowout
//! artefact spawning on Monorok. Port of `UNoolithAnomalySubsystem`
//! (`NoolithAnomalies.cpp` on `unreal-last`) and `anomalies.rs` (on
//! `bevy-last`).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

use monorok::EngineContext;
use monorok::core::Vec3;
use monorok::ecs::{Entity, PointLight, Transform};
use monorok::physics::BodyHandle;
use noolith_data::anm::ObjectMotion;
use noolith_data::conversion::converted_from;
use noolith_data::game::anomaly::{
    Zone, ZoneArtefact, ZoneFrame, ZoneGravity, ZoneHit, ZoneKind, ZoneLift, ZoneLiftKind,
    ZoneObject, ZonePull,
};
use noolith_data::game::post_process::{
    PostProcessAnimation, PostProcessEffectors, PostProcessInfo,
};
use noolith_data::light_animations::LightAnimationLibrary;
use noolith_data::occlusion::SomMesh;
use noolith_data::vfs::Vfs;
use noolith_game::animation::Animator;
use noolith_game::spawn::SpawnZone;
use noolith_script::player::PlayerGame;

use crate::bullets::BulletsState;
use crate::items::LevelItems;
use crate::lamps::lumens_of;
use crate::level::draw_settings;
use crate::materials::DrawSettings;
use crate::models::{self, AnimatedInstance, Placing, RuntimeModels};
use crate::people::{Hurt, PeopleState};
use crate::physics::LevelPhysics;
use crate::player::LevelPlayer;
use crate::scripts::Scripts;
use crate::shell::Shell;
use crate::sound::{PlaySound, SoundCategory, SoundSystem};
use crate::{LevelChoice, log_debug, log_info, log_trace, space};

const ACTOR_RADIUS: f32 = 0.9;
const ACTOR_MASS: f32 = 80.0;
pub const ACTOR_ZONE_ID: u32 = 1;
const CREATURE_MASS: f32 = 70.0;
const MOST_THROWN: f32 = 10.0;
const MOST_PUSHED: f32 = 30.0;
const LIFT_WEAK: f32 = 0.6;
const LIFT_STRONG: f32 = 3.0;
const PLAYER_NO_GRAVITY: f32 = 0.1;
const NEAR_MARGIN: f32 = 1.0;
const LARGEST_RADIUS: f32 = 1.5;
const CELL_SIZE_M: f32 = 16.0;
const LIGHTS_SHOWN_M: f32 = 18.0;

/// Particle command emitted by an anomalous zone (`particles.rs`).
#[derive(Clone, Debug)]
pub enum AnomalyParticleCmd {
    Start {
        owner: u64,
        effect: String,
        transform: Transform,
    },
    OneShot {
        effect: String,
        transform: Transform,
    },
    Move {
        owner: u64,
        position: Vec3,
    },
    Stop {
        owner: u64,
        deferred: bool,
    },
}

/// Per-frame anomaly `.ppe` post-process and camera shake output.
#[derive(Clone, Default)]
pub struct AnomalyCameraFx {
    pub post_process: Option<PostProcessInfo>,
    pub shake_pitch: f32,
    pub shake_roll: f32,
}

/// Localized wind/vortex gust source emitted by an active nearby anomaly so
/// `LevelGrass` bends grass blades around gravitational/thermal zones.
#[derive(Clone, Copy, Debug)]
pub struct AnomalyWindSource {
    pub position: Vec3,
    pub radius: f32,
    pub radial_push: f32,
    pub swirl: f32,
}

/// Tracks overlapping no-gravity zones for `id` (`normal_gravity = true` when
/// exiting a zone, `false` when entering). Returns whether `id` remains inside
/// at least one no-gravity zone.
pub fn update_no_gravity(counts: &mut HashMap<u32, usize>, id: u32, normal_gravity: bool) -> bool {
    if normal_gravity {
        if let Some(count) = counts.get_mut(&id) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                counts.remove(&id);
                return false;
            }
            return true;
        }
        false
    } else {
        *counts.entry(id).or_insert(0) += 1;
        true
    }
}

fn cell_of(at: [f32; 3]) -> (i32, i32) {
    (
        (at[0] / CELL_SIZE_M).floor() as i32,
        (at[2] / CELL_SIZE_M).floor() as i32,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum FeltKey {
    Creature(u16),
    Item(u32),
    Corpse(u16),
    Bolt(u32),
}

struct Felt {
    object: ZoneObject,
    bodies: Vec<BodyHandle>,
    flesh: Option<u16>,
}

struct Lift {
    target: Vec3,
    speed: f32,
    until_s: f32,
}

#[derive(Default)]
struct Done {
    hits: Vec<ZoneHit>,
    pulls: Vec<ZonePull>,
    lifts: Vec<ZoneLift>,
    gravity: Vec<ZoneGravity>,
    artefacts: Vec<ZoneArtefact>,
}

struct AnomalyEntry {
    zone: Zone,
    spawn_pos: [f32; 3],
    motion_name: String,
    torrid_motion: Option<Option<(ObjectMotion, f32)>>,
    idle_state: Option<i32>,
    idle_sound_owner: Option<u64>,
    idle_particle_owner: Option<u64>,
    idle_light: Option<Entity>,
    blowout_light: Option<Entity>,
    model: Option<AnimatedInstance>,
    visual: Option<(String, Transform)>,
    model_pending: bool,
    distant_accum_s: f32,
}

#[derive(Default)]
struct ZonePpeState {
    effectors: PostProcessEffectors,
    cache: HashMap<String, Option<Rc<PostProcessAnimation>>>,
    active: HashSet<i32>,
    clock: f32,
    explode_shake: f32,
}

/// Complete level anomaly simulation state.
#[derive(Default)]
pub struct AnomaliesState {
    zones: Vec<AnomalyEntry>,
    initialized: bool,
    sync_timer_s: f32,
    frame: ZoneFrame,
    animations: Option<Option<LightAnimationLibrary>>,
    ids: HashMap<FeltKey, u32>,
    next_id: u32,
    next_pfx_owner: u64,
    felt: Vec<Felt>,
    by_id: HashMap<u32, usize>,
    cells: HashMap<(i32, i32), Vec<usize>>,
    done: Done,
    lifted: HashMap<u32, Lift>,
    no_gravity: HashMap<u32, usize>,
    object_particles: HashMap<(usize, u32, String), u64>,
    source_vfs: Option<Option<Vfs>>,
    drawn_with: Option<DrawSettings>,
    ppe: ZonePpeState,
    pub camera_fx: AnomalyCameraFx,
}

impl AnomaliesState {
    /// Returns active nearby gravitational/thermal anomaly wind sources within
    /// `max_dist_m` of `eye` for `LevelGrass` blade bending.
    #[must_use]
    pub fn nearby_wind_sources(&self, eye: Vec3, max_dist_m: f32) -> Vec<AnomalyWindSource> {
        let max_sq = max_dist_m * max_dist_m;
        let mut out = Vec::new();
        for anomaly in &self.zones {
            if !anomaly.zone.enabled() {
                continue;
            }
            let kind = anomaly.zone.settings().kind;
            let (radial_push, swirl) = match kind {
                ZoneKind::Mincer => (-0.11, 0.16),
                ZoneKind::MosquitoBald => (0.10, 0.05),
                ZoneKind::Torrid => (0.14, 0.08),
                ZoneKind::Campfire if anomaly.zone.is_on() => (0.04, 0.03),
                _ => continue,
            };
            let pos = space::from_xray_position(anomaly.zone.centre());
            if (pos - eye).length_sq() > max_sq {
                continue;
            }
            out.push(AnomalyWindSource {
                position: pos,
                radius: anomaly.zone.radius().clamp(1.2, 8.0) * 1.6,
                radial_push,
                swirl,
            });
            if out.len() >= 12 {
                break;
            }
        }
        out
    }

    pub fn clear(&mut self, sound_sys: &mut SoundSystem, ctx: &mut EngineContext) {
        for mut z in self.zones.drain(..) {
            if let Some(owner) = z.idle_sound_owner.take() {
                sound_sys.stop_owner(owner, ctx);
            }
            if let Some(ent) = z.idle_light.take() {
                ctx.world.despawn(ent);
            }
            if let Some(ent) = z.blowout_light.take() {
                ctx.world.despawn(ent);
            }
            if let Some(m) = z.model.take() {
                m.despawn(ctx);
            }
        }
        self.initialized = false;
        self.sync_timer_s = 0.0;
        self.animations = None;
        self.ids.clear();
        self.felt.clear();
        self.by_id.clear();
        self.cells.clear();
        self.done = Done::default();
        self.lifted.clear();
        self.no_gravity.clear();
        self.object_particles.clear();
        self.source_vfs = None;
        self.drawn_with = None;
        self.ppe = ZonePpeState::default();
        self.camera_fx = AnomalyCameraFx::default();
    }

    fn setup_if_needed(&mut self, spawn_zones: &[SpawnZone], player_game: &PlayerGame) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        let ini = player_game.system_ini();
        for spawn in spawn_zones {
            let mut zone = Zone::default();
            if !zone.setup(
                ini,
                &spawn.section,
                spawn.kind,
                &spawn.state,
                &spawn.position,
                &spawn.angles,
            ) {
                log_debug!("Noolith: anomaly {} couldn't be set up", spawn.section);
                continue;
            }
            log_trace!(
                "Noolith: anomaly {} ({:?}) at {:?}",
                spawn.section,
                spawn.kind,
                zone.position()
            );
            let visual = (!spawn.state.visual.is_empty()).then(|| {
                (
                    spawn.state.visual.clone(),
                    space::instance(&spawn.transform),
                )
            });
            let phase = (self.zones.len() & 7) as f32 * 0.03;
            self.zones.push(AnomalyEntry {
                zone,
                spawn_pos: spawn.position,
                motion_name: spawn.state.motion.clone(),
                torrid_motion: None,
                idle_state: None,
                idle_sound_owner: None,
                idle_particle_owner: None,
                idle_light: None,
                blowout_light: None,
                model: None,
                model_pending: visual.is_some(),
                visual,
                distant_accum_s: phase,
            });
        }
        if !self.zones.is_empty() {
            log_info!("Noolith: {} anomalies", self.zones.len());
        }
    }

    /// Initializes `spawn_zones` and synchronously pre-loads all anomaly visual
    /// models (burnt fuzz, mines, etc.) during level load so Frame 0 builds a
    /// single `VulkanAaaaPipeline` with zero mid-play `topology_generation` bumps.
    pub fn warm_up(
        &mut self,
        game_dir: &Path,
        spawn_zones: &[SpawnZone],
        shell: &Shell,
        player_game: &PlayerGame,
        runtime_models: &mut RuntimeModels,
        ctx: &mut EngineContext,
    ) {
        self.setup_if_needed(spawn_zones, player_game);
        let settings = draw_settings(shell);
        self.drawn_with = Some(settings);
        let mut unique_vis: Vec<String> = Vec::new();
        for anomaly in &self.zones {
            if let Some((ref v, _)) = anomaly.visual
                && !unique_vis.contains(v)
            {
                unique_vis.push(v.clone());
            }
        }
        for v in &unique_vis {
            let _ = runtime_models.ask(game_dir, v, "anomaly model");
        }
        let npc_mesh_cap = models::MAX_STORE_MESHES.saturating_sub(models::RESERVED_HUD_MESHES);
        for anomaly in &mut self.zones {
            if !anomaly.model_pending {
                continue;
            }
            anomaly.model_pending = false;
            if ctx.assets.mesh_count() >= npc_mesh_cap {
                continue;
            }
            let Some((vis_name, place)) = anomaly.visual.clone() else {
                continue;
            };
            let Some(rm) = runtime_models.get(game_dir, &vis_name, "anomaly model", ctx) else {
                continue;
            };
            let mut animator = Animator::new(rm.scene.skeleton.clone(), rm.scene.sets.clone());
            if !animator.play(anomaly.zone.startup_animation()) {
                animator.play_idle();
            }
            anomaly.model = Some(models::spawn_runtime(
                &rm,
                animator,
                Placing {
                    place,
                    shadows: true,
                    hold_root: true,
                    hidden: &[],
                },
                &settings,
                ctx,
            ));
        }
    }

    fn sync_visual_models(
        &mut self,
        game_dir: &Path,
        shell: &Shell,
        runtime_models: &mut RuntimeModels,
        ctx: &mut EngineContext,
    ) {
        let settings = draw_settings(shell);
        if self.drawn_with != Some(settings) {
            for anomaly in &mut self.zones {
                if let Some(m) = anomaly.model.take() {
                    m.despawn(ctx);
                }
                anomaly.model_pending = anomaly.visual.is_some();
            }
            self.drawn_with = Some(settings);
        }
        for anomaly in &mut self.zones {
            if !anomaly.model_pending {
                continue;
            }
            let Some((vis_name, place)) = anomaly
                .visual
                .as_ref()
                .filter(|(v, _)| runtime_models.ask(game_dir, v, "anomaly model"))
                .cloned()
            else {
                continue;
            };
            anomaly.model_pending = false;
            let Some(rm) = runtime_models.get(game_dir, &vis_name, "anomaly model", ctx) else {
                continue;
            };
            let mut animator = Animator::new(rm.scene.skeleton.clone(), rm.scene.sets.clone());
            if !animator.play(anomaly.zone.startup_animation()) {
                animator.play_idle();
            }
            anomaly.model = Some(models::spawn_runtime(
                &rm,
                animator,
                Placing {
                    place,
                    shadows: true,
                    hold_root: true,
                    hidden: &[],
                },
                &settings,
                ctx,
            ));
        }
    }

    fn gather(
        &mut self,
        cam_eye: Vec3,
        player: &LevelPlayer,
        people: &PeopleState,
        items: &LevelItems,
        bullets: &BulletsState,
        physics: &LevelPhysics,
    ) {
        self.felt.clear();
        if !player.rules.waiting {
            let feet = player.feet();
            let [vx, vy, vz] = player.rules.velocity;
            self.felt.push(Felt {
                object: ZoneObject {
                    id: ACTOR_ZONE_ID,
                    position: space::xray_position(feet),
                    centre: space::xray_position(feet + Vec3::Y * ACTOR_RADIUS),
                    radius: ACTOR_RADIUS,
                    mass: ACTOR_MASS,
                    speed: (vx * vx + vy * vy + vz * vz).sqrt(),
                    creature: true,
                    alive: !player.rules.dead,
                    actor: true,
                    physics: true,
                    ..ZoneObject::default()
                },
                bodies: Vec::new(),
                flesh: None,
            });
        }

        let ids = &mut self.ids;
        let next_id = &mut self.next_id;
        let mut alloc_id = |key: FeltKey| -> u32 {
            *ids.entry(key).or_insert_with(|| {
                *next_id = (*next_id).max(ACTOR_ZONE_ID) + 1;
                *next_id
            })
        };

        for st in people.standing_creatures() {
            self.felt.push(Felt {
                object: ZoneObject {
                    id: alloc_id(FeltKey::Creature(st.id)),
                    position: space::xray_position(st.feet),
                    centre: space::xray_position(st.feet + st.centre_offset),
                    radius: st.radius,
                    mass: CREATURE_MASS,
                    creature: true,
                    alive: st.alive,
                    physics: false,
                    ..ZoneObject::default()
                },
                bodies: Vec::new(),
                flesh: Some(st.id),
            });
        }

        let mut push_body_shell = |key: FeltKey,
                                   bodies: &[BodyHandle],
                                   flesh: Option<u16>,
                                   artefact: bool,
                                   bolt: bool| {
            let mut sum_pos = Vec3::ZERO;
            let mut count = 0usize;
            let mut total_mass = 0.0f32;
            let mut first_speed = 0.0f32;
            for &bh in bodies {
                if let Some(b) = physics.jolt.body(bh)
                    && b.layers.memberships != 0
                {
                    if count == 0 {
                        first_speed = b.velocity.length();
                    }
                    sum_pos += b.position;
                    if b.inv_mass > 0.0 {
                        total_mass += 1.0 / b.inv_mass;
                    }
                    count += 1;
                }
            }
            if count == 0 {
                return;
            }
            let centre = sum_pos / (count as f32);
            let mut reach = 0.0f32;
            for &bh in bodies {
                if let Some(b) = physics.jolt.body(bh) {
                    reach = reach.max((b.position - centre).length());
                }
            }
            self.felt.push(Felt {
                object: ZoneObject {
                    id: alloc_id(key),
                    position: space::xray_position(centre),
                    centre: space::xray_position(centre),
                    radius: (reach + 0.15).clamp(0.05, LARGEST_RADIUS),
                    mass: total_mass.max(0.2),
                    speed: first_speed,
                    creature: flesh.is_some(),
                    alive: false,
                    artefact,
                    bolt,
                    physics: true,
                    ..ZoneObject::default()
                },
                bodies: bodies.to_vec(),
                flesh,
            });
        };

        for (cid, cbodies) in people.corpse_shells() {
            push_body_shell(FeltKey::Corpse(cid), &cbodies, Some(cid), false, false);
        }
        let item_gather_dist_sq = 165.0 * 165.0;
        for entry in items.entries.values() {
            let near_cam = entry
                .bodies
                .first()
                .and_then(|&bh| physics.jolt.body(bh))
                .is_some_and(|b| (b.position - cam_eye).length_sq() <= item_gather_dist_sq);
            if !near_cam {
                continue;
            }
            push_body_shell(
                FeltKey::Item(entry.id),
                &entry.bodies,
                None,
                entry.artefact,
                false,
            );
        }
        for b_bodies in bullets.bolt_shells() {
            if let Some(&first) = b_bodies.first() {
                push_body_shell(FeltKey::Bolt(first.index), &b_bodies, None, false, true);
            }
        }

        self.by_id.clear();
        for cell_vec in self.cells.values_mut() {
            cell_vec.clear();
        }
        for (idx, felt) in self.felt.iter().enumerate() {
            self.by_id.insert(felt.object.id, idx);
            self.cells
                .entry(cell_of(felt.object.centre))
                .or_default()
                .push(idx);
        }
        if self.cells.len() > 256 {
            self.cells.retain(|_, v| !v.is_empty());
        }
        let active_ids = &self.by_id;
        self.ids.retain(|_, id| active_ids.contains_key(id));
    }

    /// Steps all level anomalies, returning `(creature_hurts, particle_commands)`.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn step(
        &mut self,
        dt: f32,
        now_s: f32,
        paused: bool,
        choice: &LevelChoice,
        spawn_zones: &[SpawnZone],
        shell: &Shell,
        player: &mut LevelPlayer,
        player_game: &Rc<PlayerGame>,
        scripts: Option<&Scripts>,
        people: &PeopleState,
        items: &mut LevelItems,
        bullets: &BulletsState,
        physics: &mut LevelPhysics,
        runtime_models: &mut RuntimeModels,
        sound_sys: &mut SoundSystem,
        som: Option<&SomMesh>,
        ctx: &mut EngineContext,
    ) -> (Vec<Hurt>, Vec<AnomalyParticleCmd>) {
        let mut hurts = Vec::new();
        let mut pfx_cmds = Vec::new();

        self.setup_if_needed(spawn_zones, player_game);
        self.sync_visual_models(&choice.game_dir, shell, runtime_models, ctx);
        if self.zones.is_empty() || paused || dt <= 0.0 {
            if self.zones.is_empty() {
                self.camera_fx = AnomalyCameraFx::default();
            }
            return (hurts, pfx_cmds);
        }

        let cam_eye = ctx.environment.camera_eye;
        self.gather(cam_eye, player, people, items, bullets, physics);

        self.ppe.clock += dt;
        self.ppe.explode_shake = (self.ppe.explode_shake - dt * 1.8).max(0.0);
        let mut max_wind = 0.0f32;
        let animations = self.animations.get_or_insert_with(|| {
            let bytes = std::fs::read(choice.game_dir.join("lanims.xr")).ok()?;
            let mut lib = LightAnimationLibrary::default();
            lib.load(&bytes).then_some(lib)
        });

        let cam_xray = space::xray_position(cam_eye);
        let core = scripts.map(|s| s.engine.core());
        self.sync_timer_s -= dt;
        let do_zone_sync = self.sync_timer_s <= 0.0;
        if do_zone_sync {
            self.sync_timer_s = 0.25;
        }
        let zone_syncs = if do_zone_sync {
            core.map(|c| c.world_zone_syncs()).unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut sync_grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (si, s) in zone_syncs.iter().enumerate() {
            sync_grid
                .entry(cell_of(s.spawn_position))
                .or_default()
                .push(si);
        }
        let lamp_intensity = shell.settings.get("noolith.LampIntensity");
        let mut nearby: Vec<ZoneObject> = Vec::new();

        for (zone_idx, anomaly) in self.zones.iter_mut().enumerate() {
            if do_zone_sync {
                let scell = cell_of(anomaly.spawn_pos);
                let mut matched_sync = None;
                'sync_search: for sx in (scell.0 - 1)..=(scell.0 + 1) {
                    for sz in (scell.1 - 1)..=(scell.1 + 1) {
                        for &si in sync_grid.get(&(sx, sz)).into_iter().flatten() {
                            let s = &zone_syncs[si];
                            let dx = s.spawn_position[0] - anomaly.spawn_pos[0];
                            let dy = s.spawn_position[1] - anomaly.spawn_pos[1];
                            let dz = s.spawn_position[2] - anomaly.spawn_pos[2];
                            if dx * dx + dy * dy + dz * dz <= 2.25 {
                                matched_sync = Some(s);
                                break 'sync_search;
                            }
                        }
                    }
                }
                if let Some(sync) = matched_sync {
                    if anomaly.zone.settings().kind == ZoneKind::Campfire {
                        if anomaly.zone.is_on() != sync.campfire_on {
                            if sync.campfire_on {
                                anomaly.zone.turn_on(&mut self.frame);
                            } else {
                                anomaly.zone.turn_off(&mut self.frame);
                            }
                            for eff in &self.frame.effects {
                                if !eff.particles.is_empty() {
                                    pfx_cmds.push(AnomalyParticleCmd::OneShot {
                                        effect: eff.particles.clone(),
                                        transform: Transform::from_position(
                                            space::from_xray_position(eff.position),
                                        ),
                                    });
                                }
                            }
                        }
                    } else {
                        if anomaly.zone.enabled() != sync.anomaly_enabled {
                            anomaly
                                .zone
                                .set_enabled(sync.anomaly_enabled, &mut self.frame);
                        }
                        if sync.anomaly_power > 0.0 && (sync.anomaly_power - 1.0).abs() > 1e-4 {
                            anomaly.zone.set_max_power(sync.anomaly_power);
                        }
                    }
                }
            }

            if !anomaly.motion_name.is_empty() {
                let loaded = anomaly.torrid_motion.get_or_insert_with(|| {
                    load_torrid_motion(choice, &mut self.source_vfs, &anomaly.motion_name)
                        .map(|m| (m, 0.0))
                });
                if let Some((motion, cur_t)) = loaded {
                    let dur = motion.duration().max(0.05);
                    *cur_t = (*cur_t + dt).rem_euclid(dur);
                    let (pos, _) = motion.evaluate(*cur_t);
                    anomaly.zone.set_position(pos);
                    let mono_pos = space::from_xray_position(pos);
                    if let Some(owner) = anomaly.idle_sound_owner {
                        sound_sys.retune_owner(
                            owner,
                            Some(mono_pos),
                            1.0,
                            None,
                            som,
                            cam_eye,
                            shell,
                            ctx,
                        );
                    }
                    if let Some(pfx_owner) = anomaly.idle_particle_owner {
                        pfx_cmds.push(AnomalyParticleCmd::Move {
                            owner: pfx_owner,
                            position: mono_pos,
                        });
                    }
                }
            }

            let z_pos = anomaly.zone.position();
            let cdx = z_pos[0] - cam_xray[0];
            let cdy = z_pos[1] - cam_xray[1];
            let cdz = z_pos[2] - cam_xray[2];
            let dist_cam_sq = cdx * cdx + cdy * cdy + cdz * cdz;
            let step_dt = if dist_cam_sq > 110.0 * 110.0
                && anomaly.motion_name.is_empty()
                && anomaly.idle_state.is_some()
                && anomaly.blowout_light.is_none()
            {
                anomaly.distant_accum_s += dt;
                if anomaly.distant_accum_s < 0.25 {
                    continue;
                }
                let sdt = anomaly.distant_accum_s;
                anomaly.distant_accum_s = 0.0;
                sdt
            } else {
                anomaly.distant_accum_s = 0.0;
                dt
            };

            let centre = anomaly.zone.centre();
            let around = anomaly.zone.radius() + LARGEST_RADIUS + NEAR_MARGIN;
            let low = cell_of([centre[0] - around, 0.0, centre[2] - around]);
            let high = cell_of([centre[0] + around, 0.0, centre[2] + around]);
            nearby.clear();
            if dist_cam_sq <= 165.0 * 165.0 {
                for x in low.0..=high.0 {
                    for z in low.1..=high.1 {
                        for &idx in self.cells.get(&(x, z)).into_iter().flatten() {
                            let obj = &self.felt[idx].object;
                            let reach = anomaly.zone.radius() + obj.radius + NEAR_MARGIN;
                            let d = [0, 1, 2].map(|i| obj.centre[i] - centre[i]);
                            if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= reach * reach {
                                nearby.push(*obj);
                            }
                        }
                    }
                }
            }

            anomaly
                .zone
                .update(step_dt, &nearby, &cam_xray, &mut self.frame);

            let z_settings = anomaly.zone.settings();
            let want_idle = if anomaly.zone.enabled() {
                1
            } else if z_settings.kind == ZoneKind::Campfire {
                0
            } else {
                -1
            };
            let snd_name = match want_idle {
                1 => z_settings.idle_sound.as_str(),
                0 => z_settings.disabled_sound.as_str(),
                _ => "",
            };
            if anomaly.idle_state != Some(want_idle) {
                anomaly.idle_state = Some(want_idle);
                if let Some(old_snd) = anomaly.idle_sound_owner.take() {
                    sound_sys.stop_owner(old_snd, ctx);
                }
                if let Some(old_pfx) = anomaly.idle_particle_owner.take() {
                    pfx_cmds.push(AnomalyParticleCmd::Stop {
                        owner: old_pfx,
                        deferred: true,
                    });
                }
                let pfx_name = match want_idle {
                    1 => z_settings.idle_particles.as_str(),
                    0 => z_settings.disabled_particles.as_str(),
                    _ => "",
                };
                if !pfx_name.is_empty() {
                    self.next_pfx_owner = self.next_pfx_owner.wrapping_add(1).max(1);
                    let owner = self.next_pfx_owner;
                    anomaly.idle_particle_owner = Some(owner);
                    pfx_cmds.push(AnomalyParticleCmd::Start {
                        owner,
                        effect: pfx_name.to_owned(),
                        transform: Transform::from_position(space::from_xray_position(
                            anomaly.zone.position(),
                        )),
                    });
                }
            }
            if !snd_name.is_empty() && dist_cam_sq <= 85.0 * 85.0 {
                if anomaly.idle_sound_owner.is_none() {
                    let owner = sound_sys.alloc_owner_id();
                    anomaly.idle_sound_owner = Some(owner);
                    let _ = sound_sys.play(
                        &choice.game_dir,
                        &PlaySound {
                            sound: snd_name.to_owned(),
                            at: Some(space::from_xray_position(anomaly.zone.position())),
                            volume: 1.0,
                            pitch: 1.0,
                            looped: true,
                            owner: Some(owner),
                            distances: None,
                            category: SoundCategory::Ambient,
                        },
                        som,
                        cam_eye,
                        shell,
                        ctx,
                    );
                }
            } else if dist_cam_sq > 100.0 * 100.0
                && let Some(old_snd) = anomaly.idle_sound_owner.take()
            {
                sound_sys.stop_owner(old_snd, ctx);
            }

            for eff in &self.frame.effects {
                let pos = space::from_xray_position(eff.position);
                if !eff.particles.is_empty() {
                    pfx_cmds.push(AnomalyParticleCmd::OneShot {
                        effect: eff.particles.clone(),
                        transform: Transform::from_position(pos),
                    });
                }
                if !eff.sound.is_empty() {
                    let _ = sound_sys.play(
                        &choice.game_dir,
                        &PlaySound::at(eff.sound.clone(), pos),
                        som,
                        cam_eye,
                        shell,
                        ctx,
                    );
                }
            }

            for op in &self.frame.object_particles {
                let key = (zone_idx, op.id, op.particles.clone());
                if !op.start {
                    if let Some(owner) = self.object_particles.remove(&key) {
                        pfx_cmds.push(AnomalyParticleCmd::Stop {
                            owner,
                            deferred: true,
                        });
                    }
                    continue;
                }
                if op.particles.is_empty() || self.object_particles.contains_key(&key) {
                    continue;
                }
                if let Some(&f_idx) = self.by_id.get(&op.id)
                    && let Some(on) = self.felt.get(f_idx)
                {
                    self.next_pfx_owner = self.next_pfx_owner.wrapping_add(1).max(1);
                    let owner = self.next_pfx_owner;
                    self.object_particles.insert(key, owner);
                    pfx_cmds.push(AnomalyParticleCmd::Start {
                        owner,
                        effect: op.particles.clone(),
                        transform: Transform::from_position(space::from_xray_position(
                            on.object.centre,
                        )),
                    });
                }
            }

            for art in &self.frame.artefacts {
                let pos = space::from_xray_position(art.position);
                if !art.particles.is_empty() {
                    pfx_cmds.push(AnomalyParticleCmd::OneShot {
                        effect: art.particles.clone(),
                        transform: Transform::from_position(pos),
                    });
                }
                if !art.sound.is_empty() {
                    let _ = sound_sys.play(
                        &choice.game_dir,
                        &PlaySound::at(art.sound.clone(), pos),
                        som,
                        cam_eye,
                        shell,
                        ctx,
                    );
                }
            }

            if let Some(ref mut m) = anomaly.model {
                if !self.frame.animation.is_empty() {
                    let _ = m.animator.play(&self.frame.animation);
                }
                m.step(dt, ctx);
            }

            // Queue non-player effects into `self.done`.
            let not_actor = |id: u32| id != ACTOR_ZONE_ID;
            self.done
                .hits
                .extend(self.frame.hits.iter().filter(|h| not_actor(h.id)).cloned());
            self.done
                .pulls
                .extend(self.frame.pulls.iter().filter(|p| not_actor(p.id)).copied());
            self.done.lifts.extend(self.frame.lifts.iter().copied());
            self.done.gravity.extend(
                self.frame
                    .gravity
                    .iter()
                    .filter(|g| not_actor(g.id))
                    .copied(),
            );
            self.done
                .artefacts
                .extend(self.frame.artefacts.iter().cloned());

            // Apply hits, pulls, gravity, and speed limits to the player actor.
            for hit in self.frame.hits.iter().filter(|h| h.id == ACTOR_ZONE_ID) {
                if player.rules.dead {
                    continue;
                }
                player_game.hit_actor(core, &hit.hit);
                if hit.hit.impulse > 0.0 {
                    let thrown = (hit.hit.impulse / ACTOR_MASS).min(MOST_THROWN);
                    for (v, d) in player.rules.velocity.iter_mut().zip(hit.hit.direction) {
                        *v += d * thrown;
                    }
                }
            }
            for pull in self.frame.pulls.iter().filter(|p| p.id == ACTOR_ZONE_ID) {
                for (v, d) in player.rules.velocity.iter_mut().zip(pull.direction) {
                    *v += d * pull.velocity * dt;
                }
            }
            for grav in self.frame.gravity.iter().filter(|g| g.id == ACTOR_ZONE_ID) {
                let inside = update_no_gravity(&mut self.no_gravity, ACTOR_ZONE_ID, grav.on);
                player.rules.gravity_scale = if inside { PLAYER_NO_GRAVITY } else { 1.0 };
            }
            for lim in self
                .frame
                .speed_limits
                .iter()
                .filter(|l| l.id == ACTOR_ZONE_ID)
            {
                let speed = player
                    .rules
                    .velocity
                    .iter()
                    .map(|v| v * v)
                    .sum::<f32>()
                    .sqrt();
                if speed > lim.speed && speed > 0.0 {
                    let scale = lim.speed / speed;
                    for v in &mut player.rules.velocity {
                        *v *= scale;
                    }
                }
            }

            // `.ppe` post-process effector & blowout camera wind/shake.
            let ppe_file = &anomaly.zone.settings().postprocess_file;
            let ppe_id = 20_000 + zone_idx as i32;
            if !ppe_file.is_empty() {
                let factor = anomaly.zone.effector_factor(&cam_xray, 0.0);
                if factor > 0.0 {
                    if !self.ppe.active.contains(&ppe_id) {
                        let anim = self
                            .ppe
                            .cache
                            .entry(ppe_file.clone())
                            .or_insert_with(|| {
                                let rel = ppe_file.replace('\\', "/");
                                let path = if rel.starts_with("anims/") {
                                    choice.game_dir.join(&rel)
                                } else {
                                    choice.game_dir.join("anims").join(&rel)
                                };
                                let bytes = std::fs::read(path).ok()?;
                                let mut a = PostProcessAnimation::default();
                                a.load(&bytes).then(|| Rc::new(a))
                            })
                            .clone();
                        if anim.is_some() {
                            self.ppe.effectors.add(ppe_id, anim, true);
                            self.ppe.active.insert(ppe_id);
                        }
                    }
                    self.ppe.effectors.set_current_factor(ppe_id, factor);
                } else if self.ppe.active.remove(&ppe_id) {
                    self.ppe.effectors.stop(ppe_id, 2.0);
                }
            }

            let wind_reach = (4.0 * anomaly.zone.radius()).max(2.0);
            let dx = cam_xray[0] - centre[0];
            let dy = cam_xray[1] - centre[1];
            let dz = cam_xray[2] - centre[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist < wind_reach {
                let falloff = (1.0 - dist / wind_reach).clamp(0.0, 1.0);
                if self.frame.blowout_light_started {
                    self.ppe.explode_shake = self.ppe.explode_shake.max(falloff * falloff * 0.035);
                }
                if self.frame.wind > 0.0 {
                    let w = self.frame.wind * anomaly.zone.settings().wind_power * falloff;
                    max_wind = max_wind.max(w);
                    if !player.rules.dead && dist > 0.1 {
                        let push = w * 1.5 * dt / dist;
                        player.rules.velocity[0] += dx * push;
                        player.rules.velocity[2] += dz * push;
                    }
                }
            }
            if self.frame.wind > 0.0 {
                let w_power = self.frame.wind * anomaly.zone.settings().wind_power;
                for obj in &nearby {
                    if obj.id == ACTOR_ZONE_ID {
                        continue;
                    }
                    let rx = obj.centre[0] - centre[0];
                    let rz = obj.centre[2] - centre[2];
                    let rlen = (rx * rx + rz * rz).sqrt();
                    if rlen > 0.05 && rlen < wind_reach {
                        let falloff = (1.0 - rlen / wind_reach).clamp(0.0, 1.0);
                        self.done.pulls.push(ZonePull {
                            id: obj.id,
                            direction: [rx / rlen, 0.15, rz / rlen],
                            velocity: 0.0,
                            impulse: w_power * falloff * 18.0 * dt,
                        });
                    }
                }
            }

            // Idle & blowout `PointLight`s within `LIGHTS_SHOWN_M` of camera.
            let base = anomaly.zone.position();
            let shown = (space::from_xray_position(base) - cam_eye).length() < LIGHTS_SHOWN_M;
            let blowout_want =
                anomaly
                    .zone
                    .blowout_light()
                    .filter(|_| shown)
                    .map(|(col, range)| {
                        let h = anomaly.zone.settings().light_height;
                        ([base[0], base[1] + h, base[2]], col, range)
                    });
            let idle_want = anomaly
                .zone
                .idle_light()
                .filter(|_| shown)
                .map(|(range, h)| {
                    let rgba = animations
                        .as_ref()
                        .and_then(|lib| lib.find(&anomaly.zone.settings().idle_light_animation))
                        .map_or([1.0; 4], |anim| anim.color(anomaly.zone.time()));
                    let fade = if anomaly.zone.settings().kind == ZoneKind::Campfire {
                        anomaly.zone.campfire_fade()
                    } else {
                        1.0
                    };
                    (
                        [base[0], base[1] + h, base[2]],
                        [rgba[0] * fade, rgba[1] * fade, rgba[2] * fade],
                        range,
                    )
                });
            update_zone_light(
                &mut anomaly.blowout_light,
                blowout_want,
                lamp_intensity,
                ctx,
            );
            update_zone_light(&mut anomaly.idle_light, idle_want, lamp_intensity, ctx);
        }

        // Apply non-player hits, pulls, telekinesis lifts, no-gravity, and blowout artefacts.
        self.apply_to_world(dt, now_s, physics, &mut hurts);

        let artefacts = std::mem::take(&mut self.done.artefacts);
        for art in artefacts {
            let push = space::xray_direction(art.direction) * art.impulse;
            let _ = items.throw_out(
                player_game,
                &art.section,
                space::from_xray_position(art.position),
                push,
                &choice.game_dir,
                shell,
                physics,
                runtime_models,
                ctx,
            );
        }

        let ppe_info = self.ppe.effectors.update(self.ppe.clock, dt).clone();
        self.camera_fx.post_process = (!ppe_info.is_identity(1e-4)).then_some(ppe_info);
        let shake_amp = self.ppe.explode_shake + max_wind * 0.004;
        if shake_amp > 1e-5 {
            let t = self.ppe.clock;
            self.camera_fx.shake_pitch = (t * 31.0).sin() * shake_amp;
            self.camera_fx.shake_roll = (t * 23.0).cos() * shake_amp * 0.8;
        } else {
            self.camera_fx.shake_pitch = 0.0;
            self.camera_fx.shake_roll = 0.0;
        }

        (hurts, pfx_cmds)
    }

    pub(crate) fn apply_to_world(
        &mut self,
        dt: f32,
        now_s: f32,
        physics: &mut LevelPhysics,
        hurts: &mut Vec<Hurt>,
    ) {
        let push_felt =
            |physics: &mut LevelPhysics, felt: &Felt, dir_xray: [f32; 3], impulse: f32| {
                if impulse <= 0.0 {
                    return;
                }
                let change = space::xray_direction(dir_xray).normalize_or_zero()
                    * (impulse / felt.object.mass.max(0.1)).min(MOST_PUSHED);
                for &bh in &felt.bodies {
                    if let Some(b) = physics.jolt.body_mut(bh)
                        && b.inv_mass > 0.0
                    {
                        b.sleeping = false;
                        b.velocity += change;
                    }
                }
            };

        for hit in self.done.hits.drain(..) {
            if let Some(&idx) = self.by_id.get(&hit.id)
                && let Some(felt) = self.felt.get(idx)
            {
                push_felt(physics, felt, hit.hit.direction, hit.hit.impulse);
                if let Some(cid) = felt.flesh {
                    hurts.push(Hurt {
                        id: cid,
                        hit: hit.hit,
                    });
                }
            }
        }

        for pull in self.done.pulls.drain(..) {
            if let Some(&idx) = self.by_id.get(&pull.id)
                && let Some(felt) = self.felt.get(idx)
            {
                push_felt(physics, felt, pull.direction, pull.impulse);
            }
        }

        for lift in self.done.lifts.drain(..) {
            if lift.kind == ZoneLiftKind::Raise {
                self.lifted.insert(
                    lift.id,
                    Lift {
                        target: space::from_xray_position(lift.target),
                        speed: if lift.strength < 1.0 {
                            LIFT_WEAK
                        } else {
                            LIFT_STRONG
                        },
                        until_s: now_s + lift.time as f32 / 1000.0,
                    },
                );
                continue;
            }
            self.lifted.remove(&lift.id);
            if lift.kind == ZoneLiftKind::Throw
                && let Some(&idx) = self.by_id.get(&lift.id)
                && let Some(felt) = self.felt.get(idx)
            {
                push_felt(physics, felt, lift.direction, lift.impulse);
            }
        }

        for grav in self.done.gravity.drain(..) {
            let _ = update_no_gravity(&mut self.no_gravity, grav.id, grav.on);
        }
        // Counteract downward gravity for any body currently inside a no-gravity zone.
        for (&id, &count) in &self.no_gravity {
            if id == ACTOR_ZONE_ID || count == 0 {
                continue;
            }
            if let Some(&idx) = self.by_id.get(&id)
                && let Some(felt) = self.felt.get(idx)
            {
                for &bh in &felt.bodies {
                    if let Some(b) = physics.jolt.body_mut(bh)
                        && b.inv_mass > 0.0
                    {
                        b.sleeping = false;
                        b.velocity.y += 9.81 * dt;
                    }
                }
            }
        }

        let by_id = &self.by_id;
        let felt_slice = &self.felt;
        self.lifted.retain(|&id, lift| {
            let Some(&idx) = by_id.get(&id) else {
                return false;
            };
            let Some(felt) = felt_slice.get(idx).filter(|f| !f.bodies.is_empty()) else {
                return false;
            };
            if now_s > lift.until_s {
                return false;
            }
            let mut sum = Vec3::ZERO;
            let mut n = 0usize;
            for &bh in &felt.bodies {
                if let Some(b) = physics.jolt.body(bh) {
                    sum += b.position;
                    n += 1;
                }
            }
            if n == 0 {
                return false;
            }
            let centre = sum / (n as f32);
            let to_target = lift.target - centre;
            let len = to_target.length();
            let vel = if len > lift.speed && len > 1e-5 {
                to_target * (lift.speed / len)
            } else {
                to_target
            };
            for &bh in &felt.bodies {
                if let Some(b) = physics.jolt.body_mut(bh)
                    && b.inv_mass > 0.0
                {
                    b.sleeping = false;
                    b.velocity = vel;
                }
            }
            true
        });
    }
}

fn update_zone_light(
    slot: &mut Option<Entity>,
    wanted: Option<([f32; 3], [f32; 3], f32)>,
    lamp_intensity: f32,
    ctx: &mut EngineContext,
) {
    let Some((at_xray, colour, range)) =
        wanted.filter(|(_, col, r)| *r > 0.0 && col.iter().fold(0.0f32, |a, &b| a.max(b)) > 1e-4)
    else {
        if let Some(ent) = slot.take() {
            ctx.world.despawn(ent);
        }
        return;
    };
    let brightest = colour.iter().fold(0.0f32, |a, &b| a.max(b));
    let color = Vec3::new(
        colour[0] / brightest,
        colour[1] / brightest,
        colour[2] / brightest,
    );
    let lumens = lumens_of(brightest * lamp_intensity, range);
    let pos = space::from_xray_position(at_xray);
    let pl = PointLight {
        color,
        intensity_lumens: lumens,
        range_m: range,
        source_radius_m: (range * 0.02).clamp(0.04, 0.35),
        cast_shadows: false,
    };
    let tick = ctx.world.tick;
    match *slot {
        Some(ent) => {
            let pos_unchanged = ctx
                .world
                .transforms
                .get(ent)
                .is_some_and(|tr| (tr.position - pos).length_sq() <= 1e-6);
            if !pos_unchanged {
                ctx.world
                    .transforms
                    .insert_tracked(ent, Transform::from_position(pos), tick);
            }
            let light_unchanged = ctx.world.point_lights.get(ent).is_some_and(|cur| {
                (cur.intensity_lumens - pl.intensity_lumens).abs() <= 1e-3
                    && (cur.range_m - pl.range_m).abs() <= 1e-3
                    && (cur.color - pl.color).length_sq() <= 1e-6
            });
            if !light_unchanged {
                ctx.world.point_lights.insert_tracked(ent, pl, tick);
            }
        }
        None => {
            *slot = Some(ctx.spawn_point_light(pos, pl));
        }
    }
}

fn load_torrid_motion(
    choice: &LevelChoice,
    source_vfs: &mut Option<Option<Vfs>>,
    motion_name: &str,
) -> Option<ObjectMotion> {
    let clean = motion_name.trim().replace('\\', "/");
    if clean.is_empty() {
        return None;
    }
    let with_ext = if clean.to_ascii_lowercase().ends_with(".anm") {
        clean
    } else {
        format!("{clean}.anm")
    };
    let level_path = choice
        .game_dir
        .join("levels")
        .join(&choice.level)
        .join(&with_ext);
    let anims_path = choice.game_dir.join("anims").join(&with_ext);
    let bytes = std::fs::read(&level_path)
        .ok()
        .or_else(|| std::fs::read(&anims_path).ok())
        .or_else(|| {
            let vfs = source_vfs.get_or_insert_with(|| {
                let install = converted_from(&choice.game_dir)?;
                Vfs::new(&install).ok()
            });
            let vfs = vfs.as_ref()?;
            let rel = format!(
                "levels\\{}\\{}",
                choice.level.to_ascii_lowercase(),
                with_ext.replace('/', "\\")
            );
            let entry = vfs.find(&rel)?;
            vfs.read(entry).ok()
        })?;
    let mut motion = ObjectMotion::default();
    motion.load(&bytes).then_some(motion)
}

#[cfg(test)]
mod tests {
    use super::*;
    use monorok::physics::{ColliderShape, RigidBodyDesc};
    use noolith_data::game::combat::Hit;

    #[test]
    fn overlapping_no_gravity_zones_keep_gravity_off_until_last_is_left() {
        let mut counts = HashMap::new();
        assert!(update_no_gravity(&mut counts, ACTOR_ZONE_ID, false));
        assert!(update_no_gravity(&mut counts, ACTOR_ZONE_ID, false));
        assert!(update_no_gravity(&mut counts, ACTOR_ZONE_ID, true));
        assert!(!update_no_gravity(&mut counts, ACTOR_ZONE_ID, true));
        assert!(!update_no_gravity(&mut counts, ACTOR_ZONE_ID, true));
    }

    #[test]
    fn telekinesis_lift_and_zone_hit_push_bodies_and_emit_hurt() {
        let mut physics = LevelPhysics::new(None);
        let body = physics.jolt.add_shaped_body(
            RigidBodyDesc {
                position: Vec3::ZERO,
                velocity: Vec3::ZERO,
                half_extents: Vec3::splat(0.25),
                inv_mass: 1.0 / 10.0,
                restitution: 0.0,
                friction: 0.5,
            },
            ColliderShape::Box {
                half_extents: Vec3::splat(0.25),
            },
        );

        let mut anom = AnomaliesState::default();
        anom.felt.push(Felt {
            object: ZoneObject {
                id: 5,
                mass: 10.0,
                ..ZoneObject::default()
            },
            bodies: vec![body],
            flesh: Some(42),
        });
        anom.by_id.insert(5, 0);

        anom.done.lifts.push(ZoneLift {
            kind: ZoneLiftKind::Raise,
            id: 5,
            target: [0.0, 10.0, 0.0],
            strength: 2.0,
            time: 60_000,
            ..ZoneLift::default()
        });
        let mut hurts = Vec::new();
        anom.apply_to_world(1.0 / 60.0, 1.0, &mut physics, &mut hurts);
        assert!(
            (physics.jolt.body(body).unwrap().velocity - Vec3::Y * LIFT_STRONG).length() < 1e-4
        );

        anom.done.lifts.push(ZoneLift {
            kind: ZoneLiftKind::Throw,
            id: 5,
            direction: [1.0, 0.0, 0.0],
            impulse: 20.0,
            ..ZoneLift::default()
        });
        anom.done.hits.push(ZoneHit {
            id: 5,
            hit: Hit {
                power: 0.5,
                impulse: 1000.0,
                direction: [0.0, 0.0, 1.0],
                ..Hit::default()
            },
        });
        anom.apply_to_world(1.0 / 60.0, 1.1, &mut physics, &mut hurts);
        assert!(anom.lifted.is_empty());
        assert_eq!(hurts.len(), 1);
        assert_eq!(hurts[0].id, 42);
        assert!(physics.jolt.body(body).unwrap().velocity.z < -25.0);
    }
}
