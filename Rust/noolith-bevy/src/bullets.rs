//! The bullets the player's weapon fires, flown through the level. The
//! Unreal part of `UNoolithBulletSubsystem` (NoolithCombat.cpp, on the
//! `unreal-last` branch): Unreal traced each frame's stretch of a bullet's
//! flight on its visibility channel; here Avian's rays do, against the
//! level's collision, the props' boxes and what the physics moves. The
//! flight itself and what a hit does are the core's
//! (`noolith_game::bullets`).
//!
//! A bullet pushes a loose thing it hits, and its impact sounds as the
//! surface's game material has it. The impact's particles come with the
//! particles (stage 8), and bullets hitting people, monsters and the player
//! with them (stage 6).

use std::collections::{HashMap, VecDeque};

use avian3d::prelude::{
    Collider, ColliderOf, Forces, LinearVelocity, Mass, RigidBody, SpatialQuery,
    SpatialQueryFilter, WriteRigidBodyForces,
};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::ecs::system::SystemParam;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use noolith_data::game::combat::Hit;
use noolith_data::game::grenade::{
    GrenadeParams, grenade_blast, grenade_fragments, grenade_velocity,
};
use noolith_data::ini::get_item;
use noolith_data::texture::read_ntex;
use noolith_game::bullets::{Creature, Flights, Met, Tracer, Wallmark};
use noolith_game::materials::{texture_key, wallmark_style};

use crate::game::{Game, GameFrame, WeaponFrame};
use crate::level::{self, LevelPart, Rendering};
use crate::loading::LevelChoice;
use crate::materials::{WallmarkMaterial, dynamic_wallmark_material};
use crate::models::{AnimatedModel, ModelAssets, RuntimeModels};
use crate::particles::PlayParticles;
use crate::people::{Flesh, Hurt, People};
use crate::physics::{self, BodyMaterial, DamageableTarget, Loose, PropHit, RuntimeDrawing};
use crate::player::Player;
use crate::scripts::Scripts;
use crate::shell::Shell as GameShell;
use crate::sound::{LevelSurfaces, PlaySound};
use crate::{AppState, space, textures};

const MAX_WALLMARKS: usize = 256;
const WALLMARK_TTL_S: f32 = 120.0;
const WALLMARK_FADE_S: f32 = 15.0;

/// Queues a surface wallmark (bullet hole, blast scorch, blood splatter, or
/// physics collide mark).
#[derive(Message, Clone, Debug)]
pub struct SpawnWallmark(pub Wallmark);

/// The bullets in flight in the level, plus pooled tracer & wallmark visuals.
#[derive(Resource, Default)]
struct Bullets {
    flights: Flights,
    pending_wallmarks: Vec<Wallmark>,
    wallmarks: VecDeque<(Entity, Handle<WallmarkMaterial>, f32)>,
    wallmark_quad: Option<Handle<Mesh>>,
    wallmark_images: HashMap<String, Option<Handle<Image>>>,
    tracer_entity: Option<Entity>,
    tracer_mesh: Option<Handle<Mesh>>,
    tracer_material: Option<Handle<StandardMaterial>>,
    roll_seed: u32,
}

/// Marker on a thrown bolt (`CMissile` without blast) so anomalous zones play
/// `bolt_entrance_particles`.
#[derive(Component)]
pub struct ThrownBolt;

/// A thrown bolt, hand grenade, or launched grenade/rocket in flight.
#[derive(Component)]
struct ThrownMissile {
    fuse_s: f32,
    explode_on_contact: bool,
    arm_grace_s: f32,
    prev_pos: Vec3,
    who: u32,
    weapon: u32,
    params: GrenadeParams,
    parts: Vec<Entity>,
}

pub struct BulletsPlugin;

impl Plugin for BulletsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Bullets>()
            .add_message::<SpawnWallmark>()
            .add_message::<PropHit>()
            .add_systems(
                Update,
                (
                    fire,
                    throw_missiles,
                    detonate_missiles,
                    fly,
                    draw_tracers_and_wallmarks,
                )
                    .chain()
                    .after(GameFrame)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(OnExit(AppState::Playing), |mut bullets: ResMut<Bullets>| {
                bullets.flights.clear();
                *bullets = Bullets::default();
            });
    }
}

/// The frame's shots leave the barrel (both the player's and online NPCs').
fn fire(
    game: Option<NonSend<Game>>,
    scripts: Option<NonSend<Scripts>>,
    people: Option<Res<People>>,
    players: Query<Entity, With<Player>>,
    frame: Res<WeaponFrame>,
    mut bullets: ResMut<Bullets>,
) {
    let Some(game) = game else { return };
    let ballistics = game.player.ballistics();
    let player_bits = players.single().ok().map(Entity::to_bits);
    if !frame.0.shots.is_empty() {
        bullets
            .flights
            .fire(&frame.0.shots, ballistics, player_bits);
    }
    if let Some(scripts) = scripts {
        scripts.engine.set_external_ballistics(true);
        for (shot, shooter_id) in scripts.engine.take_npc_shots() {
            let shooter = people
                .as_ref()
                .and_then(|p| p.walker_entity(shooter_id))
                .map(Entity::to_bits);
            bullets.flights.fire(&[shot], ballistics, shooter);
        }
    }
}

