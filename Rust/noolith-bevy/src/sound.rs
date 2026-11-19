//! Game sounds through Bevy's audio: the games' .ogg files, decoded by the
//! core when first played, heard in 3D with the distance range X-Ray keeps in
//! each file. The start of the port of `UNoolithSoundSubsystem`
//! (NoolithSound.cpp, on the `unreal-last` branch): playing a sound, and the
//! player's footsteps on the surface underfoot. Its rules are in
//! `noolith_game::sound`.
//!
//! Anything plays a sound by writing a [`PlaySound`]. A decoded sound is one
//! set of samples shared by everything playing it. Bevy's own 3D sound fades
//! with the square of the distance; X-Ray's fades between each sound's
//! minimum and maximum distances. So Bevy's is kept for the left and right
//! only (the sounds are put within its distance of no fading, which leaves
//! the difference between the ears as it was), and the volume follows
//! X-Ray's fade as the listener moves.
//!
//! Still to come: the level's static sounds, the weather's ambient sounds,
//! and reverb.

use std::num::NonZero;
use std::sync::Arc;
use std::time::Duration;

use bevy::audio::{
    AddAudioSource, ChannelCount, Decodable, PlaybackMode, Sample, SampleRate, Source,
    SpatialScale, Volume,
};
use bevy::prelude::*;
use noolith_data::game_materials::GameMaterial;
use noolith_data::sound::DecodedSound;
use noolith_game::sound::{Footsteps, SoundCache, attenuation};
use noolith_game::surfaces::{Skip, Surfaces};

use crate::level::LevelPart;
use crate::loading::LevelChoice;
use crate::player::Player;
use crate::shell::Shell;
use crate::{AppState, space};

/// The distance between the listener's ears (m).
const EARS: f32 = 0.2;
/// What Bevy's 3D sound is scaled by, so that every sound is within the
/// distance it doesn't fade in (1): X-Ray's furthest sounds are 300 m away.
const NO_FADE: f32 = 1.0 / 2000.0;
const _: () = assert!(300.0 * NO_FADE < 1.0);

/// Asks for a game sound to be played.
#[derive(Message, Clone, Debug)]
pub struct PlaySound {
    /// "ambient\\night\\owl" or "sounds/ambient/night/owl.ogg".
    pub sound: String,
    /// Where, in Bevy's space; `None` for a sound heard the same everywhere.
    pub at: Option<Vec3>,
    pub volume: f32,
    pub pitch: f32,
}

impl PlaySound {
    /// A sound at a place, as it is.
    pub fn at(sound: &str, at: Vec3) -> PlaySound {
        PlaySound {
            sound: sound.to_owned(),
            at: Some(at),
            volume: 1.0,
            pitch: 1.0,
        }
    }
}

/// A decoded game sound, as Bevy's audio takes it.
#[derive(Asset, TypePath, Clone)]
pub struct GameSound(Arc<DecodedSound>);

/// A game sound being played: its samples, one after another.
pub struct Samples {
    sound: Arc<DecodedSound>,
    next: usize,
}

impl Iterator for Samples {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        let sample = *self.sound.samples.get(self.next)?;
        self.next += 1;
        Some(Sample::from(sample) / 32768.0)
    }
}

impl Source for Samples {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        NonZero::new(self.sound.channels.clamp(1, 8) as u16).unwrap_or(NonZero::<u16>::MIN)
    }

    fn sample_rate(&self) -> SampleRate {
        NonZero::new(self.sound.sample_rate.max(1) as u32).unwrap_or(NonZero::<u32>::MIN)
    }

    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f64(self.sound.seconds()))
    }
}

impl Decodable for GameSound {
    type Decoder = Samples;

    fn decoder(&self) -> Samples {
        Samples {
            sound: self.0.clone(),
            next: 0,
        }
    }
}

/// The decoded sounds.
#[derive(Resource, Default)]
struct Sounds(SoundCache);

/// A 3D sound playing: how loud it is up close, and X-Ray's distances (m).
#[derive(Component)]
struct Fading {
    volume: f32,
    min_distance: f32,
    max_distance: f32,
}

/// What's underfoot in the level being played, and the footsteps on it.
#[derive(Resource)]
pub struct LevelSurfaces {
    surfaces: Surfaces,
    footsteps: Footsteps,
}

pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<GameSound>()
            .add_message::<PlaySound>()
            .init_resource::<Sounds>()
            .add_systems(OnEnter(AppState::Playing), read_surfaces)
            .add_systems(OnExit(AppState::Playing), |mut commands: Commands| {
                commands.remove_resource::<LevelSurfaces>();
            })
            .add_systems(
                Update,
                (
                    wade.before(crate::player::PlayerMoves),
                    footsteps.after(crate::player::PlayerMoves),
                    listen,
                    play_sounds.after(footsteps),
                    fade_sounds,
                )
                    .run_if(in_state(AppState::Playing)),
            );
    }
}

/// The surfaces of the level entered: its collision cells are read as the
/// player comes to them.
fn read_surfaces(mut commands: Commands, choice: Res<LevelChoice>) {
    let folder = choice.game_dir.join("levels").join(&choice.level);
    let surfaces = Surfaces::new(&choice.game_dir, &folder);
    for problem in &surfaces.problems {
        debug!("Noolith: {problem}");
    }
    commands.insert_resource(LevelSurfaces {
        surfaces,
        footsteps: Footsteps::default(),
    });
}

/// A level's camera that doesn't hear yet.
type Deaf = (With<Camera3d>, With<LevelPart>, Without<SpatialListener>);

