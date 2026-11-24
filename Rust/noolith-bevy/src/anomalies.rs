//! The level's anomalies: each zone where the level's spawn has it, running
//! as X-Ray's do, and what it does to the player and to what else is in it.
//! The port of `UNoolithAnomalySubsystem` and `ANoolithZone`
//! (NoolithAnomalies.cpp, on the `unreal-last` branch).
//!
//! A zone itself is the core's (`noolith_data::game::anomaly::Zone`: X-Ray's
//! `CCustomZone` and its kinds): its states, what is in it and what it does.
//! This module tells each zone what is near it every frame and does what it
//! answers.
//!
//! What a zone feels (`Gather`): the player; the people and monsters, alive
//! (people.rs's models) or dead (their corpses); and the loose objects with a
//! skeleton's bodies (physics.rs's `Loose`: X-Ray's zones feel physics
//! shells), the items among them, artefacts as artefacts. Each is the zone's
//! by an id given as it is first felt; they are sorted into cells of the
//! level, so that a zone only looks at those near it.
//!
//! What it does (`Apply`): its hits go to the player's game, or to the
//! people's health (people.rs), pushing a body they hit; its pull draws the
//! player in and pushes bodies; a lift (the gravitational zones'
//! telekinesis) draws a body to a point and holds it there, then lets it go
//! or throws it; a no-gravity zone turns gravity off for a body in it (the
//! player keeps a tenth of it, as Unreal's); an ameba zone holds the player
//! back; the artefacts it throws out at its blowout come into the level as
//! items (items.rs). Its sounds play where they are (its idle hum going round
//! while it's on); a visual zone's model (burning fuzz, rusty hair) plays its
//! idle cycle and the cycles the zone asks for; and its idle and blowout
//! lights shine, the idle one in its light animation's colours (lanims.xr).
//! The lights are point lights under Bevy's own lighting, glowing balls
//! under Solari, as the level's lamps, and only round the camera: a level has
//! hundreds of zones, each lighting a few metres.
//!
//! Still to come: their particles (stage 8), which are most of what is seen
//! of them; the blowout's wind; and the camera's effector.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use avian3d::prelude::{ComputedMass, GravityScale, LinearVelocity, Position};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::solari::prelude::RaytracingMesh3d;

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
use noolith_data::vfs::Vfs;
use noolith_game::animation::Animator;
use noolith_game::physics::PhysicsLibrary;

use crate::bullets::ThrownBolt;
use crate::game::{Game, GameFrame};
use crate::items::{self, LyingItem, Throwing};
use crate::lamps;
use crate::level::{self, LevelPart, LevelZones, Rendering};
use crate::loading::LevelChoice;
use crate::materials::DrawSettings;
use crate::models::{self, AnimatedModel, Animates, ModelAssets, Placing, RuntimeModels};
use crate::particles::{PlayParticles, StopParticles};
use crate::people::{Flesh, Hurt, Standing};
use crate::physics::{Loose, RuntimeDrawing};
use crate::player::Player;
use crate::scripts::Scripts;
use crate::shell::Shell;
use crate::sound::PlaySound;
use crate::{AppState, space};

/// The player as the zones feel it (`CActor::Radius`, its mass).
const ACTOR_RADIUS: f32 = 0.9;
const ACTOR_MASS: f32 = 80.0;
/// The player's id among what the zones feel; the rest are given theirs from
/// the next.
const ACTOR: u32 = 1;
/// A person's or monster's mass to the zones (Unreal's `ZoneCreatureMass`).
const CREATURE_MASS: f32 = 70.0;
/// The most a zone's hit throws the player (m/s), as Unreal's.
const MOST_THROWN: f32 = 10.0;
/// The most a zone's push changes a body's speed (m/s), as Unreal's.
const MOST_PUSHED: f32 = 30.0;
/// How fast a lift draws a body to its point (m/s): a weak one, a strong one.
const LIFT_WEAK: f32 = 0.6;
const LIFT_STRONG: f32 = 3.0;
/// The share of gravity the player keeps in a no-gravity zone, as Unreal's.
const PLAYER_NO_GRAVITY: f32 = 0.1;
/// How far beyond its own radius and something's a zone feels it coming (m).
const NEAR: f32 = 1.0;
/// The most anything the zones feel reaches round its middle (m).
const LARGEST: f32 = 1.5;
/// The side of the cells of the level what the zones feel is sorted into (m).
const CELL: f32 = 16.0;
/// How far from the camera a zone's lights shine (m).
const LIGHTS_SHOWN: f32 = 80.0;

/// One of the level's anomalies.
struct Anomaly {
    zone: Zone,
    spawn_pos: [f32; 3],
    motion_name: String,
    torrid_motion: Option<Option<(ObjectMotion, f32)>>,
    /// Where it is: what its sounds belong to.
    entity: Entity,
    /// Its idle shown: 1 the idle's, 0 the disabled's, -1 nothing; `None`
    /// before the first.
    idle: Option<i32>,
    /// What its idle hum and idle particles belong to.
    idle_owner: Option<Entity>,
    idle_particles: Option<Entity>,
    idle_light: Option<ZoneLight>,
    blowout_light: Option<ZoneLight>,
    /// A visual zone's model, and its name and place so it can be read off
    /// the main thread and remade when the drawing settings change.
    model: Option<Entity>,
    visual: Option<(String, Transform)>,
    model_pending: bool,
}

/// A zone's light: a point light, or a glowing ball under Solari; where it
/// is, its size, and the ball's glow, as last set.
struct ZoneLight {
    entity: Entity,
    glow: Option<Handle<StandardMaterial>>,
    at: Vec3,
    size: f32,
    emissive: LinearRgba,
}

/// Something a zone feels this frame.
struct Felt {
    object: ZoneObject,
    /// Entity that effects attached to this object follow.
    entity: Entity,
    /// The bodies the physics moves it by (none for the player or a living
    /// one's model).
    bodies: Vec<Entity>,
    /// Its id among the people, if it is one.
    flesh: Option<u16>,
}

/// A body drawn to a point (`FLift`).
struct Lift {
    target: Vec3,
    speed: f32,
    /// When it lets go (the level's seconds).
    until: f32,
}

