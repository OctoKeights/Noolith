//! Spawning and running a loaded [`LevelScene`] on Monorok: uploads `.ntex`
//! textures, `.nmesh` sections, and [`RuntimeMaterialDesc`] looks into
//! [`EngineAssetStore`], spawns level pieces and lamps in [`World`], drives
//! [`LevelEnvironment`], [`LevelGrass`], and `level.hom` view-occlusion
//! culling (`HomRasterizer`), and rebuilds materials/lamps/props live when
//! settings change. Port of `level.rs` (on `bevy-last`).

use std::path::Path;
use std::sync::Arc;

use monorok::core::{Mat4, Vec3};
use monorok::ecs::{Entity, Renderable, Transform, World};
use monorok::{EngineContext, RuntimeMeshAsset};
use noolith_data::game_materials::GameMaterialLibrary;
use noolith_data::level::LevelLight;
use noolith_data::level_spawn::StaticParticle;
use noolith_data::occlusion::{HomRasterizer, HomTriangle};
use noolith_game::animation::Animator;
use noolith_game::lamps::LampSettings;
use noolith_game::materials::ShininessSettings;
use noolith_script::player::PlayerGame;

use crate::anomalies::AnomaliesState;
use crate::bullets::BulletsState;
use crate::environment::{self, LevelEnvironment, SUN_LUX};
use crate::grass::LevelGrass;
use crate::items::LevelItems;
use crate::lamps;
use crate::materials::{self, DrawSettings, DrawnLook};
use crate::models::{self, AnimatedInstance, Placing, RuntimeModels};
use crate::particles::{LevelParticles, ParticleCache};
use crate::people::PeopleState;
use crate::physics::{LevelPhysics, SpawnedPhysicProp};
use crate::player::LevelPlayer;
use crate::scene::{
    LevelScene, LoadedStaticModel, Look, ModelScene, PhysicModel, Piece, PlacedItem, PlacedModel,
    PlacedPhysic, Skin, StaticColliderShape,
};
use crate::shell::Shell;
use crate::sound::{LevelSound, SoundSystem};
use crate::torch::PlayerTorch;
use crate::{LevelChoice, log_debug, log_info, log_warn, space};

