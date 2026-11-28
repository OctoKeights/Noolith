//! How fast a level is drawn on Monorok (`--benchmark <seconds>`): runs for
//! `WARM_UP` seconds after entering `AppState::Playing`, times every frame and
//! the game's own update systems for `seconds`, logs frame percentiles and
//! visible/ray-traced renderable counts, and quits. Port of `benchmark.rs`
//! (on `bevy-last`).

use monorok::EngineContext;

use crate::{AppState, log_info, log_warn};

/// Seconds a level runs before its frames are timed.
pub const WARM_UP: f32 = 5.0;

/// Minimum rendered `Playing` frames completed before `WARM_UP` begins so the
/// one-time GPU `BLAS` / PBR atlas build and initial grass/NPC batch uploads
/// never consume or skew the timed benchmark window.
const MIN_WARMUP_FRAMES: u32 = 30;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Benchmark {
    pub seconds: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameTimes {
    pub frames: usize,
    pub seconds: f32,
    pub mean: f32,
    pub median: f32,
    pub slow: f32,
    pub slowest: f32,
}

#[must_use]
pub fn frame_times(frames: &[f32]) -> Option<FrameTimes> {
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

#[derive(Debug, Default)]
pub struct BenchmarkState {
    warmup_frames: u32,
    last_gen: u64,
    stable_frames: u32,
    settled_elapsed: f32,
    frames: Vec<f32>,
    systems: Vec<f32>,
    reported: bool,
}

impl BenchmarkState {
    pub fn step(
        &mut self,
        benchmark: Benchmark,
        state: AppState,
        _elapsed: f32,
        frame_dt: f32,
        system_secs: f32,
        ctx: &mut EngineContext,
    ) {
        if self.reported {
            return;
        }
        if state != AppState::Playing {
            self.warmup_frames = 0;
            self.last_gen = 0;
            self.stable_frames = 0;
            self.settled_elapsed = 0.0;
            self.frames.clear();
            self.systems.clear();
            return;
        }
        let cur_gen = ctx.assets.topology_generation();
        if cur_gen == self.last_gen {
            self.stable_frames = self.stable_frames.saturating_add(1);
        } else {
            self.last_gen = cur_gen;
            self.stable_frames = 0;
        }
        self.warmup_frames = self.warmup_frames.saturating_add(1);
        if self.warmup_frames <= MIN_WARMUP_FRAMES
            || (self.settled_elapsed == 0.0 && self.stable_frames < 8)
        {
            return;
        }
        self.settled_elapsed += frame_dt;
        if self.settled_elapsed < WARM_UP {
            return;
        }
        self.frames.push(frame_dt);
        self.systems.push(system_secs);
        if self.settled_elapsed - WARM_UP < benchmark.seconds {
            return;
        }
        self.reported = true;
        match frame_times(&self.frames) {
            Some(times) => {
                log_info!(
                    "Noolith: benchmark: {} frames in {:.1} s, {:.1} a second; a frame took {:.2} ms \
                     (half under {:.2}, 99% under {:.2}, the slowest {:.2})",
                    times.frames,
                    times.seconds,
                    times.frames as f32 / times.seconds.max(1e-6),
                    times.mean,
                    times.median,
                    times.slow,
                    times.slowest,
                );
                let sys_sum: f32 = self.systems.iter().sum();
                let gt = ctx.live_overlay.gpu_timings;
                log_info!(
                    "Noolith: benchmark: the game's own systems took {:.2} ms of a frame \
                     (GPU {:.2} ms: rt {:.2}, denoise {:.2}, post {:.2}, ui {:.2})",
                    sys_sum / self.frames.len() as f32 * 1000.0,
                    gt.total_gpu_ms,
                    gt.primary_or_vis_ms,
                    gt.denoise_or_hiz_ms,
                    gt.post_or_shade_ms,
                    gt.ui_composite_ms,
                );
            }
            None => log_warn!("Noolith: benchmark: no frame was timed"),
        }
        let drawn = ctx
            .world
            .renderables
            .values()
            .iter()
            .filter(|r| r.visible && !r.culled)
            .count();
        let traced = ctx
            .world
            .renderables
            .values()
            .iter()
            .filter(|r| r.visible)
            .count();
        log_info!("Noolith: benchmark: {drawn} meshes drawn, {traced} traced");
        ctx.request_quit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_times() {
        assert_eq!(frame_times(&[]), None);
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
