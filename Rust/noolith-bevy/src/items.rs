//! The items lying in the level: the level's own (level.spawn), unless the
//! player took them before, each with its model and physics, and the use key
//! picking up the one the player looks at (X-Ray's COD pick-up mode). The
//! port of `UNoolithItemSubsystem` (NoolithItems.cpp, on the `unreal-last`
//! branch).
//!
//! Which items lie where, and which were taken, is the game's
//! (`noolith_data::game::world`, kept with the player's game in game.rs):
//! an item is registered there as it's spawned, its place follows the
//! physics, and the game says which one can be picked up.
//!
//! An item is an object the physics moves (physics.rs), as Unreal's
//! `ANoolithItem` was an `ANoolithPhysicObject`: a model with bone physics
//! by its shell, any other in X-Ray's box of the section's `ph_mass`. It
//! sleeps until touched.
//!
//! An item can come into the level while it is played, thrown: the artefacts
//! the anomalies throw out (`throw_out`), their models read as they appear.
//!
//! Still to come: the items the player throws out of the inventory, and the
//! HUD's icon and tip for what can be picked up (with the games' UI, stage
//! 7).

use avian3d::prelude::{ColliderOf, LinearVelocity, RigidBody, SpatialQuery, SpatialQueryFilter};
use bevy::prelude::*;

use std::path::Path;

use noolith_data::game::world::WorldItem;
use noolith_game::animation::model_key;
use noolith_game::physics::{PhysicsLibrary, Shell, ShellSettings};

use crate::game::{Game, GameFrame};
use crate::level::{self, Rendering};
use crate::loading::LevelChoice;
use crate::models::{ModelAssets, RuntimeModels};
use crate::physics::{self, PhysicModel, RuntimeDrawing};
use crate::player::Player;
use crate::scene::PlacedItem;
use crate::scripts::Scripts;
use crate::shell::Shell as GameShell;
use crate::sound::PlaySound;
use crate::{AppState, space};

/// How near the player's eye an item's place is told to the game every frame
/// (m): the others every half second.
const NEAR: f32 = 4.0;
/// How often every item's place goes into the game's world (s): they fall,
/// roll and are pushed.
const SYNC: f32 = 0.5;
/// The inventory's sound for something taken.
const TAKEN_SOUND: &str = "interface\\inv_ruck";

/// An item lying in the level, on the first of the entities it's made of.
#[derive(Component)]
pub struct LyingItem {
    /// Its id in the game's world.
    pub id: u32,
    /// The middle of its model, from where its body is (X-Ray's `Center()`).
    centre: Vec3,
    /// What it's made of, to go when it's taken.
    parts: Vec<Entity>,
    /// An artefact (its section `af_...`): the anomalies feel it as one.
    pub artefact: bool,
}

/// The game's bone physics, read the first time an item is dropped into the
/// level.
#[derive(Resource, Default)]
struct DroppedPhysics(Option<Option<std::sync::Arc<PhysicsLibrary>>>);

/// The items' frame: picking up what is looked at and spawning dropped items.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ItemsFrame;

pub struct ItemsPlugin;

impl Plugin for ItemsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DroppedPhysics>()
            .add_systems(
                OnExit(AppState::Playing),
                |mut physics: ResMut<DroppedPhysics>| {
                    physics.0 = None;
                },
            )
            .add_systems(
                Update,
                (spawn_dropped, pick_up)
                    .chain()
                    .in_set(ItemsFrame)
                    .after(GameFrame)
                    .run_if(in_state(AppState::Playing)),
            );
    }
}

/// Registers one of the level's own items with the game's world, where it
/// lies. Returns its id there, or `None` if the player took it before.
pub fn register(game: &Game, item: &PlacedItem) -> Option<u32> {
    let id = game.player.world().borrow_mut().add_spawned(&WorldItem {
        section: item.section.clone(),
        spawn_key: item.spawn_key.clone(),
        position: space::xray_position(item.physic.transform.translation),
        ..WorldItem::default()
    });
    (id != 0).then_some(id)
}

/// Marks the entities a spawned item is made of as the game's item.
pub fn mark(
    commands: &mut Commands,
    parts: Vec<Entity>,
    id: u32,
    section: &str,
    model: &PhysicModel,
) {
    let Some(&body) = parts.first() else { return };
    // X-Ray's box is round the model's bounds; a shell's first body is at
    // one of its bones, near enough its middle.
    let (min, max) = model.bounds;
    let centre = if model.skeleton.is_some() && parts.len() > 1 {
        Vec3::ZERO
    } else {
        space::position([0, 1, 2].map(|i| (min[i] + max[i]) / 2.0))
    };
    commands.entity(body).insert(LyingItem {
        id,
        centre,
        parts,
        artefact: section.starts_with("af_"),
    });
}

