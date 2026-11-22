//! The game shell's state, shared by the menu, the loading screen and the
//! level: the settings, where converted data lives, converting a game in the
//! background, and the progress of long tasks on screen. What Unreal's
//! NoolithConversion.cpp, NoolithProgress.cpp and NoolithLevelMenu.cpp did
//! besides their plain C++ (now `noolith-game`'s), on the `unreal-last`
//! branch.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use noolith_data::texture_enhance::GpuTextureFn;
use noolith_game::installs::{self, ConvertRequest};
use noolith_game::progress::{LineKind, LoadTimes, LogLevel, Progress};
use noolith_game::settings::Settings;

use crate::AppState;
use crate::ui;

/// How long a report stays on screen (`Report`'s eight seconds).
const NOTICE_SECONDS: u64 = 8;

/// The latest report for the player, until it expires (Unreal's one
/// on-screen line for status messages).
type Notice = Arc<Mutex<Option<(String, bool, Instant)>>>;

/// The shell's state.
#[derive(Resource)]
pub struct Shell {
    pub settings: Settings,
    settings_path: Option<PathBuf>,
    /// The folder of the converted games (`noolith.DataRoot`).
    pub data_root: PathBuf,
    pub progress: Arc<Progress>,
    pub load_times: Arc<LoadTimes>,
    gpu_textures: Option<Arc<GpuTextureFn>>,
    converting: Arc<AtomicBool>,
    notice: Notice,
    /// The games converted again before loading a level this session: once a
    /// game, so a conversion that fails lets the level load from what there is.
    pub converted_before_loading: HashSet<String>,
}

/// Puts a report on screen and in the log (`Report`).
fn report_to(notice: &Notice, progress: &Progress, message: &str, warning: bool) {
    let level = if warning {
        LogLevel::Warning
    } else {
        LogLevel::Info
    };
    progress.log(level, message);
    let expires = Instant::now() + Duration::from_secs(NOTICE_SECONDS);
    if let Ok(mut latest) = notice.lock() {
        *latest = Some((message.to_owned(), warning, expires));
    }
}

/// Clears the converting flag however the conversion's thread ends.
struct ClearOnDrop(Arc<AtomicBool>);

