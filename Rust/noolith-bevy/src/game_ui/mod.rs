//! The games' own UI in Bevy: the HUD, inventory, PDA, talk, trade, dead-body
//! and stash search, tutorials, saved games and scripted main menu. The port
//! of `SNoolithGameUi` and `UNoolithGameUiSubsystem` (NoolithGameUi.cpp, on the
//! `unreal-last` branch).
//!
//! Each frame [`tick_game_ui`] feeds mouse and keyboard input to the UI core
//! (`1024x768` UI space), steps `ui_frame`, streams any active `.ogm` videos,
//! plays UI sounds and main-menu music, pauses the level while the game's menu
//! or a tutorial pause is up, and packs the resulting [`DrawQuad`] list into
//! [`GameUiDrawList`] for [`render`] to draw over the active camera.

pub mod render;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use avian3d::prelude::{Physics, PhysicsTime};
use bevy::ecs::system::SystemParam;
use bevy::input::ButtonState;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use bevy::window::{CursorMoved, PrimaryWindow};

use noolith_data::game::combat::Difficulty;
use noolith_data::saved_game::{SavedGame, last_saved_game, saved_game_extension};
use noolith_data::ui::core::{BASE_HEIGHT, BASE_WIDTH};
use noolith_game::game_ui::{
    DeathMenuTimer, MenuMusic, USE_REACH, UiCommand, UsableTarget, new_game_level, now_timestamp,
    saves_dir_for, usable_in_view,
};
use noolith_game::games::list_levels;
use noolith_game::sound::sound_file;
use noolith_script::player::PlayerGame;

use crate::console::ConsoleState;
use crate::environment::LevelEnvironment;
use crate::game::{self, Game, GameFrame};
use crate::game_menu::GameMenu;
use crate::items::ItemsFrame;
use crate::loading::LevelChoice;
use crate::people::People;
use crate::player::Player;
use crate::scripts::{self, Scripts};
use crate::shell::Shell;
use crate::sound::{ActiveSoundGame, PlaySound, SoundOf};
use crate::test_run::{TestRun, TestSequence, is_unattended};
use crate::{AppState, keys, space};

use render::{GameUiDrawList, UiTextures};

/// Whether the running level is paused (by the game's pause menu, Noolith's
/// settings menu, or a tutorial's `Device.Pause`).
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GamePaused(pub bool);

/// Snapshot of what the game's UI is showing this frame, read by `player.rs`,
/// `game.rs` and `menu.rs`.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameUiState {
    pub menu_active: bool,
    pub dialog_open: bool,
    pub captures_input: bool,
    pub needs_cursor: bool,
}

/// Restored state of a saved game being loaded into `AppState::Playing`.
#[derive(Resource, Clone, Debug)]
pub struct LoadedSave {
    /// Player feet in Bevy metres.
    pub feet: Vec3,
    /// Heading in X-Ray radians.
    pub yaw: f32,
    /// Pitch in X-Ray radians.
    pub pitch: f32,
    /// X-Ray game time in milliseconds.
    pub game_time: u64,
    /// Seconds since midnight.
    pub time_of_day: f32,
    pub weather: String,
    pub difficulty: i32,
    /// `SavedGame` v2 script engine and A-Life snapshot JSON (empty for v1 saves).
    pub engine: String,
}

/// Opens a converted game's own scripted `MAIN_MNU` from Noolith's Play page.
#[derive(Message, Clone, Debug)]
pub struct OpenGameMainMenu {
    pub game: String,
    pub game_dir: PathBuf,
}

/// Queues a [`UiCommand`] from key bindings (`quick_save`, `quick_load`) or
/// tests to run alongside console commands.
#[derive(Message, Clone, Debug)]
pub struct QueueUiCommand(pub UiCommand);

/// Runs pending console / save / load / new-game commands before the frame's
/// movement, scripts and actor systems.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct GameUiCommands;

#[derive(Resource, Default)]
struct UiRuntime {
    held_keys: BTreeSet<i32>,
    music: MenuMusic,
    music_owner: Option<(Entity, f64)>,
    death: DeathMenuTimer,
}

pub struct GameUiPlugin;

