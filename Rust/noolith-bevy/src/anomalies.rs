//! The level's anomalies: each zone where the level's spawn has it, running
//! as X-Ray's do, and what it does to the player. The port of
//! `UNoolithAnomalySubsystem` and `ANoolithZone` (NoolithAnomalies.cpp, on
//! the `unreal-last` branch).
//!
//! A zone itself is the core's (`noolith_data::game::anomaly::Zone`: X-Ray's
//! `CCustomZone` and its kinds): its states, what is in it and what it does.
//! This module tells each zone what is near it every frame and does what it
//! answers: its hits go to the player's game, its pull draws the player in,
//! an ameba zone holds the player back, its sounds play where they are (its
//! idle hum going round while it's on), and its idle and blowout lights
//! shine, the idle one in its light animation's colours (lanims.xr). The
//! lights are point lights under Bevy's own lighting, glowing balls under
//! Solari, as the level's lamps.
//!
//! Still to come: their particles (stage 8), which are most of what is seen
//! of them; the loose objects, people and monsters in them; the lifts and
//! the no-gravity zones; the artefacts they throw out; the visual zones'
//! models; the blowout's wind; and the camera's effector.

use bevy::prelude::*;
use bevy::solari::prelude::RaytracingMesh3d;

use noolith_data::game::anomaly::{Zone, ZoneFrame, ZoneKind, ZoneObject};
use noolith_data::light_animations::LightAnimationLibrary;

use crate::game::{Game, GameFrame};
use crate::lamps;
use crate::level::{LevelPart, LevelZones, Rendering};
use crate::loading::LevelChoice;
use crate::player::Player;
use crate::scripts::Scripts;
use crate::shell::Shell;
use crate::sound::PlaySound;
use crate::{AppState, space};

/// The player as the zones feel it (`CActor::Radius`, its mass).
const ACTOR_RADIUS: f32 = 0.9;
const ACTOR_MASS: f32 = 80.0;
/// The player's id among what the zones feel.
const ACTOR: u32 = 1;
/// The most a zone's hit throws the player (m/s), as Unreal's.
const MOST_THROWN: f32 = 10.0;
/// How far beyond its own radius and the player's a zone feels the player
/// coming (m).
const NEAR: f32 = 1.0;

/// One of the level's anomalies.
struct Anomaly {
    zone: Zone,
    /// Where it is: what its sounds belong to.
    entity: Entity,
    /// Its idle shown: 1 the idle's, 0 the disabled's, -1 nothing; `None`
    /// before the first.
    idle: Option<i32>,
    /// What its idle hum belongs to.
    idle_owner: Option<Entity>,
    idle_light: Option<ZoneLight>,
    blowout_light: Option<ZoneLight>,
}

/// A zone's light: a point light, or a glowing ball under Solari.
struct ZoneLight {
    entity: Entity,
    glow: Option<Handle<StandardMaterial>>,
}

/// The level's anomalies.
#[derive(Resource, Default)]
struct Anomalies {
    zones: Vec<Anomaly>,
    frame: ZoneFrame,
    /// lanims.xr's light animations, read once.
    animations: Option<Option<LightAnimationLibrary>>,
}

pub struct AnomaliesPlugin;

impl Plugin for AnomaliesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Anomalies>()
            .add_systems(
                Update,
                (set_up, run)
                    .chain()
                    .after(GameFrame)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(
                OnExit(AppState::Playing),
                |mut commands: Commands, mut anomalies: ResMut<Anomalies>| {
                    commands.remove_resource::<LevelZones>();
                    *anomalies = Anomalies::default();
                },
            );
    }
}

/// The level's zones (`AddLevelZones`), set up with the game's configs once
/// its game is open.
fn set_up(
    mut commands: Commands,
    zones: Option<Res<LevelZones>>,
    game: Option<NonSend<Game>>,
    mut anomalies: ResMut<Anomalies>,
) {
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
                Transform::from_translation(space::xray_direction(zone.position())),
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
        anomalies.zones.push(Anomaly {
            zone,
            entity,
            idle: None,
            idle_owner: None,
            idle_light: None,
            blowout_light: None,
        });
    }
    info!("Noolith: {} anomalies", anomalies.zones.len());
}

/// The player as the zones feel it (`Gather`).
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

