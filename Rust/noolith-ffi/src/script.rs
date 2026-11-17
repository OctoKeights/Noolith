//! The script engine (`noolith_script::Engine`) through the C interface:
//! `NoolithEngine`, and the host table it asks Unreal through
//! (`NoolithScriptHost`).
//!
//! What the C++ host (`FNoolithScriptHost` in
//! `Source/NoolithScript/Private/NoolithScriptEngine.cpp`) did in plain C++ is
//! done here: reading files from disk with the configs kept once read, the
//! scripts' clock, the game's time from alife.ltx's start date and the films'
//! lengths. The table has only what the front end answers: the log, the camera,
//! sounds, particles, weather, the console and the like.
//!
//! The engine belongs to the thread that made it. The host's functions are
//! called while the engine works and must not call the engine back.

use crate::{Kept, NoolithBuffer, NoolithEachStr, NoolithStr, each_text, guard};
use noolith_data::text::{from_game_bytes, to_game_bytes};
use noolith_script::engine::{DiskHost, Engine, FrameInfo, Host, LogLevel, SoundPlay};
use noolith_script::game_object::ObjectSpawn;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;

pub const NOOLITH_LOG_DETAIL: i32 = 0;
pub const NOOLITH_LOG_INFO: i32 = 1;
pub const NOOLITH_LOG_WARNING: i32 = 2;
pub const NOOLITH_LOG_ERROR: i32 = 3;

/// Takes a sound the data hasn't got as present (its first file, for a numbered
/// set). This is for tools run without the games' sound archives, as the script
/// harnesses are.
pub const NOOLITH_ENGINE_ASSUME_SOUNDS: u32 = 1;

/// The camera of the frame being drawn: X-Ray space, unit axes, and the
/// vertical field of view in degrees.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NoolithCamera {
    pub position: [f32; 3],
    pub direction: [f32; 3],
    pub top: [f32; 3],
    pub right: [f32; 3],
    pub fov: f32,
    pub width: u32,
    pub height: u32,
}

/// A sound the scripts play (`sound_object`).
#[repr(C)]
pub struct NoolithSound {
    /// Its name under sounds\, without an extension, such as
    /// "anomaly\\teleport_incoming".
    pub name: NoolithStr,
    /// Sounds played one after another once it ends.
    pub tails: *const NoolithStr,
    pub tail_count: usize,
    /// True if it plays at a position. Otherwise it is 2D.
    pub positioned: bool,
    pub position: [f32; 3],
    pub looped: bool,
    /// The seconds before it starts.
    pub delay: f32,
    /// A factor of the file's own volume.
    pub volume: f32,
    pub frequency: f32,
    /// In metres, or 0 for the file's own.
    pub min_distance: f32,
    pub max_distance: f32,
}

type User = *mut c_void;

/// What the engine asks the front end. Every function may be null, and the
/// engine then does without. The defaults, those of the C++ host, are given
/// below each.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NoolithScriptHost {
    pub user: User,
    /// `NOOLITH_LOG_*`. Null: nothing is logged.
    pub log: Option<unsafe extern "C" fn(User, level: i32, text: NoolithStr)>,
    /// The scripts' clock in ms. Null: the engine's own, moved by
    /// `noolith_engine_advance`.
    pub time_global: Option<unsafe extern "C" fn(User) -> u32>,
    /// X-Ray's game time in ms. Null: alife.ltx's `start_date`, the days gone by
    /// and the time of day.
    pub game_time: Option<unsafe extern "C" fn(User) -> u64>,
    /// The game's time of day in seconds. Null: nine in the morning.
    pub time_of_day: Option<unsafe extern "C" fn(User) -> f32>,
    /// The camera. Returns false if there is none yet. Null: none.
    pub camera: Option<unsafe extern "C" fn(User, out: *mut NoolithCamera) -> bool>,
    /// A console command the engine doesn't answer itself. Returns true if it was
    /// taken.
    pub execute_console: Option<unsafe extern "C" fn(User, command: NoolithStr) -> bool>,
    pub console_variable_changed:
        Option<unsafe extern "C" fn(User, name: NoolithStr, value: NoolithStr)>,
    /// Writes the player's saved console variables (user.ltx's text) into `out`.
    /// Returns false if there are none.
    pub read_user_config: Option<unsafe extern "C" fn(User, out: *mut NoolithBuffer) -> bool>,
    pub write_user_config: Option<unsafe extern "C" fn(User, text: NoolithStr)>,
    /// Writes where the saved games are into `out` (UTF-8). Null: the game
    /// data's saves folder.
    pub saves_dir: Option<unsafe extern "C" fn(User, out: *mut NoolithBuffer) -> bool>,
    /// Plays a UI sound, such as "ui\\ui_btn_click".
    pub play_ui_sound: Option<unsafe extern "C" fn(User, sound: NoolithStr)>,
    /// Gives a UI texture's size in texels. Returns false if it is unknown.
    pub texture_size: Option<
        unsafe extern "C" fn(User, texture: NoolithStr, width: *mut f32, height: *mut f32) -> bool,
    >,
    /// `level.set_weather(name, now)`. Returns false if there is no such weather.
    pub set_weather: Option<unsafe extern "C" fn(User, name: NoolithStr, now: bool) -> bool>,
    /// Writes the current weather's name into `out`.
    pub weather_name: Option<unsafe extern "C" fn(User, out: *mut NoolithBuffer) -> bool>,
    /// Turns the player's controls on or off (`level.enable_input` and
    /// `disable_input`).
    pub set_input_enabled: Option<unsafe extern "C" fn(User, enabled: bool)>,
    /// A post-process effector (anims\<file>.ppe) by the scripts' id. An empty file
    /// removes it.
    pub post_process_effector:
        Option<unsafe extern "C" fn(User, id: i32, file: NoolithStr, cyclic: bool)>,
    /// Pauses the game as the sequences ask.
    pub set_paused: Option<unsafe extern "C" fn(User, paused: bool)>,
    pub is_paused: Option<unsafe extern "C" fn(User) -> bool>,
    /// The scripts' sounds, by the host's handle (0 for none).
    pub start_sound: Option<unsafe extern "C" fn(User, sound: *const NoolithSound) -> u32>,
    pub update_sound: Option<unsafe extern "C" fn(User, handle: u32, sound: *const NoolithSound)>,
    pub stop_sound: Option<unsafe extern "C" fn(User, handle: u32, deferred: bool)>,
    pub sound_playing: Option<unsafe extern "C" fn(User, handle: u32) -> bool>,
    /// Returns a sound's length in ms, or 0 if it isn't there.
    pub sound_length: Option<unsafe extern "C" fn(User, name: NoolithStr) -> u32>,
    /// The scripts' particle effects, by the host's handle (0 for none). X-Ray
    /// space.
    pub start_particles:
        Option<unsafe extern "C" fn(User, name: NoolithStr, position: *const f32) -> u32>,
    pub move_particles: Option<unsafe extern "C" fn(User, handle: u32, position: *const f32)>,
    pub stop_particles: Option<unsafe extern "C" fn(User, handle: u32, deferred: bool)>,
    pub remove_particles: Option<unsafe extern "C" fn(User, handle: u32)>,
    pub particles_playing: Option<unsafe extern "C" fn(User, handle: u32) -> bool>,
    /// True for an effect with no time limit, which plays until it is stopped.
    pub particles_looped: Option<unsafe extern "C" fn(User, name: NoolithStr) -> bool>,
}

