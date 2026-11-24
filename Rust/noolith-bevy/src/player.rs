//! The player in the level: first-person walking (W A S D), looking (the
//! mouse), jumping (Space), crouching (Ctrl) and sprinting (Shift), on the
//! level's collision. The Unreal part of `ANoolithCharacter`
//! (NoolithCharacter.cpp, on the `unreal-last` branch); its rules are the
//! core's (`noolith_game::player`).
//!
//! Unreal's character was a capsule moved by its `UCharacterMovementComponent`.
//! Here the capsule is moved through Avian's colliders: the core gives the
//! velocity, Avian's move-and-slide carries it along walls, and this module
//! does what Unreal's walking did round it: following the floor, stepping up
//! what's no higher than 45 cm, and telling floors that can be walked on from
//! slopes that can't.
//!
//! Flying is kept for development, as in Unreal: Space or E up, Ctrl or Q
//! down, Shift faster (`noolith.Fly` and `noolith.Noclip` in the console, or F2
//! and F3). The player is held out of the world until the
//! level's collision is under it, then put on the ground at the level's
//! player start (`PlaceAt`), or near the middle of a level without one
//! (`PlaceInLevel`), or left flying where the command line's `--camera` put
//! the view.
//!
//! Still to come: the torch and the hands (with theirs), footsteps' sounds
//! and wading (with the sound, which brings the surface underfoot).

use std::cell::RefCell;

use avian3d::prelude::{
    Collider, ComputedMass, Forces, MoveAndSlide, MoveAndSlideConfig, MoveAndSlideHitResponse,
    ReadRigidBodyForces, RigidBody, ShapeCastConfig, SpatialQueryFilter, WriteRigidBodyForces,
};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use noolith_game::player::{
    self as rules, Controls, Footstep, HALF_HEIGHT, MAX_STEP_HEIGHT, Player as Rules, RADIUS,
};

use crate::console::ConsoleState;
use crate::game_menu::GameMenu;
use crate::game_ui::{GamePaused, GameUiState};
use crate::level::LevelPart;
use crate::scripts::{PlayerInput, Scripts};
use crate::shell::Shell;
use crate::test_run::{TestRun, TestSequence, is_unattended};
use crate::{AppState, space};

/// How long the player waits for the level's collision to be under it
/// before flying instead (s).
const WAIT_FOR_GROUND: f32 = 2.0;
/// The longest frame the player is moved by (s): a hitch doesn't throw it
/// through the level.
const LONGEST_FRAME: f32 = 0.1;

/// Where the player comes into the level.
#[derive(Resource, Clone, Copy, Debug)]
pub struct LevelStart {
    /// The view the command line asked for: the player flies from there.
    pub view: Option<Transform>,
    /// The level's player start: on the ground, and the yaw in X-Ray's space
    /// (radians).
    pub start: Option<(Vec3, f32)>,
    /// Initial pitch in X-Ray's space (radians), non-zero when loading a save.
    pub pitch: f32,
    /// The level's bounds.
    pub min: Vec3,
    pub max: Vec3,
    /// Whether the level has any collision to stand on.
    pub collision: bool,
}

/// The player: its rules, and what the level under it is. Its `Transform`
/// is the middle of its capsule.
#[derive(Component)]
pub struct Player {
    pub rules: Rules,
    /// The normal of the floor it walks on.
    floor: Vec3,
    /// Seconds waited for the level's collision.
    waited: f32,
    controls: Controls,
    /// The footstep that fell this frame, for the sound to play (sound.rs).
    pub stepped: Option<Footstep>,
}

impl Player {
    /// A player with the rules given, on a level floor.
    pub fn new(rules: Rules) -> Player {
        Player {
            rules,
            floor: Vec3::Y,
            waited: 0.0,
            controls: Controls::default(),
            stepped: None,
        }
    }

    /// Teleports the player's capsule so its feet rest at `xray_feet` (`set_actor_position`).
    pub fn teleport(&mut self, place: &mut Transform, xray_feet: [f32; 3]) {
        place.translation =
            space::from_xray_position(xray_feet) + Vec3::Y * self.rules.half_height();
        self.rules.velocity = [0.0; 3];
        self.rules.waiting = false;
    }