/// What an item thrown into the level is made with.
pub struct Throwing<'a, 'w> {
    pub game_dir: &'a Path,
    pub library: &'a mut RuntimeModels,
    pub physics: Option<&'a PhysicsLibrary>,
    pub drawing: RuntimeDrawing<'a, 'w>,
}

/// An item that comes into the level thrown (`ThrowOut`): an anomaly's
/// artefact. The game's world has it where it appears, and its model, read
/// now, lies there on its physics, pushed by `push` (X-Ray's impulse, kg
/// m/s, along Bevy's axes): a change of speed, at most 30 m/s. Returns its id
/// in the game's world; `None` if it has no model to show, when it isn't
/// left lying unseen.
pub fn throw_out(
    commands: &mut Commands,
    game: &Game,
    section: &str,
    at: Vec3,
    push: Vec3,
    throwing: &mut Throwing,
) -> Option<u32> {
    let ini = game.player.system_ini().clone();
    let visual = ini.read_string(section, "visual")?.to_owned();
    let world = game.player.world();
    let id = world
        .borrow_mut()
        .add_new(section, &space::xray_position(at));
    if !spawn_world_item(commands, &ini, id, section, &visual, at, push, throwing) {
        world.borrow_mut().take(id);
        return None;
    }
    debug!("Noolith: {section} thrown out at {at}");
    Some(id)
}

/// Spawns the model and physics of an item already registered in the game's
/// `World` as `id`. Returns `false` if its model could not be read.
#[allow(clippy::too_many_arguments)]
fn spawn_world_item(
    commands: &mut Commands,
    ini: &noolith_data::ini::Ini,
    id: u32,
    section: &str,
    visual: &str,
    at: Vec3,
    push: Vec3,
    throwing: &mut Throwing,
) -> bool {
    let Some(model) = throwing.library.get(
        throwing.game_dir,
        visual,
        "item model",
        throwing.drawing.assets,
    ) else {
        return false;
    };
    let mass = ini
        .read_string(section, "ph_mass")
        .map_or(0.0, |mass| noolith_data::text::atof(mass) as f32);
    let settings = ShellSettings {
        kind: 3,
        mass,
        fixed_bones: Vec::new(),
    };
    let shell = throwing
        .physics
        .and_then(|physics| physics.find(&model_key(visual)))
        .and_then(|bones| {
            Shell::of_model(
                &model.scene.skeleton,
                Some(bones),
                &settings,
                model.scene.bounds,
            )
        });
    let weight = mass.max(0.1);
    let velocity = push.clamp_length_max(30.0 * weight) / weight;
    let parts = physics::spawn_runtime(
        commands,
        &model,
        shell,
        mass,
        Transform::from_translation(at),
        None,
        velocity,
        &mut throwing.drawing,
    );
    let physic_model = PhysicModel {
        parts: Vec::new(),
        skeleton: Some(model.scene.skeleton.clone()),
        sets: Vec::new(),
        bounds: model.scene.bounds,
        default_material: String::new(),
        destroyable: None,
    };
    mark(commands, parts, id, section, &physic_model);
    true
}

/// Spawns items the player or the scripts dropped since the last frame.
#[allow(clippy::too_many_arguments)]
fn spawn_dropped(
    mut commands: Commands,
    game: Option<NonSend<Game>>,
    choice: Option<Res<LevelChoice>>,
    shell: Option<Res<GameShell>>,
    rendering: Option<Res<Rendering>>,
    mut dropped_physics: ResMut<DroppedPhysics>,
    library: Option<ResMut<RuntimeModels>>,
    assets: Option<ModelAssets>,
) {
    let Some(game) = game else { return };
    let dropped = game.player.take_dropped();
    if dropped.is_empty() {
        return;
    }
    let (Some(choice), Some(shell), Some(rendering), Some(mut library), Some(mut assets)) =
        (choice, shell, rendering, library, assets)
    else {
        return;
    };
    let physics = dropped_physics
        .0
        .get_or_insert_with(|| PhysicsLibrary::read(&choice.game_dir).map(std::sync::Arc::new));
    let settings = level::draw_settings(&shell, *rendering);
    let ini = game.player.system_ini().clone();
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
    for id in dropped {
        let found = game
            .player
            .world()
            .borrow()
            .find(id)
            .map(|item| (item.section.clone(), item.position));
        let Some((section, position)) = found else {
            continue;
        };
        let Some(visual) = ini.read_string(&section, "visual").map(str::to_owned) else {
            continue;
        };
        let at = space::from_xray_position(position);
        spawn_world_item(
            &mut commands,
            &ini,
            id,
            &section,
            &visual,
            at,
            Vec3::ZERO,
            &mut throwing,
        );
    }
}

