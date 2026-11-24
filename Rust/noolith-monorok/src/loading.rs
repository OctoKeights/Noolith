//! Loading a level: its game converted again first when its data needs it,
//! the level read on a worker thread, and the loading screen over it all,
//! fading out over the level once it is there. Port of `NoolithLoadingScreen`
//! and `NoolithAssetSubsystem` (on `unreal-last`) and `loading.rs` (on
//! `bevy-last`).

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use monorok::ui::{FlexDirection, SpriteBatcher, UiNodeId, UiStyle, UiTree};
use noolith_data::conversion::DataState;
use noolith_data::level::read_level_manifest;
use noolith_game::games::{game_title, level_title};
use noolith_game::installs::{self, BeforeLoading, ConvertRequest};
use noolith_game::progress::LogLevel;

use crate::shell::{Shell, run_conversion};
use crate::ui::{self, add_column, add_heading, add_label, add_row};
use crate::{AppState, LevelChoice, log_warn};

/// How long the loading screen takes to fade out over the level.
pub const FADE_SECONDS: f32 = 0.6;

/// Summary of a loaded level produced on the worker thread (expanded to full
/// `scene::LevelScene` in Step 3).
#[derive(Debug)]
pub struct LoadedLevelManifest {
    pub name: String,
    pub cell_count: usize,
    pub light_count: usize,
}

type Outcome = (Result<LoadedLevelManifest, String>, bool);

#[derive(Debug, Default)]
pub struct LoadingState {
    job: Option<(Arc<Mutex<Option<Outcome>>>, Instant)>,
    fade_opacity: f32,
}

impl LoadingState {
    pub fn is_fading(&self) -> bool {
        self.fade_opacity > 0.0
    }

    pub fn clear(&mut self) {
        self.job = None;
        self.fade_opacity = 0.0;
    }