    /// Sets the player's horizontal look heading in X-Ray space (`set_actor_direction`).
    pub fn set_heading(&mut self, heading: f32) {
        self.rules.yaw = heading;
    }
}

/// The capsules the player is, standing and crouched.
#[derive(Resource)]
struct Capsules {
    standing: Collider,
    crouched: Collider,
}

impl Capsules {
    fn new() -> Capsules {
        Capsules {
            standing: capsule(HALF_HEIGHT),
            crouched: capsule(rules::CROUCHED_HALF_HEIGHT),
        }
    }

    fn of(&self, rules: &Rules) -> &Collider {
        if rules.crouched {
            &self.crouched
        } else {
            &self.standing
        }
    }
}

fn capsule(half_height: f32) -> Collider {
    Collider::capsule(RADIUS, 2.0 * (half_height - RADIUS))
}

/// The player's move of the frame: what must come before it or after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlayerMoves;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Capsules::new())
            .add_systems(
                Update,
                (
                    spawn_player,
                    place_player,
                    control_player,
                    move_player.in_set(PlayerMoves),
                )
                    .chain()
                    .run_if(in_state(AppState::Playing))
                    .run_if(resource_exists::<LevelStart>),
            )
            .add_systems(
                PostUpdate,
                follow_player
                    .before(TransformSystems::Propagate)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(Update, grab_cursor)
            .add_systems(OnExit(AppState::Playing), |mut commands: Commands| {
                commands.remove_resource::<LevelStart>();
            });
    }
}

/// The yaw and pitch (X-Ray's, radians) of a view in Bevy's space.
fn view_angles(view: &Transform) -> (f32, f32) {
    let forward = space::xray_direction(view.forward().to_array());
    (
        forward.x.atan2(forward.z),
        forward.y.clamp(-1.0, 1.0).asin(),
    )
}

/// The player, when the level is entered: facing the way its start does, and
/// held until the level is under it.
fn spawn_player(mut commands: Commands, start: Res<LevelStart>, players: Query<(), With<Player>>) {
    if !players.is_empty() {
        return;
    }
    let (place, yaw, pitch) = match (start.view, start.start) {
        (Some(view), _) => {
            let (yaw, pitch) = view_angles(&view);
            (
                view.translation - Vec3::Y * rules::EYE_ABOVE_MIDDLE,
                yaw,
                pitch,
            )
        }
        (None, Some((ground, yaw))) => (ground + Vec3::Y * (HALF_HEIGHT + 0.1), yaw, start.pitch),
        (None, None) => ((start.min + start.max) / 2.0, 0.0, 0.0),
    };
    commands.spawn((
        Player::new(Rules::facing(yaw, pitch)),
        Transform::from_translation(place),
        DespawnOnExit(AppState::Playing),
    ));
}

/// Puts the waiting player into the level once its collision is there
/// (`PlaceAt`, `PlaceInLevel`): on the floor just under the player start, or
/// on the ground nearest the middle of the level, looked for straight down
/// from above it and then in widening rings. With no ground found it flies.
fn place_player(
    start: Res<LevelStart>,
    time: Res<Time>,
    move_and_slide: MoveAndSlide,
    mut players: Query<(&mut Player, &mut Transform)>,
) {
    let Ok((mut player, mut transform)) = players.single_mut() else {
        return;
    };
    if !player.rules.waiting {
        return;
    }
    if start.view.is_some() {
        player.rules.place(false);
        return;
    }
    let query = &move_and_slide.spatial_query;
    let filter = SpatialQueryFilter::default();
    let ground = match start.start {
        // The spawn point is on the ground: the floor just under it.
        Some((ground, _)) => query
            .cast_ray(ground + Vec3::Y * 1.5, Dir3::NEG_Y, 6.5, true, &filter)
            .map(|hit| ground + Vec3::Y * (1.5 - hit.distance)),
        None => {
            let centre = (start.min + start.max) / 2.0;
            let (top, depth) = (start.max.y + 10.0, start.max.y - start.min.y + 20.0);
            rules::ground_search().find_map(|[x, z]| {
                let from = Vec3::new(centre.x + x, top, centre.z + z);
                query
                    .cast_ray(from, Dir3::NEG_Y, depth, true, &filter)
                    .map(|hit| from - Vec3::Y * hit.distance)
            })
        }
    };
    if let Some(ground) = ground {
        transform.translation = ground + Vec3::Y * (HALF_HEIGHT + 0.05);
        player.rules.place(true);
        return;
    }
    // The collision may not be in the physics yet: wait a little for it.
    player.waited += time.delta_secs();
    if start.collision && player.waited < WAIT_FOR_GROUND {
        return;
    }
    if start.start.is_none() {
        let size = start.max - start.min;
        transform.translation = (start.min + start.max) / 2.0 + Vec3::Y * size.y * 0.25;
    }
    player.rules.place(false);
    warn!("Noolith: no ground found to stand on; flying (F2 to walk)");
}