/// What the engine keeps of the host's side: the clock and the configs read.
#[derive(Default)]
struct HostState {
    /// `time_global()`: the deltas' sum.
    clock: Cell<u32>,
    delta_ms: Cell<u32>,
    delta_seconds: Cell<f32>,
    frame: Cell<u32>,
    data_dir: String,
    config_dir: RefCell<String>,
    start_date: Cell<u64>,
    days: Cell<u32>,
    last_seconds: Cell<f32>,
    /// The configs read so far, by path. None for a missing one.
    configs: RefCell<HashMap<String, Option<Vec<u8>>>>,
}

struct FfiHost {
    table: NoolithScriptHost,
    disk: DiskHost,
    state: Rc<HostState>,
}

/// The `Host` trait's own answers, for the functions the table leaves out.
struct Defaults;

impl Host for Defaults {
    fn log(&self, _level: LogLevel, _text: &str) {}
    fn read_file(&self, _path: &str) -> Option<Vec<u8>> {
        None
    }
    fn list_files(&self, _folder: &str, _mask: &str) -> Vec<String> {
        Vec::new()
    }
}

/// Returns text from one of the table's functions, or None if it gave none.
unsafe fn buffer_from(call: impl FnOnce(*mut NoolithBuffer) -> bool) -> Option<Vec<u8>> {
    let mut buffer = NoolithBuffer {
        bytes: Vec::new(),
        set: false,
    };
    (call(&mut buffer) && buffer.set).then_some(buffer.bytes)
}

fn game(text: &str) -> Vec<u8> {
    to_game_bytes(text)
}

/// Gives a sound to `f` as the table takes it, with the text it points at.
fn with_sound<R>(play: &SoundPlay, f: impl FnOnce(&NoolithSound) -> R) -> R {
    let name = game(&play.name);
    let tails: Vec<Vec<u8>> = play.tails.iter().map(|t| game(t)).collect();
    let tail_strs: Vec<NoolithStr> = tails.iter().map(|t| NoolithStr::of(t)).collect();
    let sound = NoolithSound {
        name: NoolithStr::of(&name),
        tails: tail_strs.as_ptr(),
        tail_count: tail_strs.len(),
        positioned: play.positioned,
        position: play.position,
        looped: play.looped,
        delay: play.delay,
        volume: play.volume,
        frequency: play.frequency,
        min_distance: play.min_distance,
        max_distance: play.max_distance,
    };
    f(&sound)
}

/// C's `atoi` (`FCString::Atoi`): the leading whole number, or 0 if there is
/// none.
fn atoi(text: &str) -> i32 {
    noolith_data::text::strtol(text).0
}

impl FfiHost {
    /// Returns alife.ltx's start date (dd.mm.yyyy), read once.
    fn start_date(&self) -> u64 {
        if self.state.start_date.get() == 0 {
            let (mut day, mut month, mut year) = (1, 1, 2012);
            let path = format!("{}/alife.ltx", self.state.config_dir.borrow());
            let ini = noolith_data::ini::Ini::load(&path, &HostIniFiles(self));
            if let Some(date) = ini.read_string("alife", "start_date") {
                let parts: Vec<&str> = date.split('.').filter(|p| !p.is_empty()).collect();
                if parts.len() == 3 {
                    day = atoi(parts[0]);
                    month = atoi(parts[1]);
                    year = atoi(parts[2]);
                }
            }
            self.state
                .start_date
                .set(noolith_script::game_time::generate_time(
                    year as u32,
                    month as u32,
                    day as u32,
                    0,
                    0,
                    0,
                    0,
                ));
        }
        self.state.start_date.get()
    }
}

struct HostIniFiles<'a>(&'a FfiHost);

