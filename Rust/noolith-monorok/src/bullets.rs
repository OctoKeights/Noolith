//! Ballistic bullets, thrown bolts & grenades (`CMissile`), explosion cover
//! raycasts, dynamic surface wallmarks, and glowing bullet tracer ribbons on
//! Monorok. Port of `UNoolithBulletSubsystem` (`NoolithCombat.cpp` on
//! `unreal-last`) and `bullets.rs` (on `bevy-last`), backed by
//! `noolith_game::bullets`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::rc::Rc;

use monorok::core::{Quat, Vec3};
use monorok::ecs::{Entity, Renderable, Transform};
use monorok::physics::{
    BodyHandle, ColliderShape, CollisionLayers, RigidBodyDesc, SpatialQueryFilter,
};
use monorok::{EngineContext, RuntimeMaterialDesc, RuntimeMeshAsset};
use noolith_data::game::combat::Hit;
use noolith_data::game::grenade::{
    GrenadeParams, grenade_blast, grenade_fragments, grenade_velocity,
};
use noolith_data::ini::{Ini, get_item};
use noolith_data::occlusion::SomMesh;
use noolith_game::bullets::{Creature, Flights, Met, Tracer, Wallmark};
use noolith_game::materials::{texture_key, wallmark_fade, wallmark_style};
use noolith_script::engine::Core;
use noolith_script::player::{PlayerGame, WeaponFrameOut};

use crate::level::draw_settings;
use crate::materials::dynamic_wallmark_material;
use crate::models::RuntimeModels;
use crate::people::{Hurt, PeopleState};
use crate::physics::{
    KINEMATIC_INV_MASS, LAYER_SINGLE_PROP, LevelPhysics, PropHit, pack_body_handle,
    quat_from_rotation_arc, unpack_body_handle,
};
use crate::player::LevelPlayer;
use crate::scripts::Scripts;
use crate::shell::Shell;
use crate::sound::{LevelSound, PlaySound, SoundSystem};
use crate::{space, textures};

const MAX_WALLMARKS: usize = 256;
const WALLMARK_TTL_S: f32 = 120.0;
const PLAYER_TRACE_ID: u64 = u64::MAX - 1;
const MAX_TRACER_QUADS: usize = 32;
const WALLMARK_TEXTURE_CAP: usize = 968;

fn wallmark_style_id(style: noolith_game::materials::WallmarkStyle) -> u8 {
    match style {
        noolith_game::materials::WallmarkStyle::Scorch => 0,
        noolith_game::materials::WallmarkStyle::Blood => 1,
        noolith_game::materials::WallmarkStyle::Alpha => 2,
    }
}