/// The keys and the mouse, unless a menu or dialog is open or the run is
/// unattended.
#[allow(clippy::too_many_arguments)]
fn control_player(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<AccumulatedMouseMotion>,
    menu: Res<GameMenu>,
    console: Option<Res<ConsoleState>>,
    game_ui: Option<Res<GameUiState>>,
    paused: Option<Res<GamePaused>>,
    shell: Res<Shell>,
    test: Option<Res<TestRun>>,
    test_seq: Option<Res<TestSequence>>,
    input: Res<PlayerInput>,
    mut players: Query<&mut Player>,
) {
    let Ok(mut player) = players.single_mut() else {
        return;
    };
    // An unattended run stands still: its window is on the screen, and a
    // mouse passing over it would turn the view. The scripts' scenes, the
    // developer console and the game's dialogs/menus take the controls too.
    if menu.open
        || console.is_some_and(|c| c.open)
        || game_ui.is_some_and(|ui| ui.captures_input)
        || paused.is_some_and(|p| p.0)
        || is_unattended(test.as_deref(), test_seq.as_deref())
        || !input.enabled
    {
        player.controls = Controls::default();
        return;
    }
    let axis = |plus: &[KeyCode], minus: &[KeyCode]| {
        let down = |keys_: &[KeyCode]| f32::from(u8::from(keys.any_pressed(keys_.iter().copied())));
        down(plus) - down(minus)
    };
    player.controls = Controls {
        forward: axis(&[KeyCode::KeyW], &[KeyCode::KeyS]),
        right: axis(&[KeyCode::KeyD], &[KeyCode::KeyA]),
        up: axis(
            &[KeyCode::KeyE, KeyCode::Space],
            &[KeyCode::KeyQ, KeyCode::ControlLeft],
        ),
        jump: keys.just_pressed(KeyCode::Space),
        crouch: keys.pressed(KeyCode::ControlLeft),
        sprint: keys.pressed(KeyCode::ShiftLeft),
    };
    let sensitivity = shell.settings.get("noolith.MouseSensitivity");
    player.rules.look(mouse.delta.x, mouse.delta.y, sensitivity);
    if keys.just_pressed(KeyCode::F2) {
        let flying = !player.rules.flying;
        player.rules.set_flying(flying);
    }
    if keys.just_pressed(KeyCode::F3) {
        let noclip = !player.rules.noclip;
        player.rules.set_noclip(noclip);
    }
}

/// What the capsule finds under it within `reach`: how far down, and the
/// floor's normal if it can be walked on. An edge the capsule's rounded foot
/// rests on has a leaning normal, so the floor straight under its middle
/// counts too.
fn floor_under(
    query: &MoveAndSlide,
    shape: &Collider,
    at: Vec3,
    half_height: f32,
    reach: f32,
) -> Option<(f32, Option<Vec3>)> {
    let filter = SpatialQueryFilter::default();
    let cast = ShapeCastConfig::from_max_distance(reach);
    let hit =
        query
            .spatial_query
            .cast_shape(shape, at, Quat::IDENTITY, Dir3::NEG_Y, &cast, &filter)?;
    let walkable = |normal: Vec3| rules::walkable(normal.to_array()).then_some(normal);
    let floor = walkable(hit.normal1).or_else(|| {
        query
            .spatial_query
            .cast_ray(at, Dir3::NEG_Y, half_height + reach + 0.1, true, &filter)
            .and_then(|ray| walkable(ray.normal))
    });
    Some((hit.distance, floor))
}

