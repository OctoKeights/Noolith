//! What the game's scripts play: their sounds (`sound_object`) and their
//! post-process effectors over the picture. The port of Unreal's
//! `FNoolithScriptEffects` (NoolithScriptEffects.cpp, on the `unreal-last`
//! branch), its sounds' part, and of `SetScriptPostProcess`
//! (NoolithEnvironment.cpp) with the frame of the effectors that
//! NoolithGameUi.cpp ran.
//!
//! A sound's parts, when each starts and whether it still plays, are the
//! core's (`noolith_game::script_sounds`); the engine's host (scripts.rs)
//! starts, changes and stops them there and answers for them at once. Here
//! the parts whose turn has come play, each a sound that belongs to an entity
//! of its own, which goes when it's stopped; a changed sound is retuned.
//! A positioned sound plays where it is, unless its file is stereo (X-Ray's
//! `ref_sound` plays those 2D); a stopped one stops at once, where X-Ray
//! fades a deferred stop out.
//!
//! The effectors are the engine's (`level.add_pp_effector`, the night
//! vision): their sum each frame is X-Ray's combine over the picture (a
//! full-screen pass, `shaders/script_post.wesl`, after the tone mapping):
//! double vision, grey, a colour's gain and offset, and noise. Their blur and
//! colour maps aren't drawn.
//!
//! `ParticleBoard` and `play_particles` bridge Lua's `particles_object`
//! handles to `particles/mod.rs`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use bevy::asset::embedded_asset;
use bevy::core_pipeline::Core3dSystems;
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::BoxedSystem;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use bevy::shader::ShaderRef;

use noolith_data::game::post_process::PostProcessInfo;
use noolith_data::particles::ParticleLibrary;
use noolith_game::particles::{
    ScriptParticleAction, ScriptParticles, exists as particle_exists, is_looped as particle_looped,
};
use noolith_game::script_sounds::ScriptSounds;
use noolith_script::engine::SoundPlay;
use noolith_script::game_host::GameClock;

use crate::level::LevelPart;
use crate::particles::{PlayParticles, ScriptParticleFinished, StopParticles};
use crate::scripts::{Scripts, ScriptsFrame};
use crate::sound::{PlaySound, RetuneSound, SoundFiles};
use crate::{AppState, space};

/// The scripts' sounds, as the engine's host has them.
pub struct SoundBoard {
    sounds: RefCell<ScriptSounds<SoundPlay>>,
    clock: Rc<GameClock>,
    files: RefCell<Option<SoundFiles>>,
    /// Stopped and changed since the last frame.
    stopped: RefCell<Vec<u32>>,
    retuned: RefCell<Vec<u32>>,
}

impl Default for SoundBoard {
    fn default() -> SoundBoard {
        SoundBoard::new(Rc::default())
    }
}

impl SoundBoard {
    pub fn new(clock: Rc<GameClock>) -> SoundBoard {
        SoundBoard {
            sounds: RefCell::default(),
            clock,
            files: RefCell::default(),
            stopped: RefCell::default(),
            retuned: RefCell::default(),
        }
    }

    /// The scripts' clock (s).
    fn now(&self) -> f64 {
        f64::from(self.clock.now()) / 1000.0
    }

    /// The game's sounds, once the level's are there.
    pub fn set_files(&self, files: Option<SoundFiles>) {
        *self.files.borrow_mut() = files;
    }

    /// A sound's seconds, if it is there.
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
            debug!("Noolith: scripts: no sound {}", play.name);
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

    pub fn playing(&self, handle: u32) -> bool {
        self.sounds.borrow().playing(handle, self.now())
    }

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

/// The scripts' particle effects (`particles_object`), as the engine's host has
/// them (`FNoolithScriptEffects`, `NoolithScriptEffects.cpp`).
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
            debug!("Noolith: scripts: no particle effect {name}");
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

    pub fn playing(&self, handle: u32) -> bool {
        self.particles.borrow().playing(handle)
    }

    pub fn looped(&self, name: &str) -> bool {
        self.library
            .borrow()
            .as_deref()
            .is_some_and(|lib| particle_looped(lib, name))
    }

    pub fn finished(&self, handle: u32) {
        self.particles.borrow_mut().finished(handle);
    }

    pub fn take_actions(&self) -> Vec<ScriptParticleAction> {
        self.particles.borrow_mut().take_actions()
    }

    pub fn clear(&self) {
        *self.particles.borrow_mut() = ScriptParticles::default();
    }
}

