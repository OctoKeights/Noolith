//! The game's scripts in the level and on its main menu: the script engine for
//! the game being played, a new game started on it when a level is entered, and
//! the actor's binder run every frame where the player is. The port of
//! `UNoolithScriptSubsystem` (NoolithScripting.cpp) and the host side of
//! `UNoolithGameUiSubsystem` (NoolithGameUi.cpp), on the `unreal-last` branch.
//!
//! The engine is the core's (`noolith_script`), its host the core's
//! [`GameHost`]: the files, the scripts' clock and the game's time. What the
//! host asks of the front end is answered here, through a [`Front`] the
//! systems share with it: the camera, the weathers, the sounds, `user.ltx`,
//! the saved-games folder, pause state and console commands.
//!
//! As X-Ray does when it loads a level, every level entered starts the
//! scripts from the beginning: a new engine, the game's scripts loaded, a new
//! game made from all.spawn, the player's game handed to it, and the actor's
//! object spawned where the player stands. Opening a game's own main menu from
//! Noolith's launcher (`open_for_menu`) starts the scripts without a level or
//! `all.spawn`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use noolith_data::file_io::write_file_atomic;
use noolith_game::game_ui::{UiCommand, parse_console_command, saves_dir_for, user_config_path};
use noolith_script::alife::ALifeSwitch;
use noolith_script::engine::{Engine, FrameInfo, Host, LogLevel, SoundPlay};
use noolith_script::exports_world::LevelChange;
use noolith_script::game_host::{GameClock, GameHost};
use noolith_script::game_object::ObjectSpawn;

use crate::environment::LevelEnvironment;
use crate::game::{self, Game, GameFrame};
use crate::game_ui::{GamePaused, LoadedSave};
use crate::level::LevelPart;
use crate::loading::LevelChoice;
use crate::particles::ParticleCache;
use crate::player::{Player, PlayerMoves};
use crate::script_effects::{ParticleBoard, SoundBoard};
use crate::shell::Shell;
use crate::sound::SoundFiles;
use crate::torch::PlayerTorch;
use crate::{AppState, space};

/// The actor's object id, as X-Ray's actor always has.
const ACTOR: u16 = 0;
/// How often the debug log has what A-Life holds (ms of the scripts' clock).
const ALIFE_REPORT: u32 = 30_000;

#[derive(Clone, Debug)]
enum AskedWeatherFx {
    Start(String, f32),
    Stop,
}

/// What the host asks of the front end, and what the scripts asked for.
#[derive(Default)]
pub struct Front {
    /// The view this frame.
    camera: RefCell<FrameInfo>,
    /// The game's weathers, weather effects, and the one on now.
    weathers: RefCell<Vec<String>>,
    fx_weathers: RefCell<Vec<String>>,
    weather: RefCell<String>,
    base_weather: RefCell<String>,
    /// `level.set_weather`s asked for since the last frame.
    asked_weather: RefCell<Vec<(String, bool)>>,
    /// `level.set_weather_fx` / `stop_weather_fx` calls since the last frame.
    asked_wfx: RefCell<Vec<AskedWeatherFx>>,
    /// `level.disable_input()` and `enable_input()`.
    input_enabled: Cell<Option<bool>>,
    /// `db.actor:set_actor_position` / `set_actor_direction` requests since last frame.
    actor_teleport: Cell<Option<[f32; 3]>>,
    actor_heading: Cell<Option<f32>>,
    /// `level.change_game_time` seconds added since last frame.
    added_time_seconds: Cell<f32>,
    time_factor: Cell<f32>,
    sound_volume: Cell<f32>,
    torch_on: Cell<bool>,
    asked_torch: Cell<Option<bool>>,
    wfx_playing: Cell<bool>,
    wfx_time: Cell<f32>,
    rain_factor: Cell<f32>,
    /// The scripts' sounds and particles.
    sounds: SoundBoard,
    particles: ParticleBoard,
    /// UI sounds (`ui\ui_btn_click`, ...) queued since the last frame.
    ui_sounds: RefCell<Vec<String>>,
    /// Console commands (`start`, `save`, `load`, `quit`, ...) queued since
    /// the last frame.
    commands: RefCell<Vec<UiCommand>>,
    /// `Device.Pause` from tutorials / sequences.
    script_paused: Cell<bool>,
    /// Set by `game_ui` while the game's main menu is open over a level.
    paused_by_menu: Cell<bool>,
    /// `noolith.ScriptLog`: log script `print`/`log` lines at `info!`.
    script_log: Cell<bool>,
    saves_dir: PathBuf,
    user_config: PathBuf,
}

/// The front end as the engine's host sees it.
struct BevyFront(Rc<Front>);

