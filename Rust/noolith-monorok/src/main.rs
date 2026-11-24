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

pub mod benchmark;
pub mod console;
pub mod game_menu;
pub mod keys;
pub mod loading;
pub mod log;
pub mod menu;
pub mod shell;
pub mod space;
pub mod test_run;
pub mod ui;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use monorok::core::Vec3;
use monorok::ecs::Transform;
use monorok::input::{KeyCode, MouseButton};
use monorok::platform::WindowConfig;
use monorok::ui::UiNodeId;
use monorok::{DisplayTonemap, Engine, EngineContext, Game as MonorokGame};
use noolith_game::installs::{self, ConvertRequest};
use noolith_game::settings::{self, setting};

use benchmark::{Benchmark, BenchmarkState};
use console::{ConsoleEffect, ConsoleState};
use game_menu::GameMenu;
use loading::{LoadedLevelManifest, LoadingState};
use menu::MenuState;
use shell::{Installed, Shell};
use test_run::{DEFAULT_WAIT, PendingShots, TestRun, TestSequence, is_unattended};
use ui::{UiAction, UiDriver, add_label};

const USAGE: &str = "usage: noolith-monorok [--raster] [--data <folder>] [<game> <level>]
       noolith-monorok [--raster] <converted game folder> <level>
  such as: noolith-monorok cop_original zaton
  --data <folder>               the folder of the converted games (ConvertedData)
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
    loaded_manifest: Option<LoadedLevelManifest>,
    camera_view: Option<Transform>,
    elapsed: f32,
    last_escape_down: bool,
}

impl NoolithApp {
    fn enter_loading(&mut self, next_choice: LevelChoice) {
        self.game_menu.open = false;
        self.loaded_manifest = None;
        self.loading.start(&next_choice, &self.shell);
        self.active_choice = Some(next_choice);
        self.state = AppState::Loading;
    }

    fn return_to_menu(&mut self) {
        self.game_menu.open = false;
        self.loading.clear();
        self.loaded_manifest = None;
        self.active_choice = None;
        self.state = AppState::Menu;
    }

    fn apply_ui_actions(&mut self, actions: Vec<(UiAction, f32)>, ctx: &mut EngineContext) {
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
                    self.enter_loading(lvl);
                }
                UiAction::OpenGameMainMenu { game, game_dir } => {
                    self.shell.save_settings();
                    log_info!(
                        "Noolith: opening main menu for {game} ({})",
                        game_dir.display()
                    );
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
                UiAction::ReturnToMenu => self.return_to_menu(),
                UiAction::QuitApp => {
                    self.shell.save_settings();
                    ctx.request_quit();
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
        let camera_view = opts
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

        ctx.environment.tonemap_mode = DisplayTonemap::AcesFitted;
        ctx.environment.enable_rt_reflections = !opts.raster;
        ctx.environment.enable_volumetric_god_rays = !opts.raster;
        if let Some(cam) = camera_view {
            ctx.environment.camera_eye = cam.position;
            ctx.environment.camera_target = cam.position + cam.forward();
        } else {
            ctx.environment.camera_eye = Vec3::new(0.0, 1.7, 4.0);
            ctx.environment.camera_target = Vec3::ZERO;
        }
        let _ = ctx.spawn_lit_mesh(Vec3::new(0.0, 0.5, 0.0), 1);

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
            loaded_manifest: None,
            camera_view,
            elapsed: 0.0,
            last_escape_down: false,
        };
        if let Some(initial_choice) = start {
            app.enter_loading(initial_choice);
        }
        app
    }