/// A frame of every zone (`Tick`, `Apply`).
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
    mut players: Query<(&mut Player, &Transform)>,
    cameras: Query<&Transform, (With<Camera3d>, With<LevelPart>)>,
    mut sounds: MessageWriter<PlaySound>,
    mut lights: (
        ResMut<Assets<Mesh>>,
        ResMut<Assets<StandardMaterial>>,
        Query<&mut PointLight>,
    ),
) {
    let dt = time.delta_secs();
    let anomalies = &mut *anomalies;
    if anomalies.zones.is_empty() || dt <= 0.0 {
        return;
    }
    let animations = anomalies.animations.get_or_insert_with(|| {
        let bytes = std::fs::read(choice.game_dir.join("lanims.xr")).ok()?;
        let mut library = LightAnimationLibrary::default();
        library.load(&bytes).then_some(library)
    });
    let mut player = players.single_mut().ok();
    let actor = player
        .as_ref()
        .filter(|(player, _)| !player.rules.waiting)
        .map(|(player, place)| actor_object(player, place));
    let camera = cameras
        .iter()
        .next()
        .map_or([0.0; 3], |view| space::xray_position(view.translation));
    let core = scripts.as_deref().map(|scripts| scripts.engine.core());
    let lamp_intensity = shell.settings.get("noolith.LampIntensity");
    let frame = &mut anomalies.frame;
    for anomaly in &mut anomalies.zones {
        let zone = &mut anomaly.zone;
        let centre = zone.centre();
        let nearby: Vec<ZoneObject> = actor
            .iter()
            .filter(|object| {
                let reach = zone.radius() + object.radius + NEAR;
                let d = [0, 1, 2].map(|i| object.centre[i] - centre[i]);
                d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= reach * reach
            })
            .cloned()
            .collect();
        zone.update(dt, &nearby, &camera, frame);
        if !frame.entered.is_empty() || !frame.left.is_empty() || frame.state_changed {
            debug!(
                "Noolith: {}: entered {:?}, left {:?}, {:?}",
                zone.settings().section,
                frame.entered,
                frame.left,
                zone.state()
            );
        }

        // Its idle hum, the idle's or the disabled's (`ShowIdle`).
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
            let sound = match want {
                1 => &settings.idle_sound,
                0 => &settings.disabled_sound,
                _ => "",
            };
            if !sound.is_empty() {
                let owner = commands.spawn(DespawnOnExit(AppState::Playing)).id();
                commands.entity(anomaly.entity).add_child(owner);
                anomaly.idle_owner = Some(owner);
                sounds.write(PlaySound {
                    looped: true,
                    parent: Some(owner),
                    ..PlaySound::at(sound, space::xray_direction(zone.position()))
                });
            }
        }
        for effect in &frame.effects {
            if !effect.sound.is_empty() {
                sounds.write(PlaySound::at(
                    &effect.sound,
                    space::xray_direction(effect.position),
                ));
            }
        }
        for artefact in &frame.artefacts {
            if !artefact.sound.is_empty() {
                sounds.write(PlaySound::at(
                    &artefact.sound,
                    space::xray_direction(artefact.position),
                ));
            }
        }

        // What it does to the player.
        if let (Some((player, _)), Some(game)) = (player.as_mut(), game.as_deref()) {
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

        // Its lights (`UpdateLights`).
        let base = zone.position();
        let blowout = zone.blowout_light().map(|(colour, range)| {
            let height = zone.settings().light_height;
            ([base[0], base[1] + height, base[2]], colour, range)
        });
        let idle = zone.idle_light().map(|(range, height)| {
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
}

/// A zone's light this frame: where (X-Ray's space), its colour and range
/// (m), or off (`SetZoneLight`): as bright as a level lamp of that colour.
fn shine(
    commands: &mut Commands,
    light: &mut Option<ZoneLight>,
    wanted: Option<([f32; 3], [f32; 3], f32)>,
    raster: bool,
    lamp_intensity: f32,
    (meshes, materials, point_lights): &mut (
        ResMut<Assets<Mesh>>,
        ResMut<Assets<StandardMaterial>>,
        Query<&mut PointLight>,
    ),
) {
    let Some((at, colour, range)) = wanted.filter(|(_, colour, range)| {
        *range > 0.0 && colour.iter().fold(0.0f32, |a, &b| a.max(b)) > 1e-4
    }) else {
        if let Some(off) = light.take() {
            commands.entity(off.entity).try_despawn();
        }
        return;
    };
    let brightest = colour.iter().fold(0.0f32, |a, &b| a.max(b));
    let hue = Color::linear_rgb(
        colour[0] / brightest,
        colour[1] / brightest,
        colour[2] / brightest,
    );
    let lumens = lamps::lumens_of(brightest * lamp_intensity, range);
    let place = Transform::from_translation(space::xray_direction(at));
    let size = (range * 0.02).clamp(0.05, 0.5);
    let area = 4.0 * 3f32.sqrt() * size * size;
    let emissive = (hue.to_linear() * (lumens / (std::f32::consts::PI * area))).with_alpha(1.0);
    match light {
        Some(on) => {
            commands.entity(on.entity).insert(place);
            match &on.glow {
                Some(glow) => {
                    if let Some(mut material) = materials.get_mut(glow) {
                        material.emissive = emissive;
                    }
                }
                None => {
                    if let Ok(mut point) = point_lights.get_mut(on.entity) {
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
                    place,
                    DespawnOnExit(AppState::Playing),
                ))
                .id();
            *light = Some(ZoneLight { entity, glow: None });
        }
        None => {
            // Solari has no point lights: a glowing ball, traced and not
            // drawn, as the level's lamps.
            let glow = materials.add(StandardMaterial {
                base_color: Color::BLACK,
                emissive,
                ..default()
            });
            let entity = commands
                .spawn((
                    RaytracingMesh3d(meshes.add(lamps::octahedron(size))),
                    MeshMaterial3d(glow.clone()),
                    place,
                    DespawnOnExit(AppState::Playing),
                ))
                .id();
            *light = Some(ZoneLight {
                entity,
                glow: Some(glow),
            });
        }
    }
}