impl noolith_data::ini::IniFiles for HostIniFiles<'_> {
    fn read(&self, path: &str) -> Option<String> {
        self.0.read_file(path).map(|bytes| from_game_bytes(&bytes))
    }
    fn list(&self, folder: &str, mask: &str) -> Vec<String> {
        self.0.list_files(folder, mask)
    }
}

impl Host for FfiHost {
    fn log(&self, level: LogLevel, text: &str) {
        if let Some(log) = self.table.log {
            let level = match level {
                LogLevel::Detail => NOOLITH_LOG_DETAIL,
                LogLevel::Info => NOOLITH_LOG_INFO,
                LogLevel::Warning => NOOLITH_LOG_WARNING,
                LogLevel::Error => NOOLITH_LOG_ERROR,
            };
            let bytes = game(text);
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            unsafe { log(self.table.user, level, NoolithStr::of(&bytes)) };
        }
    }

    fn read_file(&self, path: &str) -> Option<Vec<u8>> {
        // Configs are read again and again (every `ini_file` the scripts make, and
        // their #includes), so they are kept once read, missing ones too. Converted
        // data doesn't change while the scripts run.
        let config = path.len() > 4
            && path.is_char_boundary(path.len() - 4)
            && path[path.len() - 4..].eq_ignore_ascii_case(".ltx");
        if config && let Some(kept) = self.state.configs.borrow().get(path) {
            return kept.clone();
        }
        let read = self.disk.read_file(path);
        if config {
            self.state
                .configs
                .borrow_mut()
                .insert(path.to_string(), read.clone());
        }
        read
    }

    fn list_files(&self, folder: &str, mask: &str) -> Vec<String> {
        self.disk.list_files(folder, mask)
    }

    fn file_exists(&self, path: &str) -> bool {
        self.disk.file_exists(path)
    }

    fn time_global(&self) -> u32 {
        match self.table.time_global {
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            Some(f) => unsafe { f(self.table.user) },
            None => self.state.clock.get(),
        }
    }

    fn game_time(&self) -> u64 {
        if let Some(f) = self.table.game_time {
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            return unsafe { f(self.table.user) };
        }
        let seconds = self
            .table
            .time_of_day
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            .map_or(9.0 * 3600.0, |f| unsafe { f(self.table.user) })
            .max(0.0);
        let start = self.start_date();
        if seconds + 12.0 * 3600.0 < self.state.last_seconds.get() {
            // Past midnight.
            self.state.days.set(self.state.days.get() + 1);
        }
        self.state.last_seconds.set(seconds);
        start + u64::from(self.state.days.get()) * 86_400_000 + (f64::from(seconds) * 1000.0) as u64
    }

    fn frame(&self) -> FrameInfo {
        let mut info = FrameInfo {
            frame: self.state.frame.get(),
            delta_seconds: self.state.delta_seconds.get(),
            delta_ms: self.state.delta_ms.get(),
            ..FrameInfo::default()
        };
        if let Some(camera) = self.table.camera {
            let mut c = NoolithCamera {
                position: info.camera_position,
                direction: info.camera_direction,
                top: info.camera_top,
                right: info.camera_right,
                fov: info.fov,
                width: info.width,
                height: info.height,
            };
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            if unsafe { camera(self.table.user, &mut c) } {
                info.camera_position = c.position;
                info.camera_direction = c.direction;
                info.camera_top = c.top;
                info.camera_right = c.right;
                info.fov = c.fov;
                if c.width > 0 && c.height > 0 {
                    info.width = c.width;
                    info.height = c.height;
                }
            }
        }
        info
    }

    fn set_weather(&self, name: &str, now: bool) -> bool {
        let bytes = game(name);
        self.table
            .set_weather
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            .is_some_and(|f| unsafe { f(self.table.user, NoolithStr::of(&bytes), now) })
    }

    fn weather_name(&self) -> String {
        match self.table.weather_name {
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            Some(f) => unsafe { buffer_from(|out| f(self.table.user, out)) }
                .map(|b| from_game_bytes(&b))
                .unwrap_or_default(),
            None => String::new(),
        }
    }

    fn set_input_enabled(&self, enabled: bool) {
        if let Some(f) = self.table.set_input_enabled {
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            unsafe { f(self.table.user, enabled) };
        }
    }

    fn start_sound(&self, play: &SoundPlay) -> u32 {
        match self.table.start_sound {
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            Some(f) => with_sound(play, |sound| unsafe { f(self.table.user, sound) }),
            None => 0,
        }
    }

    fn update_sound(&self, handle: u32, now: &SoundPlay) {
        if let Some(f) = self.table.update_sound {
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            with_sound(now, |sound| unsafe { f(self.table.user, handle, sound) });
        }
    }

    fn stop_sound(&self, handle: u32, deferred: bool) {
        if let Some(f) = self.table.stop_sound {
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            unsafe { f(self.table.user, handle, deferred) };
        }
    }

    fn sound_playing(&self, handle: u32) -> bool {
        self.table
            .sound_playing
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            .is_some_and(|f| unsafe { f(self.table.user, handle) })
    }

    fn sound_length(&self, name: &str) -> u32 {
        let bytes = game(name);
        self.table
            .sound_length
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            .map_or(0, |f| unsafe { f(self.table.user, NoolithStr::of(&bytes)) })
    }

    fn start_particles(&self, name: &str, position: [f32; 3]) -> u32 {
        let bytes = game(name);
        // SAFETY: one of the host's functions, given its own `user` and arguments that
        // outlive the call.
        self.table.start_particles.map_or(0, |f| unsafe {
            f(self.table.user, NoolithStr::of(&bytes), position.as_ptr())
        })
    }

