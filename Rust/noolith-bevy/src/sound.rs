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
//! The level's static sounds (level.snd_static) play through their hours,
//! and the weather's ambient sounds round the listener. Still to come:
//! reverb.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::num::NonZero;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bevy::audio::{
    AddAudioSource, ChannelCount, Decodable, PlaybackMode, Sample, SampleRate, Source,
    SpatialScale, Volume,
};
use bevy::prelude::*;
use noolith_data::game_materials::GameMaterial;
use noolith_data::sound::{DecodedSound, read_ogg_params};
use noolith_game::sound::{
    AmbientSounds, Footsteps, SoundCache, StaticCommand, StaticSounds, attenuation,
    read_static_sounds, sound_file,
};
use noolith_game::surfaces::{Skip, Surfaces};

use crate::environment::LevelEnvironment;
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

/// The level's static sounds (level.snd_static), and which are heard now.
#[derive(Resource)]
struct LevelStatics {
    sounds: StaticSounds,
    playing: Vec<Option<Entity>>,
    /// How far each sound's file says it is heard (m), read from the file's
    /// start the first time it's wanted; `None` for a file that isn't there.
    reach: HashMap<String, Option<f32>>,
}

impl LevelStatics {
    /// How far a sound is heard, without decoding it: X-Ray's distances are
    /// in the comment at the file's start.
    fn reach(&mut self, game: &Path, sound: &str) -> Option<f32> {
        *self.reach.entry(sound.to_owned()).or_insert_with(|| {
            let mut start = Vec::new();
            File::open(game.join(sound_file(sound)))
                .ok()?
                .take(64 * 1024)
                .read_to_end(&mut start)
                .ok()?;
            Some(read_ogg_params(&start).max_dist)
        })
    }
}

/// The weather's ambient sounds, and when each channel next plays.
#[derive(Resource, Default)]
struct LevelAmbient(AmbientSounds);

