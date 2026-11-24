//! The script engine's host for a game being played: the plain C++ of
//! Unreal's `FNoolithScriptHost` (NoolithScriptEngine.cpp, on the
//! `unreal-last` branch), which `noolith-ffi`'s host has done since.
//!
//! [`GameHost`] answers what the engine asks of its host that has nothing to
//! do with drawing or playing: the converted game's files (with the configs
//! kept once read, as the scripts read them again and again), the scripts'
//! clock (`time_global()`, the frames' deltas added up), the game's time
//! (alife.ltx's start date, the days gone by and the time of day) and the
//! films' lengths. What the front end shows and plays (the log, the camera,
//! the weather, sounds, particles, the player's input, the UI's textures) it
//! asks of the front end's own [`Host`], whose other answers it leaves out.
//!
//! The front end moves the clock on and sets the time of day each frame
//! through the [`GameClock`] it is given.

use crate::engine::{
    DiskHost, FrameInfo, FsDirEntry, FsMetadata, Host, LogLevel, SoundPlay, TargetQuery,
};
use noolith_data::text::{from_game_bytes, lower};
use noolith_data::texture::{NTEX_HEADER_SIZE, read_ntex_dimensions};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::Read;
use std::rc::Rc;

/// The frame's clock, which the front end moves on, and the game's date.
#[derive(Debug)]
pub struct GameClock {
    /// `time_global()`: the deltas' sum, in ms.
    clock: Cell<u32>,
    delta_ms: Cell<u32>,
    delta_seconds: Cell<f32>,
    frame: Cell<u32>,
    /// The game's time of day (s), as the weather has it.
    time_of_day: Cell<f32>,
    /// alife.ltx's start date (ms of X-Ray's time), 0 until read.
    start_date: Cell<u64>,
    days: Cell<u32>,
    last_seconds: Cell<f32>,
    /// A saved game's `game_time` (ms), applied once `start_date` is known.
    saved_game_time: Cell<u64>,
}

impl Default for GameClock {
    fn default() -> GameClock {
        GameClock {
            clock: Cell::new(0),
            delta_ms: Cell::new(0),
            delta_seconds: Cell::new(0.0),
            frame: Cell::new(0),
            time_of_day: Cell::new(9.0 * 3600.0),
            start_date: Cell::new(0),
            days: Cell::new(0),
            last_seconds: Cell::new(0.0),
            saved_game_time: Cell::new(0),
        }
    }
}

impl GameClock {
    /// A frame went by: the clock moves on by its delta, in whole
    /// milliseconds (rounded), as `CRenderDevice`'s does.
    pub fn advance(&self, delta_seconds: f32) {
        let delta = delta_seconds.max(0.0);
        let ms = (delta * 1000.0).round() as u32;
        self.delta_seconds.set(delta);
        self.delta_ms.set(ms);
        self.clock.set(self.clock.get().wrapping_add(ms));
        self.frame.set(self.frame.get().wrapping_add(1));
    }

    /// Sets the game's time of day (s), as the weather's clock has it.
    pub fn set_time_of_day(&self, seconds: f32) {
        self.time_of_day.set(seconds.max(0.0));
    }

    /// Current time of day in seconds since midnight.
    pub fn time_of_day(&self) -> f32 {
        self.time_of_day.get()
    }

    /// Advances the game clock by `days`, `hours`, and `minutes` (`level.change_game_time`).
    pub fn advance_game_time(&self, days: u32, hours: u32, minutes: u32) -> f32 {
        let added = hours as f32 * 3600.0 + minutes as f32 * 60.0;
        let total = self.time_of_day.get() + added;
        let extra_days = (total / 86_400.0).floor().max(0.0) as u32;
        let next_tod = total.rem_euclid(86_400.0);
        self.days.set(
            self.days
                .get()
                .saturating_add(days)
                .saturating_add(extra_days),
        );
        self.time_of_day.set(next_tod);
        self.last_seconds.set(next_tod);
        next_tod
    }

    /// Restores the days elapsed from a saved game's `game_time` (ms) and
    /// `time_of_day` (s).
    pub fn restore_saved_time(&self, game_time: u64, time_of_day: f32) {
        self.set_time_of_day(time_of_day);
        self.saved_game_time.set(game_time);
    }

    /// `time_global()` (ms).
    pub fn now(&self) -> u32 {
        self.clock.get()
    }

    /// The last frame's delta in whole ms.
    pub fn delta_ms(&self) -> u32 {
        self.delta_ms.get()
    }
}

