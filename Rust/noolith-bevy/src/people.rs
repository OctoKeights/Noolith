//! The game's people and monsters on the level, from its A-Life simulation:
//! each that comes online round the player is its model where the
//! simulation has it, walking, running or standing as it goes, and gone
//! again when it goes offline. The A-Life part of `UNoolithScriptSubsystem`
//! (NoolithScripting.cpp, on the `unreal-last` branch): `Tick`'s switches
//! and poses, and `ApplyALifeSwitch`.
//!
//! Who is online, where they walk and how fast is the simulation's
//! (`noolith_script::alife`, run by scripts.rs). This module makes the
//! models: a few a frame, as a squad's members coming online together, or a
//! whole camp at the start, would hold up one frame otherwise. A model is
//! put on the floor under the spot it comes online at; from then on it is
//! where the simulation walks it.
//!
//! A dead one is X-Ray's corpse: its model on its bones' physics, limp,
//! falling where it lies (physics.rs builds it as the level's loose
//! objects). Unreal played a death motion on it, the first by name, which
//! left stalkers standing (a crouched death) and monsters in their bind
//! pose (theirs is a still pose, X-Ray's ragdoll taking over). A model
//! without bone physics plays its death motion still.
//!
//! Their health is X-Ray's condition from their section
//! (`noolith_game::health`, Unreal's `UNoolithHealthComponent`), starting
//! from what the simulation has. A living one has a body for bullets to meet
//! (Unreal's hit capsule round its model, here a kinematic one, which stands
//! in the player's way too); a hit on it goes to its health on the bone
//! nearest the hit, its wounds bleed on the game's clock, and when it dies
//! its death goes to the simulation (and its scripts' `on_death`) and its
//! model falls limp from the pose it was in. Its health goes back to the
//! simulation when it goes offline.
//!
//! Still to come: talking to them and searching the dead (with the games'
//! UI, stage 7).

use std::collections::HashMap;
use std::rc::Rc;

use avian3d::prelude::{Collider, RigidBody, SpatialQuery, SpatialQueryFilter};
use bevy::prelude::*;

use noolith_data::game::combat::Hit;
use noolith_data::ini::Ini;
use noolith_game::animation::{Animator, Key, model_key};
use noolith_game::health::Health;
use noolith_game::physics::{PhysicsLibrary, Shell, ShellSettings, posed};
use noolith_script::alife::ALifeSwitch;

use crate::environment::LevelEnvironment;
use crate::game::Game;
use crate::level::{self, Rendering};
use crate::loading::LevelChoice;
use crate::materials::DrawSettings;
use crate::models::{
    self, AnimatedModel, Animates, ModelAssets, Placing, RuntimeModel, RuntimeModels,
};
use crate::physics::{self as loose, ShellOrigin};
use crate::scripts::{Scripts, ScriptsFrame};
use crate::shell::Shell as Settings;
use crate::{AppState, space};

/// How many people and monsters are made a frame.
const MADE_A_FRAME: usize = 4;
/// How far over and under the spot one comes online at its floor is looked
/// for (m): it's on the AI's graph, on the ground already, a metre up at
/// most.
const FLOOR_ABOVE: f32 = 1.0;
const FLOOR_BELOW: f32 = 5.0;

/// One online: what it is, and what its model is made of.
struct Online {
    switch: ALifeSwitch,
    /// Its model; for a corpse, its bodies.
    parts: Vec<Entity>,
    /// A living one's model, which walks.
    walker: Option<Entity>,
    /// What it plays: 0 standing, 1 walking, 2 running.
    movement: u8,
    crouch: bool,
    invisible: bool,
    anim: String,
    /// Where its model is now, kept each frame: where it's made again when the
    /// level is drawn another way.
    at: Option<Transform>,
}