/// A lying item, its place, and its body (moved when an artefact follows its path).
type LyingItemQuery<'a> = (
    Entity,
    &'a LyingItem,
    &'a mut Transform,
    Option<&'a RigidBody>,
    Option<&'a mut LinearVelocity>,
);

/// The frame of the items (`Tick` and `UpdatePickup`): their places go into
/// the game's world, the game chooses the one the player could pick up, and
/// the use key takes it.
#[allow(clippy::too_many_arguments)]
fn pick_up(
    mut commands: Commands,
    time: Res<Time>,
    game: Option<NonSend<Game>>,
    scripts: Option<NonSend<Scripts>>,
    players: Query<(&Player, &Transform), Without<LyingItem>>,
    mut items: Query<LyingItemQuery>,
    mut visibilities: Query<&mut Visibility>,
    query: SpatialQuery,
    colliders: Query<&ColliderOf>,
    mut sounds: MessageWriter<PlaySound>,
    mut since_sync: Local<f32>,
) {
    let (Some(game), Ok((player, place))) = (game, players.single()) else {
        return;
    };
    let core = scripts.as_deref().map(|scripts| scripts.engine.core());
    let game = &game.player;
    if player.rules.waiting {
        return;
    }
    let eye = place.translation + Vec3::Y * player.rules.eye_above_middle();
    let feet = place.translation - Vec3::Y * player.rules.half_height();
    let centre_of = |item: &LyingItem, at: &Transform| at.transform_point(item.centre);

    if let Some(core) = core {
        for (entity, item, mut at, rb, lin_v) in &mut items {
            if let Some(target_xray) = game.moved_alife_artefact_pos(core, item.id) {
                if rb.is_some_and(|r| *r != RigidBody::Kinematic) {
                    commands.entity(entity).insert(RigidBody::Kinematic);
                }
                if let Some(mut lv) = lin_v {
                    lv.0 = Vec3::ZERO;
                }
                at.translation = space::from_xray_position(target_xray) - item.centre;
            }
        }
    }

    // The items' places now: all of them now and then, the ones near the
    // player every frame, for the choice.
    *since_sync += time.delta_secs();
    let all = *since_sync >= SYNC;
    if all {
        *since_sync = 0.0;
    }
    {
        let mut world = game.world().borrow_mut();
        for (_, item, at, _, _) in &items {
            let centre = centre_of(item, at);
            if all || centre.distance_squared(eye) < NEAR * NEAR {
                world.move_item(item.id, &space::xray_position(centre));
            }
        }
    }
    for (_, item, _, _, _) in &items {
        let target = if game.is_world_item_hidden(item.id) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        for &part in &item.parts {
            if let Ok(mut vis) = visibilities.get_mut(part)
                && *vis != target
            {
                *vis = target;
            }
        }
    }
    // CanPickItem: nothing between the eye and the item.
    let visible = |id: u32| {
        let Some((_, item, at, _, _)) = items.iter().find(|(_, item, _, _, _)| item.id == id)
        else {
            return false;
        };
        let to = centre_of(item, at) - eye;
        let Ok(direction) = Dir3::new(to) else {
            return true;
        };
        let filter = SpatialQueryFilter::default();
        match query.cast_ray(eye, direction, to.length(), true, &filter) {
            None => true,
            Some(hit) => {
                let body = colliders.get(hit.entity).map_or(hit.entity, |of| of.body);
                item.parts.contains(&body)
            }
        }
    };
    let candidate = game.update_pickup(
        core,
        space::xray_position(feet),
        space::xray_position(eye),
        player.rules.view(),
        &visible,
    );
    if game.take_use_request() && candidate != 0 && game.pick_up(core, candidate) {
        if let Some((_, item, _, _, _)) =
            items.iter().find(|(_, item, _, _, _)| item.id == candidate)
        {
            for &part in &item.parts {
                commands.entity(part).despawn();
            }
        }
        sounds.write(PlaySound {
            sound: TAKEN_SOUND.to_owned(),
            at: None,
            volume: 1.0,

            pitch: 1.0,

            looped: false,

            parent: None,

            distances: None,
        });
    }
}

/// Items picked up in a small world of Avian's, without a window.
#[cfg(test)]
mod tests;
