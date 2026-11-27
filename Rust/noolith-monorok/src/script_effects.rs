//! Script-driven sounds (`sound_object`), particle effects (`particles_object`),
//! and `.ppe` post-process effectors (`level.add_pp_effector`, anomaly effectors)
//! on Monorok. Port of `FNoolithScriptEffects` (`NoolithScriptEffects.cpp` on
//! `unreal-last`) and `script_effects.rs` (on `bevy-last`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use monorok::{EngineContext, SceneEnvironment};
use noolith_data::game::post_process::PostProcessInfo;
use noolith_data::occlusion::SomMesh;
use noolith_data::particles::ParticleLibrary;
use noolith_game::particles::{
    ScriptParticleAction, ScriptParticles, exists as particle_exists, is_looped as particle_looped,
};
use noolith_game::script_sounds::ScriptSounds;
use noolith_script::engine::SoundPlay;
use noolith_script::game_host::GameClock;

use crate::environment::apply_post_settings;
use crate::shell::Shell;
use crate::sound::{PlaySound, SoundCategory, SoundFiles, SoundSystem};
use crate::{log_debug, log_trace, space};

/// Script `sound_object` handle board shared between LuaJIT's `Host` and
/// `SoundSystem`.
pub struct SoundBoard {
    pub(crate) sounds: RefCell<ScriptSounds<SoundPlay>>,
    clock: Rc<GameClock>,
    files: RefCell<Option<SoundFiles>>,
    pub(crate) stopped: RefCell<Vec<u32>>,
    pub(crate) retuned: RefCell<Vec<u32>>,
}

impl Default for SoundBoard {
    fn default() -> Self {
        Self::new(Rc::default())
    }
}

impl SoundBoard {
    #[must_use]
    pub fn new(clock: Rc<GameClock>) -> Self {
        Self {
            sounds: RefCell::default(),
            clock,
            files: RefCell::default(),
            stopped: RefCell::default(),
            retuned: RefCell::default(),
        }
    }

    #[must_use]
    pub fn now(&self) -> f64 {
        f64::from(self.clock.now()) / 1000.0
    }

    pub fn set_files(&self, files: Option<SoundFiles>) {
        *self.files.borrow_mut() = files;
    }

    fn seconds(&self, name: &str) -> Option<f32> {
        let files = self.files.borrow();
        let sound = files.as_ref()?.get(name)?;
        Some(sound.seconds() as f32)
    }

    pub fn start(&self, play: &SoundPlay) -> u32 {
        let names: Vec<String> = std::iter::once(play.name.clone())
            .chain(play.tails.iter().cloned())
            .collect();
        let now = self.now();
        let handle = self.sounds.borrow_mut().start(
            play.clone(),
            &names,
            play.looped,
            play.delay,
            now,
            |name| self.seconds(name),
        );
        if handle == 0 {
            log_debug!("Noolith: scripts: no sound {}", play.name);
        }
        handle
    }

    pub fn update(&self, handle: u32, play: &SoundPlay) {
        if self.sounds.borrow_mut().update(handle, play.clone()) {
            self.retuned.borrow_mut().push(handle);
        }
    }

    pub fn stop(&self, handle: u32) {
        if self.sounds.borrow_mut().stop(handle).is_some() {
            self.stopped.borrow_mut().push(handle);
        }
    }

    #[must_use]
    pub fn playing(&self, handle: u32) -> bool {
        self.sounds.borrow().playing(handle, self.now())
    }

    #[must_use]
    pub fn length_ms(&self, name: &str) -> u32 {
        self.seconds(name)
            .map_or(0, |seconds| (seconds * 1000.0) as u32)
    }

    pub fn clear(&self) {
        *self.sounds.borrow_mut() = ScriptSounds::default();
        self.stopped.borrow_mut().clear();
        self.retuned.borrow_mut().clear();
    }
}

/// Script `particles_object` handle board shared between LuaJIT's `Host` and
/// `particles.rs`.
#[derive(Default)]
pub struct ParticleBoard {
    particles: RefCell<ScriptParticles>,
    library: RefCell<Option<Arc<ParticleLibrary>>>,
}

impl ParticleBoard {
    pub fn set_library(&self, library: Option<Arc<ParticleLibrary>>) {
        *self.library.borrow_mut() = library;
    }