impl Host for BevyFront {
    fn log(&self, level: LogLevel, text: &str) {
        // What the scripts print, and the engine's own notes, are for the
        // debug log unless `noolith.ScriptLog` is on; their errors the player
        // may want to see.
        match level {
            LogLevel::Error => warn!("Noolith: scripts: {text}"),
            LogLevel::Warning => debug!("Noolith: scripts: {text}"),
            LogLevel::Info if self.0.script_log.get() => info!("Noolith: scripts: {text}"),
            LogLevel::Info | LogLevel::Detail => trace!("Noolith: scripts: {text}"),
        }
    }
    fn read_file(&self, _path: &str) -> Option<Vec<u8>> {
        None
    }
    fn list_files(&self, _folder: &str, _mask: &str) -> Vec<String> {
        Vec::new()
    }
    fn frame(&self) -> FrameInfo {
        *self.0.camera.borrow()
    }
    fn set_weather(&self, name: &str, now: bool) -> bool {
        let known = self
            .0
            .weathers
            .borrow()
            .iter()
            .any(|weather| weather.eq_ignore_ascii_case(name));
        if known {
            self.0
                .asked_weather
                .borrow_mut()
                .push((name.to_owned(), now));
            *self.0.base_weather.borrow_mut() = name.to_owned();
            if !self.0.wfx_playing.get() {
                *self.0.weather.borrow_mut() = name.to_owned();
            }
        }
        known
    }
    fn weather_name(&self) -> String {
        self.0.weather.borrow().clone()
    }
    fn set_input_enabled(&self, enabled: bool) {
        self.0.input_enabled.set(Some(enabled));
    }
    fn start_sound(&self, play: &SoundPlay) -> u32 {
        self.0.sounds.start(play)
    }
    fn update_sound(&self, handle: u32, now: &SoundPlay) {
        self.0.sounds.update(handle, now);
    }
    fn stop_sound(&self, handle: u32, _deferred: bool) {
        self.0.sounds.stop(handle);
    }
    fn sound_playing(&self, handle: u32) -> bool {
        self.0.sounds.playing(handle)
    }
    fn sound_length(&self, name: &str) -> u32 {
        self.0.sounds.length_ms(name)
    }
    fn start_particles(&self, name: &str, position: [f32; 3]) -> u32 {
        self.0.particles.start(name, position)
    }
    fn move_particles(&self, handle: u32, position: [f32; 3]) {
        self.0.particles.move_to(handle, position);
    }
    fn stop_particles(&self, handle: u32, deferred: bool) {
        self.0.particles.stop(handle, deferred);
    }
    fn remove_particles(&self, handle: u32) {
        self.0.particles.remove(handle);
    }
    fn particles_playing(&self, handle: u32) -> bool {
        self.0.particles.playing(handle)
    }
    fn particles_looped(&self, name: &str) -> bool {
        self.0.particles.looped(name)
    }
    fn play_ui_sound(&self, sound: &str) {
        if !sound.is_empty() {
            self.0.ui_sounds.borrow_mut().push(sound.to_owned());
        }
    }
    fn set_paused(&self, paused: bool) {
        self.0.script_paused.set(paused);
    }
    fn is_paused(&self) -> bool {
        self.0.script_paused.get() || self.0.paused_by_menu.get()
    }
    fn read_user_config(&self) -> Option<String> {
        std::fs::read_to_string(&self.0.user_config).ok()
    }
    fn write_user_config(&self, text: &str) {
        if let Some(parent) = self.0.user_config.parent()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            warn!("Noolith: can't create {}: {error}", parent.display());
            return;
        }
        if let Err(error) = write_file_atomic(&self.0.user_config, text.as_bytes()) {
            warn!(
                "Noolith: can't write {}: {error}",
                self.0.user_config.display()
            );
        }
    }
    fn execute_console(&self, command: &str) -> bool {
        let Some(parsed) = parse_console_command(command) else {
            return false;
        };
        if parsed != UiCommand::Ignored {
            self.0.commands.borrow_mut().push(parsed);
        }
        true
    }
    fn saves_dir(&self) -> String {
        self.0.saves_dir.to_string_lossy().replace('\\', "/")
    }
    fn set_actor_position(&self, position: [f32; 3]) {
        self.0.actor_teleport.set(Some(position));
    }
    fn set_actor_direction(&self, heading: f32) {
        self.0.actor_heading.set(Some(heading));
    }
    fn change_game_time(&self, days: u32, hours: u32, minutes: u32) {
        let added = days as f32 * 86_400.0 + hours as f32 * 3600.0 + minutes as f32 * 60.0;
        self.0
            .added_time_seconds
            .set(self.0.added_time_seconds.get() + added);
    }
    fn time_factor(&self) -> f32 {
        let f = self.0.time_factor.get();
        if f > 0.0 { f } else { 10.0 }
    }
    fn set_time_factor(&self, factor: f32) {
        self.0.time_factor.set(factor.max(0.0));
    }
    fn sound_volume(&self) -> f32 {
        self.0.sound_volume.get()
    }
    fn set_sound_volume(&self, volume: f32) {
        self.0.sound_volume.set(volume.clamp(0.0, 1.0));
    }
    fn torch_enabled(&self) -> bool {
        self.0.torch_on.get()
    }
    fn set_torch_enabled(&self, enabled: bool) {
        self.0.torch_on.set(enabled);
        self.0.asked_torch.set(Some(enabled));
    }
    fn set_weather_fx(&self, name: &str, from_time: f32) -> bool {
        if name.is_empty() || !from_time.is_finite() || from_time < 0.0 {
            return false;
        }
        let fx_list = self.0.fx_weathers.borrow();
        let ok = fx_list.is_empty() || fx_list.iter().any(|fx| fx.eq_ignore_ascii_case(name));
        drop(fx_list);
        if ok {
            self.0.wfx_playing.set(true);
            self.0.wfx_time.set(from_time);
            *self.0.weather.borrow_mut() = name.to_owned();
            self.0
                .asked_wfx
                .borrow_mut()
                .push(AskedWeatherFx::Start(name.to_owned(), from_time));
        }
        ok
    }
    fn stop_weather_fx(&self) {
        self.0.wfx_playing.set(false);
        self.0.wfx_time.set(0.0);
        *self.0.weather.borrow_mut() = self.0.base_weather.borrow().clone();
        self.0.asked_wfx.borrow_mut().push(AskedWeatherFx::Stop);
    }
    fn is_wfx_playing(&self) -> bool {
        self.0.wfx_playing.get()
    }
    fn wfx_time(&self) -> f32 {
        self.0.wfx_time.get()
    }
    fn rain_factor(&self) -> f32 {
        self.0.rain_factor.get()
    }
}

