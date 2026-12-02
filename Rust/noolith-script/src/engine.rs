//! The script engine: the games' scripts found, loaded as X-Ray loads them, and
//! run. It is the port of `Converter/ScriptCore/ScriptEngine.cpp`,
//! begun (OpenXRay xrScriptEngine/script_engine.cpp). A script file is a
//! namespace, loaded the first time something reads a global of its name.
//!
//! The engine's state is a `Core` the Lua state knows (through the registry, as
//! the C++ keeps its `Engine*`), so a function the scripts call reaches it with
//! `Stack::core`. Such a function runs while the engine is itself in the middle
//! of running a script, so everything in the core is changed through `&self`
//! and borrowed for a statement at a time.

use crate::factory::{FactoryHandle, ObjectFactory};
use crate::ffi::*;
use crate::state::{GLOBAL_NAMESPACE, Lua, Stack};
use noolith_data::console::Console;
use noolith_data::ini::{Ini, IniFiles, get_item, item_count};
use noolith_data::text::{from_game_bytes, lower, to_game_bytes};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{CStr, CString, c_int, c_void};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    /// Only when asked for: the engine functions not ported yet, as they're met.
    Detail,
    Info,
    Warning,
    Error,
}

/// What the engine asks of whoever runs it: the files, the log and the clock.
/// Text paths use '/'.
pub trait Host {
    fn log(&self, level: LogLevel, text: &str);
    /// Returns a file's bytes, or `None` if there is none.
    fn read_file(&self, path: &str) -> Option<Vec<u8>>;
    /// Returns the files of a folder matching a wildcard (`*.script`), names only.
    fn list_files(&self, folder: &str, mask: &str) -> Vec<String>;
    /// Returns the scripts' clock (`time_global()`) in ms.
    fn time_global(&self) -> u32 {
        0
    }
    /// Returns X-Ray's game time in ms (`game.get_game_time()`).
    fn game_time(&self) -> u64 {
        0
    }
    /// Returns the frame being drawn: its number and time, the camera and the
    /// picture's size.
    fn frame(&self) -> FrameInfo {
        FrameInfo::default()
    }
    /// `level.set_weather(name, now)`: sets the game's weather by its name
    /// ("default_clear"), at once or blended on from the current hour as
    /// `CEnvironment::SetWeather` does. Returns false if there's none.
    fn set_weather(&self, _name: &str, _now: bool) -> bool {
        false
    }
    /// `level.get_weather()`: returns the current weather's name.
    fn weather_name(&self) -> String {
        String::new()
    }
    /// `level.enable_input()` and `disable_input()`: the player's controls
    /// (movement, look and the game's keys; X-Ray's `g_bDisableAllInput`). The
    /// dialogs' and menu's own input stays.
    fn set_input_enabled(&self, _enabled: bool) {}
    /// The scripts' sounds (`sound_object`). The host plays one and answers for it
    /// by its handle (0 for none, such as a sound that isn't there). `update_sound`
    /// changes a playing sound's position, volume, frequency and distances, and a
    /// deferred stop lets it end softly.
    fn start_sound(&self, _play: &SoundPlay) -> u32 {
        0
    }
    fn update_sound(&self, _handle: u32, _now: &SoundPlay) {}
    fn stop_sound(&self, _handle: u32, _deferred: bool) {}
    /// Returns whether it is still playing, or waiting for its delay.
    fn sound_playing(&self, _handle: u32) -> bool {
        false
    }
    /// Returns a sound's length in milliseconds, or 0 if it isn't there.
    fn sound_length(&self, _name: &str) -> u32 {
        0
    }
    /// The scripts' particle effects (`particles_object`): played at a place (X-Ray
    /// space), moved, stopped (deferred, the particles already out live on), and
    /// removed when the script object goes.
    fn start_particles(&self, _name: &str, _position: [f32; 3]) -> u32 {
        0
    }
    fn move_particles(&self, _handle: u32, _position: [f32; 3]) {}
    fn stop_particles(&self, _handle: u32, _deferred: bool) {}
    fn remove_particles(&self, _handle: u32) {}
    fn particles_playing(&self, _handle: u32) -> bool {
        false
    }
    /// Returns whether this is an effect or group with no time limit, which plays
    /// until it's stopped.
    fn particles_looped(&self, _name: &str) -> bool {
        false
    }
    /// Plays a UI sound, such as "ui\\ui_btn_click" (a sound path without an
    /// extension).
    fn play_ui_sound(&self, _sound: &str) {}
    /// Returns the size in texels of a UI texture, such as "ui\\ui_common", when
    /// known.
    fn texture_size(&self, _texture: &str) -> Option<(f32, f32)> {
        None
    }
    /// Returns a film's length in seconds by its texture's name, such as
    /// "intro\\intro_back", or 0 if the host can't play it. The sequences' video
    /// items then pass at once, or last as long as their sound.
    fn video_length(&self, _texture: &str) -> f32 {
        0.0
    }
    /// Pauses the game as the sequences ask (`Device.Pause`).
    fn set_paused(&self, _paused: bool) {}
    fn is_paused(&self) -> bool {
        false
    }
    /// `level.add_pp_effector(file, id, loop)` and `remove_pp_effector(id)`: a
    /// post-process effector (anims\<file>.ppe) by the scripts' id. `file` is empty
    /// when it's removed.
    fn post_process_effector(&self, _id: i32, _file: &str, _cyclic: bool) {}
    /// Returns the player's saved console variables (user.ltx's lines).
    fn read_user_config(&self) -> Option<String> {
        None
    }
    fn write_user_config(&self, _text: &str) {}
    fn file_exists(&self, path: &str) -> bool {
        self.read_file(path).is_some()
    }
    /// A console command the engine doesn't answer itself. Returns true if the host
    /// took it.
    fn execute_console(&self, _command: &str) -> bool {
        false
    }
    /// A console variable changed, by the scripts or the options.
    fn console_variable_changed(&self, _name: &str, _value: &str) {}
    /// Returns where the saved games are, or empty for the game data's saves
    /// folder.
    fn saves_dir(&self) -> String {
        String::new()
    }
    fn set_actor_position(&self, _position: [f32; 3]) {}
    fn set_actor_direction(&self, _heading: f32) {}
    fn change_game_time(&self, _days: u32, _hours: u32, _minutes: u32) {}
    fn time_factor(&self) -> f32 {
        10.0
    }
    fn set_time_factor(&self, _factor: f32) {}
    fn sound_volume(&self) -> f32 {
        1.0
    }
    fn set_sound_volume(&self, _volume: f32) {}
    fn torch_enabled(&self) -> bool {
        false
    }
    fn set_torch_enabled(&self, _enabled: bool) {}
    fn set_weather_fx(&self, _name: &str, _from_time: f32) -> bool {
        false
    }
    fn stop_weather_fx(&self) {}
    fn is_wfx_playing(&self) -> bool {
        false
    }
    fn wfx_time(&self) -> f32 {
        0.0
    }
    fn rain_factor(&self) -> f32 {
        0.0
    }
    /// Writable userdata folder (`$app_data_root$`), or empty for `<data_dir>/appdata`.
    fn appdata_dir(&self) -> String {
        String::new()
    }
    fn fs_metadata(&self, _path: &str) -> Option<FsMetadata> {
        None
    }
    fn fs_read_dir(&self, _path: &str) -> Result<Vec<FsDirEntry>, String> {
        Err("directory not found".to_string())
    }
    fn fs_mkdir(&self, _path: &str) -> Result<(), String> {
        Err("filesystem writes are not enabled on this host".to_string())
    }
    fn fs_rmdir(&self, _path: &str) -> Result<(), String> {
        Err("filesystem writes are not enabled on this host".to_string())
    }
    fn fs_touch(
        &self,
        _path: &str,
        _atime: Option<u64>,
        _mtime: Option<u64>,
    ) -> Result<(), String> {
        Err("filesystem writes are not enabled on this host".to_string())
    }
    fn write_file_bytes(&self, _path: &str, _bytes: &[u8]) -> Result<(), String> {
        Err("filesystem writes are not enabled on this host".to_string())
    }
    /// Player crosshair raycast state for Anomaly's `level.get_target_*`.
    fn target_ray_query(&self) -> TargetQuery {
        TargetQuery::default()
    }
    /// Plays a scripted HUD motion (`game.play_hud_motion`) and returns duration in ms.
    fn play_hud_motion(&self, _section: &str, _anm: &str, speed: f32) -> u32 {
        (500.0 / speed.max(0.1)).round() as u32
    }
}

/// Metadata returned by [`Host::fs_metadata`] for `lfs.attributes`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FsMetadata {
    pub is_dir: bool,
    pub size: u64,
    pub modified_unix_secs: u64,
    pub accessed_unix_secs: u64,
    pub created_unix_secs: u64,
    pub readonly: bool,
}

/// One child entry returned by [`Host::fs_read_dir`] for `lfs.dir`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FsDirEntry {
    pub name: String,
    pub is_dir: bool,
}

/// Result of the player's crosshair raycast (`level.get_target_*`).
#[derive(Clone, Copy, Debug)]
pub struct TargetQuery {
    pub target_id: Option<u16>,
    pub distance: f32,
    pub element: i32,
    pub position: [f32; 3],
}

impl Default for TargetQuery {
    fn default() -> Self {
        Self {
            target_id: None,
            distance: 100.0,
            element: -1,
            position: [0.0; 3],
        }
    }
}

/// A world sound the scripts play (`sound_object`, X-Ray's `CScriptSound` and
/// its `ref_sound`).
#[derive(Clone, Debug, PartialEq)]
pub struct SoundPlay {
    /// Such as "anomaly\\teleport_incoming", under sounds\ without an extension.
    pub name: String,
    /// `attach_tail`: sounds played one after another once it ends.
    pub tails: Vec<String>,
    /// True if it plays at a position, false for 2D (`sm_2D`). A stereo file is
    /// always 2D.
    pub positioned: bool,
    /// X-Ray space.
    pub position: [f32; 3],
    /// `sm_Looped`.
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

impl Default for SoundPlay {
    fn default() -> SoundPlay {
        SoundPlay {
            name: String::new(),
            tails: Vec::new(),
            positioned: false,
            position: [0.0; 3],
            looped: false,
            delay: 0.0,
            volume: 1.0,
            frequency: 1.0,
            min_distance: 0.0,
            max_distance: 0.0,
        }
    }
}

/// What the host knows of the frame being drawn (`CRenderDevice` as the scripts
/// read it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameInfo {
    pub frame: u32,
    /// The game's time this frame moved on by (`fTimeDelta`, `dwTimeDelta`): the
    /// same delta `time_global()` adds up and the binders' update gets.
    pub delta_seconds: f32,
    pub delta_ms: u32,
    pub camera_position: [f32; 3],
    pub camera_direction: [f32; 3],
    pub camera_top: [f32; 3],
    pub camera_right: [f32; 3],
    /// Vertical, in degrees (X-Ray's `fFOV`).
    pub fov: f32,
    pub width: u32,
    pub height: u32,
}

