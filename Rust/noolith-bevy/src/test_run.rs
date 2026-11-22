//! Unattended runs and screenshots: the port of `FNoolithTestRunner` and
//! `noolith.Test` (`NoolithTestRunner.cpp`) and of `noolith.Shot`
//! (`NoolithTestBootstrap.cpp`, on the `unreal-last` branch).
//!
//! Two forms of unattended run are supported:
//! - `--screenshot <file.png> [--screenshot-after <seconds>]`: saves a
//!   screenshot of the loaded level (or of the menu, when no level is given)
//!   once all render pipelines have finished compiling, then quits (failing the
//!   exit status if the level couldn't be loaded). Used by `.github/workflows/bevy.yml`.
//! - `noolith.Test` / `--test <spec>`: converts requested games if needed (or
//!   forced with `reconvert`), loads each target level, dispatches timed
//!   `cmd=[s:]<command>` actions, optionally captures `Screenshots/<game>_<level>.png`
//!   (logging `noolith.ScriptReport` alongside it), and returns to the launcher
//!   or quits.
//!
//! `noolith.Shot [seconds] [name]` also uses [`PendingShots`] to save a PNG
//! screenshot without quitting.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy::prelude::*;
use bevy::render::render_resource::PipelineCache;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::render::{Render, RenderApp, RenderSystems};

use noolith_game::console::{TestSpec, resolve_test_targets};
use noolith_game::installs::{self, BeforeLoading, ConvertRequest};

use crate::AppState;
use crate::console;
use crate::loading::LevelChoice;
use crate::scripts;
use crate::shell::Shell;

/// Unreal's default wait before `--screenshot`, in seconds.
pub const DEFAULT_WAIT: f32 = 8.0;

/// Single-screenshot CLI run (`--screenshot <file.png>`).
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct TestRun {
    pub screenshot: PathBuf,
    /// Seconds after the level (or the menu) shows.
    pub after: f32,
    /// The state the shot is of: the level's, or the menu's.
    pub of: AppState,
}

/// True when either `--screenshot` or `noolith.Test` is driving the game, so
/// stray mouse/keyboard input on the window is ignored.
pub fn is_unattended(run: Option<&TestRun>, seq: Option<&TestSequence>) -> bool {
    run.is_some() || seq.is_some()
}

/// Timer for [`TestRun`].
#[derive(Resource, Default)]
struct TestClock {
    since: Option<f32>,
    taken: bool,
}

/// One queued screenshot from `noolith.Shot` (or `TestSequence`).
#[derive(Clone, Debug)]
struct QueuedShot {
    path: PathBuf,
    remaining: f32,
    quit_after: bool,
    log_script_report: bool,
}

#[derive(Resource, Default)]
struct PendingShots {
    queue: Vec<QueuedShot>,
    capturing: usize,
}

#[derive(Message)]
struct ShotFinished;

/// Multi-step `noolith.Test` state machine (`FNoolithTestRunner`).
#[derive(Resource, Debug)]
pub struct TestSequence {
    spec: TestSpec,
    pending_conversions: Vec<(String, ConvertRequest)>,
    conversion_started: bool,
    levels: Vec<(String, String)>,
    next_level: usize,
    phase: SeqPhase,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum SeqPhase {
    Converting,
    StartNextLevel,
    LoadingLevel,
    InLevel {
        ready_since: Option<f32>,
        commands_queued: bool,
        shot_queued: bool,
        leave_at: f32,
    },
    Finishing,
}

/// Whether the renderer had no pipelines waiting to be compiled last frame:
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
        // Default to ready when running headless tests without `RenderApp`.
        let ready = PipelinesReady(Arc::new(AtomicBool::new(true)));
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .insert_resource(ready.clone())
                .add_systems(Render, note_pipelines.in_set(RenderSystems::Cleanup));
        }
        app.insert_resource(ready)
            .init_resource::<TestClock>()
            .init_resource::<PendingShots>()
            .add_message::<ShotFinished>()
            .add_systems(OnEnter(AppState::Menu), (start_clock, give_up))
            .add_systems(OnEnter(AppState::Playing), start_clock)
            .add_systems(Update, take_screenshot.run_if(resource_exists::<TestRun>))
            .add_systems(Update, (tick_pending_shots, advance_test_sequence));
    }
}

/// Queues a PNG screenshot (`noolith.Shot`).
pub fn request_shot(world: &mut World, path: PathBuf, delay: f32, quit_after: bool) {
    world
        .get_resource_or_init::<PendingShots>()
        .queue
        .push(QueuedShot {
            path,
            remaining: delay.max(0.0),
            quit_after,
            log_script_report: false,
        });
}

