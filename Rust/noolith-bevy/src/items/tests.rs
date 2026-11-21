//! A medkit lying a metre in front of the player, who looks down at it: the
//! use key takes it, unless a wall is in the way.

use super::*;
use avian3d::prelude::{Collider, PhysicsPlugins, RigidBody};
use bevy::time::TimeUpdateStrategy;
use noolith_game::player as rules;
use noolith_script::player::PlayerGame;
use std::path::PathBuf;
use std::time::Duration;

const SYSTEM: &str = concat!(
    "[inventory]\nmax_belt = 5\n[actor]\n[actor_condition]\n",
    "[medkit]\nclass = S_FOOD\ninv_grid_x = 6\ninv_grid_y = 14\ninv_weight = 0.1\n",
);

/// The world: the player at the middle, looking along X-Ray's z (Bevy's -z)
/// and down at the medkit on the ground a metre ahead. Returns the medkit's
/// entity too.
fn world(name: &str) -> (App, Entity, PathBuf) {
    let folder =
        std::env::temp_dir().join(format!("noolith-bevy-items-{}-{name}", std::process::id()));
    let configs = folder.join("configs");
    std::fs::create_dir_all(&configs).expect("a folder for the test's game");
    std::fs::write(configs.join("system.ltx"), SYSTEM).expect("system.ltx");
    std::fs::write(configs.join("default_controls.ltx"), "bind use kF\n").expect("the controls");

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, PhysicsPlugins::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            1.0 / 60.0,
        )))
        .add_message::<PlaySound>()
        .add_systems(Update, pick_up);
    let game = PlayerGame::open(&folder.to_string_lossy());
    game.new_game_actor(None);
    game.set_world_level("test");

    let at = Vec3::new(0.0, 0.1, -1.0);
    let id = game.world().borrow_mut().add_spawned(&WorldItem {
        section: "medkit".to_owned(),
        spawn_key: "test:1".to_owned(),
        position: space::xray_position(at),
        ..WorldItem::default()
    });
    assert_ne!(id, 0);
    let medkit = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Collider::cuboid(0.2, 0.2, 0.2),
            Transform::from_translation(at),
        ))
        .id();
    app.world_mut().entity_mut(medkit).insert(LyingItem {
        id,
        centre: Vec3::ZERO,
        parts: vec![medkit],
        artefact: false,
    });
    // The eyes are 1.6 m up: the medkit is 1.5 m below them, a metre ahead.
    let mut player = rules::Player::facing(0.0, -(1.5f32).atan());
    player.place(true);
    app.world_mut()
        .spawn((Player::new(player), Transform::from_xyz(0.0, 0.9, 0.0)));
    app.world_mut().insert_non_send(Game { player: game });
    app.finish();
    app.cleanup();
    for _ in 0..3 {
        app.update();
    }
    (app, medkit, folder)
}

/// Presses the use key, as the game's keys would (game.rs), and runs a frame.
fn use_key(app: &mut App) -> Vec<String> {
    let dik = crate::keys::dik_of_key(KeyCode::KeyF);
    assert!(
        app.world()
            .non_send::<Game>()
            .player
            .game_key(None, dik, true)
    );
    app.update();
    app.world_mut()
        .resource_mut::<Messages<PlaySound>>()
        .drain()
        .map(|play| play.sound)
        .collect()
}

fn carried(app: &App) -> bool {
    let actor = app.world().non_send::<Game>().player.actor_for(None);
    actor.borrow().inventory.find_section("medkit").is_some()
}

#[test]
fn the_use_key_takes_what_the_player_looks_at() {
    let (mut app, medkit, folder) = world("taken");
    assert!(!carried(&app));
    let sounds = use_key(&mut app);
    assert!(carried(&app), "the medkit is among the player's things");
    assert_eq!(sounds, [TAKEN_SOUND]);
    assert!(
        app.world().get_entity(medkit).is_err(),
        "it lies there no more"
    );
    // Taken, it stays taken: the level built again doesn't have it.
    let game = app.world().non_send::<Game>();
    let again = game.player.world().borrow_mut().add_spawned(&WorldItem {
        section: "medkit".to_owned(),
        spawn_key: "test:1".to_owned(),
        ..WorldItem::default()
    });
    assert_eq!(again, 0);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn what_is_behind_a_wall_stays_there() {
    let (mut app, medkit, folder) = world("hidden");
    // A board between the eyes and the medkit.
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(2.0, 0.05, 0.6),
        Transform::from_xyz(0.0, 0.8, -0.6),
    ));
    for _ in 0..3 {
        app.update();
    }
    let sounds = use_key(&mut app);
    assert!(!carried(&app) && sounds.is_empty());
    assert!(app.world().get_entity(medkit).is_ok());
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn an_items_place_follows_the_physics() {
    let (mut app, medkit, folder) = world("moved");
    // Pushed 30 cm aside: the game's world hears of it.
    app.world_mut()
        .get_mut::<Transform>(medkit)
        .expect("the medkit")
        .translation
        .x = 0.3;
    app.update();
    let game = app.world().non_send::<Game>();
    let world = game.player.world().borrow();
    let item = world.items().first().expect("the medkit in the world");
    assert!((item.position[0] - 0.3).abs() < 1e-5);
    // Bevy's -z is X-Ray's z.
    assert!((item.position[2] - 1.0).abs() < 1e-5);
    drop(world);
    let _ = std::fs::remove_dir_all(folder);
}