impl Default for FrameInfo {
    fn default() -> FrameInfo {
        FrameInfo {
            frame: 0,
            delta_seconds: 0.0,
            delta_ms: 0,
            camera_position: [0.0; 3],
            camera_direction: [0.0, 0.0, 1.0],
            camera_top: [0.0, 1.0, 0.0],
            camera_right: [1.0, 0.0, 0.0],
            fov: 67.5,
            width: 1920,
            height: 1080,
        }
    }
}

/// A host over a folder on disk, as the script harness has
/// (`Converter/ScriptHarness`). It has the files as they are, the log kept (and
/// shown by whoever made it), and a clock whoever made it moves: the scripts'
/// time from nought, and the game's from nine in the morning of 1 June 2012.
pub struct DiskHost {
    pub lines: Rc<RefCell<Vec<(LogLevel, String)>>>,
    /// The scripts' clock in ms.
    pub time_ms: Rc<Cell<u32>>,
    /// The game's time of day in seconds.
    pub time_of_day: Rc<Cell<f32>>,
    pub days: Cell<u32>,
    pub time_factor_val: Cell<f32>,
    pub sound_vol: Cell<f32>,
    pub torch_on: Cell<bool>,
    pub base_weather: RefCell<String>,
    pub wfx_name: RefCell<String>,
    pub wfx_playing: Cell<bool>,
    pub wfx_time_val: Cell<f32>,
    pub rain_factor_val: Cell<f32>,
    pub teleported_pos: Rc<Cell<Option<[f32; 3]>>>,
    pub teleported_heading: Rc<Cell<Option<f32>>>,
    /// Takes a sound set the data hasn't got as present (its first file), as the
    /// harness has no sound archives.
    pub assume_sounds: Cell<bool>,
    /// How many sounds were taken as present.
    pub assumed: Rc<Cell<u32>>,
    pub appdata_root: RefCell<String>,
    pub data_root: RefCell<String>,
    last_base: RefCell<String>,
    last_number: Cell<i32>,
}

impl Default for DiskHost {
    fn default() -> DiskHost {
        DiskHost {
            lines: Rc::default(),
            time_ms: Rc::default(),
            time_of_day: Rc::new(Cell::new(9.0 * 3600.0)),
            days: Cell::new(0),
            time_factor_val: Cell::new(10.0),
            sound_vol: Cell::new(1.0),
            torch_on: Cell::new(false),
            base_weather: RefCell::new(String::new()),
            wfx_name: RefCell::new(String::new()),
            wfx_playing: Cell::new(false),
            wfx_time_val: Cell::new(0.0),
            rain_factor_val: Cell::new(0.0),
            teleported_pos: Rc::default(),
            teleported_heading: Rc::default(),
            assume_sounds: Cell::new(false),
            assumed: Rc::default(),
            appdata_root: RefCell::new(String::new()),
            data_root: RefCell::new(String::new()),
            last_base: RefCell::new(String::new()),
            last_number: Cell::new(0),
        }
    }
}

impl DiskHost {
    pub fn set_roots(&self, data_dir: &str, appdata_dir: &str) {
        *self.data_root.borrow_mut() = lexically_clean_path(data_dir).unwrap_or_default();
        *self.appdata_root.borrow_mut() = lexically_clean_path(appdata_dir).unwrap_or_default();
    }

    fn ensure_write_allowed(&self, path: &str) -> Result<String, String> {
        let cleaned = lexically_clean_path(path)?;
        let appdata = self.appdata_root.borrow().clone();
        if appdata.is_empty() || !path_is_within(&cleaned, &appdata) {
            return Err("permission denied: path outside writable appdata sandbox".to_string());
        }
        Ok(cleaned)
    }
}

impl Host for DiskHost {
    fn log(&self, level: LogLevel, text: &str) {
        self.lines.borrow_mut().push((level, text.to_string()));
    }
    fn read_file(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(path)
            .ok()
            .or_else(|| std::fs::read(ignoring_case(path)?).ok())
    }
    fn file_exists(&self, path: &str) -> bool {
        let on_disk = |path: &str| {
            if std::path::Path::new(path).exists() {
                Some(std::path::PathBuf::from(path))
            } else {
                ignoring_case(path)
            }
        };
        if on_disk(path).is_some_and(|file| file.is_file()) {
            return true;
        }
        if !self.assume_sounds.get() {
            return false;
        }
        let l = lower(path);
        if !l.contains("/sounds/") || l.len() < 5 || !l.ends_with(".ogg") {
            return false;
        }
        // Only in folders the harness doesn't have at all: a folder that is here
        // answers for itself.
        let p = path.replace('\\', "/");
        if let Some(slash) = p.rfind('/')
            && on_disk(&p[..slash]).is_some_and(|folder| folder.is_dir())
        {
            return false;
        }
        // A numbered set (name1, name2, ...) is asked for one after the other: its
        // first file exists, and the rest don't. Any other name asked for on its own
        // exists.
        let end = l.len() - 4;
        let digits = l.as_bytes()[..end]
            .iter()
            .rev()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let base = &l[..end - digits];
        let n = if digits == 0 {
            0
        } else {
            crate::server_objects::atoi(&l[end - digits..end])
        };
        if n >= 2 && *self.last_base.borrow() == base && self.last_number.get() == n - 1 {
            self.last_base.borrow_mut().clear();
            return false;
        }
        *self.last_base.borrow_mut() = base.to_string();
        self.last_number.set(n);
        self.assumed.set(self.assumed.get() + 1);
        true
    }
    fn time_global(&self) -> u32 {
        self.time_ms.get()
    }
    fn game_time(&self) -> u64 {
        crate::game_time::generate_time(2012, 6, 1, 0, 0, 0, 0)
            + u64::from(self.days.get()) * 86_400_000
            + (f64::from(self.time_of_day.get()) * 1000.0) as u64
    }
    fn change_game_time(&self, days: u32, hours: u32, minutes: u32) {
        let added_s = hours as f32 * 3600.0 + minutes as f32 * 60.0;
        let total_s = self.time_of_day.get() + added_s;
        let extra_days = (total_s / 86_400.0).floor().max(0.0) as u32;
        self.days.set(
            self.days
                .get()
                .saturating_add(days)
                .saturating_add(extra_days),
        );
        self.time_of_day.set(total_s.rem_euclid(86_400.0));
    }
    fn time_factor(&self) -> f32 {
        self.time_factor_val.get()
    }
    fn set_time_factor(&self, factor: f32) {
        self.time_factor_val.set(factor.max(0.0));
    }
    fn sound_volume(&self) -> f32 {
        self.sound_vol.get()
    }
    fn set_sound_volume(&self, volume: f32) {
        self.sound_vol.set(volume.clamp(0.0, 1.0));
    }
    fn torch_enabled(&self) -> bool {
        self.torch_on.get()
    }
    fn set_torch_enabled(&self, enabled: bool) {
        self.torch_on.set(enabled);
    }
    fn set_weather(&self, name: &str, _now: bool) -> bool {
        if name.is_empty() {
            return false;
        }
        *self.base_weather.borrow_mut() = name.to_string();
        true
    }
    fn weather_name(&self) -> String {
        if self.wfx_playing.get() {
            self.wfx_name.borrow().clone()
        } else {
            self.base_weather.borrow().clone()
        }
    }
    fn set_weather_fx(&self, name: &str, from_time: f32) -> bool {
        let ok = !name.is_empty() && from_time >= 0.0;
        self.wfx_playing.set(ok);
        if ok {
            *self.wfx_name.borrow_mut() = name.to_string();
            self.wfx_time_val.set(from_time);
        }
        ok
    }
    fn stop_weather_fx(&self) {
        self.wfx_playing.set(false);
        self.wfx_name.borrow_mut().clear();
        self.wfx_time_val.set(0.0);
    }
    fn is_wfx_playing(&self) -> bool {
        self.wfx_playing.get()
    }
    fn wfx_time(&self) -> f32 {
        self.wfx_time_val.get()
    }
    fn rain_factor(&self) -> f32 {
        self.rain_factor_val.get()
    }
    fn set_actor_position(&self, position: [f32; 3]) {
        self.teleported_pos.set(Some(position));
    }
    fn set_actor_direction(&self, heading: f32) {
        self.teleported_heading.set(Some(heading));
    }
    fn list_files(&self, folder: &str, mask: &str) -> Vec<String> {
        let ending = lower(mask.trim_start_matches('*'));
        let folder = if std::path::Path::new(folder).is_dir() {
            std::path::PathBuf::from(folder)
        } else {
            ignoring_case(folder).unwrap_or_else(|| std::path::PathBuf::from(folder))
        };
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().is_file())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| lower(name).ends_with(&ending))
            .collect();
        names.sort();
        names
    }
    fn appdata_dir(&self) -> String {
        self.appdata_root.borrow().clone()
    }
    fn fs_metadata(&self, path: &str) -> Option<FsMetadata> {
        let found = if std::path::Path::new(path).exists() {
            std::path::PathBuf::from(path)
        } else {
            ignoring_case(path)?
        };
        let meta = std::fs::metadata(&found).ok()?;
        let unix = |t: std::io::Result<std::time::SystemTime>| -> u64 {
            t.ok()
                .and_then(|s| s.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs())
        };
        Some(FsMetadata {
            is_dir: meta.is_dir(),
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified_unix_secs: unix(meta.modified()),
            accessed_unix_secs: unix(meta.accessed()),
            created_unix_secs: unix(meta.created()),
            readonly: meta.permissions().readonly(),
        })
    }
    fn fs_read_dir(&self, path: &str) -> Result<Vec<FsDirEntry>, String> {
        let folder = if std::path::Path::new(path).is_dir() {
            std::path::PathBuf::from(path)
        } else if let Some(found) = ignoring_case(path).filter(|p| p.is_dir()) {
            found
        } else {
            return Err("No such file or directory".to_string());
        };
        let rd = std::fs::read_dir(folder).map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for entry in rd.flatten() {
            if let Ok(name) = entry.file_name().into_string() {
                let is_dir = entry.file_type().is_ok_and(|ft| ft.is_dir());
                out.push(FsDirEntry { name, is_dir });
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }
    fn fs_mkdir(&self, path: &str) -> Result<(), String> {
        let cleaned = self.ensure_write_allowed(path)?;
        std::fs::create_dir_all(&cleaned).map_err(|e| e.to_string())
    }
    fn fs_rmdir(&self, path: &str) -> Result<(), String> {
        let cleaned = self.ensure_write_allowed(path)?;
        std::fs::remove_dir(&cleaned).map_err(|e| e.to_string())
    }
    fn fs_touch(&self, path: &str, _atime: Option<u64>, _mtime: Option<u64>) -> Result<(), String> {
        let cleaned = self.ensure_write_allowed(path)?;
        if !std::path::Path::new(&cleaned).exists() {
            if let Some(parent) = std::path::Path::new(&cleaned).parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(false)
                .open(&cleaned)
                .map(|_| ())
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    fn write_file_bytes(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        let cleaned = self.ensure_write_allowed(path)?;
        if let Some(parent) = std::path::Path::new(&cleaned).parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&cleaned, bytes).map_err(|e| e.to_string())
    }
}

/// Lexically resolves `.` and `..` without touching the OS, rejecting NULs and UNC paths.
pub(crate) fn lexically_clean_path(raw: &str) -> Result<String, String> {
    if raw.contains('\0') {
        return Err("invalid path containing NUL".to_string());
    }
    let replaced = raw.trim().replace('\\', "/");
    if replaced.starts_with("//") {
        return Err("UNC paths are not allowed".to_string());
    }
    let (prefix, rest) = if replaced.len() >= 2 && replaced.as_bytes()[1] == b':' {
        (&replaced[..2], &replaced[2..])
    } else if let Some(stripped) = replaced.strip_prefix('/') {
        ("/", stripped)
    } else {
        ("", replaced.as_str())
    };
    let absolute = !prefix.is_empty();
    let mut parts: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            if parts.last().is_some_and(|&last| last != "..") {
                parts.pop();
            } else if absolute {
                return Err("path escapes root".to_string());
            } else {
                parts.push("..");
            }
        } else {
            parts.push(seg);
        }
    }
    let joined = parts.join("/");
    Ok(match prefix {
        "" => joined,
        "/" => format!("/{joined}"),
        drive => {
            if joined.is_empty() {
                drive.to_string()
            } else {
                format!("{drive}/{joined}")
            }
        }
    })
}