/// The level's anomalies.
#[derive(Resource, Default)]
struct Anomalies {
    zones: Vec<Anomaly>,
    frame: ZoneFrame,
    /// lanims.xr's light animations, read once.
    animations: Option<Option<LightAnimationLibrary>>,
    /// The ids the zones know things by, given as each is first felt.
    ids: HashMap<Entity, u32>,
    next_id: u32,
    /// What the zones feel this frame, its index by id, and the cells it's
    /// in (by X-Ray's x and z).
    felt: Vec<Felt>,
    by_id: HashMap<u32, usize>,
    cells: HashMap<(i32, i32), Vec<usize>>,
    /// What the zones did this frame to what isn't the player.
    done: Done,
    /// The bodies lifted, by id.
    lifted: HashMap<u32, Lift>,
    /// How many no-gravity zones each felt id is inside right now, so leaving
    /// one while overlapping another keeps gravity off.
    no_gravity: HashMap<u32, usize>,
    /// Persistent object particles `(zone_idx, felt_id, effect)` currently playing.
    object_particles: HashMap<(usize, u32, String), Entity>,
    /// The game's bone physics, read the first time an artefact is thrown.
    physics: Option<Option<Arc<PhysicsLibrary>>>,
    /// Source archive VFS opened on demand if a level `.anm` wasn't copied.
    source_vfs: Option<Option<Vfs>>,
    /// What the visual zones' models were last drawn with.
    drawn_with: Option<DrawSettings>,
}

/// What the zones did in a frame to what isn't the player.
#[derive(Default)]
struct Done {
    hits: Vec<ZoneHit>,
    pulls: Vec<ZonePull>,
    lifts: Vec<ZoneLift>,
    gravity: Vec<ZoneGravity>,
    artefacts: Vec<ZoneArtefact>,
    /// A visual zone's model and the cycle it's to play.
    animations: Vec<(Entity, String)>,
}

/// Anomaly post-process and blowout camera shake/wind rumble for the active frame.
#[derive(Resource, Default, Clone)]
pub struct AnomalyCameraFx {
    pub post_process: Option<PostProcessInfo>,
    pub shake_pitch: f32,
    pub shake_roll: f32,
}

#[derive(Default)]
struct ZonePpeState {
    effectors: PostProcessEffectors,
    cache: HashMap<String, Option<Rc<PostProcessAnimation>>>,
    active: HashSet<i32>,
    clock: f32,
    explode_shake: f32,
}

pub struct AnomaliesPlugin;

impl Plugin for AnomaliesPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().insert_non_send(ZonePpeState::default());
        app.init_resource::<Anomalies>()
            .init_resource::<AnomalyCameraFx>()
            .add_systems(
                Update,
                (set_up, gather, run, apply, throw_artefacts, animate)
                    .chain()
                    .after(GameFrame)
                    .before(Animates)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(
                OnExit(AppState::Playing),
                |mut commands: Commands,
                 mut anomalies: ResMut<Anomalies>,
                 mut cam_fx: ResMut<AnomalyCameraFx>,
                 mut ppe_state: NonSendMut<ZonePpeState>| {
                    commands.remove_resource::<LevelZones>();
                    *anomalies = Anomalies::default();
                    *cam_fx = AnomalyCameraFx::default();
                    *ppe_state = ZonePpeState::default();
                },
            );
    }
}

/// The level's zones (`AddLevelZones`, `ANoolithZone::Setup`), set up with
/// the game's configs once its game is open; and a visual zone's model in its
/// idle cycle, once it has been read off the main thread.
#[allow(clippy::too_many_arguments)]
fn set_up(
    mut commands: Commands,
    zones: Option<Res<LevelZones>>,
    game: Option<NonSend<Game>>,
    choice: Res<LevelChoice>,
    shell: Res<Shell>,
    rendering: Res<Rendering>,
    mut anomalies: ResMut<Anomalies>,
    mut library: ResMut<RuntimeModels>,
    mut assets: ModelAssets,
) {
    // The visual zones' models, as each is read on a worker thread (and again
    // when the drawing settings change).
    let settings = level::draw_settings(&shell, *rendering);
    if anomalies.drawn_with != Some(settings) {
        for anomaly in &mut anomalies.zones {
            if let Some(model) = anomaly.model.take() {
                commands.entity(model).try_despawn();
            }
            anomaly.model_pending = anomaly.visual.is_some();
        }
        anomalies.drawn_with = Some(settings);
    }
    for anomaly in &mut anomalies.zones {
        if !anomaly.model_pending {
            continue;
        }
        let Some((visual, place)) = anomaly
            .visual
            .as_ref()
            .filter(|(visual, _)| library.ask(&choice.game_dir, visual, "anomaly model"))
            .cloned()
        else {
            continue;
        };
        anomaly.model_pending = false;
        let Some(model) = library.get(&choice.game_dir, &visual, "anomaly model", &mut assets)
        else {
            continue;
        };
        let mut animator = Animator::new(model.scene.skeleton.clone(), model.scene.sets.clone());
        if !animator.play(anomaly.zone.startup_animation()) {
            animator.play_idle();
        }
        let placing = Placing {
            place,
            shadows: true,
            hold_root: true,
            hidden: &[],
        };
        let (model, _) = models::spawn_runtime(
            &mut commands,
            &model,
            animator,
            placing,
            &settings,
            &mut assets.materials,
        );
        commands
            .entity(model)
            .insert(DespawnOnExit(AppState::Playing));
        anomaly.model = Some(model);
    }
    let (Some(zones), Some(game)) = (zones, game) else {
        return;
    };
    commands.remove_resource::<LevelZones>();
    let ini = game.player.system_ini();
    for spawn in &zones.0 {
        let mut zone = Zone::default();
        if !zone.setup(
            ini,
            &spawn.section,
            spawn.kind,
            &spawn.state,
            &spawn.position,
            &spawn.angles,
        ) {
            debug!("Noolith: anomaly {} couldn't be set up", spawn.section);
            continue;
        }
        let entity = commands
            .spawn((
                Transform::from_translation(space::from_xray_position(zone.position())),
                Name::new(spawn.section.clone()),
                DespawnOnExit(AppState::Playing),
            ))
            .id();
        trace!(
            "Noolith: anomaly {} ({:?}) at {:?}",
            spawn.section,
            spawn.kind,
            zone.position()
        );
        // A visual zone's model: asked for now, read off the main thread.
        let visual = &spawn.state.visual;
        let visual =
            (!visual.is_empty()).then(|| (visual.clone(), space::instance(&spawn.transform)));
        anomalies.zones.push(Anomaly {
            zone,
            spawn_pos: spawn.position,
            motion_name: spawn.state.motion.clone(),
            torrid_motion: None,
            entity,
            idle: None,
            idle_owner: None,
            idle_particles: None,
            idle_light: None,
            blowout_light: None,
            model: None,
            model_pending: visual.is_some(),
            visual,
        });
    }
    info!("Noolith: {} anomalies", anomalies.zones.len());
}

