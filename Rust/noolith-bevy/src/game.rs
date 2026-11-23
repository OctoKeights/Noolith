//! The player's game while a level is played: the actor with its condition
//! and its things, the weapon in its hands, and the keys that work them. The
//! port of `UNoolithGameUiSubsystem::UpdateActor` and `PollGameKeys`
//! (NoolithGameUi.cpp, on the `unreal-last` branch).
//!
//! The game itself is the core's (`noolith_script::player::PlayerGame`, what
//! Unreal's script engine kept in plain C++): this module tells it each frame
//! where the player is and how it moves, gives it the keys as X-Ray knows
//! them (keys.rs), and does what it answers: the actor's condition limits the
//! walk and ends it in death, the weapon's sounds play, its recoil turns the
//! view and its zoom narrows it. The frame's shots are left in
//! [`WeaponFrame`] for the bullets.

use std::path::Path;
use std::rc::Rc;

use bevy::prelude::*;

use noolith_game::game_ui::UiCommand;
use noolith_game::player as rules;
use noolith_script::player::{ActorMotion, PlayerGame, ShooterMotion, WeaponFrameOut};

use crate::console::ConsoleState;
use crate::game_menu::GameMenu;
use crate::game_ui::{GamePaused, GameUiState, QueueUiCommand};
use crate::level::LevelPart;
use crate::loading::LevelChoice;
use crate::player::{Player, PlayerMoves};
use crate::scripts::{PlayerInput, Scripts};
use crate::sound::PlaySound;
use crate::test_run::{TestRun, TestSequence, is_unattended};
use crate::{AppState, keys, space};

/// The speed over the ground from which the actor counts as moving (m/s).
const MOVING: f32 = 0.1;

/// The player's game. It is the script engine's, which is of one thread, so
/// only the main thread's systems have it.
pub struct Game {
    pub player: Rc<PlayerGame>,
}

/// What the command line asks of the weapon: the slot to start with in hand
/// (1 to 6), and whether its trigger is held from the start, for a run with
/// no one at the keys.
#[derive(Resource, Default, Clone, Copy)]
pub struct StartWeapon {
    pub slot: Option<i32>,
    pub fire: bool,
    /// It is aimed from the start.
    pub aim: bool,
}

/// What the weapon did this frame: its shots, and what to show of them.
#[derive(Resource, Default)]
pub struct WeaponFrame(pub WeaponFrameOut);

/// The game's frame: what must come before it or after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct GameFrame;

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeaponFrame>()
            .init_resource::<StartWeapon>()
            .add_message::<QueueUiCommand>()
            .add_systems(OnEnter(AppState::Playing), open_game)
            .add_systems(
                Update,
                (poll_keys, update_actor)
                    .chain()
                    .in_set(GameFrame)
                    .after(PlayerMoves)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(OnExit(AppState::Playing), leave_level);
    }
}

/// Ensures [`Game`] is open for `game_dir`, creating a new game's actor if a
/// different game (or none) was open before.
pub fn ensure_game(world: &mut World, game_dir: &Path) {
    let folder = game_dir.to_string_lossy().replace('\\', "/");
    let folder = folder.trim_end_matches('/');
    let open = world
        .get_non_send::<Game>()
        .is_some_and(|game| game.player.data_dir() == folder);
    if !open {
        let player = PlayerGame::open(folder);
        player.new_game_actor(None);
        let start = world
            .get_resource::<StartWeapon>()
            .copied()
            .unwrap_or_default();
        let actor = player.actor_for(None);
        if let Some(slot) = start.slot {
            actor.borrow_mut().select_slot(slot);
        }
        world.insert_non_send(Game { player });
    }
}

/// Opens the game the level is of, with a new game's actor, or keeps the one
/// that is open if it is the same game's; and tells it the level.
fn open_game(world: &mut World) {
    let Some(choice) = world.get_resource::<LevelChoice>().cloned() else {
        return;
    };
    ensure_game(world, &choice.game_dir);
    if let Some(game) = world.get_non_send::<Game>() {
        game.player.set_world_level(&choice.level);
    }
    world.resource_mut::<WeaponFrame>().0 = WeaponFrameOut::default();
}

/// Leaving the level lets go of the trigger.
fn leave_level(
    game: Option<NonSend<Game>>,
    scripts: Option<NonSend<Scripts>>,
    mut frame: ResMut<WeaponFrame>,
) {
    let core = scripts.as_deref().map(|scripts| scripts.engine.core());
    if let Some(game) = game {
        game.player.release_weapon(core);
    }
    frame.0 = WeaponFrameOut::default();
}