    pub fn start(&self, name: &str, position: [f32; 3]) -> u32 {
        let known = self
            .library
            .borrow()
            .as_deref()
            .is_some_and(|lib| particle_exists(lib, name));
        let handle = self.particles.borrow_mut().start(name, position, known);
        if handle == 0 && !name.is_empty() {
            log_debug!("Noolith: scripts: no particle effect {name}");
        }
        handle
    }

    pub fn move_to(&self, handle: u32, position: [f32; 3]) {
        self.particles.borrow_mut().move_to(handle, position);
    }

    pub fn stop(&self, handle: u32, deferred: bool) {
        self.particles.borrow_mut().stop(handle, deferred);
    }

    pub fn remove(&self, handle: u32) {
        self.particles.borrow_mut().remove(handle);
    }

    #[must_use]
    pub fn playing(&self, handle: u32) -> bool {
        self.particles.borrow().playing(handle)
    }

    #[must_use]
    pub fn looped(&self, name: &str) -> bool {
        self.library
            .borrow()
            .as_deref()
            .is_some_and(|lib| particle_looped(lib, name))
    }

    pub fn finished(&self, handle: u32) {
        self.particles.borrow_mut().finished(handle);
    }

    #[must_use]
    pub fn take_actions(&self) -> Vec<ScriptParticleAction> {
        self.particles.borrow_mut().take_actions()
    }

    pub fn clear(&self) {
        *self.particles.borrow_mut() = ScriptParticles::default();
    }
}

/// Combines script `.ppe` post-process effectors with anomaly zone `.ppe`
/// effectors.
#[must_use]
pub fn combine_post_process(a: &PostProcessInfo, b: &PostProcessInfo) -> PostProcessInfo {
    let mut out = a.clone();
    for i in 0..3 {
        out.color_base[i] = (a.color_base[i] + b.color_base[i] - 0.5).clamp(0.0, 2.0);
        out.color_add[i] = (a.color_add[i] + b.color_add[i]).clamp(-1.0, 1.0);
        out.color_gray[i] = 0.5 * (a.color_gray[i] + b.color_gray[i]);
    }
    out.gray = (a.gray + b.gray).clamp(0.0, 1.0);
    out.blur = (a.blur + b.blur).clamp(0.0, 1.0);
    out.duality_h += b.duality_h;
    out.duality_v += b.duality_v;
    out.noise_intensity = a.noise_intensity.max(b.noise_intensity);
    out.noise_grain = a.noise_grain.max(b.noise_grain);
    out.noise_fps = a.noise_fps.max(b.noise_fps);
    out
}

/// Maps active X-Ray `.ppe` post-process effectors (night-vision, radiation
/// grain, psi duality, blowout flash) onto Monorok's [`SceneEnvironment`]
/// cinematic post-processing parameters.
pub fn apply_post_effectors(
    script_info: Option<&PostProcessInfo>,
    anomaly_info: Option<&PostProcessInfo>,
    shell: &Shell,
    env: &mut SceneEnvironment,
) {
    apply_post_settings(shell, env);
    let combined = match (
        script_info.filter(|p| !p.is_identity(1e-4)),
        anomaly_info.filter(|p| !p.is_identity(1e-4)),
    ) {
        (Some(a), Some(b)) => Some(combine_post_process(a, b)),
        (Some(a), None) => Some(a.clone()),
        (None, Some(b)) => Some(b.clone()),
        (None, None) => None,
    };
    let Some(info) = combined else {
        return;
    };

    env.ppe_color_base =
        monorok::core::Vec3::new(info.color_base[0], info.color_base[1], info.color_base[2]);
    env.ppe_gray = info.gray.clamp(0.0, 1.0);
    env.ppe_color_gray =
        monorok::core::Vec3::new(info.color_gray[0], info.color_gray[1], info.color_gray[2]);
    env.ppe_color_add =
        monorok::core::Vec3::new(info.color_add[0], info.color_add[1], info.color_add[2]);
    env.ppe_duality = [info.duality_h, info.duality_v];
    env.ppe_noise = [
        info.noise_intensity.clamp(0.0, 1.0),
        info.noise_grain.max(1.0),
        info.noise_fps.max(1.0),
    ];
    env.ppe_blur = info.blur.clamp(0.0, 1.0);

    let add_luma = (info.color_add[0] + info.color_add[1] + info.color_add[2]) / 3.0;
    env.bloom_intensity =
        (env.bloom_intensity + add_luma.max(0.0) * 0.40 + info.blur * 0.18).clamp(0.0, 1.4);
    let duality = info.duality_h.hypot(info.duality_v);
    env.chromatic_aberration = (env.chromatic_aberration + duality * 0.12).clamp(0.0, 0.05);
}