impl Plugin for GameUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(render::GameUiRenderPlugin)
            .init_resource::<GamePaused>()
            .init_resource::<GameUiState>()
            .init_resource::<UiRuntime>()
            .add_message::<OpenGameMainMenu>()
            .add_message::<QueueUiCommand>()
            .add_systems(
                Update,
                open_game_main_menu
                    .before(tick_game_ui)
                    .run_if(in_state(AppState::Menu)),
            )
            .add_systems(
                Update,
                try_use_target
                    .after(GameFrame)
                    .before(ItemsFrame)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(
                Update,
                (tick_game_ui, run_pending_commands.in_set(GameUiCommands))
                    .chain()
                    .after(ItemsFrame)
                    .run_if(|state: Res<State<AppState>>| {
                        matches!(state.get(), AppState::Menu | AppState::Playing)
                    }),
            )
            .add_systems(OnExit(AppState::Menu), cleanup_menu_ui)
            .add_systems(OnExit(AppState::Playing), cleanup_playing_ui);
    }
}

fn difficulty_from_id(id: i32) -> Difficulty {
    match id.clamp(0, 3) {
        0 => Difficulty::Novice,
        1 => Difficulty::Stalker,
        2 => Difficulty::Veteran,
        _ => Difficulty::Master,
    }
}

fn sanitize_save_name(raw: &str, ext: &str) -> Option<String> {
    let trimmed = raw.trim();
    let stripped = if trimmed.len() > ext.len()
        && trimmed.is_char_boundary(trimmed.len() - ext.len())
        && trimmed[trimmed.len() - ext.len()..].eq_ignore_ascii_case(ext)
    {
        trimmed[..trimmed.len() - ext.len()].trim()
    } else {
        trimmed
    };
    if stripped.is_empty()
        || stripped == "."
        || stripped == ".."
        || stripped.contains('/')
        || stripped.contains('\\')
    {
        return None;
    }
    let cleaned: String = stripped
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim_end_matches(['.', ' ']).trim();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        None
    } else {
        Some(cleaned.to_owned())
    }
}

fn despawn_music_owner(world: &mut World) {
    let owner = world.resource_mut::<UiRuntime>().music_owner.take();
    if let Some((entity, _)) = owner
        && world.entities().contains(entity)
    {
        world.despawn(entity);
    }
}

/// Opens a game's scripted `MAIN_MNU` on Noolith's launcher (`AppState::Menu`).
fn open_game_main_menu(world: &mut World) {
    let request = world
        .resource_mut::<Messages<OpenGameMainMenu>>()
        .drain()
        .last();
    let Some(request) = request else {
        return;
    };

    despawn_music_owner(world);
    {
        let mut runtime = world.resource_mut::<UiRuntime>();
        runtime.held_keys.clear();
        runtime.music.reset();
        runtime.death.reset();
    }
    world.resource_mut::<ActiveSoundGame>().0 = Some(request.game_dir.clone());
    world
        .resource_mut::<UiTextures>()
        .set_game_dir(Some(&request.game_dir));

    if !scripts::open_for_menu(world, &request.game, &request.game_dir) {
        if let Some(shell) = world.get_resource::<Shell>() {
            shell.report(
                &format!(
                    "Noolith: {} couldn't start its scripts for the main menu.",
                    request.game
                ),
                true,
            );
        }
        world.resource_mut::<ActiveSoundGame>().0 = None;
        return;
    }

    let opened = world
        .get_non_send::<Scripts>()
        .is_some_and(|scripts| scripts.engine.activate_main_menu(true));
    if !opened {
        if let Some(shell) = world.get_resource::<Shell>() {
            shell.report(
                &format!("Noolith: {} couldn't open its main menu.", request.game),
                true,
            );
        }
        scripts::stop_scripts(world);
        world.resource_mut::<ActiveSoundGame>().0 = None;
        return;
    }

    let needs_cursor = world
        .get_non_send::<Scripts>()
        .is_none_or(|scripts| scripts.engine.ui_needs_cursor());
    *world.resource_mut::<GameUiState>() = GameUiState {
        menu_active: true,
        dialog_open: false,
        captures_input: true,
        needs_cursor,
    };
}

