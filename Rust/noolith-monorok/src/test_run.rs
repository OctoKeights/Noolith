//! Unattended runs and screenshots on Monorok: port of `FNoolithTestRunner`
//! (`noolith.Test`) and `noolith.Shot` (`NoolithTestRunner.cpp`,
//! `NoolithTestBootstrap.cpp` on `unreal-last`) and `test_run.rs` (on
//! `bevy-last`).

use std::path::PathBuf;

use monorok::EngineContext;
use noolith_game::console::{TestSpec, resolve_test_targets};
use noolith_game::installs::{self, BeforeLoading, ConvertRequest};

use crate::console::ConsoleState;
use crate::shell::Shell;
use crate::{AppState, LevelChoice, log_info, log_warn};

/// Unreal's default wait before `--screenshot`, in seconds.
pub const DEFAULT_WAIT: f32 = 8.0;

/// Single-screenshot CLI run (`--screenshot <file.png>`).
#[derive(Clone, Debug, PartialEq)]
pub struct TestRun {
    pub screenshot: PathBuf,
    pub after: f32,
    pub of: AppState,
    since: Option<f32>,
    requested: bool,
}

impl TestRun {
    #[must_use]
    pub fn new(screenshot: PathBuf, after: f32, of: AppState) -> Self {
        Self {
            screenshot,
            after,
            of,
            since: None,
            requested: false,
        }
    }

    /// Advances the single-screenshot timer; returns `Some(exit_failure)` when
    /// the run should terminate.
    pub fn step(&mut self, state: AppState, elapsed: f32, ctx: &mut EngineContext) -> Option<bool> {
        if self.requested {
            log_info!("Noolith: saved screenshot {}", self.screenshot.display());
            ctx.request_quit();
            return Some(false);
        }
        if state == AppState::Menu && self.of == AppState::Playing {
            log_warn!(
                "Noolith: level failed to load before screenshot {}",
                self.screenshot.display()
            );
            ctx.request_quit();
            return Some(true);
        }
        if state != self.of {
            self.since = None;
            return None;
        }
        let start = *self.since.get_or_insert(elapsed);
        if elapsed - start >= self.after {
            ctx.request_screenshot(self.screenshot.clone());
            self.requested = true;
        }
        None
    }
}

#[derive(Clone, Debug)]
struct QueuedShot {
    path: PathBuf,
    remaining: f32,
    quit_after: bool,
    dispatched: bool,
}

#[derive(Debug, Default)]
pub struct PendingShots {
    queue: Vec<QueuedShot>,
}

impl PendingShots {
    pub fn is_busy(&self) -> bool {
        !self.queue.is_empty()
    }

    pub fn enqueue(&mut self, path: PathBuf, delay: f32, quit_after: bool) {
        self.queue.push(QueuedShot {
            path,
            remaining: delay.max(0.0),
            quit_after,
            dispatched: false,
        });
    }

    pub fn step(&mut self, dt: f32, ctx: &mut EngineContext) {
        let mut quit = false;
        self.queue.retain_mut(|shot| {
            if shot.dispatched {
                log_info!("Noolith: saved screenshot {}", shot.path.display());
                if shot.quit_after {
                    quit = true;
                }
                return false;
            }
            shot.remaining -= dt;
            if shot.remaining <= 0.0 {
                ctx.request_screenshot(shot.path.clone());
                shot.dispatched = true;
            }
            true
        });
        if quit {
            ctx.request_quit();
        }
    }
}

/// Multi-step `noolith.Test` state machine (`FNoolithTestRunner`).
#[derive(Debug)]
pub struct TestSequence {
    spec: TestSpec,
    pending_conversions: Vec<(String, ConvertRequest)>,
    conversion_started: bool,
    levels: Vec<(String, String)>,
    next_level: usize,
    phase: SeqPhase,
}

#[derive(Clone, Copy, Debug, PartialEq)]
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

#[must_use]
pub fn is_unattended(run: Option<&TestRun>, seq: Option<&TestSequence>) -> bool {
    run.is_some() || seq.is_some()
}