/// The game's scripts running in the level being played or on its main menu.
/// The engine is of one thread, so only the main thread's systems have it.
pub struct Scripts {
    pub engine: Engine,
    pub clock: Rc<GameClock>,
    front: Rc<Front>,
    game: String,
    game_dir: PathBuf,
    /// The actor's object has been brought onto the level.
    actor: bool,
    /// The game has A-Life, and it's on: the people and monsters are its.
    pub alife: bool,
    /// Its people and monsters coming onto the level and leaving it, in
    /// order, not yet done.
    pub switches: VecDeque<ALifeSwitch>,
}

impl Scripts {
    /// The scripts' sounds (script_effects.rs plays them).
    pub fn sound_board(&self) -> &SoundBoard {
        &self.front.sounds
    }

    /// The scripts' particle effects (`particles_object`).
    pub fn particle_board(&self) -> &ParticleBoard {
        &self.front.particles
    }

    pub fn game(&self) -> &str {
        &self.game
    }

    pub fn game_dir(&self) -> &Path {
        &self.game_dir
    }

    pub fn saves_dir(&self) -> &Path {
        &self.front.saves_dir
    }

    pub fn take_ui_sounds(&self) -> Vec<String> {
        std::mem::take(&mut *self.front.ui_sounds.borrow_mut())
    }

    pub fn take_commands(&self) -> Vec<UiCommand> {
        std::mem::take(&mut *self.front.commands.borrow_mut())
    }

    pub fn is_script_paused(&self) -> bool {
        self.front.script_paused.get()
    }

    pub fn set_paused_by_menu(&self, paused: bool) {
        self.front.paused_by_menu.set(paused);
    }
}

/// Whether the player's controls are on: the scripts turn them off for
/// their scenes (`level.disable_input`).
#[derive(Resource)]
pub struct PlayerInput {
    pub enabled: bool,
}

impl Default for PlayerInput {
    fn default() -> PlayerInput {
        PlayerInput { enabled: true }
    }
}

/// A cross-level transition in progress, keeping [`Scripts`] (`Engine` +
/// `ALife`) alive across [`AppState::Loading`].
#[derive(Resource, Clone, Debug)]
pub struct PendingLevelChange(pub LevelChange);

/// The level's scripts: starting them is tried once.
#[derive(Resource, Default)]
struct ScriptsTried(bool);

/// The scripts' frame: what must come before it or after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScriptsFrame;

pub struct ScriptsPlugin;

