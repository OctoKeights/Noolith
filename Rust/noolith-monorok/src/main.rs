//! Noolith: the game, drawn and simulated on the Monorok Engine
//! (`https://github.com/OctoKeights/Monorok`). Replaces Bevy, Solari and Avian
//! (`bevy-last` keeps the last Bevy commit, `unreal-last` the last Unreal one).
//!
//! ```text
//! noolith-monorok [--raster] [--data <folder>] [<game> <level>]
//! noolith-monorok [--raster] <converted game folder> <level>
//! noolith-monorok ... --screenshot <file.png> [--screenshot-after <seconds>]
//! noolith-monorok ... --camera <x,y,z,yaw,pitch>
//! noolith-monorok ... --torch
//! noolith-monorok ... --weapon <slot> [--fire] [--aim]
//! noolith-monorok ... --character <model>[,<motion>]
//! noolith-monorok ... --cmd "<console command>"
//! noolith-monorok ... --test "<game|all> [level|all] [shot[=s]] [cmd=[s:]<c>] [endplay[=s]] [quit]"
//! ```

#![forbid(unsafe_code)]

pub mod anomalies;
pub mod benchmark;
pub mod bullets;
pub mod console;
pub mod environment;
pub mod game;
pub mod game_menu;
pub mod game_ui;
pub mod grass;
pub mod hands;
pub mod items;
pub mod keys;
pub mod lamps;
pub mod level;
pub mod loading;
pub mod log;
pub mod materials;
pub mod menu;
pub mod models;
pub mod particles;
pub mod people;
pub mod physics;
pub mod player;
pub mod scene;
pub mod script_effects;
pub mod scripts;
pub mod shell;
pub mod sound;
pub mod space;
pub mod test_run;
pub mod textures;
pub mod torch;
pub mod ui;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use monorok::core::Vec3;
use monorok::ecs::{Entity, Transform};
use monorok::input::{KeyCode, MouseButton};
use monorok::platform::WindowConfig;
use monorok::ui::UiNodeId;
use monorok::{DisplayTonemap, Engine, EngineContext, Game as MonorokGame};
use noolith_game::games::list_levels;
use noolith_game::installs::{self, ConvertRequest};
use noolith_game::settings::{self, setting};
use noolith_script::exports_world::LevelChange;

use benchmark::{Benchmark, BenchmarkState};
use console::{ConsoleEffect, ConsoleState, ConsoleTone};
use environment::parse_time_of_day;
use game::{GameSession, StartWeapon};
use game_menu::GameMenu;
use game_ui::{GameUiManager, GameUiTransition, LoadedSave};
use hands::HandsState;
use level::ActiveLevel;
use loading::LoadingState;
use menu::MenuState;
use particles::{ParticleCache, PlayParticles};
use scripts::Scripts;
use shell::{Installed, Shell};
use sound::{PlaySound, SoundSystem};
use test_run::{DEFAULT_WAIT, PendingShots, TestRun, TestSequence, is_unattended};
use ui::{UiAction, UiDriver, add_label};

const USAGE: &str =
    "usage: noolith-monorok [--raster] [--windowed] [--data <folder>] [<game> <level>]
       noolith-monorok [--raster] [--windowed] <converted game folder> <level>
  such as: noolith-monorok cop_original zaton
  --data <folder>               the folder of the converted games (ConvertedData)
  --windowed                    start in a resizable window instead of fullscreen
  --raster                      disable RT reflections/god-rays or use fallback lighting
  --camera <x,y,z,yaw,pitch>    start the camera there (the game's metres) and turned so
                                (degrees right of looking along z, and up)
  --torch                       start with the torch switched on
  --weapon <slot>               start with the weapon of a slot in hand (1 the knife, 2 the
                                pistol, 3 the rifle, to 6)
  --fire                        hold its trigger from the start
  --aim                         aim it from the start
  --character <model>[,<motion>] put a model 3 m in front of the player start, playing a
                                motion or its idle (actors/stalker_neutral/stalker_neutral_1)
  --screenshot <file.png>       save a screenshot of the level (or the menu), then quit
  --screenshot-after <seconds>  how long after it shows (8)
  --cmd <command>               run a Noolith console command (repeatable; runs once the
                                level loads when a level is given)
  --test <spec>                 run an unattended noolith.Test specification
  --benchmark <seconds>         time the level's frames for so long, log how fast they were,
                                then quit";

static EXIT_FAILED: AtomicBool = AtomicBool::new(false);

/// Where the game is: Noolith's menu, a level loading, or a level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AppState {
    #[default]
    Menu,
    Loading,
    Playing,
}

/// The level to load: a game folder of the data root, or one given by its
/// path, and a level in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LevelChoice {
    pub game: String,
    pub game_dir: PathBuf,
    pub level: String,
}

/// What the command line asks for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    pub data_root: Option<PathBuf>,
    pub level: Option<(String, String)>,
    pub windowed: bool,
    pub raster: bool,
    pub camera: Option<[f32; 5]>,
    pub screenshot: Option<PathBuf>,
    pub screenshot_after: Option<f32>,
    pub torch: bool,
    pub weapon: Option<i32>,
    pub fire: bool,
    pub aim: bool,
    pub character: Option<(String, String)>,
    pub commands: Vec<String>,
    pub test: Option<String>,
    pub benchmark: Option<f32>,
}

/// The command line's options, or what is wrong with them. `Ok(None)` when it
/// asks for help.
pub fn options(args: impl IntoIterator<Item = String>) -> Result<Option<Options>, String> {
    let mut opts = Options::default();
    let mut places = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--windowed" => opts.windowed = true,
            "--raster" => opts.raster = true,
            "--torch" => opts.torch = true,
            "--fire" => opts.fire = true,
            "--aim" => opts.aim = true,
            "--weapon" => {
                let slot = args.next().ok_or("--weapon needs a slot")?;
                let slot = slot
                    .parse::<i32>()
                    .ok()
                    .filter(|slot| (1..=6).contains(slot))
                    .ok_or_else(|| format!("--weapon: {slot} isn't a slot from 1 to 6"))?;
                opts.weapon = Some(slot);
            }
            "--character" => {
                let asked = args.next().ok_or("--character needs a model")?;
                let (model, motion) = asked.split_once(',').unwrap_or((&asked, ""));
                opts.character = Some((model.to_owned(), motion.to_owned()));
            }
            "--data" => {
                let folder = args.next().ok_or("--data needs a folder")?;
                opts.data_root = Some(PathBuf::from(folder));
            }
            "--camera" => {
                let view = args.next().ok_or("--camera needs x,y,z,yaw,pitch")?;
                let numbers: Vec<f32> = view
                    .split(',')
                    .map(|number| number.trim().parse::<f32>())
                    .collect::<Result<_, _>>()
                    .map_err(|_| format!("--camera: {view} isn't x,y,z,yaw,pitch"))?;
                let camera = numbers
                    .try_into()
                    .map_err(|_| format!("--camera: {view} isn't five numbers"))?;
                opts.camera = Some(camera);
            }
            "--screenshot" => {
                let file = args.next().ok_or("--screenshot needs a file")?;
                opts.screenshot = Some(PathBuf::from(file));
            }
            "--screenshot-after" => {
                let seconds = args.next().ok_or("--screenshot-after needs seconds")?;
                let seconds = seconds
                    .parse::<f32>()
                    .ok()
                    .filter(|seconds| *seconds >= 0.0)
                    .ok_or_else(|| format!("--screenshot-after: {seconds} isn't seconds"))?;
                opts.screenshot_after = Some(seconds);
            }
            "--benchmark" => {
                let seconds = args.next().ok_or("--benchmark needs seconds")?;
                let seconds = seconds
                    .parse::<f32>()
                    .ok()
                    .filter(|seconds| *seconds > 0.0)
                    .ok_or_else(|| format!("--benchmark: {seconds} isn't seconds"))?;
                opts.benchmark = Some(seconds);
            }
            "--cmd" => {
                let cmd = args.next().ok_or("--cmd needs a console command")?;
                opts.commands.push(cmd);
            }
            "--test" => {
                let spec = args
                    .next()
                    .ok_or("--test needs arguments (e.g. \"cop_original zaton shot quit\")")?;
                opts.test = Some(spec);
            }
            "--help" | "-h" => return Ok(None),
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            _ => places.push(arg),
        }
    }
    let mut places = places.into_iter();
    match (places.next(), places.next(), places.next()) {
        (None, _, _) => {}
        (Some(place), Some(level), None) => opts.level = Some((place, level)),
        (_, _, Some(extra)) => return Err(format!("unexpected {extra}")),
        (Some(_), None, _) => return Err("a game and a level, please".to_owned()),
    }
    if opts.benchmark.is_some() && opts.level.is_none() {
        return Err("--benchmark needs a game and a level".to_owned());
    }
    Ok(Some(opts))
}

