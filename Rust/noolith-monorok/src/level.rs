//! Spawning and running a loaded [`LevelScene`] on Monorok: uploads `.ntex`
//! textures, `.nmesh` sections, and [`RuntimeMaterialDesc`] looks into
//! [`EngineAssetStore`], spawns level pieces and lamps in [`World`], drives
//! [`LevelEnvironment`], [`LevelGrass`], and `level.hom` view-occlusion
//! culling (`HomRasterizer`), and rebuilds materials/lamps/props live when
//! settings change. Port of `level.rs` (on `bevy-last`).

use std::sync::Arc;

use monorok::EngineContext;
use monorok::core::{Mat4, Vec3};
use monorok::ecs::{Entity, Renderable, Transform, World};
use noolith_data::game_materials::GameMaterialLibrary;
use noolith_data::level::LevelLight;
use noolith_data::level_spawn::StaticParticle;
use noolith_data::occlusion::{HomRasterizer, HomTriangle};
use noolith_game::lamps::LampSettings;
use noolith_game::materials::ShininessSettings;

use crate::environment::{self, LevelEnvironment, SUN_LUX};
use crate::grass::LevelGrass;
use crate::lamps;
use crate::materials::{self, DrawSettings, DrawnLook};
use crate::scene::{
    LevelScene, LoadedStaticModel, Look, ModelScene, PhysicModel, Piece, PlacedItem, PlacedModel,
    PlacedPhysic, Skin, StaticColliderShape,
};
use crate::shell::Shell;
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

/// Live uploaded state of an active level in `AppState::Playing`.
pub struct ActiveLevel {
    pub name: String,
    pub cell_or_piece_count: usize,
    pub texture_ids: Vec<u32>,
    pub mesh_ids: Vec<u32>,
    pub mesh_skins: Vec<Option<Skin>>,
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
    pub physic_models: Vec<PhysicModel>,
    pub physic: Vec<PlacedPhysic>,
    pub items: Vec<PlacedItem>,
    pub zones: Vec<noolith_game::spawn::SpawnZone>,
    pub static_particles: Vec<StaticParticle>,
    pub grass: Option<LevelGrass>,
    pub hom: Option<LevelHom>,
    pub environment: Option<LevelEnvironment>,
    spawned_settings: SpawnSettings,
}

impl ActiveLevel {
    /// Uploads all textures, meshes, materials, lamps, grass, HOM, and weather
    /// of `scene` into `ctx` and places the initial camera.
    pub fn spawn_from_scene(
        scene: LevelScene,
        choice: &LevelChoice,
        shell: &Shell,
        start_camera: Option<Transform>,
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

        let mesh_ids: Vec<u32> = scene
            .meshes
            .into_iter()
            .map(|mesh| ctx.assets.register_mesh(mesh))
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

        let initial_cam = start_camera.unwrap_or_else(|| {
            if let Some((feet, yaw)) = scene.player_start {
                let eye = feet + Vec3::new(0.0, 1.65, 0.0);
                let fwd = space::xray_direction([yaw.sin(), 0.0, yaw.cos()]);
                space::transform_looking_to(eye, fwd, Vec3::Y)
            } else {
                let centre = (scene.min + scene.max) * 0.5;
                let size = (scene.max - scene.min).max(Vec3::splat(1.0));
                let eye = Vec3::new(
                    centre.x,
                    scene.max.y + size.y.max(20.0),
                    centre.z + size.z * 0.25,
                );
                space::transform_looking_at(eye, centre, Vec3::Y)
            }
        });
        ctx.environment.camera_eye = initial_cam.position;
        ctx.environment.camera_target = initial_cam.position + initial_cam.forward();

        log_info!(
            "Noolith: spawned {} ({} pieces, {} textures, {} lamps, {} colliders)",
            choice.level,
            piece_entities.len(),
            texture_ids.len(),
            lamp_entities.len(),
            scene.colliders.len()
        );

        Self {
            name: scene.name,
            cell_or_piece_count: piece_entities.len(),
            texture_ids,
            mesh_ids,
            mesh_skins: scene.mesh_skins,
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
            physic_models: scene.physic_models,
            physic: scene.physic,
            items: scene.items,
            zones: scene.zones,
            static_particles: scene.static_particles,
            grass,
            hom,
            environment,
            spawned_settings: settings,
        }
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

    /// Per-frame level update: settings sync, weather/sun/fog, lamp fading,
    /// async grass block streaming, and `level.hom` view occlusion.
    pub fn step(
        &mut self,
        dt: f32,
        paused: bool,
        shell: &Shell,
        viewport: (u32, u32),
        ctx: &mut EngineContext,
    ) {
        if !paused {
            let wanted = SpawnSettings::of(shell);
            if wanted != self.spawned_settings {
                self.apply_changed_settings(wanted, ctx);
            }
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
    pub fn despawn_all(mut self, ctx: &mut EngineContext) {
        if let Some(mut grass) = self.grass.take() {
            grass.clear(ctx);
        }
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