fn build_tracer_pool_mesh() -> RuntimeMeshAsset {
    let verts = MAX_TRACER_QUADS * 4;
    let mut uvs = Vec::with_capacity(verts);
    let mut indices = Vec::with_capacity(MAX_TRACER_QUADS * 6);
    for i in 0..MAX_TRACER_QUADS {
        let b = (i * 4) as u32;
        uvs.extend([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
        indices.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    RuntimeMeshAsset {
        positions: vec![[0.0, 0.0, 0.0]; verts],
        normals: vec![[0.0, 1.0, 0.0]; verts],
        uvs,
        indices,
        deformable: true,
    }
}

/// Particle burst emitted by a bullet impact or grenade explosion.
#[derive(Clone, Debug)]
pub struct CombatParticleBurst {
    pub effect: String,
    pub transform: Transform,
}

struct ThrownMissile {
    fuse_s: f32,
    explode_on_contact: bool,
    arm_grace_s: f32,
    prev_pos: Vec3,
    who: u32,
    weapon: u32,
    params: GrenadeParams,
    bodies: Vec<BodyHandle>,
    entities: Vec<Entity>,
    is_bolt: bool,
}

/// Ray against a vertical capsule centered at `center` with `total_half_height`
/// and `radius`. Returns `(distance, outward_normal)` if hit in `0..=max_dist`.
#[must_use]
pub fn ray_capsule_hit(
    from: Vec3,
    dir: Vec3,
    max_dist: f32,
    center: Vec3,
    total_half_height: f32,
    radius: f32,
) -> Option<(f32, Vec3)> {
    let seg_half = (total_half_height - radius).max(0.0);
    let mut best: Option<(f32, Vec3)> = None;
    let mut consider = |t: f32, normal: Vec3| {
        if (0.0..=max_dist).contains(&t) && best.is_none_or(|(bt, _)| t < bt) {
            best = Some((t, normal));
        }
    };
    let rel = from - center;
    let a = dir.x * dir.x + dir.z * dir.z;
    if a > 1e-8 && seg_half > 0.0 {
        let b = rel.x * dir.x + rel.z * dir.z;
        let c = rel.x * rel.x + rel.z * rel.z - radius * radius;
        let disc = b * b - a * c;
        if disc >= 0.0 {
            let t = (-b - disc.sqrt()) / a;
            let y = rel.y + dir.y * t;
            if y.abs() <= seg_half {
                let p = rel + dir * t;
                let n = Vec3::new(p.x, 0.0, p.z).normalize_or_zero();
                consider(t, n);
            }
        }
    }
    for cap_y in [-seg_half, seg_half] {
        let cap = center + Vec3::Y * cap_y;
        let oc = from - cap;
        let b = oc.dot(dir);
        let c = oc.length_sq() - radius * radius;
        let disc = b * b - c;
        if disc >= 0.0 {
            let t = -b - disc.sqrt();
            let p = from + dir * t;
            consider(t, (p - cap).normalize_or_zero());
        }
    }
    best
}

struct MonorokRayTracer<'a> {
    physics: &'a LevelPhysics,
    people: &'a PeopleState,
    player: Option<&'a LevelPlayer>,
}

impl Tracer for MonorokRayTracer<'_> {
    fn trace(&mut self, from: [f32; 3], to: [f32; 3], ignored: &[u64]) -> Option<Met> {
        let from_m = space::from_xray_position(from);
        let to_m = space::from_xray_position(to);
        let delta = to_m - from_m;
        let total_dist = delta.length();
        if total_dist <= 1e-6 {
            return None;
        }
        let dir = delta / total_dist;

        let mut cur_origin = from_m;
        let mut travelled = 0.0f32;
        let mut world_hit = None;
        for _ in 0..6 {
            let rem = total_dist - travelled;
            if rem <= 1e-5 {
                break;
            }
            let Some(hit) = self.physics.jolt.cast_ray_filtered(
                cur_origin,
                dir,
                rem,
                SpatialQueryFilter::DEFAULT,
            ) else {
                break;
            };
            let hit_id = pack_body_handle(hit.body);
            if ignored.contains(&hit_id) {
                let step = hit.distance + 0.02;
                travelled += step;
                cur_origin = from_m + dir * travelled;
                continue;
            }
            let mut full_hit = hit;
            full_hit.distance += travelled;
            full_hit.point = from_m + dir * full_hit.distance;
            world_hit = Some(full_hit);
            break;
        }

        let max_player_dist = world_hit.map_or(total_dist, |h| h.distance);
        if let Some(lp) = self.player
            && !lp.rules.dead
            && !lp.rules.waiting
            && !ignored.contains(&PLAYER_TRACE_ID)
            && let Some((t, normal)) = ray_capsule_hit(
                from_m,
                dir,
                max_player_dist,
                lp.position,
                lp.rules.half_height(),
                noolith_game::player::RADIUS,
            )
        {
            let point = from_m + dir * t;
            return Some(Met {
                point: space::xray_position(point),
                normal: space::to_xray_direction(normal),
                body: PLAYER_TRACE_ID,
                level: false,
                material: None,
                creature: Some(Creature {
                    material: "creatures\\actor",
                    bone: "bip01_spine1".to_owned(),
                }),
            });
        }

        let hit = world_hit?;
        let is_static = self
            .physics
            .jolt
            .body(hit.body)
            .is_some_and(|b| b.inv_mass == 0.0);
        let creature = self.people.flesh_of_body(hit.body).map(|fl| Creature {
            material: fl.material,
            bone: self.people.nearest_bone(fl.id, hit.point),
        });
        Some(Met {
            point: space::xray_position(hit.point),
            normal: space::to_xray_direction(hit.normal),
            body: pack_body_handle(hit.body),
            level: is_static && creature.is_none(),
            material: self.physics.material_of_body(hit.body),
            creature,
        })
    }
}

/// Active ballistic flights, thrown missiles, surface wallmarks, and tracer
/// ribbon mesh on a level.
#[derive(Default)]
pub struct BulletsState {
    pub flights: Flights,
    missiles: Vec<ThrownMissile>,
    bolt_bodies: HashSet<BodyHandle>,
    pending_wallmarks: Vec<Wallmark>,
    wallmarks: VecDeque<(Entity, f32, f32)>,
    wallmark_quad_mesh: Option<u32>,
    wallmark_textures: HashMap<String, Option<u32>>,
    wallmark_materials: HashMap<(Option<u32>, u8), u32>,
    tracer_entity: Option<Entity>,
    tracer_mesh_id: Option<u32>,
    tracer_mat_slot: Option<u32>,
    warmed_up: bool,
    roll_seed: u32,
}

impl BulletsState {
    /// Pre-allocates the wallmark quad mesh, deformable bullet-tracer pool, and
    /// `textures/wm/*.ntex` decal materials during level load so gunfights never
    /// call `insert_mesh`, `register_mesh`, or `register_material` mid-frame.
    pub fn warm_up(&mut self, game_dir: &Path, ctx: &mut EngineContext) {
        if self.wallmark_quad_mesh.is_none() {
            self.wallmark_quad_mesh = Some(ctx.assets.register_mesh(RuntimeMeshAsset {
                positions: vec![
                    [-0.5, -0.5, 0.0],
                    [0.5, -0.5, 0.0],
                    [0.5, 0.5, 0.0],
                    [-0.5, 0.5, 0.0],
                ],
                normals: vec![[0.0, 0.0, 1.0]; 4],
                uvs: vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
                indices: vec![0, 1, 2, 0, 2, 3],
                deformable: false,
            }));
        }
        if self.tracer_mesh_id.is_none() {
            self.tracer_mesh_id = Some(ctx.assets.register_mesh(build_tracer_pool_mesh()));
        }
        if self.tracer_mat_slot.is_none() {
            let tex =
                Self::load_fx_texture(game_dir, "fx\\fx_tracer_weapons", WALLMARK_TEXTURE_CAP, ctx)
                    .or_else(|| {
                        Self::load_fx_texture(game_dir, "fx\\fx_tracer", WALLMARK_TEXTURE_CAP, ctx)
                    });
            self.tracer_mat_slot = Some(ctx.assets.register_material(
                RuntimeMaterialDesc::particle_additive(tex, [1.0, 0.86, 0.48, 1.0], 2.25, false),
            ));
        }

        for style in [
            noolith_game::materials::WallmarkStyle::Scorch,
            noolith_game::materials::WallmarkStyle::Blood,
            noolith_game::materials::WallmarkStyle::Alpha,
        ] {
            let sid = wallmark_style_id(style);
            self.wallmark_materials
                .entry((None, sid))
                .or_insert_with(|| {
                    ctx.assets
                        .register_material(dynamic_wallmark_material(None, style))
                });
        }

        let wm_dir = game_dir.join("textures").join("wm");
        if let Ok(entries) = std::fs::read_dir(&wm_dir) {
            let mut stems: Vec<String> = entries
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    p.extension()?
                        .to_str()?
                        .eq_ignore_ascii_case("ntex")
                        .then(|| p.file_stem()?.to_str().map(str::to_ascii_lowercase))?
                })
                .collect();
            stems.sort();
            for stem in stems {
                if ctx.assets.compressed_texture_count() >= textures::MAX_BINDLESS_TEXTURES
                    && ctx.assets.texture_count() >= WALLMARK_TEXTURE_CAP
                {
                    break;
                }
                let raw_name = format!("wm\\{stem}");
                let Some(key) = texture_key(&raw_name) else {
                    continue;
                };
                if self.wallmark_textures.contains_key(&key) {
                    continue;
                }
                let loaded = Self::load_fx_texture(game_dir, &raw_name, WALLMARK_TEXTURE_CAP, ctx);
                if let Some(tid) = loaded {
                    let style = wallmark_style(&raw_name);
                    let sid = wallmark_style_id(style);
                    self.wallmark_materials
                        .entry((Some(tid), sid))
                        .or_insert_with(|| {
                            ctx.assets
                                .register_material(dynamic_wallmark_material(Some(tid), style))
                        });
                }
                self.wallmark_textures.insert(key, loaded);
            }
        }
        self.warmed_up = true;
    }

    #[must_use]
    pub fn is_bolt(&self, body: BodyHandle) -> bool {
        self.bolt_bodies.contains(&body)
    }

    #[must_use]
    pub fn bolt_shells(&self) -> Vec<Vec<BodyHandle>> {
        self.missiles
            .iter()
            .filter(|m| m.is_bolt)
            .map(|m| m.bodies.clone())
            .collect()
    }

    pub fn clear(&mut self, physics: &mut LevelPhysics, ctx: &mut EngineContext) {
        self.flights.clear();
        for m in self.missiles.drain(..) {
            physics.remove_bodies_and_entities(&m.bodies, &m.entities, ctx);
        }
        self.bolt_bodies.clear();
        self.pending_wallmarks.clear();
        for (ent, _, _) in self.wallmarks.drain(..) {
            ctx.world.despawn(ent);
        }
        if let Some(ent) = self.tracer_entity.take() {
            ctx.world.despawn(ent);
        }
        self.wallmark_quad_mesh = None;
        self.wallmark_textures.clear();
        self.wallmark_materials.clear();
        self.tracer_mesh_id = None;
        self.tracer_mat_slot = None;
        self.warmed_up = false;
    }

    /// Steps player & NPC gunfire, thrown bolts & grenades, ballistic raycasts,
    /// wallmarks, and tracer ribbons. Returns `(Hurt_list, particle_bursts)`.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn step(
        &mut self,
        dt: f32,
        paused: bool,
        game_dir: &Path,
        shell: &Shell,
        player: Option<&LevelPlayer>,
        player_game: &Rc<PlayerGame>,
        scripts: Option<&Scripts>,
        weapon_frame: &WeaponFrameOut,
        people: &PeopleState,
        physics: &mut LevelPhysics,
        level_sound: Option<&mut LevelSound>,
        runtime_models: &mut RuntimeModels,
        sound_sys: &mut SoundSystem,
        ctx: &mut EngineContext,
    ) -> (Vec<Hurt>, Vec<CombatParticleBurst>) {
        let mut hurts = Vec::new();
        let mut bursts = Vec::new();
        if paused {
            return (hurts, bursts);
        }

        let core: Option<&Core> = scripts.map(|s| s.engine.core());
        let ballistics = player_game.ballistics();

        // 1. Fire player & NPC shots.
        if !weapon_frame.shots.is_empty() {
            self.flights
                .fire(&weapon_frame.shots, ballistics, Some(PLAYER_TRACE_ID));
        }
        if let Some(sc) = scripts {
            sc.engine.set_external_ballistics(true);
            for (shot, shooter_id) in sc.engine.take_npc_shots() {
                let shooter_ignore = people.walker_body(shooter_id).map(pack_body_handle);
                self.flights.fire(&[shot], ballistics, shooter_ignore);
            }
        }

        // 2. Spawn thrown bolts, hand grenades, and launched grenades.
        if let Some(lp) = player {
            self.spawn_thrown_missiles(
                game_dir,
                shell,
                lp,
                player_game,
                weapon_frame,
                physics,
                runtime_models,
                ctx,
            );
        }

        let listener = player.map_or(ctx.environment.camera_eye, LevelPlayer::eye);
        let som_ref: Option<&SomMesh> = level_sound.as_deref().and_then(|ls| ls.som.as_ref());

        // 3. Tick & detonate flying bolts and grenades.
        self.detonate_missiles(
            dt,
            game_dir,
            shell,
            player,
            player_game,
            core,
            people,
            physics,
            runtime_models,
            sound_sys,
            som_ref,
            listener,
            &mut hurts,
            &mut bursts,
            ctx,
        );

        // 4. Advance ballistic bullet stretches.
        if !self.flights.is_empty() {
            let struck = {
                let mut tracer = MonorokRayTracer {
                    physics,
                    people,
                    player,
                };
                let mut surf_guard = level_sound
                    .as_deref()
                    .and_then(|ls| ls.surfaces.lock().ok());
                self.flights
                    .step(dt, &mut tracer, surf_guard.as_deref_mut())
            };
            let som_after: Option<&SomMesh> = level_sound.as_deref().and_then(|ls| ls.som.as_ref());
            let ds = draw_settings(shell);

            for hit in struck {
                if let Some(wm) = hit.wallmark.clone() {
                    self.pending_wallmarks.push(wm);
                }
                let point = space::from_xray_position(hit.point);
                if hit.body == PLAYER_TRACE_ID {
                    if let Some(ref hurt) = hit.hit {
                        player_game.hit_actor(core, hurt);
                    }
                } else {
                    let body_handle = unpack_body_handle(hit.body);
                    if hit.impulse > 0.0
                        && physics
                            .jolt
                            .body(body_handle)
                            .is_some_and(|b| b.inv_mass > 0.0)
                    {
                        let push = space::xray_direction(hit.direction) * hit.impulse;
                        physics
                            .jolt
                            .apply_impulse_at_point(body_handle, push, point);
                    }
                    if let Some(hurt_hit) = hit.hit.clone() {
                        if let Some(fl) = people.flesh_of_body(body_handle) {
                            if hurt_hit.power > 0.02 {
                                self.spawn_blood_wallmark(
                                    player_game.system_ini(),
                                    physics,
                                    body_handle,
                                    point,
                                    space::xray_direction(hit.direction),
                                    hurt_hit.power,
                                );
                            }
                            hurts.push(Hurt {
                                id: fl.id,
                                hit: hurt_hit,
                            });
                        } else {
                            physics.apply_hit(
                                PropHit {
                                    body: body_handle,
                                    point,
                                    hit: hurt_hit,
                                },
                                game_dir,
                                &ds,
                                runtime_models,
                                ctx,
                            );
                        }
                    }
                }

                if let Some(ref snd) = hit.sound {
                    let _ = sound_sys.play(
                        game_dir,
                        &PlaySound::at(snd.clone(), point),
                        som_after,
                        listener,
                        shell,
                        ctx,
                    );
                }
                if let Some(ref pfx) = hit.particles {
                    let normal = space::xray_direction(hit.normal).normalize_or_zero();
                    let tf = if normal == Vec3::ZERO {
                        Transform::from_position(point)
                    } else {
                        let up = if normal.y.abs() > 0.999 {
                            Vec3::Z
                        } else {
                            Vec3::Y
                        };
                        space::transform_looking_to(point, normal, up)
                    };
                    bursts.push(CombatParticleBurst {
                        effect: pfx.clone(),
                        transform: tf,
                    });
                }
            }
        }

        // 5. Drain physics impact wallmark events & update 3D decals + tracer mesh.
        for pwm in physics.wallmark_events.drain(..) {
            self.pending_wallmarks.push(Wallmark {
                texture: pwm.mark,
                point: space::xray_position(pwm.point),
                normal: space::to_xray_direction(pwm.normal),
                size: pwm.size,
            });
        }
        self.update_wallmarks_and_tracers(dt, game_dir, listener, ctx);

        (hurts, bursts)
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_thrown_missiles(
        &mut self,
        game_dir: &Path,
        shell: &Shell,
        lp: &LevelPlayer,
        player_game: &PlayerGame,
        weapon_frame: &WeaponFrameOut,
        physics: &mut LevelPhysics,
        runtime_models: &mut RuntimeModels,
        ctx: &mut EngineContext,
    ) {
        if weapon_frame.thrown.is_empty() && weapon_frame.launched_grenades.is_empty() {
            return;
        }
        let eye = lp.eye();
        let view_xray = lp.rules.view();
        let fwd_mono = space::xray_direction(view_xray).normalize_or_zero();
        let start_at = eye + fwd_mono * 0.55;
        let ini = player_game.system_ini().clone();
        let ds = draw_settings(shell);

        for thrown in &weapon_frame.thrown {
            let vel_xray = grenade_velocity(&view_xray, thrown.force, Some(&lp.rules.velocity));
            let vel_mono = space::xray_direction(vel_xray);
            let fuse_s = (thrown.params.destroy_time_ms as f32 * 0.001).max(0.05);
            let mass = ini
                .read_string(&thrown.section, "ph_mass")
                .map_or(0.3, |m| noolith_data::text::atof(m) as f32)
                .max(0.1);
            let (bodies, entities) = if let Some(vis) = ini.read_string(&thrown.section, "visual")
                && let Some(rm) = runtime_models.get(game_dir, vis, "missile model", ctx)
            {
                let sp = physics.spawn_runtime_loose(
                    &rm,
                    None,
                    mass,
                    Transform::from_position(start_at),
                    None,
                    vel_mono,
                    &ds,
                    ctx,
                );
                (sp.bodies, sp.render_entities)
            } else {
                let h = physics.jolt.add_shaped_body(
                    RigidBodyDesc {
                        position: start_at,
                        velocity: vel_mono,
                        half_extents: Vec3::splat(0.06),
                        inv_mass: 1.0 / mass,
                        restitution: 0.25,
                        friction: 0.6,
                    },
                    ColliderShape::Sphere { radius: 0.06 },
                );
                if let Some(b) = physics.jolt.body_mut(h) {
                    b.layers = CollisionLayers::new(LAYER_SINGLE_PROP, u32::MAX);
                }
                physics.register_body(h, None);
                (vec![h], Vec::new())
            };
            let is_bolt = thrown.section == "bolt"
                || (thrown.params.blast <= 0.0 && thrown.params.frags <= 0);
            if is_bolt {
                for &b in &bodies {
                    self.bolt_bodies.insert(b);
                }
            }
            self.missiles.push(ThrownMissile {
                fuse_s,
                explode_on_contact: false,
                arm_grace_s: 0.0,
                prev_pos: start_at,
                who: 0,
                weapon: 0,
                params: thrown.params.clone(),
                bodies,
                entities,
                is_bolt,
            });
        }

        for launched in &weapon_frame.launched_grenades {
            let Some(params) = GrenadeParams::load_missile(&ini, &launched.missile_section) else {
                continue;
            };
            let vel_mono = space::xray_direction(launched.velocity);
            let launch_dir = vel_mono.normalize_or_zero();
            let launch_at = space::from_xray_position(launched.origin) + launch_dir * 0.55;
            let fuse_s = (params.destroy_time_ms as f32 * 0.001).max(0.1);
            let mass = ini
                .read_string(&launched.missile_section, "ph_mass")
                .map_or(0.5, |m| noolith_data::text::atof(m) as f32)
                .max(0.1);
            let orient = if launch_dir.length_sq() > 0.5 {
                space::transform_looking_to(launch_at, launch_dir, Vec3::Y)
            } else {
                Transform::from_position(launch_at)
            };
            let (bodies, entities) = if let Some(vis) = ini
                .read_string(&launched.missile_section, "visual")
                .or_else(|| ini.read_string(&launched.ammo_section, "visual"))
                && let Some(rm) = runtime_models.get(game_dir, vis, "launched grenade", ctx)
            {
                let sp =
                    physics.spawn_runtime_loose(&rm, None, mass, orient, None, vel_mono, &ds, ctx);
                (sp.bodies, sp.render_entities)
            } else {
                let h = physics.jolt.add_shaped_body(
                    RigidBodyDesc {
                        position: launch_at,
                        velocity: vel_mono,
                        half_extents: Vec3::splat(0.05),
                        inv_mass: 1.0 / mass,
                        restitution: 0.1,
                        friction: 0.6,
                    },
                    ColliderShape::Sphere { radius: 0.05 },
                );
                if let Some(b) = physics.jolt.body_mut(h) {
                    b.layers = CollisionLayers::new(LAYER_SINGLE_PROP, u32::MAX);
                }
                physics.register_body(h, None);
                (vec![h], Vec::new())
            };
            self.missiles.push(ThrownMissile {
                fuse_s,
                explode_on_contact: true,
                arm_grace_s: 0.06,
                prev_pos: launch_at,
                who: launched.who,
                weapon: launched.weapon,
                params,
                bodies,
                entities,
                is_bolt: false,
            });
        }
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn detonate_missiles(
        &mut self,
        dt: f32,
        game_dir: &Path,
        shell: &Shell,
        player: Option<&LevelPlayer>,
        player_game: &Rc<PlayerGame>,
        core: Option<&Core>,
        people: &PeopleState,
        physics: &mut LevelPhysics,
        runtime_models: &mut RuntimeModels,
        sound_sys: &mut SoundSystem,
        som: Option<&SomMesh>,
        listener: Vec3,
        hurts: &mut Vec<Hurt>,
        bursts: &mut Vec<CombatParticleBurst>,
        ctx: &mut EngineContext,
    ) {
        if self.missiles.is_empty() || dt <= 0.0 {
            return;
        }
        let mut detonated = Vec::new();
        for m in &mut self.missiles {
            m.fuse_s -= dt;
            let cur_pos = m
                .bodies
                .first()
                .and_then(|&h| physics.jolt.body(h))
                .map_or(m.prev_pos, |b| b.position);
            let mut contact_pos = None;
            if m.explode_on_contact {
                m.arm_grace_s = (m.arm_grace_s - dt).max(0.0);
                let step = cur_pos - m.prev_pos;
                let step_len = step.length();
                if step_len > 1e-4
                    && let Some(hit) = physics.jolt.cast_ray_filtered(
                        m.prev_pos,
                        step / step_len,
                        step_len + 0.06,
                        SpatialQueryFilter::DEFAULT,
                    )
                    && !m.bodies.contains(&hit.body)
                {
                    contact_pos = Some(hit.point);
                    m.fuse_s = 0.0;
                }
                m.prev_pos = cur_pos;
            }
            if m.fuse_s <= 0.0 {
                detonated.push((
                    contact_pos.unwrap_or(cur_pos),
                    m.who,
                    m.weapon,
                    m.params.clone(),
                    std::mem::take(&mut m.bodies),
                    std::mem::take(&mut m.entities),
                ));
            }
        }
        self.missiles.retain(|m| m.fuse_s > 0.0);

        let ds = draw_settings(shell);
        for (det_mono, who, weapon, params, bodies, entities) in detonated {
            for &b in &bodies {
                self.bolt_bodies.remove(&b);
            }
            physics.remove_bodies_and_entities(&bodies, &entities, ctx);
            if params.blast <= 0.0 && params.frags <= 0 {
                continue;
            }
            if !params.explode_sound.is_empty() {
                let _ = sound_sys.play(
                    game_dir,
                    &PlaySound::at(params.explode_sound.clone(), det_mono),
                    som,
                    listener,
                    shell,
                    ctx,
                );
            }
            if !params.explode_particles.is_empty() {
                bursts.push(CombatParticleBurst {
                    effect: params.explode_particles.clone(),
                    transform: Transform::from_position(det_mono),
                });
            }

            let det_xray = space::xray_position(det_mono);
            let cover_to = |jolt: &monorok::physics::JoltWorld,
                            target: Vec3,
                            ignore: Option<BodyHandle>|
             -> f32 {
                let to = target - det_mono;
                let dist = to.length();
                if dist <= 1e-3 {
                    return 1.0;
                }
                if let Some(hit) =
                    jolt.cast_ray_filtered(det_mono, to / dist, dist, SpatialQueryFilter::DEFAULT)
                    && Some(hit.body) != ignore
                    && jolt
                        .body(hit.body)
                        .is_some_and(|b| b.inv_mass <= KINEMATIC_INV_MASS * 2.0)
                    && people.flesh_of_body(hit.body).is_none()
                {
                    return 0.0;
                }
                1.0
            };

            if params.blast_radius > 0.0 {
                // 1. Living & corpse creatures.
                for st in people.standing_creatures() {
                    let target_m = st.feet + st.centre_offset;
                    if (target_m - det_mono).length() > params.blast_radius {
                        continue;
                    }
                    let wb = people.walker_body(st.id);
                    let cover = cover_to(&physics.jolt, target_m, wb);
                    let blast =
                        grenade_blast(&params, &det_xray, &space::xray_position(target_m), cover);
                    if blast.any() {
                        hurts.push(Hurt {
                            id: st.id,
                            hit: Hit {
                                kind: blast.kind,
                                power: blast.power,
                                impulse: blast.impulse,
                                direction: blast.direction,
                                who,
                                ..Hit::default()
                            },
                        });
                    }
                }

                // 2. Dynamic bodies & damageable props in `physics.jolt`.
                let all_handles = physics.bodies_within_radius(det_mono, params.blast_radius);
                for (h, target_m, is_dyn) in all_handles {
                    if people.flesh_of_body(h).is_some() {
                        continue;
                    }
                    let cover = cover_to(&physics.jolt, target_m, Some(h));
                    let blast =
                        grenade_blast(&params, &det_xray, &space::xray_position(target_m), cover);
                    if is_dyn && blast.impulse > 0.001 {
                        let push = space::xray_direction(blast.direction) * (blast.impulse * 0.02);
                        physics.jolt.apply_impulse_at_point(h, push, target_m);
                    }
                    if blast.any() {
                        physics.apply_hit(
                            PropHit {
                                body: h,
                                point: target_m,
                                hit: Hit {
                                    kind: blast.kind,
                                    power: blast.power,
                                    impulse: blast.impulse,
                                    direction: blast.direction,
                                    who,
                                    ..Hit::default()
                                },
                            },
                            game_dir,
                            &ds,
                            runtime_models,
                            ctx,
                        );
                    }
                }

                // 3. Player actor.
                if let Some(lp) = player
                    && !lp.rules.dead
                    && !lp.rules.waiting
                    && (lp.position - det_mono).length() <= params.blast_radius
                {
                    let cover = cover_to(&physics.jolt, lp.position, None);
                    let blast = grenade_blast(
                        &params,
                        &det_xray,
                        &space::xray_position(lp.position),
                        cover,
                    );
                    if blast.any() {
                        player_game.hit_actor(
                            core,
                            &Hit {
                                kind: blast.kind,
                                power: blast.power,
                                impulse: blast.impulse,
                                direction: blast.direction,
                                bone: "bip01_spine1".to_owned(),
                                who,
                                ..Hit::default()
                            },
                        );
                    }
                }
            }

            if params.frags > 0 {
                let frags = grenade_fragments(&params, &det_xray, who, weapon);
                self.flights.fire(&frags, player_game.ballistics(), None);
            }

            // 4. Explosion scorch wallmark on nearby static world surface.
            let ini = player_game.system_ini();
            let wm_sec = if params.wallmark_section.is_empty() {
                "explosion_marks"
            } else {
                params.wallmark_section.as_str()
            };
            if let Some(marks) = ini.read_string(wm_sec, "wallmarks") {
                let tex = get_item(marks, 0, ',');
                if !tex.is_empty() {
                    let size = ini
                        .read_string(wm_sec, "size")
                        .map_or(0.6, |t| noolith_data::text::atof(t) as f32)
                        .max(0.15);
                    let max_dist = ini
                        .read_string(wm_sec, "dist")
                        .map_or(0.8, |t| noolith_data::text::atof(t) as f32)
                        .max(0.6);
                    for ray_dir in [
                        Vec3::NEG_Y,
                        Vec3::new(0.7, -0.7, 0.0).normalize_or_zero(),
                        Vec3::new(-0.7, -0.7, 0.0).normalize_or_zero(),
                        Vec3::new(0.0, -0.7, 0.7).normalize_or_zero(),
                        Vec3::new(0.0, -0.7, -0.7).normalize_or_zero(),
                    ] {
                        if let Some(hit) = physics.jolt.cast_ray_filtered(
                            det_mono,
                            ray_dir,
                            max_dist,
                            SpatialQueryFilter::DEFAULT,
                        ) && physics
                            .jolt
                            .body(hit.body)
                            .is_some_and(|b| b.inv_mass == 0.0)
                        {
                            self.pending_wallmarks.push(Wallmark {
                                texture: tex,
                                point: space::xray_position(hit.point),
                                normal: space::to_xray_direction(hit.normal),
                                size,
                            });
                            break;
                        }
                    }
                }
            }
        }
    }

    fn spawn_blood_wallmark(
        &mut self,
        ini: &Ini,
        physics: &LevelPhysics,
        victim: BodyHandle,
        hit_point: Vec3,
        bullet_dir: Vec3,
        power: f32,
    ) {
        let Some(marks) = ini.read_string("bloody_marks", "wallmarks") else {
            return;
        };
        let count = marks.split(',').filter(|s| !s.trim().is_empty()).count();
        if count == 0 {
            return;
        }
        self.roll_seed = self
            .roll_seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let tex = get_item(marks, (self.roll_seed as usize % count) as u32, ',');
        if tex.is_empty() {
            return;
        }
        let max_dist = ini
            .read_string("bloody_marks", "dist")
            .map_or(2.0, |s| noolith_data::text::atof(s) as f32)
            .max(0.5);
        let min_size = ini
            .read_string("bloody_marks", "min_size")
            .map_or(0.06, |s| noolith_data::text::atof(s) as f32)
            .max(0.03);
        let max_size = ini
            .read_string("bloody_marks", "max_size")
            .map_or(0.4, |s| noolith_data::text::atof(s) as f32)
            .max(min_size);
        let nominal = ini
            .read_string("bloody_marks", "nominal_hit")
            .map_or(0.5, |s| noolith_data::text::atof(s) as f32)
            .max(0.05);
        let size = min_size + (max_size - min_size) * (power / nominal).clamp(0.0, 1.0);
        let cast_dir = (bullet_dir.normalize_or_zero() + Vec3::NEG_Y * 0.35).normalize_or_zero();
        if cast_dir == Vec3::ZERO {
            return;
        }
        if let Some(hit) = physics.jolt.cast_ray_filtered(
            hit_point + cast_dir * 0.15,
            cast_dir,
            max_dist,
            SpatialQueryFilter::DEFAULT,
        ) && hit.body != victim
            && physics
                .jolt
                .body(hit.body)
                .is_some_and(|b| b.inv_mass == 0.0)
        {
            self.pending_wallmarks.push(Wallmark {
                texture: tex,
                point: space::xray_position(hit.point),
                normal: space::to_xray_direction(hit.normal),
                size,
            });
        }
    }

    fn load_fx_texture(
        game_dir: &Path,
        name: &str,
        cap: usize,
        ctx: &mut EngineContext,
    ) -> Option<u32> {
        let key = texture_key(name)?;
        let path = game_dir.join(format!("{key}.ntex"));
        let tex =
            textures::read_ntex_file_compressed(&path, true, textures::MAX_HERO_TEXTURE_SIDE)?;
        textures::register_bindless_or_fallback(&mut ctx.assets, tex, cap)
    }

    fn update_wallmarks_and_tracers(
        &mut self,
        dt: f32,
        game_dir: &Path,
        cam_pos: Vec3,
        ctx: &mut EngineContext,
    ) {
        let fade_window_s = 8.0f32;
        for (ent, ttl, base_side) in &mut self.wallmarks {
            *ttl -= dt;
            if *ttl > 0.0 && *ttl < fade_window_s {
                let fade = wallmark_fade(WALLMARK_TTL_S - *ttl, WALLMARK_TTL_S, fade_window_s);
                let cur_side = (*base_side * fade.sqrt()).max(0.005);
                if let Some(tf) = ctx.world.transforms.get_mut_tracked(*ent, ctx.world.tick) {
                    tf.scale = Vec3::new(cur_side, cur_side, 1.0);
                }
            }
        }
        while self
            .wallmarks
            .front()
            .is_some_and(|&(_, ttl, _)| ttl <= 0.0)
        {
            if let Some((ent, _, _)) = self.wallmarks.pop_front() {
                ctx.world.despawn(ent);
            }
        }

        if !self.pending_wallmarks.is_empty() {
            let quad_id = *self.wallmark_quad_mesh.get_or_insert_with(|| {
                ctx.assets.register_mesh(RuntimeMeshAsset {
                    positions: vec![
                        [-0.5, -0.5, 0.0],
                        [0.5, -0.5, 0.0],
                        [0.5, 0.5, 0.0],
                        [-0.5, 0.5, 0.0],
                    ],
                    normals: vec![[0.0, 0.0, 1.0]; 4],
                    uvs: vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
                    indices: vec![0, 1, 2, 0, 2, 3],
                    deformable: false,
                })
            });

            let pending = std::mem::take(&mut self.pending_wallmarks);
            for wm in pending {
                let norm_key = texture_key(&wm.texture).unwrap_or_default();
                let tex_id = if self.warmed_up {
                    self.wallmark_textures.get(&norm_key).copied().flatten()
                } else {
                    *self.wallmark_textures.entry(norm_key).or_insert_with(|| {
                        Self::load_fx_texture(game_dir, &wm.texture, WALLMARK_TEXTURE_CAP, ctx)
                    })
                };
                let normal = space::xray_direction(wm.normal).normalize_or_zero();
                if normal == Vec3::ZERO {
                    continue;
                }
                let style = wallmark_style(&wm.texture);
                let sid = wallmark_style_id(style);
                let mat_slot = if let Some(&pre) = self.wallmark_materials.get(&(tex_id, sid)) {
                    pre
                } else if let Some(&fb) = self.wallmark_materials.get(&(None, sid)) {
                    fb
                } else if self.warmed_up {
                    continue;
                } else {
                    let s = ctx
                        .assets
                        .register_material(dynamic_wallmark_material(tex_id, style));
                    self.wallmark_materials.insert((tex_id, sid), s);
                    s
                };
                self.roll_seed = self
                    .roll_seed
                    .wrapping_mul(1_664_525)
                    .wrapping_add(1_013_904_223);
                let roll = (self.roll_seed as f32 / u32::MAX as f32) * std::f32::consts::TAU;
                let pos = space::from_xray_position(wm.point) + normal * 0.006;
                let rot = (quat_from_rotation_arc(Vec3::Z, normal)
                    * Quat::from_axis_angle(Vec3::Z, roll))
                .normalize();
                let side = (wm.size * 2.0).clamp(0.04, 2.5);

                while self.wallmarks.len() >= MAX_WALLMARKS {
                    if let Some((old, _, _)) = self.wallmarks.pop_front() {
                        ctx.world.despawn(old);
                    }
                }
                let ent = ctx.world.spawn();
                let tick = ctx.world.tick;
                ctx.world.transforms.insert_tracked(
                    ent,
                    Transform {
                        position: pos,
                        rotation: rot,
                        scale: Vec3::new(side, side, 1.0),
                    },
                    tick,
                );
                ctx.world.renderables.insert_tracked(
                    ent,
                    Renderable {
                        meshlet_asset_id: quad_id,
                        material_slot: mat_slot,
                        cast_shadows: false,
                        visible: true,
                        culled: false,
                    },
                    tick,
                );
                self.wallmarks.push_back((ent, WALLMARK_TTL_S, side));
            }
        }

        // Dynamic camera-facing bullet tracer ribbons via fixed deformable pool.
        let segs = self.flights.tracers();
        if segs.is_empty() {
            if let Some(ent) = self.tracer_entity
                && let Some(r) = ctx.world.renderables.get_mut_tracked(ent, ctx.world.tick)
            {
                r.visible = false;
            }
            return;
        }
        let pool_verts = MAX_TRACER_QUADS * 4;
        let mut positions = Vec::with_capacity(pool_verts);
        let mut normals = Vec::with_capacity(pool_verts);
        for seg in segs.iter().take(MAX_TRACER_QUADS) {
            let head = space::from_xray_position(seg.head);
            let tail = space::from_xray_position(seg.tail);
            let axis = (head - tail).normalize_or_zero();
            if axis == Vec3::ZERO {
                continue;
            }
            let to_cam = (cam_pos - head).normalize_or_zero();
            let raw_side = axis
                .cross(if to_cam == Vec3::ZERO {
                    Vec3::Y
                } else {
                    to_cam
                })
                .normalize_or_zero();
            let side = (if raw_side == Vec3::ZERO {
                Vec3::X
            } else {
                raw_side
            }) * (seg.width * 0.5);
            let nrm = if to_cam == Vec3::ZERO {
                [0.0, 1.0, 0.0]
            } else {
                [to_cam.x, to_cam.y, to_cam.z]
            };
            for v in [tail - side, tail + side, head + side, head - side] {
                positions.push([v.x, v.y, v.z]);
            }
            normals.extend([nrm; 4]);
        }
        if positions.is_empty() {
            if let Some(ent) = self.tracer_entity
                && let Some(r) = ctx.world.renderables.get_mut_tracked(ent, ctx.world.tick)
            {
                r.visible = false;
            }
            return;
        }
        let collapsed_anchor = positions[0];
        positions.resize(pool_verts, collapsed_anchor);
        normals.resize(pool_verts, [0.0, 1.0, 0.0]);
        let mesh_id = *self
            .tracer_mesh_id
            .get_or_insert_with(|| ctx.assets.register_mesh(build_tracer_pool_mesh()));
        ctx.assets
            .update_deformable_mesh(mesh_id, positions, normals);
        let mat_slot = *self.tracer_mat_slot.get_or_insert_with(|| {
            let tex =
                Self::load_fx_texture(game_dir, "fx\\fx_tracer_weapons", WALLMARK_TEXTURE_CAP, ctx)
                    .or_else(|| {
                        Self::load_fx_texture(game_dir, "fx\\fx_tracer", WALLMARK_TEXTURE_CAP, ctx)
                    });
            ctx.assets
                .register_material(RuntimeMaterialDesc::particle_additive(
                    tex,
                    [1.0, 0.86, 0.48, 1.0],
                    2.25,
                    false,
                ))
        });
        let tick = ctx.world.tick;
        match self.tracer_entity {
            Some(ent) => {
                if let Some(r) = ctx.world.renderables.get_mut_tracked(ent, tick) {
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
                        meshlet_asset_id: mesh_id,
                        material_slot: mat_slot,
                        cast_shadows: false,
                        visible: true,
                        culled: false,
                    },
                    tick,
                );
                self.tracer_entity = Some(ent);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::game::weapon::Shot;
    use std::path::PathBuf;

    #[test]
    fn bullets_stop_at_walls_push_dynamic_crates_and_damage_player() {
        let mut ctx = EngineContext::default();
        let mut physics = LevelPhysics::new(None);
        let people = PeopleState::default();
        let mut rm = RuntimeModels::default();
        let mut snd = SoundSystem::default();
        let mut bullets = BulletsState::default();

        let fake_dir = PathBuf::from("/tmp/noolith_bullets_test");
        let shell = Shell::new(None, fake_dir.clone());
        let pg = PlayerGame::open(&fake_dir.to_string_lossy());
        pg.new_game_actor(None);

        // Static wall at z = -20.5, dynamic 10 kg crate at (1.0, 1.5, -10.5).
        let _wall = physics.add_static_collider(
            Transform::from_xyz(0.0, 1.5, -20.5),
            crate::scene::StaticColliderShape::Cuboid {
                half_extents: Vec3::new(10.0, 10.0, 0.5),
            },
            None,
        );
        let crate_body = physics.jolt.add_shaped_body(
            RigidBodyDesc {
                position: Vec3::new(1.0, 1.5, -10.5),
                velocity: Vec3::ZERO,
                half_extents: Vec3::splat(0.5),
                inv_mass: 1.0 / 10.0,
                restitution: 0.0,
                friction: 0.5,
            },
            ColliderShape::Box {
                half_extents: Vec3::splat(0.5),
            },
        );
        physics.jolt.body_mut(crate_body).unwrap().layers =
            CollisionLayers::new(LAYER_SINGLE_PROP, u32::MAX);
        physics.register_body(crate_body, None);

        // Fire from x = 1.0 along X-Ray +Z (Monorok -Z) -> hits dynamic crate!
        let mut wf = WeaponFrameOut::default();
        wf.shots.push(Shot {
            origin: [1.0, 1.5, 0.0],
            direction: [0.0, 0.0, 1.0],
            speed: 550.0,
            power: 0.4,
            impulse: 100.0,
            max_distance: 200.0,
            ..Shot::default()
        });
        let _ = bullets.step(
            1.0 / 60.0,
            false,
            &fake_dir,
            &shell,
            None,
            &pg,
            None,
            &wf,
            &people,
            &mut physics,
            None,
            &mut rm,
            &mut snd,
            &mut ctx,
        );
        wf.shots.clear();
        for _ in 0..8 {
            let _ = bullets.step(
                1.0 / 60.0,
                false,
                &fake_dir,
                &shell,
                None,
                &pg,
                None,
                &wf,
                &people,
                &mut physics,
                None,
                &mut rm,
                &mut snd,
                &mut ctx,
            );
        }
        assert!(bullets.flights.is_empty());
        assert!(
            physics.jolt.body(crate_body).unwrap().velocity.z < -0.05,
            "bullet pushed dynamic crate along -Z"
        );

        // NPC bullet aimed at player capsule at (0, 1.0, -8.0) damages player!
        let mut lp = LevelPlayer::new(
            Some((Vec3::new(0.0, 0.1, -8.0), 0.0)),
            Vec3::splat(-30.0),
            Vec3::splat(30.0),
            None,
            None,
        );
        lp.rules.place(true);
        let hp_before = pg.actor_status().health;
        bullets.flights.fire(
            &[Shot {
                origin: [0.0, 1.2, 0.0],
                direction: [0.0, 0.0, 1.0],
                speed: 550.0,
                power: 0.4,
                impulse: 80.0,
                max_distance: 200.0,
                who: 77,
                ..Shot::default()
            }],
            pg.ballistics(),
            None,
        );
        for _ in 0..8 {
            let _ = bullets.step(
                1.0 / 60.0,
                false,
                &fake_dir,
                &shell,
                Some(&lp),
                &pg,
                None,
                &wf,
                &people,
                &mut physics,
                None,
                &mut rm,
                &mut snd,
                &mut ctx,
            );
        }
        assert!(pg.actor_status().health < hp_before);
    }
}