/// The level to load for a game's name (a folder of the data root) or a
/// converted game's folder.
#[must_use]
pub fn choice(place: &str, level: &str, data_root: &Path) -> LevelChoice {
    let folder = Path::new(place);
    if place.contains(['/', '\\']) || folder.is_dir() {
        let game = folder.file_name().map_or_else(
            || place.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        LevelChoice {
            game,
            game_dir: folder.to_path_buf(),
            level: level.to_owned(),
        }
    } else {
        LevelChoice {
            game: place.to_owned(),
            game_dir: data_root.join(place),
            level: level.to_owned(),
        }
    }
}

struct NoolithApp {
    shell: Shell,
    installed: Installed,
    ui_driver: UiDriver,
    menu: MenuState,
    game_menu: GameMenu,
    loading: LoadingState,
    console: ConsoleState,
    shots: PendingShots,
    test_run: Option<TestRun>,
    test_seq: Option<TestSequence>,
    benchmark: Option<Benchmark>,
    bench_state: BenchmarkState,
    state: AppState,
    active_choice: Option<LevelChoice>,
    active_level: Option<ActiveLevel>,
    sound_sys: SoundSystem,
    particle_cache: ParticleCache,
    game_session: Option<GameSession>,
    scripts: Option<Scripts>,
    pending_level_change: Option<LevelChange>,
    pending_loaded_save: Option<LoadedSave>,
    kept_level_change_for_actor: bool,
    hands: HandsState,
    game_ui: GameUiManager,
    start_weapon: StartWeapon,
    start_torch: bool,
    player_input_enabled: bool,
    menu_backdrop_entity: Option<Entity>,
    character_arg: Option<(String, String)>,
    start_camera_arg: Option<Transform>,
    elapsed: f32,
    last_escape_down: bool,
    applied_fullscreen: bool,
    last_setting_fullscreen: bool,
    applied_render_scale: f32,
    fixed_ticks_this_frame: u8,
}

fn apply_menu_backdrop_env(env: &mut monorok::SceneEnvironment) {
    env.sun_illuminance_lux = 0.0;
    env.sky_intensity = 0.06;
    env.volumetric_fog_density = 0.0;
    env.god_ray_intensity = 0.0;
    env.weather_mode = monorok::WeatherMode::Clear;
    env.weather_intensity = 0.0;
    env.auto_exposure = false;
    env.exposure_ev100 = 0.35;
}

impl NoolithApp {
    fn teardown_active_level(&mut self, keep_scripts_for_change: bool, ctx: &mut EngineContext) {
        let had_level = self.active_level.is_some();
        self.hands.clear(ctx);
        if let Some(ref mut gs) = self.game_session {
            gs.leave_level(self.scripts.as_ref());
        }
        if !keep_scripts_for_change && let Some(sc) = self.scripts.take() {
            sc.shutdown(&mut self.sound_sys, ctx);
        }
        if let Some(prev) = self.active_level.take() {
            prev.despawn_all(&mut self.sound_sys, ctx);
        }
        self.game_ui.reset_on_state_exit(&self.sound_sys, ctx);
        if had_level || ctx.assets.texture_count() > 0 || ctx.assets.mesh_count() > 2 {
            if let Some(old_bg) = self.menu_backdrop_entity.take() {
                ctx.world.despawn(old_bg);
            }
            ctx.assets = monorok::EngineAssetStore::default();
            self.game_ui.textures.clear();
            self.console.shown_texture = None;
            self.menu_backdrop_entity = Some(ctx.spawn_lit_mesh(Vec3::new(0.0, -100.0, 50.0), 1));
        }
        self.player_input_enabled = true;
    }

    fn enter_loading(
        &mut self,
        next_choice: LevelChoice,
        loaded_save: Option<LoadedSave>,
        keep_level_change: bool,
        ctx: &mut EngineContext,
    ) {
        self.game_menu.open = false;
        if !keep_level_change {
            self.pending_level_change = None;
        }
        self.pending_loaded_save = loaded_save;
        self.teardown_active_level(keep_level_change, ctx);
        if let Some(e) = self.menu_backdrop_entity
            && let Some(r) = ctx.world.renderables.get_mut_tracked(e, ctx.world.tick)
        {
            r.visible = true;
        }
        apply_menu_backdrop_env(&mut ctx.environment);
        self.loading
            .start(&next_choice, self.character_arg.clone(), &self.shell);
        self.active_choice = Some(next_choice);
        self.state = AppState::Loading;
    }

    fn return_to_menu(&mut self, ctx: &mut EngineContext) {
        self.game_menu.open = false;
        self.pending_level_change = None;
        self.pending_loaded_save = None;
        self.loading.clear();
        self.teardown_active_level(false, ctx);
        if let Some(e) = self.menu_backdrop_entity
            && let Some(r) = ctx.world.renderables.get_mut_tracked(e, ctx.world.tick)
        {
            r.visible = true;
        }
        apply_menu_backdrop_env(&mut ctx.environment);
        self.active_choice = None;
        self.state = AppState::Menu;
    }

    fn open_game_main_menu(
        &mut self,
        game: &str,
        game_dir: &Path,
        viewport: (u32, u32),
        ctx: &mut EngineContext,
    ) {
        if self.state != AppState::Menu {
            self.return_to_menu(ctx);
        }
        if let Some(sc) = self.scripts.take() {
            sc.shutdown(&mut self.sound_sys, ctx);
        }
        let need_session = self
            .game_session
            .as_ref()
            .is_none_or(|gs| !gs.matches_dir(game_dir));
        if need_session {
            self.game_session = Some(GameSession::open(game_dir, self.start_weapon));
        }
        let sound_files = self.sound_sys.files_for(game_dir);
        let particle_lib = self.particle_cache.get(game_dir);
        if let Some(sc) = Scripts::open_for_menu(
            game,
            game_dir,
            &self.shell,
            sound_files,
            particle_lib,
            game_ui::ui_logical_viewport(viewport),
        ) {
            if let Some(ref gs) = self.game_session {
                gs.player.actor_for(Some(&sc.engine));
            }
            sc.engine.activate_main_menu(true);
            self.scripts = Some(sc);
            log_info!(
                "Noolith: opened main menu for {game} ({})",
                game_dir.display()
            );
        } else {
            let msg = format!(
                "Noolith: {game} has no converted scripts in {}",
                game_dir.display()
            );
            self.shell.report(&msg, true);
            self.console.log(ConsoleTone::Warn, msg);
        }
    }

    fn apply_ui_actions(
        &mut self,
        actions: Vec<(UiAction, f32)>,
        viewport: (u32, u32),
        ctx: &mut EngineContext,
    ) {
        for (action, slider_t) in actions {
            match action {
                UiAction::SwitchPage(page) => {
                    self.menu.page = page;
                    self.menu.folder_focused = false;
                    self.ui_driver.scroll_offset = 0;
                    if page == menu::Page::Install {
                        self.menu.request_rescan();
                    }
                }
                UiAction::StartLevel(lvl) => {
                    self.shell.save_settings();
                    self.enter_loading(lvl, None, false, ctx);
                }
                UiAction::OpenGameMainMenu { game, game_dir } => {
                    self.shell.save_settings();
                    self.open_game_main_menu(&game, &game_dir, viewport, ctx);
                }
                UiAction::ConvertGame(target) => {
                    self.shell.convert(&target, ConvertRequest::default());
                }
                UiAction::FocusFolderBox(focused) => {
                    self.menu.folder_focused = focused;
                }
                UiAction::SubmitFolderBox => {
                    self.menu.submit_folder(&mut self.shell);
                }
                UiAction::ToggleBoolSetting(name) => {
                    let next = if self.shell.settings.is_on(name) {
                        0.0
                    } else {
                        1.0
                    };
                    self.shell.settings.set(name, next);
                    self.shell.save_settings();
                }
                UiAction::DragFloatSetting {
                    name,
                    min,
                    max,
                    integer,
                } => {
                    if let Some(spec) = setting(name) {
                        let mut v = min + (max - min) * slider_t;
                        if integer {
                            v = v.round();
                        }
                        self.shell.settings.set(spec.name, v);
                        self.shell.save_settings();
                    }
                }
                UiAction::OpenSettingsOverlay => self.game_menu.open = true,
                UiAction::CloseSettingsOverlay => self.game_menu.open = false,
                UiAction::ReturnToMenu => self.return_to_menu(ctx),
                UiAction::QuitApp => {
                    self.shell.save_settings();
                    ctx.request_quit();
                }
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn apply_console_effects(
        &mut self,
        effects: Vec<ConsoleEffect>,
        viewport: (u32, u32),
        ctx: &mut EngineContext,
    ) {
        for eff in effects {
            match eff {
                ConsoleEffect::LoadLevel(lvl) => self.enter_loading(lvl, None, false, ctx),
                ConsoleEffect::ReturnToMenu => self.return_to_menu(ctx),
                ConsoleEffect::QuitApp => {
                    self.shell.save_settings();
                    ctx.request_quit();
                }
                ConsoleEffect::MainMenu(arg) => {
                    let lower_arg = arg.as_deref().map(str::to_ascii_lowercase);
                    if self.state == AppState::Playing {
                        if let Some(ref sc) = self.scripts {
                            let core = sc.engine.core();
                            let want_on = match lower_arg.as_deref() {
                                Some("off" | "0") => false,
                                Some("on" | "1") => true,
                                _ => !core.is_main_menu_active(),
                            };
                            core.execute_console(if want_on {
                                "main_menu on"
                            } else {
                                "main_menu off"
                            });
                        } else {
                            self.game_menu.open =
                                !matches!(lower_arg.as_deref(), Some("off" | "0"));
                        }
                    } else if matches!(lower_arg.as_deref(), Some("off" | "0")) {
                        self.game_ui
                            .queued_commands
                            .push(noolith_game::game_ui::UiCommand::QuitToLauncher);
                    } else {
                        let chosen = match lower_arg.as_deref() {
                            Some(g) if g != "on" && g != "1" => Some(g.to_owned()),
                            _ => self
                                .active_choice
                                .as_ref()
                                .map(|c| c.game.clone())
                                .or_else(|| self.scripts.as_ref().map(|s| s.game().to_owned()))
                                .or_else(|| {
                                    list_levels(&self.shell.data_root)
                                        .into_iter()
                                        .map(|(g, _)| g)
                                        .find(|g| self.shell.game_dir(g).join("scripts").is_dir())
                                }),
                        };
                        if let Some(g) = chosen {
                            let dir = self.shell.game_dir(&g);
                            self.open_game_main_menu(&g, &dir, viewport, ctx);
                        } else {
                            self.console.log(
                                ConsoleTone::Warn,
                                "Usage: noolith.MainMenu <game> (no scripted game selected)",
                            );
                        }
                    }
                }
                ConsoleEffect::SetFly(want) => {
                    if let Some(ref mut lvl) = self.active_level {
                        let on = want.unwrap_or(!lvl.player.rules.flying);
                        lvl.player.rules.set_flying(on);
                        self.console.log(
                            ConsoleTone::Info,
                            format!("Noolith: flying {}", if on { "on" } else { "off" }),
                        );
                    } else {
                        self.console
                            .log(ConsoleTone::Warn, "noolith.Fly needs a loaded level.");
                    }
                }
                ConsoleEffect::SetNoclip(want) => {
                    if let Some(ref mut lvl) = self.active_level {
                        let on = want.unwrap_or(!lvl.player.rules.noclip);
                        lvl.player.rules.set_noclip(on);
                        self.console.log(
                            ConsoleTone::Info,
                            format!("Noolith: noclip {}", if on { "on" } else { "off" }),
                        );
                    } else {
                        self.console
                            .log(ConsoleTone::Warn, "noolith.Noclip needs a loaded level.");
                    }
                }
                ConsoleEffect::TeleportCamera(pos, angles) => {
                    if let Some(ref mut lvl) = self.active_level {
                        lvl.player.goto_xray(pos, angles);
                        let _ = lvl.player.sync_camera(
                            0.0,
                            &self.shell,
                            viewport,
                            (0.0, 0.0),
                            |_| None,
                            ctx,
                        );
                        self.console.log(
                            ConsoleTone::Info,
                            format!("Noolith: at {:.1} {:.1} {:.1}", pos[0], pos[1], pos[2]),
                        );
                    } else {
                        let (yaw, pitch) = angles.unwrap_or((0.0, 0.0));
                        let tr = space::xray_view(pos, yaw, pitch);
                        ctx.environment.camera_eye = tr.position;
                        ctx.environment.camera_target = tr.position + tr.forward();
                    }
                }
                ConsoleEffect::ShowPosition => {
                    if let Some(ref lvl) = self.active_level {
                        let eyes = space::xray_position(lvl.player.eye());
                        self.console.log(
                            ConsoleTone::Info,
                            format!(
                                "Usage: noolith.Goto <x> <y> <z> [yaw] [pitch] (now at {:.1} {:.1} {:.1}, yaw {:.1}, pitch {:.1})",
                                eyes[0],
                                eyes[1],
                                eyes[2],
                                lvl.player.rules.yaw.to_degrees(),
                                lvl.player.rules.pitch.to_degrees()
                            ),
                        );
                    } else {
                        self.console.log(
                            ConsoleTone::Info,
                            "Usage: noolith.Goto <x> <y> <z> [yaw] [pitch]",
                        );
                    }
                }
                ConsoleEffect::TimeCommand(arg) => {
                    if let Some(env) = self
                        .active_level
                        .as_mut()
                        .and_then(|lvl| lvl.environment.as_mut())
                    {
                        if arg.is_empty() {
                            self.console.log(
                                ConsoleTone::Info,
                                format!("Noolith: time {}", env.describe()),
                            );
                        } else if let Some(secs) = parse_time_of_day(&arg) {
                            env.set_time_of_day(secs);
                            if let Some(ref sc) = self.scripts {
                                sc.clock.set_time_of_day(secs);
                            }
                            self.console.log(
                                ConsoleTone::Info,
                                format!("Noolith: time {}", env.describe()),
                            );
                        } else {
                            self.console
                                .log(ConsoleTone::Warn, "Usage: noolith.Time [hh:mm]");
                        }
                    } else {
                        self.console
                            .log(ConsoleTone::Warn, "noolith.Time needs a loaded level.");
                    }
                }
                ConsoleEffect::WeatherCommand(arg) => {
                    if let Some(env) = self
                        .active_level
                        .as_mut()
                        .and_then(|lvl| lvl.environment.as_mut())
                    {
                        if arg.is_empty() {
                            let names = env.weathers().join(", ");
                            self.console.log(
                                ConsoleTone::Info,
                                format!(
                                    "Noolith: weathers: {names} (current: {})",
                                    env.weather_name()
                                ),
                            );
                        } else if env.set_weather(&arg) {
                            self.console.log(
                                ConsoleTone::Info,
                                format!("Noolith: weather {}", env.describe()),
                            );
                        } else {
                            let names = env.weathers().join(", ");
                            self.console
                                .log(ConsoleTone::Warn, format!("Noolith: no weather '{arg}'."));
                            self.console.log(
                                ConsoleTone::Info,
                                format!(
                                    "Noolith: weathers: {names} (current: {})",
                                    env.weather_name()
                                ),
                            );
                        }
                    } else {
                        self.console
                            .log(ConsoleTone::Warn, "noolith.Weather needs a loaded level.");
                    }
                }
                ConsoleEffect::PlaySound(snd_name) => {
                    let game_dir = self
                        .active_choice
                        .as_ref()
                        .map(|c| c.game_dir.clone())
                        .or_else(|| self.scripts.as_ref().map(|s| s.game_dir().to_path_buf()));
                    if let Some(dir) = game_dir {
                        let eye = ctx.environment.camera_eye;
                        let fwd = (ctx.environment.camera_target - eye).normalize_or_zero();
                        let at = eye + fwd * 2.0;
                        let som = self
                            .active_level
                            .as_ref()
                            .and_then(|l| l.level_sound.som.as_ref());
                        let _ = self.sound_sys.play(
                            &dir,
                            &PlaySound::at(snd_name, at),
                            som,
                            eye,
                            &self.shell,
                            ctx,
                        );
                    } else {
                        self.console.log(
                            ConsoleTone::Warn,
                            "noolith.PlaySound needs an active game or loaded level.",
                        );
                    }
                }
                ConsoleEffect::SoundEnv => {
                    if let Some(ref lvl) = self.active_level {
                        self.console
                            .log(ConsoleTone::Info, lvl.level_sound.describe_env());
                    } else {
                        self.console
                            .log(ConsoleTone::Warn, "noolith.SoundEnv works while playing.");
                    }
                }
                ConsoleEffect::SpawnStaticModel(model_name) => {
                    if let (Some(ch), Some(lvl)) =
                        (self.active_choice.as_ref(), self.active_level.as_mut())
                    {
                        match scene::load_static_model(&ch.game_dir, &model_name) {
                            Ok(loaded) => {
                                let tris = loaded.triangles;
                                let key = loaded.key.clone();
                                let fwd = (ctx.environment.camera_target
                                    - ctx.environment.camera_eye)
                                    .normalize_or_zero();
                                let flat = Vec3::new(fwd.x, 0.0, fwd.z);
                                let face = if flat.length_sq() > 1e-4 {
                                    -flat.normalize_or_zero()
                                } else {
                                    Vec3::Z
                                };
                                let place = space::transform_looking_to(
                                    ctx.environment.camera_eye + fwd * 3.0,
                                    face,
                                    Vec3::Y,
                                );
                                lvl.spawn_static_model(loaded, place, &self.shell, ctx);
                                self.console.log(
                                    ConsoleTone::Info,
                                    format!("Spawned {key} ({tris} triangles)"),
                                );
                            }
                            Err(err) => self.console.log(ConsoleTone::Warn, err),
                        }
                    } else {
                        self.console.log(
                            ConsoleTone::Warn,
                            "noolith.SpawnModel needs a loaded level.",
                        );
                    }
                }
                ConsoleEffect::SpawnCharacter(model_name, motion) => {
                    if let (Some(ch), Some(lvl)) =
                        (self.active_choice.as_ref(), self.active_level.as_mut())
                    {
                        let feet = lvl.player.feet();
                        let fwd = space::xray_direction(lvl.player.rules.forward());
                        let place = space::transform_looking_to(feet + fwd * 3.0, -fwd, Vec3::Y);
                        match lvl.spawn_character(
                            &ch.game_dir,
                            &model_name,
                            &motion,
                            place,
                            &self.shell,
                            ctx,
                        ) {
                            Ok(key) => self.console.log(
                                ConsoleTone::Info,
                                format!("Noolith: spawned character {key}"),
                            ),
                            Err(err) => self.console.log(ConsoleTone::Warn, err),
                        }
                    } else {
                        self.console.log(
                            ConsoleTone::Warn,
                            "noolith.SpawnCharacter needs a loaded level.",
                        );
                    }
                }
                ConsoleEffect::PlayMotion(motion) => {
                    if let Some(ref mut lvl) = self.active_level {
                        let n = lvl.play_motion_on_spawned(&motion);
                        self.console.log(
                            ConsoleTone::Info,
                            format!("Noolith: {n} models playing {motion}"),
                        );
                    } else {
                        self.console.log(
                            ConsoleTone::Warn,
                            "noolith.PlayMotion needs a loaded level.",
                        );
                    }
                }
                ConsoleEffect::PlayParticles(effect) => {
                    if let (Some(ch), Some(lvl)) =
                        (self.active_choice.as_ref(), self.active_level.as_mut())
                    {
                        let exists = self
                            .particle_cache
                            .get(&ch.game_dir)
                            .is_some_and(|lib| noolith_game::particles::exists(&lib, &effect));
                        if !exists {
                            self.console.log(
                                ConsoleTone::Warn,
                                format!("Noolith: no particle effect or group {effect}"),
                            );
                        } else {
                            let eye = ctx.environment.camera_eye;
                            let fwd = (ctx.environment.camera_target - eye).normalize_or_zero();
                            let flat = Vec3::new(fwd.x, 0.0, fwd.z);
                            let dir = if flat.length_sq() > 1e-4 {
                                flat.normalize_or_zero()
                            } else {
                                Vec3::NEG_Z
                            };
                            lvl.particles.enqueue(PlayParticles::one_shot(
                                effect,
                                Transform::from_position(eye + dir * 4.0),
                            ));
                        }
                    } else {
                        self.console.log(
                            ConsoleTone::Warn,
                            "noolith.PlayParticles needs a loaded level.",
                        );
                    }
                }
                ConsoleEffect::ClearRuntimeCache => {
                    if let Some(ref mut lvl) = self.active_level {
                        lvl.runtime_models.clear();
                    }
                    self.sound_sys.clear_cache();
                    self.game_ui.textures.clear();
                    self.particle_cache.clear();
                    self.console
                        .log(ConsoleTone::Info, "Noolith: caches cleared");
                }
                ConsoleEffect::RunLua(code) => {
                    let Some(ref sc) = self.scripts else {
                        self.console.log(
                            ConsoleTone::Warn,
                            "noolith.Lua needs a running script engine (load a scripted level or open its Main menu).",
                        );
                        continue;
                    };
                    let printed = Rc::new(std::cell::RefCell::new(Vec::new()));
                    let sink = Rc::clone(&printed);
                    let prev =
                        sc.engine
                            .print_handler
                            .borrow_mut()
                            .replace(Rc::new(move |line: &str| {
                                sink.borrow_mut().push(line.to_owned());
                            }));
                    let outcome = sc.engine.run_string(&code);
                    *sc.engine.print_handler.borrow_mut() = prev;
                    let lines = std::mem::take(&mut *printed.borrow_mut());
                    for line in lines {
                        self.console.log(ConsoleTone::Info, line);
                    }
                    match outcome {
                        Ok(results) => {
                            if !results.is_empty() {
                                self.console.log(ConsoleTone::Info, results.join("\t"));
                            }
                        }
                        Err(err) => self.console.log(ConsoleTone::Warn, err),
                    }
                }
                ConsoleEffect::CheckScripts(run_top) => {
                    let Some(ref sc) = self.scripts else {
                        self.console.log(
                            ConsoleTone::Warn,
                            "noolith.CheckScripts needs a running script engine.",
                        );
                        continue;
                    };
                    let names = sc.engine.script_names();
                    if names.is_empty() {
                        self.console.log(
                            ConsoleTone::Warn,
                            format!(
                                "No scripts in {}/scripts (convert the game first).",
                                sc.engine.data_dir()
                            ),
                        );
                        continue;
                    }
                    let mut errors = Vec::new();
                    for name in &names {
                        let res = if run_top {
                            sc.engine.run_script(name)
                        } else {
                            sc.engine.compile_script(name)
                        };
                        if let Err(err) = res {
                            errors.push(err);
                        }
                    }
                    let total = names.len();
                    let failed = errors.len();
                    for err in errors {
                        self.console.log(ConsoleTone::Warn, err);
                    }
                    self.console.log(
                        if failed > 0 {
                            ConsoleTone::Warn
                        } else {
                            ConsoleTone::Info
                        },
                        format!(
                            "{total} scripts {}, {failed} with errors.",
                            if run_top { "run" } else { "compiled" }
                        ),
                    );
                }
                ConsoleEffect::ScriptReport => {
                    if let Some(ref sc) = self.scripts {
                        let (status, missing) = sc.describe();
                        self.console
                            .log(ConsoleTone::Info, format!("Scripts: {status}"));
                        if !missing.is_empty() {
                            self.console.log(
                                ConsoleTone::Info,
                                format!(
                                    "Not ported yet, in the order the scripts first used them ({}): {}",
                                    missing.len(),
                                    missing.join(", ")
                                ),
                            );
                        }
                    } else {
                        self.console
                            .log(ConsoleTone::Info, "Scripts: no game running");
                    }
                }
                ConsoleEffect::ScriptProfileNow(secs) => {
                    let Some(ref mut sc) = self.scripts else {
                        self.console.log(
                            ConsoleTone::Warn,
                            "Script profile: no game running (load a scripted level first)",
                        );
                        continue;
                    };
                    if sc.engine.is_profiling() {
                        self.console
                            .log(ConsoleTone::Info, "Script profile: one is already running");
                    } else {
                        sc.start_profile_now(secs);
                        self.console.log(
                            ConsoleTone::Info,
                            format!("Script profile: {secs:.0} s of play"),
                        );
                    }
                }
                ConsoleEffect::ALifeReport => {
                    let Some(ref sc) = self.scripts else {
                        self.console.log(
                            ConsoleTone::Info,
                            "A-Life: no game running (load a scripted level first)",
                        );
                        continue;
                    };
                    let online = self
                        .active_level
                        .as_ref()
                        .map_or(0, |l| l.people.online_count());
                    self.console.log(
                        ConsoleTone::Info,
                        format!(
                            "A-Life: {}; {online} shown on the level",
                            sc.engine.describe_alife()
                        ),
                    );
                }
                ConsoleEffect::ResetScripts => {
                    if let Some(sc) = self.scripts.take() {
                        sc.shutdown(&mut self.sound_sys, ctx);
                    }
                    if self.state == AppState::Playing
                        && let (Some(ch), Some(gs), Some(lvl)) = (
                            self.active_choice.as_ref(),
                            self.game_session.as_ref(),
                            self.active_level.as_mut(),
                        )
                    {
                        lvl.people.clear(&mut lvl.physics, ctx);
                        let sound_files = self.sound_sys.files_for(&ch.game_dir);
                        let particle_lib = self.particle_cache.get(&ch.game_dir);
                        self.scripts = Scripts::open_for_level(
                            ch,
                            &self.shell,
                            &gs.player,
                            None,
                            sound_files,
                            particle_lib,
                            game_ui::ui_logical_viewport(viewport),
                        );
                    }
                    self.console
                        .log(ConsoleTone::Info, "Noolith: script engine reset");
                }
                ConsoleEffect::PressKey(dik) => {
                    if let Some(ref mut gs) = self.game_session {
                        let (torch_opt, player_opt) = match self.active_level.as_mut() {
                            Some(l) => (Some(&mut l.torch), Some(&l.player)),
                            None => (None, None),
                        };
                        let click = gs.press_dik(
                            dik,
                            self.game_ui.state.captures_input,
                            self.scripts.as_ref(),
                            torch_opt,
                            player_opt,
                            &mut self.game_ui.queued_commands,
                        );
                        if let (Some(snd), Some(ch), Some(lvl)) = (
                            click,
                            self.active_choice.as_ref(),
                            self.active_level.as_ref(),
                        ) {
                            let _ = self.sound_sys.play(
                                &ch.game_dir,
                                &PlaySound::sfx_2d(snd, 1.0),
                                lvl.level_sound.som.as_ref(),
                                lvl.player.eye(),
                                &self.shell,
                                ctx,
                            );
                        }
                    } else if self.game_ui.state.captures_input
                        && let Some(ref sc) = self.scripts
                    {
                        let core = sc.engine.core();
                        core.ui_key(dik, true);
                        core.ui_key(dik, false);
                    }
                }
                ConsoleEffect::UiQuads => {
                    for line in GameUiManager::describe_quads(self.scripts.as_ref()) {
                        self.console.log(ConsoleTone::Info, line);
                    }
                }
                ConsoleEffect::UiCommand(cmd) => {
                    self.game_ui.queued_commands.push(cmd);
                }
            }
        }
    }
}

impl MonorokGame for NoolithApp {
    fn setup(ctx: &mut EngineContext) -> Self {
        let opts = ctx.world.resources.remove::<Options>().unwrap_or_default();
        let data_root = opts
            .data_root
            .clone()
            .unwrap_or_else(installs::default_data_root);
        let shell = Shell::new(settings::default_path(), data_root.clone());
        log_info!(
            "Noolith (Monorok): converted games in {}",
            data_root.display()
        );

        let start = opts
            .level
            .as_ref()
            .map(|(place, level)| choice(place, level, &data_root));
        let start_camera_arg = opts
            .camera
            .map(|[x, y, z, yaw, pitch]| space::xray_view([x, y, z], yaw, pitch));

        let mut console = ConsoleState::default();
        if let Some(ref spec) = opts.test {
            console.queue(format!("noolith.Test {spec}"));
        }
        for cmd in &opts.commands {
            if start.is_some() {
                console.queue_on_play(cmd.clone());
            } else {
                console.queue(cmd.clone());
            }
        }

        let test_run = opts.screenshot.clone().map(|shot| {
            TestRun::new(
                shot,
                opts.screenshot_after.unwrap_or(DEFAULT_WAIT),
                if start.is_some() {
                    AppState::Playing
                } else {
                    AppState::Menu
                },
            )
        });
        let benchmark = opts.benchmark.map(|seconds| Benchmark { seconds });
        let start_weapon = StartWeapon {
            slot: opts.weapon,
            fire: opts.fire,
            aim: opts.aim,
        };

        apply_menu_backdrop_env(&mut ctx.environment);
        ctx.environment.tonemap_mode = DisplayTonemap::AgxNeutral;
        // Branch A (`isDielectricGlass`) traces crisp glass/water reflections unconditionally;
        // keeping `enable_rt_reflections = false` disables Branch B's noisy 1-SPP opaque glossy rays.
        // Keeping `enable_volumetric_god_rays = false` preserves full physical height fog & haze while
        // avoiding 5-12 full-screen non-opaque TLAS shadow ray-queries per pixel on foliage maps.
        ctx.environment.enable_rt_reflections = false;
        ctx.environment.enable_volumetric_god_rays = false;
        ctx.environment.god_ray_intensity = 0.0;
        let _ = opts.raster;
        if let Some(cam) = start_camera_arg {
            ctx.environment.camera_eye = cam.position;
            ctx.environment.camera_target = cam.position + cam.forward();
        } else {
            ctx.environment.camera_eye = Vec3::new(0.0, 1.7, 4.0);
            ctx.environment.camera_target = Vec3::ZERO;
        }
        let backdrop = ctx.spawn_lit_mesh(Vec3::new(0.0, -100.0, 50.0), 1);
        let setting_fs = shell.settings.is_on("noolith.Fullscreen");
        let initial_fs = !opts.windowed && setting_fs;
        ctx.set_borderless_fullscreen(initial_fs);
        let init_render_scale = shell.settings.get("noolith.RenderScale").clamp(0.5, 1.0);
        ctx.assets.set_render_scale(init_render_scale);

        let mut app = Self {
            shell,
            installed: Installed::default(),
            ui_driver: UiDriver::default(),
            menu: MenuState::default(),
            game_menu: GameMenu::default(),
            loading: LoadingState::default(),
            console,
            shots: PendingShots::default(),
            test_run,
            test_seq: None,
            benchmark,
            bench_state: BenchmarkState::default(),
            state: AppState::Menu,
            active_choice: None,
            active_level: None,
            sound_sys: SoundSystem::default(),
            particle_cache: ParticleCache::default(),
            game_session: None,
            scripts: None,
            pending_level_change: None,
            pending_loaded_save: None,
            kept_level_change_for_actor: false,
            hands: HandsState::default(),
            game_ui: GameUiManager::default(),
            start_weapon,
            start_torch: opts.torch,
            player_input_enabled: true,
            menu_backdrop_entity: Some(backdrop),
            character_arg: opts.character,
            start_camera_arg,
            elapsed: 0.0,
            last_escape_down: false,
            applied_fullscreen: initial_fs,
            last_setting_fullscreen: setting_fs,
            applied_render_scale: init_render_scale,
            fixed_ticks_this_frame: 0,
        };
        if let Some(initial_choice) = start {
            app.enter_loading(initial_choice, None, false, ctx);
        }
        app
    }

    fn fixed_update(&mut self, ctx: &mut EngineContext, fixed_dt: f32) {
        if self.fixed_ticks_this_frame >= 2 {
            return;
        }
        self.fixed_ticks_this_frame += 1;
        if self.state == AppState::Playing
            && let Some(ref mut lvl) = self.active_level
        {
            let paused = self.game_menu.open || self.game_ui.paused;
            lvl.step_fixed(&ctx.job_pool, fixed_dt, f64::from(self.elapsed), paused);
        }
    }

    #[allow(clippy::too_many_lines)]
    fn update(&mut self, ctx: &mut EngineContext, raw_frame_dt: f32) {
        let sys_start = Instant::now();
        self.fixed_ticks_this_frame = 0;
        models::reset_frame_skin_budget();
        let frame_dt = raw_frame_dt.min(0.1);
        self.elapsed += frame_dt;
        let viewport = ctx.window_size();
        let events = ctx.input_events().to_vec();
        let cursor = ctx.cursor_position_px();
        let lmb = ctx.is_mouse_down(MouseButton::Left);
        let esc_down = ctx.is_key_down(KeyCode::Escape);
        let esc_just_pressed = esc_down && !self.last_escape_down;
        self.last_escape_down = esc_down;

        if !is_unattended(self.test_run.as_ref(), self.test_seq.as_ref()) {
            let host_fs = ctx.is_borderless_fullscreen();
            if host_fs != self.applied_fullscreen {
                self.applied_fullscreen = host_fs;
                self.last_setting_fullscreen = host_fs;
                self.shell
                    .settings
                    .set("noolith.Fullscreen", if host_fs { 1.0 } else { 0.0 });
                self.shell.save_settings();
            } else {
                let setting_fs = self.shell.settings.is_on("noolith.Fullscreen");
                if setting_fs != self.last_setting_fullscreen {
                    self.last_setting_fullscreen = setting_fs;
                    self.applied_fullscreen = setting_fs;
                    ctx.set_borderless_fullscreen(setting_fs);
                }
            }
        }

        let want_scale = self
            .shell
            .settings
            .get("noolith.RenderScale")
            .clamp(0.5, 1.0);
        if (want_scale - self.applied_render_scale).abs() > 1e-4 {
            self.applied_render_scale = want_scale;
            ctx.assets.set_render_scale(want_scale);
        }

        // 1. Console input & scheduled commands.
        self.console.handle_input(&events);
        if !self.console.open
            && self.state == AppState::Menu
            && !self.game_ui.state.menu_active
            && self.menu.folder_focused
        {
            match ui::apply_text_box_events(&mut self.menu.folder_input, &events) {
                Some(true) => self.menu.submit_folder(&mut self.shell),
                Some(false) => self.menu.folder_focused = false,
                None => {}
            }
        } else if !self.console.open && self.state == AppState::Playing && esc_just_pressed {
            if self.game_menu.open {
                self.game_menu.open = false;
            } else if self.scripts.is_none() {
                self.game_menu.open = !self.game_menu.open;
            }
        }

        let effects = {
            let scripts_info = self.scripts.as_ref().map(|s| (s.game(), s.game_dir()));
            self.console.step(
                frame_dt,
                self.state,
                self.active_choice.as_ref(),
                scripts_info,
                &mut self.shell,
                &mut self.menu,
                &mut self.shots,
                &mut self.test_seq,
                &mut ctx.assets,
            )
        };
        self.apply_console_effects(effects, viewport, ctx);

        // 2. State transitions (`Loading -> Playing | Menu`).
        if self.state == AppState::Loading
            && let Some(cur_choice) = self.active_choice.clone()
            && let Some((next_state, loaded_scene)) =
                self.loading.poll_finish(&cur_choice, &mut self.shell)
        {
            self.state = next_state;
            if let Some(scene) = loaded_scene {
                if let Some(e) = self.menu_backdrop_entity
                    && let Some(r) = ctx.world.renderables.get_mut_tracked(e, ctx.world.tick)
                {
                    r.visible = false;
                }
                let saved_pose = self
                    .pending_loaded_save
                    .as_ref()
                    .map(|sv| (sv.feet, sv.yaw, sv.pitch));

                // Pre-warm UI atlases FIRST so `SpriteBatcher` UI textures always
                // land in low descriptor slots (`< 512`) ahead of 3D scene textures.
                let enter_t0 = Instant::now();
                self.game_ui.warm_up(&cur_choice.game_dir, ctx);
                let ui_ms = enter_t0.elapsed().as_secs_f32() * 1000.0;

                let spawn_t0 = Instant::now();
                let mut spawned = ActiveLevel::spawn_from_scene(
                    scene,
                    &cur_choice,
                    &self.shell,
                    self.start_camera_arg.take(),
                    saved_pose,
                    self.start_torch,
                    &mut self.particle_cache,
                    ctx,
                );
                let spawn_ms = spawn_t0.elapsed().as_secs_f32() * 1000.0;
                let scripts_t0 = Instant::now();

                // Ensure `GameSession` matches `cur_choice.game_dir`.
                let reuse_gs = self
                    .game_session
                    .as_ref()
                    .is_some_and(|gs| gs.matches_dir(&cur_choice.game_dir));
                if !reuse_gs {
                    self.game_session =
                        Some(GameSession::open(&cur_choice.game_dir, self.start_weapon));
                }
                if let Some(ref mut gs) = self.game_session {
                    gs.enter_level(&cur_choice.level);
                    spawned.register_initial_items(&gs.player, ctx);
                }

                // Open or finish `Scripts` for the level.
                let sound_files = self.sound_sys.files_for(&cur_choice.game_dir);
                let particle_lib = self.particle_cache.get(&cur_choice.game_dir);
                if let Some(lc) = self.pending_level_change.take() {
                    if let Some(ref mut sc) = self.scripts {
                        sc.finish_level_change(&lc, sound_files, particle_lib);
                        self.kept_level_change_for_actor = true;
                    }
                } else {
                    if let Some(old_sc) = self.scripts.take() {
                        old_sc.shutdown(&mut self.sound_sys, ctx);
                    }
                    if let Some(ref gs) = self.game_session {
                        self.scripts = Scripts::open_for_level(
                            &cur_choice,
                            &self.shell,
                            &gs.player,
                            self.pending_loaded_save.as_ref(),
                            sound_files,
                            particle_lib,
                            game_ui::ui_logical_viewport(viewport),
                        );
                    }
                    self.kept_level_change_for_actor = false;
                }

                if self.scripts.is_none()
                    && let Some(ref sv) = self.pending_loaded_save
                    && let Some(ref mut env) = spawned.environment
                {
                    env.set_time_of_day(sv.time_of_day);
                    if !sv.weather.is_empty() {
                        let _ = env.set_weather(&sv.weather);
                    }
                }

                // Settle ground placement, run initial actor + A-Life switches,
                // and pre-load initial HUD/NPC models; subsequent A-Life waves
                // stream incrementally via `VulkanAaaaPipeline::append_meshes`.
                for _ in 0..2 {
                    if !spawned.player.rules.waiting {
                        break;
                    }
                    let _ = spawned.player.step_movement(
                        1.0 / 60.0,
                        false,
                        &self.shell,
                        &mut spawned.physics,
                        None,
                        ctx,
                    );
                }

                if !spawned.player.rules.waiting
                    && let (Some(sc), Some(gs)) =
                        (self.scripts.as_mut(), self.game_session.as_ref())
                {
                    let was_actor = sc.actor;
                    sc.bring_actor(
                        &spawned.player,
                        &gs.player,
                        spawned.environment.as_mut(),
                        self.pending_loaded_save.as_ref(),
                        self.kept_level_change_for_actor,
                    );
                    if !was_actor && sc.actor {
                        self.pending_loaded_save = None;
                        self.kept_level_change_for_actor = false;
                    }
                    let warm_cam_tf = spawned.player.sync_camera(
                        0.0,
                        &self.shell,
                        viewport,
                        (0.0, 0.0),
                        |_| None,
                        ctx,
                    );
                    let warm_fov = ctx.environment.fov_y_degrees;
                    let ui_vp = game_ui::ui_logical_viewport(viewport);
                    // Sweep the full initial `all.spawn` online radius during level load so
                    // nearby NPCs and space restrictors are already online on Frame 0 instead
                    // of trickling in and hitching over the first 15 seconds of walking!
                    if let Some(alife) = sc.engine.alife() {
                        alife.set_objects_per_update(4_096);
                    }
                    for i in 0..4 {
                        if i == 2
                            && let Some(alife) = sc.engine.alife()
                        {
                            alife.set_objects_per_update(10);
                        }
                        let _ = sc.step(
                            0.004,
                            false,
                            &self.shell,
                            &mut spawned.player,
                            &spawned.physics.jolt,
                            spawned.environment.as_mut(),
                            &mut spawned.torch,
                            &mut self.player_input_enabled,
                            &warm_cam_tf,
                            warm_fov,
                            ui_vp,
                            &mut self.sound_sys,
                            spawned.level_sound.som.as_ref(),
                            ctx,
                        );
                    }
                    if let Some(alife) = sc.engine.alife() {
                        alife.set_objects_per_update(10);
                    }
                    spawned.physics.sync_scripted(0.0, sc, ctx);
                    spawned
                        .physics
                        .sync_visuals(self.shell.settings.is_on("noolith.ShowProps"), ctx);
                    spawned.people.warm_up_initial(
                        &cur_choice.game_dir,
                        &self.shell,
                        Some(&gs.player),
                        sc,
                        &mut spawned.physics,
                        &mut spawned.runtime_models,
                        ctx,
                    );
                }

                if let Some(ref mut gs) = self.game_session {
                    gs.step_actor_and_weapon(
                        0.0,
                        false,
                        false,
                        &cur_choice.game_dir,
                        &self.shell,
                        &mut spawned.player,
                        self.scripts.as_ref(),
                        ctx.environment.fov_y_degrees,
                        viewport,
                        &mut self.sound_sys,
                        spawned.level_sound.som.as_ref(),
                        ctx,
                    );
                    spawned.level_items.warm_up_dropped(
                        &cur_choice.game_dir,
                        &self.shell,
                        &gs.player,
                        &mut spawned.physics,
                        &mut spawned.runtime_models,
                        ctx,
                    );
                    spawned.anomalies.warm_up(
                        &cur_choice.game_dir,
                        &spawned.zones,
                        &self.shell,
                        &gs.player,
                        &mut spawned.runtime_models,
                        ctx,
                    );
                    self.hands.warm_up(
                        &cur_choice.game_dir,
                        &self.shell,
                        &gs.player,
                        &mut spawned.runtime_models,
                        ctx,
                    );
                }

                log_info!(
                    "Noolith: level ready in {:.0} ms (ui {:.0} ms, spawn {:.0} ms, scripts+warm {:.0} ms)",
                    enter_t0.elapsed().as_secs_f32() * 1000.0,
                    ui_ms,
                    spawn_ms,
                    scripts_t0.elapsed().as_secs_f32() * 1000.0,
                );
                self.active_level = Some(spawned);
                self.console.flush_on_play();
            }
        }

        // 3. Cursor lock & active level gameplay pipeline.
        let unattended = is_unattended(self.test_run.as_ref(), self.test_seq.as_ref());
        let lock_cursor = self.state == AppState::Playing
            && !self.game_menu.open
            && !self.console.open
            && !self.game_ui.state.captures_input
            && !self.game_ui.state.needs_cursor
            && !unattended;
        ctx.set_cursor_locked(lock_cursor);

        let mut triggered_level_change: Option<LevelChange> = None;

        if self.state == AppState::Playing
            && let (Some(cur_choice), Some(lvl)) =
                (self.active_choice.clone(), self.active_level.as_mut())
        {
            lvl.runtime_models.finish_reading(ctx);

            // Bring the script `actor` online once `LevelPlayer` has placed on ground.
            if !lvl.player.rules.waiting {
                if let (Some(sc), Some(gs)) = (self.scripts.as_mut(), self.game_session.as_ref()) {
                    let was_actor = sc.actor;
                    sc.bring_actor(
                        &lvl.player,
                        &gs.player,
                        lvl.environment.as_mut(),
                        self.pending_loaded_save.as_ref(),
                        self.kept_level_change_for_actor,
                    );
                    if !was_actor && sc.actor {
                        self.pending_loaded_save = None;
                        self.kept_level_change_for_actor = false;
                    }
                } else {
                    self.pending_loaded_save = None;
                }
            }

            let paused = self.game_menu.open || self.game_ui.paused;
            let controls_active =
                lock_cursor && self.player_input_enabled && !lvl.player.rules.dead;

            // Poll DirectInput weapon/inventory/torch/quicksave keys.
            if let Some(ref mut gs) = self.game_session {
                let torch_click = gs.poll_keys(
                    &events,
                    self.game_menu.open,
                    self.console.open,
                    self.game_ui.state.captures_input,
                    paused,
                    unattended,
                    self.player_input_enabled,
                    self.scripts.as_ref(),
                    Some(&mut lvl.torch),
                    &lvl.player,
                    &mut self.game_ui.queued_commands,
                    ctx,
                );
                if let Some(snd) = torch_click {
                    let _ = self.sound_sys.play(
                        &cur_choice.game_dir,
                        &PlaySound::sfx_2d(snd, 1.0),
                        lvl.level_sound.som.as_ref(),
                        lvl.player.eye(),
                        &self.shell,
                        ctx,
                    );
                }
            }

            // Step player capsule movement & footsteps.
            let footstep = if paused {
                None
            } else {
                let mut surf_guard = lvl.level_sound.surfaces.lock().ok();
                lvl.player.step_movement(
                    frame_dt,
                    controls_active,
                    &self.shell,
                    &mut lvl.physics,
                    surf_guard.as_deref_mut(),
                    ctx,
                )
            };

            // Sync camera with anomaly shake + `.anm` scripted camera effectors.
            let shake = (
                lvl.anomalies.camera_fx.shake_pitch,
                lvl.anomalies.camera_fx.shake_roll,
            );
            let scripts_ref = self.scripts.as_ref();
            let cam_tf = lvl.player.sync_camera(
                frame_dt,
                &self.shell,
                viewport,
                shake,
                |base_pose| {
                    let sc = scripts_ref?;
                    sc.engine
                        .has_cam_effectors()
                        .then(|| sc.engine.apply_cam_effectors(base_pose))
                },
                ctx,
            );
            let vert_fov_deg = ctx.environment.fov_y_degrees;

            // Step LuaJIT scripts, actor binder, A-Life, and script sounds.
            if let Some(ref mut sc) = self.scripts {
                let (maybe_lc, profile_lines) = sc.step(
                    frame_dt,
                    paused,
                    &self.shell,
                    &mut lvl.player,
                    &lvl.physics.jolt,
                    lvl.environment.as_mut(),
                    &mut lvl.torch,
                    &mut self.player_input_enabled,
                    &cam_tf,
                    vert_fov_deg,
                    game_ui::ui_logical_viewport(viewport),
                    &mut self.sound_sys,
                    lvl.level_sound.som.as_ref(),
                    ctx,
                );
                for line in profile_lines {
                    log_info!("{line}");
                    self.console.log(ConsoleTone::Info, line);
                }
                if maybe_lc.is_some() {
                    triggered_level_change = maybe_lc;
                }
                lvl.physics
                    .sync_scripted(if paused { 0.0 } else { frame_dt }, sc, ctx);
            }

            // Step actor condition, weapon firing/recoil/zoom, items, bullets, anomalies, people, hands.
            if let Some(ref mut gs) = self.game_session {
                gs.step_actor_and_weapon(
                    frame_dt,
                    paused,
                    self.game_ui.state.dialog_open,
                    &cur_choice.game_dir,
                    &self.shell,
                    &mut lvl.player,
                    self.scripts.as_ref(),
                    vert_fov_deg,
                    viewport,
                    &mut self.sound_sys,
                    lvl.level_sound.som.as_ref(),
                    ctx,
                );

                GameUiManager::try_use_target(
                    &gs.player,
                    self.scripts.as_ref(),
                    Some(&lvl.people),
                    &lvl.player,
                );

                let core_opt = self.scripts.as_ref().map(|s| s.engine.core());
                lvl.level_items.step(
                    frame_dt,
                    paused,
                    &cur_choice.game_dir,
                    &self.shell,
                    &lvl.player,
                    &gs.player,
                    core_opt,
                    &mut lvl.physics,
                    &mut lvl.runtime_models,
                    &mut self.sound_sys,
                    lvl.level_sound.som.as_ref(),
                    ctx,
                );

                let (mut hurts, combat_bursts) = lvl.bullets.step(
                    frame_dt,
                    paused,
                    &cur_choice.game_dir,
                    &self.shell,
                    Some(&lvl.player),
                    &gs.player,
                    self.scripts.as_ref(),
                    &gs.weapon_frame,
                    &lvl.people,
                    &mut lvl.physics,
                    Some(&mut lvl.level_sound),
                    &mut lvl.runtime_models,
                    &mut self.sound_sys,
                    ctx,
                );

                let (anom_hurts, anom_pfx) = lvl.anomalies.step(
                    frame_dt,
                    self.elapsed,
                    paused,
                    &cur_choice,
                    &lvl.zones,
                    &self.shell,
                    &mut lvl.player,
                    &gs.player,
                    self.scripts.as_ref(),
                    &lvl.people,
                    &mut lvl.level_items,
                    &lvl.bullets,
                    &mut lvl.physics,
                    &mut lvl.runtime_models,
                    &mut self.sound_sys,
                    lvl.level_sound.som.as_ref(),
                    ctx,
                );
                hurts.extend(anom_hurts);
                lvl.particles.apply_anomaly_commands(anom_pfx);

                lvl.people.step(
                    frame_dt,
                    paused,
                    &cur_choice.game_dir,
                    &self.shell,
                    lvl.environment.as_ref(),
                    Some(&gs.player),
                    self.scripts.as_mut(),
                    hurts,
                    &mut lvl.physics,
                    &mut lvl.runtime_models,
                    ctx,
                );

                let core_for_hands = self.scripts.as_ref().map(|s| s.engine.core());
                let shot_bursts = self.hands.step(
                    frame_dt,
                    paused,
                    &cur_choice.game_dir,
                    &self.shell,
                    &gs.player,
                    core_for_hands,
                    &gs.weapon_frame,
                    lvl.player.rules.view(),
                    &cam_tf,
                    vert_fov_deg,
                    viewport,
                    &mut lvl.runtime_models,
                    ctx,
                );

                for sb in shot_bursts {
                    lvl.particles
                        .enqueue(PlayParticles::one_shot(sb.effect, sb.transform));
                }
                for cb in combat_bursts {
                    lvl.particles
                        .enqueue(PlayParticles::one_shot(cb.effect, cb.transform));
                }
            }

            // Torch beam + omni lights.
            lvl.torch.step(
                lvl.player.eye(),
                lvl.player.rules.yaw,
                lvl.player.rules.pitch,
                frame_dt,
                self.shell.settings.get("noolith.LampIntensity"),
                self.shell.settings.is_on("noolith.LampShadows"),
                ctx,
            );

            // Drain physics impact particles & sounds.
            for pfx in lvl.physics.particle_events.drain(..) {
                lvl.particles
                    .enqueue(PlayParticles::one_shot(pfx.name, pfx.transform));
            }
            let phys_sounds = std::mem::take(&mut lvl.physics.sound_events);
            self.sound_sys.step_level(
                frame_dt,
                f64::from(self.elapsed),
                paused,
                &cur_choice.game_dir,
                lvl.player.eye(),
                lvl.player.feet(),
                footstep,
                phys_sounds,
                &lvl.physics.jolt,
                lvl.environment.as_mut(),
                &mut lvl.level_sound,
                &self.shell,
                ctx,
            );

            // Step particle effects & sprite batches.
            let p_board = self.scripts.as_ref().map(Scripts::particle_board);
            {
                let mut surf_guard = lvl.level_sound.surfaces.lock().ok();
                lvl.particles.step(
                    frame_dt,
                    paused,
                    &cur_choice.game_dir,
                    &self.shell,
                    &cam_tf,
                    &mut self.particle_cache,
                    surf_guard.as_deref_mut(),
                    p_board,
                    ctx,
                );
            }

            // Step level scene visuals, weather, grass, lamp fades, and HOM occlusion.
            lvl.step(frame_dt, paused, &self.shell, viewport, ctx);

            // Apply `.ppe` script + anomaly post-process effectors on top of `ctx.environment`.
            let script_ppe = self.scripts.as_ref().map(|sc| {
                sc.engine
                    .update_post_effectors(if paused { 0.0 } else { frame_dt })
            });
            script_effects::apply_post_effectors(
                script_ppe.as_ref(),
                lvl.anomalies.camera_fx.post_process.as_ref(),
                &self.shell,
                &mut ctx.environment,
            );
        }

        // Handle cross-level `CSE_ALifeLevelChanger` / `jump_to_level` transition.
        if let Some(lc) = triggered_level_change
            && let Some(cur_choice) = self.active_choice.clone()
        {
            if cur_choice
                .game_dir
                .join("levels")
                .join(&lc.dest_level)
                .exists()
            {
                log_info!(
                    "Noolith: changing level {} -> {}",
                    cur_choice.level,
                    lc.dest_level
                );
                if let Some(ref mut sc) = self.scripts {
                    sc.begin_level_change(&lc, &mut self.sound_sys, ctx);
                }
                if let Some(ref gs) = self.game_session {
                    gs.player.set_world_level(&lc.dest_level);
                }
                let next_choice = LevelChoice {
                    level: lc.dest_level.clone(),
                    ..cur_choice
                };
                self.pending_level_change = Some(lc);
                self.enter_loading(next_choice, None, true, ctx);
            } else {
                log_warn!(
                    "Noolith: level changer target '{}' does not exist in {}",
                    lc.dest_level,
                    cur_choice.game_dir.display()
                );
            }
        }

        // 4. Step X-Ray's scripted `1024x768` UI (`HUD`, `Inventory`, `PDA`, `Talk`, `MAIN_MNU`)
        //    and execute any pending `NewGame` / `SaveGame` / `LoadGame` / `QuitToLauncher` commands.
        self.game_ui.step_and_draw(
            frame_dt,
            f64::from(self.elapsed),
            self.state,
            self.game_menu.open,
            self.console.open,
            unattended,
            &events,
            viewport,
            &self.shell,
            self.game_session.as_ref().map(|gs| &gs.player),
            self.scripts.as_ref(),
            self.active_level.as_ref().map(|l| &l.player),
            self.active_level.as_ref().map(|l| &l.people),
            &mut self.sound_sys,
            ctx,
        );

        let ui_transition = self.game_ui.run_pending_commands(
            self.state,
            self.active_choice.as_ref(),
            &self.shell,
            self.start_weapon,
            &mut self.game_session,
            &mut self.scripts,
            self.active_level.as_ref().map(|l| &l.player),
            self.active_level
                .as_ref()
                .and_then(|l| l.environment.as_ref()),
            &mut self.sound_sys,
            ctx,
        );
        if let Some(tr) = ui_transition {
            match tr {
                GameUiTransition::LoadLevel {
                    choice: next_lvl,
                    loaded_save,
                } => self.enter_loading(next_lvl, loaded_save, false, ctx),
                GameUiTransition::ReturnToLauncher => self.return_to_menu(ctx),
            }
        }

        // 5. Build Noolith launcher / loading / settings / console UI tree.
        self.ui_driver.begin_frame(&mut ctx.ui_tree);
        if self.console.open {
            self.console
                .build_console_ui(&mut ctx.ui_tree, &mut ctx.sprite_batcher, viewport);
        } else {
            match self.state {
                AppState::Menu => {
                    if !self.game_ui.state.menu_active {
                        menu::build_launcher_ui(
                            &mut ctx.ui_tree,
                            &mut self.ui_driver,
                            &mut ctx.sprite_batcher,
                            &mut self.menu,
                            &self.shell,
                            &mut self.installed,
                            viewport,
                        );
                    }
                }
                AppState::Loading => {
                    if let Some(ref ch) = self.active_choice {
                        self.loading.build_loading_ui(
                            &mut ctx.ui_tree,
                            &mut ctx.sprite_batcher,
                            ch,
                            &self.shell,
                            viewport,
                        );
                    }
                }
                AppState::Playing => {
                    if self.game_menu.open || !self.game_ui.state.menu_active {
                        let fallback_label;
                        let label: &str = if let Some(ref lvl) = self.active_level {
                            &lvl.overlay_label
                        } else if let Some(ref ch) = self.active_choice {
                            fallback_label = format!("{} / {}", ch.game, ch.level);
                            &fallback_label
                        } else {
                            "Level"
                        };
                        game_menu::build_in_level_overlay(
                            &mut ctx.ui_tree,
                            &mut self.ui_driver,
                            &mut ctx.sprite_batcher,
                            &self.game_menu,
                            label,
                            &self.shell,
                            viewport,
                        );
                    }
                    self.loading
                        .tick_fade(frame_dt, &mut ctx.sprite_batcher, viewport);
                }
            }
            // Show `ShownTexture` preview even when the console is closed.
            self.console
                .build_console_ui(&mut ctx.ui_tree, &mut ctx.sprite_batcher, viewport);

            if self.state != AppState::Loading && !self.game_ui.state.menu_active {
                for (line, _kind) in self.shell.visible_screen_lines() {
                    add_label(&mut ctx.ui_tree, UiNodeId(0), line, 18.0);
                }
            }
        }

        if !self.console.open && !self.game_ui.state.captures_input && !unattended {
            let ui_actions =
                self.ui_driver
                    .process_input(&mut ctx.ui_tree, cursor, lmb, &events, viewport);
            self.apply_ui_actions(ui_actions, viewport, ctx);
        } else {
            ctx.ui_tree
                .compute_layout(viewport.0 as f32, viewport.1 as f32);
        }

        // 6. Unattended screenshots, `noolith.Test` sequence, and `--benchmark`.
        self.shots.step(frame_dt, ctx);
        if let Some(ref mut tr) = self.test_run
            && let Some(failed) = tr.step(self.state, self.elapsed, ctx)
            && failed
        {
            EXIT_FAILED.store(true, Ordering::SeqCst);
        }
        if let Some(mut seq) = self.test_seq.take() {
            let (transition, done) = seq.step(
                self.state,
                self.elapsed,
                &self.shell,
                &mut self.console,
                &mut self.shots,
                ctx,
            );
            match transition {
                Some(Some(next_choice)) => self.enter_loading(next_choice, None, false, ctx),
                Some(None) => self.return_to_menu(ctx),
                None => {}
            }
            if !done {
                self.test_seq = Some(seq);
            }
        }

        let sys_took = sys_start.elapsed().as_secs_f32();
        if let Some(bench) = self.benchmark {
            self.bench_state
                .step(bench, self.state, self.elapsed, raw_frame_dt, sys_took, ctx);
        }
    }
}

fn main() -> ExitCode {
    let parsed = match options(std::env::args().skip(1)) {
        Ok(Some(opts)) => opts,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("{message}\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };

    EXIT_FAILED.store(false, Ordering::SeqCst);
    let unattended = parsed.screenshot.is_some() || parsed.test.is_some();
    let start_fullscreen = if unattended || parsed.windowed {
        false
    } else {
        let mut init_settings = settings::Settings::new();
        if let Some(path) = settings::default_path()
            && let Ok(text) = std::fs::read_to_string(path)
        {
            init_settings.load_text(&text);
        }
        init_settings.is_on("noolith.Fullscreen")
    };
    let engine = Engine {
        window: WindowConfig {
            title: "Noolith".to_owned(),
            width: 1920,
            height: 1080,
            borderless_fullscreen: start_fullscreen,
            dpi_scale_percent: 100,
            hdr_scrgb: false,
        },
        ..Engine::default()
    };

    BOOTSTRAP_OPTIONS.with(|slot| *slot.borrow_mut() = Some(parsed));
    // Always run with a live swapchain (`visible = true`) so 1920x1080+ `--screenshot`
    // and `--test` runs use zero-copy hardware presentation and capture full native
    // swapchain resolution instead of Monorok's `<= 1600x900` / `320x180` offscreen CI cap.
    match engine.run_windowed::<NoolithRunner>(true, None) {
        Ok(_) if !EXIT_FAILED.load(Ordering::SeqCst) => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(err) => {
            log_warn!("Noolith: {err}");
            ExitCode::FAILURE
        }
    }
}

std::thread_local! {
    static BOOTSTRAP_OPTIONS: std::cell::RefCell<Option<Options>> = const { std::cell::RefCell::new(None) };
}

struct NoolithRunner(NoolithApp);

impl MonorokGame for NoolithRunner {
    fn setup(ctx: &mut EngineContext) -> Self {
        if let Some(opts) = BOOTSTRAP_OPTIONS.with(|slot| slot.borrow_mut().take()) {
            ctx.world.insert_resource(opts);
        }
        Self(NoolithApp::setup(ctx))
    }

    fn fixed_update(&mut self, ctx: &mut EngineContext, fixed_dt: f32) {
        self.0.fixed_update(ctx, fixed_dt);
    }

    fn update(&mut self, ctx: &mut EngineContext, frame_dt: f32) {
        self.0.update(ctx, frame_dt);
    }

    fn late_update(&mut self, ctx: &mut EngineContext, frame_dt: f32) {
        self.0.late_update(ctx, frame_dt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn the_command_line() {
        assert_eq!(options(args("")), Ok(Some(Options::default())));
        assert_eq!(
            options(args(
                "--windowed --raster --data D:/Noolith/ConvertedData cop_original zaton"
            )),
            Ok(Some(Options {
                data_root: Some(PathBuf::from("D:/Noolith/ConvertedData")),
                level: Some(("cop_original".to_owned(), "zaton".to_owned())),
                windowed: true,
                raster: true,
                ..Options::default()
            }))
        );
        assert_eq!(options(args("--help")), Ok(None));
        assert!(options(args("cop_original")).is_err());
        assert!(options(args("a b c")).is_err());
        assert!(options(args("a b --fast")).is_err());
        assert!(options(args("--data")).is_err());
        let shot = options(args(
            "--screenshot a.png --screenshot-after 5 test_game test",
        ))
        .unwrap()
        .unwrap();
        assert_eq!(shot.screenshot, Some(PathBuf::from("a.png")));
        assert_eq!(shot.screenshot_after, Some(5.0));
        assert!(options(args("--screenshot-after soon")).is_err());
        let placed = options(args("--camera 1,2,-3,90,10.5 test_game test"))
            .unwrap()
            .unwrap();
        assert_eq!(placed.camera, Some([1.0, 2.0, -3.0, 90.0, 10.5]));
        assert!(options(args("--camera 1,2,3")).is_err());
        assert!(options(args("--camera 1,2,3,a,b")).is_err());
        let timed = options(args("--benchmark 20 test_game test"))
            .unwrap()
            .unwrap();
        assert_eq!(timed.benchmark, Some(20.0));
        assert!(options(args("--benchmark 20")).is_err());
        assert!(options(args("--benchmark 0 test_game test")).is_err());
        let cmds = options(args("--cmd noolith.Fly --test cop_original test_game test"))
            .unwrap()
            .unwrap();
        assert_eq!(cmds.commands, ["noolith.Fly"]);
        assert_eq!(cmds.test.as_deref(), Some("cop_original"));
    }

    #[test]
    fn a_game_by_name_or_by_folder() {
        let root = Path::new("/data");
        let named = choice("cop_original", "zaton", root);
        assert_eq!(named.game_dir, PathBuf::from("/data/cop_original"));
        let folder = choice("D:/Noolith/ConvertedData/soc_original", "l01_escape", root);
        assert_eq!(folder.game, "soc_original");
        assert_eq!(
            folder.game_dir,
            PathBuf::from("D:/Noolith/ConvertedData/soc_original")
        );
    }

    #[test]
    fn headless_monorok_launcher_and_ui_run_cleanly() {
        let summary = Engine::default().run_headless::<NoolithRunner>(4);
        assert_eq!(summary.frames_rendered, 4);
        assert!(summary.extracted_instances >= 1);
    }
}
