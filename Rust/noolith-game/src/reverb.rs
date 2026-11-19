//! Reverb: the sound environment the listener is in, and its echo. The port
//! of the reverb of `UNoolithSoundSubsystem` (NoolithSound.cpp, on the
//! `unreal-last` branch): `GuessEnvironment` and what `UpdateReverb` set.
//!
//! X-Ray picks the environment (an EAX preset of senvironment.xr) from
//! level.snd_env where the level has one (`noolith_data::sound_environment`).
//! Most shipped levels have none: there the space round the listener is
//! judged from how far the level is above and around it.
//!
//! Unreal turned a preset into its own reverb effect. Bevy's audio has none,
//! so the reverb itself is here: [`Reverberator`], which every playing sound
//! goes through, set from the same preset values (`ReverbSettings`, OpenAL
//! EFX's). It is a Schroeder reverb as Freeverb builds one (eight damped
//! combs into four all-passes), behind the preset's delays: its decay time
//! sets how long the combs ring, its HF ratio their damping, its diffusion
//! the all-passes, and its gains how loud the early echo and the tail are.
//! It isn't Unreal's reverb sample for sample, but the same rooms from the
//! same numbers.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use noolith_data::sound_environment::ReverbSettings;

/// How far the listener looks for the level round it (cm): up, and level in
/// eight directions.
pub const CEILING_REACH: f32 = 3000.0;
pub const WALL_REACH: f32 = 4000.0;

/// The sound environment of a space, from how far the level is above the
/// listener and in eight level directions round it, in order (cm;
/// `f32::MAX` where there's nothing within reach). A roof close above and
/// walls all round is inside, and its size and shape pick the preset. Open
/// ground has none (as X-Ray), or a yard's echo when buildings are close.
pub fn guess_environment(ceiling: f32, walls: &[f32; 8]) -> Option<&'static str> {
    let near: Vec<f32> = walls.iter().copied().filter(|&d| d < 2500.0).collect();
    let roof = ceiling < 1200.0;
    if roof && near.len() >= 6 {
        let average = near.iter().sum::<f32>() / near.len() as f32;
        let across = |i: usize| walls[i].min(WALL_REACH) + walls[i + 4].min(WALL_REACH);
        let narrowest = (0..4).map(across).fold(f32::MAX, f32::min);
        let widest = (0..4).map(across).fold(0.0, f32::max);
        return Some(if narrowest < 500.0 && widest > 2000.0 {
            "long_corridor"
        } else if average < 300.0 {
            "room"
        } else if ceiling > 600.0 || average > 1000.0 {
            "plant"
        } else {
            "house"
        });
    }
    (near.len() >= 3).then_some("yard")
}

/// How loud the reverb is for the player's Reverb setting (0 to 2): Unreal's
/// effect at half the setting's volume.
pub fn level(strength: f32) -> f32 {
    (0.5 * strength.clamp(0.0, 2.0)).clamp(0.0, 1.0)
}

/// The reverb every sound is played through now, set by the game and read
/// by the sounds as they play (on the audio's thread).
#[derive(Debug, Default)]
pub struct SharedReverb {
    version: AtomicU64,
    now: Mutex<Option<(ReverbSettings, f32)>>,
}

impl SharedReverb {
    /// Sets the environment's preset and how loud it is, or none.
    pub fn set(&self, settings: Option<ReverbSettings>, level: f32) {
        let wanted = settings
            .filter(|settings| !settings.silent && level > 0.0)
            .map(|settings| (settings, level));
        if let Ok(mut now) = self.now.lock()
            && *now != wanted
        {
            *now = wanted;
            self.version.fetch_add(1, Ordering::Release);
        }
    }

    /// Counts the changes: a sound asks for the preset again when it moves.
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    pub fn get(&self) -> Option<(ReverbSettings, f32)> {
        self.now.lock().ok().and_then(|now| *now)
    }
}