/// One to be made again where its model was: one who has just died, with its
/// pose (each bone in the model) for its corpse to fall from, or anyone when the
/// level is drawn another way (no pose: the bind pose).
struct Dying {
    id: u16,
    place: Transform,
    pose: Vec<Key>,
}

/// The people and monsters online on the level.
#[derive(Resource, Default)]
pub struct People {
    online: HashMap<u16, Online>,
    /// The ones who have died this frame, whose corpses are to be made.
    dying: Vec<Dying>,
    /// The ones come online whose models are being read, in turn.
    waiting: Vec<ALifeSwitch>,
    /// What their models are drawn with: made again when it changes.
    drawn_with: Option<DrawSettings>,
    /// The game's bone physics, read the first time a corpse wants it.
    physics: Option<Option<std::sync::Arc<PhysicsLibrary>>>,
}

impl People {
    /// Number of A-Life creatures currently shown on the level (`noolith.ALifeReport`).
    pub fn online_count(&self) -> usize {
        self.online.len()
    }

    /// Returns the kinematic walker entity of an online living creature (`id`), if any.
    pub fn walker_entity(&self, id: u16) -> Option<Entity> {
        self.online.get(&id).and_then(|online| online.walker)
    }

    /// Positions in X-Ray metres of online people and corpses whose models are
    /// on the level, for talking and searching (`PersonInView`).
    pub fn usable_targets(&self) -> Vec<noolith_game::game_ui::UsableTarget> {
        self.online
            .iter()
            .filter_map(|(&id, online)| {
                let place = online.at?;
                Some(noolith_game::game_ui::UsableTarget {
                    id,
                    position: space::xray_position(place.translation),
                    creature: true,
                })
            })
            .collect()
    }
}

/// Their health. X-Ray's conditions hold `Rc`s: kept on the main thread.
#[derive(Default)]
struct Healths(HashMap<u16, Health>);

/// What a body bullets meet is: someone, and their body's material to a
/// bullet. On a living one's model, which walks, and on a corpse's bodies.
#[derive(Component, Clone, Copy, Debug)]
pub struct Flesh {
    pub id: u16,
    pub material: &'static str,
}

/// A person's or monster's model to the anomalies: the middle of it, above
/// where it stands, and how far round that it reaches (m).
#[derive(Component, Clone, Copy, Debug)]
pub struct Standing {
    pub centre: Vec3,
    pub radius: f32,
    pub alive: bool,
}

/// A hit someone took (a bullet's, an anomaly's).
#[derive(Message, Clone, Debug)]
pub struct Hurt {
    pub id: u16,
    pub hit: Hit,
}

pub struct PeoplePlugin;

impl Plugin for PeoplePlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().insert_non_send(Healths::default());
        app.init_resource::<People>()
            .add_message::<Hurt>()
            .add_systems(
                Update,
                (take_hits, come_and_go, walk)
                    .chain()
                    .after(ScriptsFrame)
                    .before(Animates)
                    .run_if(in_state(AppState::Playing))
                    .run_if(|paused: Option<Res<crate::game_ui::GamePaused>>| {
                        !paused.is_some_and(|p| p.0)
                    }),
            )
            .add_systems(
                OnExit(AppState::Playing),
                |mut people: ResMut<People>, mut healths: NonSendMut<Healths>| {
                    // Their models go with the level.
                    *people = People::default();
                    healths.0.clear();
                },
            );
    }
}

/// A model's bounds in its rest pose (the converter's space), as a box in
/// Bevy's: its middle and half its size.
fn bounds_box((min, max): ([f32; 3], [f32; 3])) -> (Vec3, Vec3) {
    let (a, b) = (space::position(min), space::position(max));
    let (low, high) = (a.min(b), a.max(b));
    ((low + high) / 2.0, (high - low) / 2.0)
}

