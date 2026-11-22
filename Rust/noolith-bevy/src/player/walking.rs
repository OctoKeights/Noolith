//! The player walked through a small level of Avian's colliders, without a
//! window: a floor with a step of 30 cm, a wall behind it, and a ramp of 30
//! degrees to the right. X-Ray's z, the way a yaw of 0 faces, is Bevy's -z.

use super::*;
use avian3d::prelude::{PhysicsPlugins, RigidBody};
use bevy::time::TimeUpdateStrategy;
use std::time::Duration;

const FRAME: f32 = 1.0 / 60.0;

fn level(start: (Vec3, f32)) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, PhysicsPlugins::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            FRAME,
        )))
        .insert_resource(Capsules::new())
        .insert_resource(LevelStart {
            view: None,
            start: Some(start),
            pitch: 0.0,
            min: Vec3::splat(-20.0),
            max: Vec3::splat(20.0),
            collision: true,
        })
        .add_systems(Update, (spawn_player, place_player, move_player).chain());
    let mut solid = |size: Vec3, transform: Transform| {
        app.world_mut().spawn((
            RigidBody::Static,
            Collider::cuboid(size.x, size.y, size.z),
            transform,
        ));
    };
    // The floor, its top at 0.
    solid(
        Vec3::new(40.0, 1.0, 40.0),
        Transform::from_xyz(0.0, -0.5, 0.0),
    );
    // The step, 30 cm high, from 4 m to 6 m ahead.
    solid(
        Vec3::new(4.0, 0.3, 2.0),
        Transform::from_xyz(0.0, 0.15, -5.0),
    );
    // The wall, 8.75 m ahead.
    solid(
        Vec3::new(4.0, 3.0, 0.5),
        Transform::from_xyz(0.0, 1.5, -9.0),
    );
    // The ramp to the right, rising 30 degrees from 5 m out.
    let rise = Quat::from_rotation_z(30f32.to_radians());
    solid(
        Vec3::new(8.0, 0.2, 4.0),
        Transform::from_translation(Vec3::new(5.0, 0.0, 0.0) + rise * Vec3::new(4.0, -0.1, 0.0))
            .with_rotation(rise),
    );
    // What `App::run` does before the first frame.
    app.finish();
    app.cleanup();
    // The player comes in once the colliders are in the physics.
    for _ in 0..30 {
        app.update();
    }
    assert!(!player(&mut app).0.waiting, "the player was never placed");
    app
}

fn player(app: &mut App) -> (Rules, Vec3) {
    let mut query = app.world_mut().query::<(&Player, &Transform)>();
    let (player, transform) = query.single(app.world()).unwrap();
    (player.rules.clone(), transform.translation)
}

fn play(app: &mut App, controls: Controls, seconds: f32) {
    for frame in 0..(seconds / FRAME).round() as usize {
        let mut query = app.world_mut().query::<&mut Player>();
        let mut player = query.single_mut(app.world_mut()).unwrap();
        // A press lasts one frame.
        player.controls = Controls {
            jump: controls.jump && frame == 0,
            ..controls
        };
        app.update();
    }
}

const FORWARD: Controls = Controls {
    forward: 1.0,
    right: 0.0,
    up: 0.0,
    jump: false,
    crouch: false,
    sprint: false,
};

#[test]
fn stands_on_the_ground_at_its_start() {
    let mut app = level((Vec3::ZERO, 0.0));
    let (rules, at) = player(&mut app);
    assert!(rules.on_ground && !rules.flying);
    assert!((at.y - HALF_HEIGHT).abs() < 0.06, "{at}");
    play(&mut app, Controls::default(), 1.0);
    let (rules, still) = player(&mut app);
    assert!(rules.on_ground);
    assert!((still - at).length() < 0.06, "{still}");
}

#[test]
fn walks_up_the_step_and_stops_at_the_wall() {
    let mut app = level((Vec3::ZERO, 0.0));
    play(&mut app, FORWARD, 1.0);
    let (rules, at) = player(&mut app);
    // 3 m/s, less the tenth of a second it takes to get there.
    assert!(at.z < -2.7 && at.z > -3.0 && at.x.abs() < 1e-3, "{at}");
    assert!(rules.on_ground && (at.y - HALF_HEIGHT).abs() < 0.06);
    // Onto the step, without losing its pace.
    play(&mut app, FORWARD, 0.8);
    let (rules, at) = player(&mut app);
    assert!(
        rules.on_ground && (at.y - HALF_HEIGHT - 0.3).abs() < 0.06,
        "{at}"
    );
    assert!(at.z < -4.9, "{at}");
    // Down off it, and up against the wall.
    play(&mut app, FORWARD, 2.5);
    let (rules, at) = player(&mut app);
    assert!(rules.on_ground && (at.y - HALF_HEIGHT).abs() < 0.06, "{at}");
    assert!((at.z + 8.75 - RADIUS).abs() < 0.06, "{at}");
    assert!(rules.velocity[2].abs() < 0.1, "{:?}", rules.velocity);
}