/// The player as the zones feel it.
fn actor_object(player: &Player, place: &Transform) -> ZoneObject {
    let feet = place.translation - Vec3::Y * player.rules.half_height();
    let [x, y, z] = player.rules.velocity;
    ZoneObject {
        id: ACTOR,
        position: space::xray_position(feet),
        centre: space::xray_position(feet + Vec3::Y * ACTOR_RADIUS),
        radius: ACTOR_RADIUS,
        mass: ACTOR_MASS,
        speed: (x * x + y * y + z * z).sqrt(),
        creature: true,
        alive: !player.rules.dead,
        actor: true,
        // X-Ray's actor is a physics shell holder: a mincer feels it
        // (`CMincer::feel_touch_contact`). Unreal's front end said not.
        physics: true,
        ..ZoneObject::default()
    }
}

/// The cell of the level a place is in (X-Ray's space).
fn cell_of(at: [f32; 3]) -> (i32, i32) {
    ((at[0] / CELL).floor() as i32, (at[2] / CELL).floor() as i32)
}

type LooseFelt<'a> = (
    Entity,
    &'a Loose,
    Option<&'a Flesh>,
    Option<&'a LyingItem>,
    Option<&'a ThrownBolt>,
);

/// What the zones feel this frame (`Gather`): the player, the people and
/// monsters, and the loose objects with a skeleton.
fn gather(
    mut anomalies: ResMut<Anomalies>,
    players: Query<(Entity, &Player, &Transform)>,
    walkers: Query<(Entity, &Flesh, &Standing, &GlobalTransform), With<AnimatedModel>>,
    loose: Query<LooseFelt>,
    bodies: Query<(&Position, &LinearVelocity, &ComputedMass)>,
) {
    let anomalies = &mut *anomalies;
    if anomalies.zones.is_empty() {
        return;
    }
    anomalies.felt.clear();
    if let Ok((player_entity, player, place)) = players.single()
        && !player.rules.waiting
    {
        anomalies.felt.push(Felt {
            object: actor_object(player, place),
            entity: player_entity,
            bodies: Vec::new(),
            flesh: None,
        });
    }
    let ids = &mut anomalies.ids;
    let next_id = &mut anomalies.next_id;
    let mut id_of = |entity: Entity| {
        *ids.entry(entity).or_insert_with(|| {
            *next_id = (*next_id).max(ACTOR) + 1;
            *next_id
        })
    };
    for (entity, flesh, standing, at) in &walkers {
        let feet = at.translation();
        anomalies.felt.push(Felt {
            object: ZoneObject {
                id: id_of(entity),
                position: space::xray_position(feet),
                centre: space::xray_position(feet + standing.centre),
                radius: standing.radius,
                mass: CREATURE_MASS,
                creature: true,
                alive: standing.alive,
                physics: false,
                ..ZoneObject::default()
            },
            entity,
            bodies: Vec::new(),
            flesh: Some(flesh.id),
        });
    }
    for (entity, object, flesh, item, bolt) in &loose {
        let parts: Vec<_> = object
            .bodies
            .iter()
            .filter_map(|&body| bodies.get(body).ok())
            .collect();
        let Some((_, first_velocity, _)) = parts.first() else {
            continue;
        };
        let centre = parts.iter().map(|(at, _, _)| at.0).sum::<Vec3>() / parts.len() as f32;
        let reach = parts
            .iter()
            .map(|(at, _, _)| at.0.distance(centre))
            .fold(0.0f32, f32::max);
        let mass: f32 = parts.iter().map(|(_, _, mass)| mass.value()).sum();
        let follow_entity = object.bodies.first().copied().unwrap_or(entity);
        anomalies.felt.push(Felt {
            object: ZoneObject {
                id: id_of(entity),
                position: space::xray_position(centre),
                centre: space::xray_position(centre),
                radius: (reach + 0.15).clamp(0.05, LARGEST),
                mass: mass.max(0.1),
                speed: first_velocity.0.length(),
                creature: flesh.is_some(),
                alive: false,
                artefact: item.is_some_and(|item| item.artefact),
                bolt: bolt.is_some(),
                physics: true,
                ..ZoneObject::default()
            },
            entity: follow_entity,
            bodies: object.bodies.clone(),
            flesh: flesh.map(|flesh| flesh.id),
        });
    }
    anomalies.by_id.clear();
    anomalies.cells.clear();
    for (index, felt) in anomalies.felt.iter().enumerate() {
        anomalies.by_id.insert(felt.object.id, index);
        anomalies
            .cells
            .entry(cell_of(felt.object.centre))
            .or_default()
            .push(index);
    }
    // What has gone (despawned, or off the level) is forgotten.
    let by_id = &anomalies.by_id;
    anomalies.ids.retain(|_, id| by_id.contains_key(id));
}

/// The assets and lights `shine` updates for the anomalies.
#[derive(SystemParam)]
struct ZoneLights<'w, 's> {
    unit_ball: Option<Res<'w, lamps::UnitBall>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    point_lights: Query<'w, 's, &'static mut PointLight>,
}