fn active_game_context(world: &World) -> Option<(String, PathBuf, PathBuf)> {
    if let Some(scripts) = world.get_non_send::<Scripts>() {
        return Some((
            scripts.game().to_owned(),
            scripts.game_dir().to_path_buf(),
            scripts.saves_dir().to_path_buf(),
        ));
    }
    let choice = world.get_resource::<LevelChoice>()?;
    let settings_path = world
        .get_resource::<Shell>()
        .and_then(|shell| shell.settings_path());
    let saves = saves_dir_for(settings_path, &choice.game_dir, &choice.game);
    Some((choice.game.clone(), choice.game_dir.clone(), saves))
}

fn save_current_game(world: &mut World, game: &str, saves_dir: &Path, raw_name: &str) {
    if *world.resource::<State<AppState>>().get() != AppState::Playing {
        return;
    }
    let ext = saved_game_extension(game);
    let Some(name) = sanitize_save_name(raw_name, ext) else {
        return;
    };
    let Some(choice) = world.get_resource::<LevelChoice>().cloned() else {
        return;
    };
    let player_pose = {
        let mut players = world.query::<(&Player, &Transform)>();
        players.single(world).ok().map(|(player, place)| {
            let feet = place.translation - Vec3::Y * player.rules.half_height();
            (
                space::unreal_position(feet),
                player.rules.yaw.to_degrees(),
                player.rules.pitch.to_degrees(),
            )
        })
    };
    let Some((unreal_pos, yaw_deg, pitch_deg)) = player_pose else {
        return;
    };

    let (time_of_day, weather) = match world.get_resource::<LevelEnvironment>() {
        Some(env) => (f64::from(env.time()), env.weather_name().to_owned()),
        None => (9.0 * 3600.0, String::new()),
    };
    let (game_time, difficulty, engine_json) = match world.get_non_send::<Scripts>() {
        Some(scripts) => (
            scripts.engine.host().game_time(),
            scripts.engine.game_difficulty(),
            scripts.engine.save_engine_json(),
        ),
        None => (
            noolith_script::game_time::generate_time(2012, 6, 1, 0, 0, 0, 0)
                + (time_of_day * 1000.0) as u64,
            1,
            String::new(),
        ),
    };
    let (actor, actor_health, world_items) = match world.get_non_send::<Game>() {
        Some(game_res) => (
            game_res.player.actor_json(),
            f64::from(game_res.player.actor_status().health),
            game_res.player.world_json(),
        ),
        None => (String::new(), 1.0, String::new()),
    };

    let saved = SavedGame {
        version: if engine_json.is_empty() { 1 } else { 2 },
        game: choice.game.clone(),
        level: choice.level.clone(),
        position: [
            f64::from(unreal_pos[0]),
            f64::from(unreal_pos[1]),
            f64::from(unreal_pos[2]),
        ],
        yaw: f64::from(yaw_deg),
        pitch: f64::from(pitch_deg),
        game_time,
        time_of_day,
        weather,
        difficulty,
        actor_health,
        real_time: now_timestamp(),
        actor,
        world: world_items,
        engine: engine_json,
    };

    if let Err(error) = std::fs::create_dir_all(saves_dir) {
        warn!("Noolith: can't create {}: {error}", saves_dir.display());
        return;
    }
    let path = saves_dir.join(format!("{name}{ext}"));
    if saved.write(&path) {
        info!("Noolith: saved {name} ({})", choice.level);
    } else if let Some(shell) = world.get_resource::<Shell>() {
        shell.report(&format!("Noolith: couldn't write save {name}."), true);
    }
}