/// A living one's body for bullets (Unreal's `EnableHitBody`): round its
/// model's bounds in its rest pose, as tall as it is and as wide as a body.
fn hit_body(bounds: ([f32; 3], [f32; 3])) -> (Collider, Transform) {
    let (middle, half) = bounds_box(bounds);
    let height = half.y.max(0.4);
    let radius = half.x.min(half.z).clamp(0.2, 0.6);
    (
        Collider::capsule(radius, 2.0 * (height.max(radius) - radius)),
        Transform::from_translation(Vec3::Y * middle.y),
    )
}

/// The hits taken and the wounds bled this frame: who dies of them has its
/// death go to the simulation, and its model is to fall limp.
#[allow(clippy::too_many_arguments)]
fn take_hits(
    mut commands: Commands,
    time: Res<Time>,
    environment: Option<Res<LevelEnvironment>>,
    shell: Res<Settings>,
    mut hurts: MessageReader<Hurt>,
    mut healths: NonSendMut<Healths>,
    scripts: Option<NonSend<Scripts>>,
    mut people: ResMut<People>,
    models: Query<(&AnimatedModel, &GlobalTransform)>,
) {
    let mut died = Vec::new();
    for hurt in hurts.read() {
        if let Some(scripts) = &scripts {
            scripts.engine.notify_creature_hit(
                hurt.id,
                hurt.hit.power,
                hurt.hit.direction,
                hurt.hit.who as u16,
            );
        }
        if let Some(health) = healths.0.get_mut(&hurt.id) {
            if health.apply_hit(&hurt.hit) {
                died.push(hurt.id);
            } else if let Some(alife) = scripts.as_ref().and_then(|s| s.engine.alife()) {
                alife.set_health(hurt.id, health.condition.health);
            }
        }
    }
    if let Some(alife) = scripts.as_ref().and_then(|s| s.engine.alife()) {
        for (&id, health) in &mut healths.0 {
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
    let dt = time.delta_secs();
    // The game's clock, as fast as the weather's.
    let time_factor = environment.map_or(noolith_game::health::TIME_FACTOR, |environment| {
        environment.time_factor(&shell)
    });
    for (&id, health) in &mut healths.0 {
        if health.update(dt, time_factor) {
            died.push(id);
        }
    }
    for id in died {
        let killer = healths.0.get(&id).map_or(0xFFFF, Health::killer);
        debug!("Noolith: {id} died (killer {killer})");
        if let Some(scripts) = &scripts {
            scripts.engine.alife_died(id, killer);
        }
        let Some(online) = people.online.get_mut(&id) else {
            continue;
        };
        online.switch.alive = false;
        let Some(walker) = online.walker.take() else {
            continue;
        };
        if let Ok((model, place)) = models.get(walker) {
            let animator = &model.animator;
            let pose = posed(animator.skeleton(), &animator.pose());
            let place = place.compute_transform();
            for part in online.parts.drain(..) {
                commands.entity(part).try_despawn();
            }
            people.dying.push(Dying { id, place, pose });
        }
    }
}

/// The way an X-Ray heading faces, in Bevy's space: X-Ray's
/// `(-sin h, 0, cos h)`.
fn facing(heading: f32) -> Vec3 {
    space::xray_direction([-heading.sin(), 0.0, heading.cos()])
}

/// A model's place: at a spot, facing a heading.
fn placed(at: Vec3, heading: f32) -> Transform {
    Transform::from_translation(at).looking_to(facing(heading), Vec3::Y)
}

/// What a new model is made with.
struct Making<'a, 'w> {
    choice: &'a LevelChoice,
    settings: &'a DrawSettings,
    shell: &'a Settings,
    system: Option<Rc<Ini>>,
    query: &'a SpatialQuery<'a, 'a>,
    assets: &'a mut ModelAssets<'w>,
    healths: &'a mut HashMap<u16, Health>,
}

/// The people and monsters coming online and going offline
/// (`ApplyALifeSwitch`): the ones going are taken off at once, a few of the
/// ones coming are made each frame.
#[allow(clippy::too_many_arguments)]
fn come_and_go(
    mut commands: Commands,
    scripts: Option<NonSendMut<Scripts>>,
    game: Option<NonSend<Game>>,
    choice: Res<LevelChoice>,
    shell: Res<Settings>,
    rendering: Res<Rendering>,
    mut people: ResMut<People>,
    mut library: ResMut<RuntimeModels>,
    mut assets: ModelAssets,
    query: SpatialQuery,
    mut healths: NonSendMut<Healths>,
) {
    let Some(mut scripts) = scripts else { return };
    let people = &mut *people;
    let healths = &mut healths.0;
    let settings = level::draw_settings(&shell, *rendering);
    if people.drawn_with != Some(settings) {
        // Drawn another way now: their models are made again where they are
        // (the level's redrawing may have taken the corpses' bodies with it
        // already, so where they lie is what was kept last frame).
        for (&id, online) in &mut people.online {
            for part in online.parts.drain(..) {
                commands.entity(part).try_despawn();
            }
            online.walker = None;
            online.movement = 0;
            online.crouch = false;
            online.invisible = false;
            online.anim.clear();
            match online.at {
                Some(place) => people.dying.push(Dying {
                    id,
                    place,
                    pose: Vec::new(),
                }),
                // Not yet anywhere: where it came online.
                None => scripts.switches.push_back(online.switch.clone()),
            }
        }
        people.drawn_with = Some(settings);
    }
    let mut making = Making {
        choice: &choice,
        settings: &settings,
        shell: &shell,
        system: game.map(|game| game.player.system_ini().clone()),
        query: &query,
        assets: &mut assets,
        healths,
    };
    // The ones who have just died fall limp.
    for dying in std::mem::take(&mut people.dying) {
        let Some(online) = people.online.get_mut(&dying.id) else {
            continue;
        };
        let physics = people
            .physics
            .get_or_insert_with(|| PhysicsLibrary::read(&choice.game_dir).map(std::sync::Arc::new));
        let (parts, walker) = make(
            &mut commands,
            &online.switch,
            Some(&dying),
            &mut making,
            &mut library,
            physics.as_deref(),
        );
        online.parts = parts;
        online.walker = walker;
    }
    // Whether a model is read: it is read on a worker thread the first time,
    // and until then the one coming online waits.
    let ready = |switch: &ALifeSwitch, library: &mut RuntimeModels| {
        switch.visual.is_empty() || library.ask(&choice.game_dir, &switch.visual, "model")
    };
    let mut made = 0;
    // The ones whose models have been read since, first.
    let mut index = 0;
    while index < people.waiting.len() && made < MADE_A_FRAME {
        if !ready(&people.waiting[index], &mut library) {
            index += 1;
            continue;
        }
        let switch = people.waiting.remove(index);
        made += 1;
        let physics = people
            .physics
            .get_or_insert_with(|| PhysicsLibrary::read(&choice.game_dir).map(std::sync::Arc::new));
        let (parts, walker) = make(
            &mut commands,
            &switch,
            None,
            &mut making,
            &mut library,
            physics.as_deref(),
        );
        people.online.insert(
            switch.id,
            Online {
                switch,
                parts,
                walker,
                movement: 0,
                crouch: false,
                invisible: false,
                anim: String::new(),
                at: None,
            },
        );
    }
    while let Some(switch) = scripts.switches.front() {
        if switch.online && made >= MADE_A_FRAME {
            break;
        }
        let switch = scripts.switches.pop_front().expect("a switch");
        if !switch.online {
            people.waiting.retain(|waiting| waiting.id != switch.id);
            if let Some(online) = people.online.remove(&switch.id) {
                for part in online.parts {
                    commands.entity(part).try_despawn();
                }
            }
            // Its health goes back to the simulation.
            if let Some(health) = making.healths.remove(&switch.id)
                && !health.dead()
                && let Some(alife) = scripts.engine.alife()
            {
                alife.set_health(switch.id, health.condition.health);
            }
            continue;
        }
        if people
            .online
            .get(&switch.id)
            .is_some_and(|online| !online.parts.is_empty())
            || people.waiting.iter().any(|waiting| waiting.id == switch.id)
        {
            continue;
        }
        if !ready(&switch, &mut library) {
            people.waiting.push(switch);
            continue;
        }
        made += 1;
        let physics = people
            .physics
            .get_or_insert_with(|| PhysicsLibrary::read(&choice.game_dir).map(std::sync::Arc::new));
        let (parts, walker) = make(
            &mut commands,
            &switch,
            None,
            &mut making,
            &mut library,
            physics.as_deref(),
        );
        people.online.insert(
            switch.id,
            Online {
                switch,
                parts,
                walker,
                movement: 0,
                crouch: false,
                invisible: false,
                anim: String::new(),
                at: None,
            },
        );
    }
}

/// A person's or monster's model where it comes online, or where it has just
/// died: standing, or a corpse falling limp. Returns what it's made of, and
/// the model that walks if it lives; nothing if it has no model with
/// motions.
fn make(
    commands: &mut Commands,
    switch: &ALifeSwitch,
    dying: Option<&Dying>,
    making: &mut Making,
    library: &mut RuntimeModels,
    physics: Option<&PhysicsLibrary>,
) -> (Vec<Entity>, Option<Entity>) {
    if switch.visual.is_empty() {
        debug!("Noolith: {} has no model", switch.name);
        return (Vec::new(), None);
    }
    let model = library
        .get(
            &making.choice.game_dir,
            &switch.visual,
            "model",
            making.assets,
        )
        .filter(|model| !model.scene.sets.is_empty());
    let Some(model) = model else {
        debug!(
            "Noolith: {}: no animated model {}",
            switch.name, switch.visual
        );
        return (Vec::new(), None);
    };
    // Its health, from what the simulation has; one made again keeps its
    // own.
    let material = making.system.as_deref().and_then(|system| {
        let health = match making.healths.entry(switch.id) {
            std::collections::hash_map::Entry::Occupied(health) => health.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let mut health = Health::load(system, &switch.section)?;
                if switch.alive {
                    health.condition.health = switch.health.clamp(0.001, 1.0);
                } else {
                    health.set_dead();
                }
                entry.insert(health)
            }
        };
        Some(health.body_material)
    });
    let flesh = material.map(|material| Flesh {
        id: switch.id,
        material,
    });
    let place = match dying {
        Some(dying) => dying.place,
        None => {
            // On the floor under the spot.
            let mut at = space::xray_direction(switch.position);
            if let Some(hit) = making.query.cast_ray(
                at + Vec3::Y * FLOOR_ABOVE,
                Dir3::NEG_Y,
                FLOOR_ABOVE + FLOOR_BELOW,
                true,
                &SpatialQueryFilter::default(),
            ) {
                at.y += FLOOR_ABOVE - hit.distance;
            }
            placed(at, switch.heading)
        }
    };
    trace!(
        "Noolith: {} online at {:?}{}",
        switch.name,
        switch.position,
        if switch.alive { "" } else { ", dead" }
    );
    if !switch.alive {
        let pose = dying
            .map(|dying| dying.pose.clone())
            .filter(|pose| !pose.is_empty());
        if let Some(parts) = corpse(commands, switch, &model, place, pose, making, physics) {
            if dying.is_some() {
                debug!(
                    "Noolith: {} falls limp at {}",
                    switch.name, place.translation
                );
            }
            if let Some(flesh) = flesh {
                for &part in &parts {
                    commands.entity(part).insert(flesh);
                }
            }
            return (parts, None);
        }
    }
    let mut animator = Animator::new(model.scene.skeleton.clone(), model.scene.sets.clone());
    if switch.alive || !animator.play_death() {
        animator.play_idle();
    }
    let placing = Placing {
        place,
        shadows: true,
        hold_root: false,
        hidden: &[],
    };
    let (entity, _) = models::spawn_runtime(
        commands,
        &model,
        animator,
        placing,
        making.settings,
        &mut making.assets.materials,
    );
    commands.entity(entity).insert((
        Name::new(switch.name.clone()),
        DespawnOnExit(AppState::Playing),
    ));
    if let Some(flesh) = flesh {
        // A body for bullets: a living one's stands up, a dead one's lies.
        let (body, mut at) = hit_body(model.scene.bounds);
        let body = if switch.alive {
            body
        } else {
            let radius = body.shape_scaled().as_capsule().map_or(0.3, |c| c.radius);
            at.translation = Vec3::Y * radius;
            Collider::sphere(radius)
        };
        // Its size to the anomalies (Unreal's `Gather`: round its model's
        // bounds).
        let (middle, half) = bounds_box(model.scene.bounds);
        let standing = Standing {
            centre: Vec3::Y * middle.y,
            radius: half.length().clamp(0.3, 1.5),
            alive: switch.alive,
        };
        commands
            .entity(entity)
            .insert((flesh, standing, RigidBody::Kinematic))
            .with_child((body, at));
    }
    (vec![entity], switch.alive.then_some(entity))
}

/// A dead one as X-Ray's corpse: its model on its bones' physics, limp, of
/// the mass its section gives (`ph_mass`, else its bones' own). `None` if
/// its model has no bone physics.
fn corpse(
    commands: &mut Commands,
    switch: &ALifeSwitch,
    model: &RuntimeModel,
    place: Transform,
    pose: Option<Vec<Key>>,
    making: &mut Making,
    physics: Option<&PhysicsLibrary>,
) -> Option<Vec<Entity>> {
    let bones = physics?.find(&model_key(&switch.visual))?;
    let mass = making
        .system
        .as_ref()
        .and_then(|system| system.read_string(&switch.section, "ph_mass"))
        .map_or(0.0, |mass| noolith_data::text::atof(mass) as f32);
    let settings = ShellSettings {
        kind: 3,
        mass,
        fixed_bones: Vec::new(),
    };
    let shell = Shell::of_model(
        &model.scene.skeleton,
        Some(bones),
        &settings,
        model.scene.bounds,
    )?;
    let mut drawing = loose::RuntimeDrawing {
        settings: making.settings,
        shell: making.shell,
        assets: making.assets,
    };
    // It falls where it lies at once.
    Some(loose::spawn_runtime(
        commands,
        model,
        Some(shell),
        mass,
        place,
        pose,
        Vec3::ZERO,
        &mut drawing,
    ))
}

/// Where the living have walked to, and walking or standing as they go.
fn walk(
    scripts: Option<NonSend<Scripts>>,
    mut people: ResMut<People>,
    mut models: Query<(&mut AnimatedModel, &mut Transform, &mut Visibility)>,
    bodies: Query<(&GlobalTransform, &ShellOrigin)>,
) {
    // Where each one is now, for drawing it again: a living one's model, a
    // corpse's place worked back from where its first body has fallen.
    for online in people.online.values_mut() {
        if let Some(Ok((_, place, _))) = online.walker.map(|model| models.get(model)) {
            online.at = Some(*place);
        } else if let Some(Ok((body, origin))) =
            online.parts.first().map(|&first| bodies.get(first))
        {
            let place = body.affine() * GlobalTransform::from(origin.0).affine().inverse();
            online.at = Some(Transform::from_matrix(Mat4::from(place)));
        }
    }
    let Some(alife) = scripts.and_then(|scripts| scripts.engine.alife()) else {
        return;
    };
    for pose in alife.online_poses() {
        let Some(online) = people.online.get_mut(&pose.id) else {
            continue;
        };
        let Some(Ok((mut model, mut place, mut visibility))) =
            online.walker.map(|model| models.get_mut(model))
        else {
            continue;
        };
        let at = space::xray_direction([pose.position.x, pose.position.y, pose.position.z]);
        *place = placed(at, pose.heading);
        if online.invisible != pose.invisible {
            online.invisible = pose.invisible;
            *visibility = if pose.invisible {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        }
        if online.movement != pose.movement
            || online.crouch != pose.crouch
            || online.anim != pose.anim
        {
            online.movement = pose.movement;
            online.crouch = pose.crouch;
            online.anim.clone_from(&pose.anim);
            let animator = &mut model.animator;
            if pose.anim == "@attack" {
                animator.play_attack();
            } else if !pose.anim.is_empty() && animator.play(&pose.anim) {
                // Script or override motion active.
            } else if pose.crouch {
                animator.play_crouch(pose.movement != 0, pose.movement == 2);
            } else if pose.movement == 0 || !animator.play_move(pose.movement == 2) {
                animator.play_idle();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_stands_round_its_model() {
        // A stalker in the converter's space: 60 cm across, 50 deep, 180 tall
        // from the ground.
        let (collider, place) = hit_body(([-30.0, -25.0, 0.0], [30.0, 25.0, 180.0]));
        let capsule = collider.shape_scaled().as_capsule().expect("a capsule");
        assert!((capsule.radius - 0.25).abs() < 1e-5, "{}", capsule.radius);
        // Half its height round its middle, 90 cm up.
        assert!((capsule.half_height() + capsule.radius - 0.9).abs() < 1e-5);
        assert!((place.translation - Vec3::Y * 0.9).length() < 1e-5);
    }

    #[test]
    fn where_a_corpse_lies_is_kept_from_its_first_body() {
        let mut app = App::new();
        app.init_resource::<People>().add_systems(Update, walk);
        // The corpse was made at `place`; its first body sits at `origin` in it.
        let place = Transform::from_xyz(5.0, 1.0, -3.0).with_rotation(Quat::from_rotation_y(0.7));
        let origin = Transform::from_xyz(0.0, 0.9, 0.1).with_rotation(Quat::from_rotation_x(0.3));
        let body = app
            .world_mut()
            .spawn((
                GlobalTransform::from(place) * GlobalTransform::from(origin),
                ShellOrigin(origin),
            ))
            .id();
        let switch = ALifeSwitch {
            id: 7,
            online: true,
            name: "stalker".into(),
            section: String::new(),
            visual: String::new(),
            position: [0.0; 3],
            heading: 0.0,
            alive: false,
            health: -1.0,
            stalker: true,
            squad: 0xFFFF,
            squad_index: 0,
        };
        app.world_mut().resource_mut::<People>().online.insert(
            7,
            Online {
                switch,
                parts: vec![body],
                walker: None,
                movement: 0,
                crouch: false,
                invisible: false,
                anim: String::new(),
                at: None,
            },
        );
        app.update();
        let at = app.world().resource::<People>().online[&7]
            .at
            .expect("kept");
        assert!(
            (at.translation - place.translation).length() < 1e-4,
            "{at:?}"
        );
        assert!(at.rotation.angle_between(place.rotation) < 1e-4);
    }

    #[test]
    fn a_heading_faces_as_x_rays_does() {
        // 0 faces along X-Ray's z, Bevy's -z.
        assert!((facing(0.0) - Vec3::NEG_Z).length() < 1e-6);
        // A quarter turn faces X-Ray's -x: to the left.
        assert!((facing(std::f32::consts::FRAC_PI_2) - Vec3::NEG_X).length() < 1e-6);
        // A model looking that way has its own forward (Bevy's -z) there.
        let place = placed(Vec3::ZERO, std::f32::consts::FRAC_PI_2);
        assert!((*place.forward() - Vec3::NEG_X).length() < 1e-6);
    }
}
