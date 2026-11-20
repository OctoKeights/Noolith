//! How fast a level is drawn, for comparing builds and settings on a GPU
//! without watching: `--benchmark <seconds>`. Once the level shows and its
//! shaders are compiled, the game runs for `WARM_UP` seconds (the grass grows
//! in, the lighting and the eye settle), times every frame for the seconds
//! asked, logs what it found and quits. The window doesn't wait for the
//! screen meanwhile (`main.rs`), so a frame takes as long as it takes.
//!
//! Bevy's render diagnostics time each pass on the GPU, Solari's among them;
//! they're only there for a benchmark, as they cost a little themselves.
//! Unreal had `stat unit` and `stat gpu` for this; nothing here is a port.

use bevy::diagnostic::DiagnosticsStore;
use bevy::prelude::*;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;

use crate::AppState;
use crate::test_run::PipelinesReady;

/// The seconds a level runs before its frames are timed.
const WARM_UP: f32 = 5.0;

/// How many of the GPU's passes are logged, the slowest first.
const PASSES: usize = 24;

/// The benchmark asked for on the command line.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Benchmark {
    /// How long the frames are timed for.
    pub seconds: f32,
}

/// When the level showed with its shaders compiled, each frame's seconds
/// since the warm-up, and whether they've been reported.
#[derive(Resource, Default)]
struct Measured {
    since: Option<f32>,
    frames: Vec<f32>,
    reported: bool,
}

/// What the frames came to.
#[derive(Clone, Copy, Debug, PartialEq)]
struct FrameTimes {
    frames: usize,
    seconds: f32,
    /// Milliseconds: the mean, the frame half are quicker than, the one 99%
    /// are quicker than, and the slowest.
    mean: f32,
    median: f32,
    slow: f32,
    slowest: f32,
}

pub struct BenchmarkPlugin;

impl Plugin for BenchmarkPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RenderDiagnosticsPlugin)
            .init_resource::<Measured>()
            .add_systems(
                Update,
                measure
                    .run_if(in_state(AppState::Playing))
                    .run_if(resource_exists::<Benchmark>),
            );
    }
}

/// The frames' times, in milliseconds; `None` without frames.
fn frame_times(frames: &[f32]) -> Option<FrameTimes> {
    let mut sorted = frames.to_vec();
    sorted.sort_by(f32::total_cmp);
    let last = sorted.len().checked_sub(1)?;
    let seconds: f32 = frames.iter().sum();
    let at = |share: f32| sorted[(last as f32 * share).round() as usize] * 1000.0;
    Some(FrameTimes {
        frames: frames.len(),
        seconds,
        mean: seconds / frames.len() as f32 * 1000.0,
        median: at(0.5),
        slow: at(0.99),
        slowest: at(1.0),
    })
}

fn measure(
    benchmark: Res<Benchmark>,
    time: Res<Time<Real>>,
    ready: Res<PipelinesReady>,
    store: Res<DiagnosticsStore>,
    mut measured: ResMut<Measured>,
    mut exit: MessageWriter<AppExit>,
) {
    if measured.reported {
        return;
    }
    let now = time.elapsed_secs();
    // The wait starts again while shaders are being compiled.
    let since = match measured.since {
        Some(since) if ready.ready() => since,
        _ => {
            measured.since = Some(now);
            measured.frames.clear();
            return;
        }
    };
    let timed = now - since - WARM_UP;
    if timed < 0.0 {
        return;
    }
    if timed < benchmark.seconds {
        measured.frames.push(time.delta_secs());
        return;
    }
    measured.reported = true;
    report(&measured.frames, &store);
    exit.write(AppExit::Success);
}

/// Logs the frames' times and the GPU's slowest passes, each pass averaged
/// over the last frames Bevy keeps of it.
fn report(frames: &[f32], store: &DiagnosticsStore) {
    let Some(times) = frame_times(frames) else {
        warn!("Noolith: benchmark: no frame was timed");
        return;
    };
    info!(
        "Noolith: benchmark: {} frames in {:.1} s, {:.1} a second; a frame took {:.2} ms \
         (half under {:.2}, 99% under {:.2}, the slowest {:.2})",
        times.frames,
        times.seconds,
        times.frames as f32 / times.seconds,
        times.mean,
        times.median,
        times.slow,
        times.slowest,
    );
    let mut passes: Vec<(&str, f64)> = store
        .iter()
        .filter_map(|diagnostic| {
            let pass = diagnostic
                .path()
                .as_str()
                .strip_prefix("render/")?
                .strip_suffix("/elapsed_gpu")?;
            Some((pass, diagnostic.average()?))
        })
        .collect();
    passes.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (pass, milliseconds) in passes.iter().take(PASSES) {
        info!("Noolith: benchmark: GPU {milliseconds:.3} ms in {pass}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_times() {
        assert_eq!(frame_times(&[]), None);
        // A hundred frames of 10 ms, one of them 50.
        let mut frames = vec![0.01; 100];
        frames[40] = 0.05;
        let times = frame_times(&frames).unwrap();
        assert_eq!(times.frames, 100);
        assert!((times.seconds - 1.04).abs() < 1e-4);
        assert!((times.mean - 10.4).abs() < 1e-3);
        assert!((times.median - 10.0).abs() < 1e-3);
        assert!((times.slow - 10.0).abs() < 1e-3);
        assert!((times.slowest - 50.0).abs() < 1e-3);
    }
}