fn load_saved_game(
    world: &mut World,
    game: &str,
    game_dir: &Path,
    saves_dir: &Path,
    raw_name: &str,
) {
    let ext = saved_game_extension(game);
    let Some(name) = sanitize_save_name(raw_name, ext) else {
        return;
    };
    let path = saves_dir.join(format!("{name}{ext}"));
    let mut saved = SavedGame::default();
    if !saved.read(&path) {
        if let Some(shell) = world.get_resource::<Shell>() {
            shell.report(&format!("Noolith: can't read saved game {name}."), true);
        } else {
            warn!("Noolith: can't read saved game {}", path.display());
        }
        return;
    }

    let target_game = if saved.game.is_empty() {
        game.to_owned()
    } else {
        saved.game.clone()
    };
    let target_dir = if target_game == game {
        game_dir.to_path_buf()
    } else if let Some(shell) = world.get_resource::<Shell>() {
        shell.game_dir(&target_game)
    } else {
        game_dir.to_path_buf()
    };

    despawn_music_owner(world);
    scripts::stop_scripts(world);
    game::ensure_game(world, &target_dir);
    if let Some(game_res) = world.get_non_send::<Game>() {
        game_res
            .player
            .set_difficulty(difficulty_from_id(saved.difficulty));
        if saved.actor.is_empty() {
            game_res.player.new_game_actor(None);
        } else {
            game_res.player.set_actor_json(None, &saved.actor);
        }
        game_res.player.set_world_json(&saved.world);
        game_res.player.set_world_level(&saved.level);
    }

    let feet = space::position([
        saved.position[0] as f32,
        saved.position[1] as f32,
        saved.position[2] as f32,
    ]);
    world.insert_resource(LoadedSave {
        feet,
        yaw: (saved.yaw as f32).to_radians(),
        pitch: (saved.pitch as f32).to_radians(),
        game_time: saved.game_time,
        time_of_day: saved.time_of_day as f32,
        weather: saved.weather,
        difficulty: saved.difficulty,
        engine: saved.engine,
    });
    world.insert_resource(LevelChoice {
        game: target_game,
        game_dir: target_dir,
        level: saved.level.clone(),
    });
    world.resource_mut::<UiRuntime>().death.reset();
    world
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Loading);
    info!("Noolith: loading {name} ({})", saved.level);
}

fn start_new_game(world: &mut World, game: &str, game_dir: &Path) {
    let mut level = new_game_level(game).to_owned();
    if !game_dir.join("levels").join(&level).exists()
        && let Some(shell) = world.get_resource::<Shell>()
        && let Some((_, first)) = list_levels(&shell.data_root)
            .into_iter()
            .find(|(g, _)| g == game)
    {
        level = first;
    }

    despawn_music_owner(world);
    let difficulty = world
        .get_non_send::<Scripts>()
        .map(|scripts| scripts.engine.game_difficulty());
    scripts::stop_scripts(world);
    game::ensure_game(world, game_dir);
    if let Some(game_res) = world.get_non_send::<Game>() {
        if let Some(d) = difficulty {
            game_res.player.set_difficulty(difficulty_from_id(d));
        }
        game_res.player.new_game_actor(None);
    }
    world.remove_resource::<LoadedSave>();
    world.insert_resource(LevelChoice {
        game: game.to_owned(),
        game_dir: game_dir.to_path_buf(),
        level: level.clone(),
    });
    world.resource_mut::<UiRuntime>().death.reset();
    world
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Loading);
    info!("Noolith: starting a new game on {game} / {level}");
}