/// Spawns dynamic rigid-body bolts and grenades thrown by the player this frame.
#[allow(clippy::too_many_arguments)]
fn throw_missiles(
    mut commands: Commands,
    game: Option<NonSend<Game>>,
    frame: Res<WeaponFrame>,
    players: Query<(Entity, &Player, &Transform)>,
    choice: Option<Res<LevelChoice>>,
    shell: Option<Res<GameShell>>,
    rendering: Option<Res<Rendering>>,
    mut library: Option<ResMut<RuntimeModels>>,
    mut assets: Option<ModelAssets>,
) {
    if frame.0.thrown.is_empty() && frame.0.launched_grenades.is_empty() {
        return;
    }
    let (Some(game), Ok((_, player, place))) = (game, players.single()) else {
        return;
    };
    let eye = place.translation + Vec3::Y * player.rules.eye_above_middle();
    let view_xray = player.rules.view();
    let forward_bevy = space::xray_direction(view_xray).normalize_or_zero();
    let start_at = eye + forward_bevy * 0.55;
    let ini = game.player.system_ini().clone();
    for thrown in &frame.0.thrown {
        let vel_xray = grenade_velocity(&view_xray, thrown.force, Some(&player.rules.velocity));
        let vel_bevy = space::xray_direction(vel_xray);
        let fuse_s = (thrown.params.destroy_time_ms as f32 * 0.001).max(0.05);
        let mut spawned_parts: Option<Vec<Entity>> = None;
        if let (Some(choice), Some(shell), Some(rendering), Some(lib), Some(assets)) = (
            choice.as_deref(),
            shell.as_deref(),
            rendering.as_deref(),
            library.as_deref_mut(),
            assets.as_mut(),
        ) && let Some(visual) = ini
            .read_string(&thrown.section, "visual")
            .map(str::to_owned)
            && let Some(model) = lib.get(&choice.game_dir, &visual, "missile model", assets)
        {
            let mass = ini
                .read_string(&thrown.section, "ph_mass")
                .map_or(0.3, |m| noolith_data::text::atof(m) as f32)
                .max(0.1);
            let settings = level::draw_settings(shell, *rendering);
            let mut drawing = RuntimeDrawing {
                settings: &settings,
                shell,
                assets,
            };
            let parts = physics::spawn_runtime(
                &mut commands,
                &model,
                None,
                mass,
                Transform::from_translation(start_at),
                None,
                vel_bevy,
                &mut drawing,
            );
            if !parts.is_empty() {
                spawned_parts = Some(parts);
            }
        }
        let parts = spawned_parts.unwrap_or_else(|| {
            let e = commands
                .spawn((
                    RigidBody::Dynamic,
                    Collider::sphere(0.06),
                    Mass(0.35),
                    LinearVelocity(vel_bevy),
                    Transform::from_translation(start_at),
                    DespawnOnExit(AppState::Playing),
                ))
                .id();
            vec![e]
        });
        let root = parts[0];
        let is_bolt =
            thrown.section == "bolt" || (thrown.params.blast <= 0.0 && thrown.params.frags <= 0);
        commands.entity(root).insert((
            Loose {
                bodies: parts.clone(),
            },
            ThrownMissile {
                fuse_s,
                explode_on_contact: false,
                arm_grace_s: 0.0,
                prev_pos: start_at,
                who: 0,
                weapon: 0,
                params: thrown.params.clone(),
                parts,
            },
        ));
        if is_bolt {
            commands.entity(root).insert(ThrownBolt);
        }
    }
    for launched in &frame.0.launched_grenades {
        let Some(params) = GrenadeParams::load_missile(&ini, &launched.missile_section) else {
            continue;
        };
        let vel_bevy = space::xray_direction(launched.velocity);
        let launch_dir = vel_bevy.normalize_or_zero();
        let launch_at = space::from_xray_position(launched.origin) + launch_dir * 0.55;
        let fuse_s = (params.destroy_time_ms as f32 * 0.001).max(0.1);
        let mut spawned_parts: Option<Vec<Entity>> = None;
        if let (Some(choice), Some(shell), Some(rendering), Some(lib), Some(assets)) = (
            choice.as_deref(),
            shell.as_deref(),
            rendering.as_deref(),
            library.as_deref_mut(),
            assets.as_mut(),
        ) && let Some(visual) = ini
            .read_string(&launched.missile_section, "visual")
            .or_else(|| ini.read_string(&launched.ammo_section, "visual"))
            .map(str::to_owned)
            && let Some(model) = lib.get(&choice.game_dir, &visual, "launched grenade", assets)
        {
            let mass = ini
                .read_string(&launched.missile_section, "ph_mass")
                .map_or(0.5, |m| noolith_data::text::atof(m) as f32)
                .max(0.1);
            let settings = level::draw_settings(shell, *rendering);
            let mut drawing = RuntimeDrawing {
                settings: &settings,
                shell,
                assets,
            };
            let orient = if launch_dir.length_squared() > 0.5 {
                Transform::from_translation(launch_at).looking_to(launch_dir, Vec3::Y)
            } else {
                Transform::from_translation(launch_at)
            };
            let parts = physics::spawn_runtime(
                &mut commands,
                &model,
                None,
                mass,
                orient,
                None,
                vel_bevy,
                &mut drawing,
            );
            if !parts.is_empty() {
                spawned_parts = Some(parts);
            }
        }
        let parts = spawned_parts.unwrap_or_else(|| {
            let e = commands
                .spawn((
                    RigidBody::Dynamic,
                    Collider::sphere(0.05),
                    Mass(0.5),
                    LinearVelocity(vel_bevy),
                    Transform::from_translation(launch_at),
                    DespawnOnExit(AppState::Playing),
                ))
                .id();
            vec![e]
        });
        let root = parts[0];
        commands.entity(root).insert((
            Loose {
                bodies: parts.clone(),
            },
            ThrownMissile {
                fuse_s,
                explode_on_contact: true,
                arm_grace_s: 0.06,
                prev_pos: launch_at,
                who: launched.who,
                weapon: launched.weapon,
                params,
                parts,
            },
        ));
    }
}