    fn move_particles(&self, handle: u32, position: [f32; 3]) {
        if let Some(f) = self.table.move_particles {
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            unsafe { f(self.table.user, handle, position.as_ptr()) };
        }
    }

    fn stop_particles(&self, handle: u32, deferred: bool) {
        if let Some(f) = self.table.stop_particles {
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            unsafe { f(self.table.user, handle, deferred) };
        }
    }

    fn remove_particles(&self, handle: u32) {
        if let Some(f) = self.table.remove_particles {
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            unsafe { f(self.table.user, handle) };
        }
    }

    fn particles_playing(&self, handle: u32) -> bool {
        self.table
            .particles_playing
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            .is_some_and(|f| unsafe { f(self.table.user, handle) })
    }

    fn particles_looped(&self, name: &str) -> bool {
        let bytes = game(name);
        self.table
            .particles_looped
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            .is_some_and(|f| unsafe { f(self.table.user, NoolithStr::of(&bytes)) })
    }

    fn play_ui_sound(&self, sound: &str) {
        if let Some(f) = self.table.play_ui_sound {
            let bytes = game(sound);
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            unsafe { f(self.table.user, NoolithStr::of(&bytes)) };
        }
    }

    fn texture_size(&self, texture: &str) -> Option<(f32, f32)> {
        let f = self.table.texture_size?;
        let bytes = game(texture);
        let (mut width, mut height) = (0.0f32, 0.0f32);
        // SAFETY: one of the host's functions, given its own `user` and arguments that
        // outlive the call.
        unsafe {
            f(
                self.table.user,
                NoolithStr::of(&bytes),
                &mut width,
                &mut height,
            )
        }
        .then_some((width, height))
    }

    fn video_length(&self, texture: &str) -> f32 {
        // The film next to the textures ("textures/<name>.ogm"), by its own length.
        let file = format!(
            "{}/textures/{}.ogm",
            self.state.data_dir,
            noolith_data::text::lower(&texture.replace('\\', "/"))
        );
        let Some(bytes) = self.disk.read_file(&file) else {
            return 0.0;
        };
        let mut video = noolith_data::video::TheoraVideo::default();
        if !noolith_data::video::TheoraVideo::supported() || video.open(&bytes).is_err() {
            return 0.0;
        }
        video.duration_ms() as f32 / 1000.0
    }

    fn set_paused(&self, paused: bool) {
        if let Some(f) = self.table.set_paused {
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            unsafe { f(self.table.user, paused) };
        }
    }

    fn is_paused(&self) -> bool {
        self.table
            .is_paused
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            .is_some_and(|f| unsafe { f(self.table.user) })
    }

    fn post_process_effector(&self, id: i32, file: &str, cyclic: bool) {
        if let Some(f) = self.table.post_process_effector {
            let bytes = game(file);
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            unsafe { f(self.table.user, id, NoolithStr::of(&bytes), cyclic) };
        }
    }

    fn read_user_config(&self) -> Option<String> {
        match self.table.read_user_config {
            Some(f) => {
                // SAFETY: one of the host's functions, given its own `user` and arguments that
                // outlive the call.
                unsafe { buffer_from(|out| f(self.table.user, out)) }.map(|b| from_game_bytes(&b))
            }
            None => Defaults.read_user_config(),
        }
    }

    fn write_user_config(&self, text: &str) {
        if let Some(f) = self.table.write_user_config {
            let bytes = game(text);
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            unsafe { f(self.table.user, NoolithStr::of(&bytes)) };
        }
    }

    fn execute_console(&self, command: &str) -> bool {
        let bytes = game(command);
        self.table
            .execute_console
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            .is_some_and(|f| unsafe { f(self.table.user, NoolithStr::of(&bytes)) })
    }

    fn console_variable_changed(&self, name: &str, value: &str) {
        if let Some(f) = self.table.console_variable_changed {
            let (n, v) = (game(name), game(value));
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            unsafe { f(self.table.user, NoolithStr::of(&n), NoolithStr::of(&v)) };
        }
    }

    fn saves_dir(&self) -> String {
        match self.table.saves_dir {
            // SAFETY: one of the host's functions, given its own `user` and arguments that
            // outlive the call.
            Some(f) => unsafe { buffer_from(|out| f(self.table.user, out)) }
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default(),
            None => Defaults.saves_dir(),
        }
    }
}

/// The script engine, with the host's side it keeps and the text it last gave
/// out.
pub struct NoolithEngine {
    pub(crate) engine: RefCell<Engine>,
    state: Rc<HostState>,
    assumed: Rc<Cell<u32>>,
    kept: Kept,
    /// The draw list as last handed out: its textures' names and its quads.
    draw: RefCell<(Vec<Vec<u8>>, Vec<NoolithDrawQuad>)>,
}

unsafe fn engine<'a>(handle: *const NoolithEngine) -> Result<&'a NoolithEngine, String> {
    // SAFETY: the callers pass null or a live handle, as noolith.h asks.
    unsafe { handle.as_ref().ok_or_else(|| "no engine".to_string()) }
}

/// Runs `f` on the engine. The engine is shared, as it changes itself through
/// cells.
unsafe fn with<T>(
    handle: *const NoolithEngine,
    failed: T,
    f: impl FnOnce(&NoolithEngine, &Engine) -> Result<T, String>,
) -> T {
    // SAFETY: the callers pass null or a live handle, as noolith.h asks.
    unsafe {
        guard(failed, || {
            let handle = engine(handle)?;
            let engine = handle
                .engine
                .try_borrow()
                .map_err(|_| "the engine was called from inside itself".to_string())?;
            f(handle, &engine)
        })
    }
}