/// Freeverb's delays, in samples at 44.1 kHz, and how much longer the second
/// channel's are.
const COMBS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASSES: [usize; 4] = [556, 441, 341, 225];
const SPREAD: usize = 23;
/// The longest the preset's delays together are (s): 0.3 and 0.1.
const LONGEST_DELAY: f32 = 0.4;

#[derive(Clone, Debug)]
struct Delay {
    line: Vec<f32>,
    at: usize,
}

impl Delay {
    fn new(length: usize) -> Delay {
        Delay {
            line: vec![0.0; length.max(1)],
            at: 0,
        }
    }

    /// What went in `back` samples ago.
    fn tap(&self, back: usize) -> f32 {
        let length = self.line.len();
        self.line[(self.at + length - back.min(length - 1)) % length]
    }

    fn push(&mut self, sample: f32) {
        self.line[self.at] = sample;
        self.at = (self.at + 1) % self.line.len();
    }

    /// What went in a whole line ago: the sample about to be written over.
    fn oldest(&self) -> f32 {
        self.line[self.at]
    }
}

/// The reverb of one channel of one playing sound.
#[derive(Clone, Debug)]
pub struct Reverberator {
    sample_rate: f32,
    combs: Vec<(Delay, f32)>,
    allpasses: Vec<Delay>,
    predelay: Delay,
    /// The tail's tone filter.
    low: f32,
    active: bool,
    feedback: [f32; 8],
    damping: f32,
    diffusion: f32,
    early_tap: usize,
    late_tap: usize,
    early_gain: f32,
    late_gain: f32,
    gain_hf: f32,
    tail: f32,
}

impl Reverberator {
    /// A reverb for a channel (0 or 1) of a sound at a sample rate, with no
    /// environment yet.
    pub fn new(sample_rate: u32, channel: usize) -> Reverberator {
        let rate = sample_rate.max(8000) as f32;
        let scaled = |samples: usize| {
            ((samples + SPREAD * (channel % 2)) as f32 * rate / 44100.0).round() as usize
        };
        Reverberator {
            sample_rate: rate,
            combs: COMBS
                .iter()
                .map(|&samples| (Delay::new(scaled(samples)), 0.0))
                .collect(),
            allpasses: ALLPASSES
                .iter()
                .map(|&samples| Delay::new(scaled(samples)))
                .collect(),
            predelay: Delay::new((LONGEST_DELAY * rate) as usize + 2),
            low: 0.0,
            active: false,
            feedback: [0.0; 8],
            damping: 0.0,
            diffusion: 0.5,
            early_tap: 1,
            late_tap: 1,
            early_gain: 0.0,
            late_gain: 0.0,
            gain_hf: 1.0,
            tail: 0.0,
        }
    }

    /// Sets the environment: its preset and how loud its reverb is, or none.
    /// What still rings goes on ringing by the new numbers.
    pub fn set(&mut self, environment: Option<(ReverbSettings, f32)>) {
        let Some((settings, level)) = environment.filter(|(settings, _)| !settings.silent) else {
            self.active = false;
            self.tail = 0.0;
            return;
        };
        self.active = true;
        let decay = settings.decay_time.clamp(0.1, 20.0);
        let mut ring = 0.0;
        for (index, (delay, _)) in self.combs.iter().enumerate() {
            // Down 60 dB after the decay time.
            let seconds = delay.line.len() as f32 / self.sample_rate;
            self.feedback[index] = 10f32.powf(-3.0 * seconds / decay).min(0.98);
            ring += self.feedback[index] * self.feedback[index];
        }
        // The highs die sooner the lower the HF ratio.
        self.damping = 0.1 + 0.4 * (1.0 - settings.decay_hf_ratio.clamp(0.1, 1.0));
        self.diffusion = 0.3 + 0.4 * settings.diffusion.clamp(0.0, 1.0);
        let samples = |seconds: f32| ((seconds * self.sample_rate) as usize).max(1);
        self.early_tap = samples(settings.reflections_delay);
        self.late_tap = samples(settings.reflections_delay + settings.late_delay);
        // The combs' ringing has as much energy as what goes in, before the
        // preset's gains.
        let even = (8.0 * (1.0 - ring / 8.0)).sqrt() / 8.0;
        let wet = level * settings.gain;
        self.early_gain = wet * settings.reflections_gain;
        self.late_gain = wet * settings.late_gain * even;
        self.gain_hf = settings.gain_hf.clamp(0.0, 1.0);
        self.tail = decay + settings.reflections_delay + settings.late_delay;
    }