/// Executes queued console and key commands (`UNoolithGameUiSubsystem::RunPending`).
fn run_pending_commands(world: &mut World) {
    let mut pending = Vec::new();
    if let Some(scripts) = world.get_non_send::<Scripts>() {
        pending.extend(scripts.take_commands());
    }
    pending.extend(
        world
            .resource_mut::<Messages<QueueUiCommand>>()
            .drain()
            .map(|queued| queued.0),
    );
    if pending.is_empty() {
        return;
    }

    for command in pending {
        match command {
            UiCommand::Ignored => {}
            UiCommand::NewGame => {
                if let Some((game, game_dir, _)) = active_game_context(world) {
                    start_new_game(world, &game, &game_dir);
                }
            }
            UiCommand::SaveGame(name) => {
                if let Some((game, _, saves_dir)) = active_game_context(world) {
                    save_current_game(world, &game, &saves_dir, &name);
                }
            }
            UiCommand::LoadGame(name) => {
                if let Some((game, game_dir, saves_dir)) = active_game_context(world) {
                    load_saved_game(world, &game, &game_dir, &saves_dir, &name);
                }
            }
            UiCommand::LoadLastSave => {
                let Some((game, game_dir, saves_dir)) = active_game_context(world) else {
                    continue;
                };
                let ext = saved_game_extension(&game);
                let latest = last_saved_game(&saves_dir, ext);
                if latest.is_empty() {
                    if let Some(shell) = world.get_resource::<Shell>() {
                        shell.report("Noolith: no saved game to load.", true);
                    }
                } else {
                    load_saved_game(world, &game, &game_dir, &saves_dir, &latest);
                }
            }
            UiCommand::QuitToLauncher => {
                despawn_music_owner(world);
                if *world.resource::<State<AppState>>().get() == AppState::Playing {
                    if let Some(scripts) = world.get_non_send::<Scripts>() {
                        scripts.engine.activate_main_menu(false);
                    }
                    world
                        .resource_mut::<NextState<AppState>>()
                        .set(AppState::Menu);
                } else {
                    scripts::stop_scripts(world);
                    world.resource_mut::<ActiveSoundGame>().0 = None;
                    world.resource_mut::<GameUiDrawList>().clear();
                    *world.resource_mut::<GameUiState>() = GameUiState::default();
                }
            }
        }
    }
}

fn target_looked_at(
    player: &Player,
    place: &Transform,
    people: Option<&People>,
    scripts: &Scripts,
) -> u16 {
    if player.rules.waiting || scripts.engine.alife().is_none() {
        return 0xFFFF;
    }
    let eye = space::xray_position(place.translation + Vec3::Y * player.rules.eye_above_middle());
    let view = player.rules.view();
    let creatures = people
        .map(People::usable_targets)
        .unwrap_or_default()
        .into_iter();
    let props = scripts
        .engine
        .usable_level_objects()
        .into_iter()
        .map(|(id, position)| UsableTarget {
            id,
            position,
            creature: false,
        });
    usable_in_view(eye, view, USE_REACH, creatures.chain(props))
}

/// Before `items.rs` consumes `kUSE` to pick up an item on the floor, lets the
/// player talk to a person, search a body or stash box, or use a scripted
/// object (`CActor::ActorUse`).
fn try_use_target(
    game: Option<NonSend<Game>>,
    scripts: Option<NonSend<Scripts>>,
    people: Option<Res<People>>,
    players: Query<(&Player, &Transform)>,
) {
    let (Some(game), Some(scripts), Ok((player, place))) = (game, scripts, players.single()) else {
        return;
    };
    if !game.player.peek_use_request() || game.player.actor_status().dead {
        return;
    }
    let looked_at = target_looked_at(player, place, people.as_deref(), &scripts);
    if looked_at == 0xFFFF {
        return;
    }
    let core = scripts.engine.core();
    if core.start_talk(looked_at) || core.start_search(looked_at) || core.use_object(looked_at) {
        game.player.take_use_request();
    }
}

fn sync_physics_pause(physics_time: &mut Option<ResMut<Time<Physics>>>, paused: bool) {
    let Some(clock) = physics_time.as_deref_mut() else {
        return;
    };
    if paused && !clock.is_paused() {
        clock.pause();
    } else if !paused && clock.is_paused() {
        clock.unpause();
    }
}

