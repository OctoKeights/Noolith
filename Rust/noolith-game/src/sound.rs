//! Game sounds for the front end to play: where a sound's file is, the
//! decoded sounds kept within a budget, how a 3D sound fades with distance,
//! and which footstep a surface gives. The plain part of
//! `UNoolithSoundSubsystem` (NoolithSound.cpp, on the `unreal-last` branch).
//!
//! The converter copies the games' .ogg files unchanged (sounds/...). They
//! are decoded when first played (`noolith_data::sound`), with the distance
//! range and volume X-Ray keeps in each file.
//!
//! Footsteps are the sounds of a pair of game materials in gamemtl.xr: the
//! actor's own (creatures\actor) and the surface's underfoot
//! (`CMaterialManager::update`), found as `CPHSimpleCharacter::
//! update_last_material` does. Running plays the pair's "breaking" sounds
//! when it has them.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use noolith_data::chunks::ByteReader;
use noolith_data::sound::{DecodedSound, decode_ogg, probe_ogg_file_duration};
use noolith_data::weather::WeatherSoundChannel;

use crate::environment::Dice;
use crate::player::Step;
use crate::surfaces::{Skip, Surfaces};

/// How much decoded sound is kept (bytes of samples): past it, the sounds
/// unused the longest that nothing is playing are let go.
const CACHE_BUDGET: usize = 256 * 1024 * 1024;

/// The file of a game sound under a converted game: "ambient\\night\\owl" or
/// "sounds/ambient/night/owl.ogg" is "sounds/ambient/night/owl.ogg".
pub fn sound_file(path: &str) -> String {
    let mut path = path.trim().to_lowercase().replace('\\', "/");
    if path.ends_with(".ogg") || path.ends_with(".wav") {
        path.truncate(path.len() - 4);
    }
    if !path.starts_with("sounds/") {
        path.insert_str(0, "sounds/");
    }
    path + ".ogg"
}

/// How loud a 3D sound is at a distance (m), from 1 within its minimum
/// distance to silence at its maximum: X-Ray's range, faded as Unreal's
/// "natural sound" attenuation did it, by 60 dB over the way (which is at
/// least a metre).
pub fn attenuation(distance: f32, min_distance: f32, max_distance: f32) -> f32 {
    let falloff = (max_distance - min_distance).max(1.0);
    let beyond = (distance - min_distance).max(0.0);
    if beyond >= falloff {
        return 0.0;
    }
    10f32.powf(beyond / falloff * -60.0 / 20.0)
}

struct Cached {
    sound: Arc<DecodedSound>,
    last_use: u64,
}

/// The decoded sounds, by file.
#[derive(Default)]
pub struct SoundCache {
    sounds: HashMap<PathBuf, Cached>,
    durations: HashMap<PathBuf, Option<f64>>,
    bytes: usize,
    clock: u64,
    /// Files that aren't there or aren't sounds, tried once.
    missing: HashSet<PathBuf>,
}

fn bytes_of(sound: &DecodedSound) -> usize {
    std::mem::size_of_val(sound.samples.as_slice())
}

impl SoundCache {
    /// Returns a sound's duration in seconds by probing only its `.ogg` header
    /// and final page `granulepos` when not yet decoded in memory.
    pub fn duration(&mut self, game: &Path, path: &str) -> Option<f64> {
        let file = game.join(sound_file(path));
        if let Some(&dur) = self.durations.get(&file) {
            return dur;
        }
        if let Some(cached) = self.sounds.get(&file) {
            let dur = Some(cached.sound.seconds());
            self.durations.insert(file, dur);
            return dur;
        }
        if self.missing.contains(&file) {
            return None;
        }
        let dur = probe_ogg_file_duration(&file).or_else(|| {
            let left = game.join(sound_file(&format!("{path}_l")));
            probe_ogg_file_duration(&left)
        });
        self.durations.insert(file, dur);
        dur
    }
    /// A game sound of a converted game (`ConvertedData/<game>`), decoded the
    /// first time. `Err` with why, the first time a sound can't be had; then
    /// `Ok(None)`.
    pub fn load(&mut self, game: &Path, path: &str) -> Result<Option<Arc<DecodedSound>>, String> {
        let file = game.join(sound_file(path));
        self.clock += 1;
        if let Some(cached) = self.sounds.get_mut(&file) {
            cached.last_use = self.clock;
            return Ok(Some(cached.sound.clone()));
        }
        if self.missing.contains(&file) {
            return Ok(None);
        }
        let decoded = std::fs::read(&file)
            .map_err(|_| "not found".to_owned())
            .and_then(|bytes| decode_ogg(&bytes).map_err(|error| error.to_string()));
        match decoded {
            Ok(sound) => Ok(Some(self.keep(file, sound))),
            Err(error) => {
                let problem = format!("sound {}: {error}", file.display());
                self.missing.insert(file);
                Err(problem)
            }
        }
    }