/// Moves the player a frame: through anything in noclip, sliding along
/// what's in the way when flying or falling, and along the floor when
/// walking.
#[allow(clippy::too_many_arguments)]
fn move_player(
    time: Res<Time>,
    paused: Option<Res<GamePaused>>,
    capsules: Res<Capsules>,
    move_and_slide: MoveAndSlide,
    mut players: Query<(&mut Player, &mut Transform)>,
    kinds: Query<&RigidBody>,
    masses: Query<&ComputedMass>,
    mut bodies: Query<Forces>,
) {
    if paused.is_some_and(|p| p.0) {
        return;
    }
    let Ok((mut player, mut transform)) = players.single_mut() else {
        return;
    };
    let dt = time.delta_secs().min(LONGEST_FRAME);
    if player.rules.waiting || dt <= 0.0 {
        return;
    }
    let player = &mut *player;
    let filter = SpatialQueryFilter::default();
    let mut at = transform.translation;

    // Crouching keeps the feet where they are; standing up needs the room.
    let crouch = player.rules.wants_crouch(&player.controls);
    let drop = HALF_HEIGHT - rules::CROUCHED_HALF_HEIGHT;
    if crouch && !player.rules.crouched {
        player.rules.crouched = true;
        at.y -= drop;
    } else if !crouch && player.rules.crouched {
        let standing = at + Vec3::Y * drop;
        let room = !player.rules.collides()
            || move_and_slide
                .spatial_query
                .shape_intersections(&capsules.standing, standing, Quat::IDENTITY, &filter)
                .is_empty();
        if room {
            player.rules.crouched = false;
            at = standing;
        }
    }
    let shape = capsules.of(&player.rules);
    let half_height = player.rules.half_height();

    let wanted = player.rules.accelerate(&player.controls, dt, 1.0);
    let feet = |at: Vec3| at.y - half_height;
    if !player.rules.collides() {
        at += space::xray_direction(wanted) * dt;
        player.stepped = player.rules.moved([0.0; 3], false, feet(at), dt);
        transform.translation = at;
        return;
    }
    let touched: RefCell<Vec<(Entity, Vec3, Vec3, Vec3)>> = RefCell::new(Vec::new());
    let config = MoveAndSlideConfig::default();
    let skin = config.skin_width;
    let slide = |from: Vec3, velocity: Vec3, config: &MoveAndSlideConfig| {
        move_and_slide.move_and_slide(
            shape,
            from,
            Quat::IDENTITY,
            velocity,
            time.delta()
                .min(std::time::Duration::from_secs_f32(LONGEST_FRAME)),
            config,
            &filter,
            |hit| {
                touched
                    .borrow_mut()
                    .push((hit.entity, hit.point, **hit.normal, velocity));
                MoveAndSlideHitResponse::Accept
            },
        )
    };
    // What the player walks into is pushed, if the physics moves it: a door
    // swings, a box slides (`noolith_game::player::push`).
    let mut push_touched = || {
        let mut pushed: Vec<Entity> = Vec::new();
        for (entity, point, normal, velocity) in touched.borrow_mut().drain(..) {
            let moves = kinds.get(entity) == Ok(&RigidBody::Dynamic);
            if !moves || pushed.contains(&entity) {
                continue;
            }
            pushed.push(entity);
            if let (Ok(mut body), Ok(mass)) = (bodies.get_mut(entity), masses.get(entity)) {
                let away = body.linear_velocity().dot(-normal);
                let impulse = rules::push(velocity.dot(-normal), away, mass.value());
                body.apply_linear_impulse_at_point(-normal * impulse, point);
            }
        }
    };
    let xray = space::to_xray_direction;

    if player.rules.flying || !player.rules.on_ground {
        let velocity = space::xray_direction(wanted);
        let out = slide(at, velocity, &config);
        at = out.position;
        // Coming down onto a floor that can be walked on is landing.
        let landed = !player.rules.flying
            && out.projected_velocity.y <= 1e-3
            && floor_under(&move_and_slide, shape, at, half_height, skin + 0.03)
                .and_then(|(_, floor)| floor)
                .map(|floor| player.floor = floor)
                .is_some();
        let blocked = out.projected_velocity - velocity;
        player.stepped = player.rules.moved(xray(blocked), landed, feet(at), dt);
        transform.translation = at;
        push_touched();
        return;
    }

    // Walking: along the floor, keeping the speed over the ground.
    let level = space::xray_direction(wanted);
    let floor = space::to_xray_direction(player.floor);
    let along = space::xray_direction(rules::along_floor(wanted, floor));
    let walking = MoveAndSlideConfig {
        planes: Dir3::new(player.floor).into_iter().collect(),
        ..config.clone()
    };
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
    let mut to = slide(at, along, &walking).position;
    // Stopped by something: over it, if it's a step and not a wall. Up as far
    // as a step is high, forward, and down again onto a floor.
    let asked = flat(level).length() * dt;
    if asked > 1e-5 && flat(to - at).length() < asked * 0.95 {
        let up = ShapeCastConfig::from_max_distance(MAX_STEP_HEIGHT + skin);
        let rise = move_and_slide
            .spatial_query
            .cast_shape(shape, at, Quat::IDENTITY, Dir3::Y, &up, &filter)
            .map_or(MAX_STEP_HEIGHT, |hit| (hit.distance - skin).max(0.0));
        if rise > 0.02 {
            let over = slide(at + Vec3::Y * rise, flat(level), &config).position;
            let stepped = floor_under(&move_and_slide, shape, over, half_height, rise + skin)
                .and_then(|(down, floor)| floor.map(|_| over - Vec3::Y * (down - skin).max(0.0)));
            if let Some(stepped) = stepped
                && flat(stepped - at).length() > flat(to - at).length() + 1e-3
            {
                to = stepped;
            }
        }
    }
    // The floor under the new place: down a step or a slope with it, or off
    // an edge into the air.
    let under = floor_under(
        &move_and_slide,
        shape,
        to,
        half_height,
        MAX_STEP_HEIGHT + skin,
    );
    let on_ground = match under {
        Some((down, Some(floor))) => {
            to.y -= (down - skin).max(0.0);
            player.floor = floor;
            true
        }
        _ => false,
    };
    // What the walls took: the walk's velocity is how far it really got.
    let blocked = flat(to - at) / dt - flat(level);
    player.stepped = player.rules.moved(xray(blocked), on_ground, feet(to), dt);
    transform.translation = to;
    push_touched();
}