/// Resolves and starts a `noolith.Test` run (`FNoolithTestRunner::Start`).
pub fn start_test_sequence(world: &mut World, spec: TestSpec) -> Result<String, String> {
    let (data_root, folders) = {
        let Some(shell) = world.get_resource::<Shell>() else {
            return Err("Shell resource missing".to_owned());
        };
        (
            shell.data_root.clone(),
            shell.settings.game_folders().to_vec(),
        )
    };
    let detected = installs::detect(&folders);
    let targets = resolve_test_targets(&spec, &data_root, &detected)?;

    let mut pending_conversions = Vec::new();
    for game in &targets.games {
        let game_dir = data_root.join(game);
        if spec.reconvert {
            pending_conversions.push((game.clone(), ConvertRequest::default()));
        } else {
            match installs::before_loading(&game_dir) {
                BeforeLoading::Nothing => {}
                BeforeLoading::Convert { steps, .. } | BeforeLoading::Refresh { steps } => {
                    if detected
                        .iter()
                        .any(|inst| inst.name().eq_ignore_ascii_case(game))
                    {
                        pending_conversions.push((game.clone(), ConvertRequest::steps(steps)));
                    }
                }
            }
        }
    }

    let summary = format!(
        "Noolith: test run starting ({} game(s), {} level(s){})",
        targets.games.len(),
        targets.levels.len(),
        if pending_conversions.is_empty() {
            ""
        } else {
            ", converting first"
        }
    );

    let phase = if !pending_conversions.is_empty() {
        SeqPhase::Converting
    } else if spec.play {
        SeqPhase::StartNextLevel
    } else {
        SeqPhase::Finishing
    };

    world.insert_resource(TestSequence {
        spec,
        pending_conversions,
        conversion_started: false,
        levels: targets.levels,
        next_level: 0,
        phase,
    });
    Ok(summary)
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

/// A `--screenshot` run of a level that comes back to the menu couldn't load it.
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
    if let Some(parent) = run.screenshot.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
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

fn tick_pending_shots(world: &mut World) {
    let finished_count = world
        .resource_mut::<Messages<ShotFinished>>()
        .drain()
        .count();
    if finished_count > 0 {
        let mut shots = world.resource_mut::<PendingShots>();
        shots.capturing = shots.capturing.saturating_sub(finished_count);
    }

    let ready = world
        .get_resource::<PipelinesReady>()
        .is_none_or(PipelinesReady::ready);
    if !ready {
        return;
    }
    let dt = world.get_resource::<Time>().map_or(0.0, Time::delta_secs);
    let due: Vec<QueuedShot> = {
        let mut shots = world.resource_mut::<PendingShots>();
        let mut ready_shots = Vec::new();
        let mut i = 0;
        while i < shots.queue.len() {
            shots.queue[i].remaining -= dt;
            if shots.queue[i].remaining <= 0.0 {
                ready_shots.push(shots.queue.remove(i));
            } else {
                i += 1;
            }
        }
        shots.capturing += ready_shots.len();
        ready_shots
    };

    for shot in due {
        if shot.log_script_report {
            let (status, missing) = scripts::describe_scripts(world);
            info!("Scripts: {status}");
            if !missing.is_empty() {
                info!(
                    "Not ported yet, in the order the scripts first used them ({}): {}",
                    missing.len(),
                    missing.join(", ")
                );
            }
        }
        if let Some(parent) = shot.path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        info!("Noolith: screenshot to {}", shot.path.display());
        let quit_after = shot.quit_after;
        world
            .commands()
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(shot.path))
            .observe(
                move |_: On<ScreenshotCaptured>,
                      mut done: MessageWriter<ShotFinished>,
                      mut exit: MessageWriter<AppExit>| {
                    done.write(ShotFinished);
                    if quit_after {
                        exit.write(AppExit::Success);
                    }
                },
            );
    }
}

