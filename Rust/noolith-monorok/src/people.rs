//! Online A-Life stalkers, mutants, kinematic hit capsules, health/bleeding,
//! and ragdoll corpses on Monorok. Port of the A-Life & creature health halves
//! of `UNoolithScriptSubsystem` (`NoolithScripting.cpp`) and `NoolithCombat.cpp`
//! (on `unreal-last`), and `people.rs` (on `bevy-last`).

use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use monorok::EngineContext;
use monorok::core::Vec3;
use monorok::ecs::{Entity, Transform};
use monorok::physics::{
    BodyHandle, ColliderShape, CollisionLayers, RigidBodyDesc, SpatialQueryFilter,
};
use noolith_data::game::combat::Hit;
use noolith_data::ini::Ini;
use noolith_game::animation::{Animator, Key, model_key};
use noolith_game::game_ui::UsableTarget;
use noolith_game::health::Health;
use noolith_game::physics::{PhysicsLibrary, Shell, ShellSettings, bind_pose, posed};
use noolith_script::alife::ALifeSwitch;
use noolith_script::player::PlayerGame;

use crate::environment::LevelEnvironment;
use crate::level::draw_settings;
use crate::materials::DrawSettings;
use crate::models::{self, AnimatedInstance, Placing, RuntimeModels, bone_transform};
use crate::physics::{ALL_LOCKED_AXES, KINEMATIC_INV_MASS, LAYER_SINGLE_PROP, LevelPhysics};
use crate::scripts::Scripts;
use crate::shell::Shell as AppShell;
use crate::{log_debug, log_trace, space};

const MADE_PER_FRAME: usize = 128;
const FLOOR_ABOVE_M: f32 = 1.0;
const FLOOR_BELOW_M: f32 = 5.0;

/// Identifies a physics body belonging to a living or dead stalker/monster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flesh {
    pub id: u16,
    pub material: &'static str,
}

/// Bounding sphere of a standing creature as felt by anomalous zones.
#[derive(Clone, Copy, Debug)]
pub struct Standing {
    pub id: u16,
    pub feet: Vec3,
    pub centre_offset: Vec3,
    pub radius: f32,
    pub alive: bool,
}

/// Damage event delivered to an online creature (`bullets.rs`, `anomalies.rs`).
#[derive(Clone, Debug)]
pub struct Hurt {
    pub id: u16,
    pub hit: Hit,
}

#[must_use]
pub fn bounds_box((min, max): ([f32; 3], [f32; 3])) -> (Vec3, Vec3) {
    let (a, b) = (space::position(min), space::position(max));
    let (low, high) = (a.min(b), a.max(b));
    ((low + high) * 0.5, (high - low) * 0.5)
}

/// Computes `(ColliderShape::Capsule, middle_y_offset)` for a living creature's
/// bullet-hit capsule from its rest-pose model bounds.
#[must_use]
pub fn hit_body_capsule(bounds: ([f32; 3], [f32; 3])) -> (ColliderShape, f32) {
    let (middle, half) = bounds_box(bounds);
    let total_half_h = half.y.max(0.4);
    let radius = half.x.min(half.z).clamp(0.2, 0.6);
    let cyl_half = (total_half_h - radius).max(0.05);
    (
        ColliderShape::Capsule {
            half_height: cyl_half,
            radius,
        },
        middle.y,
    )
}

/// Converts an X-Ray heading angle into a Monorok forward vector (`(-sin h, 0, cos h)` in X-Ray).
#[must_use]
pub fn facing(heading: f32) -> Vec3 {
    space::xray_direction([-heading.sin(), 0.0, heading.cos()])
}

/// Builds a [`Transform`] at `at` facing X-Ray `heading`.
#[must_use]
pub fn placed(at: Vec3, heading: f32) -> Transform {
    space::transform_looking_to(at, facing(heading), Vec3::Y)
}

struct Dying {
    id: u16,
    place: Transform,
    pose: Vec<Key>,
}

struct OnlineCreature {
    switch: ALifeSwitch,
    walker: Option<AnimatedInstance>,
    hit_body: Option<(BodyHandle, f32)>,
    standing: Option<(Vec3, f32)>,
    corpse_bodies: Vec<BodyHandle>,
    corpse_entities: Vec<Entity>,
    corpse_origin: Transform,
    movement: u8,
    crouch: bool,
    invisible: bool,
    anim: String,
    at: Option<Transform>,
}