/// Sound and particle writers used by `run`.
#[derive(SystemParam)]
struct ZoneEffectsOut<'w> {
    sounds: MessageWriter<'w, PlaySound>,
    play_particles: MessageWriter<'w, PlayParticles>,
    stop_particles: MessageWriter<'w, StopParticles>,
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

/// A frame of every zone (`Tick`, `Apply` for the player): what it does to
/// the player is done now, what it does to the rest is noted for `apply`.
#[allow(clippy::too_many_arguments)]
fn run(
    mut commands: Commands,
    time: Res<Time>,
    choice: Res<LevelChoice>,
    shell: Res<Shell>,
    rendering: Res<Rendering>,
    game: Option<NonSend<Game>>,
    scripts: Option<NonSend<Scripts>>,
    mut anomalies: ResMut<Anomalies>,
    mut cam_fx: ResMut<AnomalyCameraFx>,
    mut ppe_local: NonSendMut<ZonePpeState>,
    mut players: Query<&mut Player>,
    cameras: Query<&Transform, (With<Camera3d>, With<LevelPart>)>,
    mut zone_transforms: Query<&mut Transform, Without<Camera3d>>,
    mut effects_out: ZoneEffectsOut,
    mut lights: ZoneLights,
) {
    let dt = time.delta_secs();
    let Anomalies {
        zones,
        frame,
        animations,
        felt,
        by_id,
        cells,
        done,
        no_gravity,
        object_particles,
        source_vfs,
        ..
    } = &mut *anomalies;
    if zones.is_empty() || dt <= 0.0 {
        if zones.is_empty() {
            *cam_fx = AnomalyCameraFx::default();
            *ppe_local = ZonePpeState::default();
        }
        return;
    }
    ppe_local.clock += dt;
    ppe_local.explode_shake = (ppe_local.explode_shake - dt * 1.8).max(0.0);
    let mut max_wind = 0.0f32;
    let animations = animations.get_or_insert_with(|| {
        let bytes = std::fs::read(choice.game_dir.join("lanims.xr")).ok()?;
        let mut library = LightAnimationLibrary::default();
        library.load(&bytes).then_some(library)
    });
    let mut player = players.single_mut().ok();
    let camera = cameras.iter().next().map(|view| view.translation);
    let core = scripts.as_deref().map(|scripts| scripts.engine.core());
    let zone_syncs = core.map(|c| c.world_zone_syncs()).unwrap_or_default();
    let lamp_intensity = shell.settings.get("noolith.LampIntensity");
    let mut nearby: Vec<ZoneObject> = Vec::new();
    for (zone_idx, anomaly) in zones.iter_mut().enumerate() {
        let spawn_pos = anomaly.spawn_pos;
        if let Some(sync) = zone_syncs.iter().find(|s| {
            let dx = s.spawn_position[0] - spawn_pos[0];
            let dy = s.spawn_position[1] - spawn_pos[1];
            let dz = s.spawn_position[2] - spawn_pos[2];
            dx * dx + dy * dy + dz * dz <= 2.25
        }) {
            if anomaly.zone.settings().kind == ZoneKind::Campfire {
                if anomaly.zone.is_on() != sync.campfire_on {
                    if sync.campfire_on {
                        anomaly.zone.turn_on(frame);
                    } else {
                        anomaly.zone.turn_off(frame);
                    }
                    for effect in &frame.effects {
                        if !effect.particles.is_empty() {
                            effects_out.play_particles.write(PlayParticles::at(
                                &effect.particles,
                                Transform::from_translation(space::from_xray_position(
                                    effect.position,
                                )),
                            ));
                        }
                    }
                }
            } else {
                if anomaly.zone.enabled() != sync.anomaly_enabled {
                    anomaly.zone.set_enabled(sync.anomaly_enabled, frame);
                }
                if sync.anomaly_power > 0.0 && (sync.anomaly_power - 1.0).abs() > 1e-4 {
                    anomaly.zone.set_max_power(sync.anomaly_power);
                }
            }
        }
        if !anomaly.motion_name.is_empty() {
            let loaded = anomaly.torrid_motion.get_or_insert_with(|| {
                load_torrid_motion(&choice, source_vfs, &anomaly.motion_name).map(|m| (m, 0.0))
            });
            if let Some((motion, cur_t)) = loaded {
                let dur = motion.duration().max(0.05);
                *cur_t = (*cur_t + dt).rem_euclid(dur);
                let (pos, _) = motion.evaluate(*cur_t);
                anomaly.zone.set_position(pos);
                let bevy_pos = space::from_xray_position(pos);
                if let Ok(mut tf) = zone_transforms.get_mut(anomaly.entity) {
                    tf.translation = bevy_pos;
                }
                if let Some(pfx_ent) = anomaly.idle_particles
                    && let Ok(mut tf) = zone_transforms.get_mut(pfx_ent)
                {
                    tf.translation = bevy_pos;
                }
            }
        }
        let zone = &mut anomaly.zone;
        // What is near it, from the cells round it.
        let centre = zone.centre();
        let around = zone.radius() + LARGEST + NEAR;
        let (low, high) = (
            cell_of([centre[0] - around, 0.0, centre[2] - around]),
            cell_of([centre[0] + around, 0.0, centre[2] + around]),
        );
        nearby.clear();
        for x in low.0..=high.0 {
            for z in low.1..=high.1 {
                for &index in cells.get(&(x, z)).into_iter().flatten() {
                    let object = &felt[index].object;
                    let reach = zone.radius() + object.radius + NEAR;
                    let d = [0, 1, 2].map(|i| object.centre[i] - centre[i]);
                    if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= reach * reach {
                        nearby.push(*object);
                    }
                }
            }
        }
        zone.update(
            dt,
            &nearby,
            &camera.map_or([0.0; 3], space::xray_position),
            frame,
        );
        if !frame.entered.is_empty() || !frame.left.is_empty() || frame.state_changed {
            debug!(
                "Noolith: {}: entered {:?}, left {:?}, {:?}",
                zone.settings().section,
                frame.entered,
                frame.left,
                zone.state()
            );
        }

        // Its idle hum and idle particles, the idle's or the disabled's (`ShowIdle`).
        let settings = zone.settings();
        let want = if zone.enabled() {
            1
        } else if settings.kind == ZoneKind::Campfire {
            0
        } else {
            -1
        };
        if anomaly.idle != Some(want) {
            anomaly.idle = Some(want);
            if let Some(owner) = anomaly.idle_owner.take() {
                commands.entity(owner).despawn();
            }
            if let Some(prev_pfx) = anomaly.idle_particles.take() {
                effects_out.stop_particles.write(StopParticles {
                    entity: prev_pfx,
                    deferred: true,
                });
            }
            let sound = match want {
                1 => &settings.idle_sound,
                0 => &settings.disabled_sound,
                _ => "",
            };
            if !sound.is_empty() {
                let owner = commands.spawn(DespawnOnExit(AppState::Playing)).id();
                commands.entity(anomaly.entity).add_child(owner);
                anomaly.idle_owner = Some(owner);
                effects_out.sounds.write(PlaySound {
                    looped: true,
                    parent: Some(owner),
                    ..PlaySound::at(sound, space::xray_direction(zone.position()))
                });
            }
            let pfx = match want {
                1 => &settings.idle_particles,
                0 => &settings.disabled_particles,
                _ => "",
            };
            if !pfx.is_empty() {
                let place = Transform::from_translation(space::from_xray_position(zone.position()));
                let owner = commands
                    .spawn((place, DespawnOnExit(AppState::Playing)))
                    .id();
                anomaly.idle_particles = Some(owner);
                effects_out.play_particles.write(PlayParticles {
                    effect: pfx.to_owned(),
                    transform: place,
                    keep: false,
                    follow: None,
                    entity: Some(owner),
                    script_handle: None,
                });
            }
        }
        for effect in &frame.effects {
            if !effect.particles.is_empty() {
                let follow = (effect.object != 0)
                    .then(|| {
                        by_id
                            .get(&effect.object)
                            .and_then(|&idx| felt.get(idx))
                            .map(|f| f.entity)
                    })
                    .flatten();
                effects_out.play_particles.write(PlayParticles {
                    effect: effect.particles.clone(),
                    transform: Transform::from_translation(space::from_xray_position(
                        effect.position,
                    )),
                    keep: false,
                    follow,
                    entity: None,
                    script_handle: None,
                });
            }
            if !effect.sound.is_empty() {
                effects_out.sounds.write(PlaySound::at(
                    &effect.sound,
                    space::xray_direction(effect.position),
                ));
            }
        }
        for op in &frame.object_particles {
            let key = (zone_idx, op.id, op.particles.clone());
            if !op.start {
                if let Some(entity) = object_particles.remove(&key) {
                    effects_out.stop_particles.write(StopParticles {
                        entity,
                        deferred: true,
                    });
                }
                continue;
            }
            if op.particles.is_empty() || object_particles.contains_key(&key) {
                continue;
            }
            let Some(on) = by_id.get(&op.id).and_then(|&idx| felt.get(idx)) else {
                continue;
            };
            let place = Transform::from_translation(space::from_xray_position(on.object.centre));
            let owner = commands
                .spawn((place, DespawnOnExit(AppState::Playing)))
                .id();
            object_particles.insert(key, owner);
            effects_out.play_particles.write(PlayParticles {
                effect: op.particles.clone(),
                transform: place,
                keep: false,
                follow: Some(on.entity),
                entity: Some(owner),
                script_handle: None,
            });
        }
        for artefact in &frame.artefacts {
            if !artefact.particles.is_empty() {
                effects_out.play_particles.write(PlayParticles::at(
                    &artefact.particles,
                    Transform::from_translation(space::from_xray_position(artefact.position)),
                ));
            }
            if !artefact.sound.is_empty() {
                effects_out.sounds.write(PlaySound::at(
                    &artefact.sound,
                    space::xray_direction(artefact.position),
                ));
            }
        }
        if let Some(model) = anomaly.model.filter(|_| !frame.animation.is_empty()) {
            done.animations.push((model, frame.animation.clone()));
        }

        // What it does to the rest, for `apply`.
        let others = |id: &u32| *id != ACTOR;
        done.hits
            .extend(frame.hits.iter().filter(|hit| others(&hit.id)).cloned());
        done.pulls
            .extend(frame.pulls.iter().filter(|pull| others(&pull.id)));
        done.lifts.extend(frame.lifts.iter().copied());
        done.gravity
            .extend(frame.gravity.iter().filter(|gravity| others(&gravity.id)));
        done.artefacts.extend(frame.artefacts.iter().cloned());

        // What it does to the player.
        if let (Some(player), Some(game)) = (player.as_mut(), game.as_deref()) {
            for hit in frame.hits.iter().filter(|hit| hit.id == ACTOR) {
                if player.rules.dead {
                    continue;
                }
                let status = game.player.hit_actor(core, &hit.hit);
                debug!(
                    "Noolith: {} hits the player: {:.3} of {:?}, health {:.2}",
                    zone.settings().section,
                    hit.hit.power,
                    hit.hit.kind,
                    status.health
                );
                if hit.hit.impulse > 0.0 {
                    let thrown = (hit.hit.impulse / ACTOR_MASS).min(MOST_THROWN);
                    let velocity = &mut player.rules.velocity;
                    for (v, d) in velocity.iter_mut().zip(hit.hit.direction) {
                        *v += d * thrown;
                    }
                }
            }
            // Pulled in: a velocity added to its own this frame
            // (`CPHMovementControl::AddControlVel`).
            for pull in frame.pulls.iter().filter(|pull| pull.id == ACTOR) {
                let velocity = &mut player.rules.velocity;
                for (v, d) in velocity.iter_mut().zip(pull.direction) {
                    *v += d * pull.velocity * dt;
                }
            }
            // A no-gravity zone: floating, slowly down.
            for gravity in frame.gravity.iter().filter(|gravity| gravity.id == ACTOR) {
                let inside = update_no_gravity(no_gravity, ACTOR, gravity.on);
                player.rules.gravity_scale = if inside { PLAYER_NO_GRAVITY } else { 1.0 };
            }
            // An ameba zone: no faster than it lets.
            for limit in frame.speed_limits.iter().filter(|limit| limit.id == ACTOR) {
                let velocity = &mut player.rules.velocity;
                let speed = velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
                if speed > limit.speed && speed > 0.0 {
                    let scale = limit.speed / speed;
                    velocity.iter_mut().for_each(|v| *v *= scale);
                }
            }
        }

        // Zone post-process effector (`CZoneEffector`) and blowout wind/shake.
        let cam_xray = camera.map(space::xray_position);
        let ppe_file = &zone.settings().postprocess_file;
        let ppe_id = 20_000 + zone_idx as i32;
        if !ppe_file.is_empty() {
            let factor = cam_xray.map_or(0.0, |c| zone.effector_factor(&c, 0.0));
            if factor > 0.0 {
                if !ppe_local.active.contains(&ppe_id) {
                    let anim = ppe_local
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
                        ppe_local.effectors.add(ppe_id, anim, true);
                        ppe_local.active.insert(ppe_id);
                    }
                }
                ppe_local.effectors.set_current_factor(ppe_id, factor);
            } else if ppe_local.active.remove(&ppe_id) {
                ppe_local.effectors.stop(ppe_id, 2.0);
            }
        }
        let wind_reach = (4.0 * zone.radius()).max(2.0);
        if let Some(c_pos) = cam_xray {
            let dx = c_pos[0] - centre[0];
            let dy = c_pos[1] - centre[1];
            let dz = c_pos[2] - centre[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist < wind_reach {
                let falloff = (1.0 - dist / wind_reach).clamp(0.0, 1.0);
                if frame.blowout_light_started {
                    ppe_local.explode_shake =
                        ppe_local.explode_shake.max(falloff * falloff * 0.035);
                }
                if frame.wind > 0.0 {
                    let w = frame.wind * zone.settings().wind_power * falloff;
                    max_wind = max_wind.max(w);
                    if let Some(p) = player.as_mut()
                        && !p.rules.dead
                        && dist > 0.1
                    {
                        let push = w * 1.5 * dt / dist;
                        p.rules.velocity[0] += dx * push;
                        p.rules.velocity[2] += dz * push;
                    }
                }
            }
        }
        if frame.wind > 0.0 {
            let w_power = frame.wind * zone.settings().wind_power;
            for obj in &nearby {
                if obj.id == ACTOR {
                    continue;
                }
                let rx = obj.centre[0] - centre[0];
                let rz = obj.centre[2] - centre[2];
                let rlen = (rx * rx + rz * rz).sqrt();
                if rlen > 0.05 && rlen < wind_reach {
                    let falloff = (1.0 - rlen / wind_reach).clamp(0.0, 1.0);
                    done.pulls.push(ZonePull {
                        id: obj.id,
                        direction: [rx / rlen, 0.15, rz / rlen],
                        velocity: 0.0,
                        impulse: w_power * falloff * 18.0 * dt,
                    });
                }
            }
        }

        // Its lights (`UpdateLights`), round the camera.
        let base = zone.position();
        let shown = camera
            .is_some_and(|camera| camera.distance(space::xray_direction(base)) < LIGHTS_SHOWN);
        let blowout = zone
            .blowout_light()
            .filter(|_| shown)
            .map(|(colour, range)| {
                let height = zone.settings().light_height;
                ([base[0], base[1] + height, base[2]], colour, range)
            });
        let idle = zone.idle_light().filter(|_| shown).map(|(range, height)| {
            let rgba = animations
                .as_ref()
                .and_then(|library| library.find(&zone.settings().idle_light_animation))
                .map_or([1.0; 4], |animation| animation.color(zone.time()));
            let fade = if zone.settings().kind == ZoneKind::Campfire {
                zone.campfire_fade()
            } else {
                1.0
            };
            (
                [base[0], base[1] + height, base[2]],
                [rgba[0] * fade, rgba[1] * fade, rgba[2] * fade],
                range,
            )
        });
        for (light, wanted) in [
            (&mut anomaly.blowout_light, blowout),
            (&mut anomaly.idle_light, idle),
        ] {
            shine(
                &mut commands,
                light,
                wanted,
                rendering.raster,
                lamp_intensity,
                &mut lights,
            );
        }
    }
    let clock = ppe_local.clock;
    let ppe_info = ppe_local.effectors.update(clock, dt).clone();
    cam_fx.post_process = (!ppe_info.is_identity(1e-4)).then_some(ppe_info);
    let shake_amp = ppe_local.explode_shake + max_wind * 0.004;
    if shake_amp > 1e-5 {
        let t = ppe_local.clock;
        cam_fx.shake_pitch = (t * 31.0).sin() * shake_amp;
        cam_fx.shake_roll = (t * 23.0).cos() * shake_amp * 0.8;
    } else {
        cam_fx.shake_pitch = 0.0;
        cam_fx.shake_roll = 0.0;
    }
}

