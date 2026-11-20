//! Unattended runs, for checking a build without watching it: a screenshot of
//! the loaded level (or of the menu, when no level is given) some seconds
//! after it shows, then the game quits. A level that can't be loaded ends the
//! run with an error. The port of `noolith.Test`'s `shot`, `endplay` and
//! `quit` (NoolithTestRunner.cpp) and of `noolith.Shot`
//! (NoolithTestBootstrap.cpp), on the `unreal-last` branch.
//!
//! `--screenshot <file.png> [--screenshot-after <seconds>]` asks for one; the
//! wait is Unreal's eight seconds unless given. The seconds count while the
//! renderer has no pipelines still being compiled: on a slow GPU (CI's runs
//! on the CPU) a shader can take longer to compile than the wait, and what
//! uses it isn't drawn until it has.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy::prelude::*;
use bevy::render::render_resource::PipelineCache;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::render::{Render, RenderApp, RenderSystems};

use crate::AppState;

/// Unreal's wait before the shot, in seconds.
pub const DEFAULT_WAIT: f32 = 8.0;

/// The run asked for on the command line.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct TestRun {
    pub screenshot: PathBuf,
    /// Seconds after the level (or the menu) shows.
    pub after: f32,
    /// The state the shot is of: the level's, or the menu's.
    pub of: AppState,
}

/// When the state the shot is of began, and whether it's been asked for.
#[derive(Resource, Default)]
struct TestClock {
    since: Option<f32>,
    taken: bool,
}

/// Whether the renderer had no pipelines waiting to be compiled, last frame:
/// set in the render world, read in the main one.
#[derive(Resource, Clone, Default)]
pub struct PipelinesReady(Arc<AtomicBool>);

impl PipelinesReady {
    pub fn ready(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

pub struct TestRunPlugin;

impl Plugin for TestRunPlugin {
    fn build(&self, app: &mut App) {
        let ready = PipelinesReady::default();
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .insert_resource(ready.clone())
                .add_systems(Render, note_pipelines.in_set(RenderSystems::Cleanup));
        }
        app.insert_resource(ready)
            .init_resource::<TestClock>()
            .add_systems(OnEnter(AppState::Menu), (start_clock, give_up))
            .add_systems(OnEnter(AppState::Playing), start_clock)
            .add_systems(Update, take_screenshot.run_if(resource_exists::<TestRun>));
    }
}

fn start_clock(
    run: Option<Res<TestRun>>,
    state: Res<State<AppState>>,
    time: Res<Time>,
    mut clock: ResMut<TestClock>,
) {
    if run.is_some_and(|run| run.of == *state.get()) {
        clock.since = Some(time.elapsed_secs());
    }
}

/// A run of a level that comes back to the menu couldn't load it: there's
/// nobody to choose another.
fn give_up(run: Option<Res<TestRun>>, mut exit: MessageWriter<AppExit>) {
    if run.is_some_and(|run| run.of == AppState::Playing) {
        error!("Noolith: the level wasn't loaded, so there's no screenshot");
        exit.write(AppExit::error());
    }
}

fn note_pipelines(cache: Res<PipelineCache>, ready: Res<PipelinesReady>) {
    let waiting = cache.waiting_pipelines().next().is_some();
    ready.0.store(!waiting, Ordering::Relaxed);
}

fn take_screenshot(
    mut commands: Commands,
    run: Res<TestRun>,
    time: Res<Time>,
    ready: Res<PipelinesReady>,
    mut clock: ResMut<TestClock>,
) {
    let Some(since) = clock.since else {
        return;
    };
    // The wait starts again while shaders are being compiled.
    if !ready.ready() {
        clock.since = Some(time.elapsed_secs());
        return;
    }
    if clock.taken || time.elapsed_secs() - since < run.after {
        return;
    }
    clock.taken = true;
    info!("Noolith: screenshot to {}", run.screenshot.display());
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(run.screenshot.clone()))
        .observe(
            |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                exit.write(AppExit::Success);
            },
        );
}