/// The level's camera, with what the player sets of it.
type ViewQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Transform, &'static mut Projection),
    (With<Camera3d>, With<LevelPart>),
>;

/// The view: the level's camera at the player's eyes, looking where the
/// player looks, with the settings' field of view (across the screen, as
/// Unreal's) or the weapon's zoom.
pub fn follow_player(
    time: Res<Time>,
    shell: Res<Shell>,
    scripts: Option<NonSend<Scripts>>,
    anomaly_fx: Option<Res<crate::anomalies::AnomalyCameraFx>>,
    mut players: Query<(&mut Player, &Transform), Without<Camera3d>>,
    mut cameras: ViewQuery,
) {
    let Ok((mut player, place)) = players.single_mut() else {
        return;
    };
    let fov = player
        .rules
        .update_view(shell.settings.get("noolith.FOV"), time.delta_secs());
    let eyes = place.translation + Vec3::Y * player.rules.eye_above_middle();
    let view = space::xray_direction(player.rules.view());
    for (mut transform, mut projection) in &mut cameras {
        *transform = Transform::from_translation(eyes).looking_to(view, Vec3::Y);
        if let Some(fx) = anomaly_fx.as_deref()
            && (fx.shake_pitch.abs() > 1e-6 || fx.shake_roll.abs() > 1e-6)
        {
            transform.rotation *=
                Quat::from_euler(EulerRot::YXZ, 0.0, fx.shake_pitch, fx.shake_roll);
        }
        let aspect = match &*projection {
            Projection::Perspective(perspective) => perspective.aspect_ratio,
            _ => 16.0 / 9.0,
        };
        let mut vertical = rules::vertical_fov(fov, aspect);
        if let Some(scripts) = scripts.as_deref()
            && scripts.engine.has_cam_effectors()
        {
            let base = space::to_xray_camera(&transform, vertical.to_degrees());
            let applied = scripts.engine.apply_cam_effectors(base);
            let (cam_transform, fov_deg) = space::from_xray_camera(&applied);
            *transform = cam_transform;
            if fov_deg > 0.0 {
                vertical = fov_deg.to_radians();
            }
        }
        if let Projection::Perspective(perspective) = &mut *projection
            && (perspective.fov - vertical).abs() > 1e-5
        {
            perspective.fov = vertical;
        }
    }
}

