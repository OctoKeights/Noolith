//! Noolith: the game, drawn by Bevy and lit by Solari's path tracing. Unreal
//! drew it until 19 November 2026; what it did is being ported here stage by
//! stage (docs/BEVY_FRONT_END.md).
//!
//! It opens on Noolith's own menu: Play, Install games, Settings and Quit. A
//! level picked there, or given on the command line, loads behind the loading
//! screen (its game converted again first if its data needs it), then shows
//! with the player in it, walking or flying (player.rs).
//!
//! ```text
//! noolith-bevy [--raster] [--data <folder>] [<game> <level>]
//! noolith-bevy [--raster] <converted game folder> <level>
//! noolith-bevy ... --screenshot <file.png> [--screenshot-after <seconds>]
//! noolith-bevy ... --camera <x,y,z,yaw,pitch>
//! noolith-bevy ... --torch
//! noolith-bevy ... --weapon <slot> [--fire] [--aim]
//! noolith-bevy ... --character <model>[,<motion>]
//! noolith-bevy ... --cmd "<console command>"
//! noolith-bevy ... --test "<game|all> [level|all] [shot[=s]] [cmd=[s:]<c>] [endplay[=s]] [quit]"
//! ```
//!
//! such as `noolith-bevy cop_original zaton`. `--data` names the folder of
//! the converted games (by default the nearest `ConvertedData` folder above
//! the program or the current folder). `--raster` draws with Bevy's ordinary
//! lighting for this run, whatever the Path tracing setting says (a GPU
//! without ray tracing always does). `--screenshot` saves one of the
//! level (or of the menu, without a level) and quits: see `test_run.rs`.
//! `--camera` starts the camera at a place in the game's own space (metres,
//! y up), turned to the right and up by degrees.

#![forbid(unsafe_code)]

mod anomalies;
mod benchmark;
mod bullets;
mod console;
mod environment;
mod exposure;
mod fog;
mod game;
mod game_menu;
mod game_ui;
mod gpu_textures;
mod grass;
mod hands;
mod items;
mod keys;
mod lamps;
mod level;
mod loading;
mod materials;
mod menu;
mod models;
mod particles;
mod people;
mod physics;
mod picture;
mod player;
mod scene;
mod script_effects;
mod scripts;
mod shell;
mod sky;
mod sound;
mod space;
mod test_run;
mod textures;
mod torch;
mod ui;

use std::path::{Path, PathBuf};

use avian3d::prelude::PhysicsPlugins;
use bevy::prelude::*;
use bevy::solari::prelude::SolariPlugins;
use bevy::window::PresentMode;
use noolith_game::installs;
use noolith_game::settings;

#[cfg(feature = "dlss")]
use bevy::anti_alias::dlss::DlssProjectId;

use anomalies::AnomaliesPlugin;
use benchmark::{Benchmark, BenchmarkPlugin};
use bullets::BulletsPlugin;
use console::{ConsolePlugin, ConsoleState};
use environment::EnvironmentPlugin;
use exposure::ExposurePlugin;
use fog::FogPlugin;
use game::{GamePlugin, StartWeapon};
use game_menu::GameMenuPlugin;
use game_ui::GameUiPlugin;
use gpu_textures::GpuTexturesPlugin;
use grass::GrassPlugin;
use hands::HandsPlugin;
use items::ItemsPlugin;
use lamps::LampsPlugin;
use level::{LevelPlugin, PathTracing, Rendering, StartCamera};
use loading::{LevelChoice, LoadingPlugin, StartCharacter};
use materials::MaterialsPlugin;
use menu::MenuPlugin;
use models::ModelsPlugin;
use particles::ParticlesPlugin;
use people::PeoplePlugin;
use physics::PhysicObjectsPlugin;
use player::PlayerPlugin;
use scripts::ScriptsPlugin;
use shell::{Shell, ShellPlugin};
use sky::SkyPlugin;
use sound::SoundPlugin;
use test_run::{TestRun, TestRunPlugin};
use torch::{StartTorch, TorchPlugin};
use ui::UiStylePlugin;

const USAGE: &str = "usage: noolith-bevy [--raster] [--data <folder>] [<game> <level>]
       noolith-bevy [--raster] <converted game folder> <level>
  such as: noolith-bevy cop_original zaton
  --data <folder>               the folder of the converted games (ConvertedData)
  --raster                      draw with Bevy's ordinary lighting this time, not path tracing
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
  --benchmark <seconds>         time the level's frames for so long, without waiting for the
                                screen, log how fast they were and what the GPU spent on
                                each pass, then quit";