/// World-space AABB tested against [`LevelHom`] each frame.
#[derive(Clone, Copy, Debug)]
pub struct HomBounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// Active `level.hom` triangles (in Monorok world space) and software `1/w`
/// rasterizer.
pub struct LevelHom {
    pub triangles: Vec<HomTriangle>,
    pub rasterizer: HomRasterizer,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SpawnSettings {
    draw: DrawSettings,
    lamps: Option<LampSettings>,
    props: bool,
}

#[must_use]
pub fn draw_settings(shell: &Shell) -> DrawSettings {
    let settings = &shell.settings;
    let defaults = ShininessSettings::default();
    DrawSettings {
        shininess: if defaults.matte {
            defaults
        } else {
            ShininessSettings {
                shininess: settings.get("noolith.Shininess"),
                ..defaults
            }
        },
        terrain_detail_scale: settings.get("noolith.TerrainDetailScale"),
    }
}

impl SpawnSettings {
    fn of(shell: &Shell) -> Self {
        let settings = &shell.settings;
        Self {
            draw: draw_settings(shell),
            lamps: settings.is_on("noolith.LevelLights").then(|| LampSettings {
                intensity: settings.get("noolith.LampIntensity"),
                shadows: settings.is_on("noolith.LampShadows"),
                fade: noolith_game::lamps::DEFAULT_FADE,
            }),
            props: settings.is_on("noolith.LevelProps"),
        }
    }
}

/// Computes a world-space [`HomBounds`] AABB for `[min, max]` transformed by
/// `transform`.
#[must_use]
pub fn transform_aabb(min: Vec3, max: Vec3, transform: Transform) -> HomBounds {
    if transform == Transform::IDENTITY {
        return HomBounds {
            min: [min.x, min.y, min.z],
            max: [max.x, max.y, max.z],
        };
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for mask in 0..8u8 {
        let corner = Vec3::new(
            if mask & 1 == 0 { min.x } else { max.x },
            if mask & 2 == 0 { min.y } else { max.y },
            if mask & 4 == 0 { min.z } else { max.z },
        );
        let world = space::transform_point(&transform, corner);
        lo = lo.min(world);
        hi = hi.max(world);
    }
    HomBounds {
        min: [lo.x, lo.y, lo.z],
        max: [hi.x, hi.y, hi.z],
    }
}

/// Rasterizes `hom` against `view_proj` and marks occluded [`Renderable`]s
/// with `culled = true` (leaving them in the ray-tracing `TLAS` for accurate
/// indirect bounce and shadows, while skipping primary draw work).
pub fn update_hom_occlusion(world: &mut World, hom: &mut LevelHom, view_proj: &Mat4) {
    let vp_flat: [f32; 16] = [
        view_proj.cols[0][0],
        view_proj.cols[0][1],
        view_proj.cols[0][2],
        view_proj.cols[0][3],
        view_proj.cols[1][0],
        view_proj.cols[1][1],
        view_proj.cols[1][2],
        view_proj.cols[1][3],
        view_proj.cols[2][0],
        view_proj.cols[2][1],
        view_proj.cols[2][2],
        view_proj.cols[2][3],
        view_proj.cols[3][0],
        view_proj.cols[3][1],
        view_proj.cols[3][2],
        view_proj.cols[3][3],
    ];
    hom.rasterizer.prepare(&hom.triangles, &vp_flat);
    let Some(bounds_col) = world.custom_column::<HomBounds>() else {
        return;
    };
    let pairs: Vec<(Entity, HomBounds)> = bounds_col.iter().map(|(e, &b)| (e, b)).collect();
    let tick = world.tick;
    if !hom.rasterizer.is_active() {
        for (ent, _) in pairs {
            if let Some(r) = world.renderables.get_mut_tracked(ent, tick) {
                r.culled = false;
            }
        }
        return;
    }
    for (ent, bounds) in pairs {
        let visible = hom
            .rasterizer
            .is_aabb_visible(&vp_flat, bounds.min, bounds.max);
        if let Some(r) = world.renderables.get_mut_tracked(ent, tick) {
            r.culled = !visible;
        }
    }
}

/// Spawned lying inventory item awaiting registration with `items.rs`.
#[derive(Clone, Debug)]
pub struct SpawnedLyingItem {
    pub section: String,
    pub spawn_key: String,
    pub position: Vec3,
    pub prop: SpawnedPhysicProp,
}

/// Live uploaded state of an active level in `AppState::Playing`.
pub struct ActiveLevel {
    pub name: String,
    pub cell_or_piece_count: usize,
    pub texture_ids: Vec<u32>,
    pub template_meshes: Vec<RuntimeMeshAsset>,
    pub mesh_ids: Vec<u32>,
    pub mesh_skins: Vec<Option<Arc<Skin>>>,
    pub mesh_bounds: Vec<Option<(Vec3, Vec3)>>,
    pub looks: Vec<Look>,
    pub material_slots: Vec<u32>,
    pub pieces: Vec<Piece>,
    pub piece_entities: Vec<(Entity, bool)>,
    pub lamp_entities: Vec<Entity>,
    pub extra_entities: Vec<Entity>,
    pub lights: Vec<LevelLight>,
    pub sun: Vec3,
    pub min: Vec3,
    pub max: Vec3,
    pub player_start: Option<(Vec3, f32)>,
    pub colliders: Vec<(Transform, StaticColliderShape, Option<usize>)>,
    pub material_library: Option<Arc<GameMaterialLibrary>>,
    pub models: Vec<ModelScene>,
    pub animated: Vec<PlacedModel>,
    pub animated_instances: Vec<AnimatedInstance>,
    pub physic_models: Vec<PhysicModel>,
    pub physic: Vec<PlacedPhysic>,
    pub items: Vec<PlacedItem>,
    pub spawned_items: Vec<SpawnedLyingItem>,
    pub physics: LevelPhysics,
    pub runtime_models: RuntimeModels,
    pub player: LevelPlayer,
    pub torch: PlayerTorch,
    pub level_sound: LevelSound,
    pub level_items: LevelItems,
    pub people: PeopleState,
    pub bullets: BulletsState,
    pub anomalies: AnomaliesState,
    pub particles: LevelParticles,
    pub zones: Vec<noolith_game::spawn::SpawnZone>,
    pub static_particles: Vec<StaticParticle>,
    pub grass: Option<LevelGrass>,
    pub hom: Option<LevelHom>,
    pub environment: Option<LevelEnvironment>,
    spawned_settings: SpawnSettings,
}

impl ActiveLevel {
    /// Uploads all textures, meshes, materials, lamps, grass, HOM, animated
    /// models, Jolt physics props, player, torch, audio, and weather of `scene`
    /// into `ctx`.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn spawn_from_scene(
        scene: LevelScene,
        choice: &LevelChoice,
        shell: &Shell,
        start_camera: Option<Transform>,
        saved_pose: Option<(Vec3, f32, f32)>,
        start_torch: bool,
        _particle_cache: &mut ParticleCache,
        ctx: &mut EngineContext,
    ) -> Self {
        for problem in &scene.problems {
            log_warn!("Noolith: {problem}");
        }

        let texture_ids: Vec<u32> = scene
            .images
            .into_iter()
            .map(|tex| {
                ctx.assets
                    .register_rgba8_texture(tex.width, tex.height, tex.rgba8)
            })
            .collect();

        let template_meshes = scene.meshes;
        let mesh_ids: Vec<u32> = template_meshes
            .iter()
            .map(|mesh| {
                let mut static_copy = mesh.clone();
                static_copy.deformable = false;
                ctx.assets.register_mesh(static_copy)
            })
            .collect();
        let mesh_skins: Vec<Option<Arc<Skin>>> = scene
            .mesh_skins
            .into_iter()
            .map(|s| s.map(Arc::new))
            .collect();

        let settings = SpawnSettings::of(shell);
        let drawn_looks: Vec<DrawnLook> = scene
            .looks
            .iter()
            .map(|look| materials::build_material(look, &texture_ids, &settings.draw))
            .collect();
        let material_slots: Vec<u32> = drawn_looks
            .iter()
            .map(|dl| ctx.assets.register_material(dl.material))
            .collect();

        let mut piece_entities = Vec::with_capacity(scene.pieces.len());
        for piece in &scene.pieces {
            let Some(&mesh_id) = mesh_ids.get(piece.mesh) else {
                continue;
            };
            let Some(&mat_slot) = material_slots.get(piece.look) else {
                continue;
            };
            let cast_shadows = drawn_looks.get(piece.look).is_none_or(|dl| dl.cast_shadows);
            let ent = ctx.world.spawn();
            ctx.world
                .transforms
                .insert_tracked(ent, piece.transform, ctx.world.tick);
            ctx.world.renderables.insert_tracked(
                ent,
                Renderable {
                    meshlet_asset_id: mesh_id,
                    material_slot: mat_slot,
                    cast_shadows,
                    visible: settings.props || !piece.prop,
                    culled: false,
                },
                ctx.world.tick,
            );
            if let Some(&(lo, hi)) = scene.mesh_bounds.get(piece.mesh).and_then(Option::as_ref) {
                ctx.world
                    .insert_custom(ent, transform_aabb(lo, hi, piece.transform));
            }
            piece_entities.push((ent, piece.prop));
        }

        let mut animated_instances = Vec::with_capacity(scene.animated.len());
        for placed in &scene.animated {
            let Some(model_scene) = scene.models.get(placed.model) else {
                continue;
            };
            let inst = models::spawn_scene_animated(
                model_scene,
                placed,
                &template_meshes,
                &mesh_skins,
                &material_slots,
                &scene.looks,
                settings.props || !placed.prop,
                ctx,
            );
            let (bmin, bmax) = model_scene.bounds;
            let lo = space::position(bmin).min(space::position(bmax));
            let hi = space::position(bmin).max(space::position(bmax));
            if (hi - lo).length_sq() > 1e-4 {
                let hb = transform_aabb(lo, hi, placed.transform);
                for part in &inst.parts {
                    ctx.world.insert_custom(part.render_entity, hb);
                }
            }
            animated_instances.push(inst);
        }

        let mut physics = LevelPhysics::new(scene.material_library.clone());
        for (tf, shape, mtl) in &scene.colliders {
            physics.add_static_collider(*tf, shape.clone(), *mtl);
        }
        for obj in &scene.physic {
            if let Some(p_model) = scene.physic_models.get(obj.model) {
                physics.spawn_physic_object(
                    p_model,
                    obj,
                    &mesh_ids,
                    &template_meshes,
                    &mesh_skins,
                    &material_slots,
                    &scene.looks,
                    settings.lamps,
                    settings.props,
                    ctx,
                );
            }
        }
        let mut spawned_items = Vec::with_capacity(scene.items.len());
        for item in &scene.items {
            if let Some(p_model) = scene.physic_models.get(item.physic.model) {
                let prop = physics.spawn_physic_object(
                    p_model,
                    &item.physic,
                    &mesh_ids,
                    &template_meshes,
                    &mesh_skins,
                    &material_slots,
                    &scene.looks,
                    settings.lamps,
                    true,
                    ctx,
                );
                spawned_items.push(SpawnedLyingItem {
                    section: item.section.clone(),
                    spawn_key: item.spawn_key.clone(),
                    position: item.physic.transform.position,
                    prop,
                });
            }
        }

        let lamp_entities = if let Some(lamp_settings) = settings.lamps {
            lamps::spawn_lamps(
                &mut ctx.world,
                &noolith_game::lamps::lamps(&scene.lights, lamp_settings),
            )
        } else {
            Vec::new()
        };

        let grass = scene.grass.map(|g| LevelGrass::new(g, &texture_ids, ctx));

        let hom = scene.hom.map(|h| {
            let triangles = h.transformed(
                |p| {
                    let v = space::from_xray_position(p);
                    [v.x, v.y, v.z]
                },
                true,
            );
            log_debug!("Noolith: level.hom, {} triangles", triangles.len());
            LevelHom {
                triangles,
                rasterizer: HomRasterizer::default(),
            }
        });

        let environment = LevelEnvironment::load(&choice.game_dir, shell, None);
        ctx.environment.sun_direction = scene.sun;
        ctx.environment.sun_color = Vec3::ONE;
        ctx.environment.sun_illuminance_lux = SUN_LUX;
        environment::apply_post_settings(shell, &mut ctx.environment);

        let mut player = LevelPlayer::new(
            scene.player_start,
            scene.min,
            scene.max,
            start_camera,
            saved_pose,
        );
        let torch = PlayerTorch::load(
            &choice.game_dir,
            start_torch,
            player.rules.yaw,
            player.rules.pitch,
        );
        let level_sound = LevelSound::load(
            &choice.game_dir,
            &choice.level,
            scene.material_library.clone(),
        );
        let mut particles = LevelParticles::default();
        particles.spawn_static_particles(&scene.static_particles);

        let _ = player.sync_camera(0.0, shell, ctx.window_size(), (0.0, 0.0), |_| None, ctx);

        log_info!(
            "Noolith: spawned {} ({} pieces, {} animated, {} physics props, {} lamps, {} colliders)",
            choice.level,
            piece_entities.len(),
            animated_instances.len(),
            scene.physic.len() + spawned_items.len(),
            lamp_entities.len(),
            scene.colliders.len()
        );

        Self {
            name: scene.name,
            cell_or_piece_count: piece_entities.len(),
            texture_ids,
            template_meshes,
            mesh_ids,
            mesh_skins,
            mesh_bounds: scene.mesh_bounds,
            looks: scene.looks,
            material_slots,
            pieces: scene.pieces,
            piece_entities,
            lamp_entities,
            extra_entities: Vec::new(),
            lights: scene.lights,
            sun: scene.sun,
            min: scene.min,
            max: scene.max,
            player_start: scene.player_start,
            colliders: scene.colliders,
            material_library: scene.material_library,
            models: scene.models,
            animated: scene.animated,
            animated_instances,
            physic_models: scene.physic_models,
            physic: scene.physic,
            items: scene.items,
            spawned_items,
            physics,
            runtime_models: RuntimeModels::default(),
            player,
            torch,
            level_sound,
            level_items: LevelItems::default(),
            people: PeopleState::default(),
            bullets: BulletsState::default(),
            anomalies: AnomaliesState::default(),
            particles,
            zones: scene.zones,
            static_particles: scene.static_particles,
            grass,
            hom,
            environment,
            spawned_settings: settings,
        }
    }

    /// Links `level.spawn` items into `player_game.world()`, despawning any
    /// already taken in a loaded save.
    pub fn register_initial_items(&mut self, player_game: &PlayerGame, ctx: &mut EngineContext) {
        let initial = std::mem::take(&mut self.spawned_items);
        self.level_items.register_initial(
            player_game,
            initial,
            &self.physic_models,
            &self.items,
            &mut self.physics,
            ctx,
        );
    }

    /// Spawns a standalone static `.nmesh` model (`noolith.SpawnModel`) at `at`.
    pub fn spawn_static_model(
        &mut self,
        loaded: LoadedStaticModel,
        at: Transform,
        shell: &Shell,
        ctx: &mut EngineContext,
    ) {
        for problem in &loaded.problems {
            log_warn!("Noolith: {problem}");
        }
        let tex_ids: Vec<u32> = loaded
            .images
            .into_iter()
            .map(|t| {
                ctx.assets
                    .register_rgba8_texture(t.width, t.height, t.rgba8)
            })
            .collect();
        let m_ids: Vec<u32> = loaded
            .meshes
            .into_iter()
            .map(|m| ctx.assets.register_mesh(m))
            .collect();
        let ds = draw_settings(shell);
        let mat_slots: Vec<(u32, bool)> = loaded
            .looks
            .iter()
            .map(|l| {
                let dl = materials::build_material(l, &tex_ids, &ds);
                (ctx.assets.register_material(dl.material), dl.cast_shadows)
            })
            .collect();
        for (m_idx, l_idx) in loaded.parts {
            let Some(&mesh_id) = m_ids.get(m_idx) else {
                continue;
            };
            let Some(&(mat_slot, cast_shadows)) = mat_slots.get(l_idx) else {
                continue;
            };
            let ent = ctx.world.spawn();
            ctx.world.transforms.insert_tracked(ent, at, ctx.world.tick);
            ctx.world.renderables.insert_tracked(
                ent,
                Renderable {
                    meshlet_asset_id: mesh_id,
                    material_slot: mat_slot,
                    cast_shadows,
                    visible: true,
                    culled: false,
                },
                ctx.world.tick,
            );
            self.extra_entities.push(ent);
        }
    }

    /// Spawns a runtime skinned character (`noolith.SpawnCharacter`) at `at`.
    pub fn spawn_character(
        &mut self,
        game_dir: &Path,
        model_name: &str,
        motion: &str,
        at: Transform,
        shell: &Shell,
        ctx: &mut EngineContext,
    ) -> Result<String, String> {
        let rm = self
            .runtime_models
            .get(game_dir, model_name, "character", ctx)
            .ok_or_else(|| format!("could not load skinned model '{model_name}'"))?;
        let mut animator = Animator::new(rm.scene.skeleton.clone(), rm.scene.sets.clone());
        animator.play_or_idle(motion);
        let ds = draw_settings(shell);
        let mut inst = models::spawn_runtime(
            &rm,
            animator,
            Placing {
                place: at,
                shadows: true,
                hold_root: false,
                hidden: &[],
            },
            &ds,
            ctx,
        );
        inst.spawned_character = true;
        let key = rm.scene.key.clone();
        self.animated_instances.push(inst);
        Ok(key)
    }

    /// Plays `motion` on all characters placed via `--character` or
    /// `noolith.SpawnCharacter`, returning how many accepted the motion.
    pub fn play_motion_on_spawned(&mut self, motion: &str) -> usize {
        let mut count = 0usize;
        for inst in &mut self.animated_instances {
            if inst.spawned_character && inst.animator.play(motion) {
                count += 1;
            }
        }
        count
    }

    fn apply_changed_settings(&mut self, next: SpawnSettings, ctx: &mut EngineContext) {
        if next.draw != self.spawned_settings.draw {
            for (look, &slot) in self.looks.iter().zip(self.material_slots.iter()) {
                let dl = materials::build_material(look, &self.texture_ids, &next.draw);
                ctx.assets.update_material(slot, dl.material);
            }
            if let Some(ref mut g) = self.grass {
                g.rebuild_materials(&self.texture_ids, ctx);
            }
        }
        if next.props != self.spawned_settings.props {
            let tick = ctx.world.tick;
            for &(ent, is_prop) in &self.piece_entities {
                if is_prop && let Some(r) = ctx.world.renderables.get_mut_tracked(ent, tick) {
                    r.visible = next.props;
                }
            }
            for inst in &self.animated_instances {
                if inst.prop {
                    inst.set_visible(next.props, ctx);
                }
            }
            self.physics.set_props_visible(next.props, ctx);
        }
        if next.lamps != self.spawned_settings.lamps {
            for ent in self.lamp_entities.drain(..) {
                ctx.world.despawn(ent);
            }
            if let Some(lamp_settings) = next.lamps {
                self.lamp_entities = lamps::spawn_lamps(
                    &mut ctx.world,
                    &noolith_game::lamps::lamps(&self.lights, lamp_settings),
                );
            }
        }
        self.spawned_settings = next;
    }

    /// Steps deterministic 60 Hz Jolt physics when `!paused`.
    pub fn step_fixed(&mut self, fixed_dt: f32, elapsed_s: f64, paused: bool) {
        if !paused {
            self.physics.step_fixed(fixed_dt, elapsed_s);
        }
    }

    /// Per-frame level update: settings sync, weather/sun/fog, skeletal
    /// animation + deformable `BLAS` skinning, physics visual sync, lamp fading,
    /// async grass block streaming, and `level.hom` view occlusion.
    pub fn step(
        &mut self,
        dt: f32,
        paused: bool,
        shell: &Shell,
        viewport: (u32, u32),
        ctx: &mut EngineContext,
    ) {
        self.runtime_models.finish_reading(ctx);

        if !paused {
            let wanted = SpawnSettings::of(shell);
            if wanted != self.spawned_settings {
                self.apply_changed_settings(wanted, ctx);
            }
            for inst in &mut self.animated_instances {
                if self.spawned_settings.props || !inst.prop {
                    inst.step(dt, ctx);
                }
            }
            self.physics.sync_visuals(self.spawned_settings.props, ctx);
        }

        if let Some(ref mut env) = self.environment {
            env.step(dt, paused, shell, &mut ctx.environment);
        } else {
            ctx.environment.sun_direction = self.sun;
            ctx.environment.sun_illuminance_lux = SUN_LUX;
            environment::apply_post_settings(shell, &mut ctx.environment);
        }

        let eye = ctx.environment.camera_eye;
        lamps::fade_lamps(&mut ctx.world, eye);

        if let Some(ref mut grass) = self.grass {
            grass.step(shell, eye, ctx);
        }

        if let Some(ref mut hom) = self.hom {
            let aspect = (viewport.0.max(1) as f32) / (viewport.1.max(1) as f32);
            let fov_rad = ctx.environment.fov_y_degrees.to_radians();
            let proj = Mat4::perspective_infinite_reverse_z_rh(fov_rad, aspect, 0.05);
            let view = Mat4::look_at_rh(eye, ctx.environment.camera_target, Vec3::Y);
            let vp = proj * view;
            update_hom_occlusion(&mut ctx.world, hom, &vp);
        }
    }

    /// Despawns all entities belonging to this level when returning to the menu
    /// or switching levels.
    pub fn despawn_all(mut self, sound_sys: &mut SoundSystem, ctx: &mut EngineContext) {
        self.torch.despawn(ctx);
        self.anomalies.clear(sound_sys, ctx);
        self.particles.clear(ctx);
        self.bullets.clear(&mut self.physics, ctx);
        self.people.clear(&mut self.physics, ctx);
        self.level_items.clear();
        sound_sys.stop_all_loops(ctx);
        if let Some(mut grass) = self.grass.take() {
            grass.clear(ctx);
        }
        for inst in self.animated_instances {
            inst.despawn(ctx);
        }
        self.physics.despawn_all(ctx);
        self.runtime_models.clear();
        for (ent, _) in self.piece_entities {
            ctx.world.despawn(ent);
        }
        for ent in self.lamp_entities {
            ctx.world.despawn(ent);
        }
        for ent in self.extra_entities {
            ctx.world.despawn(ent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hom_occlusion_marks_occluded_renderables_culled_and_restores_them() {
        let mut world = World::new();
        let mut hom = LevelHom {
            triangles: vec![
                HomTriangle {
                    v: [[-6.0, -6.0, -5.0], [6.0, -6.0, -5.0], [6.0, 6.0, -5.0]],
                    two_sided: true,
                },
                HomTriangle {
                    v: [[-6.0, -6.0, -5.0], [6.0, 6.0, -5.0], [-6.0, 6.0, -5.0]],
                    two_sided: true,
                },
            ],
            rasterizer: HomRasterizer::default(),
        };

        let rear = world.spawn();
        world.renderables.insert(
            rear,
            Renderable {
                meshlet_asset_id: 0,
                material_slot: 0,
                cast_shadows: true,
                visible: true,
                culled: false,
            },
        );
        world.insert_custom(
            rear,
            transform_aabb(
                Vec3::splat(-0.5),
                Vec3::splat(0.5),
                Transform::from_xyz(0.0, 0.0, -12.0),
            ),
        );

        let front = world.spawn();
        world.renderables.insert(
            front,
            Renderable {
                meshlet_asset_id: 0,
                material_slot: 0,
                cast_shadows: true,
                visible: true,
                culled: false,
            },
        );
        world.insert_custom(
            front,
            transform_aabb(
                Vec3::splat(-0.5),
                Vec3::splat(0.5),
                Transform::from_xyz(0.0, 0.0, -2.5),
            ),
        );

        let proj =
            Mat4::perspective_infinite_reverse_z_rh(std::f32::consts::FRAC_PI_2, 16.0 / 9.0, 0.05);
        let vp_origin = proj * Mat4::look_at_rh(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y);
        update_hom_occlusion(&mut world, &mut hom, &vp_origin);

        assert!(world.renderables.get(rear).unwrap().culled);
        assert!(!world.renderables.get(front).unwrap().culled);

        // Moving the camera past the HOM wall restores the rear renderable.
        let vp_past = proj
            * Mat4::look_at_rh(
                Vec3::new(0.0, 0.0, -7.0),
                Vec3::new(0.0, 0.0, -8.0),
                Vec3::Y,
            );
        update_hom_occlusion(&mut world, &mut hom, &vp_past);
        assert!(!world.renderables.get(rear).unwrap().culled);
    }
}