impl Drop for ClearOnDrop {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Converts the installs a target names into the data root (`noolith.Convert`
/// on its background thread). True if everything converted.
pub fn run_conversion(
    target: &str,
    request: &ConvertRequest,
    folders: &[String],
    data_root: &Path,
    gpu_textures: Option<Arc<GpuTextureFn>>,
    progress: &Progress,
) -> bool {
    let found = installs::detect(folders);
    match installs::select(target, &found) {
        Ok(selected) => selected.iter().fold(true, |all, install| {
            let out = data_root.join(install.name());
            installs::convert_one_with_gpu(install, &out, request, gpu_textures.clone(), progress)
                && all
        }),
        Err(message) => {
            progress.log(LogLevel::Warning, &format!("Noolith: {message}"));
            false
        }
    }
}

impl Shell {
    /// The shell with the settings from `settings_path` (the defaults if
    /// there's no file) and converted data in `data_root`.
    pub fn new(settings_path: Option<PathBuf>, data_root: PathBuf) -> Shell {
        let settings = match &settings_path {
            Some(path) => Settings::read(path).unwrap_or_else(|error| {
                warn!("Noolith: can't read {}: {error}", path.display());
                Settings::new()
            }),
            None => Settings::new(),
        };
        let progress = Progress::new(|level, line| match level {
            LogLevel::Info => info!("{line}"),
            LogLevel::Warning => warn!("{line}"),
        });
        let load_times = Arc::new(LoadTimes::new());
        load_times.set_enabled(settings.is_on("noolith.LoadTimes"));
        Shell {
            settings,
            settings_path,
            data_root,
            progress: Arc::new(progress),
            load_times,
            gpu_textures: None,
            converting: Arc::new(AtomicBool::new(false)),
            notice: Arc::new(Mutex::new(None)),
            converted_before_loading: HashSet::new(),
        }
    }

    /// Where `Settings.ini` is stored on disk, if known.
    pub fn settings_path(&self) -> Option<&Path> {
        self.settings_path.as_deref()
    }

    /// Writes the settings (`FNoolithSettings::Save`).
    pub fn save_settings(&self) {
        if let Some(path) = &self.settings_path
            && let Err(error) = self.settings.write(path)
        {
            warn!(
                "Noolith: can't save the settings to {}: {error}",
                path.display()
            );
        }
    }

    /// A report for the player, on screen for a few seconds.
    pub fn report(&self, message: &str, warning: bool) {
        report_to(&self.notice, &self.progress, message, warning);
    }

    /// True while a conversion runs (`NoolithIsConverting`).
    pub fn is_converting(&self) -> bool {
        self.converting.load(Ordering::SeqCst)
    }

    /// The folder of one converted game.
    pub fn game_dir(&self, game: &str) -> PathBuf {
        self.data_root.join(game)
    }

    /// Supplies the GPU texture enhance callback (`gpu_textures.rs`).
    pub fn set_gpu_textures(&mut self, gpu: Arc<GpuTextureFn>) {
        self.gpu_textures = Some(gpu);
    }

    /// Converts a game by name, a game folder or "all", in the background.
    /// False if a conversion is running already.
    pub fn convert(&self, target: &str, request: ConvertRequest) -> bool {
        if self.converting.swap(true, Ordering::SeqCst) {
            self.report("Noolith: a conversion is already running.", true);
            return false;
        }
        let clear = ClearOnDrop(Arc::clone(&self.converting));
        let target = target.to_owned();
        let folders = self.settings.game_folders().to_vec();
        let data_root = self.data_root.clone();
        let gpu_textures = self
            .settings
            .is_on("noolith.GpuTextures")
            .then(|| self.gpu_textures.clone())
            .flatten();
        let progress = Arc::clone(&self.progress);
        let notice = Arc::clone(&self.notice);
        std::thread::spawn(move || {
            let _clear = clear;
            if !run_conversion(
                &target,
                &request,
                &folders,
                &data_root,
                gpu_textures,
                &progress,
            ) {
                report_to(
                    &notice,
                    &progress,
                    &format!("Noolith: converting {target} didn't finish cleanly (see the log)."),
                    true,
                );
            }
        });
        true
    }

    /// What the conversion's thread needs to run one where it is, for the
    /// loading screen's thread.
    #[allow(clippy::type_complexity)]
    pub fn conversion_parts(
        &self,
    ) -> (
        Vec<String>,
        PathBuf,
        Option<Arc<GpuTextureFn>>,
        Arc<Progress>,
        Arc<AtomicBool>,
    ) {
        (
            self.settings.game_folders().to_vec(),
            self.data_root.clone(),
            self.settings
                .is_on("noolith.GpuTextures")
                .then(|| self.gpu_textures.clone())
                .flatten(),
            Arc::clone(&self.progress),
            Arc::clone(&self.converting),
        )
    }
}

/// The installed games' names, looked for again when asked, or once a
/// conversion has ended (`FNoolithLevelMenu::InstalledGames`).
#[derive(Resource, Default)]
pub struct Installed {
    names: Vec<String>,
    scanned: bool,
    conversion_seen: bool,
}

impl Installed {
    pub fn names(&mut self, shell: &Shell, rescan: bool) -> Vec<String> {
        let converting = shell.is_converting();
        if rescan || !self.scanned || (self.conversion_seen && !converting) {
            let found = installs::detect(shell.settings.game_folders());
            self.names = installs::installed_names(&found);
            self.scanned = true;
            self.conversion_seen = false;
        }
        self.conversion_seen |= converting;
        self.names.clone()
    }
}

/// The lines in the top-left corner: the tasks' progress and the latest
/// report.
#[derive(Component)]
struct ScreenLines;

pub struct ShellPlugin;

impl Plugin for ShellPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Installed>()
            .add_systems(Startup, spawn_screen_lines)
            .add_systems(Update, update_screen_lines);
    }
}

fn spawn_screen_lines(mut commands: Commands) {
    commands.spawn((
        ScreenLines,
        Node {
            position_type: PositionType::Absolute,
            left: px(12),
            top: px(10),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        GlobalZIndex(1000),
    ));
}

/// Unreal's on-screen colours: cyan running, green finished, orange failed.
fn line_colour(kind: LineKind) -> Color {
    match kind {
        LineKind::Running => Color::srgb(0.0, 1.0, 1.0),
        LineKind::Finished => Color::srgb(0.0, 1.0, 0.0),
        LineKind::Failed => Color::srgb(1.0, 0.65, 0.0),
    }
}

fn update_screen_lines(
    mut commands: Commands,
    shell: Res<Shell>,
    state: Res<State<AppState>>,
    lines: Single<(Entity, &mut Node), With<ScreenLines>>,
    mut shown: Local<Vec<(String, Color)>>,
) {
    shell
        .load_times
        .set_enabled(shell.settings.is_on("noolith.LoadTimes"));
    let (entity, mut node) = lines.into_inner();
    // The loading screen shows the task itself.
    let display = if *state.get() == AppState::Loading {
        Display::None
    } else {
        Display::Flex
    };
    if node.display != display {
        node.display = display;
    }
    let mut wanted: Vec<(String, Color)> = shell
        .progress
        .screen_lines()
        .into_iter()
        .map(|(line, kind)| (line, line_colour(kind)))
        .collect();
    if let Ok(mut latest) = shell.notice.lock() {
        match &*latest {
            Some((_, _, expires)) if *expires <= Instant::now() => *latest = None,
            Some((message, warning, _)) => {
                let colour = if *warning {
                    line_colour(LineKind::Failed)
                } else {
                    line_colour(LineKind::Running)
                };
                wanted.push((message.clone(), colour));
            }
            None => {}
        }
    }
    if *shown == wanted {
        return;
    }
    commands.entity(entity).despawn_children();
    commands.entity(entity).with_children(|parent| {
        for (line, colour) in &wanted {
            parent.spawn(ui::label(line.clone(), 10.0, *colour));
        }
    });
    *shown = wanted;
}