/// Where the game is: Noolith's menu, a level loading, or a level.
#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    Menu,
    Loading,
    Playing,
}

/// What the command line asks for.
#[derive(Debug, Default, PartialEq)]
struct Options {
    data_root: Option<PathBuf>,
    /// A game's name or a converted game's folder, and a level of it.
    level: Option<(String, String)>,
    raster: bool,
    /// Where the camera starts: x, y, z, yaw and pitch.
    camera: Option<[f32; 5]>,
    screenshot: Option<PathBuf>,
    screenshot_after: Option<f32>,
    /// The torch starts switched on.
    torch: bool,
    /// The weapon slot to start with in hand.
    weapon: Option<i32>,
    /// Its trigger is held from the start.
    fire: bool,
    /// It is aimed from the start.
    aim: bool,
    /// A model to put in front of the player start, and the motion it plays.
    character: Option<(String, String)>,
    /// Console commands queued from `--cmd` (in order).
    commands: Vec<String>,
    /// Unattended `noolith.Test` specification from `--test`.
    test: Option<String>,
    /// The seconds to time the level's frames for.
    benchmark: Option<f32>,
}

/// The command line's options, or what is wrong with them. `Ok(None)` when it
/// asks for help.
fn options(args: impl IntoIterator<Item = String>) -> Result<Option<Options>, String> {
    let mut options = Options::default();
    let mut places = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--raster" => options.raster = true,
            "--torch" => options.torch = true,
            "--fire" => options.fire = true,
            "--aim" => options.aim = true,
            "--weapon" => {
                let slot = args.next().ok_or("--weapon needs a slot")?;
                let slot = slot
                    .parse::<i32>()
                    .ok()
                    .filter(|slot| (1..=6).contains(slot))
                    .ok_or_else(|| format!("--weapon: {slot} isn't a slot from 1 to 6"))?;
                options.weapon = Some(slot);
            }
            "--character" => {
                let asked = args.next().ok_or("--character needs a model")?;
                let (model, motion) = asked.split_once(',').unwrap_or((&asked, ""));
                options.character = Some((model.to_owned(), motion.to_owned()));
            }
            "--data" => {
                let folder = args.next().ok_or("--data needs a folder")?;
                options.data_root = Some(PathBuf::from(folder));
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
                options.camera = Some(camera);
            }
            "--screenshot" => {
                let file = args.next().ok_or("--screenshot needs a file")?;
                options.screenshot = Some(PathBuf::from(file));
            }
            "--screenshot-after" => {
                let seconds = args.next().ok_or("--screenshot-after needs seconds")?;
                let seconds = seconds
                    .parse::<f32>()
                    .ok()
                    .filter(|seconds| *seconds >= 0.0)
                    .ok_or_else(|| format!("--screenshot-after: {seconds} isn't seconds"))?;
                options.screenshot_after = Some(seconds);
            }
            "--benchmark" => {
                let seconds = args.next().ok_or("--benchmark needs seconds")?;
                let seconds = seconds
                    .parse::<f32>()
                    .ok()
                    .filter(|seconds| *seconds > 0.0)
                    .ok_or_else(|| format!("--benchmark: {seconds} isn't seconds"))?;
                options.benchmark = Some(seconds);
            }
            "--cmd" => {
                let cmd = args.next().ok_or("--cmd needs a console command")?;
                options.commands.push(cmd);
            }
            "--test" => {
                let spec = args
                    .next()
                    .ok_or("--test needs arguments (e.g. \"cop_original zaton shot quit\")")?;
                options.test = Some(spec);
            }
            "--help" | "-h" => return Ok(None),
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            _ => places.push(arg),
        }
    }
    let mut places = places.into_iter();
    match (places.next(), places.next(), places.next()) {
        (None, _, _) => {}
        (Some(place), Some(level), None) => options.level = Some((place, level)),
        (_, _, Some(extra)) => return Err(format!("unexpected {extra}")),
        (Some(_), None, _) => return Err("a game and a level, please".to_owned()),
    }
    if options.benchmark.is_some() && options.level.is_none() {
        return Err("--benchmark needs a game and a level".to_owned());
    }
    Ok(Some(options))
}