impl Plugin for ScriptsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerInput>()
            .init_resource::<ScriptsTried>()
            .add_systems(
                Update,
                (bring_actor, run_scripts, check_level_change)
                    .chain()
                    .in_set(ScriptsFrame)
                    .after(PlayerMoves)
                    .before(GameFrame)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(Update, prepare_scripts.run_if(in_state(AppState::Loading)))
            // Off the level, leaving a menu's scripts to load a level, or back
            // to the menu from the loading screen.
            .add_systems(OnExit(AppState::Playing), leave_playing_scripts)
            .add_systems(OnExit(AppState::Menu), stop_scripts)
            .add_systems(OnEnter(AppState::Menu), stop_scripts);
    }
}

/// Where the player's feet are, and the way it faces, in X-Ray's space: the
/// actor's place (`GetPlayer`).
fn actor_place(player: &Player, place: &Transform) -> ([f32; 3], [f32; 3]) {
    let feet = place.translation - Vec3::Y * player.rules.half_height();
    (space::xray_position(feet), player.rules.forward())
}

fn make_front(world: &mut World, game: &str, game_dir: &Path, clock: Rc<GameClock>) -> Rc<Front> {
    let (settings_path, script_log) = world
        .get_resource::<Shell>()
        .map(|shell| {
            (
                shell.settings_path().map(Path::to_path_buf),
                shell.settings.is_on("noolith.ScriptLog"),
            )
        })
        .unwrap_or((None, false));
    let mut frame = FrameInfo::default();
    let mut windows = world.query_filtered::<&Window, With<PrimaryWindow>>();
    if let Ok(window) = windows.single(world)
        && window.physical_width() > 0
        && window.physical_height() > 0
    {
        frame.width = window.physical_width();
        frame.height = window.physical_height();
    }
    let front = Rc::new(Front {
        camera: RefCell::new(frame),
        sounds: SoundBoard::new(clock),
        script_log: Cell::new(script_log),
        time_factor: Cell::new(10.0),
        sound_volume: Cell::new(1.0),
        saves_dir: saves_dir_for(settings_path.as_deref(), game_dir, game),
        user_config: user_config_path(settings_path.as_deref(), game_dir, game),
        ..Front::default()
    });
    front.sounds.set_files(SoundFiles::of(world, game_dir));
    front
        .particles
        .set_library(ParticleCache::of(world, game_dir));
    front
}

fn load_saved_user_config(engine: &Engine, front: &Front) {
    if let Some(user) = front
        .user_config
        .to_str()
        .and_then(|_| std::fs::read_to_string(&front.user_config).ok())
    {
        for line in user.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() && !trimmed.starts_with("cfg_save") {
                engine.execute_console(trimmed);
            }
        }
    }
}

/// Starts a game's script engine without a level or `all.spawn`, for opening
/// its own scripted main menu (`MAIN_MNU`) from Noolith's launcher.
pub fn open_for_menu(world: &mut World, game: &str, game_dir: &Path) -> bool {
    stop_scripts(world);
    if !game_dir.join("scripts").is_dir() {
        return false;
    }
    game::ensure_game(world, game_dir);
    let data_dir = game_dir.to_string_lossy().replace('\\', "/");
    let clock = Rc::new(GameClock::default());
    let front = make_front(world, game, game_dir, clock.clone());
    let host = GameHost::new(BevyFront(front.clone()), &data_dir, clock.clone());
    let mut engine = Engine::new(Box::new(host), &data_dir);
    if !engine.start() {
        warn!("Noolith: the game's scripts started with errors (the debug log has them)");
    }
    if !engine.is_started() {
        return false;
    }
    load_saved_user_config(&engine, &front);
    world.insert_non_send(Scripts {
        engine,
        clock,
        front,
        game: game.to_owned(),
        game_dir: game_dir.to_path_buf(),
        actor: false,
        alife: false,
        switches: VecDeque::new(),
    });
    true
}