/// The keys and the mouse's buttons pressed and let go, as X-Ray's
/// `IInputReceiver` gets them. Noolith's settings menu and the game's own
/// menus/dialogs take them while open (releasing the trigger), and an
/// unattended run has none.
#[allow(clippy::too_many_arguments)]
fn poll_keys(
    game: Option<NonSend<Game>>,
    scripts: Option<NonSend<Scripts>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    menu: Res<GameMenu>,
    console: Option<Res<ConsoleState>>,
    game_ui: Option<Res<GameUiState>>,
    paused: Option<Res<GamePaused>>,
    test: Option<Res<TestRun>>,
    test_seq: Option<Res<TestSequence>>,
    start: Res<StartWeapon>,
    input: Res<PlayerInput>,
    mut commands: MessageWriter<QueueUiCommand>,
) {
    let Some(game) = game else { return };
    let core = scripts.as_deref().map(|scripts| scripts.engine.core());
    let ui_captures = game_ui.as_ref().is_some_and(|ui| ui.captures_input);
    let ui_changed = game_ui.as_ref().is_some_and(|ui| ui.is_changed());
    let console_open = console.as_ref().is_some_and(|c| c.open);
    let console_changed = console.as_ref().is_some_and(|c| c.is_changed());
    let is_paused = paused.is_some_and(|p| p.0);
    let unattended = is_unattended(test.as_deref(), test_seq.as_deref());

    // Menus, console, UI dialogs and scripted scenes take the player's keys.
    if menu.open || console_open || ui_captures || is_paused || unattended || !input.enabled {
        if (menu.open && menu.is_changed())
            || (console_open && console_changed)
            || (ui_captures && ui_changed)
            || (!input.enabled && input.is_changed())
        {
            game.player.release_weapon(core);
        } else if !menu.open && !console_open && !ui_captures && !is_paused {
            // The command line holds the trigger or aims (a weapon taken in
            // hand lets go of both, so they are held again each frame).
            let actor = game.player.actor_for(core);
            if start.fire {
                actor.borrow_mut().weapon_key("wpn_fire", true);
            }
            if start.aim {
                actor.borrow_mut().weapon_key("wpn_zoom", true);
            }
        }
        return;
    }

    // Releases first: they matter for the keys held (the trigger, the zoom).
    let released = keyboard
        .get_just_released()
        .map(|&key| keys::dik_of_key(key))
        .chain(
            mouse
                .get_just_released()
                .map(|&button| keys::dik_of_button(button)),
        );
    for dik in released.filter(|&dik| dik != 0) {
        game.player.game_key(core, dik, false);
    }
    let pressed = keyboard
        .get_just_pressed()
        .map(|&key| keys::dik_of_key(key))
        .chain(
            mouse
                .get_just_pressed()
                .map(|&button| keys::dik_of_button(button)),
        );
    for dik in pressed.filter(|&dik| dik != 0) {
        if game.player.game_key(core, dik, true) {
            continue;
        }
        let action = game.player.bind_of_key(core, dik);
        if action == "quick_save" {
            if !game.player.actor_status().dead {
                commands.write(QueueUiCommand(UiCommand::SaveGame("quicksave".to_owned())));
                if let Some(core) = core.filter(|c| c.has_game_ui()) {
                    core.game_ui().add_custom_static("game_saved", true);
                }
            }
            continue;
        }
        if action == "quick_load" {
            commands.write(QueueUiCommand(UiCommand::LoadLastSave));
            break;
        }
        // `DIK_ESCAPE` (0x01) opens the game's own pause menu when its scripts
        // are running.
        if dik == 0x01
            && let Some(core) = core
        {
            game.player.release_weapon(Some(core));
            core.execute_console("main_menu on");
            break;
        }
    }
}

/// Presses and releases one DirectInput key code as `noolith.Key` asks: in the
/// open UI menu/dialog when one captures input, otherwise as a game key.
pub fn press_dik(world: &mut World, dik: i32) {
    if dik == 0 {
        return;
    }
    let captures = world
        .get_resource::<GameUiState>()
        .is_some_and(|ui| ui.captures_input);
    if captures {
        if let Some(scripts) = world.get_non_send::<Scripts>() {
            let core = scripts.engine.core();
            core.ui_key(dik, true);
            core.ui_key(dik, false);
        }
        return;
    }
    let mut queued = None;
    if let Some(game) = world.get_non_send::<Game>() {
        let scripts = world.get_non_send::<Scripts>();
        let core = scripts.map(|s| s.engine.core());
        if game.player.game_key(core, dik, true) {
            game.player.game_key(core, dik, false);
            return;
        }
        let action = game.player.bind_of_key(core, dik);
        if action == "quick_save" {
            if !game.player.actor_status().dead {
                queued = Some(UiCommand::SaveGame("quicksave".to_owned()));
                if let Some(core) = core.filter(|c| c.has_game_ui()) {
                    core.game_ui().add_custom_static("game_saved", true);
                }
            }
        } else if action == "quick_load" {
            queued = Some(UiCommand::LoadLastSave);
        } else if dik == 0x01
            && let Some(core) = core
        {
            game.player.release_weapon(Some(core));
            core.execute_console("main_menu on");
        }
    }
    if let Some(cmd) = queued {
        world.write_message(QueueUiCommand(cmd));
    }
}