/// Makes a script engine over a converted game's data folder (UTF-8). `flags`
/// are `NOOLITH_ENGINE_*`. `host` is copied, and may be null: then nothing is
/// logged, there are no sounds and the engine keeps its own clock.
///
/// # Safety
/// Every pointer of the interface is null or valid, as the header says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_new(
    data_dir: NoolithStr,
    host: *const NoolithScriptHost,
    flags: u32,
) -> *mut NoolithEngine {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let table = host.as_ref().copied().unwrap_or(NoolithScriptHost {
                user: std::ptr::null_mut(),
                log: None,
                time_global: None,
                game_time: None,
                time_of_day: None,
                camera: None,
                execute_console: None,
                console_variable_changed: None,
                read_user_config: None,
                write_user_config: None,
                saves_dir: None,
                play_ui_sound: None,
                texture_size: None,
                set_weather: None,
                weather_name: None,
                set_input_enabled: None,
                post_process_effector: None,
                set_paused: None,
                is_paused: None,
                start_sound: None,
                update_sound: None,
                stop_sound: None,
                sound_playing: None,
                sound_length: None,
                start_particles: None,
                move_particles: None,
                stop_particles: None,
                remove_particles: None,
                particles_playing: None,
                particles_looped: None,
            });
            let data_dir = data_dir.path();
            let state = Rc::new(HostState {
                data_dir: data_dir.clone(),
                ..HostState::default()
            });
            let disk = DiskHost::default();
            disk.assume_sounds
                .set(flags & NOOLITH_ENGINE_ASSUME_SOUNDS != 0);
            let assumed = disk.assumed.clone();
            let host = FfiHost {
                table,
                disk,
                state: state.clone(),
            };
            let engine = Engine::new(Box::new(host), &data_dir);
            *state.config_dir.borrow_mut() = engine.config_dir().to_string();
            Ok(Box::into_raw(Box::new(NoolithEngine {
                engine: RefCell::new(engine),
                state,
                assumed,
                kept: Kept::default(),
                draw: RefCell::default(),
            })))
        })
    }
}

/// Closes the engine. The scripts' objects are destroyed first (their
/// `net_destroy` runs, so the host's functions are still called), then the
/// state closes.
///
/// # Safety
/// `engine` is null or a handle not yet freed, and not in use.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_free(engine: *mut NoolithEngine) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !engine.is_null() {
            guard((), || {
                drop(Box::from_raw(engine));
                Ok(())
            });
        }
    }
}

/// Loads the scripts and runs the game's start (_g.script, the registrators and
/// the class registry). Returns false, with the error logged, if a script
/// failed.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_start(handle: *mut NoolithEngine) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let handle = engine(handle)?;
            let mut engine = handle
                .engine
                .try_borrow_mut()
                .map_err(|_| "the engine was called from inside itself".to_string())?;
            Ok(engine.start())
        })
    }
}

/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_is_started(handle: *const NoolithEngine) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with(handle, false, |_, e| Ok(e.is_started())) }
}

/// Moves the engine's own clock (`time_global`, when the host has none) on by
/// the frame's delta, in whole milliseconds (rounded), as `CRenderDevice` does.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_advance(handle: *const NoolithEngine, delta_seconds: f32) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, (), |h, _| {
            let delta = delta_seconds.max(0.0);
            let ms = (delta * 1000.0).round() as u32;
            h.state.delta_seconds.set(delta);
            h.state.delta_ms.set(ms);
            h.state.clock.set(h.state.clock.get().wrapping_add(ms));
            h.state.frame.set(h.state.frame.get().wrapping_add(1));
            Ok(())
        })
    }
}

/// Returns how many sounds were taken as present
/// (`NOOLITH_ENGINE_ASSUME_SOUNDS`).
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_sounds_assumed(handle: *const NoolithEngine) -> u32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with(handle, 0, |h, _| Ok(h.assumed.get())) }
}

/// Sets the level being played, such as "zaton": `level.name()`, and where a
/// new game's objects are online.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_set_level_name(
    handle: *const NoolithEngine,
    level: NoolithStr,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, (), |_, e| {
            e.set_level_name(&level.game());
            Ok(())
        })
    }
}

/// Starts a new game: the simulation made from all.spawn. Returns false, with
/// the reason, if it couldn't be made.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_start_game(handle: *const NoolithEngine) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with(handle, false, |_, e| e.start_game().map(|()| true)) }
}

/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_has_alife(handle: *const NoolithEngine) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with(handle, false, |_, e| Ok(e.alife().is_some())) }
}

/// Makes the player as a new game makes them (the actor's things, money and
/// condition from the game's configs), for the engine's inventory and HUD.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_new_game_actor(handle: *const NoolithEngine) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, false, |_, e| {
            let system = Rc::new(e.system_ini().borrow().clone());
            let catalogue = Rc::new(noolith_data::game::items::ItemCatalogue::new(Some(system)));
            let actor = Rc::new(RefCell::new(noolith_data::game::actor::Actor::default()));
            {
                let read = |path: &str| {
                    e.host()
                        .read_file(&format!("{}/{}", e.config_dir(), path.replace('\\', "/")))
                        .map(|bytes| from_game_bytes(&bytes))
                };
                actor.borrow_mut().new_game(&catalogue, Some(&read));
            }
            e.set_game_actor(Some(actor));
            Ok(true)
        })
    }
}

/// Runs Lua as a chunk of the global namespace, and gives what it returns to
/// `each`, each as text. Returns false, with the error, if it failed.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_run_string(
    handle: *const NoolithEngine,
    code: NoolithStr,
    each: NoolithEachStr,
    user: *mut c_void,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, false, |_, e| {
            let results = e.run_string(&code.game())?;
            for r in &results {
                each_text(each, user, r);
            }
            Ok(true)
        })
    }
}

