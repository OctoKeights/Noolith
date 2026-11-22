//! Progress for long tasks, such as converting a game or loading a level: the
//! port of `FNoolithProgress` (Unreal's NoolithProgress.cpp, on the
//! `unreal-last` branch).
//!
//! The live numbers are for the screen, updated every frame:
//!
//! ```text
//! Converting cop_original  52%  textures 1830/3510  about 9s left
//! ```
//!
//! The log can't change lines it has printed, so it gets one line when a task
//! starts, one per finished stage and one at the end:
//!
//! ```text
//! Noolith: Converting cop_original - STARTED
//! Noolith: Converting cop_original - textures 3510/3510 in 12s
//! Noolith: Converting cop_original - FINISHED: done in 43s
//! ```
//!
//! [`Progress`] is shared between threads, so work in the background (a
//! conversion) reports to it directly. Where Unreal logged and drew on screen
//! itself, the front end gives it a log and asks it for the lines to show.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// How long a task's summary stays on screen after it ends.
pub const SUMMARY_SECONDS: f64 = 10.0;

/// A task's number, from [`Progress::begin`].
pub type TaskId = u32;

/// Whether a log line is a warning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warning,
}

/// A running task as the loading screen shows it (`FNoolithProgressState`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaskState {
    /// "Loading jupiter".
    pub name: String,
    /// "geometry".
    pub stage: String,
    pub done: i64,
    pub total: i64,
    pub fraction: f32,
    /// "about 9s left", or empty.
    pub time_left: String,
}

/// How a line on screen is coloured: running, finished or failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Running,
    Finished,
    Failed,
}

#[derive(Clone, Debug)]
struct Task {
    name: String,
    stage: String,
    summary: String,
    done: i64,
    total: i64,
    stage_start: f64,
    end_time: f64,
    ended: bool,
    success: bool,
}

struct State {
    tasks: BTreeMap<TaskId, Task>,
    next: TaskId,
}

type Log = dyn Fn(LogLevel, &str) + Send + Sync;
type Clock = dyn Fn() -> f64 + Send + Sync;

/// The tasks running, and those that ended in the last
/// [`SUMMARY_SECONDS`].
pub struct Progress {
    state: Mutex<State>,
    log: Box<Log>,
    clock: Box<Clock>,
}

/// "12s", "1m 05s" or "2h 03m" (`Duration`).
pub fn duration(seconds: f64) -> String {
    // FMath::RoundToInt: half up.
    let s = (seconds + 0.5).floor().max(0.0) as i64;
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m {:02}s", s / 60, s % 60)
    } else {
        format!("{}h {:02}m", s / 3600, (s / 60) % 60)
    }
}

impl Task {
    /// "about 1m 20s left", or empty while there isn't enough to go on.
    fn time_left(&self, now: f64) -> String {
        let elapsed = now - self.stage_start;
        if self.done <= 0 || self.total <= 0 || self.done >= self.total || elapsed < 2.0 {
            return String::new();
        }
        let left = elapsed * (self.total - self.done) as f64 / self.done as f64;
        format!("about {} left", duration(left))
    }