/// A push of a body's (`PushBody`): an impulse (kg m/s) as a change of
/// speed, at most `MOST_PUSHED`, the same for all of a skeleton's bodies.
fn push(
    velocities: &mut Query<&mut LinearVelocity>,
    felt: &Felt,
    direction: [f32; 3],
    impulse: f32,
) {
    if impulse <= 0.0 {
        return;
    }
    let change = space::xray_direction(direction).normalize_or_zero()
        * (impulse / felt.object.mass.max(0.1)).min(MOST_PUSHED);
    for &body in &felt.bodies {
        if let Ok(mut velocity) = velocities.get_mut(body) {
            velocity.0 += change;
        }
    }
}

/// What the zones did to what isn't the player (`Apply`, `UpdateLifts`): the
/// hits go to the people's health and push what they hit, the pulls push,
/// the lifts take bodies up and let them go, the no-gravity zones turn
/// gravity off for what is in them.
fn apply(
    mut commands: Commands,
    time: Res<Time>,
    mut anomalies: ResMut<Anomalies>,
    mut velocities: Query<&mut LinearVelocity>,
    positions: Query<&Position>,
    mut hurts: MessageWriter<Hurt>,
) {
    let Anomalies {
        felt,
        by_id,
        done,
        lifted,
        no_gravity,
        ..
    } = &mut *anomalies;
    let now = time.elapsed_secs();
    let felt_by = |id: u32| by_id.get(&id).and_then(|&index| felt.get(index));
    for hit in done.hits.drain(..) {
        let Some(felt) = felt_by(hit.id) else {
            continue;
        };
        push(&mut velocities, felt, hit.hit.direction, hit.hit.impulse);
        if let Some(id) = felt.flesh {
            hurts.write(Hurt { id, hit: hit.hit });
        }
    }
    for pull in done.pulls.drain(..) {
        if let Some(felt) = felt_by(pull.id) {
            push(&mut velocities, felt, pull.direction, pull.impulse);
        }
    }
    for lift in done.lifts.drain(..) {
        debug!(
            "Noolith: {:?} {} (at {:?})",
            lift.kind,
            lift.id,
            felt_by(lift.id).map(|felt| felt.object.centre)
        );
        if lift.kind == ZoneLiftKind::Raise {
            lifted.insert(
                lift.id,
                Lift {
                    target: space::xray_direction(lift.target),
                    speed: if lift.strength < 1.0 {
                        LIFT_WEAK
                    } else {
                        LIFT_STRONG
                    },
                    until: now + lift.time as f32 / 1000.0,
                },
            );
            continue;
        }
        lifted.remove(&lift.id);
        if lift.kind == ZoneLiftKind::Throw
            && let Some(felt) = felt_by(lift.id)
        {
            push(&mut velocities, felt, lift.direction, lift.impulse);
        }
    }
    for gravity in done.gravity.drain(..) {
        let inside = update_no_gravity(no_gravity, gravity.id, gravity.on);
        let Some(felt) = felt_by(gravity.id) else {
            continue;
        };
        for &body in &felt.bodies {
            commands
                .entity(body)
                .try_insert(GravityScale(if inside { 0.0 } else { 1.0 }));
        }
    }
    // Telekinesis: drawn toward the point, floating there.
    lifted.retain(|&id, lift| {
        let Some(felt) = felt_by(id).filter(|felt| !felt.bodies.is_empty()) else {
            return false;
        };
        if now > lift.until {
            return false;
        }
        let places: Vec<Vec3> = felt
            .bodies
            .iter()
            .filter_map(|&body| positions.get(body).ok().map(|at| at.0))
            .collect();
        if places.is_empty() {
            return false;
        }
        let centre = places.iter().sum::<Vec3>() / places.len() as f32;
        let velocity = (lift.target - centre).clamp_length_max(lift.speed);
        for &body in &felt.bodies {
            if let Ok(mut moving) = velocities.get_mut(body) {
                moving.0 = velocity;
            }
        }
        true
    });
}