/// Gives the game's scripts to `each` by name (lower case, sorted), as the
/// engine found them.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_each_script_name(
    handle: *const NoolithEngine,
    each: NoolithEachStr,
    user: *mut c_void,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, (), |_, e| {
            for name in e.script_names() {
                each_text(each, user, &name);
            }
            Ok(())
        })
    }
}

/// Compiles a script in its namespace without running it. Returns false, with
/// the error, if it doesn't compile.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_compile_script(
    handle: *const NoolithEngine,
    name: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, false, |_, e| {
            e.compile_script(&name.game()).map(|()| true)
        })
    }
}

/// Runs a script's top level in its namespace, even if it ran already. Returns
/// false, with the error, if it failed.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_run_script(
    handle: *const NoolithEngine,
    name: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, false, |_, e| {
            e.run_script(&name.game()).map(|()| true)
        })
    }
}

/// Calls a function by its full name, such as "xr_logic.foo", without
/// arguments. Returns false, with the error, if there is none or it failed.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_call_function(
    handle: *const NoolithEngine,
    name: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, false, |_, e| {
            e.call_function(&name.game()).map(|()| true)
        })
    }
}

/// Starts one of the UI's tutorials from game_tutorials.xml, such as
/// "intro_game", which a new game opens with as
/// `CGamePersistent::start_game_intro` does. Returns false if the game has no
/// such tutorial.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_start_tutorial(
    handle: *const NoolithEngine,
    name: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with(handle, false, |_, e| Ok(e.start_tutorial(&name.game()))) }
}

/// Runs a console command: the engine's own, the key bindings, or else the
/// host's.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_execute_console(
    handle: *const NoolithEngine,
    command: NoolithStr,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, (), |_, e| {
            e.execute_console(&command.game());
            Ok(())
        })
    }
}

/// An object on the level (the actor, a person or an item) as the engine knows
/// it.
#[repr(C)]
pub struct NoolithObjectSpawn {
    pub id: u16,
    /// Such as "actor" or "zat_stalker_123".
    pub name: NoolithStr,
    /// Its system.ltx section.
    pub section: NoolithStr,
    /// Its script clsid, or -1 for the section's class.
    pub clsid: i32,
    pub position: [f32; 3],
    pub direction: [f32; 3],
}

/// Brings an object onto the level: its binder is made and `net_spawn` runs.
/// Returns false if it was refused.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_spawn_object(
    handle: *const NoolithEngine,
    spawn: *const NoolithObjectSpawn,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, false, |_, e| {
            let spawn = spawn.as_ref().ok_or("no spawn")?;
            let made = e.spawn_object(ObjectSpawn {
                id: spawn.id,
                name: spawn.name.game(),
                section: spawn.section.game(),
                clsid: spawn.clsid,
                position: spawn.position,
                direction: spawn.direction,
            });
            Ok(made.is_some())
        })
    }
}

/// Sets where an object on the level is now. Its binder's update runs when it
/// is due.
///
/// # Safety
/// As [`noolith_engine_new`]; `position` and `direction` point at three floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_update_object(
    handle: *const NoolithEngine,
    id: u16,
    delta_ms: u32,
    position: *const f32,
    direction: *const f32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, false, |_, e| {
            let (Some(position), Some(direction)) = (
                position.cast::<[f32; 3]>().as_ref(),
                direction.cast::<[f32; 3]>().as_ref(),
            ) else {
                return Err("no position".to_string());
            };
            let Some(object) = e.find_object(id) else {
                return Ok(false);
            };
            e.update_object(&object, delta_ms, *position, *direction);
            Ok(true)
        })
    }
}

/// Takes an object off the level (`net_destroy` runs).
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_destroy_object(
    handle: *const NoolithEngine,
    id: u16,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, false, |_, e| {
            let Some(object) = e.find_object(id) else {
                return Ok(false);
            };
            e.destroy_object(&object);
            Ok(true)
        })
    }
}

/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_has_object(handle: *const NoolithEngine, id: u16) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with(handle, false, |_, e| Ok(e.find_object(id).is_some())) }
}

/// Returns whether an object's scripts are running: it is on the level and its
/// binder works.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_object_running(
    handle: *const NoolithEngine,
    id: u16,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, false, |_, e| {
            Ok(e.find_object(id)
                .is_some_and(|object| e.object_running(&object.borrow())))
        })
    }
}

/// Runs the simulation's frame, and the level's objects'.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_update_alife(handle: *const NoolithEngine, delta_ms: u32) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, (), |_, e| {
            e.update_alife(delta_ms);
            Ok(())
        })
    }
}

/// Where an online person or monster is this frame, walking the level. X-Ray
/// space.
#[repr(C)]
pub struct NoolithCreaturePose {
    pub id: u16,
    pub position: [f32; 3],
    /// X-Ray's yaw in radians.
    pub heading: f32,
    /// 0 standing, 1 walking and 2 running.
    pub movement: u8,
}

pub type NoolithEachPose =
    Option<unsafe extern "C" fn(user: *mut c_void, pose: *const NoolithCreaturePose)>;

/// Gives the online people and monsters where they are this frame
/// (`Engine::CreaturePoses`), by id, and returns how many. None before a game
/// has started.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_each_creature_pose(
    handle: *const NoolithEngine,
    each: NoolithEachPose,
    user: *mut c_void,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, 0, |_, e| {
            let Some(alife) = e.alife() else { return Ok(0) };
            let poses = alife.online_poses();
            if let Some(each) = each {
                for p in &poses {
                    let pose = NoolithCreaturePose {
                        id: p.id,
                        position: [p.position.x, p.position.y, p.position.z],
                        heading: p.heading,
                        movement: p.movement,
                    };
                    each(user, &pose);
                }
            }
            Ok(poses.len())
        })
    }
}