/// The level to load for a game's name (a folder of the data root) or a
/// converted game's folder.
fn choice(place: &str, level: &str, data_root: &Path) -> LevelChoice {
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

// Identifies Noolith to NVIDIA's driver, as DLSS asks of every program.
#[cfg(feature = "dlss")]
const DLSS_PROJECT_ID: bevy::asset::uuid::Uuid =
    bevy::asset::uuid::Uuid::from_u128(0x57af_c95b_c1ae_4183_a6a0_627f_8c03_0b62);

fn main() -> AppExit {
    let options = match options(std::env::args().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => {
            println!("{USAGE}");
            return AppExit::Success;
        }
        Err(message) => {
            eprintln!("{message}\n{USAGE}");
            return AppExit::error();
        }
    };
    let data_root = options
        .data_root
        .clone()
        .unwrap_or_else(installs::default_data_root);
    let start = options
        .level
        .as_ref()
        .map(|(place, level)| choice(place, level, &data_root));

    let mut app = App::new();
    // DLSS has to know the program before the renderer starts.
    #[cfg(feature = "dlss")]
    app.insert_resource(DlssProjectId(DLSS_PROJECT_ID));
    app.add_plugins((DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Noolith".to_owned(),
            // A benchmark's frames don't wait for the screen.
            present_mode: if options.benchmark.is_some() {
                PresentMode::AutoNoVsync
            } else {
                PresentMode::default()
            },
            ..default()
        }),
        ..default()
    }),));
    // The physics: the level's collision so far.
    app.add_plugins(PhysicsPlugins::default());
    // Solari is there unless `--raster` asked not to use it, so that path
    // tracing can be turned on and off in a level without building BLASes
    // during `--raster` runs. It leaves itself out on a GPU that can't trace
    // rays.
    if !options.raster {
        app.add_plugins(SolariPlugins);
    }
    info!("Noolith: converted games in {}", data_root.display());
    app.insert_resource(Shell::new(settings::default_path(), data_root))
        .insert_resource(Rendering {
            raster: options.raster,
        })
        .insert_resource(PathTracing {
            supported: true,
            forced_off: options.raster,
        })
        .insert_resource(StartCamera(
            options
                .camera
                .map(|[x, y, z, yaw, pitch]| space::xray_view([x, y, z], yaw, pitch)),
        ))
        .add_plugins((
            GameMenuPlugin,
            UiStylePlugin,
            ShellPlugin,
            MenuPlugin,
            LoadingPlugin,
            LevelPlugin,
            PlayerPlugin,
            MaterialsPlugin,
            LampsPlugin,
            GrassPlugin,
            EnvironmentPlugin,
            SkyPlugin,
            FogPlugin,
            ExposurePlugin,
            TestRunPlugin,
        ))
        .add_plugins((
            GpuTexturesPlugin,
            ConsolePlugin,
            TorchPlugin,
            SoundPlugin,
            ModelsPlugin,
            PhysicObjectsPlugin,
            picture::PicturePlugin,
        ))
        .insert_resource(StartTorch(options.torch))
        .add_plugins((
            GamePlugin,
            GameUiPlugin,
            HandsPlugin,
            BulletsPlugin,
            ItemsPlugin,
            ScriptsPlugin,
            PeoplePlugin,
            ParticlesPlugin,
            script_effects::ScriptEffectsPlugin,
            AnomaliesPlugin,
        ))
        .insert_resource(StartWeapon {
            slot: options.weapon,
            fire: options.fire,
            aim: options.aim,
        })
        .insert_resource(StartCharacter(options.character.clone()));
    if let Some(screenshot) = options.screenshot.clone() {
        app.insert_resource(TestRun {
            screenshot,
            after: options.screenshot_after.unwrap_or(test_run::DEFAULT_WAIT),
            of: if start.is_some() {
                AppState::Playing
            } else {
                AppState::Menu
            },
        });
    }
    if let Some(seconds) = options.benchmark {
        app.insert_resource(Benchmark { seconds })
            .add_plugins(BenchmarkPlugin);
    }
    if !options.commands.is_empty() || options.test.is_some() {
        let mut console_state = app.world_mut().get_resource_or_init::<ConsoleState>();
        if let Some(ref spec) = options.test {
            console_state.queue(format!("noolith.Test {spec}"));
        }
        for cmd in &options.commands {
            if start.is_some() {
                console_state.queue_on_play(cmd.clone());
            } else {
                console_state.queue(cmd.clone());
            }
        }
    }
    match start {
        Some(choice) => {
            app.insert_resource(choice).insert_state(AppState::Loading);
        }
        None => {
            app.init_state::<AppState>();
        }
    }
    app.run()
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
}
