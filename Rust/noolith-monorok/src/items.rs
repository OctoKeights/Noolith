//! Lying world items on Monorok: links `level.spawn` items into
//! [`PlayerGame::world`], spawns newly dropped/thrown inventory items and
//! blowout artefacts as Jolt dynamic rigid bodies / shells, syncs positions
//! back to the game world, raycasts line-of-sight pickup candidates, and
//! collects items on `kUSE`. Port of `NoolithItems.cpp` (on `unreal-last`) and
//! `items.rs` (on `bevy-last`).

use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use monorok::EngineContext;
use monorok::core::Vec3;
use monorok::ecs::{Entity, Transform};
use monorok::physics::{BodyHandle, ColliderShape, RigidBodyDesc, SpatialQueryFilter};
use noolith_data::game::world::WorldItem;
use noolith_data::ini::Ini;
use noolith_data::occlusion::SomMesh;
use noolith_game::animation::model_key;
use noolith_game::physics::{PhysicsLibrary, Shell, ShellSettings};
use noolith_script::engine::Core;
use noolith_script::player::PlayerGame;

use crate::level::{SpawnedLyingItem, draw_settings};
use crate::models::RuntimeModels;
use crate::physics::{ALL_LOCKED_AXES, KINEMATIC_INV_MASS, LAYER_SINGLE_PROP, LevelPhysics};
use crate::player::LevelPlayer;
use crate::scene::PhysicModel;
use crate::shell::Shell as AppShell;
use crate::sound::{PlaySound, SoundSystem};
use crate::space;

const NEAR_SYNC_M: f32 = 4.0;
const FULL_SYNC_INTERVAL_S: f32 = 0.5;
const TAKEN_SOUND: &str = "interface\\inv_ruck";

/// One online item lying in the level.
#[derive(Clone, Debug)]
pub struct LyingItemEntry {
    pub id: u32,
    pub section: String,
    pub centre_offset: Vec3,
    pub bodies: Vec<BodyHandle>,
    pub render_entities: Vec<Entity>,
    pub artefact: bool,
}

impl LyingItemEntry {
    #[must_use]
    pub fn world_centre(&self, physics: &LevelPhysics) -> Option<Vec3> {
        let first = *self.bodies.first()?;
        let body = physics.jolt.body(first)?;
        let tf = Transform {
            position: body.position,
            rotation: body.orientation,
            scale: Vec3::ONE,
        };
        Some(space::transform_point(&tf, self.centre_offset))
    }
}

/// Manages all lying inventory items and artefacts in the active level.
#[derive(Default)]
pub struct LevelItems {
    pub entries: HashMap<u32, LyingItemEntry>,
    pending_dropped: Vec<u32>,
    quiet_frames: u8,
    dropped_physics: Option<Option<Arc<PhysicsLibrary>>>,
    since_sync: f32,
}

impl LevelItems {
    pub fn clear(&mut self) {
        self.entries.clear();
        self.pending_dropped.clear();
        self.quiet_frames = 0;
        self.dropped_physics = None;
        self.since_sync = 0.0;
    }

    /// Registers initial `level.spawn` items with `player_game`, despawning any
    /// that were already taken in a loaded saved game.
    pub fn register_initial(
        &mut self,
        player_game: &PlayerGame,
        spawned_items: Vec<SpawnedLyingItem>,
        physic_models: &[PhysicModel],
        placed_items: &[crate::scene::PlacedItem],
        physics: &mut LevelPhysics,
        ctx: &mut EngineContext,
    ) {
        for (idx, item) in spawned_items.into_iter().enumerate() {
            let id = player_game.world().borrow_mut().add_spawned(&WorldItem {
                section: item.section.clone(),
                spawn_key: item.spawn_key.clone(),
                position: space::xray_position(item.position),
                ..WorldItem::default()
            });
            if id == 0 {
                physics.remove_bodies_and_entities(
                    &item.prop.bodies,
                    &item.prop.render_entities,
                    ctx,
                );
                continue;
            }
            let centre_offset = placed_items
                .get(idx)
                .and_then(|pi| physic_models.get(pi.physic.model))
                .map_or(Vec3::ZERO, |pm| {
                    if pm.skeleton.is_some() && item.prop.bodies.len() > 1 {
                        Vec3::ZERO
                    } else {
                        let (bmin, bmax) = pm.bounds;
                        space::position([0, 1, 2].map(|i| (bmin[i] + bmax[i]) * 0.5))
                    }
                });
            let artefact = item.section.starts_with("af_");
            if let Ok(short_id) = u16::try_from(id) {
                physics.mark_lying_item(&item.prop.bodies, short_id);
            }
            self.entries.insert(
                id,
                LyingItemEntry {
                    id,
                    section: item.section,
                    centre_offset,
                    bodies: item.prop.bodies,
                    render_entities: item.prop.render_entities,
                    artefact,
                },
            );
        }
    }