    fn fraction(&self) -> f64 {
        if self.total > 0 {
            (self.done as f64 / self.total as f64).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// "textures 1830/3510  about 9s left".
    fn stage_text(&self, now: f64) -> String {
        let mut text = String::new();
        if !self.stage.is_empty() {
            text = format!("{} {}/{}", self.stage, self.done, self.total);
        }
        let left = self.time_left(now);
        if !left.is_empty() {
            text.push_str("  ");
            text.push_str(&left);
        }
        text
    }

    fn screen_line(&self, now: f64) -> String {
        if self.ended {
            let outcome = if self.success {
                " - FINISHED: "
            } else {
                " - FAILED: "
            };
            return format!("{}{outcome}{}", self.name, self.summary);
        }
        let percent = (self.fraction() * 100.0).floor() as i64;
        format!("{}  {percent}%  {}", self.name, self.stage_text(now))
    }

    /// "Noolith: Converting cop_original - textures 3510/3510 in 12s".
    fn stage_finished_line(&self, now: f64) -> String {
        format!(
            "Noolith: {} - {} {}/{} in {}",
            self.name,
            self.stage,
            self.done,
            self.total,
            duration(now - self.stage_start)
        )
    }
}

impl Progress {
    /// Progress that logs through `log`.
    pub fn new(log: impl Fn(LogLevel, &str) + Send + Sync + 'static) -> Progress {
        let start = Instant::now();
        Progress::with_clock(log, move || start.elapsed().as_secs_f64())
    }

    /// Progress with its own clock (in seconds), for tests.
    pub fn with_clock(
        log: impl Fn(LogLevel, &str) + Send + Sync + 'static,
        clock: impl Fn() -> f64 + Send + Sync + 'static,
    ) -> Progress {
        Progress {
            state: Mutex::new(State {
                tasks: BTreeMap::new(),
                next: 1,
            }),
            log: Box::new(log),
            clock: Box::new(clock),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        // A panic while the lock was held leaves the numbers as they were.
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Logs a line through the progress's log, for what a task reports
    /// besides its numbers.
    pub fn log(&self, level: LogLevel, line: &str) {
        (self.log)(level, line);
    }

    /// Starts a task and returns its number.
    pub fn begin(&self, name: &str) -> TaskId {
        let now = (self.clock)();
        let id = {
            let mut state = self.lock();
            let id = state.next;
            state.next += 1;
            state.tasks.insert(
                id,
                Task {
                    name: name.to_owned(),
                    stage: String::new(),
                    summary: String::new(),
                    done: 0,
                    total: 0,
                    stage_start: now,
                    end_time: 0.0,
                    ended: false,
                    success: true,
                },
            );
            id
        };
        (self.log)(LogLevel::Info, &format!("Noolith: {name} - STARTED"));
        id
    }

    /// `done` of `total` for the current stage. A new stage restarts the time
    /// estimate, and the one before it gets its line in the log.
    pub fn update(&self, task: TaskId, stage: &str, done: i64, total: i64) {
        let now = (self.clock)();
        let mut finished = None;
        {
            let mut state = self.lock();
            let Some(task) = state.tasks.get_mut(&task) else {
                return;
            };
            if task.ended {
                return;
            }
            if task.stage != stage {
                if !task.stage.is_empty() {
                    finished = Some(task.stage_finished_line(now));
                }
                task.stage = stage.to_owned();
                task.stage_start = now;
            }
            task.done = done;
            task.total = total;
        }
        if let Some(line) = finished {
            (self.log)(LogLevel::Info, &line);
        }
    }

    /// The tasks still running, oldest first.
    pub fn running(&self) -> Vec<TaskState> {
        let now = (self.clock)();
        let state = self.lock();
        state
            .tasks
            .values()
            .filter(|task| !task.ended)
            .map(|task| TaskState {
                name: task.name.clone(),
                stage: task.stage.clone(),
                done: task.done,
                total: task.total,
                fraction: task.fraction() as f32,
                time_left: task.time_left(now),
            })
            .collect()
    }

    /// True while any task is running (not yet ended).
    pub fn is_any_running(&self) -> bool {
        self.lock().tasks.values().any(|task| !task.ended)
    }

    /// Ends a task: logs its summary, which stays on screen for
    /// [`SUMMARY_SECONDS`].
    pub fn end(&self, task: TaskId, summary: &str, success: bool) {
        let now = (self.clock)();
        let (name, finished) = {
            let mut state = self.lock();
            let Some(task) = state.tasks.get_mut(&task) else {
                return;
            };
            if task.ended {
                return;
            }
            let finished =
                (success && !task.stage.is_empty()).then(|| task.stage_finished_line(now));
            task.ended = true;
            task.success = success;
            task.summary = summary.to_owned();
            task.end_time = now;
            (task.name.clone(), finished)
        };
        if let Some(line) = finished {
            (self.log)(LogLevel::Info, &line);
        }
        if success {
            (self.log)(
                LogLevel::Info,
                &format!("Noolith: {name} - FINISHED: {summary}"),
            );
        } else {
            (self.log)(
                LogLevel::Warning,
                &format!("Noolith: {name} - FAILED: {summary}"),
            );
        }
    }

    /// The lines to show on screen this frame, oldest task first: the running
    /// tasks' numbers, and the summaries of those that ended in the last
    /// [`SUMMARY_SECONDS`]. Older summaries are forgotten (`TickDisplay`).
    pub fn screen_lines(&self) -> Vec<(String, LineKind)> {
        let now = (self.clock)();
        let mut state = self.lock();
        state
            .tasks
            .retain(|_, task| !task.ended || now - task.end_time <= SUMMARY_SECONDS);
        state
            .tasks
            .values()
            .map(|task| {
                let kind = match (task.ended, task.success) {
                    (false, _) => LineKind::Running,
                    (true, true) => LineKind::Finished,
                    (true, false) => LineKind::Failed,
                };
                (task.screen_line(now), kind)
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct LoadPart {
    seconds: f64,
    slowest: f64,
    count: u32,
}

/// Where the time of a level load went (`FNoolithLoadTimes` in Unreal's
/// `NoolithProgress.cpp`, enabled by `noolith.LoadTimes 1`).
///
/// Parts whose name starts with `"stage "` count towards the stages' total
/// work; nested parts are listed individually without double-counting in that
/// headline figure.
#[derive(Default)]
pub struct LoadTimes {
    enabled: AtomicBool,
    parts: Mutex<BTreeMap<String, LoadPart>>,
}

impl LoadTimes {
    pub fn new() -> LoadTimes {
        LoadTimes::default()
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
        if !enabled {
            self.parts
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clear();
        }
    }

    /// Adds `seconds` to `part` (thread-safe).
    pub fn add(&self, part: &str, seconds: f64) {
        if !self.is_enabled() {
            return;
        }
        let seconds = seconds.max(0.0);
        let mut parts = self
            .parts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let entry = parts.entry(part.to_owned()).or_default();
        entry.seconds += seconds;
        entry.slowest = entry.slowest.max(seconds);
        entry.count = entry.count.saturating_add(1);
    }

    /// Times `f` as `part` when [`LoadTimes::is_enabled`] is true
    /// (`FNoolithLoadTimer`).
    pub fn time<T>(&self, part: &str, f: impl FnOnce() -> T) -> T {
        if !self.is_enabled() {
            return f();
        }
        let start = Instant::now();
        let out = f();
        self.add(part, start.elapsed().as_secs_f64());
        out
    }

    /// Formats the recorded parts since the last reset, slowest first, and
    /// clears them (`FNoolithLoadTimes::LogAndReset`).
    pub fn finish(&self, title: &str, wall_seconds: f64) -> Vec<String> {
        let mut sorted: Vec<(String, LoadPart)> = {
            let mut parts = self
                .parts
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            std::mem::take(&mut *parts).into_iter().collect()
        };
        if sorted.is_empty() {
            return Vec::new();
        }
        sorted.sort_by(|a, b| {
            b.1.seconds
                .total_cmp(&a.1.seconds)
                .then_with(|| a.0.cmp(&b.0))
        });
        let work: f64 = sorted
            .iter()
            .filter(|(name, _)| name.starts_with("stage "))
            .map(|(_, part)| part.seconds)
            .sum();
        let wall = wall_seconds.max(0.0);
        let between = (wall - work).max(0.0);
        let mut lines = Vec::with_capacity(sorted.len() + 1);
        lines.push(format!(
            "Noolith: {title} - load times: {wall:.2}s in all, {work:.2}s of it the stages' work, \
             {between:.2}s between them (drawing frames, other work)"
        ));
        for (name, part) in sorted {
            lines.push(format!(
                "Noolith:   {name:<44} {:8.3}s  {:6} x, slowest {:7.1} ms",
                part.seconds,
                part.count,
                part.slowest * 1000.0
            ));
        }
        lines
    }

    /// Logs and clears the recorded parts through `progress`.
    pub fn log_and_reset(&self, progress: &Progress, title: &str, wall_seconds: f64) {
        for line in self.finish(title, wall_seconds) {
            progress.log(LogLevel::Info, &line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Progress on a clock the test moves, with what it logged.
    fn progress() -> (Progress, Arc<AtomicU64>, Arc<Mutex<Vec<String>>>) {
        let time = Arc::new(AtomicU64::new(0));
        let log = Arc::new(Mutex::new(Vec::new()));
        let clock = Arc::clone(&time);
        let lines = Arc::clone(&log);
        let progress = Progress::with_clock(
            move |level, line| {
                let mark = if level == LogLevel::Warning { "! " } else { "" };
                lines.lock().unwrap().push(format!("{mark}{line}"));
            },
            move || f64::from_bits(clock.load(Ordering::SeqCst)),
        );
        (progress, time, log)
    }

    fn set(time: &AtomicU64, seconds: f64) {
        time.store(seconds.to_bits(), Ordering::SeqCst);
    }

    #[test]
    fn durations() {
        assert_eq!(duration(0.4), "0s");
        assert_eq!(duration(59.5), "1m 00s");
        assert_eq!(duration(65.0), "1m 05s");
        assert_eq!(duration(3600.0 + 180.0), "1h 03m");
        assert_eq!(duration(-3.0), "0s");
    }

    #[test]
    fn a_task_from_start_to_end() {
        let (progress, time, log) = progress();
        let task = progress.begin("Converting cop_original");
        progress.update(task, "textures", 0, 3510);
        set(&time, 1.0);
        progress.update(task, "textures", 1830, 3510);
        // Too soon for an estimate.
        assert_eq!(progress.running()[0].time_left, "");
        set(&time, 10.0);
        let running = progress.running();
        assert_eq!(running[0].time_left, "about 9s left");
        assert_eq!(running[0].done, 1830);
        assert_eq!(
            progress.screen_lines(),
            [(
                "Converting cop_original  52%  textures 1830/3510  about 9s left".to_owned(),
                LineKind::Running
            )]
        );
        set(&time, 12.0);
        progress.update(task, "textures", 3510, 3510);
        progress.update(task, "models", 0, 312);
        set(&time, 43.0);
        progress.end(task, "done in 43s", true);
        assert!(!progress.is_any_running());
        assert_eq!(
            *log.lock().unwrap(),
            [
                "Noolith: Converting cop_original - STARTED",
                "Noolith: Converting cop_original - textures 3510/3510 in 12s",
                "Noolith: Converting cop_original - models 0/312 in 31s",
                "Noolith: Converting cop_original - FINISHED: done in 43s",
            ]
        );
        assert_eq!(
            progress.screen_lines(),
            [(
                "Converting cop_original - FINISHED: done in 43s".to_owned(),
                LineKind::Finished
            )]
        );
        // The summary goes after ten seconds.
        set(&time, 53.5);
        assert!(progress.screen_lines().is_empty());
    }

    #[test]
    fn a_failure_is_a_warning_and_ends_once() {
        let (progress, _time, log) = progress();
        let task = progress.begin("Loading zaton");
        progress.update(task, "geometry", 3, 10);
        progress.end(task, "no level.json", false);
        progress.end(task, "again", true);
        progress.update(task, "geometry", 4, 10);
        assert_eq!(
            *log.lock().unwrap(),
            [
                "Noolith: Loading zaton - STARTED",
                "! Noolith: Loading zaton - FAILED: no level.json",
            ]
        );
        assert_eq!(progress.screen_lines()[0].1, LineKind::Failed);
    }

    #[test]
    fn load_times_sum_stages_and_sort_slowest_first() {
        let times = LoadTimes::new();
        times.add("stage ignored", 1.0);
        assert!(times.finish("Loading zaton", 1.0).is_empty());

        times.set_enabled(true);
        times.add("stage textures", 0.4);
        times.add("stage textures", 0.8);
        times.add("stage meshes", 0.5);
        times.add("decode_ntex", 0.9);
        let lines = times.finish("Loading zaton", 2.0);
        assert_eq!(
            lines[0],
            "Noolith: Loading zaton - load times: 2.00s in all, 1.70s of it the stages' work, \
             0.30s between them (drawing frames, other work)"
        );
        assert!(
            lines[1].contains("stage textures")
                && lines[1].contains("   1.200s       2 x, slowest   800.0 ms")
        );
        assert!(
            lines[2].contains("decode_ntex")
                && lines[2].contains("   0.900s       1 x, slowest   900.0 ms")
        );
        assert!(
            lines[3].contains("stage meshes")
                && lines[3].contains("   0.500s       1 x, slowest   500.0 ms")
        );
        assert!(times.finish("Loading zaton", 2.0).is_empty());
    }
}