    /// Keeps a decoded sound, letting idle ones go if the budget is passed.
    fn keep(&mut self, file: PathBuf, sound: DecodedSound) -> Arc<DecodedSound> {
        self.trim(CACHE_BUDGET);
        let sound = Arc::new(sound);
        self.bytes += bytes_of(&sound);
        let cached = Cached {
            sound: sound.clone(),
            last_use: self.clock,
        };
        self.sounds.insert(file, cached);
        sound
    }

    /// Down to a budget: the sounds only the cache holds (not playing, held
    /// by no one) go, the longest unused first.
    fn trim(&mut self, budget: usize) {
        if self.bytes <= budget {
            return;
        }
        let mut idle: Vec<(u64, PathBuf)> = self
            .sounds
            .iter()
            .filter(|(_, cached)| Arc::strong_count(&cached.sound) == 1)
            .map(|(file, cached)| (cached.last_use, file.clone()))
            .collect();
        idle.sort();
        for (_, file) in idle {
            if self.bytes <= budget {
                break;
            }
            if let Some(cached) = self.sounds.remove(&file) {
                self.bytes -= bytes_of(&cached.sound);
            }
        }
    }
}

/// A footstep to play.
#[derive(Clone, Debug, PartialEq)]
pub struct FootstepSound {
    /// The game sound, such as "material\\actor\\step\\n_earth_1".
    pub sound: String,
    /// Before the player's Footstep volume.
    pub volume: f32,
    /// Where it is heard: 10 cm above the ground under the foot, in the
    /// converter's space (cm).
    pub at: [f32; 3],
}

/// The actor's footsteps: what was last underfoot and last played.
#[derive(Clone, Debug)]
pub struct Footsteps {
    last_sound: Option<usize>,
    last_material: Option<usize>,
    /// Underfoot the last time something was: kept while nothing is found.
    last_picked: Option<(Option<usize>, String)>,
    dice: Dice,
}

impl Default for Footsteps {
    fn default() -> Footsteps {
        Footsteps {
            last_sound: None,
            last_material: None,
            last_picked: None,
            dice: Dice::new(0x5741_4c4b),
        }
    }
}

impl Footsteps {
    /// A whole number below `count`, as `FMath::RandRange(0, count - 1)`.
    fn roll(&mut self, count: usize) -> usize {
        ((self.dice.roll() * count as f32) as usize).min(count.saturating_sub(1))
    }

    /// The footstep of a foot at `foot` (the converter's space, cm) on
    /// whatever surface is under it, and the surface's game material
    /// ("materials\\earth"; empty with no level surface below, now or
    /// before). `volume` is the step's own (a landing's is louder from
    /// higher).
    ///
    /// The surface is the first that isn't an invisible wall from half a
    /// metre above the foot to half a metre below, so wading gives water
    /// steps and walking through bushes bush steps. The sound is never the
    /// one played last on the same material (step_manager.cpp).
    pub fn step(
        &mut self,
        surfaces: &mut Surfaces,
        foot: [f32; 3],
        step: Step,
        volume: f32,
    ) -> (Option<FootstepSound>, String) {
        let (material, name, ground) =
            match surfaces.find_surface(foot, 50.0, 50.0, Skip::ActorObstacle) {
                Some(hit) => {
                    self.last_picked = Some((hit.material, hit.material_name.clone()));
                    (hit.material, hit.material_name, hit.ground_z)
                }
                None => match &self.last_picked {
                    Some((material, name)) => (*material, name.clone(), foot[2]),
                    None => return (None, String::new()),
                },
            };
        let Some(library) = surfaces.library() else {
            return (None, name);
        };
        let pair_with =
            |surface: Option<usize>| library.pair(library.index_of("creatures\\actor")?, surface?);
        let pair = pair_with(material)
            .filter(|pair| !pair.step_sounds.is_empty())
            .or_else(|| pair_with(library.index_of("default")));
        let Some(pair) = pair else {
            return (None, name);
        };
        let sounds = if step == Step::Run && !pair.breaking_sounds.is_empty() {
            &pair.breaking_sounds
        } else {
            &pair.step_sounds
        };
        if sounds.is_empty() {
            return (None, name);
        }
        let sounds = sounds.clone();
        let mut index = self.roll(sounds.len());
        if sounds.len() > 1 && material == self.last_material && Some(index) == self.last_sound {
            index = (index + 1 + self.roll(sounds.len() - 1)) % sounds.len();
        }
        self.last_sound = Some(index);
        self.last_material = material;
        let kind = match step {
            Step::Crouch => 0.5,
            Step::Land => 1.3,
            Step::Run => 1.15,
            Step::Walk => 1.0,
        };
        let footstep = FootstepSound {
            sound: sounds[index].clone(),
            volume: volume * kind,
            at: [foot[0], foot[1], ground + 10.0],
        };
        (Some(footstep), name)
    }
}