/// A person or monster of the simulation coming onto the level or leaving it.
#[repr(C)]
pub struct NoolithALifeSwitch {
    pub id: u16,
    pub online: bool,
    pub name: NoolithStr,
    pub section: NoolithStr,
    /// Its model, such as "actors\\stalker_neutral\\stalker_neutral_2_mask".
    pub visual: NoolithStr,
    /// X-Ray space.
    pub position: [f32; 3],
    /// Its torso's yaw in radians.
    pub heading: f32,
    pub alive: bool,
    /// True for a person (a trader too), false for a monster.
    pub stalker: bool,
    pub squad: u16,
    /// Its place in the squad (0 for the commander).
    pub squad_index: i32,
}

pub type NoolithEachSwitch =
    Option<unsafe extern "C" fn(user: *mut c_void, switch: *const NoolithALifeSwitch)>;

/// Gives the switches since the last call to `each`, in order, and returns how
/// many there were.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_take_alife_switches(
    handle: *const NoolithEngine,
    each: NoolithEachSwitch,
    user: *mut c_void,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, 0, |_, e| {
            let switches: Vec<_> = e.alife_switches.borrow_mut().drain(..).collect();
            if let Some(each) = each {
                for s in &switches {
                    let (name, section, visual) =
                        (game(&s.name), game(&s.section), game(&s.visual));
                    let c = NoolithALifeSwitch {
                        id: s.id,
                        online: s.online,
                        name: NoolithStr::of(&name),
                        section: NoolithStr::of(&section),
                        visual: NoolithStr::of(&visual),
                        position: s.position,
                        heading: s.heading,
                        alive: s.alive,
                        stalker: s.stalker,
                        squad: s.squad,
                        squad_index: s.squad_index,
                    };
                    each(user, &c);
                }
            }
            Ok(switches.len())
        })
    }
}

/// Tells the simulation an object died. `killer` is 65535 for none.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_alife_died(
    handle: *const NoolithEngine,
    id: u16,
    killer: u16,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, (), |_, e| {
            e.alife_died(id, killer);
            Ok(())
        })
    }
}

/// Returns one line on the simulation: its objects, those online and those on
/// the level.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_describe_alife(handle: *const NoolithEngine) -> NoolithStr {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, NoolithStr::EMPTY, |h, e| {
            Ok(h.kept.keep([&e.describe_alife()])[0])
        })
    }
}

/// What the post-process effectors make of the picture this frame (`SPPInfo`).
#[repr(C)]
pub struct NoolithPostProcess {
    pub blur: f32,
    pub gray: f32,
    pub duality_h: f32,
    pub duality_v: f32,
    pub noise_intensity: f32,
    pub noise_grain: f32,
    pub noise_fps: f32,
    /// The picture times this, times 2.
    pub color_base: [f32; 3],
    /// The grey picture's weights.
    pub color_gray: [f32; 3],
    pub color_add: [f32; 3],
    pub color_map1: NoolithStr,
    pub color_map2: NoolithStr,
    pub color_map_influence: f32,
    pub color_map_interpolate: f32,
    /// True when there is nothing to apply.
    pub identity: bool,
}

/// Moves the effectors on by a frame and writes what they make of the picture.
/// `out`'s text lives in the engine until its next call that gives text.
///
/// # Safety
/// As [`noolith_engine_new`]; `out` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_update_post_effectors(
    handle: *const NoolithEngine,
    delta_seconds: f32,
    out: *mut NoolithPostProcess,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, false, |h, e| {
            let now = e.update_post_effectors(delta_seconds);
            if let Some(out) = out.as_mut() {
                let [map1, map2] = h.kept.keep([&now.color_map1, &now.color_map2]);
                *out = NoolithPostProcess {
                    blur: now.blur,
                    gray: now.gray,
                    duality_h: now.duality_h,
                    duality_v: now.duality_v,
                    noise_intensity: now.noise_intensity,
                    noise_grain: now.noise_grain,
                    noise_fps: now.noise_fps,
                    color_base: now.color_base,
                    color_gray: now.color_gray,
                    color_add: now.color_add,
                    color_map1: map1,
                    color_map2: map2,
                    color_map_influence: now.color_map_influence,
                    color_map_interpolate: now.color_map_interpolate,
                    identity: now.is_identity(1e-4),
                };
            }
            Ok(true)
        })
    }
}

/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_post_effectors_playing(
    handle: *const NoolithEngine,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with(handle, 0, |_, e| Ok(e.post_effectors_playing())) }
}

pub type NoolithEachTask =
    Option<unsafe extern "C" fn(user: *mut c_void, id: NoolithStr, state: i32)>;

/// Gives the actor's tasks in order: id and state (0 in progress, 1 failed, 2
/// completed, ...).
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_each_task(
    handle: *const NoolithEngine,
    each: NoolithEachTask,
    user: *mut c_void,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, 0, |_, e| {
            let tasks = e.tasks().tasks();
            if let Some(each) = each {
                for task in &tasks {
                    let t = task.borrow();
                    let id = game(&t.id);
                    each(user, NoolithStr::of(&id), t.root.state.0 as i32);
                }
            }
            Ok(tasks.len())
        })
    }
}

pub type NoolithEachNews =
    Option<unsafe extern "C" fn(user: *mut c_void, caption: NoolithStr, text: NoolithStr)>;

