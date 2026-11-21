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
//! Still to come: their health, which bullets take and their deaths go to
//! the simulation from (`UNoolithHealthComponent`), and talking to them and
//! searching the dead (with the games' UI, stage 7).

use std::collections::HashMap;
use std::rc::Rc;

use avian3d::prelude::{SpatialQuery, SpatialQueryFilter};
use bevy::prelude::*;

use noolith_data::ini::Ini;
use noolith_game::animation::{Animator, model_key};
use noolith_game::physics::{PhysicsLibrary, Shell, ShellSettings};
use noolith_script::alife::ALifeSwitch;

use crate::game::Game;
use crate::level::{self, Rendering};
use crate::loading::LevelChoice;
use crate::materials::{self, DrawSettings, Drawn};
use crate::models::{
    self, AnimatedModel, Animates, ModelAssets, Placing, RuntimeModel, RuntimeModels,
};
use crate::physics::{self as loose, PhysicModel, PlacedPhysic};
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
}

/// The people and monsters online on the level.
#[derive(Resource, Default)]
struct People {
    online: HashMap<u16, Online>,
    /// What their models are drawn with: made again when it changes.
    drawn_with: Option<DrawSettings>,
    /// The game's bone physics, read the first time a corpse wants it.
    physics: Option<Option<std::sync::Arc<PhysicsLibrary>>>,
}

pub struct PeoplePlugin;

impl Plugin for PeoplePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<People>()
            .add_systems(
                Update,
                (come_and_go, walk)
                    .chain()
                    .after(ScriptsFrame)
                    .before(Animates)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(OnExit(AppState::Playing), |mut people: ResMut<People>| {
                // Their models go with the level.
                *people = People::default();
            });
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
) {
    let Some(mut scripts) = scripts else { return };
    let people = &mut *people;
    let settings = level::draw_settings(&shell, *rendering);
    if people.drawn_with != Some(settings) {
        // Drawn another way now: their models are made again (the level's
        // redrawing may have taken the corpses' bodies with it already).
        for online in people.online.values_mut() {
            for part in online.parts.drain(..) {
                commands.entity(part).try_despawn();
            }
            online.walker = None;
            online.movement = 0;
            scripts.switches.push_back(online.switch.clone());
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
    };
    let mut made = 0;
    while let Some(switch) = scripts.switches.front() {
        if switch.online && made >= MADE_A_FRAME {
            break;
        }
        let switch = scripts.switches.pop_front().expect("a switch");
        if !switch.online {
            if let Some(online) = people.online.remove(&switch.id) {
                for part in online.parts {
                    commands.entity(part).try_despawn();
                }
            }
            continue;
        }
        if people
            .online
            .get(&switch.id)
            .is_some_and(|online| !online.parts.is_empty())
        {
            continue;
        }
        made += 1;
        let physics = people
            .physics
            .get_or_insert_with(|| PhysicsLibrary::read(&choice.game_dir).map(std::sync::Arc::new));
        let (parts, walker) = make(
            &mut commands,
            &switch,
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
            },
        );
    }
}

/// A person's or monster's model where it comes online: standing, or a
/// corpse falling limp. Returns what it's made of, and the model that walks
/// if it lives; nothing if it has no model with motions.
fn make(
    commands: &mut Commands,
    switch: &ALifeSwitch,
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
    let place = placed(at, switch.heading);
    trace!(
        "Noolith: {} online at {:?}{}",
        switch.name,
        switch.position,
        if switch.alive { "" } else { ", dead" }
    );
    if !switch.alive
        && let Some(parts) = corpse(commands, switch, &model, place, making, physics)
    {
        return (parts, None);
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
    let skeleton = &model.scene.skeleton;
    let shell = Shell::of_model(skeleton, Some(bones), &settings, model.scene.bounds)?;
    let looks: Vec<Drawn> = model
        .looks
        .iter()
        .map(|look| {
            materials::draw(
                look,
                &model.images,
                making.settings,
                &mut making.assets.materials,
            )
        })
        .collect();
    let drawing = loose::Drawing {
        meshes: &model.meshes,
        looks: &looks,
        bindposes: Some(&model.bindposes),
        raster: making.settings.raster,
        lamp_intensity: making.shell.settings.get("noolith.LampIntensity"),
        lamp_shadows: making.shell.settings.is_on("noolith.LampShadows"),
    };
    let object = PlacedPhysic {
        model: 0,
        transform: place,
        shell: Some(std::sync::Arc::new(shell)),
        mass,
        // It falls where it lies at once.
        awake: true,
        simulate: true,
        lamp: None,
    };
    let physic_model = PhysicModel {
        parts: model.scene.parts.clone(),
        skeleton: Some(skeleton.clone()),
        bounds: model.scene.bounds,
    };
    let mut light_assets = loose::LightAssets {
        meshes: &mut making.assets.meshes,
        materials: &mut making.assets.materials.standard,
    };
    Some(loose::spawn(
        commands,
        &physic_model,
        &object,
        &drawing,
        &mut light_assets,
    ))
}

/// Where the living have walked to, and walking or standing as they go.
fn walk(
    scripts: Option<NonSend<Scripts>>,
    mut people: ResMut<People>,
    mut models: Query<(&mut AnimatedModel, &mut Transform)>,
) {
    let Some(alife) = scripts.and_then(|scripts| scripts.engine.alife()) else {
        return;
    };
    for pose in alife.online_poses() {
        let Some(online) = people.online.get_mut(&pose.id) else {
            continue;
        };
        let Some(Ok((mut model, mut place))) = online.walker.map(|model| models.get_mut(model))
        else {
            continue;
        };
        let at = space::xray_direction([pose.position.x, pose.position.y, pose.position.z]);
        *place = placed(at, pose.heading);
        if online.movement != pose.movement {
            online.movement = pose.movement;
            let animator = &mut model.animator;
            if pose.movement == 0 || !animator.play_move(pose.movement == 2) {
                animator.play_idle();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