/// One of a level's static sounds (level.snd_static): a sound at a place,
/// looping for good or played and paused by turns, through the hours it is
/// active.
#[derive(Clone, Debug, PartialEq)]
pub struct StaticSound {
    pub sound: String,
    /// In X-Ray's space (m).
    pub position: [f32; 3],
    pub volume: f32,
    pub pitch: f32,
    /// ms of the game's day it is heard between; both 0 for always.
    pub active: [i32; 2],
    /// How long it plays each time, between these (ms); both 0 for the
    /// whole sound.
    pub play: [i32; 2],
    /// How long it pauses between, between these (ms); both 0 for a loop
    /// without end.
    pub pause: [i32; 2],
}

/// Reads level.snd_static: one chunk a sound, each holding chunk 0 with the
/// sound's name, its position, volume and frequency, and its active, play
/// and pause times. A sound that doesn't read is left out.
pub fn read_static_sounds(data: &[u8]) -> Vec<StaticSound> {
    ByteReader::new(data)
        .chunks_with_ids()
        .filter_map(|(_, chunk)| {
            let mut r = chunk.chunk(0)?;
            let sound = r.string_z();
            let position: [f32; 3] = r.get().ok()?;
            let volume = r.f32().ok()?;
            let frequency = r.f32().ok()?;
            let mut time = || r.u32().map(|ms| ms as i32);
            let times = [time(), time(), time(), time(), time(), time()];
            let [a0, a1, p0, p1, w0, w1] = times.map(Result::ok);
            Some(StaticSound {
                sound,
                position,
                volume,
                pitch: if frequency > 0.0 { frequency } else { 1.0 },
                active: [a0?, a1?],
                play: [p0?, p1?],
                pause: [w0?, w1?],
            })
        })
        .collect()
}

/// What to do with a static sound now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaticCommand {
    /// Start it, looping (until it is stopped) or once through.
    Start {
        index: usize,
        looped: bool,
    },
    Stop {
        index: usize,
    },
}

#[derive(Clone, Copy, Debug, Default)]
struct StaticState {
    next_time: f64,
    stop_time: f64,
}

/// A level's static sounds and when each plays: X-Ray's
/// `CLevelSoundManager` (`SStaticSound::Update`).
#[derive(Clone, Debug)]
pub struct StaticSounds {
    sounds: Vec<StaticSound>,
    states: Vec<StaticState>,
    dice: Dice,
}

impl StaticSounds {
    pub fn new(sounds: Vec<StaticSound>) -> StaticSounds {
        StaticSounds {
            states: vec![StaticState::default(); sounds.len()],
            sounds,
            dice: Dice::new(0x5354_4154),
        }
    }

    pub fn sounds(&self) -> &[StaticSound] {
        &self.sounds
    }

    /// Seconds between two times in ms, as `FMath::RandRange` picks a whole
    /// number of them.
    fn between(&mut self, [low, high]: [i32; 2]) -> f64 {
        let ms = if low >= high {
            low
        } else {
            let span = (high - low + 1) as f32;
            low + ((self.dice.roll() * span) as i32).min(high - low)
        };
        f64::from(ms) / 1000.0
    }