#[allow(clippy::too_many_arguments)]
fn update_menu_music(
    commands: &mut Commands,
    runtime: &mut UiRuntime,
    scripts: &Scripts,
    shell: Option<&Shell>,
    now_secs: f64,
    playing_sounds: &Query<&SoundOf>,
    sounds: &mut MessageWriter<PlaySound>,
) {
    if let Some((owner, started_at)) = runtime.music_owner {
        let still_playing =
            now_secs - started_at < 0.3 || playing_sounds.iter().any(|of| of.0 == owner);
        if still_playing {
            return;
        }
        commands.entity(owner).despawn();
        runtime.music_owner = None;
    }
    if runtime.music.is_exhausted() {
        return;
    }
    let (tracks, random) = scripts.engine.menu_music();
    if tracks.is_empty() {
        return;
    }
    let game_dir = scripts.game_dir();
    let volume = shell.map_or(1.0, |s| s.settings.get("noolith.MusicVolume"));
    if volume <= 0.0 {
        return;
    }
    for _ in 0..tracks.len() {
        let Some(track) = runtime.music.next_track(&tracks, random) else {
            return;
        };
        let single = game_dir.join(sound_file(track)).is_file();
        let left = format!("{track}_l");
        let right = format!("{track}_r");
        let split = !single
            && game_dir.join(sound_file(&left)).is_file()
            && game_dir.join(sound_file(&right)).is_file();
        if !single && !split {
            continue;
        }
        let owner = commands.spawn_empty().id();
        runtime.music_owner = Some((owner, now_secs));
        if single {
            sounds.write(PlaySound {
                sound: track.to_owned(),
                at: None,
                volume,
                pitch: 1.0,
                looped: false,
                parent: Some(owner),
                distances: None,
            });
        } else {
            for channel in [left, right] {
                sounds.write(PlaySound {
                    sound: channel,
                    at: None,
                    volume: volume * 0.7,
                    pitch: 1.0,
                    looped: false,
                    parent: Some(owner),
                    distances: None,
                });
            }
        }
        return;
    }
    runtime.music.mark_missing();
}

#[derive(SystemParam)]
struct UiInputParams<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cursor_moved: MessageReader<'w, 's, CursorMoved>,
    mouse_buttons: Res<'w, ButtonInput<MouseButton>>,
    mouse_wheel: MessageReader<'w, 's, MouseWheel>,
    keyboard_events: MessageReader<'w, 's, KeyboardInput>,
}

#[derive(SystemParam)]
struct UiOutputParams<'w, 's> {
    playing_sounds: Query<'w, 's, &'static SoundOf>,
    sounds: MessageWriter<'w, PlaySound>,
    ui_textures: ResMut<'w, UiTextures>,
    images: ResMut<'w, Assets<Image>>,
    draw_list: ResMut<'w, GameUiDrawList>,
    ui_state: ResMut<'w, GameUiState>,
    paused: ResMut<'w, GamePaused>,
    physics_time: Option<ResMut<'w, Time<Physics>>>,
    active_sound_game: ResMut<'w, ActiveSoundGame>,
    runtime: ResMut<'w, UiRuntime>,
}