    /// Spawns a newly thrown artefact or dropped inventory item into the level
    /// (`anomalies.rs`, `PlayerGame::take_spawned_world_items`).
    #[allow(clippy::too_many_arguments)]
    pub fn throw_out(
        &mut self,
        player_game: &Rc<PlayerGame>,
        section: &str,
        at: Vec3,
        velocity: Vec3,
        game_dir: &Path,
        shell: &AppShell,
        physics: &mut LevelPhysics,
        runtime_models: &mut RuntimeModels,
        ctx: &mut EngineContext,
    ) -> Option<u32> {
        let ini = player_game.system_ini();
        if !ini.section_exist(section) {
            return None;
        }
        let id = player_game
            .world()
            .borrow_mut()
            .add_new(section, &space::xray_position(at));
        if id == 0 {
            return None;
        }
        let visual = ini
            .read_string(section, "visual")
            .unwrap_or_default()
            .to_owned();
        self.spawn_world_entry(
            ini,
            id,
            section,
            &visual,
            at,
            velocity,
            game_dir,
            shell,
            physics,
            runtime_models,
            ctx,
        );
        Some(id)
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_world_entry(
        &mut self,
        ini: &Ini,
        id: u32,
        section: &str,
        visual: &str,
        at: Vec3,
        velocity: Vec3,
        game_dir: &Path,
        shell: &AppShell,
        physics: &mut LevelPhysics,
        runtime_models: &mut RuntimeModels,
        ctx: &mut EngineContext,
    ) {
        let mass = ini
            .read_string(section, "ph_mass")
            .map_or(1.0, |m| noolith_data::text::atof(m) as f32)
            .max(0.1);

        if !visual.is_empty()
            && let Some(rm) = runtime_models.get(game_dir, visual, "item model", ctx)
        {
            let phys_lib = self
                .dropped_physics
                .get_or_insert_with(|| PhysicsLibrary::read(game_dir).map(Arc::new))
                .clone();
            let bones = phys_lib.as_deref().and_then(|l| l.find(&model_key(visual)));
            let item_shell = Shell::of_model(
                &rm.scene.skeleton,
                bones,
                &ShellSettings {
                    kind: 2,
                    mass,
                    fixed_bones: Vec::new(),
                },
                rm.scene.bounds,
            );
            let ds = draw_settings(shell);
            let centre_offset = if item_shell.as_ref().is_some_and(|s| s.bodies.len() > 1) {
                Vec3::ZERO
            } else {
                let (bmin, bmax) = rm.scene.bounds;
                space::position([0, 1, 2].map(|i| (bmin[i] + bmax[i]) * 0.5))
            };
            let prop = physics.spawn_runtime_loose(
                &rm,
                item_shell,
                mass,
                Transform::from_position(at),
                None,
                velocity,
                &ds,
                ctx,
            );
            if let Ok(short_id) = u16::try_from(id) {
                physics.mark_lying_item(&prop.bodies, short_id);
            }
            self.entries.insert(
                id,
                LyingItemEntry {
                    id,
                    section: section.to_owned(),
                    centre_offset,
                    bodies: prop.bodies,
                    render_entities: prop.render_entities,
                    artefact: section.starts_with("af_"),
                },
            );
            return;
        }

        // Fallback physics box when the item's visual model isn't on disk (e.g. headless tests).
        let half = Vec3::splat(0.12);
        let handle = physics.jolt.add_shaped_body(
            RigidBodyDesc {
                position: at,
                velocity,
                half_extents: half,
                inv_mass: 1.0 / mass,
                restitution: 0.1,
                friction: 0.6,
            },
            ColliderShape::Box { half_extents: half },
        );
        if let Some(b) = physics.jolt.body_mut(handle) {
            b.layers = monorok::physics::CollisionLayers::new(LAYER_SINGLE_PROP, u32::MAX);
        }
        physics.register_body(handle, None);
        if let Ok(short_id) = u16::try_from(id) {
            physics.mark_lying_item(&[handle], short_id);
        }
        self.entries.insert(
            id,
            LyingItemEntry {
                id,
                section: section.to_owned(),
                centre_offset: Vec3::ZERO,
                bodies: vec![handle],
                render_entities: Vec::new(),
                artefact: section.starts_with("af_"),
            },
        );
    }

    /// Synchronously spawns any world items dropped by initial script/binder
    /// setup during level load so they upload into Frame 0's GPU pipeline build.
    pub fn warm_up_dropped(
        &mut self,
        game_dir: &Path,
        shell: &AppShell,
        player_game: &Rc<PlayerGame>,
        physics: &mut LevelPhysics,
        runtime_models: &mut RuntimeModels,
        ctx: &mut EngineContext,
    ) {
        let mut ids = std::mem::take(&mut self.pending_dropped);
        ids.extend(player_game.take_dropped());
        if ids.is_empty() {
            return;
        }
        let ini = player_game.system_ini().clone();
        let mut to_spawn = Vec::new();
        for id in ids {
            if self.entries.contains_key(&id) {
                continue;
            }
            let found = player_game
                .world()
                .borrow()
                .find(id)
                .map(|it| (it.section.clone(), it.position));
            let Some((section, pos_xray)) = found else {
                continue;
            };
            let visual = ini
                .read_string(&section, "visual")
                .unwrap_or_default()
                .to_owned();
            if !visual.is_empty() {
                let _ = runtime_models.ask(game_dir, &visual, "item model");
            }
            to_spawn.push((id, section, visual, space::from_xray_position(pos_xray)));
        }
        for (id, section, visual, at) in to_spawn {
            if self.entries.contains_key(&id) {
                continue;
            }
            self.spawn_world_entry(
                &ini,
                id,
                &section,
                &visual,
                at,
                Vec3::ZERO,
                game_dir,
                shell,
                physics,
                runtime_models,
                ctx,
            );
        }
        self.quiet_frames = 0;
    }

    /// Per-frame item update: spawns newly dropped world items, syncs dynamic
    /// positions to `player_game`, evaluates raycast pickup visibility, and
    /// collects items on `kUSE`.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        dt: f32,
        paused: bool,
        game_dir: &Path,
        shell: &AppShell,
        player: &LevelPlayer,
        player_game: &Rc<PlayerGame>,
        core: Option<&Core>,
        physics: &mut LevelPhysics,
        runtime_models: &mut RuntimeModels,
        sound_sys: &mut SoundSystem,
        som: Option<&SomMesh>,
        ctx: &mut EngineContext,
    ) {
        if paused {
            return;
        }

        // 1. Coalesce newly dropped/script-spawned items across multi-frame binder
        //    waves (`xr_box` / `death_manager` / `alife`) into one GPU upload batch.
        let newly_spawned = player_game.take_dropped();
        let mut added_unready = false;
        if !newly_spawned.is_empty() {
            let ini = player_game.system_ini().clone();
            for id in newly_spawned {
                if self.entries.contains_key(&id) || self.pending_dropped.contains(&id) {
                    continue;
                }
                let visual = player_game
                    .world()
                    .borrow()
                    .find(id)
                    .and_then(|it| ini.read_string(&it.section, "visual"))
                    .unwrap_or_default()
                    .to_owned();
                if !visual.is_empty() && !runtime_models.ask(game_dir, &visual, "item model") {
                    added_unready = true;
                }
                self.pending_dropped.push(id);
            }
        }

        if added_unready || runtime_models.has_pending_reads() {
            self.quiet_frames = 0;
        } else if !self.pending_dropped.is_empty() {
            self.quiet_frames = self.quiet_frames.saturating_add(1);
        }

        if !self.pending_dropped.is_empty()
            && !runtime_models.has_pending_reads()
            && self.quiet_frames >= 8
        {
            self.quiet_frames = 0;
            let ini = player_game.system_ini().clone();
            for id in std::mem::take(&mut self.pending_dropped) {
                if self.entries.contains_key(&id) {
                    continue;
                }
                let found = player_game
                    .world()
                    .borrow()
                    .find(id)
                    .map(|it| (it.section.clone(), it.position));
                let Some((section, pos_xray)) = found else {
                    continue;
                };
                let visual = ini
                    .read_string(&section, "visual")
                    .unwrap_or_default()
                    .to_owned();
                let at = space::from_xray_position(pos_xray);
                self.spawn_world_entry(
                    &ini,
                    id,
                    &section,
                    &visual,
                    at,
                    Vec3::ZERO,
                    game_dir,
                    shell,
                    physics,
                    runtime_models,
                    ctx,
                );
            }
        }

        if player.rules.waiting {
            return;
        }

        let eye = player.eye();
        let feet = player.feet();

        // 2. Move A-Life pathing artefacts (`moved_alife_artefact_pos`).
        let mut moved_artefact = false;
        if let Some(core_ref) = core {
            for entry in self.entries.values() {
                if let Some(target_xray) = player_game.moved_alife_artefact_pos(core_ref, entry.id)
                    && let Some(&first_body) = entry.bodies.first()
                {
                    let was_moving = physics
                        .jolt
                        .body(first_body)
                        .is_some_and(|b| b.inv_mass > 0.0);
                    if let Some(b) = physics.jolt.body_mut(first_body) {
                        if was_moving {
                            b.inv_mass = KINEMATIC_INV_MASS;
                            b.gravity_scale = 0.0;
                            b.locked_axes = ALL_LOCKED_AXES;
                        }
                        b.velocity = Vec3::ZERO;
                        b.position = space::from_xray_position(target_xray) - entry.centre_offset;
                        moved_artefact = true;
                    }
                }
            }
        }

        // 3. Sync dynamic positions into `player_game.world()` and update visibility.
        self.since_sync += dt;
        let sync_all = self.since_sync >= FULL_SYNC_INTERVAL_S;
        if sync_all {
            self.since_sync = 0.0;
        }
        {
            let mut world_items = player_game.world().borrow_mut();
            for entry in self.entries.values() {
                let awake = moved_artefact
                    || entry
                        .bodies
                        .iter()
                        .any(|&h| physics.jolt.body(h).is_some_and(|b| !b.sleeping));
                if !awake {
                    continue;
                }
                if let Some(centre) = entry.world_centre(physics)
                    && (sync_all || (centre - eye).length_sq() < NEAR_SYNC_M * NEAR_SYNC_M)
                {
                    world_items.move_item(entry.id, &space::xray_position(centre));
                }
            }
        }
        let tick = ctx.world.tick;
        for entry in self.entries.values() {
            let show = !player_game.is_world_item_hidden(entry.id);
            for &re in &entry.render_entities {
                if ctx
                    .world
                    .renderables
                    .get(re)
                    .is_some_and(|r| r.visible != show)
                    && let Some(r) = ctx.world.renderables.get_mut_tracked(re, tick)
                {
                    r.visible = show;
                }
            }
        }

        // 4. Raycast pickup candidate (`CanPickItem`) and `kUSE` collection.
        let entries_ref = &self.entries;
        let physics_ref = &*physics;
        let visible = |id: u32| -> bool {
            let Some(entry) = entries_ref.get(&id) else {
                return false;
            };
            let Some(centre) = entry.world_centre(physics_ref) else {
                return false;
            };
            let to = centre - eye;
            let dist = to.length();
            if dist <= 1e-4 {
                return true;
            }
            let dir = to / dist;
            match physics_ref
                .jolt
                .cast_ray_filtered(eye, dir, dist, SpatialQueryFilter::DEFAULT)
            {
                None => true,
                Some(hit) => entry.bodies.contains(&hit.body),
            }
        };

        let candidate = player_game.update_pickup(
            core,
            space::xray_position(feet),
            space::xray_position(eye),
            player.rules.view(),
            &visible,
        );
        if player_game.take_use_request() && candidate != 0 && player_game.pick_up(core, candidate)
        {
            if let Some(taken) = self.entries.remove(&candidate) {
                physics.remove_bodies_and_entities(&taken.bodies, &taken.render_entities, ctx);
            }
            let _ = sound_sys.play(
                game_dir,
                &PlaySound::sfx_2d(TAKEN_SOUND, 1.0),
                som,
                eye,
                shell,
                ctx,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wall_occludes_lying_item_until_line_of_sight_is_clear() {
        let mut ctx = EngineContext::default();
        let mut physics = LevelPhysics::new(None);
        let mut items = LevelItems::default();
        let mut rm = RuntimeModels::default();
        let mut snd = SoundSystem::default();
        let fake_dir = std::env::temp_dir().join(format!("noolith-items-{}", std::process::id()));
        std::fs::create_dir_all(fake_dir.join("configs")).unwrap();
        std::fs::write(
            fake_dir.join("configs/system.ltx"),
            "[actor]\nmax_item_mass = 50.0\n\n[medkit]\nclass = II_MEDKI\ninv_grid_x = 0\ninv_grid_y = 0\ninv_weight = 0.2\ncost = 100\n",
        )
        .unwrap();
        std::fs::write(
            fake_dir.join("configs/default_controls.ltx"),
            "bind use kF\n",
        )
        .unwrap();
        let shell = AppShell::new(None, fake_dir.clone());
        let pg = PlayerGame::open(&fake_dir.to_string_lossy());
        pg.new_game_actor(None);

        // Place floor and medkit 1.5 m ahead of player at (0, 0.2, -1.5).
        physics.add_static_collider(
            Transform::from_xyz(0.0, -0.5, 0.0),
            crate::scene::StaticColliderShape::Cuboid {
                half_extents: Vec3::new(10.0, 0.5, 10.0),
            },
            None,
        );
        let id = items
            .throw_out(
                &pg,
                "medkit",
                Vec3::new(0.0, 0.2, -1.5),
                Vec3::ZERO,
                &fake_dir,
                &shell,
                &mut physics,
                &mut rm,
                &mut ctx,
            )
            .expect("spawned medkit");

        let mut player = LevelPlayer::new(
            Some((Vec3::ZERO, 0.0)),
            Vec3::splat(-10.0),
            Vec3::splat(10.0),
            None,
            None,
        );
        player.rules.place(true);
        // Aim down toward (0, 0.2, -1.5) from eye (0, 1.6, 0).
        player.rules.pitch = (-1.4f32).atan2(1.5);

        // Add blocking wall at z = -0.8 -> pickup candidate must be 0!
        let wall = physics.add_static_collider(
            Transform::from_xyz(0.0, 1.0, -0.8),
            crate::scene::StaticColliderShape::Cuboid {
                half_extents: Vec3::new(2.0, 2.0, 0.1),
            },
            None,
        );
        let dik_f = noolith_data::ui::input::key_code_from_name("F");
        pg.game_key(None, dik_f, true);
        items.step(
            1.0 / 60.0,
            false,
            &fake_dir,
            &shell,
            &player,
            &pg,
            None,
            &mut physics,
            &mut rm,
            &mut snd,
            None,
            &mut ctx,
        );
        assert!(
            items.entries.contains_key(&id),
            "wall must block line-of-sight item pickup"
        );

        // Remove blocking wall, press `kUSE` (`DIK_F`), and step -> medkit picked up!
        physics.remove_bodies_and_entities(&[wall], &[], &mut ctx);
        pg.game_key(None, dik_f, true);
        items.step(
            1.0 / 60.0,
            false,
            &fake_dir,
            &shell,
            &player,
            &pg,
            None,
            &mut physics,
            &mut rm,
            &mut snd,
            None,
            &mut ctx,
        );
        assert!(
            !items.entries.contains_key(&id),
            "expected medkit {id} to be picked up once wall was removed"
        );
        let _ = std::fs::remove_dir_all(&fake_dir);
    }
}