/// Starts the game's scripts for the level about to be played
/// (`LevelStarted`'s first part): a new engine on the game, its scripts
/// loaded, the level's name and a new game made from all.spawn. Nothing of
/// it needs the level itself, so it runs while the level loads. `None` if
/// the scripts are off, or the game has none.
fn prepare(world: &mut World) -> Option<Scripts> {
    let shell = world.resource::<Shell>();
    if !shell.settings.is_on("noolith.Scripts") {
        return None;
    }
    let alife_on = shell.settings.is_on("noolith.ALife");
    let profile_start = shell.settings.is_on("noolith.ScriptProfile");
    let choice = world.get_resource::<LevelChoice>()?.clone();
    if !choice.game_dir.join("scripts").is_dir() {
        info!(
            "Noolith: {} was converted without its scripts: the level runs without them",
            choice.game
        );
        return None;
    }
    let started = Instant::now();
    let data_dir = choice.game_dir.to_string_lossy().replace('\\', "/");
    let clock = Rc::new(GameClock::default());
    let front = make_front(world, &choice.game, &choice.game_dir, clock.clone());
    let host = GameHost::new(BevyFront(front.clone()), &data_dir, clock.clone());
    let mut engine = Engine::new(Box::new(host), &data_dir);
    if profile_start {
        engine.start_profile(1);
    }
    if !engine.start() {
        warn!("Noolith: the game's scripts started with errors (the debug log has them)");
    }
    if !engine.is_started() {
        if profile_start {
            let _ = engine.stop_profile(10);
        }
        return None;
    }
    load_saved_user_config(&engine, &front);
    let saved = world.get_resource::<LoadedSave>().cloned();
    if let Some(saved_state) = &saved {
        clock.restore_saved_time(saved_state.game_time, saved_state.time_of_day);
        engine.set_game_difficulty(saved_state.difficulty);
    }
    if let Some(game) = world.get_non_send::<Game>() {
        game.player.actor_for(Some(&engine));
    }
    engine.set_level_name(&choice.level);
    let start_result = match saved.as_ref().filter(|s| !s.engine.is_empty()) {
        Some(saved_state) => engine.load_saved_game(&saved_state.engine),
        None => engine.start_game(),
    };
    let alife = match start_result {
        Ok(()) => alife_on && engine.alife().is_some(),
        Err(error) => {
            warn!("Noolith: the scripts couldn't start a game: {error}");
            false
        }
    };
    if profile_start {
        for line in report_script_profile(&engine, "start", started.elapsed().as_secs_f64(), 0) {
            info!("{line}");
        }
    }
    debug!(
        "Noolith: the game's scripts and a new game in {:.1} s",
        started.elapsed().as_secs_f32()
    );
    Some(Scripts {
        engine,
        clock,
        front,
        game: choice.game,
        game_dir: choice.game_dir,
        actor: false,
        alife,
        switches: VecDeque::new(),
    })
}

/// Starts the scripts while the level loads, once the loading screen shows.
fn prepare_scripts(world: &mut World, mut frames: Local<u32>) {
    if world.resource::<ScriptsTried>().0 {
        *frames = 0;
        return;
    }
    if let Some(pending) = world.get_resource::<PendingLevelChange>().cloned()
        && let Some(scripts) = world.get_non_send::<Scripts>()
    {
        scripts.engine.finish_level_change(&pending.0);
        world.resource_mut::<ScriptsTried>().0 = true;
        *frames = 0;
        return;
    }
    // The loading screen first: the start holds the main thread for seconds.
    *frames += 1;
    if *frames < 3 {
        return;
    }
    world.resource_mut::<ScriptsTried>().0 = true;
    if let Some(scripts) = prepare(world) {
        world.insert_non_send(scripts);
    }
}