/// Steps the game's UI, feeds its input, plays its sounds and builds its draw
/// list (`UNoolithGameUiSubsystem::Tick`).
#[allow(clippy::too_many_arguments)]
fn tick_game_ui(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<AppState>>,
    shell: Option<Res<Shell>>,
    game_menu: Res<GameMenu>,
    console: Option<Res<ConsoleState>>,
    test: Option<Res<TestRun>>,
    test_seq: Option<Res<TestSequence>>,
    game: Option<NonSend<Game>>,
    scripts: Option<NonSend<Scripts>>,
    people: Option<Res<People>>,
    players: Query<(&Player, &Transform)>,
    mut inputs: UiInputParams,
    mut out: UiOutputParams,
) {
    // Keep message readers drained even when no scripted UI is open.
    let latest_cursor = inputs.cursor_moved.read().last().map(|ev| ev.position);
    let wheel_delta: f32 = inputs.mouse_wheel.read().map(|ev| ev.y).sum();
    let key_events: Vec<KeyboardInput> = inputs.keyboard_events.read().cloned().collect();

    let in_playing = *state.get() == AppState::Playing;
    let Some(scripts) = scripts else {
        let now_paused = in_playing && game_menu.open;
        out.paused.set_if_neq(GamePaused(now_paused));
        sync_physics_pause(&mut out.physics_time, now_paused);
        if let Some((owner, _)) = out.runtime.music_owner.take() {
            commands.entity(owner).despawn();
        }
        out.runtime.held_keys.clear();
        out.draw_list.clear();
        out.ui_state.set_if_neq(GameUiState::default());
        return;
    };

    let core = scripts.engine.core();
    out.ui_textures.set_game_dir(Some(scripts.game_dir()));
    if out.active_sound_game.0.as_deref() != Some(scripts.game_dir()) {
        out.active_sound_game.0 = Some(scripts.game_dir().to_path_buf());
    }

    if let Some(game) = game.as_deref()
        && core.is_game_ui_active() != in_playing
    {
        game.player.set_game_ui_active(core, in_playing);
    }

    let mut menu_active = core.is_main_menu_active();
    if in_playing && let Some(game) = game.as_deref() {
        let status = game.player.actor_status();
        if out
            .runtime
            .death
            .update(status.dead, menu_active, time.delta_secs())
        {
            game.player.release_weapon(Some(core));
            core.execute_console("main_menu on");
            menu_active = core.is_main_menu_active();
        }
        if !menu_active
            && !status.dead
            && let Ok((player, place)) = players.single()
        {
            let looked_at = target_looked_at(player, place, people.as_deref(), &scripts);
            game.player.show_use_tip(core, looked_at);
        }
    }

    // On the launcher, closing the game's main menu ("Quit to Windows" or
    // Escape on an unstarted menu) returns to Noolith's launcher.
    if !in_playing && !menu_active {
        if let Some((owner, _)) = out.runtime.music_owner.take() {
            commands.entity(owner).despawn();
        }
        out.runtime.music.reset();
        out.runtime.held_keys.clear();
        out.active_sound_game.0 = None;
        out.draw_list.clear();
        out.ui_state.set_if_neq(GameUiState::default());
        return;
    }

    let dialog_open = in_playing && !menu_active && PlayerGame::is_game_dialog_open(core);
    let captures_input = menu_active || dialog_open;

    // Input to the game's UI (`1024x768`), unless Noolith's settings overlay,
    // the developer console, or an unattended test run is active.
    if !game_menu.open
        && !console.is_some_and(|c| c.open)
        && !is_unattended(test.as_deref(), test_seq.as_deref())
    {
        let window = inputs.windows.single().ok();
        let to_ui = |pos: Vec2| -> Option<(f32, f32)> {
            let win = window?;
            let (w, h) = (win.width(), win.height());
            (w > 0.0 && h > 0.0).then_some((pos.x * BASE_WIDTH / w, pos.y * BASE_HEIGHT / h))
        };

        if let Some(pos) = latest_cursor
            && let Some((ux, uy)) = to_ui(pos)
        {
            core.ui_mouse_move(ux, uy);
        }

        if captures_input {
            let cursor_now = window.and_then(Window::cursor_position).and_then(to_ui);
            for (button, code) in [
                (MouseButton::Left, 0),
                (MouseButton::Right, 1),
                (MouseButton::Middle, 2),
            ] {
                if inputs.mouse_buttons.just_pressed(button) {
                    if let Some((ux, uy)) = cursor_now {
                        core.ui_mouse_move(ux, uy);
                    }
                    core.ui_mouse_button(code, true);
                }
                if inputs.mouse_buttons.just_released(button) {
                    if let Some((ux, uy)) = cursor_now {
                        core.ui_mouse_move(ux, uy);
                    }
                    core.ui_mouse_button(code, false);
                }
            }
            if wheel_delta != 0.0 {
                core.ui_mouse_wheel(wheel_delta);
            }
            for ev in &key_events {
                let dik = keys::dik_of_key(ev.key_code);
                match ev.state {
                    ButtonState::Pressed => {
                        if !ev.repeat && dik != 0 {
                            out.runtime.held_keys.insert(dik);
                            core.ui_key(dik, true);
                        }
                        if let Some(ref text) = ev.text {
                            let printable: String =
                                text.chars().filter(|c| !c.is_control()).collect();
                            if !printable.is_empty() {
                                core.ui_text_input(&printable);
                            }
                        }
                    }
                    ButtonState::Released => {
                        if dik != 0 {
                            out.runtime.held_keys.remove(&dik);
                            core.ui_key(dik, false);
                        }
                    }
                }
            }
            let held: Vec<i32> = out.runtime.held_keys.iter().copied().collect();
            for dik in held {
                core.ui_key_hold(dik);
            }
        } else {
            out.runtime.held_keys.clear();
            if core.has_active_tutorial() {
                for ev in &key_events {
                    if ev.state == ButtonState::Pressed && !ev.repeat {
                        let dik = keys::dik_of_key(ev.key_code);
                        if dik != 0 {
                            core.tutorial_key(dik);
                        }
                    }
                }
            }
        }
    } else {
        out.runtime.held_keys.clear();
    }

    let now_secs = time.elapsed_secs_f64();
    let time_ms = (now_secs * 1000.0) as u32;
    core.ui_frame(time_ms);

    // `ui_frame` or input may have opened or closed the main menu / dialogs.
    let menu_active = core.is_main_menu_active();
    let dialog_open = in_playing && !menu_active && PlayerGame::is_game_dialog_open(core);
    let captures_input = menu_active || dialog_open;
    let needs_cursor = core.ui_needs_cursor();

    scripts.set_paused_by_menu(in_playing && menu_active);
    let now_paused = in_playing && (menu_active || scripts.is_script_paused() || game_menu.open);
    out.paused.set_if_neq(GamePaused(now_paused));
    sync_physics_pause(&mut out.physics_time, now_paused);

    if menu_active {
        update_menu_music(
            &mut commands,
            &mut out.runtime,
            &scripts,
            shell.as_deref(),
            now_secs,
            &out.playing_sounds,
            &mut out.sounds,
        );
    } else {
        if let Some((owner, _)) = out.runtime.music_owner.take() {
            commands.entity(owner).despawn();
        }
        out.runtime.music.reset();
    }

    let ui_volume = shell
        .as_deref()
        .map_or(1.0, |s| s.settings.get("noolith.SoundVolume"));
    for sound in scripts.take_ui_sounds() {
        out.sounds.write(PlaySound {
            sound,
            at: None,
            volume: ui_volume,
            pitch: 1.0,
            looped: false,
            parent: None,
            distances: None,
        });
    }

    let tutorial_video = core
        .tutorial_progress()
        .map(|(_, video)| video)
        .filter(|video| !video.is_empty());
    if core.has_ui_context() {
        let context = core.ui_context();
        let quads = &context.borrow().draw.quads;
        out.ui_textures.build_draw_list(
            quads,
            now_secs,
            tutorial_video.as_deref(),
            &mut out.images,
            &mut out.draw_list,
        );
    } else {
        out.draw_list.clear();
    }

    out.ui_state.set_if_neq(GameUiState {
        menu_active,
        dialog_open,
        captures_input,
        needs_cursor,
    });
}

