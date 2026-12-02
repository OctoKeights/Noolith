//! LuaJIT script engine host, `all.spawn` A-Life simulation, actor binder, and
//! cross-level transitions on Monorok. Port of `UNoolithScriptSubsystem`
//! (`NoolithScripting.cpp` on `unreal-last`) and `scripts.rs` (on `bevy-last`).

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use monorok::EngineContext;
use monorok::ecs::Transform;
use noolith_data::file_io::write_file_atomic;
use noolith_data::particles::ParticleLibrary;
use noolith_game::game_ui::{UiCommand, parse_console_command, saves_dir_for, user_config_path};
use noolith_script::alife::ALifeSwitch;
use noolith_script::engine::{Engine, FrameInfo, Host, LogLevel, SoundPlay};
use noolith_script::exports_world::LevelChange;
use noolith_script::game_host::{GameClock, GameHost};
use noolith_script::game_object::ObjectSpawn;
use noolith_script::player::PlayerGame;

use crate::environment::LevelEnvironment;
use crate::game_ui::LoadedSave;
use crate::player::LevelPlayer;
use crate::script_effects::{ParticleBoard, ScriptEffectRuntime, SoundBoard};
use crate::shell::Shell;
use crate::sound::{SoundFiles, SoundSystem};
use crate::torch::PlayerTorch;
use crate::{LevelChoice, log_debug, log_info, log_trace, log_warn, space};

/// Actor object ID in X-Ray (`0` is always the player actor).
pub const ACTOR: u16 = 0;
const ALIFE_REPORT_MS: u32 = 30_000;

#[derive(Clone, Debug)]
enum AskedWeatherFx {
    Start(String, f32),
    Stop,
}

fn set_str_if_changed(cell: &RefCell<String>, val: &str) {
    if cell.borrow().as_str() != val {
        let mut slot = cell.borrow_mut();
        slot.clear();
        slot.push_str(val);
    }
}

/// Shared host state queried and mutated by LuaJIT scripts during a frame.
#[derive(Default)]
pub struct Front {
    camera: RefCell<FrameInfo>,
    weathers: RefCell<Vec<String>>,
    fx_weathers: RefCell<Vec<String>>,
    weather: RefCell<String>,
    base_weather: RefCell<String>,
    asked_weather: RefCell<Vec<(String, bool)>>,
    asked_wfx: RefCell<Vec<AskedWeatherFx>>,
    input_enabled: Cell<Option<bool>>,
    actor_teleport: Cell<Option<[f32; 3]>>,
    actor_heading: Cell<Option<f32>>,
    added_time_seconds: Cell<f32>,
    time_factor: Cell<f32>,
    sound_volume: Cell<f32>,
    torch_on: Cell<bool>,
    asked_torch: Cell<Option<bool>>,
    wfx_playing: Cell<bool>,
    wfx_time: Cell<f32>,
    rain_factor: Cell<f32>,
    pub sounds: SoundBoard,
    pub particles: ParticleBoard,
    ui_sounds: RefCell<Vec<String>>,
    commands: RefCell<Vec<UiCommand>>,
    script_paused: Cell<bool>,
    paused_by_menu: Cell<bool>,
    script_log: Cell<bool>,
    saves_dir: PathBuf,
    user_config: PathBuf,
}

struct MonorokFront(Rc<Front>);