/// The artefacts the zones threw out at their blowouts come into the level
/// as items (`ThrowOut`).
#[allow(clippy::too_many_arguments)]
fn throw_artefacts(
    mut commands: Commands,
    game: Option<NonSend<Game>>,
    choice: Res<LevelChoice>,
    shell: Res<Shell>,
    rendering: Res<Rendering>,
    mut anomalies: ResMut<Anomalies>,
    mut library: ResMut<RuntimeModels>,
    mut assets: ModelAssets,
) {
    let anomalies = &mut *anomalies;
    if anomalies.done.artefacts.is_empty() {
        return;
    }
    let artefacts = std::mem::take(&mut anomalies.done.artefacts);
    let Some(game) = game else { return };
    let physics = anomalies
        .physics
        .get_or_insert_with(|| PhysicsLibrary::read(&choice.game_dir).map(Arc::new));
    let settings = level::draw_settings(&shell, *rendering);
    let mut throwing = Throwing {
        game_dir: &choice.game_dir,
        library: &mut library,
        physics: physics.as_deref(),
        drawing: RuntimeDrawing {
            settings: &settings,
            shell: &shell,
            assets: &mut assets,
        },
    };
    for artefact in artefacts {
        let push = space::xray_direction(artefact.direction) * artefact.impulse;
        items::throw_out(
            &mut commands,
            &game,
            &artefact.section,
            space::xray_direction(artefact.position),
            push,
            &mut throwing,
        );
    }
}