/// Case-insensitive component-boundary prefix check (`child` == `root` or `root/...`).
pub(crate) fn path_is_within(child: &str, root: &str) -> bool {
    let c = lower(child.trim_end_matches('/'));
    let r = lower(root.trim_end_matches('/'));
    if r.is_empty() {
        return false;
    }
    c == r || (c.starts_with(&r) && c.as_bytes().get(r.len()) == Some(&b'/'))
}

/// Returns the file a path names when the case of its letters is not minded, as
/// the games' configs name each other as Windows lets them ("M_dog.ltx" for
/// m_dog.ltx). `None` if there is none.
fn ignoring_case(path: &str) -> Option<std::path::PathBuf> {
    let path = path.replace('\\', "/");
    let mut found = std::path::PathBuf::from(if path.starts_with('/') { "/" } else { "" });
    for part in path.split('/').filter(|part| !part.is_empty()) {
        let exact = found.join(part);
        if exact.exists() {
            found = exact;
            continue;
        }
        let wanted = lower(part);
        let folder = if found.as_os_str().is_empty() {
            std::path::Path::new(".")
        } else {
            found.as_path()
        };
        let name = std::fs::read_dir(folder)
            .ok()?
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .find(|name| lower(name) == wanted)?;
        found.push(name);
    }
    Some(found)
}

/// The host's files as a config reads them.
struct HostFiles<'a>(&'a dyn Host);

impl IniFiles for HostFiles<'_> {
    fn read(&self, path: &str) -> Option<String> {
        self.0.read_file(path).map(|bytes| from_game_bytes(&bytes))
    }
    fn list(&self, folder: &str, mask: &str) -> Vec<String> {
        self.0.list_files(folder, mask)
    }
}

/// A config the scripts and the engine share. X-Ray hands out pointers to its
/// `CInifile`.
pub type SharedIni = Rc<RefCell<Ini>>;
/// Where `print()` and `log()` go.
pub type PrintFn = Rc<dyn Fn(&str)>;
/// The actor's statistics: the count and the points, per section and detail.
pub type ActorStatistics = BTreeMap<String, BTreeMap<String, (i32, i32)>>;

const AUTO_LOAD_TABLE: &CStr = c"XRAY_AutoLoadMetaTable";
static ENGINE_KEY_TAG: u8 = 0;

/// The engine as the functions it gives the scripts see it.
pub struct Core {
    self_weak: std::cell::OnceCell<std::rc::Weak<Core>>,
    host: Rc<dyn Host>,
    l: *mut lua_State,
    data_dir: String,
    scripts_dir: String,
    config_dir: String,
    /// Lower-case name to file.
    scripts: BTreeMap<String, String>,
    missing_files: RefCell<BTreeSet<String>>,
    reload_modules: Cell<bool>,
    missing: RefCell<Vec<String>>,
    unknown_globals: RefCell<BTreeSet<String>>,
    /// Where `print()` and `log()` go (the host's log when unset).
    pub print_handler: RefCell<Option<PrintFn>>,
    system_ini: RefCell<Option<SharedIni>>,
    game_ini: RefCell<Option<SharedIni>>,
    /// Shared with the UI's option controls.
    console: Rc<RefCell<Console>>,
    game_difficulty: Cell<i32>,
    factory: ObjectFactory,
    started: Cell<bool>,
    /// The actor's statistics (`CActorStatisticMgr`, Shadow of Chernobyl's
    /// `actor_stats`): the count and the points, per section and detail.
    pub actor_statistics: RefCell<ActorStatistics>,
    /// The people in the PDA's ranking (`add_human_to_top_list`).
    pub ranking: RefCell<BTreeSet<u16>>,
    /// Unlocked encyclopedia and diary article IDs (`Shadow of Chernobyl`).
    pub unlocked_articles: RefCell<Vec<String>>,
    graphs: RefCell<noolith_data::ai_graph::AiGraphs>,
    level_name: RefCell<String>,
    /// What the exports keep between calls, each its own.
    pub(crate) kept: crate::exports_game::Kept,
    /// What the server objects' constructors read, set when the simulator is made.
    pub server_config: RefCell<crate::server_objects::ServerConfig>,
    /// The simulator of the game being played.
    pub(crate) alife: RefCell<Option<Rc<crate::alife::ALife>>>,
    /// The game's all.spawn.
    pub(crate) all_spawn: RefCell<Option<Rc<noolith_data::game::all_spawn::AllSpawn>>>,
    /// The people and monsters that came onto the level or left it, for the host to
    /// show.
    pub alife_switches: RefCell<Vec<crate::alife::ALifeSwitch>>,
    /// The objects whose level objects are to be made or dropped: id, and online.
    pub(crate) pending_level_objects: RefCell<Vec<(u16, bool)>>,
    pub(crate) ui: RefCell<Option<Rc<RefCell<noolith_data::ui::core::Context>>>>,
    /// The game's UI, the main menu, the key bindings and the sequences (`ui`).
    pub(crate) ui_state: crate::ui::UiState,
    pub(crate) profile: crate::profile::Profile,
    pub(crate) map_spots: RefCell<crate::exports_level::MapSpots>,
    /// The objects on the level, by id.
    pub(crate) objects: RefCell<BTreeMap<u16, crate::game_object::ObjectRef>>,
    /// `Engine.Sheduler`, for the people and monsters on the level. The actor's
    /// frame is its host's.
    pub(crate) level_scheduler: RefCell<noolith_data::scheduler::ObjectScheduler>,
    pub(crate) hud_visible: Cell<bool>,
    pub(crate) weapon_shown: Cell<bool>,
    pub(crate) weapon_blocks: Cell<i32>,
    pub(crate) post_effectors: RefCell<crate::game_object::PostEffectorStore>,
    pub(crate) cam_effectors: RefCell<crate::exports_world::EffectorStore>,
    pub(crate) inside_level_changer: Cell<u16>,
    pub(crate) pending_level_change: RefCell<Option<crate::exports_world::LevelChange>>,
    pub(crate) prompted_level_change: RefCell<Option<crate::exports_world::LevelChange>>,
    /// The player as the game keeps them (their inventory and condition), when the
    /// host has one.
    game_actor: RefCell<Option<Rc<RefCell<noolith_data::game::actor::Actor>>>>,
    /// What the people's exports keep between calls.
    pub(crate) people: crate::exports_people::Kept,
    /// The traders' terms as the scripts set them.
    pub(crate) trade: crate::trade::TradeTerms,
    /// The actor's tasks and the news.
    pub(crate) tasks: crate::tasks::Tasks,
    /// The dialogs, the info portions and the one talk there can be.
    pub(crate) dialogs: crate::dialogs::Dialogs,
    /// The player's items and the actor's item objects, paired.
    pub(crate) actor_items: RefCell<crate::inventory::ActorItems>,
    /// The properties a planner found no evaluator for, each told once.
    pub(crate) planner_missing: RefCell<BTreeSet<u32>>,
    /// The game's stalker_ids, read once.
    pub(crate) stalker_ids: Cell<Option<crate::planner::StalkerIds>>,
    /// Ballistic shots emitted by online NPCs this frame (`(shot, shooter_id)`).
    pub(crate) npc_shots: RefCell<Vec<(noolith_data::game::weapon::Shot, u16)>>,
    /// Melee or headless hits dealt to the actor since last frame.
    pub(crate) pending_actor_hits: RefCell<Vec<noolith_data::game::combat::Hit>>,
    /// True when the front end traces `npc_shots` through 3D colliders (`BulletsPlugin`).
    pub(crate) external_ballistics: Cell<bool>,
    /// Per-engine virtual working directory (`lfs.currentdir` / `lfs.chdir`).
    pub(crate) virtual_cwd: RefCell<String>,
    /// Anomaly `ScriptLight` instances keyed by light handle ID.
    pub(crate) script_lights: RefCell<BTreeMap<u32, crate::exports_anomaly::ScriptLightState>>,
    /// Anomaly `ScriptGlow` instances keyed by glow handle ID.
    pub(crate) script_glows: RefCell<BTreeMap<u32, crate::exports_anomaly::ScriptGlowState>>,
    pub(crate) next_light_id: Cell<u32>,
    pub(crate) weather_paused: Cell<bool>,
    pub(crate) weather_overrides: RefCell<BTreeMap<String, crate::exports_anomaly::WeatherVal>>,
    pub(crate) weapon_lowered: Cell<bool>,
    pub(crate) active_cam: Cell<i32>,
    pub(crate) blocked_actions: Cell<u64>,
    pub(crate) hud_adjust_enabled: Cell<bool>,
    pub(crate) traceback_ref: Cell<c_int>,
    pub(crate) call_member_ref: Cell<c_int>,
    pub(crate) device_ref: Cell<c_int>,
}

unsafe fn pop_string(l: *mut lua_State) -> String {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let mut length = 0usize;
        let text = lua_tolstring(l, -1, &mut length);
        let result = if text.is_null() {
            "(error object is not a string)".to_string()
        } else {
            from_game_bytes(std::slice::from_raw_parts(text.cast::<u8>(), length))
        };
        lua_settop(l, -2);
        result
    }
}

