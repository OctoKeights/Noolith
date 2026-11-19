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

use noolith_data::sound::{DecodedSound, decode_ogg};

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
    bytes: usize,
    clock: u64,
    /// Files that aren't there or aren't sounds, tried once.
    missing: HashSet<PathBuf>,
}

fn bytes_of(sound: &DecodedSound) -> usize {
    std::mem::size_of_val(sound.samples.as_slice())
}

impl SoundCache {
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
