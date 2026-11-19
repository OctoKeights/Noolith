//! Loading a level: its game converted again first when its data needs it,
//! the level read on a thread of its own, and the loading screen over it all,
//! fading out over the level once it is there. The port of the checks
//! `noolith.LoadLevel` made (NoolithAssetSubsystem.cpp), of the loading screen
//! (NoolithLoadingScreen.cpp) and of the level chosen at the start
//! (NoolithTestBootstrap.cpp), on the `unreal-last` branch.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::prelude::*;
use noolith_data::conversion::DataState;
use noolith_game::games::{game_title, level_title};
use noolith_game::grass::GrassSettings;
use noolith_game::installs::{self, BeforeLoading, ConvertRequest};
use noolith_game::lamps::{self, LampSettings};
use noolith_game::materials::ShininessSettings;
use noolith_game::progress::LogLevel;

use crate::level::{Level, LevelView, Rendering};
use crate::scene::{self, LevelScene, LoadOptions};
use crate::shell::{Shell, run_conversion};
use crate::{AppState, ui};

/// How long the loading screen takes to fade out over the level.
const FADE_SECONDS: f32 = 0.6;

/// The level to load: a game folder of the data root, or one given by its
/// path, and a level in it.
#[derive(Resource, Clone, Debug)]
pub struct LevelChoice {
    /// "cop_original".
    pub game: String,
    pub game_dir: PathBuf,
    /// "zaton".
    pub level: String,
}

/// What the loading thread gives back: the level or why not, and whether it
/// converted the game first.
type Outcome = (Result<LevelScene, String>, bool);

#[derive(Resource)]
struct LoadJob(Arc<Mutex<Option<Outcome>>>);

#[derive(Component)]
struct LoadingScreen {
    opacity: f32,
}

/// Which of the screen's texts a text is.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum LoadingText {
    Title,
    Subtitle,
    Stage,
    TimeLeft,
}

#[derive(Component)]
struct LoadingBar;

pub struct LoadingPlugin;

impl Plugin for LoadingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Loading), start_loading)
            .add_systems(
                Update,
                (update_loading_screen, finish_loading).run_if(in_state(AppState::Loading)),
            )
            .add_systems(
                Update,
                fade_loading_screen.run_if(in_state(AppState::Playing)),
            )
            .add_systems(OnEnter(AppState::Menu), remove_loading_screen);
    }
}

fn start_loading(mut commands: Commands, shell: Res<Shell>, choice: Res<LevelChoice>) {
    commands.spawn((Camera2d, DespawnOnExit(AppState::Loading)));
    spawn_loading_screen(&mut commands);

    let choice = choice.clone();
    let tried = shell.converted_before_loading.contains(&choice.game);
    let (folders, data_root, progress, converting) = shell.conversion_parts();
    let options = LoadOptions {
        shininess: ShininessSettings {
            shininess: shell.settings.get("noolith.Shininess"),
            ..ShininessSettings::default()
        },
        terrain_detail_scale: shell.settings.get("noolith.TerrainDetailScale"),
        lamps: shell
            .settings
            .is_on("noolith.LevelLights")
            .then(|| LampSettings {
                intensity: shell.settings.get("noolith.LampIntensity"),
                shadows: shell.settings.is_on("noolith.LampShadows"),
                fade: lamps::DEFAULT_FADE,
            }),
        grass: shell
            .settings
            .is_on("noolith.Grass")
            .then(|| GrassSettings {
                distance: shell.settings.get("noolith.GrassDistance"),
                density: shell.settings.get("noolith.GrassDensity"),
                ..GrassSettings::default()
            }),
    };
    let result = Arc::new(Mutex::new(None));
    let out = Arc::clone(&result);
    std::thread::spawn(move || {
        // Converted data missing, made by an older converter or from the
        // install before a patch or a mod changed it: the game is converted
        // again first (once a game and session).
        let mut converted = false;
        if !tried {
            loop {
                // Another conversion first, if one is running (the menu's).
                while converting.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(500));
                }
                let (steps, source_changed) = match installs::before_loading(&choice.game_dir) {
                    BeforeLoading::Nothing => break,
                    BeforeLoading::Convert {
                        steps,
                        source_changed,
                    } => (steps, source_changed),
                    BeforeLoading::Refresh { steps } => (steps, false),
                };
                if converting.swap(true, Ordering::SeqCst) {
                    continue;
                }
                if source_changed {
                    progress.log(
                        LogLevel::Info,
                        &format!(
                            "Noolith: {}'s game files changed since it was converted (a patch \
                             or a mod); converting it again.",
                            choice.game
                        ),
                    );
                }
                let request = ConvertRequest::steps(steps);
                run_conversion(&choice.game, &request, &folders, &data_root, &progress);
                converting.store(false, Ordering::SeqCst);
                converted = true;
                if installs::data_status(&choice.game_dir, true).state == DataState::Outdated {
                    progress.log(
                        LogLevel::Info,
                        &format!(
                            "Noolith: {} couldn't be converted again; loading the data an older \
                             version converted.",
                            choice.game
                        ),
                    );
                }
                break;
            }
        }
        let task = progress.begin(&format!("Loading {}", choice.level));
        let update = |stage: &str, done: usize, total: usize| {
            progress.update(task, stage, done as i64, total as i64);
        };
        let level = scene::load(&choice.game_dir, &choice.level, options, &update);
        match &level {
            Ok(scene) => progress.end(
                task,
                &format!(
                    "{}: {} pieces of {} meshes, {} textures",
                    scene.name,
                    scene.pieces.len(),
                    scene.meshes.len(),
                    scene.images.len()
                ),
                true,
            ),
            Err(error) => progress.end(task, &error.to_string(), false),
        }
        if let Ok(mut out) = out.lock() {
            *out = Some((level.map_err(|error| error.to_string()), converted));
        }
    });
    commands.insert_resource(LoadJob(result));
}