/// The actor comes onto the level once the player is in it (`LevelStarted`'s
/// second part): the player's game is the engine's actor, and the actor's
/// object is spawned where the player stands, its binder running from then
/// on. The scripts are started here if the level loaded before they could
/// be.
fn bring_actor(world: &mut World) {
    if matches!(
        *world.resource::<NextState<AppState>>(),
        NextState::Pending(_)
    ) || world
        .get_non_send::<Scripts>()
        .is_some_and(|scripts| scripts.actor)
    {
        return;
    }
    let placed = {
        let mut players = world.query::<(&Player, &Transform)>();
        players
            .single(world)
            .ok()
            .filter(|(player, _)| !player.rules.waiting)
            .map(|(player, place)| actor_place(player, place))
    };
    let Some((position, direction)) = placed else {
        return;
    };
    let pending_change = world.remove_resource::<PendingLevelChange>();
    if !world.resource::<ScriptsTried>().0 {
        world.resource_mut::<ScriptsTried>().0 = true;
        if let (Some(pending), Some(scripts)) = (&pending_change, world.get_non_send::<Scripts>()) {
            scripts.engine.finish_level_change(&pending.0);
        } else if let Some(scripts) = prepare(world) {
            world.insert_non_send(scripts);
        }
    }
    let saved = world.remove_resource::<LoadedSave>();
    let (weathers, fx_weathers, weather, base_weather, time_of_day) =
        match world.get_resource::<LevelEnvironment>() {
            Some(environment) => (
                environment.weathers(),
                environment.fx_weathers(),
                environment.weather_name().to_owned(),
                environment.base_weather_name().to_owned(),
                Some(environment.time()),
            ),
            None => (Vec::new(), Vec::new(), String::new(), String::new(), None),
        };
    let Some(mut scripts) = world.remove_non_send::<Scripts>() else {
        return;
    };
    if !scripts.actor {
        *scripts.front.weathers.borrow_mut() = weathers;
        *scripts.front.fx_weathers.borrow_mut() = fx_weathers;
        *scripts.front.weather.borrow_mut() = weather;
        *scripts.front.base_weather.borrow_mut() = base_weather;
        if pending_change.is_some() {
            let kept_tod = scripts.clock.time_of_day();
            if let Some(mut environment) = world.get_resource_mut::<LevelEnvironment>() {
                environment.set_time_of_day(kept_tod);
            }
        } else if let Some(seconds) = time_of_day {
            scripts.clock.set_time_of_day(seconds);
        }
        if let Some(saved) = saved {
            scripts
                .clock
                .restore_saved_time(saved.game_time, saved.time_of_day);
            scripts.engine.set_game_difficulty(saved.difficulty);
            if let Some(mut environment) = world.get_resource_mut::<LevelEnvironment>() {
                environment.set_time_of_day(saved.time_of_day);
                if !saved.weather.is_empty() {
                    let _ = environment.set_weather(&saved.weather);
                }
            }
            if let Some(game) = world.get_non_send::<Game>() {
                game.player.actor_for(Some(&scripts.engine));
            }
            if !saved.engine.is_empty() {
                scripts
                    .engine
                    .pair_loaded_actor_inventory_from_json(&saved.engine);
            }
        } else if let Some(game) = world.get_non_send::<Game>() {
            game.player.actor_for(Some(&scripts.engine));
        }
        let engine = &scripts.engine;
        scripts.actor = engine
            .spawn_object(ObjectSpawn {
                id: ACTOR,
                name: "actor".to_owned(),
                section: "actor".to_owned(),
                position,
                direction,
                ..ObjectSpawn::default()
            })
            .is_some();
        let running = scripts.actor
            && engine
                .find_object(ACTOR)
                .is_some_and(|object| engine.object_running(&object.borrow()));
        info!(
            "Noolith: the game's scripts: {}{}{}",
            if running {
                "the actor's script is running"
            } else if scripts.actor {
                "the actor's script stopped on an error"
            } else {
                "no actor"
            },
            if scripts.alife { ", with A-Life" } else { "" },
            match engine.missing_api().len() {
                0 => String::new(),
                missing => format!(", {missing} engine functions they use aren't ported yet"),
            }
        );
        // Tried once: a refused actor isn't asked again.
        scripts.actor = true;
    }
    world.insert_non_send(scripts);
}