pub(crate) unsafe fn push_text(l: *mut lua_State, text: &str) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        if text.is_ascii() {
            lua_pushlstring(l, text.as_ptr().cast(), text.len());
            return;
        }
        let mut stack_buf = [0u8; 256];
        if text.len() <= stack_buf.len() {
            let mut len = 0usize;
            for c in text.chars() {
                stack_buf[len] = if (c as u32) < 256 { c as u8 } else { b'?' };
                len += 1;
            }
            lua_pushlstring(l, stack_buf.as_ptr().cast(), len);
        } else {
            let bytes = to_game_bytes(text);
            lua_pushlstring(l, bytes.as_ptr().cast(), bytes.len());
        }
    }
}

/// Returns a value as `tostring` gives it. Where that fails (an object without
/// `__tostring`), the type and the address, as Lua's own.
unsafe fn describe(l: *mut lua_State, index: c_int) -> String {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let index = if index < 0 {
            lua_gettop(l) + index + 1
        } else {
            index
        };
        lua_getfield(l, LUA_GLOBALSINDEX, c"tostring".as_ptr());
        lua_pushvalue(l, index);
        if lua_pcall(l, 1, 1, 0) == 0 {
            let mut length = 0usize;
            let text = lua_tolstring(l, -1, &mut length);
            if !text.is_null() {
                let result = from_game_bytes(std::slice::from_raw_parts(text.cast::<u8>(), length));
                lua_settop(l, -2);
                return result;
            }
        }
        lua_settop(l, -2);
        let kind = CStr::from_ptr(lua_typename(l, lua_type(l, index)))
            .to_string_lossy()
            .into_owned();
        format!("{}: {:p}", kind, lua_topointer(l, index))
    }
}

/// Error text with a traceback for the value on top of the stack (`pcall`'s
/// message handler).
pub(crate) unsafe extern "C-unwind" fn traceback(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let mut message = lua_tolstring(l, 1, std::ptr::null_mut());
        if message.is_null() {
            lua_pushstring(l, c"(error object is not a string)".as_ptr());
            message = lua_tolstring(l, -1, std::ptr::null_mut());
        }
        luaL_traceback(l, l, message, 1);
        1
    }
}

/// Returns the core the state belongs to.
pub(crate) unsafe fn core_of<'a>(l: *mut lua_State) -> Option<&'a Core> {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_pushlightuserdata(l, (&raw const ENGINE_KEY_TAG).cast_mut().cast());
        lua_rawget(l, LUA_REGISTRYINDEX);
        let core = lua_touserdata(l, -1).cast::<Core>();
        lua_settop(l, -2);
        core.as_ref()
    }
}

impl Stack {
    /// Returns the engine this function was called from, or `None` for a Lua state
    /// without one.
    pub fn core(&self) -> Option<&Core> {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { core_of(self.l) }
    }

    /// Returns the argument as `print` shows it.
    pub fn describe(&mut self, index: i32) -> String {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { describe(self.l, index) }
    }
}

impl Core {
    /// Pushes the cached `traceback` C closure onto `l` without allocating a new closure.
    #[inline]
    pub(crate) unsafe fn push_traceback(&self, l: *mut lua_State) {
        // SAFETY: callers pass the live `lua_State` owned by this `Core`.
        unsafe {
            let r = self.traceback_ref.get();
            if r >= 0 {
                lua_rawgeti(l, LUA_REGISTRYINDEX, r);
            } else {
                lua_pushcclosure(l, traceback, 0);
                lua_pushvalue(l, -1);
                self.traceback_ref.set(luaL_ref(l, LUA_REGISTRYINDEX));
            }
        }
    }
    pub(crate) fn weak(&self) -> std::rc::Weak<Core> {
        self.self_weak.get().cloned().unwrap_or_default()
    }

    pub fn host(&self) -> &dyn Host {
        &*self.host
    }

    /// Returns the host, for what outlives a call (a script's sound stops when its
    /// object goes).
    pub(crate) fn host_shared(&self) -> Rc<dyn Host> {
        self.host.clone()
    }

    pub fn data_dir(&self) -> &str {
        &self.data_dir
    }

    pub fn config_dir(&self) -> &str {
        &self.config_dir
    }

    pub fn log(&self, level: LogLevel, text: &str) {
        self.host.log(level, text);
    }

    pub fn print(&self, text: &str) {
        let handler = self.print_handler.borrow().clone();
        match handler {
            Some(handler) => handler(text),
            None => self.host.log(LogLevel::Info, text),
        }
    }

    /// Notes an engine function the scripts called that isn't ported yet.
    pub fn report_missing(&self, name: &str) {
        if !self.missing.borrow().iter().any(|m| m == name) {
            self.missing.borrow_mut().push(name.to_string());
            self.host.log(
                LogLevel::Detail,
                &format!("Script engine function not ported yet: {name}"),
            );
        }
    }

    /// Returns the script engine functions the scripts called that aren't ported
    /// yet, in the order they were first called.
    pub fn missing_api(&self) -> Vec<String> {
        self.missing.borrow().clone()
    }

    /// Returns the globals the scripts read that nothing defines (X-Ray's auto-load
    /// found no script for them).
    pub fn unknown_globals(&self) -> BTreeSet<String> {
        self.unknown_globals.borrow().clone()
    }

    /// `level.get_game_difficulty()` (`game_difficulty`: novice 0, stalker 1,
    /// veteran 2 and master 3).
    pub fn game_difficulty(&self) -> i32 {
        self.game_difficulty.get()
    }

    pub fn set_game_difficulty(&self, difficulty: i32) {
        self.game_difficulty.set(difficulty);
    }

    /// Gives the console's variables (`CConsole`) to `f`, borrowed for the call.
    pub fn with_console<R>(&self, f: impl FnOnce(&mut Console) -> R) -> R {
        if let Ok(mut console) = self.console.try_borrow_mut() {
            f(&mut console)
        } else {
            let mut fallback = Console::new();
            f(&mut fallback)
        }
    }

    /// Runs a command as the console the scripts see: the variables, the commands
    /// the engine answers itself, then the host's.
    pub fn execute_console(&self, command: &str) {
        let text = command.trim_end_matches([' ', '\t', '\r', '\n']);
        if text.is_empty() {
            return;
        }
        // The console's variables ("snd_volume_eff 0.5"), then the commands the engine
        // answers itself.
        let before = self.console.borrow().variables().clone();
        let done = self.console.borrow_mut().execute(text);
        if done {
            // What changed is told to the host and the difficulty kept, as the C++
            // console's `onChanged` does.
            let after = self.console.borrow().variables().clone();
            for (name, value) in &after {
                if before.get(name) != Some(value) {
                    if name == "g_game_difficulty" {
                        self.game_difficulty
                            .set(self.console.borrow().get_token_id(name).max(0));
                    }
                    let shown = self.console.borrow().get_string(name);
                    self.host.console_variable_changed(name, &shown);
                }
            }
            return;
        }
        if text == "cfg_save" || text.starts_with("cfg_save ") {
            let saved = self.console.borrow().save_text() + &self.bindings_save_text();
            self.host.write_user_config(&saved);
            return;
        }
        if let Some(level) = text.strip_prefix("jump_to_level ") {
            let level = level.trim();
            if let Some(change) = self.jump_to_level_target(level) {
                *self.pending_level_change.borrow_mut() = Some(change);
                return;
            }
        }
        // The key bindings and the main menu.
        if self.ui_console(text) {
            return;
        }
        if self.host.execute_console(text) {
            return;
        }
        self.host.log(LogLevel::Detail, &format!("console: {text}"));
    }

    /// X-Ray's `pSettings` (system.ltx).
    pub fn system_ini(&self) -> SharedIni {
        let have = self.system_ini.borrow().clone();
        have.unwrap_or_else(|| {
            let ini = Rc::new(RefCell::new(self.open_config("system.ltx")));
            *self.system_ini.borrow_mut() = Some(ini.clone());
            ini
        })
    }

    /// X-Ray's `pGameIni` (game.ltx).
    pub fn game_ini(&self) -> SharedIni {
        let have = self.game_ini.borrow().clone();
        have.unwrap_or_else(|| {
            let ini = Rc::new(RefCell::new(self.open_config("game.ltx")));
            *self.game_ini.borrow_mut() = Some(ini.clone());
            ini
        })
    }

    /// Sets the player the host keeps, which lives across levels and script
    /// restarts.
    pub fn set_game_actor(&self, actor: Option<Rc<RefCell<noolith_data::game::actor::Actor>>>) {
        *self.game_actor.borrow_mut() = actor;
    }

    pub fn game_actor(&self) -> Option<Rc<RefCell<noolith_data::game::actor::Actor>>> {
        self.game_actor.borrow().clone()
    }

    /// Enables or disables external 3D ballistics consumption (`BulletsPlugin`).
    pub fn set_external_ballistics(&self, enabled: bool) {
        self.external_ballistics.set(enabled);
    }

    pub fn external_ballistics(&self) -> bool {
        self.external_ballistics.get()
    }

    /// Drains ballistic shots fired by online NPCs since the last call.
    pub fn take_npc_shots(&self) -> Vec<(noolith_data::game::weapon::Shot, u16)> {
        std::mem::take(&mut *self.npc_shots.borrow_mut())
    }

    /// Drains melee or direct hits dealt to the actor since the last call.
    pub fn take_actor_hits(&self) -> Vec<noolith_data::game::combat::Hit> {
        std::mem::take(&mut *self.pending_actor_hits.borrow_mut())
    }

    /// Returns whether the UI's context (its fonts, textures and string table) has
    /// been loaded (`Engine::HasUiContext`). It is loaded when first needed.
    pub fn has_ui_context(&self) -> bool {
        self.ui.borrow().is_some()
    }

    pub fn ui_context(&self) -> Rc<RefCell<noolith_data::ui::core::Context>> {
        if let Some(have) = self.ui.borrow().clone() {
            return have;
        }
        // The UI asks for "configs/...", and Shadow of Chernobyl's folder is "config"
        // (`config_dir` knows).
        let (root, configs) = (self.data_dir.clone(), self.config_dir.clone());
        let on_disk = move |path: &str| {
            if path == "configs" || path.starts_with("configs/") {
                format!("{configs}{}", &path[7..])
            } else {
                format!("{root}/{path}")
            }
        };
        let (read_host, list_host, list_path) =
            (self.host.clone(), self.host.clone(), on_disk.clone());
        let fs = noolith_data::ui::core::FileSystem {
            read: Rc::new(move |path: &str| {
                read_host
                    .read_file(&on_disk(path))
                    .map(|bytes| from_game_bytes(&bytes))
            }),
            list: Rc::new(move |folder: &str, mask: &str| {
                list_host.list_files(&list_path(folder), mask)
            }),
        };
        // The context the windows reach is the thread's current one, as with the C++
        // library's single `UI()`.
        let context = noolith_data::ui::core::Context::new_shared();
        let FrameInfo { width, height, .. } = self.host.frame();
        noolith_data::ui::core::load_ui(&context, &fs, width as f32, height as f32);
        {
            let mut c = context.borrow_mut();
            c.console = Some(self.console.clone());
            let (sound_host, texture_host) = (self.host.clone(), self.host.clone());
            c.play_sound = Some(Box::new(move |sound: &str| sound_host.play_ui_sound(sound)));
            c.texture_size = Some(Box::new(move |texture: &str| {
                let (w, h) = texture_host.texture_size(texture).unwrap_or((0.0, 0.0));
                noolith_data::ui::core::Vec2::new(w, h)
            }));
            for warning in c.warnings() {
                self.host.log(LogLevel::Warning, &format!("UI: {warning}"));
            }
        }
        *self.ui.borrow_mut() = Some(context.clone());
        context
    }