/// The screen: a dark field, the level's name, and at the bottom the stage, a
/// bar and the time left.
fn spawn_loading_screen(commands: &mut Commands) {
    commands
        .spawn((
            LoadingScreen { opacity: 1.0 },
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(ui::LOADING_BACKGROUND),
            GlobalZIndex(500),
        ))
        .with_children(|screen| {
            screen
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(10),
                    ..default()
                })
                .with_children(|middle| {
                    middle.spawn((LoadingText::Title, ui::label("Loading", 40.0, ui::ACCENT)));
                    middle.spawn((LoadingText::Subtitle, ui::label("", 16.0, ui::LOADING_DIM)));
                });
            screen
                .spawn(Node {
                    position_type: PositionType::Absolute,
                    left: px(140),
                    right: px(140),
                    bottom: px(80),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(8),
                    ..default()
                })
                .with_children(|bottom| {
                    bottom.spawn(Node::default()).with_children(|row| {
                        row.spawn((
                            LoadingText::Stage,
                            ui::label("Preparing", 14.0, Color::WHITE),
                            Node {
                                flex_grow: 1.0,
                                ..default()
                            },
                        ));
                        row.spawn((LoadingText::TimeLeft, ui::label("", 14.0, ui::LOADING_DIM)));
                    });
                    bottom
                        .spawn((
                            Node {
                                height: px(10),
                                ..default()
                            },
                            BackgroundColor(Color::linear_rgb(0.05, 0.05, 0.05)),
                        ))
                        .with_children(|bar| {
                            bar.spawn((
                                LoadingBar,
                                Node {
                                    width: percent(0),
                                    height: percent(100),
                                    ..default()
                                },
                                BackgroundColor(ui::ACCENT),
                            ));
                        });
                });
        });
}

fn set_text(text: &mut Text, value: &str) {
    if text.0 != value {
        text.0 = value.to_owned();
    }
}

fn update_loading_screen(
    shell: Res<Shell>,
    choice: Res<LevelChoice>,
    mut texts: Query<(&mut Text, &LoadingText)>,
    mut bar: Query<&mut Node, With<LoadingBar>>,
) {
    let title = level_title(&choice.level);
    let subtitle = game_title(&choice.game);
    // The stage and bar: the task running now (converting the game, then
    // loading the level).
    let tasks = shell.progress.running();
    let (stage, fraction, left) = match tasks.last() {
        Some(task) => {
            let mut stage = task.name.clone();
            if !task.stage.is_empty() {
                stage.push_str(&format!(" - {} {}/{}", task.stage, task.done, task.total));
            }
            (stage, task.fraction, task.time_left.clone())
        }
        None if shell.is_converting() => ("Converting the game".to_owned(), 0.0, String::new()),
        None => ("Preparing".to_owned(), 0.0, String::new()),
    };
    for (mut text, which) in &mut texts {
        let value = match which {
            LoadingText::Title if title.is_empty() => "Loading",
            LoadingText::Title => &title,
            LoadingText::Subtitle => &subtitle,
            LoadingText::Stage => &stage,
            LoadingText::TimeLeft => &left,
        };
        set_text(&mut text, value);
    }
    for mut node in &mut bar {
        node.width = percent(fraction * 100.0);
    }
}

fn finish_loading(
    mut commands: Commands,
    job: Res<LoadJob>,
    choice: Res<LevelChoice>,
    rendering: Res<Rendering>,
    mut shell: ResMut<Shell>,
    mut next: ResMut<NextState<AppState>>,
) {
    let Some((level, converted)) = job.0.lock().ok().and_then(|mut out| out.take()) else {
        return;
    };
    commands.remove_resource::<LoadJob>();
    if converted {
        shell.converted_before_loading.insert(choice.game.clone());
    }
    match level {
        Ok(scene) => {
            for problem in &scene.problems {
                warn!("Noolith: {problem}");
            }
            commands.insert_resource(LevelView::of(&scene, rendering.raster));
            commands.insert_resource(Level(Some(scene)));
            next.set(AppState::Playing);
        }
        Err(error) => {
            shell.report(
                &format!("Noolith: can't load {}: {error}", choice.level),
                true,
            );
            next.set(AppState::Menu);
        }
    }
}

/// Fades the screen out over the built level, then takes it away.
fn fade_loading_screen(
    mut commands: Commands,
    time: Res<Time>,
    mut screens: Query<(Entity, &mut LoadingScreen)>,
    children: Query<&Children>,
    mut backgrounds: Query<&mut BackgroundColor>,
    mut texts: Query<&mut TextColor>,
) {
    for (entity, mut screen) in &mut screens {
        screen.opacity -= time.delta_secs() / FADE_SECONDS;
        if screen.opacity <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let alpha = screen.opacity;
        for part in std::iter::once(entity).chain(children.iter_descendants(entity)) {
            if let Ok(mut background) = backgrounds.get_mut(part) {
                background.0.set_alpha(alpha);
            }
            if let Ok(mut text) = texts.get_mut(part) {
                text.0.set_alpha(alpha);
            }
        }
    }
}

/// Back at the menu after a level that didn't load: no screen over it.
fn remove_loading_screen(mut commands: Commands, screens: Query<Entity, With<LoadingScreen>>) {
    for screen in &screens {
        commands.entity(screen).despawn();
    }
}