    /// A sound that was to start couldn't be played (its file is missing):
    /// a loop without end isn't tried again.
    pub fn failed(&mut self, index: usize, now: f64) {
        let Some(sound) = self.sounds.get(index) else {
            return;
        };
        if sound.pause == [0, 0] {
            self.states[index].next_time = now + 1.0e9;
            self.states[index].stop_time = now + 1.0e9;
        }
    }

    /// What to start and stop at a time (`now`, real seconds) of the game's
    /// day (`game_ms`). `playing` says whether a sound is being heard, and
    /// `seconds` how long one is (`None` if it is out of hearing or can't be
    /// had).
    pub fn update(
        &mut self,
        now: f64,
        game_ms: f32,
        playing: impl Fn(usize) -> bool,
        mut seconds: impl FnMut(usize, &str) -> Option<f64>,
    ) -> Vec<StaticCommand> {
        let mut commands = Vec::new();
        for index in 0..self.sounds.len() {
            let sound_active = self.sounds[index].active;
            let sound_pause = self.sounds[index].pause;
            let sound_play = self.sounds[index].play;
            let state = self.states[index];
            let is_playing = playing(index);
            let active = sound_active == [0, 0]
                || (game_ms >= sound_active[0] as f32 && game_ms < sound_active[1] as f32);
            if !active {
                if is_playing {
                    commands.push(StaticCommand::Stop { index });
                }
                continue;
            }
            if is_playing {
                if now >= state.stop_time {
                    commands.push(StaticCommand::Stop { index });
                }
                continue;
            }
            if now < state.next_time {
                continue;
            }
            if sound_pause == [0, 0] {
                // Looped for good: started again if it stops (out of
                // hearing), but no more than once a second.
                commands.push(StaticCommand::Start {
                    index,
                    looped: true,
                });
                self.states[index] = StaticState {
                    next_time: now + 1.0,
                    stop_time: f64::MAX,
                };
                continue;
            }
            let whole = sound_play == [0, 0];
            commands.push(StaticCommand::Start {
                index,
                looped: !whole,
            });
            self.states[index] = if whole {
                let length = seconds(index, &self.sounds[index].sound).unwrap_or(1.0);
                StaticState {
                    next_time: now + length + self.between(sound_pause),
                    stop_time: f64::MAX,
                }
            } else {
                let stop_time = now + self.between(sound_play);
                StaticState {
                    next_time: stop_time + self.between(sound_pause),
                    stop_time,
                }
            };
        }
        commands
    }
}

/// An ambient sound to play: one of a channel's sounds, somewhere round the
/// listener.
#[derive(Clone, Debug, PartialEq)]
pub struct AmbientPlay {
    pub sound: String,
    /// From the listener, level: metres along X-Ray's x and z.
    pub offset: [f32; 2],
}

/// The weather's ambient sounds: X-Ray's `CEnvAmbient`. Each channel of the
/// hour's ambient set plays a random one of its sounds at a random spot
/// round the listener, then waits a random time.
#[derive(Clone, Debug)]
pub struct AmbientSounds {
    name: String,
    channels: Vec<WeatherSoundChannel>,
    /// When each channel next plays.
    next: Vec<f64>,
    dice: Dice,
}

impl Default for AmbientSounds {
    fn default() -> AmbientSounds {
        AmbientSounds {
            name: String::new(),
            channels: Vec::new(),
            next: Vec::new(),
            dice: Dice::new(0x414d_4249),
        }
    }
}

impl AmbientSounds {
    /// Seconds between two times in ms, a whole number of them.
    fn between(&mut self, low: i32, high: i32) -> f64 {
        let ms = if low >= high {
            low
        } else {
            let span = (high - low + 1) as f32;
            low + ((self.dice.roll() * span) as i32).min(high - low)
        };
        f64::from(ms) / 1000.0
    }