    /// Opens an ini file from the configs folder, such as "misc\\smart_names.ltx".
    pub fn open_config(&self, relative: &str) -> Ini {
        Ini::load(
            &format!("{}/{}", self.config_dir, relative.replace('\\', "/")),
            &HostFiles(&*self.host),
        )
    }

    pub fn parse_config(&self, text: &str) -> Ini {
        Ini::parse(
            text,
            &format!("{}/", self.config_dir),
            &HostFiles(&*self.host),
        )
    }

    /// Writable appdata directory (`Host::appdata_dir` if configured, otherwise `<data_dir>/appdata`).
    pub fn appdata_root_dir(&self) -> String {
        let host_dir = self.host.appdata_dir();
        let raw = if host_dir.is_empty() {
            format!("{}/appdata", self.data_dir)
        } else {
            host_dir
        };
        lexically_clean_path(&raw).unwrap_or_else(|_| format!("{}/appdata", self.data_dir))
    }

    pub fn virtual_cwd(&self) -> String {
        self.virtual_cwd.borrow().clone()
    }

    pub fn set_virtual_cwd(&self, cwd: &str) {
        *self.virtual_cwd.borrow_mut() = cwd.trim_end_matches('/').to_string();
    }

    /// Resolves a read path inside `{appdata_root_dir, saves_root, data_dir}`, returning
    /// candidate normalized paths (appdata overlay first, then data_dir) or an error if
    /// the path escapes the game sandbox.
    pub fn resolve_sandbox_read_candidates(&self, raw: &str) -> Result<Vec<String>, String> {
        let cleaned = lexically_clean_path(raw)?;
        let appdata = self.appdata_root_dir();
        let saves = lexically_clean_path(&self.saves_root()).unwrap_or_default();
        let data = lexically_clean_path(&self.data_dir).unwrap_or_else(|_| self.data_dir.clone());
        let is_abs =
            cleaned.starts_with('/') || (cleaned.len() >= 2 && cleaned.as_bytes()[1] == b':');
        if is_abs {
            if path_is_within(&cleaned, &appdata)
                || (!saves.is_empty() && path_is_within(&cleaned, &saves))
                || path_is_within(&cleaned, &data)
            {
                return Ok(vec![cleaned]);
            }
            return Err("permission denied: path outside game sandbox".to_string());
        }
        if cleaned.starts_with("..") {
            let cwd = self.virtual_cwd();
            let joined = lexically_clean_path(&format!("{cwd}/{cleaned}"))?;
            if path_is_within(&joined, &appdata)
                || (!saves.is_empty() && path_is_within(&joined, &saves))
                || path_is_within(&joined, &data)
            {
                return Ok(vec![joined]);
            }
            return Err("permission denied: path escapes game sandbox".to_string());
        }
        let mut out = Vec::new();
        if cleaned == "appdata" || cleaned.starts_with("appdata/") {
            let suffix = cleaned.strip_prefix("appdata").unwrap_or("");
            out.push(format!("{appdata}{suffix}"));
        }
        let stripped = cleaned.strip_prefix("gamedata/").unwrap_or(&cleaned);
        let cwd = self.virtual_cwd();
        if cwd != data {
            let from_cwd = lexically_clean_path(&format!("{cwd}/{cleaned}"))?;
            if path_is_within(&from_cwd, &appdata) || path_is_within(&from_cwd, &data) {
                out.push(from_cwd);
            }
        }
        let in_appdata = lexically_clean_path(&format!("{appdata}/{stripped}"))?;
        if path_is_within(&in_appdata, &appdata) && !out.contains(&in_appdata) {
            out.push(in_appdata);
        }
        let in_data = lexically_clean_path(&format!("{data}/{stripped}"))?;
        if path_is_within(&in_data, &data) && !out.contains(&in_data) {
            out.push(in_data);
        }
        if out.is_empty() {
            Err("permission denied: path outside game sandbox".to_string())
        } else {
            Ok(out)
        }
    }

    /// Resolves a write path strictly inside `{appdata_root_dir, saves_root}`.
    pub fn resolve_sandbox_write(&self, raw: &str) -> Result<String, String> {
        let cleaned = lexically_clean_path(raw)?;
        let appdata = self.appdata_root_dir();
        let saves = lexically_clean_path(&self.saves_root()).unwrap_or_default();
        let is_abs =
            cleaned.starts_with('/') || (cleaned.len() >= 2 && cleaned.as_bytes()[1] == b':');
        if is_abs {
            if path_is_within(&cleaned, &appdata)
                || (!saves.is_empty() && path_is_within(&cleaned, &saves))
            {
                return Ok(cleaned);
            }
            return Err("permission denied: write path outside appdata sandbox".to_string());
        }
        if cleaned.starts_with("..") {
            let cwd = self.virtual_cwd();
            let joined = lexically_clean_path(&format!("{cwd}/{cleaned}"))?;
            if path_is_within(&joined, &appdata)
                || (!saves.is_empty() && path_is_within(&joined, &saves))
            {
                return Ok(joined);
            }
            return Err("permission denied: write path escapes appdata sandbox".to_string());
        }
        let rel = cleaned
            .strip_prefix("appdata/")
            .unwrap_or(if cleaned == "appdata" { "" } else { &cleaned });
        let target = if rel.is_empty() {
            appdata.clone()
        } else {
            lexically_clean_path(&format!("{appdata}/{rel}"))?
        };
        if path_is_within(&target, &appdata) {
            Ok(target)
        } else {
            Err("permission denied: write path escapes appdata sandbox".to_string())
        }
    }

    /// Opens an ini by sandboxed path or `$game_config$`-relative name, optionally skipping load.
    pub fn open_ini_path(&self, path: &str, load: bool) -> Ini {
        let norm = path.replace('\\', "/");
        let appdata = self.appdata_root_dir();
        let data = lexically_clean_path(&self.data_dir).unwrap_or_else(|_| self.data_dir.clone());
        let is_explicit = norm.starts_with("appdata/")
            || norm.starts_with("gamedata/")
            || path_is_within(&norm, &appdata)
            || path_is_within(&norm, &data);
        if is_explicit {
            let target = if norm.starts_with("appdata/") || path_is_within(&norm, &appdata) {
                self.resolve_sandbox_write(&norm).unwrap_or(norm)
            } else {
                self.resolve_sandbox_read_candidates(&norm)
                    .ok()
                    .and_then(|mut c| {
                        c.iter()
                            .find(|p| self.host.file_exists(p))
                            .cloned()
                            .or_else(|| c.drain(..).next())
                    })
                    .unwrap_or(norm)
            };
            if load {
                Ini::load(&target, &HostFiles(&*self.host))
            } else {
                let mut ini = Ini::new();
                ini.set_file_name(&target);
                ini
            }
        } else if load {
            self.open_config(&norm)
        } else {
            let mut ini = Ini::new();
            ini.set_file_name(&format!("{}/{norm}", self.config_dir));
            ini
        }
    }

    pub(crate) fn state(&self) -> *mut lua_State {
        self.l
    }

    /// Returns the AI graphs (`game_graph()`, `level.vertex_position` and the
    /// rest), read on first use.
    pub fn graphs(&self) -> &RefCell<noolith_data::ai_graph::AiGraphs> {
        &self.graphs
    }

    /// Returns the level the objects are on (`level.name()`).
    pub fn level_name(&self) -> String {
        self.level_name.borrow().clone()
    }

    pub fn set_level_name(&self, name: &str) {
        *self.level_name.borrow_mut() = name.to_string();
    }

    /// Returns X-Ray's object factory: the engine's classes and the scripts'.
    pub fn factory(&self) -> &ObjectFactory {
        &self.factory
    }

    pub fn is_started(&self) -> bool {
        self.started.get()
    }