/// Ticks flying bolts and grenades and detonates expired fuses (`CExplosive::Explode`).
#[allow(clippy::too_many_arguments)]
fn detonate_missiles(
    mut commands: Commands,
    time: Res<Time>,
    game: Option<NonSend<Game>>,
    scripts: Option<NonSend<Scripts>>,
    mut missiles: Query<(&mut ThrownMissile, &GlobalTransform)>,
    query: SpatialQuery,
    colliders: Query<&ColliderOf>,
    kinds: Query<&RigidBody>,
    flesh: Query<(Entity, &Flesh, &GlobalTransform)>,
    damageables: Query<(Entity, &GlobalTransform), With<DamageableTarget>>,
    mut dynamic_bodies: Query<(Entity, &GlobalTransform, Forces)>,
    players: Query<(Entity, &Player, &Transform)>,
    mut bullets: ResMut<Bullets>,
    (mut sounds, mut particles, mut hurts, mut prop_hits): (
        MessageWriter<PlaySound>,
        MessageWriter<PlayParticles>,
        MessageWriter<Hurt>,
        MessageWriter<PropHit>,
    ),
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let core = scripts.as_deref().map(|s| s.engine.core());
    for (mut missile, place) in &mut missiles {
        missile.fuse_s -= dt;
        let cur_bevy = place.translation();
        let mut contact_bevy: Option<Vec3> = None;
        if missile.explode_on_contact {
            let in_grace = missile.arm_grace_s > 0.0;
            missile.arm_grace_s = (missile.arm_grace_s - dt).max(0.0);
            let step = cur_bevy - missile.prev_pos;
            let step_len = step.length();
            if step_len > 1e-4
                && let Ok(dir) = Dir3::new(step)
            {
                let filter =
                    SpatialQueryFilter::default().with_excluded_entities(missile.parts.clone());
                if let Some(hit) =
                    query.cast_ray(missile.prev_pos, dir, step_len + 0.06, true, &filter)
                {
                    let hit_body = colliders.get(hit.entity).map_or(hit.entity, |of| of.body);
                    let is_shooter = in_grace && players.get(hit_body).is_ok();
                    if !is_shooter {
                        contact_bevy =
                            Some(missile.prev_pos + step.normalize_or_zero() * hit.distance);
                        missile.fuse_s = 0.0;
                    }
                }
            }
            missile.prev_pos = cur_bevy;
        }
        if missile.fuse_s > 0.0 {
            continue;
        }
        let det_bevy = contact_bevy.unwrap_or(cur_bevy);
        let det_xray = space::xray_position(det_bevy);
        for &part in &missile.parts {
            commands.entity(part).despawn();
        }
        let params = &missile.params;
        if params.blast <= 0.0 && params.frags <= 0 {
            continue;
        }
        if !params.explode_sound.is_empty() {
            sounds.write(PlaySound::at(&params.explode_sound, det_bevy));
        }
        if !params.explode_particles.is_empty() {
            particles.write(PlayParticles::at(
                &params.explode_particles,
                Transform::from_translation(det_bevy),
            ));
        }
        let cover_to = |target_bevy: Vec3, ignore_target: Option<Entity>| -> f32 {
            let to = target_bevy - det_bevy;
            let dist = to.length();
            let Ok(dir) = Dir3::new(to) else {
                return 1.0;
            };
            let mut excluded = missile.parts.clone();
            if let Some(t) = ignore_target {
                excluded.push(t);
            }
            let filter = SpatialQueryFilter::default().with_excluded_entities(excluded);
            if let Some(hit) = query.cast_ray(det_bevy, dir, dist, true, &filter) {
                let body = colliders.get(hit.entity).map_or(hit.entity, |of| of.body);
                if Some(body) != ignore_target && kinds.get(body) == Ok(&RigidBody::Static) {
                    return 0.0;
                }
            }
            1.0
        };
        if params.blast_radius > 0.0 {
            for (entity, creature, tf) in &flesh {
                let target_bevy = tf.translation();
                if target_bevy.distance(det_bevy) > params.blast_radius {
                    continue;
                }
                let cover = cover_to(target_bevy, Some(entity));
                let blast =
                    grenade_blast(params, &det_xray, &space::xray_position(target_bevy), cover);
                if blast.any() {
                    hurts.write(Hurt {
                        id: creature.id,
                        hit: Hit {
                            kind: blast.kind,
                            power: blast.power,
                            impulse: blast.impulse,
                            direction: blast.direction,
                            who: missile.who,
                            ..Hit::default()
                        },
                    });
                }
            }
            for (entity, tf, mut forces) in &mut dynamic_bodies {
                if missile.parts.contains(&entity) || kinds.get(entity) != Ok(&RigidBody::Dynamic) {
                    continue;
                }
                let target_bevy = tf.translation();
                if target_bevy.distance(det_bevy) > params.blast_radius {
                    continue;
                }
                let cover = cover_to(target_bevy, Some(entity));
                let blast =
                    grenade_blast(params, &det_xray, &space::xray_position(target_bevy), cover);
                if blast.impulse > 0.001 {
                    let push = space::xray_direction(blast.direction) * (blast.impulse * 0.02);
                    forces.apply_linear_impulse(push);
                }
            }
            for (entity, tf) in &damageables {
                if missile.parts.contains(&entity) {
                    continue;
                }
                let target_bevy = tf.translation();
                if target_bevy.distance(det_bevy) > params.blast_radius {
                    continue;
                }
                let cover = cover_to(target_bevy, Some(entity));
                let blast =
                    grenade_blast(params, &det_xray, &space::xray_position(target_bevy), cover);
                if blast.any() {
                    prop_hits.write(PropHit {
                        body: entity,
                        point: target_bevy,
                        hit: Hit {
                            kind: blast.kind,
                            power: blast.power,
                            impulse: blast.impulse,
                            direction: blast.direction,
                            who: missile.who,
                            ..Hit::default()
                        },
                    });
                }
            }
            if let (Some(game), Ok((player_ent, player, player_tf))) = (&game, players.single())
                && !player.rules.dead
                && !player.rules.waiting
                && player_tf.translation.distance(det_bevy) <= params.blast_radius
            {
                let cover = cover_to(player_tf.translation, Some(player_ent));
                let blast = grenade_blast(
                    params,
                    &det_xray,
                    &space::xray_position(player_tf.translation),
                    cover,
                );
                if blast.any() {
                    game.player.hit_actor(
                        core,
                        &Hit {
                            kind: blast.kind,
                            power: blast.power,
                            impulse: blast.impulse,
                            direction: blast.direction,
                            bone: "bip01_spine1".to_owned(),
                            who: missile.who,
                            ..Hit::default()
                        },
                    );
                }
            }
        }
        if params.frags > 0
            && let Some(game) = &game
        {
            let frags = grenade_fragments(params, &det_xray, missile.who, missile.weapon);
            bullets.flights.fire(&frags, game.player.ballistics(), None);
        }
        if let Some(game) = &game {
            let ini = game.player.system_ini();
            let wm_sec = if params.wallmark_section.is_empty() {
                "explosion_marks"
            } else {
                params.wallmark_section.as_str()
            };
            if let Some(marks) = ini.read_string(wm_sec, "wallmarks") {
                let tex = get_item(marks, 0, ',');
                let size = ini
                    .read_string(wm_sec, "size")
                    .map_or(0.6, |t| noolith_data::text::atof(t) as f32)
                    .max(0.15);
                let max_dist = ini
                    .read_string(wm_sec, "dist")
                    .map_or(0.8, |t| noolith_data::text::atof(t) as f32)
                    .max(0.6);
                let filter =
                    SpatialQueryFilter::default().with_excluded_entities(missile.parts.clone());
                for ray_dir in [
                    Vec3::NEG_Y,
                    Vec3::new(0.7, -0.7, 0.0),
                    Vec3::new(-0.7, -0.7, 0.0),
                    Vec3::new(0.0, -0.7, 0.7),
                    Vec3::new(0.0, -0.7, -0.7),
                ] {
                    let Ok(dir) = Dir3::new(ray_dir) else {
                        continue;
                    };
                    if let Some(hit) = query.cast_ray(det_bevy, dir, max_dist, true, &filter) {
                        let body = colliders.get(hit.entity).map_or(hit.entity, |of| of.body);
                        if kinds.get(body) == Ok(&RigidBody::Static) && !tex.is_empty() {
                            let pt = det_bevy + *dir * hit.distance;
                            bullets.pending_wallmarks.push(Wallmark {
                                texture: tex.clone(),
                                point: space::xray_position(pt),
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
}

/// Avian's rays as the bullets' tracer, with what each collider is of, plus
/// exact ray-capsule intersection against the player.
#[derive(SystemParam)]
struct Rays<'w, 's> {
    query: SpatialQuery<'w, 's>,
    colliders: Query<'w, 's, &'static ColliderOf>,
    kinds: Query<'w, 's, &'static RigidBody>,
    materials: Query<'w, 's, &'static BodyMaterial>,
    flesh: Query<'w, 's, &'static Flesh>,
    models: Query<'w, 's, &'static AnimatedModel>,
    places: Query<'w, 's, &'static GlobalTransform>,
    players: Query<'w, 's, (Entity, &'static Player, &'static Transform)>,
}

/// Ray against a vertical capsule centered at `center` with total `half_height`
/// and `radius`. Returns `(distance, outward_normal)` if hit in `0..=max_dist`.
fn ray_capsule_hit(
    from: Vec3,
    dir: Vec3,
    max_dist: f32,
    center: Vec3,
    half_height: f32,
    radius: f32,
) -> Option<(f32, Vec3)> {
    let seg_half = (half_height - radius).max(0.0);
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
        let c = oc.length_squared() - radius * radius;
        let disc = b * b - c;
        if disc >= 0.0 {
            let t = -b - disc.sqrt();
            let p = from + dir * t;
            consider(t, (p - cap).normalize_or_zero());
        }
    }
    best
}

impl Rays<'_, '_> {
    /// The body a collider is of.
    fn body(&self, collider: Entity) -> Entity {
        self.colliders.get(collider).map_or(collider, |of| of.body)
    }

    fn material_of(&self, collider: Entity, body: Entity) -> Option<usize> {
        self.materials
            .get(collider)
            .or_else(|_| self.materials.get(body))
            .ok()
            .and_then(|bm| bm.0)
    }

    /// The bone of someone's model nearest a point (`BoneAt`), or "" for the
    /// whole body.
    fn bone_at(&self, body: Entity, point: Vec3) -> String {
        let Ok(model) = self.models.get(body) else {
            return String::new();
        };
        model
            .bones()
            .filter_map(|(name, joint)| {
                let at = self.places.get(joint).ok()?.translation();
                Some((name, at.distance_squared(point)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or_else(String::new, |(name, _)| name.to_string())
    }
}

impl Tracer for Rays<'_, '_> {
    fn trace(&mut self, from: [f32; 3], to: [f32; 3], ignored: &[u64]) -> Option<Met> {
        let (from, to) = (space::xray_direction(from), space::xray_direction(to));
        let stretch = (to - from).length();
        let direction = Dir3::new(to - from).ok()?;
        let filter = SpatialQueryFilter::default().with_excluded_entities(
            ignored
                .iter()
                .filter_map(|&bits| Entity::try_from_bits(bits)),
        );
        let world_hit = self.query.cast_ray(from, direction, stretch, true, &filter);
        let max_player_dist = world_hit.map_or(stretch, |h| h.distance);
        if let Ok((player_entity, player, player_place)) = self.players.single()
            && !player.rules.dead
            && !player.rules.waiting
            && !ignored.contains(&player_entity.to_bits())
            && let Some((t, normal)) = ray_capsule_hit(
                from,
                *direction,
                max_player_dist,
                player_place.translation,
                player.rules.half_height(),
                noolith_game::player::RADIUS,
            )
        {
            let point = from + *direction * t;
            return Some(Met {
                point: space::xray_position(point),
                normal: space::xray_position(normal),
                body: player_entity.to_bits(),
                level: false,
                material: None,
                creature: Some(Creature {
                    material: "creatures\\actor",
                    bone: "bip01_spine1".to_owned(),
                }),
            });
        }
        let hit = world_hit?;
        let body = self.body(hit.entity);
        let point = from + *direction * hit.distance;
        let creature = self.flesh.get(body).ok().map(|flesh| Creature {
            material: flesh.material,
            bone: self.bone_at(body, point),
        });
        Some(Met {
            point: space::xray_position(point),
            normal: space::xray_position(hit.normal),
            body: body.to_bits(),
            // The level's collision stands still; a prop's box does too, and
            // has no triangle of the level's near it.
            level: self.kinds.get(body) == Ok(&RigidBody::Static),
            material: self.material_of(hit.entity, body),
            creature,
        })
    }
}

/// A frame of the bullets' flight: what each meets is pushed, if the physics
/// moves it, and sounds as it is struck.
#[allow(clippy::too_many_arguments)]
fn fly(
    time: Res<Time>,
    game: Option<NonSend<Game>>,
    scripts: Option<NonSend<Scripts>>,
    mut bullets: ResMut<Bullets>,
    mut level: Option<ResMut<LevelSurfaces>>,
    mut rays: Rays,
    mut bodies: Query<Forces>,
    mut sounds: MessageWriter<PlaySound>,
    mut particles: MessageWriter<PlayParticles>,
    mut hurts: MessageWriter<Hurt>,
    mut prop_hits: MessageWriter<PropHit>,
) {
    if bullets.flights.is_empty() {
        return;
    }
    let core = scripts.as_deref().map(|s| s.engine.core());
    let surfaces = level.as_mut().map(|level| level.surfaces());
    let struck = bullets.flights.step(time.delta_secs(), &mut rays, surfaces);
    for hit in struck {
        if let Some(wm) = hit.wallmark.clone() {
            bullets.pending_wallmarks.push(wm);
        }
        let point = space::xray_direction(hit.point);
        if hit.impulse > 0.0
            && let Some(body) = Entity::try_from_bits(hit.body)
            && rays.kinds.get(body) == Ok(&RigidBody::Dynamic)
            && let Ok(mut body) = bodies.get_mut(body)
        {
            let push = space::xray_direction(hit.direction) * hit.impulse;
            body.apply_linear_impulse_at_point(push, point);
        }
        if let Some(hurt) = hit.hit.clone()
            && let Some(body) = Entity::try_from_bits(hit.body)
        {
            if rays.players.get(body).is_ok() {
                if let Some(game) = &game {
                    game.player.hit_actor(core, &hurt);
                }
            } else if let Ok(flesh) = rays.flesh.get(body) {
                debug!(
                    "Noolith: a bullet hit {} on {:?}: {}",
                    flesh.id, hurt.bone, hurt.power
                );
                if hurt.power > 0.02
                    && let Some(game) = &game
                {
                    spawn_blood_wallmark(
                        game.player.system_ini(),
                        &rays,
                        body,
                        point,
                        space::xray_direction(hit.direction),
                        hurt.power,
                        &mut bullets,
                    );
                }
                hurts.write(Hurt {
                    id: flesh.id,
                    hit: hurt,
                });
            } else {
                prop_hits.write(PropHit {
                    body,
                    point,
                    hit: hurt,
                });
            }
        }
        if let Some(sound) = &hit.sound {
            sounds.write(PlaySound::at(sound, point));
        }
        if let Some(effect) = &hit.particles {
            let normal = space::xray_direction(hit.normal).normalize_or_zero();
            let where_at = if normal == Vec3::ZERO {
                Transform::from_translation(point)
            } else {
                let up = if normal.y.abs() > 0.999 {
                    Vec3::Z
                } else {
                    Vec3::Y
                };
                Transform::from_translation(point).looking_to(normal, up)
            };
            particles.write(PlayParticles::at(effect, where_at));
        }
        debug!(
            "Noolith: a bullet struck at {point}: {}, {}",
            hit.sound.as_deref().unwrap_or("no sound"),
            hit.particles.as_deref().unwrap_or("no particles")
        );
    }
}

fn spawn_blood_wallmark(
    ini: &noolith_data::ini::Ini,
    rays: &Rays,
    victim: Entity,
    hit_point: Vec3,
    bullet_dir: Vec3,
    power: f32,
    bullets: &mut Bullets,
) {
    let Some(marks) = ini.read_string("bloody_marks", "wallmarks") else {
        return;
    };
    let count = marks.split(',').filter(|s| !s.trim().is_empty()).count();
    if count == 0 {
        return;
    }
    bullets.roll_seed = bullets
        .roll_seed
        .wrapping_mul(1_664_525)
        .wrapping_add(1_013_904_223);
    let pick_idx = (bullets.roll_seed as usize) % count;
    let tex = get_item(marks, pick_idx as u32, ',');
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
    let cast_vec = (bullet_dir.normalize_or_zero() + Vec3::NEG_Y * 0.35).normalize_or(Vec3::NEG_Y);
    let Ok(dir) = Dir3::new(cast_vec) else {
        return;
    };
    let filter = SpatialQueryFilter::default().with_excluded_entities([victim]);
    if let Some(hit) = rays.query.cast_ray(hit_point, dir, max_dist, true, &filter) {
        let hit_body = rays.body(hit.entity);
        if rays.kinds.get(hit_body) == Ok(&RigidBody::Static) {
            let pt = hit_point + *dir * hit.distance;
            bullets.pending_wallmarks.push(Wallmark {
                texture: tex,
                point: space::xray_position(pt),
                normal: space::to_xray_direction(hit.normal),
                size,
            });
        }
    }
}

fn load_fx_image(
    game_dir: &std::path::Path,
    name: &str,
    images: &mut Assets<Image>,
) -> Option<Handle<Image>> {
    let key = texture_key(name)?;
    let path = game_dir.join("textures").join(format!("{key}.ntex"));
    let bytes = std::fs::read(path).ok()?;
    let ntex = read_ntex(&bytes).ok()?;
    let img = textures::image(ntex)?;
    Some(images.add(img))
}

/// Updates the pooled additive bullet-tracer mesh and spawns bounded surface
/// wallmarks (`CBulletManager::Render` + `WallmarksEngine`).
#[allow(clippy::too_many_arguments)]
fn draw_tracers_and_wallmarks(
    mut commands: Commands,
    time: Res<Time>,
    choice: Option<Res<LevelChoice>>,
    mut bullets: ResMut<Bullets>,
    mut external_wallmarks: MessageReader<SpawnWallmark>,
    cameras: Query<&GlobalTransform, (With<Camera3d>, With<LevelPart>)>,
    mut visibilities: Query<&mut Visibility>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut wallmark_materials: Option<ResMut<Assets<WallmarkMaterial>>>,
    images: Option<ResMut<Assets<Image>>>,
) {
    for queued in external_wallmarks.read() {
        bullets.pending_wallmarks.push(queued.0.clone());
    }
    let dt = time.delta_secs();
    for (_, _, ttl) in &mut bullets.wallmarks {
        *ttl -= dt;
    }
    while bullets
        .wallmarks
        .front()
        .is_some_and(|(_, _, ttl)| *ttl <= 0.0)
    {
        if let Some((ent, mat_handle, _)) = bullets.wallmarks.pop_front() {
            commands.entity(ent).try_despawn();
            if let Some(wm_assets) = wallmark_materials.as_deref_mut() {
                wm_assets.remove(&mat_handle);
            }
        }
    }
    let (Some(mut meshes), Some(mut materials), Some(mut wm_materials), Some(mut images)) =
        (meshes, materials, wallmark_materials, images)
    else {
        bullets.pending_wallmarks.clear();
        return;
    };
    let game_dir = choice.as_deref().map(|c| c.game_dir.as_path());
    let now_s = time.elapsed_secs();

    // 1. Spawn queued bullet, blast, blood, and impact wallmarks onto static world geometry.
    if !bullets.pending_wallmarks.is_empty() {
        let quad = bullets
            .wallmark_quad
            .get_or_insert_with(|| {
                let mut m = Mesh::from(Rectangle::new(1.0, 1.0));
                m.enable_raytracing = false;
                meshes.add(m)
            })
            .clone();
        let pending = std::mem::take(&mut bullets.pending_wallmarks);
        for wm in pending {
            let Some(dir_path) = game_dir else {
                continue;
            };
            let img = bullets
                .wallmark_images
                .entry(wm.texture.clone())
                .or_insert_with(|| load_fx_image(dir_path, &wm.texture, &mut images))
                .clone();
            let Some(img) = img else {
                continue;
            };
            let normal = space::xray_direction(wm.normal).normalize_or_zero();
            if normal == Vec3::ZERO {
                continue;
            }
            let style = wallmark_style(&wm.texture);
            let mat = wm_materials.add(dynamic_wallmark_material(
                img,
                style,
                now_s,
                WALLMARK_TTL_S,
                WALLMARK_FADE_S,
            ));
            bullets.roll_seed = bullets
                .roll_seed
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
            let roll = (bullets.roll_seed as f32 / u32::MAX as f32) * std::f32::consts::TAU;
            let pos = space::from_xray_position(wm.point) + normal * 0.005;
            let rot = Quat::from_rotation_arc(Vec3::Z, normal) * Quat::from_rotation_z(roll);
            let side = (wm.size * 2.0).clamp(0.04, 2.5);
            while bullets.wallmarks.len() >= MAX_WALLMARKS {
                if let Some((old, old_mat, _)) = bullets.wallmarks.pop_front() {
                    commands.entity(old).try_despawn();
                    wm_materials.remove(&old_mat);
                }
            }
            let ent = commands
                .spawn((
                    Mesh3d(quad.clone()),
                    MeshMaterial3d(mat.clone()),
                    Transform {
                        translation: pos,
                        rotation: rot,
                        scale: Vec3::new(side, side, 1.0),
                    },
                    NotShadowCaster,
                    DespawnOnExit(AppState::Playing),
                ))
                .id();
            bullets.wallmarks.push_back((ent, mat, WALLMARK_TTL_S));
        }
    }

    // 2. Update dynamic ribbon mesh for active bullet tracers.
    let segs = bullets.flights.tracers();
    if segs.is_empty() {
        if let Some(ent) = bullets.tracer_entity
            && let Ok(mut vis) = visibilities.get_mut(ent)
        {
            *vis = Visibility::Hidden;
        }
        return;
    }
    let cam_pos = cameras
        .iter()
        .next()
        .map_or(Vec3::ZERO, GlobalTransform::translation);
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(segs.len() * 4);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(segs.len() * 4);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(segs.len() * 4);
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity(segs.len() * 4);
    let mut indices: Vec<u32> = Vec::with_capacity(segs.len() * 6);
    for seg in segs {
        let head = space::from_xray_position(seg.head);
        let tail = space::from_xray_position(seg.tail);
        let axis = (head - tail).normalize_or_zero();
        if axis == Vec3::ZERO {
            continue;
        }
        let view_vec = (cam_pos - head).normalize_or_zero();
        let side = axis
            .cross(if view_vec == Vec3::ZERO {
                Vec3::Y
            } else {
                view_vec
            })
            .try_normalize()
            .unwrap_or(Vec3::X)
            * (seg.width * 0.5);
        let base = positions.len() as u32;
        positions.extend([
            (tail - side).to_array(),
            (tail + side).to_array(),
            (head + side).to_array(),
            (head - side).to_array(),
        ]);
        normals.extend([[0.0, 1.0, 0.0]; 4]);
        uvs.extend([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
        let hdr = [
            seg.color[0] * 3.0,
            seg.color[1] * 3.0,
            seg.color[2] * 3.0,
            1.0,
        ];
        let tail_col = [
            seg.color[0] * 0.4,
            seg.color[1] * 0.4,
            seg.color[2] * 0.4,
            0.0,
        ];
        colors.extend([tail_col, tail_col, hdr, hdr]);
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    if positions.is_empty() {
        return;
    }
    let mesh_handle = bullets
        .tracer_mesh
        .get_or_insert_with(|| {
            let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
            m.enable_raytracing = false;
            meshes.add(m)
        })
        .clone();
    if let Some(mut mesh) = meshes.get_mut(&mesh_handle) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        mesh.insert_indices(Indices::U32(indices));
    }
    let mat_handle = bullets
        .tracer_material
        .get_or_insert_with(|| {
            let tex = game_dir.and_then(|d| {
                load_fx_image(d, "fx\\fx_tracer_weapons", &mut images)
                    .or_else(|| load_fx_image(d, "fx\\fx_tracer", &mut images))
            });
            materials.add(StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: tex,
                unlit: true,
                alpha_mode: AlphaMode::Add,
                cull_mode: None,
                ..default()
            })
        })
        .clone();
    match bullets.tracer_entity {
        Some(ent) => {
            if let Ok(mut vis) = visibilities.get_mut(ent) {
                *vis = Visibility::Visible;
            }
        }
        None => {
            let ent = commands
                .spawn((
                    Mesh3d(mesh_handle),
                    MeshMaterial3d(mat_handle),
                    Transform::IDENTITY,
                    Visibility::Visible,
                    NotShadowCaster,
                    NoFrustumCulling,
                    DespawnOnExit(AppState::Playing),
                ))
                .id();
            bullets.tracer_entity = Some(ent);
        }
    }
}

/// Bullets flown through a small world of Avian's, without a window.
#[cfg(test)]
mod tests {
    use super::*;
    use avian3d::prelude::{Collider, LinearVelocity, PhysicsPlugins};
    use bevy::time::TimeUpdateStrategy;
    use noolith_data::game::weapon::Shot;
    use noolith_script::player::PlayerGame;
    use std::time::Duration;

    /// A world with a wall 20 m ahead along X-Ray's z (Bevy's -z) and a
    /// loose box of 10 kg 10 m ahead, a metre to the right.
    fn world() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, PhysicsPlugins::default()))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
                1.0 / 60.0,
            )))
            .insert_resource(avian3d::prelude::Gravity(Vec3::ZERO))
            .init_resource::<WeaponFrame>()
            .add_message::<PlaySound>()
            .add_message::<PlayParticles>()
            .add_message::<Hurt>()
            .add_message::<PropHit>()
            .init_resource::<Bullets>()
            .add_systems(
                Update,
                (fire, throw_missiles, detonate_missiles, fly).chain(),
            );
        let wall = app
            .world_mut()
            .spawn((
                RigidBody::Static,
                Collider::cuboid(10.0, 10.0, 1.0),
                Transform::from_xyz(0.0, 0.0, -20.5),
            ))
            .id();
        let crate_ = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::cuboid(1.0, 1.0, 1.0),
                avian3d::prelude::Mass(10.0),
                Transform::from_xyz(1.0, 1.5, -10.5),
            ))
            .id();
        let game = PlayerGame::open(
            &std::env::temp_dir()
                .join("noolith-bevy-no-such-game")
                .to_string_lossy(),
        );
        app.world_mut().insert_non_send(Game { player: game });
        app.finish();
        app.cleanup();
        // The colliders come into the physics.
        for _ in 0..3 {
            app.update();
        }
        (app, wall, crate_)
    }

    /// Fires a shot along z from a place, and runs the frames it flies in.
    fn shoot(app: &mut App, x: f32) {
        app.world_mut().resource_mut::<WeaponFrame>().0.shots = vec![Shot {
            origin: [x, 1.5, 0.0],
            direction: [0.0, 0.0, 1.0],
            speed: 550.0,
            power: 0.4,
            impulse: 100.0,
            max_distance: 200.0,
            ..Shot::default()
        }];
        app.update();
        app.world_mut()
            .resource_mut::<WeaponFrame>()
            .0
            .shots
            .clear();
        for _ in 0..10 {
            app.update();
        }
    }

    #[test]
    fn a_bullet_stops_at_a_wall() {
        let (mut app, _, crate_) = world();
        shoot(&mut app, 0.0);
        assert!(
            app.world().resource::<Bullets>().flights.is_empty(),
            "the wall stopped it"
        );
        let speed = app.world().get::<LinearVelocity>(crate_).expect("the box");
        assert!(speed.length() < 1e-4, "the box wasn't in its way");
    }

    #[test]
    fn a_bullet_pushes_what_the_physics_moves() {
        let (mut app, _, crate_) = world();
        shoot(&mut app, 1.0);
        let speed = app.world().get::<LinearVelocity>(crate_).expect("the box");
        // X-Ray's impulse of 100 is 2 kg m/s, less what the air took: a box
        // of 10 kg goes off at some 0.2 m/s, the way the bullet flew.
        assert!(
            (-0.25..=-0.05).contains(&speed.z) && speed.x.abs() < 0.05,
            "{speed:?}"
        );
    }

    /// The hits that reached people.
    #[derive(Resource, Default)]
    struct Taken(Vec<Hurt>);

    #[test]
    fn a_bullet_into_someone_goes_to_their_health() {
        let (mut app, _, _) = world();
        app.init_resource::<Taken>().add_systems(
            Update,
            (|mut hurts: MessageReader<Hurt>, mut taken: ResMut<Taken>| {
                taken.0.extend(hurts.read().cloned());
            })
            .after(fly),
        );
        // Someone 5 m ahead, a metre to the left.
        app.world_mut().spawn((
            RigidBody::Kinematic,
            Collider::capsule(0.3, 1.2),
            Transform::from_xyz(-1.0, 1.0, -5.0),
            Flesh {
                id: 42,
                material: noolith_game::health::HUMAN,
            },
        ));
        for _ in 0..3 {
            app.update();
        }
        shoot(&mut app, -1.0);
        let taken = &app.world().resource::<Taken>().0;
        assert_eq!(taken.len(), 1, "{taken:?}");
        assert_eq!(taken[0].id, 42);
        assert!(taken[0].hit.power > 0.0);
        assert!(taken[0].hit.bone.is_empty(), "no bones to be nearest");
    }

    #[test]
    fn an_npc_bullet_hits_the_player_unless_a_wall_stops_it() {
        let (mut app, _, _) = world();
        let mut rules = noolith_game::player::Player::facing(0.0, 0.0);
        rules.place(true);
        // Place player 8 m ahead along X-Ray +Z (Bevy -Z).
        app.world_mut()
            .spawn((Player::new(rules), Transform::from_xyz(0.0, 1.0, -8.0)));
        let before = app
            .world()
            .non_send::<Game>()
            .player
            .actor_for(None)
            .borrow()
            .condition
            .health;
        // Fire an NPC shot (not from player entity) along +Z from origin.
        let ballistics = *app.world().non_send::<Game>().player.ballistics();
        app.world_mut().resource_mut::<Bullets>().flights.fire(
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
            &ballistics,
            None,
        );
        for _ in 0..8 {
            app.update();
        }
        let after = app.world().non_send::<Game>().player.actor_status().health;
        assert!(
            after < before,
            "NPC bullet damaged player ({before} -> {after})"
        );
    }

    #[test]
    fn a_thrown_grenade_detonates_and_respects_wall_cover() {
        let (mut app, _, _) = world();
        app.init_resource::<Taken>().add_systems(
            Update,
            (|mut hurts: MessageReader<Hurt>, mut taken: ResMut<Taken>| {
                taken.0.extend(hurts.read().cloned());
            })
            .after(fly),
        );
        let mut rules = noolith_game::player::Player::facing(0.0, 0.0);
        rules.place(true);
        app.world_mut()
            .spawn((Player::new(rules), Transform::from_xyz(0.0, 1.0, 0.0)));
        // Unshielded target 3 m ahead of origin.
        app.world_mut().spawn((
            RigidBody::Kinematic,
            Collider::capsule(0.3, 1.2),
            Transform::from_xyz(-1.5, 1.0, -3.0),
            Flesh {
                id: 10,
                material: noolith_game::health::HUMAN,
            },
        ));
        // Thick wall at z = -4.5 shielding a second target at z = -6.0.
        app.world_mut().spawn((
            RigidBody::Static,
            Collider::cuboid(6.0, 6.0, 0.5),
            Transform::from_xyz(0.0, 1.0, -4.5),
        ));
        app.world_mut().spawn((
            RigidBody::Kinematic,
            Collider::capsule(0.3, 1.2),
            Transform::from_xyz(1.5, 1.0, -6.0),
            Flesh {
                id: 20,
                material: noolith_game::health::HUMAN,
            },
        ));
        for _ in 0..3 {
            app.update();
        }
        app.world_mut().resource_mut::<WeaponFrame>().0.thrown =
            vec![noolith_data::game::actor::ThrownItem {
                section: "grenade_f1".to_owned(),
                force: 10.0,
                params: GrenadeParams {
                    destroy_time_ms: 150,
                    blast: 3.5,
                    blast_radius: 10.0,
                    blast_impulse: 150.0,
                    frags: 0,
                    ..GrenadeParams::default()
                },
            }];
        app.update();
        app.world_mut()
            .resource_mut::<WeaponFrame>()
            .0
            .thrown
            .clear();
        for _ in 0..16 {
            app.update();
        }
        let taken = &app.world().resource::<Taken>().0;
        assert!(
            taken.iter().any(|h| h.id == 10 && h.hit.power > 0.0),
            "unshielded target damaged by blast: {taken:?}"
        );
        assert!(
            !taken.iter().any(|h| h.id == 20),
            "wall-shielded target spared by cover raycast: {taken:?}"
        );
    }
}