pub fn start_test_sequence(
    spec: TestSpec,
    shell: &Shell,
) -> Result<(TestSequence, String), String> {
    let detected = installs::detect(shell.settings.game_folders());
    let targets = resolve_test_targets(&spec, &shell.data_root, &detected)?;

    let mut pending_conversions = Vec::new();
    for game in &targets.games {
        let game_dir = shell.data_root.join(game);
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

    Ok((
        TestSequence {
            spec,
            pending_conversions,
            conversion_started: false,
            levels: targets.levels,
            next_level: 0,
            phase,
        },
        summary,
    ))
}

impl TestSequence {
    /// Steps the unattended `noolith.Test` sequence. Returns `Some(Some(choice))`
    /// to load the next level, `Some(None)` to return to menu, or `None` when
    /// staying in the current state (`done = true` when the sequence completed).
    pub fn step(
        &mut self,
        state: AppState,
        elapsed: f32,
        shell: &Shell,
        console: &mut ConsoleState,
        shots: &mut PendingShots,
        ctx: &mut EngineContext,
    ) -> (Option<Option<LevelChoice>>, bool) {
        match self.phase {
            SeqPhase::Converting => {
                if shell.is_converting() {
                    return (None, false);
                }
                if self.conversion_started {
                    self.pending_conversions.remove(0);
                    self.conversion_started = false;
                }
                if let Some((game, req)) = self.pending_conversions.first() {
                    if shell.convert(game, req.clone()) {
                        self.conversion_started = true;
                    }
                    return (None, false);
                }
                self.phase = if self.spec.play {
                    SeqPhase::StartNextLevel
                } else {
                    SeqPhase::Finishing
                };
                (None, false)
            }
            SeqPhase::StartNextLevel => {
                let Some((game, level)) = self.levels.get(self.next_level).cloned() else {
                    self.phase = SeqPhase::Finishing;
                    return (None, false);
                };
                self.next_level += 1;
                self.phase = SeqPhase::LoadingLevel;
                (
                    Some(Some(LevelChoice {
                        game_dir: shell.game_dir(&game),
                        game,
                        level,
                    })),
                    false,
                )
            }
            SeqPhase::LoadingLevel => {
                match state {
                    AppState::Loading => {}
                    AppState::Playing => {
                        let hold = self
                            .spec
                            .end_play_delay
                            .or(self.spec.shot_delay)
                            .unwrap_or(2.0)
                            + 0.5;
                        self.phase = SeqPhase::InLevel {
                            ready_since: None,
                            commands_queued: false,
                            shot_queued: false,
                            leave_at: hold,
                        };
                    }
                    AppState::Menu => {
                        self.phase = SeqPhase::StartNextLevel;
                    }
                }
                (None, false)
            }
            SeqPhase::InLevel {
                ref mut ready_since,
                ref mut commands_queued,
                ref mut shot_queued,
                leave_at,
            } => {
                let since = *ready_since.get_or_insert(elapsed);
                if !*commands_queued {
                    *commands_queued = true;
                    for tc in &self.spec.commands {
                        if tc.delay <= 0.0 {
                            console.queue(tc.command.clone());
                        } else {
                            console.queue_later(tc.delay, tc.command.clone());
                        }
                    }
                }
                if !*shot_queued {
                    *shot_queued = true;
                    if let Some(delay) = self.spec.shot_delay
                        && let Some((game, level)) = self.levels.get(self.next_level - 1)
                    {
                        shots.enqueue(
                            PathBuf::from(format!("Screenshots/{game}_{level}.png")),
                            delay,
                            false,
                        );
                    }
                }
                if elapsed - since >= leave_at && !shots.is_busy() {
                    self.phase = SeqPhase::StartNextLevel;
                }
                (None, false)
            }
            SeqPhase::Finishing => {
                if shots.is_busy() {
                    return (None, false);
                }
                log_info!("Noolith: test run finished");
                if self.spec.quit_at_end {
                    shell.save_settings();
                    ctx.request_quit();
                    (None, true)
                } else {
                    (Some(None), true)
                }
            }
        }
    }
}