    /// `CScriptEngine::function_object`: finds "namespace.name" (loading the
    /// namespace) of the given Lua type, and leaves it on top of the stack when
    /// found.
    pub(crate) fn function_object(&self, name: &str, lua_kind: c_int) -> bool {
        if name.is_empty() {
            return false;
        }
        let (namespace, member) = match name.rfind('.') {
            Some(dot) => {
                let namespace = &name[..dot];
                if namespace != GLOBAL_NAMESPACE {
                    self.process_file(namespace.split('.').next().unwrap_or(namespace), false);
                }
                (namespace, &name[dot + 1..])
            }
            None => (GLOBAL_NAMESPACE, name),
        };
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let l = self.l;
            // `CScriptEngine::object`: the namespace's own fields only (raw), so that
            // neither a global of the same name (the namespace's `__index` is `_G`) nor the
            // auto-load of a script by that name answers.
            push_text(l, GLOBAL_NAMESPACE);
            lua_rawget(l, LUA_GLOBALSINDEX);
            if namespace != GLOBAL_NAMESPACE {
                for part in namespace.split('.') {
                    if lua_type(l, -1) != LUA_TTABLE {
                        break;
                    }
                    push_text(l, part);
                    lua_rawget(l, -2);
                    lua_remove(l, -2);
                }
            }
            if lua_type(l, -1) != LUA_TTABLE {
                lua_settop(l, -2);
                return false;
            }
            push_text(l, member);
            lua_rawget(l, -2);
            lua_remove(l, -2);
            if lua_type(l, -1) != lua_kind {
                lua_settop(l, -2);
                return false;
            }
            true
        }
    }

    /// Calls a function by its full name, such as "_G.start_game_callback" or
    /// "xr_logic.foo", without arguments.
    pub fn call_function(&self, name: &str) -> Result<(), String> {
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let top = lua_gettop(self.l);
            if !self.function_object(name, LUA_TFUNCTION) {
                return Err(format!("there is no function {name}"));
            }
            let outcome = self.call(0, 0);
            lua_settop(self.l, top);
            outcome
        }
    }

    /// Runs the class registrators and the common scripts of script.ltx (the middle
    /// of `Start`).
    fn run_registrators(&self) -> bool {
        let mut ok = true;
        // `CAI_Space::RegisterScriptClasses`: script.ltx's [common]
        // `class_registrators`, each called with the factory.
        let script_ltx = self.open_config("script.ltx");
        let l = self.l;
        if script_ltx.section_exist("common") {
            let list = script_ltx
                .read_string("common", "class_registrators")
                .unwrap_or("")
                .to_string();
            for i in 0..item_count(&list, ',') {
                let name = get_item(&list, i, ',');
                // SAFETY: the engine's own Lua state, which lives as long as the engine does.
                unsafe {
                    let top = lua_gettop(l);
                    if !self.function_object(&name, LUA_TFUNCTION) {
                        self.host.log(
                            LogLevel::Error,
                            &format!("Cannot load class registrator {name}!"),
                        );
                        ok = false;
                        lua_settop(l, top);
                        continue;
                    }
                    let pushed = Stack { l }.push_object(FactoryHandle);
                    if let Err(error) = pushed.and_then(|()| self.call(1, 0)) {
                        self.host.log(LogLevel::Error, &error);
                        ok = false;
                    }
                    lua_settop(l, top);
                }
            }
        }
        ok
    }

    /// `CAI_Space::LoadCommonScripts`: script.ltx's [common] `script`, each loaded
    /// into the global namespace with its `<name>_initialize` called
    /// (`CScriptEngine::load_file`).
    fn load_common_scripts(&self) -> bool {
        let mut ok = true;
        let script_ltx = self.open_config("script.ltx");
        let list = script_ltx
            .read_string("common", "script")
            .unwrap_or("")
            .to_string();
        for i in 0..item_count(&list, ',') {
            let name = get_item(&list, i, ',');
            if !self.process_file(&name, true) {
                ok = false;
                continue;
            }
            // SAFETY: the engine's own Lua state, which lives as long as the engine does.
            unsafe {
                let top = lua_gettop(self.l);
                if self.function_object(&format!("{name}_initialize"), LUA_TFUNCTION)
                    && let Err(error) = self.call(0, 0)
                {
                    self.host.log(LogLevel::Error, &error);
                    ok = false;
                }
                lua_settop(self.l, top);
            }
        }
        ok
    }

    pub fn scripts_dir(&self) -> &str {
        &self.scripts_dir
    }

    /// Returns whether the globals have something under the name, without looking
    /// for a script of it.
    pub fn global_defined(&self, name: &str) -> bool {
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            push_text(self.l, name);
            lua_rawget(self.l, LUA_GLOBALSINDEX);
            let defined = lua_type(self.l, -1) != LUA_TNIL;
            lua_settop(self.l, -2);
            defined
        }
    }

    /// Runs Lua the engine wrote itself (as plain globals), and leaves the stack as
    /// it was.
    pub(crate) fn run_chunk(&self, code: &[u8], chunk: &str) -> Result<(), String> {
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let top = lua_gettop(self.l);
            let outcome = self
                .load_buffer(code, chunk, "")
                .and_then(|()| self.call(0, 0));
            lua_settop(self.l, top);
            outcome
        }
    }

    pub fn script_exists(&self, name: &str) -> bool {
        self.scripts.contains_key(&lower(name))
    }

    pub fn script_names(&self) -> Vec<String> {
        self.scripts.keys().cloned().collect()
    }

    /// Runs the function under the arguments on the stack, with a traceback for its
    /// errors.
    unsafe fn call(&self, args: c_int, results: c_int) -> Result<(), String> {
        // SAFETY: the engine's own state, with the function and its arguments on top.
        unsafe {
            let l = self.l;
            let function = lua_gettop(l) - args;
            lua_pushcclosure(l, traceback, 0);
            lua_insert(l, function);
            let result = lua_pcall(l, args, results, function);
            let outcome = if result != 0 {
                Err(pop_string(l))
            } else {
                Ok(())
            };
            lua_remove(l, function);
            outcome
        }
    }

    /// Compiles a script's text under its namespace's header, and leaves the chunk
    /// on the stack.
    unsafe fn load_buffer(&self, text: &[u8], chunk: &str, namespace: &str) -> Result<(), String> {
        // SAFETY: the engine's own state, which lives as long as the engine does.
        unsafe {
            let mut buffer: Vec<u8> = Vec::with_capacity(text.len() + 160);
            if !namespace.is_empty() && namespace != GLOBAL_NAMESPACE {
                // X-Ray's `file_header_old` (script_engine.cpp), on the script's first line so
                // that its line numbers stay: the namespace table "this", stored as
                // <namespace>, is the script's environment.
                let (mut open, mut close) = (String::new(), String::new());
                for (i, part) in namespace.split('.').enumerate() {
                    if part.is_empty() {
                        return Err(format!("the namespace name {namespace} is incorrect"));
                    }
                    if i > 0 {
                        open.push('{');
                        close.push('}');
                    }
                    open.push_str(part);
                    open.push('=');
                }
                let header = format!(
                    "local function script_name() return \"{namespace}\" end local this = {{}} {open} this {close} setmetatable(this, {{__index = _G}}) setfenv(1, this) "
                );
                buffer.extend_from_slice(&to_game_bytes(&header));
            }
            buffer.extend_from_slice(text);
            let name = CString::new(to_game_bytes(chunk))
                .map_err(|_| "a chunk's name has a NUL in it".to_string())?;
            if luaL_loadbuffer(self.l, buffer.as_ptr().cast(), buffer.len(), name.as_ptr()) != 0 {
                return Err(pop_string(self.l));
            }
            Ok(())
        }
    }

    fn chunk_name(file: &str) -> String {
        format!(
            "@scripts\\{}",
            &file[file.rfind('/').map_or(0, |at| at + 1)..]
        )
    }

    fn do_file(&self, file: &str, namespace: &str) -> bool {
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let top = lua_gettop(self.l);
            let Some(text) = self.host.read_file(file) else {
                self.host
                    .log(LogLevel::Error, &format!("Cannot open file \"{file}\""));
                return false;
            };
            let outcome = self
                .load_buffer(&text, &Self::chunk_name(file), namespace)
                .and_then(|()| self.call(0, 0));
            if let Err(error) = &outcome {
                self.host.log(LogLevel::Error, error);
            }
            lua_settop(self.l, top);
            outcome.is_ok()
        }
    }

    pub fn load_global_namespace(&self) -> bool {
        let save = self.reload_modules.replace(true);
        let ok = self.process_file(GLOBAL_NAMESPACE, false);
        self.reload_modules.set(save);
        ok
    }

    /// `CScriptEngine::process_file_if_exists`: loads a namespace's script unless
    /// it's loaded.
    pub fn process_file(&self, name: &str, warn_if_missing: bool) -> bool {
        let key = lower(name);
        if !warn_if_missing && self.missing_files.borrow().contains(&key) {
            return false;
        }
        if self.reload_modules.get() || (!name.is_empty() && !self.namespace_loaded(name)) {
            let Some(file) = self
                .scripts
                .get(if key.is_empty() { "_g" } else { key.as_str() })
            else {
                if warn_if_missing {
                    self.host.log(
                        LogLevel::Error,
                        &format!("Cannot open file \"{name}.script\""),
                    );
                } else {
                    self.missing_files.borrow_mut().insert(key);
                }
                return false;
            };
            self.reload_modules.set(false);
            return self.do_file(
                file,
                if name.is_empty() {
                    GLOBAL_NAMESPACE
                } else {
                    name
                },
            );
        }
        true
    }

    pub fn namespace_loaded(&self, name: &str) -> bool {
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let l = self.l;
            let top = lua_gettop(l);
            push_text(l, GLOBAL_NAMESPACE);
            lua_rawget(l, LUA_GLOBALSINDEX);
            let mut loaded = !name.is_empty();
            for part in name.split('.') {
                if part.is_empty() || lua_type(l, -1) != LUA_TTABLE {
                    loaded = false;
                    break;
                }
                push_text(l, part);
                lua_rawget(l, -2);
                lua_remove(l, -2);
                if lua_type(l, -1) == LUA_TNIL {
                    loaded = false;
                    break;
                }
                if lua_type(l, -1) != LUA_TTABLE {
                    self.host.log(LogLevel::Error, &format!("The namespace name {name} is already used by something that isn't a table."));
                    loaded = false;
                    break;
                }
            }
            lua_settop(l, top);
            loaded
        }
    }

    fn script_text(&self, name: &str) -> Result<(&String, Vec<u8>), String> {
        let file = self
            .scripts
            .get(&lower(name))
            .ok_or_else(|| format!("there is no script {name}"))?;
        let text = self
            .host
            .read_file(file)
            .ok_or_else(|| format!("cannot read {file}"))?;
        Ok((file, text))
    }

    /// Compiles a script inside its namespace header without running it.
    pub fn compile_script(&self, name: &str) -> Result<(), String> {
        let (file, text) = self.script_text(name)?;
        let namespace = if lower(name) == "_g" {
            GLOBAL_NAMESPACE
        } else {
            name
        };
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            self.load_buffer(&text, &Self::chunk_name(file), namespace)?;
            lua_settop(self.l, -2);
        }
        Ok(())
    }

    /// Runs a script's namespace (its top level), even if it ran already.
    pub fn run_script(&self, name: &str) -> Result<(), String> {
        let (file, text) = self.script_text(name)?;
        let namespace = if lower(name) == "_g" {
            GLOBAL_NAMESPACE
        } else {
            name
        };
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let top = lua_gettop(self.l);
            let outcome = self
                .load_buffer(&text, &Self::chunk_name(file), namespace)
                .and_then(|()| self.call(0, 0));
            lua_settop(self.l, top);
            outcome
        }
    }

    /// Runs a piece of Lua, and returns an expression's values as `print` shows
    /// them, or runs statements.
    pub fn run_string(&self, code: &str) -> Result<Vec<String>, String> {
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let l = self.l;
            let top = lua_gettop(l);
            let expression = to_game_bytes(&format!("return {code}"));
            if luaL_loadbuffer(
                l,
                expression.as_ptr().cast(),
                expression.len(),
                c"=console".as_ptr(),
            ) != 0
            {
                lua_settop(l, -2);
                let statements = to_game_bytes(code);
                if luaL_loadbuffer(
                    l,
                    statements.as_ptr().cast(),
                    statements.len(),
                    c"=console".as_ptr(),
                ) != 0
                {
                    let error = pop_string(l);
                    lua_settop(l, top);
                    return Err(error);
                }
            }
            let outcome = self
                .call(0, LUA_MULTRET)
                .map(|()| (top + 1..=lua_gettop(l)).map(|i| describe(l, i)).collect());
            lua_settop(l, top);
            outcome
        }
    }
}

fn auto_load(stack: &mut Stack) -> Result<i32, String> {
    // SAFETY: the state that called this function, live while the function runs.
    unsafe {
        let l = stack.l;
        if lua_gettop(l) < 2
            || lua_type(l, 1) != LUA_TTABLE
            || !matches!(lua_type(l, 2), LUA_TSTRING | LUA_TNUMBER)
        {
            lua_pushnil(l);
            return Ok(1);
        }
        if let Some(core) = core_of(l) {
            let name = stack.string(2)?;
            if !core.process_file(&name, false) && !core.script_exists(&name) {
                core.unknown_globals.borrow_mut().insert(name);
            }
        }
        lua_settop(l, 2);
        lua_rawget(l, 1);
        Ok(1)
    }
}

