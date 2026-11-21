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
//! Still to come: the items the player throws out of the inventory (with the
//! games' UI, stage 7) and the artefacts the anomalies throw out (stage 6),
//! which are read as they appear; and the HUD's icon and tip for what can be
//! picked up (stage 7).

use avian3d::prelude::{ColliderOf, SpatialQuery, SpatialQueryFilter};
use bevy::prelude::*;

use noolith_data::game::world::WorldItem;

use crate::game::{Game, GameFrame};
use crate::physics::PhysicModel;
use crate::player::Player;
use crate::scene::PlacedItem;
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
}

pub struct ItemsPlugin;

impl Plugin for ItemsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            pick_up.after(GameFrame).run_if(in_state(AppState::Playing)),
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
pub fn mark(commands: &mut Commands, parts: Vec<Entity>, id: u32, model: &PhysicModel) {
    let Some(&body) = parts.first() else { return };
    // X-Ray's box is round the model's bounds; a shell's first body is at
    // one of its bones, near enough its middle.
    let (min, max) = model.bounds;
    let centre = if model.skeleton.is_some() && parts.len() > 1 {
        Vec3::ZERO
    } else {
        space::position([0, 1, 2].map(|i| (min[i] + max[i]) / 2.0))
    };
    commands
        .entity(body)
        .insert(LyingItem { id, centre, parts });
}

/// The frame of the items (`Tick` and `UpdatePickup`): their places go into
/// the game's world, the game chooses the one the player could pick up, and
/// the use key takes it.
#[allow(clippy::too_many_arguments)]
fn pick_up(
    mut commands: Commands,
    time: Res<Time>,
    game: Option<NonSend<Game>>,
    players: Query<(&Player, &Transform)>,
    items: Query<(&LyingItem, &Transform)>,
    query: SpatialQuery,
    colliders: Query<&ColliderOf>,
    mut sounds: MessageWriter<PlaySound>,
    mut since_sync: Local<f32>,
) {
    let (Some(game), Ok((player, place))) = (game, players.single()) else {
        return;
    };
    let game = &game.player;
    if player.rules.waiting {
        return;
    }
    let eye = place.translation + Vec3::Y * player.rules.eye_above_middle();
    let feet = place.translation - Vec3::Y * player.rules.half_height();
    let centre_of = |item: &LyingItem, at: &Transform| at.transform_point(item.centre);

    // The items' places now: all of them now and then, the ones near the
    // player every frame, for the choice.
    *since_sync += time.delta_secs();
    let all = *since_sync >= SYNC;
    if all {
        *since_sync = 0.0;
    }
    {
        let mut world = game.world().borrow_mut();
        for (item, at) in &items {
            let centre = centre_of(item, at);
            if all || centre.distance_squared(eye) < NEAR * NEAR {
                world.move_item(item.id, &space::xray_position(centre));
            }
        }
    }
    // CanPickItem: nothing between the eye and the item.
    let visible = |id: u32| {
        let Some((item, at)) = items.iter().find(|(item, _)| item.id == id) else {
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
        None,
        space::xray_position(feet),
        space::xray_position(eye),
        player.rules.view(),
        &visible,
    );
    if game.take_use_request() && candidate != 0 && game.pick_up(None, candidate) {
        if let Some((item, _)) = items.iter().find(|(item, _)| item.id == candidate) {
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
        });
    }
}

/// Items picked up in a small world of Avian's, without a window.
#[cfg(test)]
mod tests;