/// The mouse looks round while the level is played, so the cursor is held
/// and hidden; Noolith's menu, the game's dialogs/menus, the other screens
/// and an unattended run let it go.
fn grab_cursor(
    state: Res<State<AppState>>,
    menu: Res<GameMenu>,
    console: Option<Res<ConsoleState>>,
    game_ui: Option<Res<GameUiState>>,
    test: Option<Res<TestRun>>,
    test_seq: Option<Res<TestSequence>>,
    mut windows: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
) {
    let Ok((window, mut cursor)) = windows.single_mut() else {
        return;
    };
    let console_open = console.is_some_and(|c| c.open);
    let unattended = is_unattended(test.as_deref(), test_seq.as_deref());
    let ui_state = game_ui.as_deref().copied().unwrap_or_default();
    let hold = *state.get() == AppState::Playing
        && !menu.open
        && !console_open
        && !ui_state.captures_input
        && !unattended
        && window.focused;
    let hide_for_menu = !menu.open
        && !console_open
        && !unattended
        && ui_state.menu_active
        && !ui_state.needs_cursor;
    let visible = !hold && !hide_for_menu;
    let mode = if hold {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
    if cursor.grab_mode != mode || cursor.visible != visible {
        cursor.grab_mode = mode;
        cursor.visible = visible;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_views_angles_are_the_cores() {
        // Along X-Ray's z, level.
        let (yaw, pitch) = view_angles(&space::xray_view([0.0; 3], 0.0, 0.0));
        assert!(yaw.abs() < 1e-5 && pitch.abs() < 1e-5);
        // 90 degrees to the right and 30 up: the core looks the same way.
        let view = space::xray_view([1.0, 2.0, 3.0], 90.0, 30.0);
        let (yaw, pitch) = view_angles(&view);
        assert!((yaw.to_degrees() - 90.0).abs() < 1e-3);
        assert!((pitch.to_degrees() - 30.0).abs() < 1e-3);
        let looks = space::xray_direction(Rules::facing(yaw, pitch).view());
        assert!((looks - *view.forward()).length() < 1e-5);
    }

    #[test]
    fn the_capsules_are_the_players_height() {
        use avian3d::prelude::SimpleCollider;
        let aabb = capsule(HALF_HEIGHT).aabb(Vec3::ZERO, Quat::IDENTITY, 0.0);
        assert!((aabb.max - Vec3::new(RADIUS, HALF_HEIGHT, RADIUS)).length() < 1e-5);
        let aabb = capsule(rules::CROUCHED_HALF_HEIGHT).aabb(Vec3::ZERO, Quat::IDENTITY, 0.0);
        assert!((aabb.max.y - 0.55).abs() < 1e-5);
    }
}

/// The player walked through a small level of colliders, without a window.
#[cfg(test)]
mod walking;