/// The host of a game being played: the plain answers its own, the rest the
/// front end's.
pub struct GameHost<F: Host> {
    front: F,
    disk: DiskHost,
    clock: Rc<GameClock>,
    data_dir: String,
    config_dir: String,
    /// The configs read so far, by path; `None` for a missing one.
    configs: RefCell<HashMap<String, Option<Vec<u8>>>>,
    /// UI texture sizes read from `textures/` (`$white`, `.ogm` or `.ntex`).
    texture_sizes: RefCell<HashMap<String, Option<(f32, f32)>>>,
}

/// C's `atoi`: the leading whole number, or 0.
fn atoi(text: &str) -> i32 {
    noolith_data::text::strtol(text).0
}

impl<F: Host> GameHost<F> {
    /// A host for a converted game's data folder, with the front end's answers
    /// and the clock it moves on.
    pub fn new(front: F, data_dir: &str, clock: Rc<GameClock>) -> GameHost<F> {
        let data_dir = data_dir.trim_end_matches(['/', '\\']).replace('\\', "/");
        // The engine's own choice: <data>/configs, or <data>/config where that is
        // what the data has.
        let mut config_dir = format!("{data_dir}/configs");
        if !std::path::Path::new(&format!("{config_dir}/system.ltx")).exists()
            && std::path::Path::new(&format!("{data_dir}/config/system.ltx")).exists()
        {
            config_dir = format!("{data_dir}/config");
        }
        let disk = DiskHost::default();
        let front_appdata = front.appdata_dir();
        let appdata = if front_appdata.is_empty() {
            format!("{data_dir}/appdata")
        } else {
            front_appdata
        };
        disk.set_roots(&data_dir, &appdata);
        GameHost {
            front,
            disk,
            clock,
            data_dir,
            config_dir,
            configs: RefCell::new(HashMap::new()),
            texture_sizes: RefCell::new(HashMap::new()),
        }
    }

    /// Reads the size in texels of a UI texture (`$white`, `.ogm` surface or
    /// `.ntex` header) from the converted game's `textures/` folder.
    fn read_texture_size(&self, texture: &str) -> Option<(f32, f32)> {
        if texture == "$white" {
            return Some((1.0, 1.0));
        }
        let key = lower(&texture.replace('\\', "/"));
        let key = key.trim_start_matches('/');
        if key.is_empty() {
            return None;
        }
        let base = format!("{}/textures/{key}", self.data_dir);
        if let Some(bytes) = self.disk.read_file(&format!("{base}.ogm")) {
            let mut video = noolith_data::video::TheoraVideo::default();
            if noolith_data::video::TheoraVideo::supported() && video.open(&bytes).is_ok() {
                return Some((video.surface_width() as f32, video.surface_height() as f32));
            }
        }
        let ntex_path = format!("{base}.ntex");
        let mut header = [0u8; NTEX_HEADER_SIZE];
        if let Ok(mut file) = std::fs::File::open(&ntex_path)
            && file.read_exact(&mut header).is_ok()
            && let Ok((w, h)) = read_ntex_dimensions(&header)
        {
            return Some((w as f32, h as f32));
        }
        let bytes = self.disk.read_file(&ntex_path)?;
        let (w, h) = read_ntex_dimensions(&bytes).ok()?;
        Some((w as f32, h as f32))
    }

    /// Returns alife.ltx's start date (dd.mm.yyyy), read once: 1 January 2012
    /// without one.
    fn start_date(&self) -> u64 {
        if self.clock.start_date.get() == 0 {
            let (mut day, mut month, mut year) = (1, 1, 2012);
            let path = format!("{}/alife.ltx", self.config_dir);
            let ini = noolith_data::ini::Ini::load(&path, &HostFiles(self));
            if let Some(date) = ini.read_string("alife", "start_date") {
                let parts: Vec<&str> = date.split('.').filter(|p| !p.is_empty()).collect();
                if parts.len() == 3 {
                    day = atoi(parts[0]);
                    month = atoi(parts[1]);
                    year = atoi(parts[2]);
                }
            }
            self.clock.start_date.set(crate::game_time::generate_time(
                year as u32,
                month as u32,
                day as u32,
                0,
                0,
                0,
                0,
            ));
        }
        self.clock.start_date.get()
    }
}

struct HostFiles<'a, F: Host>(&'a GameHost<F>);

impl<F: Host> noolith_data::ini::IniFiles for HostFiles<'_, F> {
    fn read(&self, path: &str) -> Option<String> {
        self.0.read_file(path).map(|bytes| from_game_bytes(&bytes))
    }
    fn list(&self, folder: &str, mask: &str) -> Vec<String> {
        self.0.list_files(folder, mask)
    }
}

impl<F: Host> Host for GameHost<F> {
    fn log(&self, level: LogLevel, text: &str) {
        self.front.log(level, text);
    }