/// Tracks all online A-Life creatures, their health, hit capsules, and corpses.
#[derive(Default)]
pub struct PeopleState {
    online: HashMap<u16, OnlineCreature>,
    healths: HashMap<u16, Health>,
    flesh_by_body: HashMap<BodyHandle, Flesh>,
    dying: Vec<Dying>,
    waiting: Vec<ALifeSwitch>,
    quiet_frames: u32,
    drawn_with: Option<DrawSettings>,
    physics_lib: Option<Option<Arc<PhysicsLibrary>>>,
}

impl PeopleState {
    #[must_use]
    pub fn online_count(&self) -> usize {
        self.online.len()
    }

    #[must_use]
    pub fn flesh_of_body(&self, body: BodyHandle) -> Option<Flesh> {
        self.flesh_by_body.get(&body).copied()
    }

    #[must_use]
    pub fn walker_body(&self, id: u16) -> Option<BodyHandle> {
        self.online
            .get(&id)
            .and_then(|o| o.hit_body.map(|(b, _)| b))
    }

    /// Returns the bone name on `id`'s animated model nearest `world_point`, or
    /// `""` when `id` is a corpse or has no animated skeleton.
    #[must_use]
    pub fn nearest_bone(&self, id: u16, world_point: Vec3) -> String {
        let Some(online) = self.online.get(&id) else {
            return String::new();
        };
        let (Some(inst), Some(root_tf)) = (&online.walker, online.at) else {
            return String::new();
        };
        let skel = inst.animator.skeleton();
        skel.names
            .iter()
            .zip(inst.model_bones.iter())
            .map(|(name, local_tf)| {
                let bone_world = root_tf.mul_transform(local_tf).position;
                (name.as_str(), (bone_world - world_point).length_sq())
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or_else(String::new, |(name, _)| name.to_owned())
    }

    /// Living creatures felt by `anomalies.rs`.
    #[must_use]
    pub fn standing_creatures(&self) -> Vec<Standing> {
        self.online
            .iter()
            .filter_map(|(&id, o)| {
                let _ = o.walker.as_ref()?;
                let place = o.at?;
                let (centre_offset, radius) = o.standing?;
                Some(Standing {
                    id,
                    feet: place.position,
                    centre_offset,
                    radius,
                    alive: o.switch.alive,
                })
            })
            .collect()
    }

    /// Corpse body groups felt as physics shells by `anomalies.rs`.
    #[must_use]
    pub fn corpse_shells(&self) -> Vec<(u16, Vec<BodyHandle>)> {
        self.online
            .iter()
            .filter(|&(_, o)| !o.corpse_bodies.is_empty())
            .map(|(&id, o)| (id, o.corpse_bodies.clone()))
            .collect()
    }

    /// Positions of online people & corpses for `F` talk/search (`game_ui.rs`).
    #[must_use]
    pub fn usable_targets(&self) -> Vec<UsableTarget> {
        self.online
            .iter()
            .filter_map(|(&id, online)| {
                let place = online.at?;
                Some(UsableTarget {
                    id,
                    position: space::xray_position(place.position),
                    creature: true,
                })
            })
            .collect()
    }

    fn despawn_online_visuals(
        flesh_by_body: &mut HashMap<BodyHandle, Flesh>,
        online: &mut OnlineCreature,
        physics: &mut LevelPhysics,
        ctx: &mut EngineContext,
    ) {
        if let Some(inst) = online.walker.take() {
            inst.despawn(ctx);
        }
        if let Some((hb, _)) = online.hit_body.take() {
            flesh_by_body.remove(&hb);
            physics.remove_bodies_and_entities(&[hb], &[], ctx);
        }
        if !online.corpse_bodies.is_empty() || !online.corpse_entities.is_empty() {
            for &cb in &online.corpse_bodies {
                flesh_by_body.remove(&cb);
            }
            physics.remove_bodies_and_entities(&online.corpse_bodies, &online.corpse_entities, ctx);
            online.corpse_bodies.clear();
            online.corpse_entities.clear();
        }
    }

    pub fn clear(&mut self, physics: &mut LevelPhysics, ctx: &mut EngineContext) {
        for (_, mut online) in self.online.drain() {
            Self::despawn_online_visuals(&mut self.flesh_by_body, &mut online, physics, ctx);
        }
        self.healths.clear();
        self.flesh_by_body.clear();
        self.dying.clear();
        self.waiting.clear();
        self.quiet_frames = 0;
        self.drawn_with = None;
        self.physics_lib = None;
    }

    /// Synchronously spawns all initial online A-Life switches queued during
    /// level load (`enter_playing`) so NPCs and mutants upload into Frame 0's
    /// single `VulkanAaaaPipeline` build instead of freezing after fade-in.
    #[allow(clippy::too_many_arguments)]
    pub fn warm_up_initial(
        &mut self,
        game_dir: &Path,
        shell: &AppShell,
        player_game: Option<&PlayerGame>,
        scripts: &mut Scripts,
        physics: &mut LevelPhysics,
        runtime_models: &mut RuntimeModels,
        ctx: &mut EngineContext,
    ) {
        let settings = draw_settings(shell);
        self.drawn_with = Some(settings);
        let system_ini = player_game.map(|pg| pg.system_ini().clone());

        let mut initial_switches = Vec::new();
        while let Some(sw) = scripts.switches.pop_front() {
            if sw.online {
                initial_switches.push(sw);
            }
        }
        let eye = ctx.environment.camera_eye;
        initial_switches.sort_by(|a, b| {
            let da = (space::from_xray_position(a.position) - eye).length_sq();
            let db = (space::from_xray_position(b.position) - eye).length_sq();
            da.total_cmp(&db)
        });
        initial_switches.truncate(64);
        // Kick off worker reads in parallel for the nearest switches only!
        for sw in &initial_switches {
            if !sw.visual.is_empty() {
                let _ = runtime_models.ask(game_dir, &sw.visual, "model");
            }
        }
        let npc_mesh_cap = models::MAX_STORE_MESHES.saturating_sub(models::RESERVED_HUD_MESHES);
        for sw in initial_switches.into_iter().take(MADE_PER_FRAME) {
            if self.online.contains_key(&sw.id) {
                continue;
            }
            if ctx.assets.mesh_count() >= npc_mesh_cap {
                break;
            }
            if !sw.visual.is_empty()
                && let Some(rm) = runtime_models.get(game_dir, &sw.visual, "model", ctx)
            {
                let _ = rm.materials_for(&settings, ctx);
                let _ = rm.static_meshes_for(ctx);
            }
            let spawned = self.spawn_creature(
                &sw,
                None,
                game_dir,
                &settings,
                system_ini.as_ref(),
                physics,
                runtime_models,
                ctx,
            );
            self.online.insert(sw.id, spawned);
        }
        if let Some(alife) = scripts.engine.alife() {
            for pose in alife.online_poses() {
                if let Some(online) = self.online.get_mut(&pose.id)
                    && let Some(ref mut inst) = online.walker
                {
                    let at = space::from_xray_position([
                        pose.position.x,
                        pose.position.y,
                        pose.position.z,
                    ]);
                    let next_tf = placed(at, pose.heading);
                    online.at = Some(next_tf);
                    ctx.world
                        .transforms
                        .insert_tracked(inst.root_entity, next_tf, ctx.world.tick);
                    inst.refresh_pose_at(&next_tf, ctx);
                }
            }
        }
        crate::log_info!(
            "Noolith: spawned {} initial online A-Life creatures ({} meshes in store)",
            self.online.len(),
            ctx.assets.mesh_count()
        );
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn spawn_creature(
        &mut self,
        switch: &ALifeSwitch,
        dying: Option<&Dying>,
        game_dir: &Path,
        settings: &DrawSettings,
        system_ini: Option<&Rc<Ini>>,
        physics: &mut LevelPhysics,
        runtime_models: &mut RuntimeModels,
        ctx: &mut EngineContext,
    ) -> OnlineCreature {
        let mut empty = OnlineCreature {
            switch: switch.clone(),
            walker: None,
            hit_body: None,
            standing: None,
            corpse_bodies: Vec::new(),
            corpse_entities: Vec::new(),
            corpse_origin: Transform::IDENTITY,
            movement: 0,
            crouch: false,
            invisible: false,
            anim: String::new(),
            at: None,
        };
        if switch.visual.is_empty() {
            return empty;
        }
        let Some(rm) = runtime_models
            .get(game_dir, &switch.visual, "model", ctx)
            .filter(|m| !m.scene.sets.is_empty())
        else {
            log_debug!(
                "Noolith: {}: no animated model {}",
                switch.name,
                switch.visual
            );
            return empty;
        };

        let material = system_ini.and_then(|ini| {
            let health = match self.healths.entry(switch.id) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(v) => {
                    let mut h = Health::load(ini, &switch.section)?;
                    if switch.alive {
                        h.condition.health = switch.health.clamp(0.001, 1.0);
                    } else {
                        h.set_dead();
                    }
                    v.insert(h)
                }
            };
            Some(health.body_material)
        });
        let flesh = material.map(|m| Flesh {
            id: switch.id,
            material: m,
        });

        let place = match dying {
            Some(d) => d.place,
            None => {
                let mut at = space::from_xray_position(switch.position);
                if let Some(hit) = physics.jolt.cast_ray_filtered(
                    at + Vec3::Y * FLOOR_ABOVE_M,
                    Vec3::NEG_Y,
                    FLOOR_ABOVE_M + FLOOR_BELOW_M,
                    SpatialQueryFilter::DEFAULT,
                ) {
                    at.y += FLOOR_ABOVE_M - hit.distance;
                }
                placed(at, switch.heading)
            }
        };
        empty.at = Some(place);

        log_trace!(
            "Noolith: {} online at {:?}{}",
            switch.name,
            switch.position,
            if switch.alive { "" } else { ", dead" }
        );

        // Spawn dynamic ragdoll physics shells when a living creature dies right in
        // front of us (`dying.is_some()`); pre-placed `all.spawn` corpses use their
        // death animation + static hit sphere below so dozens of distant corpses
        // don't wake 14-bone compound ragdoll islands across the map.
        if !switch.alive && dying.is_some() {
            let phys_lib = self
                .physics_lib
                .get_or_insert_with(|| PhysicsLibrary::read(game_dir).map(Arc::new))
                .clone();
            if let Some(bones) = phys_lib
                .as_deref()
                .and_then(|l| l.find(&model_key(&switch.visual)))
            {
                let mass = system_ini
                    .and_then(|ini| ini.read_string(&switch.section, "ph_mass"))
                    .map_or(0.0, |m| noolith_data::text::atof(m) as f32);
                if let Some(shell) = Shell::of_model(
                    &rm.scene.skeleton,
                    Some(bones),
                    &ShellSettings {
                        kind: 3,
                        mass,
                        fixed_bones: Vec::new(),
                    },
                    rm.scene.bounds,
                ) {
                    let pose = dying.map(|d| d.pose.clone()).filter(|p| !p.is_empty());
                    let bind = pose
                        .clone()
                        .unwrap_or_else(|| bind_pose(&rm.scene.skeleton));
                    let corpse_origin = shell
                        .bodies
                        .first()
                        .and_then(|b| bind.get(b.bone))
                        .map_or(Transform::IDENTITY, bone_transform);
                    let spawned = physics.spawn_runtime_loose(
                        &rm,
                        Some(shell),
                        mass,
                        place,
                        pose,
                        Vec3::ZERO,
                        settings,
                        ctx,
                    );
                    if let Some(fl) = flesh {
                        for &b in &spawned.bodies {
                            self.flesh_by_body.insert(b, fl);
                        }
                    }
                    empty.corpse_bodies = spawned.bodies;
                    empty.corpse_entities = spawned.render_entities;
                    empty.corpse_origin = corpse_origin;
                    return empty;
                }
            }
        }

        let mut animator = Animator::new(rm.scene.skeleton.clone(), rm.scene.sets.clone());
        if switch.alive || !animator.play_death() {
            animator.play_idle();
        }
        let inst = models::spawn_runtime(
            &rm,
            animator,
            Placing {
                place,
                shadows: true,
                hold_root: false,
                hidden: &[],
            },
            settings,
            ctx,
        );

        if let Some(fl) = flesh {
            let (cap_shape, mid_y) = hit_body_capsule(rm.scene.bounds);
            let (shape, y_offset) = if switch.alive {
                (cap_shape, mid_y)
            } else {
                let r = match cap_shape {
                    ColliderShape::Capsule { radius, .. } => radius,
                    _ => 0.3,
                };
                (ColliderShape::Sphere { radius: r }, r)
            };
            let handle = physics.jolt.add_shaped_body(
                RigidBodyDesc {
                    position: place.position + Vec3::Y * y_offset,
                    velocity: Vec3::ZERO,
                    half_extents: shape.half_extents(),
                    inv_mass: KINEMATIC_INV_MASS,
                    restitution: 0.0,
                    friction: 0.5,
                },
                shape,
            );
            if let Some(b) = physics.jolt.body_mut(handle) {
                b.layers = CollisionLayers::new(LAYER_SINGLE_PROP, u32::MAX);
                b.gravity_scale = 0.0;
                b.locked_axes = ALL_LOCKED_AXES;
                b.sleeping = true;
            }
            self.flesh_by_body.insert(handle, fl);
            empty.hit_body = Some((handle, y_offset));
            let (middle, half) = bounds_box(rm.scene.bounds);
            empty.standing = Some((Vec3::Y * middle.y, half.length().clamp(0.3, 1.5)));
        }
        empty.walker = Some(inst);
        empty
    }

    /// Processes creature hits, bleeding, A-Life online/offline switches,
    /// ragdoll deaths, movement poses, and deformable `BLAS` skinning.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn step(
        &mut self,
        dt: f32,
        paused: bool,
        game_dir: &Path,
        shell: &AppShell,
        env: Option<&LevelEnvironment>,
        player_game: Option<&PlayerGame>,
        mut scripts: Option<&mut Scripts>,
        hurts: Vec<Hurt>,
        physics: &mut LevelPhysics,
        runtime_models: &mut RuntimeModels,
        ctx: &mut EngineContext,
    ) {
        if paused {
            return;
        }

        // 1. Apply hits & bleeding and transition killed creatures into `dying`.
        let mut died = Vec::new();
        for hurt in hurts {
            if let Some(ref sc) = scripts {
                sc.engine.notify_creature_hit(
                    hurt.id,
                    hurt.hit.power,
                    hurt.hit.direction,
                    hurt.hit.who as u16,
                );
            }
            if let Some(health) = self.healths.get_mut(&hurt.id) {
                if health.apply_hit(&hurt.hit) {
                    died.push(hurt.id);
                } else if let Some(alife) = scripts.as_ref().and_then(|s| s.engine.alife()) {
                    alife.set_health(hurt.id, health.condition.health);
                }
            }
        }
        if let Some(alife) = scripts.as_ref().and_then(|s| s.engine.alife()) {
            for (&id, health) in &mut self.healths {
                if !health.dead()
                    && let Some(srv) = alife.object(id)
                {
                    let sim_hp = srv.borrow().health;
                    if sim_hp <= 0.0 {
                        health.set_dead();
                        died.push(id);
                    } else if sim_hp < health.condition.health {
                        health.condition.health = sim_hp;
                    }
                }
            }
        }
        let time_factor = env.map_or(noolith_game::health::TIME_FACTOR, |e| e.time_factor(shell));
        for (&id, health) in &mut self.healths {
            if health.update(dt, time_factor) {
                died.push(id);
            }
        }
        for id in died {
            let killer = self.healths.get(&id).map_or(0xFFFF, Health::killer);
            log_debug!("Noolith: {id} died (killer {killer})");
            if let Some(ref sc) = scripts {
                sc.engine.alife_died(id, killer);
            }
            let Some(online) = self.online.get_mut(&id) else {
                continue;
            };
            online.switch.alive = false;
            if let Some(inst) = online.walker.take() {
                let pose = posed(inst.animator.skeleton(), &inst.animator.pose());
                let place = online.at.unwrap_or(Transform::IDENTITY);
                inst.despawn(ctx);
                if let Some((hb, _)) = online.hit_body.take() {
                    self.flesh_by_body.remove(&hb);
                    physics.remove_bodies_and_entities(&[hb], &[], ctx);
                }
                self.dying.push(Dying { id, place, pose });
            }
        }

        let settings = draw_settings(shell);
        if self.drawn_with != Some(settings) {
            let ids: Vec<u16> = self.online.keys().copied().collect();
            for id in ids {
                if let Some(online) = self.online.get_mut(&id) {
                    Self::despawn_online_visuals(&mut self.flesh_by_body, online, physics, ctx);
                    online.movement = 0;
                    online.crouch = false;
                    online.invisible = false;
                    online.anim.clear();
                    match online.at {
                        Some(place) => self.dying.push(Dying {
                            id,
                            place,
                            pose: Vec::new(),
                        }),
                        None => {
                            if let Some(sc) = scripts.as_deref_mut() {
                                sc.switches.push_back(online.switch.clone());
                            }
                        }
                    }
                }
            }
            self.drawn_with = Some(settings);
        }

        let system_ini = player_game.map(|pg| pg.system_ini().clone());

        // 2. Spawn corpses / rebuilt models in `dying`.
        for dying_entry in std::mem::take(&mut self.dying) {
            let Some(switch) = self.online.get(&dying_entry.id).map(|o| o.switch.clone()) else {
                continue;
            };
            let rebuilt = self.spawn_creature(
                &switch,
                Some(&dying_entry),
                game_dir,
                &settings,
                system_ini.as_ref(),
                physics,
                runtime_models,
                ctx,
            );
            self.online.insert(dying_entry.id, rebuilt);
        }

        // 3. Process A-Life online/offline switches, kicking off model reads
        //    only while below `npc_mesh_cap` so distant waves don't churn GPU textures.
        if let Some(sc) = scripts {
            let npc_mesh_cap = models::MAX_STORE_MESHES.saturating_sub(models::RESERVED_HUD_MESHES);
            let mut added_online = false;
            while let Some(sw) = sc.switches.pop_front() {
                if !sw.online {
                    self.waiting.retain(|w| w.id != sw.id);
                    if let Some(mut old) = self.online.remove(&sw.id) {
                        Self::despawn_online_visuals(
                            &mut self.flesh_by_body,
                            &mut old,
                            physics,
                            ctx,
                        );
                    }
                    if let Some(h) = self.healths.remove(&sw.id)
                        && !h.dead()
                        && let Some(alife) = sc.engine.alife()
                    {
                        alife.set_health(sw.id, h.condition.health);
                    }
                    continue;
                }
                if self
                    .online
                    .get(&sw.id)
                    .is_some_and(|o| o.walker.is_some() || !o.corpse_bodies.is_empty())
                    || self.waiting.iter().any(|w| w.id == sw.id)
                {
                    continue;
                }
                if ctx.assets.mesh_count() < npc_mesh_cap {
                    if !sw.visual.is_empty() {
                        let _ = runtime_models.ask(game_dir, &sw.visual, "model");
                    }
                    self.waiting.push(sw);
                    added_online = true;
                }
            }

            if added_online || runtime_models.has_pending_reads() {
                self.quiet_frames = 0;
            } else if !self.waiting.is_empty() {
                self.quiet_frames = self.quiet_frames.saturating_add(1);
            }

            // Coalesce multi-frame A-Life online waves (`OBJECTS_PER_UPDATE` per tick)
            // and parallel model reads so all incoming creatures upload in a single
            // `topology_generation` GPU pipeline build instead of rebuilding per NPC.
            if !self.waiting.is_empty()
                && !runtime_models.has_pending_reads()
                && (self.quiet_frames >= 12 || self.waiting.len() >= 64)
            {
                self.quiet_frames = 0;
                let eye = ctx.environment.camera_eye;
                self.waiting.sort_by(|a, b| {
                    let da = (space::from_xray_position(a.position) - eye).length_sq();
                    let db = (space::from_xray_position(b.position) - eye).length_sq();
                    da.total_cmp(&db)
                });
                let npc_mesh_cap =
                    models::MAX_STORE_MESHES.saturating_sub(models::RESERVED_HUD_MESHES);
                let mut made = 0usize;
                let mut idx = 0usize;
                while idx < self.waiting.len()
                    && made < MADE_PER_FRAME
                    && ctx.assets.mesh_count() < npc_mesh_cap
                {
                    let ready = self.waiting[idx].visual.is_empty()
                        || runtime_models.ask(game_dir, &self.waiting[idx].visual, "model");
                    if !ready {
                        idx += 1;
                        continue;
                    }
                    let sw = self.waiting.remove(idx);
                    made += 1;
                    let spawned = self.spawn_creature(
                        &sw,
                        None,
                        game_dir,
                        &settings,
                        system_ini.as_ref(),
                        physics,
                        runtime_models,
                        ctx,
                    );
                    self.online.insert(sw.id, spawned);
                }
                if made > 0 {
                    physics.jolt.rebuild_broadphase();
                }
            }

            // 4. Sync online walker poses and motion states from `ALife`.
            if let Some(alife) = sc.engine.alife() {
                for pose in alife.online_poses() {
                    let Some(online) = self.online.get_mut(&pose.id) else {
                        continue;
                    };
                    let Some(ref mut inst) = online.walker else {
                        continue;
                    };
                    let at = space::from_xray_position([
                        pose.position.x,
                        pose.position.y,
                        pose.position.z,
                    ]);
                    let next_tf = placed(at, pose.heading);
                    online.at = Some(next_tf);
                    ctx.world
                        .transforms
                        .insert_tracked(inst.root_entity, next_tf, ctx.world.tick);

                    if online.invisible != pose.invisible {
                        online.invisible = pose.invisible;
                        inst.set_visible(!pose.invisible, ctx);
                    }
                    if online.movement != pose.movement
                        || online.crouch != pose.crouch
                        || online.anim != pose.anim
                    {
                        online.movement = pose.movement;
                        online.crouch = pose.crouch;
                        online.anim.clone_from(&pose.anim);
                        let animator = &mut inst.animator;
                        if pose.anim == "@attack" {
                            animator.play_attack();
                        } else if !pose.anim.is_empty() && animator.play(&pose.anim) {
                            // Script override motion active.
                        } else if pose.crouch {
                            animator.play_crouch(pose.movement != 0, pose.movement == 2);
                        } else if pose.movement == 0 || !animator.play_move(pose.movement == 2) {
                            animator.play_idle();
                        }
                    }
                }
            }
        }

        // 5. Advance living skeletal animations, move kinematic hit capsules, and track corpse positions.
        let mut any_hit_body_moved = false;
        for online in self.online.values_mut() {
            if let Some(ref mut inst) = online.walker {
                inst.step(dt, ctx);
                let cur_tf = ctx
                    .world
                    .transforms
                    .get(inst.root_entity)
                    .copied()
                    .or(online.at)
                    .unwrap_or(Transform::IDENTITY);
                online.at = Some(cur_tf);
                if let Some((hb, y_off)) = online.hit_body {
                    let wanted_pos = cur_tf.position + Vec3::Y * y_off;
                    let moved = physics
                        .jolt
                        .body(hb)
                        .is_some_and(|b| (b.position - wanted_pos).length_sq() > 1e-4);
                    if moved && let Some(b) = physics.jolt.body_mut(hb) {
                        b.position = wanted_pos;
                        any_hit_body_moved = true;
                    }
                }
            } else if let Some(&first_body) = online.corpse_bodies.first()
                && let Some(b) = physics.jolt.body(first_body)
            {
                let body_tf = Transform {
                    position: b.position,
                    rotation: b.orientation,
                    scale: Vec3::ONE,
                };
                let inv_origin = space::invert_transform(&online.corpse_origin);
                online.at = Some(body_tf.mul_transform(&inv_origin));
            }
        }
        if any_hit_body_moved {
            physics.jolt.rebuild_broadphase();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_body_capsule_and_heading_match_xray_stalker_bounds() {
        let (shape, mid_y) = hit_body_capsule(([-30.0, -25.0, 0.0], [30.0, 25.0, 180.0]));
        let ColliderShape::Capsule {
            half_height,
            radius,
        } = shape
        else {
            panic!("expected capsule");
        };
        assert!((radius - 0.25).abs() < 1e-5);
        assert!((half_height + radius - 0.9).abs() < 1e-5);
        assert!((mid_y - 0.9).abs() < 1e-5);

        assert!((facing(0.0) - Vec3::NEG_Z).length() < 1e-6);
        assert!((facing(std::f32::consts::FRAC_PI_2) - Vec3::NEG_X).length() < 1e-6);
        let tf = placed(Vec3::ZERO, std::f32::consts::FRAC_PI_2);
        assert!((tf.forward() - Vec3::NEG_X).length() < 1e-6);
    }
}