#[test]
fn a_wall_is_no_step() {
    // Facing the wall from the step's far side, it isn't climbed.
    let mut app = level((Vec3::new(0.0, 0.0, -7.0), 0.0));
    let sprint = Controls {
        sprint: true,
        ..FORWARD
    };
    play(&mut app, sprint, 2.0);
    let (_, at) = player(&mut app);
    assert!(at.z > -8.5 && (at.y - HALF_HEIGHT).abs() < 0.06, "{at}");
}

#[test]
fn walks_up_a_ramp_at_its_pace() {
    // Facing X-Ray's x, the ramp 2 m ahead.
    let mut app = level((Vec3::new(3.0, 0.0, 0.0), std::f32::consts::FRAC_PI_2));
    play(&mut app, FORWARD, 1.5);
    let (rules, from) = player(&mut app);
    assert!(rules.on_ground && from.y > HALF_HEIGHT + 0.5, "{from}");
    play(&mut app, FORWARD, 1.0);
    let (rules, to) = player(&mut app);
    // 3 m over the ground in a second, and up with the ramp.
    assert!(rules.on_ground);
    assert!((to.x - from.x - 3.0).abs() < 0.1, "{from} {to}");
    let slope = (to.y - from.y) / (to.x - from.x);
    assert!((slope - 30f32.to_radians().tan()).abs() < 0.03, "{slope}");
}

#[test]
fn jumps_and_lands() {
    let mut app = level((Vec3::new(-5.0, 0.0, 5.0), 0.0));
    let (_, ground) = player(&mut app);
    let jump = Controls {
        jump: true,
        ..Controls::default()
    };
    play(&mut app, jump, 0.4);
    let (rules, top) = player(&mut app);
    assert!(
        !rules.on_ground && (top.y - ground.y - 0.9).abs() < 0.08,
        "{top}"
    );
    play(&mut app, Controls::default(), 0.7);
    let (rules, down) = player(&mut app);
    assert!(
        rules.on_ground && (down.y - ground.y).abs() < 0.06,
        "{down}"
    );
}

#[test]
fn crouches_and_flies() {
    let mut app = level((Vec3::new(-5.0, 0.0, 5.0), 0.0));
    let (_, standing) = player(&mut app);
    let crouch = Controls {
        crouch: true,
        ..FORWARD
    };
    play(&mut app, crouch, 1.0);
    let (rules, at) = player(&mut app);
    assert!(rules.crouched && rules.on_ground);
    assert!((standing.y - at.y - 0.35).abs() < 0.06, "{at}");
    assert!((at.z - standing.z + 1.4).abs() < 0.15, "{at}");
    play(&mut app, Controls::default(), 0.2);
    assert!(!player(&mut app).0.crouched);
    // Flying, up and away.
    let mut query = app.world_mut().query::<&mut Player>();
    query
        .single_mut(app.world_mut())
        .unwrap()
        .rules
        .set_flying(true);
    let up = Controls {
        up: 1.0,
        ..Controls::default()
    };
    play(&mut app, up, 1.0);
    let (rules, above) = player(&mut app);
    assert!(
        rules.flying && !rules.on_ground && above.y > at.y + 5.0,
        "{above}"
    );
}

#[test]
fn pushes_what_the_physics_moves() {
    use avian3d::prelude::Mass;
    let mut app = level((Vec3::new(-5.0, 0.0, 5.0), 0.0));
    // A box of 10 kg, 2 m ahead.
    let pushed = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::cuboid(0.4, 0.4, 0.4),
            Mass(10.0),
            Transform::from_xyz(-5.0, 0.2, 3.0),
        ))
        .id();
    play(&mut app, FORWARD, 2.0);
    let (_, at) = player(&mut app);
    let boxed = app.world().get::<Transform>(pushed).unwrap().translation;
    // The player has walked on, and the box has been shoved along (and
    // aside) at about its pace: moved, but not flung.
    assert!(at.z < 2.2, "{at}");
    let shoved = boxed.distance(Vec3::new(-5.0, 0.2, 3.0));
    assert!(shoved > 1.0 && shoved < 6.0, "{boxed}");
    assert!(boxed.y < 0.5, "{boxed}");
}
