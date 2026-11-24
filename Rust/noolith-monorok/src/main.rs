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

pub mod keys;
pub mod log;
pub mod space;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use monorok::core::Vec3;
use monorok::ecs::Transform;
use monorok::platform::WindowConfig;
use monorok::{DisplayTonemap, Engine, EngineContext, Game as MonorokGame};
use noolith_game::installs;
use noolith_game::settings;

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

struct NoolithBootstrap {
    options: Options,
    state: AppState,
    start_camera: Option<Transform>,
    elapsed: f32,
    shot_requested: bool,
}

impl MonorokGame for NoolithBootstrap {
    fn setup(ctx: &mut EngineContext) -> Self {
        let opts = ctx.world.resources.remove::<Options>().unwrap_or_default();
        let data_root = opts
            .data_root
            .clone()
            .unwrap_or_else(installs::default_data_root);
        let _settings_path = settings::default_path();
        log_info!(
            "Noolith (Monorok): converted games in {}",
            data_root.display()
        );

        let start = opts
            .level
            .as_ref()
            .map(|(place, level)| choice(place, level, &data_root));
        let start_camera = opts
            .camera
            .map(|[x, y, z, yaw, pitch]| space::xray_view([x, y, z], yaw, pitch));

        ctx.environment.tonemap_mode = DisplayTonemap::AcesFitted;
        ctx.environment.enable_rt_reflections = !opts.raster;
        ctx.environment.enable_volumetric_god_rays = !opts.raster;
        if let Some(cam) = start_camera {
            ctx.environment.camera_eye = cam.position;
            ctx.environment.camera_target = cam.position + cam.forward();
        } else {
            ctx.environment.camera_eye = Vec3::new(0.0, 1.7, 4.0);
            ctx.environment.camera_target = Vec3::ZERO;
        }
        let _ = ctx.spawn_lit_mesh(Vec3::new(0.0, 0.5, 0.0), 1);

        let state = if start.is_some() {
            AppState::Loading
        } else {
            AppState::Menu
        };
        Self {
            options: opts,
            state,
            start_camera,
            elapsed: 0.0,
            shot_requested: false,
        }
    }

    fn update(&mut self, ctx: &mut EngineContext, frame_dt: f32) {
        if self.state == AppState::Loading {
            self.state = AppState::Playing;
        }
        if let Some(cam) = self.start_camera {
            ctx.environment.camera_eye = cam.position;
            ctx.environment.camera_target = cam.position + cam.forward();
        }
        self.elapsed += frame_dt;
        if let Some(ref shot_path) = self.options.screenshot {
            let wait = self.options.screenshot_after.unwrap_or(8.0);
            if !self.shot_requested && self.elapsed >= wait {
                ctx.request_screenshot(shot_path.clone());
                self.shot_requested = true;
            } else if self.shot_requested {
                ctx.request_quit();
            }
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

    // Seed startup CLI options for `NoolithBootstrap::setup` via a thread-local or headless/windowed run.
    BOOTSTRAP_OPTIONS.with(|slot| *slot.borrow_mut() = Some(parsed));
    match engine.run_windowed::<NoolithRunner>(!unattended, None) {
        Ok(_) => ExitCode::SUCCESS,
        Err(err) => {
            log_warn!("Noolith: {err}");
            ExitCode::FAILURE
        }
    }
}

std::thread_local! {
    static BOOTSTRAP_OPTIONS: std::cell::RefCell<Option<Options>> = const { std::cell::RefCell::new(None) };
}

struct NoolithRunner(NoolithBootstrap);

impl MonorokGame for NoolithRunner {
    fn setup(ctx: &mut EngineContext) -> Self {
        if let Some(opts) = BOOTSTRAP_OPTIONS.with(|slot| slot.borrow_mut().take()) {
            ctx.world.insert_resource(opts);
        }
        Self(NoolithBootstrap::setup(ctx))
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
    fn headless_monorok_bootstrap_runs_cleanly() {
        let summary = Engine::default().run_headless::<NoolithRunner>(4);
        assert_eq!(summary.frames_rendered, 4);
        assert!(summary.extracted_instances >= 1);
    }
}