    fn read_file(&self, path: &str) -> Option<Vec<u8>> {
        // Configs are read again and again (every `ini_file` the scripts make, and
        // their #includes), so they are kept once read, missing ones too. Converted
        // data doesn't change while the scripts run.
        let config = path.len() > 4
            && path.is_char_boundary(path.len() - 4)
            && path[path.len() - 4..].eq_ignore_ascii_case(".ltx");
        if config && let Some(kept) = self.configs.borrow().get(path) {
            return kept.clone();
        }
        let read = self.disk.read_file(path);
        if config {
            self.configs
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

    fn appdata_dir(&self) -> String {
        let front_dir = self.front.appdata_dir();
        if front_dir.is_empty() {
            self.disk.appdata_dir()
        } else {
            front_dir
        }
    }

    fn fs_metadata(&self, path: &str) -> Option<FsMetadata> {
        self.front
            .fs_metadata(path)
            .or_else(|| self.disk.fs_metadata(path))
    }

    fn fs_read_dir(&self, path: &str) -> Result<Vec<FsDirEntry>, String> {
        self.front
            .fs_read_dir(path)
            .or_else(|_| self.disk.fs_read_dir(path))
    }

    fn fs_mkdir(&self, path: &str) -> Result<(), String> {
        self.disk.fs_mkdir(path)
    }

    fn fs_rmdir(&self, path: &str) -> Result<(), String> {
        self.disk.fs_rmdir(path)
    }

    fn fs_touch(&self, path: &str, atime: Option<u64>, mtime: Option<u64>) -> Result<(), String> {
        self.disk.fs_touch(path, atime, mtime)
    }

    fn write_file_bytes(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.disk.write_file_bytes(path, bytes)?;
        self.configs.borrow_mut().remove(path);
        self.configs.borrow_mut().remove(&path.replace('\\', "/"));
        Ok(())
    }

    fn target_ray_query(&self) -> TargetQuery {
        self.front.target_ray_query()
    }

    fn play_hud_motion(&self, section: &str, anm: &str, speed: f32) -> u32 {
        self.front.play_hud_motion(section, anm, speed)
    }

    fn time_global(&self) -> u32 {
        self.clock.now()
    }

    fn game_time(&self) -> u64 {
        let seconds = self.clock.time_of_day.get();
        let start = self.start_date();
        let saved = self.clock.saved_game_time.replace(0);
        if saved > 0 {
            let day_ms = (f64::from(seconds) * 1000.0) as u64;
            let days = saved.saturating_sub(start).saturating_sub(day_ms) / 86_400_000;
            self.clock.days.set(days as u32);
            self.clock.last_seconds.set(seconds);
        } else {
            if seconds + 12.0 * 3600.0 < self.clock.last_seconds.get() {
                // Past midnight.
                self.clock.days.set(self.clock.days.get() + 1);
            }
            self.clock.last_seconds.set(seconds);
        }
        start + u64::from(self.clock.days.get()) * 86_400_000 + (f64::from(seconds) * 1000.0) as u64
    }

    fn frame(&self) -> FrameInfo {
        // The camera and the picture are the front end's; the frame's clock is
        // this.
        FrameInfo {
            frame: self.clock.frame.get(),
            delta_seconds: self.clock.delta_seconds.get(),
            delta_ms: self.clock.delta_ms.get(),
            ..self.front.frame()
        }
    }

    fn set_weather(&self, name: &str, now: bool) -> bool {
        self.front.set_weather(name, now)
    }

    fn weather_name(&self) -> String {
        self.front.weather_name()
    }

    fn set_input_enabled(&self, enabled: bool) {
        self.front.set_input_enabled(enabled);
    }

    fn start_sound(&self, play: &SoundPlay) -> u32 {
        self.front.start_sound(play)
    }

    fn update_sound(&self, handle: u32, now: &SoundPlay) {
        self.front.update_sound(handle, now);
    }

    fn stop_sound(&self, handle: u32, deferred: bool) {
        self.front.stop_sound(handle, deferred);
    }

    fn sound_playing(&self, handle: u32) -> bool {
        self.front.sound_playing(handle)
    }

    fn sound_length(&self, name: &str) -> u32 {
        self.front.sound_length(name)
    }

    fn start_particles(&self, name: &str, position: [f32; 3]) -> u32 {
        self.front.start_particles(name, position)
    }

    fn move_particles(&self, handle: u32, position: [f32; 3]) {
        self.front.move_particles(handle, position);
    }

    fn stop_particles(&self, handle: u32, deferred: bool) {
        self.front.stop_particles(handle, deferred);
    }

    fn remove_particles(&self, handle: u32) {
        self.front.remove_particles(handle);
    }

    fn particles_playing(&self, handle: u32) -> bool {
        self.front.particles_playing(handle)
    }

    fn particles_looped(&self, name: &str) -> bool {
        self.front.particles_looped(name)
    }

    fn play_ui_sound(&self, sound: &str) {
        self.front.play_ui_sound(sound);
    }

    fn texture_size(&self, texture: &str) -> Option<(f32, f32)> {
        if let Some(size) = self.front.texture_size(texture) {
            return Some(size);
        }
        if let Some(&cached) = self.texture_sizes.borrow().get(texture) {
            return cached;
        }
        let size = self.read_texture_size(texture);
        self.texture_sizes
            .borrow_mut()
            .insert(texture.to_owned(), size);
        size
    }

    fn video_length(&self, texture: &str) -> f32 {
        // The film next to the textures ("textures/<name>.ogm"), by its own length.
        let file = format!(
            "{}/textures/{}.ogm",
            self.data_dir,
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
        self.front.set_paused(paused);
    }

    fn is_paused(&self) -> bool {
        self.front.is_paused()
    }

    fn post_process_effector(&self, id: i32, file: &str, cyclic: bool) {
        self.front.post_process_effector(id, file, cyclic);
    }

    fn read_user_config(&self) -> Option<String> {
        self.front.read_user_config()
    }

    fn write_user_config(&self, text: &str) {
        self.front.write_user_config(text);
    }

    fn execute_console(&self, command: &str) -> bool {
        self.front.execute_console(command)
    }

    fn console_variable_changed(&self, name: &str, value: &str) {
        self.front.console_variable_changed(name, value);
    }

    fn saves_dir(&self) -> String {
        self.front.saves_dir()
    }

    fn set_actor_position(&self, position: [f32; 3]) {
        self.front.set_actor_position(position);
    }

    fn set_actor_direction(&self, heading: f32) {
        self.front.set_actor_direction(heading);
    }

    fn change_game_time(&self, days: u32, hours: u32, minutes: u32) {
        self.clock.advance_game_time(days, hours, minutes);
        self.front.change_game_time(days, hours, minutes);
    }

    fn time_factor(&self) -> f32 {
        self.front.time_factor()
    }

    fn set_time_factor(&self, factor: f32) {
        self.front.set_time_factor(factor);
    }

    fn sound_volume(&self) -> f32 {
        self.front.sound_volume()
    }

    fn set_sound_volume(&self, volume: f32) {
        self.front.set_sound_volume(volume);
    }

    fn torch_enabled(&self) -> bool {
        self.front.torch_enabled()
    }

    fn set_torch_enabled(&self, enabled: bool) {
        self.front.set_torch_enabled(enabled);
    }

    fn set_weather_fx(&self, name: &str, from_time: f32) -> bool {
        self.front.set_weather_fx(name, from_time)
    }

    fn stop_weather_fx(&self) {
        self.front.stop_weather_fx();
    }

    fn is_wfx_playing(&self) -> bool {
        self.front.is_wfx_playing()
    }

    fn wfx_time(&self) -> f32 {
        self.front.wfx_time()
    }

    fn rain_factor(&self) -> f32 {
        self.front.rain_factor()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::texture::{PixelFormat, TextureImage, TextureRole, write_ntex};

    #[test]
    fn texture_sizes_and_restored_game_time() {
        let dir = std::env::temp_dir().join(format!("noolith_game_host_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("configs")).unwrap();
        std::fs::create_dir_all(dir.join("textures/ui")).unwrap();
        std::fs::write(
            dir.join("configs/alife.ltx"),
            "[alife]\nstart_date = 01.06.2012\n",
        )
        .unwrap();
        let img = TextureImage {
            format: PixelFormat::Rgba8,
            width: 320,
            height: 180,
            mips: vec![noolith_data::texture::NtexMip {
                width: 320,
                height: 180,
                depth: 1,
                reserved: 0,
                data_size: 320 * 180 * 4,
            }],
            data: vec![0; 320 * 180 * 4],
            ..TextureImage::default()
        };
        std::fs::write(
            dir.join("textures/ui/ui_common.ntex"),
            write_ntex(&img, TextureRole::Ui),
        )
        .unwrap();

        let clock = Rc::new(GameClock::default());
        let host = GameHost::new(DiskHost::default(), &dir.to_string_lossy(), clock.clone());
        assert_eq!(host.texture_size("$white"), Some((1.0, 1.0)));
        assert_eq!(host.texture_size("ui\\ui_common"), Some((320.0, 180.0)));
        assert_eq!(host.texture_size("ui\\missing"), None);

        let start = host.game_time();
        // Three days and two hours past the initial 09:00.
        let target = start + 3 * 86_400_000 + 2 * 3_600_000;
        clock.restore_saved_time(target, 11.0 * 3600.0);
        assert_eq!(host.game_time(), target);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