/// The level's camera hears.
fn listen(mut commands: Commands, cameras: Query<Entity, Deaf>) {
    for camera in &cameras {
        commands.entity(camera).insert(SpatialListener::new(EARS));
    }
}

/// Wading: the highest surface across the player's height, if it is one that
/// slows what's in it down, holds the player back (`UpdateWading`).
fn wade(
    time: Res<Time>,
    level: Option<ResMut<LevelSurfaces>>,
    mut players: Query<(&mut Player, &Transform)>,
) {
    let (Some(mut level), Ok((mut player, place))) = (level, players.single_mut()) else {
        return;
    };
    if player.rules.flying || !player.rules.on_ground {
        return;
    }
    let reach = player.rules.half_height() * 100.0;
    let middle = space::unreal_position(place.translation);
    let Some(hit) = level
        .surfaces
        .find_surface(middle, reach, reach, Skip::None)
    else {
        return;
    };
    let water = hit
        .material
        .and_then(|index| level.surfaces.material(index))
        .filter(|material: &&GameMaterial| material.flags & GameMaterial::SLOW_DOWN != 0)
        .map(|material| material.flotation);
    if let Some(flotation) = water {
        player.rules.wade(flotation, time.delta_secs());
    }
}

/// The player's footsteps, on the surface under its feet.
fn footsteps(
    shell: Res<Shell>,
    level: Option<ResMut<LevelSurfaces>>,
    mut players: Query<(&mut Player, &Transform)>,
    mut sounds: MessageWriter<PlaySound>,
) {
    let (Some(mut level), Ok((mut player, place))) = (level, players.single_mut()) else {
        return;
    };
    let Some(step) = player.stepped.take() else {
        return;
    };
    let feet = place.translation - Vec3::Y * player.rules.half_height();
    let level = &mut *level;
    let (footstep, surface) = level.footsteps.step(
        &mut level.surfaces,
        space::unreal_position(feet),
        step.step,
        step.volume,
    );
    trace!("Noolith: a step on {surface}");
    if let Some(footstep) = footstep {
        sounds.write(PlaySound {
            sound: footstep.sound,
            at: Some(space::position(footstep.at)),
            volume: footstep.volume * shell.settings.get("noolith.FootstepVolume"),
            pitch: 1.0,
        });
    }
}

/// Starts the sounds asked for.
fn play_sounds(
    mut commands: Commands,
    mut asked: MessageReader<PlaySound>,
    choice: Res<LevelChoice>,
    shell: Res<Shell>,
    mut sounds: ResMut<Sounds>,
    mut assets: ResMut<Assets<GameSound>>,
    listeners: Query<&GlobalTransform, With<SpatialListener>>,
) {
    let ears = listeners.iter().next().map(GlobalTransform::translation);
    for play in asked.read() {
        let sound = match sounds.0.load(&choice.game_dir, &play.sound) {
            Ok(Some(sound)) if !sound.samples.is_empty() => sound,
            Ok(_) => continue,
            Err(problem) => {
                debug!("Noolith: {problem}");
                continue;
            }
        };
        let volume =
            play.volume * sound.params.base_volume * shell.settings.get("noolith.SoundVolume");
        let (min_distance, max_distance) = (sound.params.min_dist, sound.params.max_dist);
        trace!(
            "Noolith: playing {} ({:.2} s, heard to {max_distance} m) at {volume}",
            play.sound,
            sound.seconds()
        );
        let fade = match (play.at, ears) {
            (Some(at), Some(ears)) => attenuation(at.distance(ears), min_distance, max_distance),
            _ => 1.0,
        };
        let mut playing = commands.spawn((
            AudioPlayer(assets.add(GameSound(sound))),
            PlaybackSettings {
                mode: PlaybackMode::Despawn,
                volume: Volume::Linear(volume * fade),
                speed: play.pitch,
                spatial: play.at.is_some(),
                spatial_scale: Some(SpatialScale::new(NO_FADE)),
                ..default()
            },
            DespawnOnExit(AppState::Playing),
        ));
        if let Some(at) = play.at {
            playing.insert((
                Transform::from_translation(at),
                Fading {
                    volume,
                    min_distance,
                    max_distance,
                },
            ));
        }
    }
}

/// The 3D sounds' volume, as far as the listener is from them now.
fn fade_sounds(
    listeners: Query<&GlobalTransform, With<SpatialListener>>,
    mut playing: Query<(&Fading, &GlobalTransform, &mut SpatialAudioSink)>,
) {
    let Some(ears) = listeners.iter().next().map(GlobalTransform::translation) else {
        return;
    };
    for (fading, at, mut sink) in &mut playing {
        let distance = at.translation().distance(ears);
        let fade = attenuation(distance, fading.min_distance, fading.max_distance);
        sink.set_volume(Volume::Linear(fading.volume * fade));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sounds_samples_are_played_as_they_are() {
        let sound = Arc::new(DecodedSound {
            channels: 2,
            sample_rate: 44100,
            samples: vec![0, 16384, -32768, 32767],
            ..DecodedSound::default()
        });
        let source = GameSound(sound).decoder();
        assert_eq!(source.channels().get(), 2);
        assert_eq!(source.sample_rate().get(), 44100);
        assert_eq!(source.current_span_len(), None);
        let seconds = source.total_duration().unwrap().as_secs_f64();
        assert!((seconds - 2.0 / 44100.0).abs() < 1e-9);
        let samples: Vec<Sample> = source.collect();
        assert_eq!(samples[..3], [0.0, 0.5, -1.0]);
        assert!((samples[3] - 1.0).abs() < 1e-4);
    }
}