fn print_fn(stack: &mut Stack) -> Result<i32, String> {
    let mut line = String::new();
    for i in 1..=stack.top() {
        if i > 1 {
            line.push('\t');
        }
        line += &stack.describe(i);
    }
    if let Some(core) = stack.core() {
        core.print(&line);
    }
    Ok(0)
}

fn missing_fn(stack: &mut Stack) -> Result<i32, String> {
    if let (Some(core), Ok(name)) = (stack.core(), stack.string(1)) {
        core.report_missing(&name);
    }
    Ok(0)
}

/// `require("scripts.folder.file")` loads <game
/// data>/scripts/folder/file.script (`gamedata_module_loader`).
fn require_loader(stack: &mut Stack) -> Result<i32, String> {
    let (Some(core), Ok(module)) = (stack.core(), stack.string(1)) else {
        return Ok(0);
    };
    let name = module.replace('.', "/");
    // Anomaly's scripts require modules by their name alone
    // (`require("lua_extensions")`) from the scripts folder, which is looked at
    // after the game data's root.
    let mut path = format!("{}/{}.script", core.data_dir, name);
    let text = match core.host.read_file(&path) {
        Some(text) => text,
        None => {
            let in_scripts = format!("{}/{}.script", core.scripts_dir, name);
            match core.host.read_file(&in_scripts) {
                Some(text) => {
                    path = in_scripts;
                    text
                }
                None => {
                    // SAFETY: the state that called this function, live while the function runs.
                    unsafe {
                        push_text(
                            stack.l,
                            &format!("\n\tno file '{path}' or '{in_scripts}' in the game data"),
                        )
                    };
                    return Ok(1);
                }
            }
        }
    };
    let chunk = CString::new(to_game_bytes(&format!("@{path}")))
        .map_err(|_| "a module's path has a NUL in it".to_string())?;
    // SAFETY: the state that called this function, live while the function runs.
    unsafe {
        if luaL_loadbuffer(stack.l, text.as_ptr().cast(), text.len(), chunk.as_ptr()) != 0 {
            return Err(pop_string(stack.l));
        }
    }
    Ok(1)
}

/// The script engine: a Lua state with the engine's exports, over a converted
/// game's folder.
pub struct Engine {
    // `lua` drops before `core`, so the `Rc<Core>` allocation stays valid until
    // `lua_close` finishes.
    lua: Lua,
    core: Rc<Core>,
}

impl Drop for Engine {
    fn drop(&mut self) {
        // The level's objects and the simulator go while the state is there, as they
        // hold script objects in its registry (`~Engine` in the C++).
        self.core.destroy_all_objects();
        // The main menu's start dialog is a script object too.
        self.core.release_main_menu();
        if let Some(old) = self.core.alife.borrow_mut().take() {
            old.forget(&self.core);
        }
        if self.core.is_profiling() {
            // SAFETY: the engine's own Lua state, which lives as long as the engine does.
            unsafe { luaJIT_profile_stop(self.core.state()) };
        }
        // SAFETY: clearing the registry pointer and cached refs before `lua_close` runs finalizers.
        unsafe {
            for cell in [
                &self.core.traceback_ref,
                &self.core.call_member_ref,
                &self.core.device_ref,
            ] {
                let r = cell.replace(LUA_NOREF);
                if r >= 0 {
                    luaL_unref(self.core.l, LUA_REGISTRYINDEX, r);
                }
            }
            lua_pushlightuserdata(self.core.l, (&raw const ENGINE_KEY_TAG).cast_mut().cast());
            lua_pushnil(self.core.l);
            lua_rawset(self.core.l, LUA_REGISTRYINDEX);
        }
    }
}

impl Engine {
    /// Makes the engine. `data_dir` is a converted game's folder, with scripts\ and
    /// configs\ inside it.
    pub fn new(host: Box<dyn Host>, data_dir: &str) -> Engine {
        let mut data_dir = data_dir.replace('\\', "/");
        if data_dir.ends_with('/') {
            data_dir.pop();
        }
        let scripts_dir = format!("{data_dir}/scripts");
        let mut config_dir = format!("{data_dir}/configs");
        if host
            .read_file(&format!("{config_dir}/system.ltx"))
            .is_none()
        {
            // The folder's name in some installs.
            config_dir = format!("{data_dir}/config");
        }
        let mut scripts = BTreeMap::new();
        for file in host.list_files(&scripts_dir, "*.script") {
            let stem = file.rfind('.').map_or(file.as_str(), |dot| &file[..dot]);
            scripts.insert(lower(stem), format!("{scripts_dir}/{file}"));
        }
        // The console's variables: the player's saved ones over the defaults.
        let mut console = Console::new();
        if let Some(user_config) = host.read_user_config() {
            console.load_text(&user_config);
        }
        let game_difficulty = console.get_token_id("g_game_difficulty").max(0);
        let mut lua = Lua::new();
        let l = lua.raw();
        let data_dir_copy = data_dir.clone();
        let core = Rc::new(Core {
            self_weak: std::cell::OnceCell::new(),
            host: Rc::from(host),
            l,
            data_dir,
            scripts_dir,
            config_dir,
            scripts,
            missing_files: RefCell::new(BTreeSet::new()),
            reload_modules: Cell::new(false),
            missing: RefCell::new(Vec::new()),
            unknown_globals: RefCell::new(BTreeSet::new()),
            print_handler: RefCell::new(None),
            system_ini: RefCell::new(None),
            game_ini: RefCell::new(None),
            console: Rc::new(RefCell::new(console)),
            game_difficulty: Cell::new(game_difficulty),
            factory: ObjectFactory::default(),
            started: Cell::new(false),
            actor_statistics: RefCell::new(BTreeMap::new()),
            ranking: RefCell::new(BTreeSet::new()),
            unlocked_articles: RefCell::new(Vec::new()),
            graphs: RefCell::new(noolith_data::ai_graph::AiGraphs::new(&data_dir_copy)),
            level_name: RefCell::new(String::new()),
            kept: Default::default(),
            server_config: Default::default(),
            alife: RefCell::new(None),
            all_spawn: RefCell::new(None),
            alife_switches: RefCell::new(Vec::new()),
            pending_level_objects: RefCell::new(Vec::new()),
            ui_state: Default::default(),
            profile: Default::default(),
            ui: RefCell::new(None),
            map_spots: RefCell::new(BTreeMap::new()),
            objects: RefCell::new(BTreeMap::new()),
            level_scheduler: RefCell::new(noolith_data::scheduler::ObjectScheduler::new()),
            hud_visible: Cell::new(true),
            weapon_shown: Cell::new(true),
            weapon_blocks: Cell::new(0),
            post_effectors: Default::default(),
            cam_effectors: Default::default(),
            inside_level_changer: Cell::new(0xFFFF),
            pending_level_change: RefCell::new(None),
            prompted_level_change: RefCell::new(None),
            game_actor: RefCell::new(None),
            people: Default::default(),
            trade: Default::default(),
            tasks: Default::default(),
            dialogs: Default::default(),
            actor_items: RefCell::default(),
            planner_missing: RefCell::default(),
            stalker_ids: Cell::new(None),
            npc_shots: RefCell::default(),
            pending_actor_hits: RefCell::default(),
            external_ballistics: Cell::new(false),
            virtual_cwd: RefCell::new(data_dir_copy.clone()),
            script_lights: RefCell::default(),
            script_glows: RefCell::default(),
            next_light_id: Cell::new(1),
            weather_paused: Cell::new(false),
            weather_overrides: RefCell::default(),
            weapon_lowered: Cell::new(false),
            active_cam: Cell::new(0),
            blocked_actions: Cell::new(0),
            hud_adjust_enabled: Cell::new(false),
            traceback_ref: Cell::new(LUA_NOREF),
            call_member_ref: Cell::new(LUA_NOREF),
            device_ref: Cell::new(LUA_NOREF),
        });
        let _ = core.self_weak.set(Rc::downgrade(&core));
        let core_ptr = Rc::as_ptr(&core);
        // SAFETY: `core_ptr` comes from `Rc::as_ptr(&core)`, which never moves and
        // outlives `lua` (and `Engine::drop` clears `ENGINE_KEY_TAG` before `lua_close`).
        unsafe {
            lua_pushlightuserdata(l, (&raw const ENGINE_KEY_TAG).cast_mut().cast());
            lua_pushlightuserdata(l, core_ptr.cast_mut().cast::<c_void>());
            lua_rawset(l, LUA_REGISTRYINDEX);
        }
        let mut engine = Engine { lua, core };
        if let Err(error) = crate::exports::register_all(&mut engine.lua) {
            engine.core.host.log(
                LogLevel::Error,
                &format!("Script engine exports failed: {error}"),
            );
        }
        engine.open_libraries();
        engine
    }

    /// Opens what the C++ engine adds after its exports: `print`, the marker of
    /// what isn't ported, the random seed, the loader of the game's modules and the
    /// loading of a script by its name.
    fn open_libraries(&mut self) {
        self.lua.register("print", print_fn);
        self.lua.register("__noolith_missing", missing_fn);
        crate::catalogue::register_helpers(&mut self.lua);
        crate::marshal::register_marshal(&mut self.lua);
        crate::lua_extensions::register_lua_extensions(&mut self.lua);
        crate::lfs::register_lfs(&mut self.lua);
        // The scripts use `math.random` without seeding it, as X-Ray seeds it.
        let _ = self
            .lua
            .run_str("math.randomseed(os.time()) math.random() math.random() math.random()");
        self.lua.register("__noolith_loader", require_loader);
        // `table.insert(package.loaders, 2, loader)`: after `package.preload`, and
        // before `package.path`.
        let _ = self
            .lua
            .run_str("table.insert(package.loaders, 2, __noolith_loader) __noolith_loader = nil");
        self.lua.register("__noolith_auto_load", auto_load);
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let l = self.core.l;
            luaL_newmetatable(l, AUTO_LOAD_TABLE.as_ptr());
            lua_getfield(l, LUA_GLOBALSINDEX, c"__noolith_auto_load".as_ptr());
            lua_setfield(l, -2, c"__index".as_ptr());
            lua_setmetatable(l, LUA_GLOBALSINDEX);
            lua_pushnil(l);
            lua_setfield(l, LUA_GLOBALSINDEX, c"__noolith_auto_load".as_ptr());
        }
    }

    /// X-Ray's start of the scripts (`CAI_Space::SetupScriptEngine`): the
    /// placeholders, _g.script, the class registrators of script.ltx
    /// (`class_registrator.register`), the clsid table and the common scripts.
    /// Returns false if any part failed (the rest still runs), with the errors in
    /// the log.
    pub fn start(&mut self) -> bool {
        let mut ok = true;
        self.core.register_catalogue();
        if !self.core.load_global_namespace() {
            ok = false;
        }
        if !self.core.run_registrators() {
            ok = false;
        }
        if let Err(error) = crate::factory::export_clsid(&mut self.lua, &self.core.factory) {
            self.core.host.log(LogLevel::Error, &error);
            ok = false;
        }
        if !self.core.load_common_scripts() {
            ok = false;
        }
        self.core.started.set(true);
        ok
    }

    pub fn core(&self) -> &Core {
        &self.core
    }

    /// Returns the Lua state, for registering more.
    pub fn lua(&mut self) -> &mut Lua {
        &mut self.lua
    }
}