fn cleanup_menu_ui(
    mut commands: Commands,
    mut runtime: ResMut<UiRuntime>,
    mut draw_list: ResMut<GameUiDrawList>,
    mut ui_state: ResMut<GameUiState>,
    mut active_sound_game: ResMut<ActiveSoundGame>,
) {
    if let Some((owner, _)) = runtime.music_owner.take() {
        commands.entity(owner).despawn();
    }
    runtime.music.reset();
    runtime.held_keys.clear();
    active_sound_game.0 = None;
    draw_list.clear();
    *ui_state = GameUiState::default();
}

#[allow(clippy::too_many_arguments)]
fn cleanup_playing_ui(
    mut commands: Commands,
    game: Option<NonSend<Game>>,
    scripts: Option<NonSend<Scripts>>,
    mut runtime: ResMut<UiRuntime>,
    mut draw_list: ResMut<GameUiDrawList>,
    mut ui_state: ResMut<GameUiState>,
    mut paused: ResMut<GamePaused>,
    mut physics_time: Option<ResMut<Time<Physics>>>,
    mut active_sound_game: ResMut<ActiveSoundGame>,
) {
    if let (Some(game), Some(scripts)) = (game, scripts) {
        game.player.set_game_ui_active(scripts.engine.core(), false);
    }
    if let Some((owner, _)) = runtime.music_owner.take() {
        commands.entity(owner).despawn();
    }
    runtime.music.reset();
    runtime.held_keys.clear();
    runtime.death.reset();
    active_sound_game.0 = None;
    draw_list.clear();
    *ui_state = GameUiState::default();
    *paused = GamePaused(false);
    sync_physics_pause(&mut physics_time, false);
}

#[cfg(test)]
mod tests;