/// The level's camera, with what it sees by.
type ViewQuery<'w, 's> = Query<
    'w,
    's,
    (&'static Transform, &'static Projection, &'static Camera),
    (With<Camera3d>, With<LevelPart>),
>;

/// The scripts' frame (`Tick`): the clock and the view, the actor's binder
/// where the player is, and what the scripts asked for.
#[allow(clippy::too_many_arguments)]
fn run_scripts(
    time: Res<Time>,
    shell: Res<Shell>,
    paused: Option<Res<GamePaused>>,
    scripts: Option<NonSendMut<Scripts>>,
    mut players: Query<(&mut Player, &mut Transform), Without<Camera3d>>,
    cameras: ViewQuery,
    mut environment: Option<ResMut<LevelEnvironment>>,
    mut torch: Option<ResMut<PlayerTorch>>,
    mut input: ResMut<PlayerInput>,
) {
    let Some(mut scripts) = scripts else { return };
    let scripts = &mut *scripts;
    scripts
        .front
        .script_log
        .set(shell.settings.is_on("noolith.ScriptLog"));
    scripts.engine.drop_profile_gap();
    let is_paused = paused.is_some_and(|p| p.0);

    if let Some((view, projection, camera)) = cameras.iter().next() {
        let mut frame = scripts.front.camera.borrow_mut();
        let xray = |v: Vec3| space::xray_position(v);
        frame.camera_position = xray(view.translation);
        frame.camera_direction = xray(*view.forward());
        frame.camera_top = xray(*view.up());
        frame.camera_right = xray(*view.right());
        if let Projection::Perspective(perspective) = projection {
            frame.fov = perspective.fov.to_degrees();
        }
        if let Some(size) = camera.physical_viewport_size() {
            (frame.width, frame.height) = (size.x, size.y);
        }
    }

    if !is_paused {
        scripts.clock.advance(time.delta_secs());
        if let Some(environment) = environment.as_deref_mut() {
            scripts.clock.set_time_of_day(environment.time());
            scripts
                .front
                .time_factor
                .set(environment.time_factor(&shell));
            scripts.front.wfx_playing.set(environment.is_wfx_playing());
            scripts.front.wfx_time.set(environment.wfx_time());
            scripts.front.rain_factor.set(environment.rain_factor());
            *scripts.front.weather.borrow_mut() = environment.weather_name().to_owned();
            *scripts.front.base_weather.borrow_mut() = environment.base_weather_name().to_owned();
        }
        if let Some(torch) = torch.as_deref() {
            scripts.front.torch_on.set(torch.is_on());
        }
        if scripts.actor
            && let Ok((player, place)) = players.single()
            && let Some(object) = scripts.engine.find_object(ACTOR)
        {
            let (position, direction) = actor_place(player, place);
            let delta = scripts.clock.delta_ms();
            scripts
                .engine
                .update_object(&object, delta, position, direction);
        }
        // The simulation round the actor, where its object now is: the people
        // and monsters coming and going are noted, to be done a few a frame.
        if scripts.alife {
            scripts.engine.update_alife(scripts.clock.delta_ms());
            // What the simulation holds, now and then, for the debug log
            // (`noolith.ALifeReport`).
            let now = scripts.clock.now();
            if now / ALIFE_REPORT != now.saturating_sub(scripts.clock.delta_ms()) / ALIFE_REPORT {
                debug!("Noolith: A-Life: {}", scripts.engine.describe_alife());
            }
            let switches: Vec<ALifeSwitch> = scripts
                .engine
                .alife_switches
                .borrow_mut()
                .drain(..)
                .collect();
            scripts.switches.extend(switches);
        }
    }

    if let Some(pos) = scripts.front.actor_teleport.take()
        && let Ok((mut player, mut place)) = players.single_mut()
    {
        player.teleport(&mut place, pos);
    }
    if let Some(heading) = scripts.front.actor_heading.take()
        && let Ok((mut player, _)) = players.single_mut()
    {
        player.set_heading(heading);
    }
    if let Some(torch_want) = scripts.front.asked_torch.take()
        && let (Some(torch), Ok((player, _))) = (torch.as_deref_mut(), players.single())
    {
        torch.set_on(
            &scripts.game_dir,
            torch_want,
            player.rules.yaw,
            player.rules.pitch,
        );
        scripts.front.torch_on.set(torch.is_on());
    }
    let added_seconds = scripts.front.added_time_seconds.replace(0.0);
    // The scripts' weather manager drives the weather from here on.
    let asked: Vec<(String, bool)> = scripts.front.asked_weather.borrow_mut().drain(..).collect();
    let asked_wfx: Vec<AskedWeatherFx> = scripts.front.asked_wfx.borrow_mut().drain(..).collect();
    if let Some(environment) = environment.as_deref_mut() {
        if added_seconds > 0.0 {
            let next_tod = (environment.time() + added_seconds).rem_euclid(86_400.0);
            environment.set_time_of_day(next_tod);
            scripts.clock.set_time_of_day(next_tod);
        }
        for (weather, now) in asked {
            environment.set_script_weather(&weather, now);
        }
        for wfx in asked_wfx {
            match wfx {
                AskedWeatherFx::Start(name, from_time) => {
                    environment.start_weather_fx(&name, from_time);
                }
                AskedWeatherFx::Stop => environment.stop_weather_fx(),
            }
        }
        *scripts.front.weather.borrow_mut() = environment.weather_name().to_owned();
        *scripts.front.base_weather.borrow_mut() = environment.base_weather_name().to_owned();
        scripts.front.wfx_playing.set(environment.is_wfx_playing());
        scripts.front.wfx_time.set(environment.wfx_time());
        scripts.front.rain_factor.set(environment.rain_factor());
    }
    if let Some(enabled) = scripts.front.input_enabled.take()
        && input.enabled != enabled
    {
        input.enabled = enabled;
        info!(
            "Noolith: the scripts turned the player's controls {}",
            if enabled { "on" } else { "off" }
        );
    }
}

/// Transitions to `change.dest_level` while keeping `Scripts` (`Engine` +
/// `ALife`) alive across [`AppState::Loading`].
fn check_level_change(world: &mut World) {
    if matches!(
        *world.resource::<NextState<AppState>>(),
        NextState::Pending(_)
    ) {
        return;
    }
    let change = world
        .get_non_send::<Scripts>()
        .and_then(|scripts| scripts.engine.take_level_change());
    let Some(change) = change else {
        return;
    };
    let Some(choice) = world.get_resource::<LevelChoice>().cloned() else {
        return;
    };
    if !choice
        .game_dir
        .join("levels")
        .join(&change.dest_level)
        .exists()
    {
        warn!(
            "Noolith: level changer target '{}' does not exist in {}",
            change.dest_level,
            choice.game_dir.display()
        );
        return;
    }
    info!(
        "Noolith: changing level {} -> {}",
        choice.level, change.dest_level
    );
    if let Some(mut scripts) = world.get_non_send_mut::<Scripts>() {
        scripts.engine.begin_level_change(&change);
        scripts.actor = false;
        scripts.switches.clear();
        scripts.front.sounds.clear();
        scripts.front.particles.clear();
        scripts.front.asked_weather.borrow_mut().clear();
        scripts.front.asked_wfx.borrow_mut().clear();
        scripts.front.wfx_playing.set(false);
        scripts.front.wfx_time.set(0.0);
        scripts.front.actor_teleport.set(None);
        scripts.front.actor_heading.set(None);
        scripts.front.script_paused.set(false);
    }
    if let Some(game) = world.get_non_send::<Game>() {
        game.player.set_world_level(&change.dest_level);
    }
    world.remove_resource::<LoadedSave>();
    world.insert_resource(LevelChoice {
        level: change.dest_level.clone(),
        ..choice
    });
    world.insert_resource(PendingLevelChange(change));
    if let Some(mut tried) = world.get_resource_mut::<ScriptsTried>() {
        tried.0 = false;
    }
    world
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Loading);
}