    /// How long the reverb rings on after a sound ends (s): none without an
    /// environment.
    pub fn tail_seconds(&self) -> f32 {
        self.tail
    }

    /// A sample through the reverb: the sample itself, and its echo.
    pub fn process(&mut self, dry: f32) -> f32 {
        if !self.active {
            return dry;
        }
        let early = self.predelay.tap(self.early_tap);
        let late = self.predelay.tap(self.late_tap);
        self.predelay.push(dry);
        let mut tail = 0.0;
        for (index, (delay, store)) in self.combs.iter_mut().enumerate() {
            let out = delay.oldest();
            *store = out * (1.0 - self.damping) + *store * self.damping;
            delay.push(late + *store * self.feedback[index]);
            tail += out;
        }
        for delay in &mut self.allpasses {
            let out = delay.oldest();
            let into = tail + out * self.diffusion;
            delay.push(into);
            tail = out - into * self.diffusion;
        }
        // The preset's HF gain: the highs of the echo turned down.
        let wet = early * self.early_gain + tail * self.late_gain;
        self.low += 0.35 * (wet - self.low);
        dry + self.low + (wet - self.low) * self.gain_hf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAR: f32 = f32::MAX;

    #[test]
    fn spaces_are_told_apart() {
        // Open ground, and open ground by buildings.
        assert_eq!(guess_environment(FAR, &[FAR; 8]), None);
        let mut walls = [FAR; 8];
        walls[..3].fill(800.0);
        assert_eq!(guess_environment(FAR, &walls), Some("yard"));
        // Under a roof without walls is still outside.
        assert_eq!(guess_environment(300.0, &walls), Some("yard"));
        // Rooms by their size.
        assert_eq!(guess_environment(280.0, &[200.0; 8]), Some("room"));
        assert_eq!(guess_environment(300.0, &[500.0; 8]), Some("house"));
        assert_eq!(guess_environment(900.0, &[500.0; 8]), Some("plant"));
        assert_eq!(guess_environment(400.0, &[1500.0; 8]), Some("plant"));
        // Narrow one way and long the other.
        let corridor = [3000.0, 300.0, 150.0, 300.0, 3000.0, 300.0, 150.0, 300.0];
        assert_eq!(guess_environment(300.0, &corridor), Some("long_corridor"));
    }

    fn preset(decay_time: f32) -> ReverbSettings {
        ReverbSettings {
            density: 1.0,
            diffusion: 1.0,
            gain: 0.32,
            gain_hf: 0.89,
            decay_time,
            decay_hf_ratio: 0.83,
            reflections_gain: 0.05,
            reflections_delay: 0.007,
            late_gain: 1.26,
            late_delay: 0.011,
            air_absorption_gain_hf: 0.994,
            room_rolloff_factor: 0.0,
            silent: false,
        }
    }

    /// The energy of a click's echo in each tenth of a second.
    fn echo(reverb: &mut Reverberator, seconds: f32) -> Vec<f32> {
        let tenth = 4410;
        (0..(seconds * 10.0) as usize)
            .map(|window| {
                (0..tenth)
                    .map(|sample| {
                        let dry = if window == 0 && sample == 0 { 1.0 } else { 0.0 };
                        let wet = reverb.process(dry) - dry;
                        wet * wet
                    })
                    .sum()
            })
            .collect()
    }

    #[test]
    fn no_environment_is_no_reverb() {
        let mut reverb = Reverberator::new(44100, 0);
        assert_eq!(reverb.process(0.5), 0.5);
        assert_eq!(reverb.tail_seconds(), 0.0);
        let mut silent = preset(1.5);
        silent.silent = true;
        reverb.set(Some((silent, 1.0)));
        assert_eq!(reverb.process(0.25), 0.25);
    }

    #[test]
    fn the_echo_dies_away_in_the_decay_time() {
        let mut reverb = Reverberator::new(44100, 0);
        reverb.set(Some((preset(1.0), 0.5)));
        assert!((reverb.tail_seconds() - 1.018).abs() < 1e-4);
        let energy = echo(&mut reverb, 2.0);
        // It rings on, quieter and quieter: 60 dB down after the second.
        let start: f32 = energy[..2].iter().sum();
        assert!(start > 1e-4, "{start}");
        assert!(energy[2] < energy[0] && energy[5] < energy[2]);
        let after = energy[10] / energy[0].max(energy[1]);
        assert!(after < 1e-4 && after > 1e-9, "{after}");
        // A longer decay rings longer.
        let mut hall = Reverberator::new(44100, 0);
        hall.set(Some((preset(4.0), 0.5)));
        let long = echo(&mut hall, 2.0);
        assert!(long[10] / long[1] > 100.0 * after);
    }

    #[test]
    fn the_echo_is_about_as_loud_as_the_preset_says() {
        // The tail's energy is the click's times (level x gain x late gain)^2.
        let mut reverb = Reverberator::new(44100, 0);
        reverb.set(Some((preset(1.5), 1.0)));
        let energy: f32 = echo(&mut reverb, 4.0).iter().sum();
        let wanted = (0.32f32 * 1.26).powi(2);
        assert!(
            energy > wanted * 0.2 && energy < wanted * 3.0,
            "{energy} {wanted}"
        );
        // Half the level is a quarter of the energy.
        let mut quiet = Reverberator::new(44100, 0);
        quiet.set(Some((preset(1.5), 0.5)));
        let half: f32 = echo(&mut quiet, 4.0).iter().sum();
        assert!((half / energy - 0.25).abs() < 0.01);
    }

    #[test]
    fn it_stays_steady_and_differs_between_the_ears() {
        // A long loud noise through the longest hall doesn't run away.
        let mut left = Reverberator::new(48000, 0);
        let mut right = Reverberator::new(48000, 1);
        let hall = Some((preset(20.0), 1.0));
        left.set(hall);
        right.set(hall);
        let (mut seed, mut peak, mut apart) = (1u32, 0.0f32, 0.0f32);
        for _ in 0..480_000 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let dry = (seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0;
            let (l, r) = (left.process(dry), right.process(dry));
            peak = peak.max(l.abs());
            apart = apart.max((l - r).abs());
        }
        assert!(peak < 8.0, "{peak}");
        assert!(apart > 0.01);
    }

    #[test]
    fn the_shared_reverb_counts_its_changes() {
        let shared = SharedReverb::default();
        assert_eq!((shared.version(), shared.get()), (0, None));
        shared.set(Some(preset(1.0)), 0.5);
        assert_eq!(shared.version(), 1);
        assert_eq!(shared.get(), Some((preset(1.0), 0.5)));
        shared.set(Some(preset(1.0)), 0.5);
        assert_eq!(shared.version(), 1);
        // No level, or the "identity" preset, is no reverb.
        shared.set(Some(preset(1.0)), 0.0);
        assert_eq!((shared.version(), shared.get()), (2, None));
        assert_eq!(level(1.0), 0.5);
        assert_eq!(level(5.0), 1.0);
        assert_eq!(level(-1.0), 0.0);
    }
}