    fn update(&mut self, ctx: &mut EngineContext, frame_dt: f32) {
        let sys_start = Instant::now();
        self.elapsed += frame_dt;
        let viewport = ctx.window_size();
        let events = ctx.input_events().to_vec();
        let cursor = ctx.cursor_position_px();
        let lmb = ctx.is_mouse_down(MouseButton::Left);
        let esc_down = ctx.is_key_down(KeyCode::Escape);
        let esc_just_pressed = esc_down && !self.last_escape_down;
        self.last_escape_down = esc_down;

        // 1. Console input and scheduled commands.
        self.console.handle_input(&events);
        if !self.console.open && self.state == AppState::Menu && self.menu.folder_focused {
            match ui::apply_text_box_events(&mut self.menu.folder_input, &events) {
                Some(true) => self.menu.submit_folder(&mut self.shell),
                Some(false) => self.menu.folder_focused = false,
                None => {}
            }
        } else if !self.console.open && self.state == AppState::Playing && esc_just_pressed {
            self.game_menu.open = !self.game_menu.open;
        }

        let effects = self.console.step(
            frame_dt,
            self.state,
            self.active_choice.as_ref(),
            &mut self.shell,
            &mut self.menu,
            &mut self.shots,
            &mut self.test_seq,
            &mut ctx.assets,
        );
        for eff in effects {
            match eff {
                ConsoleEffect::LoadLevel(lvl) => self.enter_loading(lvl),
                ConsoleEffect::ReturnToMenu => self.return_to_menu(),
                ConsoleEffect::QuitApp => {
                    self.shell.save_settings();
                    ctx.request_quit();
                }
                ConsoleEffect::TeleportCamera(pos, angles) => {
                    let (yaw, pitch) = angles.unwrap_or((0.0, 0.0));
                    let tr = space::xray_view(pos, yaw, pitch);
                    self.camera_view = Some(tr);
                }
            }
        }

        // 2. State transitions (`Loading -> Playing | Menu`).
        if self.state == AppState::Loading
            && let Some(cur_choice) = self.active_choice.clone()
            && let Some((next_state, manifest)) =
                self.loading.poll_finish(&cur_choice, &mut self.shell)
        {
            self.state = next_state;
            self.loaded_manifest = manifest;
            if next_state == AppState::Playing {
                self.console.flush_on_play();
            }
        }

        if let Some(cam) = self.camera_view {
            ctx.environment.camera_eye = cam.position;
            ctx.environment.camera_target = cam.position + cam.forward();
        }

        // 3. Cursor lock: locked only in live interactive `Playing` with no UI open.
        let unattended = is_unattended(self.test_run.as_ref(), self.test_seq.as_ref());
        let lock_cursor = self.state == AppState::Playing
            && !self.game_menu.open
            && !self.console.open
            && !unattended;
        ctx.set_cursor_locked(lock_cursor);

        // 4. Build UI tree for the active state and process pointer interactions.
        self.ui_driver.begin_frame(&mut ctx.ui_tree);
        if self.console.open {
            self.console
                .build_console_ui(&mut ctx.ui_tree, &mut ctx.sprite_batcher, viewport);
        } else {
            match self.state {
                AppState::Menu => {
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
                    let label = self.active_choice.as_ref().map_or_else(
                        || "Level".to_owned(),
                        |ch| {
                            if let Some(ref m) = self.loaded_manifest {
                                format!("{} / {} ({} cells)", ch.game, ch.level, m.cell_count)
                            } else {
                                format!("{} / {}", ch.game, ch.level)
                            }
                        },
                    );
                    game_menu::build_in_level_overlay(
                        &mut ctx.ui_tree,
                        &mut self.ui_driver,
                        &mut ctx.sprite_batcher,
                        &self.game_menu,
                        &label,
                        &self.shell,
                        viewport,
                    );
                    self.loading
                        .tick_fade(frame_dt, &mut ctx.sprite_batcher, viewport);
                }
            }
            // Show `ShownTexture` preview even when the console is closed.
            self.console
                .build_console_ui(&mut ctx.ui_tree, &mut ctx.sprite_batcher, viewport);

            if self.state != AppState::Loading {
                for (line, _kind) in self.shell.visible_screen_lines() {
                    add_label(&mut ctx.ui_tree, UiNodeId(0), line, 18.0);
                }
            }
        }

        if !self.console.open && !unattended {
            let ui_actions =
                self.ui_driver
                    .process_input(&mut ctx.ui_tree, cursor, lmb, &events, viewport);
            self.apply_ui_actions(ui_actions, ctx);
        } else {
            ctx.ui_tree
                .compute_layout(viewport.0 as f32, viewport.1 as f32);
        }

        // 5. Unattended screenshots, `noolith.Test` sequence, and `--benchmark`.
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
                Some(Some(next_choice)) => self.enter_loading(next_choice),
                Some(None) => self.return_to_menu(),
                None => {}
            }
            if !done {
                self.test_seq = Some(seq);
            }
        }

        let sys_took = sys_start.elapsed().as_secs_f32();
        if let Some(bench) = self.benchmark {
            self.bench_state
                .step(bench, self.state, self.elapsed, frame_dt, sys_took, ctx);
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
    let engine = Engine {
        window: WindowConfig {
            title: "Noolith".to_owned(),
            width: 1280,
            height: 720,
            borderless_fullscreen: false,
            dpi_scale_percent: 100,
            hdr_scrgb: false,
        },
        ..Engine::default()
    };

    BOOTSTRAP_OPTIONS.with(|slot| *slot.borrow_mut() = Some(parsed));
    match engine.run_windowed::<NoolithRunner>(!unattended, None) {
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
                "--raster --data D:/Noolith/ConvertedData cop_original zaton"
            )),
            Ok(Some(Options {
                data_root: Some(PathBuf::from("D:/Noolith/ConvertedData")),
                level: Some(("cop_original".to_owned(), "zaton".to_owned())),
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