impl std::ops::Deref for Engine {
    type Target = Core;
    fn deref(&self) -> &Core {
        &self.core
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Lines a test engine wrote, shared with the test.
    pub(crate) type Lines = Rc<RefCell<Vec<String>>>;

    #[test]
    fn the_disk_host_finds_a_file_whatever_the_case_of_its_name() {
        let folder = std::env::temp_dir().join(format!("noolith-case-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("Configs/creatures")).unwrap();
        std::fs::write(folder.join("Configs/creatures/m_dog.ltx"), b"[dog]").unwrap();
        let host = DiskHost::default();
        let root = folder.to_str().unwrap();
        assert_eq!(
            host.read_file(&format!("{root}/Configs/creatures/m_dog.ltx"))
                .as_deref(),
            Some(&b"[dog]"[..])
        );
        assert_eq!(
            host.read_file(&format!("{root}/configs/Creatures\\M_Dog.ltx"))
                .as_deref(),
            Some(&b"[dog]"[..])
        );
        assert_eq!(
            host.read_file(&format!("{root}/configs/creatures/m_cat.ltx")),
            None
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// A game's files in memory, and what was logged.
    struct Files {
        files: BTreeMap<String, String>,
        log: Rc<RefCell<Vec<String>>>,
        /// What the scripts' sounds and particle effects asked of the host. The handles
        /// count up from 1, each playing until it is stopped.
        effects: Rc<RefCell<Vec<String>>>,
        handles: Cell<u32>,
        stopped: RefCell<BTreeSet<u32>>,
        game_ms: Cell<u64>,
    }

    impl Files {
        fn effect(&self, text: String) {
            self.effects.borrow_mut().push(text);
        }

        fn started(&self, text: String) -> u32 {
            self.effect(text);
            self.handles.set(self.handles.get() + 1);
            self.handles.get()
        }
    }

    impl Host for Files {
        fn log(&self, level: LogLevel, text: &str) {
            self.log.borrow_mut().push(format!("{level:?}: {text}"));
        }
        fn read_file(&self, path: &str) -> Option<Vec<u8>> {
            self.files.get(path).map(|text| to_game_bytes(text))
        }
        fn list_files(&self, folder: &str, mask: &str) -> Vec<String> {
            let ending = &mask[1..];
            self.files
                .keys()
                .filter_map(|path| path.strip_prefix(&format!("{folder}/")))
                .filter(|name| !name.contains('/') && name.ends_with(ending))
                .map(str::to_string)
                .collect()
        }
        fn time_global(&self) -> u32 {
            1234
        }
        fn game_time(&self) -> u64 {
            self.game_ms.get()
        }
        fn change_game_time(&self, days: u32, hours: u32, minutes: u32) {
            let added = u64::from(days) * 86_400_000
                + u64::from(hours) * 3_600_000
                + u64::from(minutes) * 60_000;
            self.game_ms.set(self.game_ms.get().saturating_add(added));
        }
        fn start_sound(&self, play: &SoundPlay) -> u32 {
            let place = if play.positioned {
                format!("at {:?}", play.position)
            } else {
                "2D".to_string()
            };
            self.started(format!(
                "sound {} {place} delay {} volume {}{}{}",
                play.name,
                play.delay,
                play.volume,
                if play.looped { " looped" } else { "" },
                if play.tails.is_empty() {
                    String::new()
                } else {
                    format!(" then {}", play.tails.join(", "))
                }
            ))
        }
        fn update_sound(&self, handle: u32, now: &SoundPlay) {
            self.effect(format!(
                "sound {handle} now at {:?} volume {} frequency {} from {} to {}",
                now.position, now.volume, now.frequency, now.min_distance, now.max_distance
            ));
        }
        fn stop_sound(&self, handle: u32, deferred: bool) {
            self.effect(format!(
                "sound {handle} stops{}",
                if deferred { " softly" } else { "" }
            ));
            self.stopped.borrow_mut().insert(handle);
        }
        fn sound_playing(&self, handle: u32) -> bool {
            !self.stopped.borrow().contains(&handle)
        }
        fn sound_length(&self, name: &str) -> u32 {
            if name.is_empty() {
                0
            } else {
                1000 + name.len() as u32
            }
        }
        fn start_particles(&self, name: &str, position: [f32; 3]) -> u32 {
            self.started(format!("particles {name} at {position:?}"))
        }
        fn move_particles(&self, handle: u32, position: [f32; 3]) {
            self.effect(format!("particles {handle} to {position:?}"));
        }
        fn stop_particles(&self, handle: u32, deferred: bool) {
            self.effect(format!(
                "particles {handle} stop{}",
                if deferred { " softly" } else { "" }
            ));
            self.stopped.borrow_mut().insert(handle);
        }
        fn remove_particles(&self, handle: u32) {
            self.effect(format!("particles {handle} removed"));
        }
        fn particles_playing(&self, handle: u32) -> bool {
            !self.stopped.borrow().contains(&handle)
        }
        fn particles_looped(&self, name: &str) -> bool {
            name.ends_with("_loop")
        }
    }

    pub(crate) fn engine(files: &[(&str, &str)]) -> (Engine, Rc<RefCell<Vec<String>>>) {
        let (engine, log, _) = engine_with_effects(files);
        (engine, log)
    }

    /// The same, with what the scripts' sounds and particle effects ask of the
    /// host.
    pub(crate) fn engine_with_effects(files: &[(&str, &str)]) -> (Engine, Lines, Lines) {
        let (log, effects) = (
            Rc::new(RefCell::new(Vec::new())),
            Rc::new(RefCell::new(Vec::new())),
        );
        let host = Files {
            files: files
                .iter()
                .map(|(path, text)| (format!("game/{path}"), text.to_string()))
                .collect(),
            log: log.clone(),
            effects: effects.clone(),
            handles: Cell::new(0),
            stopped: RefCell::default(),
            game_ms: Cell::new(0),
        };
        (Engine::new(Box::new(host), "game\\"), log, effects)
    }

    #[test]
    fn a_script_is_a_namespace_loaded_when_first_read() {
        let (engine, log) = engine(&[
            ("configs/system.ltx", "[actor]\nmoney = 5\n"),
            (
                "scripts/_g.script",
                "loaded = {} function note(name) loaded[#loaded + 1] = name end",
            ),
            (
                "scripts/Alpha.script",
                "note(script_name()) value = 7 function double(x) return x * 2 end local path = \"a\\b\"",
            ),
            (
                "scripts/beta.script",
                "note(\"beta\") function total() return alpha.value + alpha.double(4) end",
            ),
            ("scripts/broken.script", "this is not Lua"),
            ("scripts/lib/tools.script", "return { answer = 42 }"),
        ]);
        assert!(
            engine.script_exists("ALPHA")
                && engine.script_names() == ["_g", "alpha", "beta", "broken"]
                && engine.config_dir() == "game/configs"
        );
        assert!(engine.load_global_namespace());
        assert!(!engine.namespace_loaded("alpha"));
        // Reading a global of a script's name loads the script, and one script's
        // functions reach another's the same way.
        assert_eq!(engine.run_string("beta.total()").unwrap(), ["15"]);
        assert!(engine.namespace_loaded("alpha") && engine.namespace_loaded("beta"));
        assert_eq!(
            engine
                .run_string("#loaded, loaded[1], loaded[2], type(alpha), rawget(_G, \"value\")")
                .unwrap(),
            ["2", "beta", "alpha", "table", "nil"]
        );
        // Loaded once: prefetch and another read change nothing.
        assert!(
            engine
                .run_string("prefetch(\"alpha\") return alpha.value, #loaded")
                .unwrap()
                == ["7", "2"]
        );
        // A name nothing defines is nil, and remembered. A script that doesn't compile
        // is an error in the log, and its name stays nil.
        assert_eq!(
            engine.run_string("nothing_at_all, broken").unwrap(),
            ["nil", "nil"]
        );
        assert!(
            engine.unknown_globals().contains("nothing_at_all")
                && !engine.unknown_globals().contains("broken")
        );
        assert!(
            log.borrow()
                .iter()
                .any(|line| line.starts_with("Error: scripts\\broken.script:1:")),
            "{:?}",
            log.borrow()
        );
        assert!(
            engine.compile_script("broken").is_err()
                && engine.compile_script("beta").is_ok()
                && engine.run_script("no_such").unwrap_err() == "there is no script no_such"
        );
        // An error comes back with where it happened.
        let error = engine.run_string("alpha.double()").unwrap_err();
        assert!(
            error.contains("attempt to perform arithmetic on local 'x'")
                && error.contains("stack traceback:"),
            "{error}"
        );
        // `print` and `log` go to the print handler when there is one, and the host's
        // log when not.
        engine
            .run_string("print(1, \"two\", nil) log(\"three\")")
            .unwrap();
        assert!(
            log.borrow()
                .ends_with(&["Info: 1\ttwo\tnil".to_string(), "Info: three".to_string()])
        );
        let printed = Rc::new(RefCell::new(Vec::new()));
        let lines = printed.clone();
        *engine.print_handler.borrow_mut() = Some(Rc::new(move |text: &str| {
            lines.borrow_mut().push(text.to_string())
        }));
        engine.run_string("print(alpha.value)").unwrap();
        assert_eq!(*printed.borrow(), ["7"]);
        // What isn't ported is listed once, in the order met.
        engine.run_string("__noolith_missing(\"level.a\") __noolith_missing(\"level.b\") __noolith_missing(\"level.a\")").unwrap();
        assert_eq!(engine.missing_api(), ["level.a", "level.b"]);
        // The game's own modules.
        assert_eq!(
            engine
                .run_string("require(\"scripts.lib.tools\").answer")
                .unwrap(),
            ["42"]
        );
        assert!(engine.run_string("require(\"no.such.module\")").unwrap_err().contains("no file 'game/no/such/module.script' or 'game/scripts/no/such/module.script' in the game data"));
        // The engine's own functions and configs.
        assert_eq!(engine.run_string("time_global(), bit_and(12, 10), bit_or(12, 10), bit_xor(12, 10), bit_not(0), editor(), user_name(), IsGameTypeSingle(), IsImportantSave()").unwrap(), ["1234", "8", "14", "6", "-1", "false", "player", "true", "true"]);
        assert_eq!(
            engine
                .run_string("error_log(\"stop here\")")
                .unwrap_err()
                .lines()
                .next()
                .unwrap(),
            "std::runtime_error: 'stop here'"
        );
        assert_eq!(
            engine.system_ini().borrow().read_string("actor", "money"),
            Some("5")
        );
        assert!(Rc::ptr_eq(&engine.system_ini(), &engine.system_ini()));
    }
}