fn advance_test_sequence(world: &mut World) {
    let Some(mut seq) = world.remove_resource::<TestSequence>() else {
        return;
    };
    let app_state = world
        .get_resource::<State<AppState>>()
        .map_or(AppState::Menu, |s| *s.get());
    let now = world.get_resource::<Time>().map_or(0.0, Time::elapsed_secs);
    let ready = world
        .get_resource::<PipelinesReady>()
        .is_none_or(PipelinesReady::ready);

    let mut keep = true;
    match &mut seq.phase {
        SeqPhase::Converting => {
            let converting = world
                .get_resource::<Shell>()
                .is_some_and(Shell::is_converting);
            if !converting {
                if let Some((target, request)) = seq.pending_conversions.first().cloned() {
                    seq.pending_conversions.remove(0);
                    if let Some(shell) = world.get_resource::<Shell>() {
                        shell.convert(&target, request);
                    }
                    seq.conversion_started = true;
                } else {
                    // Re-resolve `"all"` levels now that conversions have finished.
                    if seq.spec.play
                        && seq.levels.is_empty()
                        && let Some(shell) = world.get_resource::<Shell>()
                    {
                        let detected = installs::detect(shell.settings.game_folders());
                        if let Ok(targets) =
                            resolve_test_targets(&seq.spec, &shell.data_root, &detected)
                        {
                            seq.levels = targets.levels;
                        }
                    }
                    seq.phase = if seq.spec.play {
                        SeqPhase::StartNextLevel
                    } else {
                        SeqPhase::Finishing
                    };
                }
            }
        }
        SeqPhase::StartNextLevel => {
            if seq.next_level >= seq.levels.len() {
                seq.phase = SeqPhase::Finishing;
            } else {
                let (game, level) = seq.levels[seq.next_level].clone();
                seq.next_level += 1;
                if let Some(shell) = world.get_resource::<Shell>() {
                    let game_dir = shell.game_dir(&game);
                    info!(
                        "Noolith: test level {}/{}: {game} / {level}",
                        seq.next_level,
                        seq.levels.len()
                    );
                    world.insert_resource(LevelChoice {
                        game,
                        game_dir,
                        level,
                    });
                    world
                        .resource_mut::<NextState<AppState>>()
                        .set(AppState::Loading);
                    seq.phase = SeqPhase::LoadingLevel;
                } else {
                    seq.phase = SeqPhase::Finishing;
                }
            }
        }
        SeqPhase::LoadingLevel => match app_state {
            AppState::Loading => {}
            AppState::Playing => {
                let max_cmd = seq
                    .spec
                    .commands
                    .iter()
                    .map(|c| c.delay)
                    .fold(0.0f32, f32::max);
                let shot_wait = seq.spec.shot_delay.map_or(0.0, |s| s + 0.5);
                let auto_leave = seq.levels.len() > 1
                    || seq.spec.end_play_delay.is_some()
                    || seq.spec.quit_at_end;
                let leave_at = if auto_leave {
                    seq.spec
                        .end_play_delay
                        .unwrap_or(3.0)
                        .max(shot_wait)
                        .max(max_cmd + 0.5)
                } else {
                    f32::INFINITY
                };
                seq.phase = SeqPhase::InLevel {
                    ready_since: None,
                    commands_queued: false,
                    shot_queued: false,
                    leave_at,
                };
            }
            AppState::Menu => {
                // Level failed to load: move on to the next one.
                if !matches!(
                    world.get_resource::<NextState<AppState>>(),
                    Some(NextState::Pending(AppState::Loading))
                ) {
                    seq.phase = SeqPhase::StartNextLevel;
                }
            }
        },
        SeqPhase::InLevel {
            ready_since,
            commands_queued,
            shot_queued,
            leave_at,
        } => {
            if app_state != AppState::Playing {
                seq.phase = SeqPhase::StartNextLevel;
            } else if ready {
                let start = *ready_since.get_or_insert(now);
                let elapsed = now - start;
                if !*commands_queued {
                    *commands_queued = true;
                    for cmd in &seq.spec.commands {
                        if cmd.delay <= 0.0 {
                            console::enqueue_command(world, cmd.command.clone());
                        } else {
                            console::enqueue_later(world, cmd.delay, cmd.command.clone());
                        }
                    }
                }
                if !*shot_queued
                    && let Some(shot_delay) = seq.spec.shot_delay
                    && elapsed >= shot_delay
                {
                    *shot_queued = true;
                    let (game, level) = world.get_resource::<LevelChoice>().map_or_else(
                        || ("game".to_owned(), "level".to_owned()),
                        |c| (c.game.clone(), c.level.clone()),
                    );
                    let path = PathBuf::from("Screenshots").join(format!("{game}_{level}.png"));
                    world
                        .get_resource_or_init::<PendingShots>()
                        .queue
                        .push(QueuedShot {
                            path,
                            remaining: 0.0,
                            quit_after: false,
                            log_script_report: true,
                        });
                }
                let shots_busy = world
                    .get_resource::<PendingShots>()
                    .is_some_and(|s| !s.queue.is_empty() || s.capturing > 0);
                if elapsed >= *leave_at && !shots_busy {
                    seq.phase = SeqPhase::StartNextLevel;
                }
            } else {
                *ready_since = None;
            }
        }
        SeqPhase::Finishing => {
            let shots_busy = world
                .get_resource::<PendingShots>()
                .is_some_and(|s| !s.queue.is_empty() || s.capturing > 0);
            if !shots_busy {
                info!("Noolith: test run finished");
                if seq.spec.quit_at_end {
                    world.write_message(AppExit::Success);
                } else if app_state != AppState::Menu && seq.levels.len() > 1
                    || seq.spec.end_play_delay.is_some()
                {
                    world
                        .resource_mut::<NextState<AppState>>()
                        .set(AppState::Menu);
                }
                keep = false;
            }
        }
    }

    if keep {
        world.insert_resource(seq);
    }
}