/// The scripts' effectors over the level's camera: X-Ray's combine, as the
/// shader has it.
#[derive(Component, ExtractComponent, Clone, Copy, Debug, Default, ShaderType)]
#[extract_app(RenderApp)]
pub struct ScriptPost {
    base: Vec3,
    gray: f32,
    gray_weights: Vec3,
    noise_intensity: f32,
    add: Vec3,
    noise_grain: f32,
    duality: Vec2,
    noise_frame: f32,
    _pad: f32,
}

impl FullscreenMaterial for ScriptPost {
    fn fragment_shader() -> ShaderRef {
        "embedded://noolith_bevy/shaders/script_post.wesl".into()
    }

    /// Over the tone-mapped picture, as X-Ray's combine is.
    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(Core3dSystems::PostProcess).after(tonemapping)
    }
}

impl ScriptPost {
    /// The effectors' sum now; its noise changes `noise_fps` times a second.
    fn of(info: &PostProcessInfo, seconds: f32) -> ScriptPost {
        ScriptPost {
            base: Vec3::from_array(info.color_base),
            gray: info.gray.clamp(0.0, 1.0),
            gray_weights: Vec3::from_array(info.color_gray),
            noise_intensity: info.noise_intensity.clamp(0.0, 1.0),
            add: Vec3::from_array(info.color_add),
            noise_grain: info.noise_grain.max(1.0),
            duality: Vec2::new(info.duality_h, info.duality_v),
            noise_frame: (seconds * info.noise_fps.max(1.0)).floor(),
            _pad: 0.0,
        }
    }
}

pub struct ScriptEffectsPlugin;

impl Plugin for ScriptEffectsPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/script_post.wesl");
        app.add_plugins(FullscreenMaterialPlugin::<ScriptPost>::default())
            .init_resource::<SoundOwners>()
            .init_resource::<ParticleOwners>()
            .add_systems(
                OnExit(AppState::Playing),
                |mut sounds: ResMut<SoundOwners>, mut particles: ResMut<ParticleOwners>| {
                    sounds.0.clear();
                    particles.0.clear();
                },
            )
            .add_systems(
                Update,
                (play_sounds, play_particles, post_process)
                    .after(ScriptsFrame)
                    .run_if(in_state(AppState::Playing)),
            );
    }
}

/// The entities each of the scripts' sounds plays from, by its handle. A level's
/// go with it (as its scripts' handles start again on the next).
#[derive(Resource, Default)]
struct SoundOwners(HashMap<u32, Vec<Entity>>);

/// The entity each of the scripts' `particles_object`s plays on, by handle.
#[derive(Resource, Default)]
struct ParticleOwners(HashMap<u32, Entity>);

/// The scripts' sounds this frame (`Tick`): the stopped go, the changed are
/// retuned, and the parts whose turn has come play.
fn play_sounds(
    mut commands: Commands,
    scripts: Option<NonSend<Scripts>>,
    mut owners: ResMut<SoundOwners>,
    mut plays: MessageWriter<PlaySound>,
    mut retunes: MessageWriter<RetuneSound>,
) {
    let Some(scripts) = scripts else { return };
    let owners = &mut owners.0;
    let board = scripts.sound_board();
    let place = |play: &SoundPlay| {
        play.positioned
            .then(|| space::xray_direction(play.position))
    };
    let distances = |play: &SoundPlay| {
        (play.max_distance > 0.0).then_some((play.min_distance, play.max_distance))
    };
    for handle in board.stopped.borrow_mut().drain(..) {
        for owner in owners.remove(&handle).into_iter().flatten() {
            commands.entity(owner).try_despawn();
        }
    }
    let mut sounds = board.sounds.borrow_mut();
    for handle in board.retuned.borrow_mut().drain(..) {
        let Some(sound) = sounds.get(handle) else {
            continue;
        };
        for &owner in owners.get(&handle).into_iter().flatten() {
            retunes.write(RetuneSound {
                owner,
                at: place(&sound.play),
                volume: sound.play.volume,
                pitch: sound.play.frequency,
                distances: distances(&sound.play),
            });
        }
    }
    for due in sounds.due(board.now()) {
        // A stereo file plays 2D, wherever it was asked for.
        let stereo = board
            .files
            .borrow()
            .as_ref()
            .and_then(|files| files.get(&due.name))
            .is_some_and(|sound| sound.channels > 1);
        let owner = commands.spawn(DespawnOnExit(AppState::Playing)).id();
        owners.entry(due.handle).or_default().push(owner);
        trace!("Noolith: scripts play {}", due.name);
        plays.write(PlaySound {
            sound: due.name,
            at: place(&due.play).filter(|_| !stereo),
            volume: due.play.volume,
            pitch: due.play.frequency,
            looped: due.play.looped && due.index == 0,
            parent: Some(owner),
            distances: distances(&due.play),
        });
    }
    // The sounds that have ended.
    owners.retain(|&handle, parts| {
        if sounds.get(handle).is_some() {
            return true;
        }
        for &owner in parts.iter() {
            commands.entity(owner).try_despawn();
        }
        false
    });
}