/// Gives the actor's news so far, oldest first.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_each_news(
    handle: *const NoolithEngine,
    each: NoolithEachNews,
    user: *mut c_void,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, 0, |_, e| {
            let news = e.news().borrow().all().to_vec();
            if let Some(each) = each {
                for n in &news {
                    let (caption, text) = (game(&n.caption), game(&n.text));
                    each(user, NoolithStr::of(&caption), NoolithStr::of(&text));
                }
            }
            Ok(news.len())
        })
    }
}

/// Gives the engine functions the scripts asked for that aren't ported, in
/// order.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_each_missing_api(
    handle: *const NoolithEngine,
    each: NoolithEachStr,
    user: *mut c_void,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, 0, |_, e| {
            let missing = e.missing_api();
            for m in &missing {
                each_text(each, user, m);
            }
            Ok(missing.len())
        })
    }
}

/// Starts the scripts' sampling profiler, which takes the call stack every
/// `interval_ms`.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_start_profile(
    handle: *const NoolithEngine,
    interval_ms: i32,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, (), |_, e| {
            e.start_profile(interval_ms);
            Ok(())
        })
    }
}

/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_is_profiling(handle: *const NoolithEngine) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with(handle, false, |_, e| Ok(e.is_profiling())) }
}

/// Drops the ticks gathered while no script ran. Please call it before the
/// scripts' frame.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_drop_profile_gap(handle: *const NoolithEngine) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, (), |_, e| {
            e.drop_profile_gap();
            Ok(())
        })
    }
}

/// Stops the profiler, and gives the samples taken, the summary (the busiest
/// `top` functions and lines) and the folded stacks for flame graph tools.
///
/// # Safety
/// As [`noolith_engine_new`]; `summary` and `folded` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_stop_profile(
    handle: *const NoolithEngine,
    top: usize,
    summary: *mut NoolithStr,
    folded: *mut NoolithStr,
) -> i32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, 0, |h, e| {
            let report = e.stop_profile(top);
            let [s, f] = h.kept.keep([&report.summary, &report.folded]);
            if let Some(summary) = summary.as_mut() {
                *summary = s;
            }
            if let Some(folded) = folded.as_mut() {
                *folded = f;
            }
            Ok(report.samples)
        })
    }
}

/// Returns X-Ray's time of a date in ms (`generate_time`).
#[unsafe(no_mangle)]
pub extern "C" fn noolith_xray_generate_time(
    year: u32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    ms: u32,
) -> u64 {
    guard(0, || {
        Ok(noolith_script::game_time::generate_time(
            year, month, day, hour, minute, second, ms,
        ))
    })
}

/// Turns the game's UI on or off. While it is on, the HUD and the dialogs the
/// scripts open go to it.
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_set_game_ui_active(
    handle: *const NoolithEngine,
    active: bool,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, (), |_, e| {
            e.set_game_ui_active(active);
            Ok(())
        })
    }
}

/// Returns whether the game's UI is on (a level is being played).
///
/// # Safety
/// As [`noolith_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_game_ui_active(handle: *const NoolithEngine) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with(handle, false, |_, e| Ok(e.is_game_ui_active())) }
}

/// A rectangle: x1, y1 the top left and x2, y2 the bottom right.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NoolithRect {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

/// One textured rectangle of the UI's frame.
#[repr(C)]
pub struct NoolithDrawQuad {
    /// Such as "ui\\ui_common", under textures\ without an extension. The fonts are
    /// textures too.
    pub texture: NoolithStr,
    /// In UI units (1024 x 768).
    pub screen: NoolithRect,
    /// The texture's rectangle in texels. The front end divides by the texture's
    /// size.
    pub texels: NoolithRect,
    /// 0xAARRGGBB.
    pub color: u32,
    /// hud\\add-alpha.
    pub additive: bool,
    /// In UI units, and only when clipped.
    pub scissor: NoolithRect,
    pub clipped: bool,
    /// Quarter turns clockwise of the texture in the rectangle.
    pub turn: i32,
    /// Radians clockwise, the rectangle turned about its centre.
    pub angle: f32,
}

fn rect(r: &noolith_data::ui::core::Rect) -> NoolithRect {
    NoolithRect {
        x1: r.x1,
        y1: r.y1,
        x2: r.x2,
        y2: r.y2,
    }
}

/// Gives what the UI's last frame draws, back to front (the main menu, the HUD,
/// the dialogs and the sequences): the quads, and how many. They live in the
/// engine until its next `draw_list`.
///
/// # Safety
/// As [`noolith_engine_new`]; `count` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_draw_list(
    handle: *const NoolithEngine,
    count: *mut usize,
) -> *const NoolithDrawQuad {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), |h, e| {
            let mut kept = h.draw.borrow_mut();
            let (names, quads) = &mut *kept;
            names.clear();
            quads.clear();
            if e.has_ui_context() {
                let context = e.ui_context();
                let c = context.borrow();
                names.extend(c.draw.quads.iter().map(|q| game(&q.texture)));
                quads.extend(c.draw.quads.iter().zip(names.iter()).map(|(q, name)| {
                    NoolithDrawQuad {
                        texture: NoolithStr::of(name),
                        screen: rect(&q.screen),
                        texels: rect(&q.texels),
                        color: q.color,
                        additive: q.additive,
                        scissor: rect(&q.scissor),
                        clipped: q.clipped,
                        turn: q.turn,
                        angle: q.angle,
                    }
                }));
            }
            if let Some(count) = count.as_mut() {
                *count = quads.len();
            }
            Ok(quads.as_ptr())
        })
    }
}