impl Host for MonorokFront {
    fn log(&self, level: LogLevel, text: &str) {
        match level {
            LogLevel::Error => log_warn!("Noolith: scripts: {text}"),
            LogLevel::Warning => log_debug!("Noolith: scripts: {text}"),
            LogLevel::Info if self.0.script_log.get() => log_info!("Noolith: scripts: {text}"),
            LogLevel::Info | LogLevel::Detail => log_trace!("Noolith: scripts: {text}"),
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
            log_warn!("Noolith: can't create {}: {error}", parent.display());
            return;
        }
        if let Err(error) = write_file_atomic(&self.0.user_config, text.as_bytes()) {
            log_warn!(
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

fn make_front(
    game: &str,
    game_dir: &Path,
    shell: &Shell,
    clock: Rc<GameClock>,
    sound_files: SoundFiles,
    particle_lib: Option<Arc<ParticleLibrary>>,
    viewport: (u32, u32),
) -> Rc<Front> {
    let settings_path = shell.settings_path();
    let frame = FrameInfo {
        width: viewport.0.max(1),
        height: viewport.1.max(1),
        ..FrameInfo::default()
    };
    let front = Rc::new(Front {
        camera: RefCell::new(frame),
        sounds: SoundBoard::new(clock),
        script_log: Cell::new(shell.settings.is_on("noolith.ScriptLog")),
        time_factor: Cell::new(10.0),
        sound_volume: Cell::new(shell.settings.get("noolith.SoundVolume")),
        saves_dir: saves_dir_for(settings_path, game_dir, game),
        user_config: user_config_path(settings_path, game_dir, game),
        ..Front::default()
    });
    front.sounds.set_files(Some(sound_files));
    front.particles.set_library(particle_lib);
    front
}

fn load_saved_user_config(engine: &Engine, front: &Front) {
    if let Ok(user) = std::fs::read_to_string(&front.user_config) {
        for line in user.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() && !trimmed.starts_with("cfg_save") {
                engine.execute_console(trimmed);
            }
        }
    }
}

/// Live LuaJIT script engine and A-Life state for a game menu or active level.
pub struct Scripts {
    pub engine: Engine,
    pub clock: Rc<GameClock>,
    pub front: Rc<Front>,
    pub game: String,
    pub level: String,
    pub game_dir: PathBuf,
    pub actor: bool,
    pub alife: bool,
    pub switches: VecDeque<ALifeSwitch>,
    pub effect_runtime: ScriptEffectRuntime,
    suppress_startup_teleport_s: f32,
    profile_run: Option<(f32, Instant, u64)>,
}

impl Scripts {
    #[must_use]
    pub fn sound_board(&self) -> &SoundBoard {
        &self.front.sounds
    }

    #[must_use]
    pub fn particle_board(&self) -> &ParticleBoard {
        &self.front.particles
    }

    #[must_use]
    pub fn game(&self) -> &str {
        &self.game
    }

    #[must_use]
    pub fn game_dir(&self) -> &Path {
        &self.game_dir
    }

    #[must_use]
    pub fn saves_dir(&self) -> &Path {
        &self.front.saves_dir
    }

    pub fn take_ui_sounds(&self) -> Vec<String> {
        std::mem::take(&mut *self.front.ui_sounds.borrow_mut())
    }

    pub fn take_commands(&self) -> Vec<UiCommand> {
        std::mem::take(&mut *self.front.commands.borrow_mut())
    }

    #[must_use]
    pub fn is_script_paused(&self) -> bool {
        self.front.script_paused.get()
    }

    pub fn set_paused_by_menu(&self, paused: bool) {
        self.front.paused_by_menu.set(paused);
    }

    /// Starts a game's script engine without a level or `all.spawn`, for its
    /// own scripted `MAIN_MNU` on Noolith's launcher.
    pub fn open_for_menu(
        game: &str,
        game_dir: &Path,
        shell: &Shell,
        sound_files: SoundFiles,
        particle_lib: Option<Arc<ParticleLibrary>>,
        viewport: (u32, u32),
    ) -> Option<Self> {
        if !game_dir.join("scripts").is_dir() {
            return None;
        }
        let data_dir = game_dir.to_string_lossy().replace('\\', "/");
        let clock = Rc::new(GameClock::default());
        let front = make_front(
            game,
            game_dir,
            shell,
            clock.clone(),
            sound_files,
            particle_lib,
            viewport,
        );
        let host = GameHost::new(MonorokFront(front.clone()), &data_dir, clock.clone());
        let mut engine = Engine::new(Box::new(host), &data_dir);
        if !engine.start() {
            log_warn!("Noolith: the game's scripts started with errors (the debug log has them)");
        }
        if !engine.is_started() {
            return None;
        }
        load_saved_user_config(&engine, &front);
        Some(Self {
            engine,
            clock,
            front,
            game: game.to_owned(),
            level: String::new(),
            game_dir: game_dir.to_path_buf(),
            actor: false,
            alife: false,
            switches: VecDeque::new(),
            effect_runtime: ScriptEffectRuntime::default(),
            suppress_startup_teleport_s: 0.0,
            profile_run: None,
        })
    }

    /// Starts the script engine and `all.spawn` (or restores `saved.engine`)
    /// for `choice`.
    pub fn open_for_level(
        choice: &LevelChoice,
        shell: &Shell,
        player_game: &Rc<PlayerGame>,
        saved: Option<&LoadedSave>,
        sound_files: SoundFiles,
        particle_lib: Option<Arc<ParticleLibrary>>,
        viewport: (u32, u32),
    ) -> Option<Self> {
        if !shell.settings.is_on("noolith.Scripts") {
            return None;
        }
        if !choice.game_dir.join("scripts").is_dir() {
            log_info!(
                "Noolith: {} was converted without its scripts: the level runs without them",
                choice.game
            );
            return None;
        }
        let alife_on = shell.settings.is_on("noolith.ALife");
        let profile_start = shell.settings.is_on("noolith.ScriptProfile");
        let started = Instant::now();
        let data_dir = choice.game_dir.to_string_lossy().replace('\\', "/");
        let clock = Rc::new(GameClock::default());
        let front = make_front(
            &choice.game,
            &choice.game_dir,
            shell,
            clock.clone(),
            sound_files,
            particle_lib,
            viewport,
        );
        let host = GameHost::new(MonorokFront(front.clone()), &data_dir, clock.clone());
        let mut engine = Engine::new(Box::new(host), &data_dir);
        if profile_start {
            engine.start_profile(1);
        }
        if !engine.start() {
            log_warn!("Noolith: the game's scripts started with errors (the debug log has them)");
        }
        if !engine.is_started() {
            if profile_start {
                let _ = engine.stop_profile(10);
            }
            return None;
        }
        load_saved_user_config(&engine, &front);
        if let Some(saved_state) = saved {
            clock.restore_saved_time(saved_state.game_time, saved_state.time_of_day);
            engine.set_game_difficulty(saved_state.difficulty);
        }
        player_game.actor_for(Some(&engine));
        engine.set_level_name(&choice.level);
        let start_res = match saved.filter(|s| !s.engine.is_empty()) {
            Some(saved_state) => engine.load_saved_game(&saved_state.engine),
            None => engine.start_game(),
        };
        let alife = match start_res {
            Ok(()) => alife_on && engine.alife().is_some(),
            Err(error) => {
                log_warn!("Noolith: the scripts couldn't start a game: {error}");
                false
            }
        };
        if profile_start {
            for line in report_script_profile(&engine, "start", started.elapsed().as_secs_f64(), 0)
            {
                log_info!("{line}");
            }
        }
        log_debug!(
            "Noolith: the game's scripts and a new game in {:.1} s",
            started.elapsed().as_secs_f32()
        );
        Some(Self {
            engine,
            clock,
            front,
            game: choice.game.clone(),
            level: choice.level.clone(),
            game_dir: choice.game_dir.clone(),
            actor: false,
            alife,
            switches: VecDeque::new(),
            effect_runtime: ScriptEffectRuntime::default(),
            suppress_startup_teleport_s: if saved.is_none() { 4.0 } else { 0.0 },
            profile_run: None,
        })
    }

    /// Spawns the `actor` script object once the player is placed on the level.
    pub fn bring_actor(
        &mut self,
        player: &LevelPlayer,
        player_game: &Rc<PlayerGame>,
        mut env: Option<&mut LevelEnvironment>,
        saved: Option<&LoadedSave>,
        kept_level_change: bool,
    ) {
        if self.actor || player.rules.waiting {
            return;
        }
        if let Some(ref mut e) = env {
            *self.front.weathers.borrow_mut() = e.weathers();
            *self.front.fx_weathers.borrow_mut() = e.fx_weathers();
            *self.front.weather.borrow_mut() = e.weather_name().to_owned();
            *self.front.base_weather.borrow_mut() = e.base_weather_name().to_owned();
            if kept_level_change {
                e.set_time_of_day(self.clock.time_of_day());
            } else {
                self.clock.set_time_of_day(e.time());
            }
        }
        if let Some(saved_state) = saved {
            self.clock
                .restore_saved_time(saved_state.game_time, saved_state.time_of_day);
            self.engine.set_game_difficulty(saved_state.difficulty);
            if let Some(e) = env {
                e.set_time_of_day(saved_state.time_of_day);
                if !saved_state.weather.is_empty() {
                    let _ = e.set_weather(&saved_state.weather);
                }
            }
            player_game.actor_for(Some(&self.engine));
            if !saved_state.engine.is_empty() {
                self.engine
                    .pair_loaded_actor_inventory_from_json(&saved_state.engine);
            }
        } else {
            player_game.actor_for(Some(&self.engine));
        }

        if saved.is_none() && !kept_level_change {
            // When spawning directly onto a mid-campaign Call of Pripyat level from the
            // level picker (rather than arriving via Pilot or the Pripyat underpass), mark
            // the arrival transition complete so space restrictors (`zat_b215_logic_jupiter`,
            // `pri_a15_sr_cutscene`) don't yank the player away from the level start into
            // Yanov Station or a sewer cutscene seconds later!
            let skip_arrival_infos: &[&str] = if self.level.eq_ignore_ascii_case("jupiter") {
                &["jup_travel_made", "jup_first_meet_made"]
            } else if self.level.eq_ignore_ascii_case("pripyat") {
                &["pri_a15_cutscene_end", "pas_b400_done"]
            } else {
                &[]
            };
            for &info in skip_arrival_infos {
                if let Some(alife) = self.engine.alife() {
                    alife.give_info(ACTOR, info);
                }
                let _ = self.engine.core().transfer_info_portion(ACTOR, info, true);
            }
        } else {
            self.suppress_startup_teleport_s = 0.0;
        }

        let position = space::xray_position(player.feet());
        let direction = player.rules.forward();
        let spawned = self
            .engine
            .spawn_object(ObjectSpawn {
                id: ACTOR,
                name: "actor".to_owned(),
                section: "actor".to_owned(),
                position,
                direction,
                ..ObjectSpawn::default()
            })
            .is_some();
        let running = spawned
            && self
                .engine
                .find_object(ACTOR)
                .is_some_and(|obj| self.engine.object_running(&obj.borrow()));
        log_info!(
            "Noolith: the game's scripts: {}{}{}",
            if running {
                "the actor's script is running"
            } else if spawned {
                "the actor's script stopped on an error"
            } else {
                "no actor"
            },
            if self.alife { ", with A-Life" } else { "" },
            match self.engine.missing_api().len() {
                0 => String::new(),
                missing => format!(", {missing} engine functions they use aren't ported yet"),
            }
        );
        self.actor = true;
    }

    /// Starts a live LuaJIT sampling profile (`noolith.ScriptProfileNow [seconds]`).
    pub fn start_profile_now(&mut self, seconds: f32) {
        self.engine.start_profile(1);
        self.profile_run = Some((seconds.max(0.5), Instant::now(), 0));
    }

    /// Per-frame script tick: updates `FrameInfo`, advances `GameClock`, runs
    /// the actor binder and `ALife`, applies script weather/time/teleport/torch
    /// requests, and returns any `LevelChange` triggered this frame plus any
    /// finished profile report lines.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        dt: f32,
        paused: bool,
        shell: &Shell,
        player: &mut LevelPlayer,
        jolt: &monorok::physics::JoltWorld,
        mut env: Option<&mut LevelEnvironment>,
        torch: &mut PlayerTorch,
        input_enabled: &mut bool,
        cam_tf: &Transform,
        fov_deg: f32,
        viewport: (u32, u32),
        sound_sys: &mut SoundSystem,
        som: Option<&noolith_data::occlusion::SomMesh>,
        ctx: &mut EngineContext,
    ) -> (Option<LevelChange>, Vec<String>) {
        let mut profile_lines = Vec::new();
        self.front
            .script_log
            .set(shell.settings.is_on("noolith.ScriptLog"));
        self.engine.drop_profile_gap();

        {
            let mut frame = self.front.camera.borrow_mut();
            frame.camera_position = space::xray_position(cam_tf.position);
            frame.camera_direction = space::to_xray_direction(cam_tf.forward());
            frame.camera_top = space::to_xray_direction(cam_tf.up());
            frame.camera_right = space::to_xray_direction(cam_tf.right());
            frame.fov = fov_deg;
            frame.width = viewport.0.max(1);
            frame.height = viewport.1.max(1);
        }

        if !paused {
            self.clock.advance(dt);
            if let Some(e) = env.as_deref_mut() {
                self.clock.set_time_of_day(e.time());
                self.front.time_factor.set(e.time_factor(shell));
                self.front.wfx_playing.set(e.is_wfx_playing());
                self.front.wfx_time.set(e.wfx_time());
                self.front.rain_factor.set(e.rain_factor());
                set_str_if_changed(&self.front.weather, e.weather_name());
                set_str_if_changed(&self.front.base_weather, e.base_weather_name());
            }
            self.front.torch_on.set(torch.is_on());

            if self.actor
                && !player.rules.waiting
                && let Some(object) = self.engine.find_object(ACTOR)
            {
                let position = space::xray_position(player.feet());
                let direction = player.rules.forward();
                let delta_ms = self.clock.delta_ms();
                self.engine
                    .update_object(&object, delta_ms, position, direction);
            }

            if self.alife {
                let delta_ms = self.clock.delta_ms();
                self.engine.update_alife(delta_ms);
                let now = self.clock.now();
                if now / ALIFE_REPORT_MS != now.saturating_sub(delta_ms) / ALIFE_REPORT_MS {
                    log_debug!("Noolith: A-Life: {}", self.engine.describe_alife());
                }
                let drained: Vec<ALifeSwitch> =
                    self.engine.alife_switches.borrow_mut().drain(..).collect();
                self.switches.extend(drained);
            }
        }

        if self.suppress_startup_teleport_s > 0.0 {
            if !paused {
                self.suppress_startup_teleport_s = (self.suppress_startup_teleport_s - dt).max(0.0);
            }
            if self.front.actor_teleport.take().is_some() {
                let _ = self.front.actor_heading.take();
                if self.front.input_enabled.get() == Some(false) {
                    self.front.input_enabled.set(Some(true));
                }
            }
        } else {
            if let Some(pos) = self.front.actor_teleport.take() {
                player.teleport(pos, jolt);
            }
            if let Some(heading) = self.front.actor_heading.take() {
                player.set_heading(heading);
            }
        }
        if let Some(torch_want) = self.front.asked_torch.take() {
            if let Some(click) = torch.set_on(torch_want, player.rules.yaw, player.rules.pitch) {
                let _ = sound_sys.play(
                    &self.game_dir,
                    &crate::sound::PlaySound::sfx_2d(click, 1.0),
                    som,
                    player.eye(),
                    shell,
                    ctx,
                );
            }
            self.front.torch_on.set(torch.is_on());
        }

        let added_seconds = self.front.added_time_seconds.replace(0.0);
        let asked_weather: Vec<(String, bool)> =
            self.front.asked_weather.borrow_mut().drain(..).collect();
        let asked_wfx: Vec<AskedWeatherFx> = self.front.asked_wfx.borrow_mut().drain(..).collect();
        if let Some(e) = env {
            if added_seconds > 0.0 {
                let next_tod = (e.time() + added_seconds).rem_euclid(86_400.0);
                e.set_time_of_day(next_tod);
                self.clock.set_time_of_day(next_tod);
            }
            for (w_name, now) in asked_weather {
                e.set_script_weather(&w_name, now);
            }
            for wfx in asked_wfx {
                match wfx {
                    AskedWeatherFx::Start(name, from_time) => {
                        e.start_weather_fx(&name, from_time);
                    }
                    AskedWeatherFx::Stop => e.stop_weather_fx(),
                }
            }
            set_str_if_changed(&self.front.weather, e.weather_name());
            set_str_if_changed(&self.front.base_weather, e.base_weather_name());
            self.front.wfx_playing.set(e.is_wfx_playing());
            self.front.wfx_time.set(e.wfx_time());
            self.front.rain_factor.set(e.rain_factor());
        }

        if let Some(enabled) = self.front.input_enabled.take()
            && *input_enabled != enabled
        {
            *input_enabled = enabled;
            log_info!(
                "Noolith: the scripts turned the player's controls {}",
                if enabled { "on" } else { "off" }
            );
        }

        self.effect_runtime.step_sounds(
            &self.front.sounds,
            &self.game_dir,
            som,
            player.eye(),
            shell,
            sound_sys,
            ctx,
        );

        if let Some((ref mut rem_s, started, ref mut frames)) = self.profile_run {
            *rem_s -= dt;
            *frames += 1;
            if *rem_s <= 0.0 {
                let wall = started.elapsed().as_secs_f64();
                let total_frames = *frames;
                self.profile_run = None;
                profile_lines = report_script_profile(&self.engine, "live", wall, total_frames);
            }
        }

        (self.engine.take_level_change(), profile_lines)
    }

    pub fn begin_level_change(
        &mut self,
        change: &LevelChange,
        sound_sys: &mut SoundSystem,
        ctx: &mut EngineContext,
    ) {
        self.engine.begin_level_change(change);
        self.actor = false;
        self.switches.clear();
        self.effect_runtime.clear(sound_sys, ctx);
        self.front.sounds.clear();
        self.front.particles.clear();
        self.front.asked_weather.borrow_mut().clear();
        self.front.asked_wfx.borrow_mut().clear();
        self.front.wfx_playing.set(false);
        self.front.wfx_time.set(0.0);
        self.front.actor_teleport.set(None);
        self.front.actor_heading.set(None);
        self.front.script_paused.set(false);
    }

    pub fn finish_level_change(
        &mut self,
        change: &LevelChange,
        sound_files: SoundFiles,
        particle_lib: Option<Arc<ParticleLibrary>>,
    ) {
        self.level.clone_from(&change.dest_level);
        self.suppress_startup_teleport_s = 0.0;
        self.front.sounds.set_files(Some(sound_files));
        self.front.particles.set_library(particle_lib);
        self.engine.finish_level_change(change);
    }

    pub fn shutdown(mut self, sound_sys: &mut SoundSystem, ctx: &mut EngineContext) {
        self.effect_runtime.clear(sound_sys, ctx);
        self.engine.activate_main_menu(false);
        if self.actor
            && let Some(object) = self.engine.find_object(ACTOR)
        {
            self.engine.destroy_object(&object);
        }
    }

    #[must_use]
    pub fn describe(&self) -> (String, Vec<String>) {
        let status = if !self.actor {
            format!("{} (menu / loading)", self.game)
        } else if self
            .engine
            .find_object(ACTOR)
            .is_some_and(|obj| self.engine.object_running(&obj.borrow()))
        {
            format!(
                "{}: actor running{}",
                self.game,
                if self.alife { ", A-Life on" } else { "" }
            )
        } else {
            format!("{}: actor stopped", self.game)
        };
        (status, self.engine.missing_api())
    }
}

/// Stops LuaJIT's sampling profiler on `engine`, writes folded call stacks to
/// `Profiling/scripts_<what>_<timestamp>.folded`, and returns summary lines.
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