fn leave_playing_scripts(world: &mut World) {
    if world.contains_resource::<PendingLevelChange>() {
        if let Some(mut tried) = world.get_resource_mut::<ScriptsTried>() {
            tried.0 = false;
        }
        if let Some(mut input) = world.get_resource_mut::<PlayerInput>() {
            input.enabled = true;
        }
        return;
    }
    stop_scripts(world);
}

/// The level or menu is left: the actor's object goes (its `net_destroy`
/// runs), and the engine with its game.
pub(crate) fn stop_scripts(world: &mut World) {
    world.remove_resource::<PendingLevelChange>();
    if let Some(scripts) = world.remove_non_send::<Scripts>() {
        scripts.engine.activate_main_menu(false);
        if scripts.actor
            && let Some(object) = scripts.engine.find_object(ACTOR)
        {
            scripts.engine.destroy_object(&object);
        }
    }
    if let Some(mut tried) = world.get_resource_mut::<ScriptsTried>() {
        tried.0 = false;
    }
    if let Some(mut input) = world.get_resource_mut::<PlayerInput>() {
        input.enabled = true;
    }
}

/// Summarises the active script engine and its missing API list
/// (`noolith.ScriptReport`).
pub fn describe_scripts(world: &World) -> (String, Vec<String>) {
    let Some(scripts) = world.get_non_send::<Scripts>() else {
        return ("no game running".to_owned(), Vec::new());
    };
    let engine = &scripts.engine;
    let status = if !scripts.actor {
        format!("{} (menu / loading)", scripts.game)
    } else if engine
        .find_object(ACTOR)
        .is_some_and(|obj| engine.object_running(&obj.borrow()))
    {
        format!(
            "{}: actor running{}",
            scripts.game,
            if scripts.alife { ", A-Life on" } else { "" }
        )
    } else {
        format!("{}: actor stopped", scripts.game)
    };
    (status, engine.missing_api())
}

/// Stops and restarts the active script engine (`noolith.ResetScripts`).
pub fn restart_scripts(world: &mut World) {
    let was_playing = world
        .get_resource::<State<AppState>>()
        .is_some_and(|state| *state.get() == AppState::Playing);
    stop_scripts(world);
    if was_playing {
        world.resource_mut::<ScriptsTried>().0 = true;
        if let Some(scripts) = prepare(world) {
            world.insert_non_send(scripts);
        }
    }
}

/// Stops LuaJIT's sampling profiler on `engine`, writes folded call stacks to
/// `Profiling/scripts_<what>_<timestamp>.folded`, and returns the formatted
/// summary lines (`ReportScriptProfile` in `NoolithScripting.cpp`).
pub fn report_script_profile(
    engine: &Engine,
    what: &str,
    wall_seconds: f64,
    frames: u64,
) -> Vec<String> {
    let report = engine.stop_profile(15);
    if report.samples == 0 {
        return vec![format!(
            "Script profile ({what}): no samples (the scripts didn't run)"
        )];
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let dir = PathBuf::from("Profiling");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join(format!("scripts_{what}_{stamp}.folded"));
    let _ = write_file_atomic(&file, report.folded.as_bytes());

    let mut lines = Vec::new();
    lines.push(format!(
        "Script profile ({what}), call stacks in {}:",
        file.display()
    ));
    if wall_seconds > 0.0 {
        lines.push(format!(
            "  The scripts ran about {} ms of {wall_seconds:.0} s ({:.1}%)",
            report.samples,
            f64::from(report.samples) / (10.0 * wall_seconds)
        ));
        if frames > 0 {
            lines.push(format!(
                "  {frames} frames ({:.0} a second): about {:.2} ms of scripts a frame",
                frames as f64 / wall_seconds,
                f64::from(report.samples) / frames as f64
            ));
        }
    }
    for line in report.summary.lines() {
        lines.push(format!("  {line}"));
    }
    lines
}
