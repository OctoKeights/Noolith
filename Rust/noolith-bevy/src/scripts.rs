//! The game's scripts in the level: the script engine for the game being
//! played, a new game started on it when a level is entered, and the actor's
//! binder run every frame where the player is. The port of
//! `UNoolithScriptSubsystem` (NoolithScripting.cpp, on the `unreal-last`
//! branch).
//!
//! The engine is the core's (`noolith_script`), its host the core's
//! [`GameHost`]: the files, the scripts' clock and the game's time. What the
//! host asks of the front end is answered here, through a [`Front`] the
//! systems share with it: the camera, the weathers the game has and the one
//! on now. What the scripts ask for while they run (another weather, the
//! player's controls off) is noted there, and done after each call.
//!
//! As X-Ray does when it loads a level, every level entered starts the
//! scripts from the beginning: a new engine, the game's scripts loaded, a new
//! game made from all.spawn, the player's game handed to it, and the actor's
//! object spawned where the player stands. That waits for the player to be
//! in the level.
//!
//! Still to come: the A-Life's people and monsters on the level, the
//! anomalies, the scripts' sounds and particles, and the game's UI (stage 7),
//! which the keys then go through.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Instant;

use bevy::prelude::*;

use noolith_script::alife::ALifeSwitch;
use noolith_script::engine::{Engine, FrameInfo, Host, LogLevel, SoundPlay};
use noolith_script::game_host::{GameClock, GameHost};
use noolith_script::game_object::ObjectSpawn;

use crate::environment::LevelEnvironment;
use crate::game::{Game, GameFrame};
use crate::level::LevelPart;
use crate::loading::LevelChoice;
use crate::player::{Player, PlayerMoves};
use crate::script_effects::SoundBoard;
use crate::shell::Shell;
use crate::sound::SoundFiles;
use crate::{AppState, space};

/// The actor's object id, as X-Ray's actor always has.
const ACTOR: u16 = 0;
/// How often the debug log has what A-Life holds (ms of the scripts' clock).
const ALIFE_REPORT: u32 = 30_000;

/// What the host asks of the front end, and what the scripts asked for.
#[derive(Default)]
pub struct Front {
    /// The view this frame.
    camera: RefCell<FrameInfo>,
    /// The game's weathers, and the one on now.
    weathers: RefCell<Vec<String>>,
    weather: RefCell<String>,
    /// `level.set_weather`s asked for since the last frame.
    asked_weather: RefCell<Vec<(String, bool)>>,
    /// `level.disable_input()` and `enable_input()`.
    input_enabled: Cell<Option<bool>>,
    /// The scripts' sounds.
    sounds: SoundBoard,
}

/// The front end as the engine's host sees it.
struct BevyFront(Rc<Front>);

impl Host for BevyFront {
    fn log(&self, level: LogLevel, text: &str) {
        // What the scripts print, and the engine's own notes, are for the
        // debug log; their errors the player may want to see.
        match level {
            LogLevel::Error => warn!("Noolith: scripts: {text}"),
            LogLevel::Warning => debug!("Noolith: scripts: {text}"),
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
            *self.0.weather.borrow_mut() = name.to_owned();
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
}

/// The game's scripts running in the level being played. The engine is of
/// one thread, so only the main thread's systems have it.
pub struct Scripts {
    pub engine: Engine,
    pub clock: Rc<GameClock>,
    front: Rc<Front>,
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
                (bring_actor, run_scripts)
                    .chain()
                    .in_set(ScriptsFrame)
                    .after(PlayerMoves)
                    .before(GameFrame)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(Update, prepare_scripts.run_if(in_state(AppState::Loading)))
            // Off the level, or back to the menu from the loading screen.
            .add_systems(OnExit(AppState::Playing), stop_scripts)
            .add_systems(OnEnter(AppState::Menu), stop_scripts);
    }
}

/// Where the player's feet are, and the way it faces, in X-Ray's space: the
/// actor's place (`GetPlayer`).
fn actor_place(player: &Player, place: &Transform) -> ([f32; 3], [f32; 3]) {
    let feet = place.translation - Vec3::Y * player.rules.half_height();
    (space::xray_position(feet), player.rules.forward())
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
    let front = Rc::new(Front {
        sounds: SoundBoard::new(clock.clone()),
        ..Front::default()
    });
    front
        .sounds
        .set_files(SoundFiles::of(world, &choice.game_dir));
    let host = GameHost::new(BevyFront(front.clone()), &data_dir, clock.clone());
    let mut engine = Engine::new(Box::new(host), &data_dir);
    if !engine.start() {
        warn!("Noolith: the game's scripts started with errors (the debug log has them)");
    }
    if !engine.is_started() {
        return None;
    }
    engine.set_level_name(&choice.level);
    let alife = match engine.start_game() {
        Ok(()) => alife_on && engine.alife().is_some(),
        Err(error) => {
            warn!("Noolith: the scripts couldn't start a game: {error}");
            false
        }
    };
    debug!(
        "Noolith: the game's scripts and a new game in {:.1} s",
        started.elapsed().as_secs_f32()
    );
    Some(Scripts {
        engine,
        clock,
        front,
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
    if !world.resource::<ScriptsTried>().0 {
        world.resource_mut::<ScriptsTried>().0 = true;
        if let Some(scripts) = prepare(world) {
            world.insert_non_send(scripts);
        }
    }
    let (weathers, weather, time_of_day) = match world.get_resource::<LevelEnvironment>() {
        Some(environment) => (
            environment.weathers(),
            environment.weather_name().to_owned(),
            Some(environment.time()),
        ),
        None => (Vec::new(), String::new(), None),
    };
    let Some(mut scripts) = world.remove_non_send::<Scripts>() else {
        return;
    };
    if !scripts.actor {
        *scripts.front.weathers.borrow_mut() = weathers;
        *scripts.front.weather.borrow_mut() = weather;
        if let Some(seconds) = time_of_day {
            scripts.clock.set_time_of_day(seconds);
        }
        let engine = &scripts.engine;
        if let Some(game) = world.get_non_send::<Game>() {
            game.player.actor_for(Some(engine));
        }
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
fn run_scripts(
    time: Res<Time>,
    scripts: Option<NonSendMut<Scripts>>,
    players: Query<(&Player, &Transform)>,
    cameras: ViewQuery,
    mut environment: Option<ResMut<LevelEnvironment>>,
    mut input: ResMut<PlayerInput>,
) {
    let Some(mut scripts) = scripts else { return };
    let scripts = &mut *scripts;
    scripts.clock.advance(time.delta_secs());
    if let Some(environment) = environment.as_deref() {
        scripts.clock.set_time_of_day(environment.time());
    }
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
    // The scripts' weather manager drives the weather from here on.
    let asked: Vec<(String, bool)> = scripts.front.asked_weather.borrow_mut().drain(..).collect();
    if let Some(environment) = environment.as_deref_mut() {
        for (weather, now) in asked {
            environment.set_script_weather(&weather, now);
        }
        *scripts.front.weather.borrow_mut() = environment.weather_name().to_owned();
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

/// The level is left: the actor's object goes (its `net_destroy` runs), and
/// the engine with its game.
fn stop_scripts(world: &mut World) {
    if let Some(scripts) = world.remove_non_send::<Scripts>()
        && scripts.actor
        && let Some(object) = scripts.engine.find_object(ACTOR)
    {
        scripts.engine.destroy_object(&object);
    }
    world.resource_mut::<ScriptsTried>().0 = false;
    world.resource_mut::<PlayerInput>().enabled = true;
}