    pub fn start(&mut self, choice: &LevelChoice, shell: &Shell) {
        let choice = choice.clone();
        let tried = shell.converted_before_loading.contains(&choice.game);
        let (folders, data_root, gpu_textures, progress, converting) = shell.conversion_parts();
        let load_times = Arc::clone(&shell.load_times);
        load_times.set_enabled(shell.settings.is_on("noolith.LoadTimes"));
        let started = Instant::now();
        let result = Arc::new(Mutex::new(None));
        let out = Arc::clone(&result);

        std::thread::spawn(move || {
            let mut converted = false;
            if !tried {
                loop {
                    while converting.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(250));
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
                                "Noolith: {}'s game files changed since it was converted; converting it again.",
                                choice.game
                            ),
                        );
                    }
                    let request = ConvertRequest::steps(steps);
                    run_conversion(
                        &choice.game,
                        &request,
                        &folders,
                        &data_root,
                        gpu_textures.clone(),
                        &progress,
                    );
                    converting.store(false, Ordering::SeqCst);
                    converted = true;
                    if installs::data_status(&choice.game_dir, true).state == DataState::Outdated {
                        progress.log(
                            LogLevel::Info,
                            &format!(
                                "Noolith: {} couldn't be converted again; loading the data an older version converted.",
                                choice.game
                            ),
                        );
                    }
                    break;
                }
            }

            let task = progress.begin(&format!("Loading {}", choice.level));
            let manifest_path = choice
                .game_dir
                .join("levels")
                .join(&choice.level)
                .join("level.json");
            let loaded = std::fs::read(&manifest_path)
                .map_err(|e| format!("cannot read {}: {e}", manifest_path.display()))
                .and_then(|bytes| {
                    read_level_manifest(&bytes)
                        .map_err(|e| format!("{}: {e}", manifest_path.display()))
                })
                .map(|manifest| LoadedLevelManifest {
                    name: choice.level.clone(),
                    cell_count: manifest.cells.len(),
                    light_count: manifest.lights.len(),
                });

            match &loaded {
                Ok(m) => progress.end(
                    task,
                    &format!(
                        "{}: {} cells, {} lights",
                        m.name, m.cell_count, m.light_count
                    ),
                    true,
                ),
                Err(err) => progress.end(task, err, false),
            }
            if let Ok(mut slot) = out.lock() {
                *slot = Some((loaded, converted));
            }
        });

        self.job = Some((result, started));
        self.fade_opacity = 1.0;
    }

    pub fn poll_finish(
        &mut self,
        choice: &LevelChoice,
        shell: &mut Shell,
    ) -> Option<(AppState, Option<LoadedLevelManifest>)> {
        let (arc, started) = self.job.as_ref()?;
        let (level, converted) = arc.lock().ok().and_then(|mut g| g.take())?;
        let wall = started.elapsed().as_secs_f64();
        self.job = None;
        if converted {
            shell.converted_before_loading.insert(choice.game.clone());
        }
        if shell.load_times.is_enabled() {
            shell.load_times.log_and_reset(
                &shell.progress,
                &format!("Loading {}", choice.level),
                wall,
            );
        }
        match level {
            Ok(manifest) => {
                self.fade_opacity = 1.0;
                Some((AppState::Playing, Some(manifest)))
            }
            Err(error) => {
                log_warn!("Noolith: can't load {}: {error}", choice.level);
                shell.report(
                    &format!("Noolith: can't load {}: {error}", choice.level),
                    true,
                );
                self.fade_opacity = 0.0;
                Some((AppState::Menu, None))
            }
        }
    }

    pub fn tick_fade(&mut self, dt: f32, batcher: &mut SpriteBatcher, viewport: (u32, u32)) {
        if self.fade_opacity <= 0.0 {
            return;
        }
        self.fade_opacity = (self.fade_opacity - dt / FADE_SECONDS).max(0.0);
        if self.fade_opacity > 0.0 {
            ui::push_solid_quad(
                batcher,
                [0.0, 0.0, viewport.0 as f32, viewport.1 as f32],
                [0.015, 0.017, 0.014, self.fade_opacity],
                5,
                0,
            );
        }
    }

    pub fn build_loading_ui(
        &self,
        tree: &mut UiTree,
        batcher: &mut SpriteBatcher,
        choice: &LevelChoice,
        shell: &Shell,
        viewport: (u32, u32),
    ) {
        ui::push_solid_quad(
            batcher,
            [0.0, 0.0, viewport.0 as f32, viewport.1 as f32],
            [0.015, 0.017, 0.014, 1.0],
            -10,
            0,
        );

        let title = level_title(&choice.level);
        let subtitle = game_title(&choice.game);
        let tasks = shell.progress.running();
        let (stage, fraction, left) = match tasks.last() {
            Some(task) => {
                let mut stage = task.name.clone();
                if !task.stage.is_empty() {
                    stage.push_str(&format!(" - {} {}/{}", task.stage, task.done, task.total));
                }
                (stage, task.fraction.clamp(0.0, 1.0), task.time_left.clone())
            }
            None if shell.is_converting() => ("Converting the game".to_owned(), 0.0, String::new()),
            None => ("Preparing".to_owned(), 0.0, String::new()),
        };

        tree.set_root_style(UiStyle {
            direction: FlexDirection::Column,
            padding: 80.0,
            gap: 16.0,
            ..UiStyle::default()
        });
        let col = add_column(tree, UiNodeId(0), None, 0.0, 10.0);
        add_heading(tree, col, if title.is_empty() { "Loading" } else { &title });
        if !subtitle.is_empty() {
            add_label(tree, col, subtitle, 24.0);
        }
        let status_row = add_row(tree, col, 24.0, 12.0);
        add_label(tree, status_row, stage, 22.0);
        if !left.is_empty() {
            add_label(tree, status_row, left, 22.0);
        }

        let bar_x = 80.0;
        let bar_w = (viewport.0 as f32 - 160.0).max(100.0);
        let bar_y = (viewport.1 as f32 - 90.0).max(160.0);
        ui::push_solid_quad(
            batcher,
            [bar_x, bar_y, bar_w, 10.0],
            [0.08, 0.08, 0.08, 1.0],
            2,
            0,
        );
        ui::push_solid_quad(
            batcher,
            [bar_x, bar_y, bar_w * fraction, 10.0],
            [0.85, 0.65, 0.25, 1.0],
            2,
            1,
        );
    }
}