/// Active script sound ownership bridge mapping `SoundBoard` handles to
/// `SoundSystem` owner IDs.
#[derive(Default)]
pub struct ScriptEffectRuntime {
    sound_owners: HashMap<u32, Vec<u64>>,
}

impl ScriptEffectRuntime {
    pub fn clear(&mut self, sound_sys: &mut SoundSystem, ctx: &mut EngineContext) {
        for (_, owners) in self.sound_owners.drain() {
            for owner in owners {
                sound_sys.stop_owner(owner, ctx);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step_sounds(
        &mut self,
        board: &SoundBoard,
        game_dir: &Path,
        som: Option<&SomMesh>,
        listener: monorok::core::Vec3,
        shell: &Shell,
        sound_sys: &mut SoundSystem,
        ctx: &mut EngineContext,
    ) {
        let place = |play: &SoundPlay| {
            play.positioned
                .then(|| space::from_xray_position(play.position))
        };
        let distances = |play: &SoundPlay| {
            (play.max_distance > 0.0).then_some((play.min_distance, play.max_distance))
        };

        for handle in board.stopped.borrow_mut().drain(..) {
            if let Some(owners) = self.sound_owners.remove(&handle) {
                for owner in owners {
                    sound_sys.stop_owner(owner, ctx);
                }
            }
        }

        let mut sounds = board.sounds.borrow_mut();
        for handle in board.retuned.borrow_mut().drain(..) {
            let Some(sound) = sounds.get(handle) else {
                continue;
            };
            if let Some(owners) = self.sound_owners.get(&handle) {
                for &owner in owners {
                    sound_sys.retune_owner(
                        owner,
                        place(&sound.play),
                        sound.play.volume,
                        distances(&sound.play),
                        som,
                        listener,
                        shell,
                        ctx,
                    );
                }
            }
        }

        for due in sounds.due(board.now()) {
            let looped = due.play.looped && due.index == 0;
            let owner = looped.then(|| sound_sys.alloc_owner_id());
            if let Some(o) = owner {
                self.sound_owners.entry(due.handle).or_default().push(o);
            }
            log_trace!("Noolith: scripts play {}", due.name);
            let _ = sound_sys.play(
                game_dir,
                &PlaySound {
                    sound: due.name,
                    at: place(&due.play),
                    volume: due.play.volume,
                    pitch: due.play.frequency,
                    looped,
                    owner,
                    distances: distances(&due.play),
                    category: SoundCategory::Sfx,
                },
                som,
                listener,
                shell,
                ctx,
            );
        }

        let mut ended = Vec::new();
        self.sound_owners.retain(|&handle, owners| {
            if sounds.get(handle).is_some() {
                true
            } else {
                ended.extend(owners.iter().copied());
                false
            }
        });
        for owner in ended {
            sound_sys.stop_owner(owner, ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn identity_post_effector_leaves_environment_unchanged() {
        let shell = Shell::new(None, PathBuf::from("/tmp/noolith_ppe"));
        let mut baseline = SceneEnvironment::default();
        apply_post_settings(&shell, &mut baseline);

        let mut tested = baseline;
        let id = PostProcessInfo::default();
        apply_post_effectors(Some(&id), None, &shell, &mut tested);
        assert_eq!(tested, baseline);

        let nv = PostProcessInfo {
            color_add: [0.0, 0.35, 0.0],
            noise_intensity: 0.5,
            duality_h: 0.02,
            blur: 0.25,
            ..PostProcessInfo::default()
        };
        apply_post_effectors(Some(&nv), None, &shell, &mut tested);
        assert_eq!(
            tested.ppe_color_add,
            monorok::core::Vec3::new(0.0, 0.35, 0.0)
        );
        assert!((tested.ppe_noise[0] - 0.5).abs() < 1e-5);
        assert!((tested.ppe_duality[0] - 0.02).abs() < 1e-5);
        assert!((tested.ppe_blur - 0.25).abs() < 1e-5);
        assert!(tested.bloom_intensity > baseline.bloom_intensity);
        assert!(tested.chromatic_aberration > baseline.chromatic_aberration);

        apply_post_effectors(None, None, &shell, &mut tested);
        assert_eq!(tested, baseline);
    }
}