/// Reconciles `particles_object` script commands with ECS particle entities.
fn play_particles(
    mut commands: Commands,
    scripts: Option<NonSend<Scripts>>,
    mut owners: ResMut<ParticleOwners>,
    mut finished: MessageReader<ScriptParticleFinished>,
    mut plays: MessageWriter<PlayParticles>,
    mut stops: MessageWriter<StopParticles>,
    mut transforms: Query<&mut Transform>,
) {
    let Some(scripts) = scripts else {
        finished.clear();
        return;
    };
    let board = scripts.particle_board();
    for ScriptParticleFinished(handle) in finished.read().copied() {
        board.finished(handle);
        owners.0.remove(&handle);
    }
    for action in board.take_actions() {
        match action {
            ScriptParticleAction::Start {
                handle,
                name,
                position,
            } => {
                let place = Transform::from_translation(space::from_xray_position(position));
                let owner = commands
                    .spawn((place, DespawnOnExit(AppState::Playing)))
                    .id();
                owners.0.insert(handle, owner);
                plays.write(PlayParticles {
                    effect: name,
                    transform: place,
                    keep: false,
                    follow: None,
                    entity: Some(owner),
                    script_handle: Some(handle),
                });
            }
            ScriptParticleAction::Move { handle, position } => {
                if let Some(&owner) = owners.0.get(&handle) {
                    let at = space::from_xray_position(position);
                    if let Ok(mut transform) = transforms.get_mut(owner) {
                        transform.translation = at;
                    } else {
                        commands
                            .entity(owner)
                            .try_insert(Transform::from_translation(at));
                    }
                }
            }
            ScriptParticleAction::Stop { handle, deferred } => {
                if let Some(owner) = owners.0.remove(&handle) {
                    stops.write(StopParticles {
                        entity: owner,
                        deferred,
                    });
                }
            }
            ScriptParticleAction::Remove { handle } => {
                if let Some(owner) = owners.0.remove(&handle) {
                    stops.write(StopParticles {
                        entity: owner,
                        deferred: false,
                    });
                }
            }
        }
    }
}

/// The level's camera.
type LevelCamera = (With<Camera3d>, With<LevelPart>);

fn combine_post_process(a: &PostProcessInfo, b: &PostProcessInfo) -> PostProcessInfo {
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

/// A frame of the scripts' and anomalies' effectors: their sum over the level's
/// camera, or nothing while there are none.
fn post_process(
    mut commands: Commands,
    time: Res<Time>,
    scripts: Option<NonSend<Scripts>>,
    anomaly_fx: Option<Res<crate::anomalies::AnomalyCameraFx>>,
    cameras: Query<(Entity, Option<&ScriptPost>), LevelCamera>,
    mut shown: Local<bool>,
) {
    let Ok((camera, on)) = cameras.single() else {
        return;
    };
    let script_info = scripts
        .map(|scripts| scripts.engine.update_post_effectors(time.delta_secs()))
        .filter(|info| !info.is_identity(1e-4));
    let anom_info = anomaly_fx.and_then(|fx| fx.post_process.clone());
    let info = match (&script_info, &anom_info) {
        (Some(a), Some(b)) => Some(combine_post_process(a, b)),
        (Some(a), None) => Some(a.clone()),
        (None, Some(b)) => Some(b.clone()),
        (None, None) => None,
    };
    match info.filter(|info| !info.is_identity(1e-4)) {
        Some(info) => {
            if !*shown {
                debug!("Noolith: the scripts' post-process effectors are on");
                *shown = true;
            }
            commands
                .entity(camera)
                .insert(ScriptPost::of(&info, time.elapsed_secs()));
        }
        None => {
            if on.is_some() {
                commands.entity(camera).remove::<ScriptPost>();
                *shown = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_effector_changes_nothing() {
        let post = ScriptPost::of(&PostProcessInfo::default(), 0.0);
        // The picture times 0.5 times 2, nothing added or greyed.
        assert_eq!(post.base * 2.0, Vec3::ONE);
        assert_eq!(post.add, Vec3::ZERO);
        assert_eq!(post.gray, 0.0);
        assert_eq!(post.duality, Vec2::ZERO);
    }

    #[test]
    fn the_noise_changes_at_its_rate() {
        let info = PostProcessInfo {
            noise_fps: 10.0,
            ..PostProcessInfo::default()
        };
        assert_eq!(ScriptPost::of(&info, 0.05).noise_frame, 0.0);
        assert_eq!(ScriptPost::of(&info, 0.15).noise_frame, 1.0);
    }
}