/// A static sound being heard: which, and whether it loops until stopped.
#[derive(Component)]
struct StaticPlaying {
    looped: bool,
}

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
            .init_resource::<LevelAmbient>()
            .add_systems(OnEnter(AppState::Playing), read_surfaces)
            .add_systems(OnExit(AppState::Playing), |mut commands: Commands| {
                commands.remove_resource::<LevelSurfaces>();
                commands.remove_resource::<LevelStatics>();
                commands.insert_resource(LevelAmbient::default());
            })
            .add_systems(
                Update,
                (
                    wade.before(crate::player::PlayerMoves),
                    footsteps.after(crate::player::PlayerMoves),
                    listen,
                    play_sounds.after(footsteps),
                    static_sounds,
                    ambient_sounds.before(play_sounds),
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
    let statics = std::fs::read(folder.join("level.snd_static"))
        .map(|bytes| read_static_sounds(&bytes))
        .unwrap_or_default();
    debug!("Noolith: {} static level sounds", statics.len());
    commands.insert_resource(LevelStatics {
        playing: vec![None; statics.len()],
        sounds: StaticSounds::new(statics),
        reach: HashMap::new(),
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

/// The weather's ambient sounds: each channel of the hour's ambient set
/// plays one of its sounds somewhere round the listener, now and then
/// (`UpdateAmbient`).
fn ambient_sounds(
    time: Res<Time>,
    shell: Res<Shell>,
    environment: Option<ResMut<LevelEnvironment>>,
    mut ambient: ResMut<LevelAmbient>,
    listeners: Query<&GlobalTransform, With<SpatialListener>>,
    mut sounds: MessageWriter<PlaySound>,
) {
    let (Some(mut environment), Some(ears)) = (
        environment,
        listeners.iter().next().map(GlobalTransform::translation),
    ) else {
        return;
    };
    let set = environment.ambient();
    let plays = ambient.0.update(time.elapsed_secs_f64(), &set, |set| {
        let channels = environment.ambient_channels(set);
        debug!("Noolith: ambient {set}, {} sound channels", channels.len());
        channels
    });
    for play in plays {
        let [x, z] = play.offset;
        sounds.write(PlaySound {
            sound: play.sound,
            at: Some(ears + space::xray_direction([x, 0.0, z])),
            volume: shell.settings.get("noolith.AmbientVolume"),
            pitch: 1.0,
        });
    }
}

/// The level's static sounds, started and stopped as X-Ray's level sound
/// manager does (`UpdateStaticSounds`): through their hours of the game's
/// day, looping or by turns.
///
/// Unreal's audio left out what was too far to hear. Here a sound is only
/// started within hearing, and a loop that goes out of hearing is stopped:
/// the core starts it again when it's back, as it did for Unreal's.
#[allow(clippy::too_many_arguments)]
fn static_sounds(
    mut commands: Commands,
    time: Res<Time>,
    choice: Res<LevelChoice>,
    shell: Res<Shell>,
    environment: Option<Res<LevelEnvironment>>,
    statics: Option<ResMut<LevelStatics>>,
    mut sounds: ResMut<Sounds>,
    mut assets: ResMut<Assets<GameSound>>,
    listeners: Query<&GlobalTransform, With<SpatialListener>>,
    heard: Query<(&StaticPlaying, &Fading, &GlobalTransform)>,
) {
    let (Some(mut statics), Some(ears)) = (
        statics,
        listeners.iter().next().map(GlobalTransform::translation),
    ) else {
        return;
    };
    let statics = &mut *statics;
    let now = time.elapsed_secs_f64();
    let game_ms = environment.map_or(0.0, |environment| environment.time() * 1000.0);
    // What has ended, and the loops gone out of hearing.
    for playing in &mut statics.playing {
        let Some(entity) = *playing else {
            continue;
        };
        match heard.get(entity) {
            Ok((sound, fading, at)) => {
                let away = at.translation().distance(ears);
                if sound.looped && away > fading.max_distance * 1.05 {
                    commands.entity(entity).despawn();
                    *playing = None;
                }
            }
            Err(_) => *playing = None,
        }
    }
    let game = &choice.game_dir;
    let is_playing = |index: usize| statics.playing[index].is_some();
    let length = |sound: &str| {
        let sound = sounds.0.load(game, sound).ok().flatten()?;
        Some(sound.seconds())
    };
    let volume_setting =
        shell.settings.get("noolith.SoundVolume") * shell.settings.get("noolith.AmbientVolume");
    for command in statics.sounds.update(now, game_ms, is_playing, length) {
        let (index, looped) = match command {
            StaticCommand::Stop { index } => {
                if let Some(entity) = statics.playing[index].take() {
                    commands.entity(entity).despawn();
                }
                continue;
            }
            StaticCommand::Start { index, looped } => (index, looped),
        };
        let wanted = statics.sounds.sounds()[index].clone();
        let at = space::xray_direction(wanted.position);
        let away = at.distance(ears);
        let Some(reach) = statics.reach(game, &wanted.sound) else {
            statics.sounds.failed(index, now);
            continue;
        };
        if away > reach {
            continue;
        }
        let sound = match sounds.0.load(game, &wanted.sound) {
            Ok(Some(sound)) if !sound.samples.is_empty() => sound,
            other => {
                if let Err(problem) = other {
                    debug!("Noolith: {problem}");
                }
                statics.sounds.failed(index, now);
                continue;
            }
        };
        let volume = wanted.volume * sound.params.base_volume * volume_setting;
        trace!(
            "Noolith: static sound {} from {away:.0} m, looped {looped}",
            wanted.sound
        );
        let (min_distance, max_distance) = (sound.params.min_dist, sound.params.max_dist);
        let entity = commands
            .spawn((
                AudioPlayer(assets.add(GameSound(sound))),
                PlaybackSettings {
                    mode: if looped {
                        PlaybackMode::Loop
                    } else {
                        PlaybackMode::Despawn
                    },
                    volume: Volume::Linear(volume * attenuation(away, min_distance, max_distance)),
                    speed: wanted.pitch,
                    spatial: true,
                    spatial_scale: Some(SpatialScale::new(NO_FADE)),
                    ..default()
                },
                Transform::from_translation(at),
                Fading {
                    volume,
                    min_distance,
                    max_distance,
                },
                StaticPlaying { looped },
                DespawnOnExit(AppState::Playing),
            ))
            .id();
        statics.playing[index] = Some(entity);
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