/// Tracks how many no-gravity zones `id` is inside (`on` means normal gravity
/// restored on exit, `!on` means no-gravity entered). Returns whether `id` is
/// still inside at least one no-gravity zone.
fn update_no_gravity(counts: &mut HashMap<u32, usize>, id: u32, normal_gravity: bool) -> bool {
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

/// The visual zones' models play the cycles their zones ask for
/// (`PlayAnimation`).
fn animate(mut anomalies: ResMut<Anomalies>, mut models: Query<&mut AnimatedModel>) {
    for (model, cycle) in anomalies.done.animations.drain(..) {
        if let Ok(mut model) = models.get_mut(model) {
            model.animator.play(&cycle);
        }
    }
}

/// A zone's light this frame: where (X-Ray's space), its colour and range
/// (m), or off (`SetZoneLight`): as bright as a level lamp of that colour.
fn shine(
    commands: &mut Commands,
    light: &mut Option<ZoneLight>,
    wanted: Option<([f32; 3], [f32; 3], f32)>,
    raster: bool,
    lamp_intensity: f32,
    lights: &mut ZoneLights,
) {
    let Some((at, colour, range)) = wanted.filter(|(_, colour, range)| {
        *range > 0.0 && colour.iter().fold(0.0f32, |a, &b| a.max(b)) > 1e-4
    }) else {
        if let Some(off) = light.take() {
            commands.entity(off.entity).try_despawn();
        }
        return;
    };
    if let Some(on) = light
        && on.glow.is_none() != raster
    {
        commands.entity(on.entity).try_despawn();
        *light = None;
    }
    let brightest = colour.iter().fold(0.0f32, |a, &b| a.max(b));
    let hue = Color::linear_rgb(
        colour[0] / brightest,
        colour[1] / brightest,
        colour[2] / brightest,
    );
    let lumens = lamps::lumens_of(brightest * lamp_intensity, range);
    let at = space::from_xray_position(at);
    let size = (range * 0.02).clamp(0.05, 0.5);
    let area = 4.0 * 3f32.sqrt() * size * size;
    let emissive = (hue.to_linear() * (lumens / (std::f32::consts::PI * area))).with_alpha(1.0);
    match light {
        Some(on) => {
            // Only what changed: a moved ball or a new glow is traced again.
            if on.at != at || (!raster && on.size != size) {
                on.at = at;
                on.size = size;
                let transform = if raster {
                    Transform::from_translation(at)
                } else {
                    Transform::from_translation(at).with_scale(Vec3::splat(size))
                };
                commands.entity(on.entity).insert(transform);
            }
            match &on.glow {
                Some(glow) => {
                    let change = (on.emissive.to_vec3() - emissive.to_vec3())
                        .abs()
                        .max_element();
                    if change > on.emissive.to_vec3().max_element() * 0.01
                        && let Some(mut material) = lights.materials.get_mut(glow)
                    {
                        material.emissive = emissive;
                        on.emissive = emissive;
                    }
                }
                None => {
                    if let Ok(mut point) = lights.point_lights.get_mut(on.entity) {
                        point.color = hue;
                        point.intensity = lumens;
                        point.range = range;
                    }
                }
            }
        }
        None if raster => {
            let entity = commands
                .spawn((
                    PointLight {
                        color: hue,
                        intensity: lumens,
                        range,
                        radius: 0.0,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_translation(at),
                    DespawnOnExit(AppState::Playing),
                ))
                .id();
            *light = Some(ZoneLight {
                entity,
                glow: None,
                at,
                size,
                emissive,
            });
        }
        None => {
            // Solari has no point lights: a glowing ball, traced and not
            // drawn, as the level's lamps.
            let glow = lights.materials.add(StandardMaterial {
                base_color: Color::BLACK,
                emissive,
                perceptual_roughness: 1.0,
                reflectance: 0.0,
                ..default()
            });
            let ball = lights.unit_ball.as_ref().map_or_else(
                || lights.meshes.add(lamps::octahedron(1.0)),
                |b| b.0.clone(),
            );
            let entity = commands
                .spawn((
                    RaytracingMesh3d(ball),
                    MeshMaterial3d(glow.clone()),
                    Transform::from_translation(at).with_scale(Vec3::splat(size)),
                    DespawnOnExit(AppState::Playing),
                ))
                .id();
            *light = Some(ZoneLight {
                entity,
                glow: Some(glow),
                at,
                size,
                emissive,
            });
        }
    }
}

/// What the zones did, done to bodies in a small world without a window.
#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::game::combat::Hit;

    #[test]
    fn overlapping_no_gravity_zones_keep_gravity_off_until_the_last_is_left() {
        let mut counts = HashMap::new();
        assert!(update_no_gravity(&mut counts, ACTOR, false));
        assert!(update_no_gravity(&mut counts, ACTOR, false));
        assert!(update_no_gravity(&mut counts, ACTOR, true));
        assert!(!update_no_gravity(&mut counts, ACTOR, true));
        assert!(!update_no_gravity(&mut counts, ACTOR, true));
    }

    /// A world with one body the zones feel (id 5, 10 kg), as someone's
    /// corpse (id 42 among the people).
    fn world() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<Hurt>()
            .init_resource::<Anomalies>()
            .add_systems(Update, apply);
        let body = app
            .world_mut()
            .spawn((Position(Vec3::ZERO), LinearVelocity::ZERO))
            .id();
        let mut anomalies = app.world_mut().resource_mut::<Anomalies>();
        anomalies.felt.push(Felt {
            object: ZoneObject {
                id: 5,
                mass: 10.0,
                ..ZoneObject::default()
            },
            entity: body,
            bodies: vec![body],
            flesh: Some(42),
        });
        anomalies.by_id.insert(5, 0);
        (app, body)
    }

    fn velocity(app: &App, body: Entity) -> Vec3 {
        app.world().get::<LinearVelocity>(body).expect("a body").0
    }

    #[test]
    fn a_lift_draws_a_body_up_and_lets_it_go() {
        let (mut app, body) = world();
        app.world_mut()
            .resource_mut::<Anomalies>()
            .done
            .lifts
            .push(ZoneLift {
                kind: ZoneLiftKind::Raise,
                id: 5,
                target: [0.0, 10.0, 0.0],
                strength: 2.0,
                time: 60_000,
                ..ZoneLift::default()
            });
        app.update();
        // Toward the point, no faster than a strong lift draws.
        assert!((velocity(&app, body) - Vec3::Y * LIFT_STRONG).length() < 1e-5);
        app.world_mut()
            .resource_mut::<Anomalies>()
            .done
            .lifts
            .push(ZoneLift {
                kind: ZoneLiftKind::Throw,
                id: 5,
                direction: [1.0, 0.0, 0.0],
                impulse: 20.0,
                ..ZoneLift::default()
            });
        app.update();
        // Thrown: 20 kg m/s on 10 kg is 2 m/s more, along X-Ray's x.
        let thrown = velocity(&app, body);
        assert!((thrown - (Vec3::Y * LIFT_STRONG + Vec3::X * 2.0)).length() < 1e-4);
        assert!(app.world().resource::<Anomalies>().lifted.is_empty());
    }

    #[test]
    fn a_hit_pushes_the_body_and_hurts_whose_it_is() {
        let (mut app, body) = world();
        app.world_mut()
            .resource_mut::<Anomalies>()
            .done
            .hits
            .push(ZoneHit {
                id: 5,
                hit: Hit {
                    power: 0.5,
                    impulse: 1000.0,
                    direction: [0.0, 0.0, 1.0],
                    ..Hit::default()
                },
            });
        app.update();
        // As hard as a push goes, along X-Ray's z (Bevy's -z).
        assert!((velocity(&app, body) - Vec3::NEG_Z * MOST_PUSHED).length() < 1e-4);
        let hurts = app.world().resource::<Messages<Hurt>>();
        let hurt: Vec<&Hurt> = hurts.iter_current_update_messages().collect();
        assert_eq!(hurt.len(), 1);
        assert_eq!(hurt[0].id, 42);
    }
}