/// The actor's frame and the weapon's (`UpdateActor`).
#[allow(clippy::too_many_arguments)]
fn update_actor(
    time: Res<Time>,
    paused: Option<Res<GamePaused>>,
    game_ui: Option<Res<GameUiState>>,
    game: Option<NonSend<Game>>,
    mut frame: ResMut<WeaponFrame>,
    mut players: Query<(&mut Player, &Transform)>,
    cameras: Query<&Projection, (With<Camera3d>, With<LevelPart>)>,
    mut sounds: MessageWriter<PlaySound>,
    scripts: Option<NonSend<Scripts>>,
) {
    let (Some(game), Ok((mut player, place))) = (game, players.single_mut()) else {
        return;
    };
    if paused.is_some_and(|p| p.0) {
        frame.0.shots.clear();
        frame.0.sounds.clear();
        frame.0.thrown.clear();
        frame.0.detector_beep = None;
        frame.0.detector_flash = 0.0;
        frame.0.shot = false;
        frame.0.recoil_pitch = 0.0;
        frame.0.recoil_yaw = 0.0;
        return;
    }
    // The game's scripts, when they run, have the player's game too.
    let core = scripts.as_deref().map(|scripts| scripts.engine.core());
    let dt = time.delta_secs();
    if player.rules.waiting || dt <= 0.0 {
        frame.0 = WeaponFrameOut::default();
        return;
    }
    let game = &game.player;
    let xray = |bevy: Vec3| space::xray_position(bevy);

    let [x, y, z] = player.rules.velocity;
    let moving = x.hypot(z) > MOVING;
    let motion = ActorMotion {
        moving,
        // X-Ray's normal pace is the run (accel); walking is held.
        running: true,
        sprinting: moving && player.rules.is_sprinting(),
        jumped: player.rules.take_jumped(),
    };
    let feet = place.translation - Vec3::Y * player.rules.half_height();
    game.update_actor(core, dt, xray(feet), player.rules.yaw, motion);
    if let Some(core) = core {
        for hit in core.take_actor_hits() {
            game.hit_actor(Some(core), &hit);
        }
    }
    let status = game.actor_status();
    let dialog_open = game_ui.is_some_and(|ui| ui.dialog_open);
    player
        .rules
        .set_movement_limits(status.cant_walk || dialog_open, status.cant_sprint);
    // Dead: the view sinks, and `game_ui` opens the game's menu after a pause.
    player.rules.set_dead(status.dead);

    // The weapon in hand: the trigger, the shots, the hands, the recoil
    // (X-Ray's CWeapon with player_hud).
    let eye = place.translation + Vec3::Y * player.rules.eye_above_middle();
    let shooter = ShooterMotion {
        velocity: (x * x + y * y + z * z).sqrt(),
        angular_velocity: player.rules.angular_velocity.to_radians(),
        crouch: player.rules.crouched,
        accelerated: motion.running || motion.sprinting,
    };
    let view_fov = cameras
        .iter()
        .find_map(|projection| match projection {
            Projection::Perspective(perspective) => Some(perspective.fov.to_degrees()),
            _ => None,
        })
        .unwrap_or(0.0);
    let out = game.update_weapon(core, dt, xray(eye), player.rules.view(), shooter, view_fov);
    for sound in &out.sounds {
        // The player's own weapon: in the head.
        sounds.write(PlaySound {
            sound: sound.file.clone(),
            at: None,
            volume: sound.volume,
            pitch: 1.0,
            looped: false,
            parent: None,
            distances: None,
        });
    }
    if let Some((beep_sound, pitch)) = &out.detector_beep {
        sounds.write(PlaySound {
            sound: beep_sound.clone(),
            at: None,
            volume: 1.0,
            pitch: *pitch,
            looped: false,
            parent: None,
            distances: None,
        });
    }
    if out.recoil_pitch != 0.0 || out.recoil_yaw != 0.0 {
        player.rules.recoil(out.recoil_pitch, out.recoil_yaw);
    }
    // Zoomed: X-Ray's field of view is vertical, the player's across.
    player.rules.zoom_fov = if out.zoom_fov > 0.0 {
        let aspect = cameras
            .iter()
            .find_map(|projection| match projection {
                Projection::Perspective(perspective) => Some(perspective.aspect_ratio),
                _ => None,
            })
            .unwrap_or(16.0 / 9.0);
        rules::horizontal_fov(out.zoom_fov, aspect)
    } else {
        0.0
    };
    frame.0 = out;
}

/// The game played without a window.
#[cfg(test)]
mod tests;