    /// The sounds to play at a time (`now`, real seconds), in the ambient set
    /// the weather names. A new set's channels are asked of `channels`, and
    /// each plays its first sound after the first of its periods; then one
    /// every second period (or the first again, where it has no second), a
    /// second apart at least.
    pub fn update(
        &mut self,
        now: f64,
        ambient: &str,
        channels: impl FnOnce(&str) -> Vec<WeatherSoundChannel>,
    ) -> Vec<AmbientPlay> {
        if ambient != self.name {
            self.name = ambient.to_owned();
            self.channels = channels(ambient);
            self.next = (0..self.channels.len())
                .map(|index| {
                    let [first, last, _, _] = self.channels[index].period;
                    now + self.between(first, last)
                })
                .collect();
        }
        let mut plays = Vec::new();
        for index in 0..self.channels.len() {
            if now < self.next[index] || self.channels[index].sounds.is_empty() {
                continue;
            }
            let channel = self.channels[index].clone();
            let angle = self.dice.roll() * std::f32::consts::TAU;
            let away = channel.min_distance
                + (channel.max_distance - channel.min_distance) * self.dice.roll();
            let pick = ((self.dice.roll() * channel.sounds.len() as f32) as usize)
                .min(channel.sounds.len() - 1);
            plays.push(AmbientPlay {
                sound: channel.sounds[pick].clone(),
                offset: [angle.cos() * away, angle.sin() * away],
            });
            let [first, last, from, to] = channel.period;
            let wait = if from < to {
                self.between(from, to)
            } else {
                self.between(first, last)
            };
            self.next[index] = now + wait.max(1.0);
        }
        plays
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::game_materials::GameMaterialLibrary;
    use noolith_data::mesh::{Mesh, MeshMaterial, NmeshSection, NmeshVertex, write_nmesh};

    #[test]
    fn sounds_are_under_sounds() {
        assert_eq!(
            sound_file(" Ambient\\Night\\owl "),
            "sounds/ambient/night/owl.ogg"
        );
        assert_eq!(sound_file("sounds/a/b.ogg"), "sounds/a/b.ogg");
        assert_eq!(sound_file("a\\b.wav"), "sounds/a/b.ogg");
    }

    #[test]
    fn sounds_fade_between_their_distances() {
        assert_eq!(attenuation(0.5, 1.0, 21.0), 1.0);
        assert_eq!(attenuation(1.0, 1.0, 21.0), 1.0);
        // Halfway: 30 dB down.
        assert!((attenuation(11.0, 1.0, 21.0) - 10f32.powf(-1.5)).abs() < 1e-6);
        assert_eq!(attenuation(21.0, 1.0, 21.0), 0.0);
        assert_eq!(attenuation(50.0, 1.0, 21.0), 0.0);
        // A range of nothing still fades over a metre.
        assert!(attenuation(2.4, 2.0, 2.0) > 0.0);
        assert_eq!(attenuation(3.0, 2.0, 2.0), 0.0);
    }

    #[test]
    fn the_cache_lets_idle_sounds_go() {
        let sound = |seconds: usize| DecodedSound {
            channels: 1,
            sample_rate: 1000,
            samples: vec![0; seconds * 1000],
            ..DecodedSound::default()
        };
        let mut cache = SoundCache {
            clock: 1,
            ..SoundCache::default()
        };
        let playing = cache.keep("a".into(), sound(1));
        cache.clock = 2;
        cache.keep("b".into(), sound(2));
        cache.clock = 3;
        cache.keep("c".into(), sound(3));
        assert_eq!(cache.bytes, 12000);
        // Down to 9000 bytes: b, the longest unused that nothing holds, goes;
        // a is playing.
        cache.trim(9000);
        assert_eq!(cache.bytes, 8000);
        assert!(
            cache.sounds.contains_key(Path::new("a")) && !cache.sounds.contains_key(Path::new("b"))
        );
        cache.trim(1000);
        assert_eq!(cache.bytes, 2000);
        drop(playing);
        // A sound that isn't there is tried once.
        let nowhere = std::env::temp_dir().join("noolith-no-such-game");
        assert!(
            cache
                .load(&nowhere, "a\\b")
                .unwrap_err()
                .contains("not found")
        );
        assert_eq!(cache.load(&nowhere, "a\\b"), Ok(None));
    }

    fn chunk(id: u32, data: &[u8]) -> Vec<u8> {
        let mut out = id.to_le_bytes().to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    /// gamemtl.xr of the actor (id 1), earth (id 5), tin (id 7) and
    /// "default" (id 9), with the actor's steps on earth and on default.
    fn library() -> GameMaterialLibrary {
        let material = |index: u32, id: u32, name: &str| {
            let main = [&id.to_le_bytes()[..], name.as_bytes(), &[0]].concat();
            chunk(index, &chunk(0x1000, &main))
        };
        let materials = [
            material(0, 1, "creatures\\actor"),
            material(1, 5, "materials\\earth"),
            material(2, 7, "materials\\tin"),
            material(3, 9, "default"),
        ]
        .concat();
        let pair = |index: u32, other: u32, steps: &str, breaking: &str| {
            let main = [1u32, other, index, u32::MAX, 0]
                .iter()
                .flat_map(|value| value.to_le_bytes())
                .collect::<Vec<u8>>();
            let text = |text: &str| [text.as_bytes(), &[0]].concat();
            chunk(
                index,
                &[
                    chunk(0x1000, &main),
                    chunk(0x1002, &text(breaking)),
                    chunk(0x1003, &text(steps)),
                ]
                .concat(),
            )
        };
        let pairs = [
            pair(
                0,
                5,
                "step\\earth_1, step\\earth_2, step\\earth_3",
                "run\\earth_1",
            ),
            pair(1, 9, "step\\default_1", ""),
        ]
        .concat();
        let mut library = GameMaterialLibrary::default();
        library
            .load(&[chunk(0x1002, &materials), chunk(0x1003, &pairs)].concat())
            .unwrap();
        library
    }

    /// A collision cell: a square of earth at 1 m up and one of tin at 3 m,
    /// side by side.
    fn cell() -> Mesh {
        let mut mesh = Mesh::default();
        for (section, (x, z, id)) in [(0.0, 100.0, 5), (1000.0, 300.0, 7)]
            .into_iter()
            .enumerate()
        {
            let first = mesh.vertices.len() as u32;
            for (dx, dy) in [(0.0, 0.0), (1000.0, 0.0), (1000.0, 1000.0), (0.0, 1000.0)] {
                mesh.vertices.push(NmeshVertex {
                    position: [x + dx, dy, z],
                    ..NmeshVertex::default()
                });
            }
            mesh.indices
                .extend([first, first + 1, first + 2, first, first + 2, first + 3]);
            mesh.sections.push(NmeshSection {
                first_index: section as u32 * 6,
                index_count: 6,
                material_index: section as u32,
            });
            mesh.materials.push(MeshMaterial {
                shader: format!("gamemtl:{id}"),
                ..MeshMaterial::default()
            });
        }
        mesh
    }

    #[test]
    fn footsteps_are_the_surfaces() {
        let folder = std::env::temp_dir().join(format!("noolith-footsteps-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("collision_0_0.nmesh"), write_nmesh(&cell())).unwrap();
        let mut surfaces = Surfaces::with_library(&folder, Some(library()), Vec::new());
        let mut footsteps = Footsteps::default();

        // Nothing underfoot yet, and nothing before.
        let nowhere = footsteps.step(&mut surfaces, [-500.0, 500.0, 0.0], Step::Walk, 1.0);
        assert_eq!(nowhere, (None, String::new()));

        // On earth: its steps, never the same twice running, 10 cm above it.
        let mut last = String::new();
        for _ in 0..40 {
            let (step, material) =
                footsteps.step(&mut surfaces, [500.0, 500.0, 110.0], Step::Walk, 1.0);
            let step = step.unwrap();
            assert_eq!(material, "materials\\earth");
            assert!(step.sound.starts_with("step\\earth_") && step.sound != last);
            assert_eq!((step.at, step.volume), ([500.0, 500.0, 110.0], 1.0));
            last = step.sound;
        }
        // Running has the pair's breaking sounds, a little louder; crouching
        // its steps, quieter; a landing is louder.
        let (run, _) = footsteps.step(&mut surfaces, [500.0, 500.0, 110.0], Step::Run, 1.0);
        assert_eq!(
            run.unwrap(),
            FootstepSound {
                sound: "run\\earth_1".into(),
                volume: 1.15,
                at: [500.0, 500.0, 110.0],
            }
        );
        let (crouch, _) = footsteps.step(&mut surfaces, [500.0, 500.0, 110.0], Step::Crouch, 1.0);
        assert_eq!(crouch.unwrap().volume, 0.5);
        let (land, _) = footsteps.step(&mut surfaces, [500.0, 500.0, 110.0], Step::Land, 0.8);
        assert!((land.unwrap().volume - 1.04).abs() < 1e-6);

        // Tin has no steps of its own: the default's.
        let (tin, material) =
            footsteps.step(&mut surfaces, [1500.0, 500.0, 300.0], Step::Walk, 1.0);
        assert_eq!(material, "materials\\tin");
        assert_eq!(tin.unwrap().sound, "step\\default_1");
        // Off the level, the last surface stays underfoot, at the foot.
        let (off, material) = footsteps.step(&mut surfaces, [-500.0, 500.0, 40.0], Step::Walk, 1.0);
        assert_eq!(material, "materials\\tin");
        assert_eq!(off.unwrap().at, [-500.0, 500.0, 50.0]);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

#[cfg(test)]
mod static_sounds {
    use super::*;

    fn chunk(id: u32, data: &[u8]) -> Vec<u8> {
        let mut out = id.to_le_bytes().to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    fn record(
        name: &str,
        position: [f32; 3],
        volume: f32,
        frequency: f32,
        times: [u32; 6],
    ) -> Vec<u8> {
        let mut data = name.as_bytes().to_vec();
        data.push(0);
        for value in position.iter().chain(&[volume, frequency]) {
            data.extend(value.to_le_bytes());
        }
        for time in times {
            data.extend(time.to_le_bytes());
        }
        chunk(0, &data)
    }

    fn sound(active: [i32; 2], play: [i32; 2], pause: [i32; 2]) -> StaticSound {
        StaticSound {
            sound: "ambient_fire".into(),
            position: [0.0; 3],
            volume: 1.0,
            pitch: 1.0,
            active,
            play,
            pause,
        }
    }

    #[test]
    fn the_file_is_read() {
        let file = [
            chunk(
                0,
                &record("ambient_fire", [1.0, 2.0, 3.0], 0.5, 0.0, [0; 6]),
            ),
            chunk(1, &[1, 2, 3]),
            chunk(2, &record("x", [0.0; 3], 1.0, 1.0, [0; 6])[..20]),
            chunk(
                3,
                &record("ambient_owl", [4.0, 5.0, 6.0], 1.0, 1.5, [1, 2, 3, 4, 5, 6]),
            ),
        ]
        .concat();
        let sounds = read_static_sounds(&file);
        assert_eq!(sounds.len(), 2);
        assert_eq!(sounds[0].sound, "ambient_fire");
        assert_eq!(sounds[0].position, [1.0, 2.0, 3.0]);
        // No frequency is the sound's own pitch.
        assert_eq!((sounds[0].volume, sounds[0].pitch), (0.5, 1.0));
        assert_eq!(sounds[1].pitch, 1.5);
        assert_eq!(
            (sounds[1].active, sounds[1].play, sounds[1].pause),
            ([1, 2], [3, 4], [5, 6])
        );
        assert!(read_static_sounds(b"junk").is_empty());
    }

    #[test]
    fn a_loop_without_end_starts_and_is_started_again() {
        let mut sounds = StaticSounds::new(vec![sound([0, 0], [0, 0], [0, 0])]);
        let start = StaticCommand::Start {
            index: 0,
            looped: true,
        };
        assert_eq!(sounds.update(0.0, 0.0, |_| false, |_, _| None), [start]);
        assert!(sounds.update(0.5, 0.0, |_| true, |_, _| None).is_empty());
        // It stopped (out of hearing): again, but not within the second.
        assert!(sounds.update(0.9, 0.0, |_| false, |_, _| None).is_empty());
        assert_eq!(sounds.update(1.1, 0.0, |_| false, |_, _| None), [start]);
        // Its file is missing: not again.
        sounds.failed(0, 1.1);
        assert!(sounds.update(100.0, 0.0, |_| false, |_, _| None).is_empty());
    }

    #[test]
    fn a_sound_is_heard_in_its_hours() {
        // From 06:00 to 07:00.
        let mut sounds = StaticSounds::new(vec![sound([21_600_000, 25_200_000], [0, 0], [0, 0])]);
        assert!(sounds.update(0.0, 0.0, |_| false, |_, _| None).is_empty());
        assert_eq!(
            sounds
                .update(1.0, 21_600_000.0, |_| false, |_, _| None)
                .len(),
            1
        );
        assert!(
            sounds
                .update(2.0, 22_000_000.0, |_| true, |_, _| None)
                .is_empty()
        );
        assert_eq!(
            sounds.update(3.0, 25_200_000.0, |_| true, |_, _| None),
            [StaticCommand::Stop { index: 0 }]
        );
    }

    #[test]
    fn a_whole_sound_waits_its_length_and_its_pause() {
        // The whole sound (3 s), then a pause of 2 to 4 s.
        let mut sounds = StaticSounds::new(vec![sound([0, 0], [0, 0], [2000, 4000])]);
        let once = StaticCommand::Start {
            index: 0,
            looped: false,
        };
        assert_eq!(
            sounds.update(10.0, 0.0, |_| false, |_, _| Some(3.0)),
            [once]
        );
        assert!(
            sounds
                .update(14.9, 0.0, |_| false, |_, _| Some(3.0))
                .is_empty()
        );
        assert_eq!(
            sounds.update(17.1, 0.0, |_| false, |_, _| Some(3.0)),
            [once]
        );
    }

    #[test]
    fn a_timed_sound_loops_then_pauses() {
        // 5 s of it, looping, then 1 s of pause.
        let mut sounds = StaticSounds::new(vec![sound([0, 0], [5000, 5000], [1000, 1000])]);
        let looping = StaticCommand::Start {
            index: 0,
            looped: true,
        };
        assert_eq!(sounds.update(0.0, 0.0, |_| false, |_, _| None), [looping]);
        assert!(sounds.update(4.9, 0.0, |_| true, |_, _| None).is_empty());
        assert_eq!(
            sounds.update(5.0, 0.0, |_| true, |_, _| None),
            [StaticCommand::Stop { index: 0 }]
        );
        assert!(sounds.update(5.5, 0.0, |_| false, |_, _| None).is_empty());
        assert_eq!(sounds.update(6.0, 0.0, |_| false, |_, _| None), [looping]);
    }
}

#[cfg(test)]
mod ambient {
    use super::*;

    fn channel(sounds: &[&str], period: [i32; 4]) -> WeatherSoundChannel {
        WeatherSoundChannel {
            sounds: sounds.iter().map(|s| s.to_string()).collect(),
            min_distance: 10.0,
            max_distance: 50.0,
            period,
        }
    }

    #[test]
    fn channels_play_round_the_listener_by_their_periods() {
        let mut ambient = AmbientSounds::default();
        let set = || {
            vec![
                channel(&["owl", "wolf"], [2000, 2000, 5000, 5001]),
                channel(&[], [0; 4]),
            ]
        };
        // No set yet; then the set's first sound comes after its first period.
        assert!(
            ambient
                .update(0.0, "", |_| panic!("no set to ask for"))
                .is_empty()
        );
        assert!(ambient.update(10.0, "night", |_| set()).is_empty());
        assert!(
            ambient
                .update(11.9, "night", |_| panic!("asked twice"))
                .is_empty()
        );
        let plays = ambient.update(12.0, "night", |_| panic!("asked twice"));
        assert_eq!(plays.len(), 1);
        assert!(plays[0].sound == "owl" || plays[0].sound == "wolf");
        let away = plays[0].offset[0].hypot(plays[0].offset[1]);
        assert!((10.0..=50.0).contains(&away), "{away}");
        // Then one every second period.
        assert!(ambient.update(16.9, "night", |_| set()).is_empty());
        assert_eq!(ambient.update(17.01, "night", |_| set()).len(), 1);
        // Another set starts over.
        assert!(
            ambient
                .update(17.5, "day", |_| vec![channel(&["bird"], [0, 0, 0, 0])])
                .len()
                == 1
        );
        // With no second period the first is used, a second apart at least.
        assert!(ambient.update(18.4, "day", |_| set()).is_empty());
        assert_eq!(ambient.update(18.5, "day", |_| set())[0].sound, "bird");
    }

    #[test]
    fn sounds_are_spread_round_and_picked_among() {
        let mut ambient = AmbientSounds::default();
        let set = || vec![channel(&["a", "b", "c"], [0, 0, 1000, 1000])];
        let (mut names, mut left, mut right) = (std::collections::HashSet::new(), 0, 0);
        for second in 0..200 {
            for play in ambient.update(f64::from(second), "set", |_| set()) {
                names.insert(play.sound);
                if play.offset[0] < 0.0 {
                    left += 1;
                } else {
                    right += 1;
                }
            }
        }
        assert_eq!(names.len(), 3);
        assert!(left > 50 && right > 50, "{left} {right}");
    }
}
