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
//! and the weather's ambient sounds round the listener. Every sound goes
//! through the reverb of the sound environment the listener is in
//! (`noolith_game::reverb`): Bevy's audio has no reverb of its own.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::num::NonZero;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use avian3d::prelude::{ColliderOf, RigidBody, SpatialQuery, SpatialQueryFilter};
use bevy::audio::{
    AddAudioSource, ChannelCount, Decodable, PlaybackMode, Sample, SampleRate, Source,
    SpatialScale, Volume,
};
use bevy::prelude::*;
use noolith_data::game_materials::GameMaterial;
use noolith_data::occlusion::{SomMesh, read_som};
use noolith_data::sound::{DecodedSound, read_ogg_params};
use noolith_data::sound_environment::{
    SoundEnvironmentGeometry, SoundEnvironmentLibrary, to_reverb,
};
use noolith_game::reverb::{
    self, CEILING_REACH, Reverberator, SharedReverb, WALL_REACH, guess_environment,
};
use noolith_game::sound::{
    AmbientSounds, Footsteps, SoundCache, StaticCommand, StaticSounds, attenuation,
    read_static_sounds, sound_file,
};
use noolith_game::surfaces::{Skip, Surfaces};

use crate::environment::LevelEnvironment;
use crate::level::LevelPart;
use crate::loading::LevelChoice;
use crate::physics::{BodyMaterial, PhysicsMaterials};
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
    /// It goes round until what it belongs to goes.
    pub looped: bool,
    /// What it belongs to: it goes with that (an anomaly's hum).
    pub parent: Option<Entity>,
    /// X-Ray's distances (m), if not the file's own.
    pub distances: Option<(f32, f32)>,
}

impl PlaySound {
    /// A sound at a place, as it is.
    pub fn at(sound: &str, at: Vec3) -> PlaySound {
        PlaySound {
            sound: sound.to_owned(),
            at: Some(at),
            volume: 1.0,
            pitch: 1.0,
            looped: false,
            parent: None,
            distances: None,
        }
    }
}

/// A decoded game sound, as Bevy's audio takes it: played once or round and
/// round, through the reverb of where the listener is.
#[derive(Asset, TypePath, Clone)]
pub struct GameSound {
    sound: Arc<DecodedSound>,
    /// Starts over at its end, until it's stopped.
    looped: bool,
    reverb: Arc<SharedReverb>,
}

/// How many samples a playing sound goes between looks at the reverb it
/// should have.
const REVERB_CHECK: usize = 2048;

/// A game sound being played: its samples, one after another, each channel
/// through its reverb, which rings on after the sound's end.
pub struct Samples {
    sound: Arc<DecodedSound>,
    looped: bool,
    next: usize,
    /// Samples played, for the channel each is of.
    played: usize,
    shared: Arc<SharedReverb>,
    /// The reverb's changes seen, and when to look again.
    seen: Option<u64>,
    check: usize,
    reverbs: Vec<Reverberator>,
    /// Samples of the reverb's tail still to come once the sound has ended.
    tail: Option<usize>,
}

impl Samples {
    fn channel_count(&self) -> usize {
        self.sound.channels.clamp(1, 8) as usize
    }

    fn rate(&self) -> u32 {
        self.sound.sample_rate.max(1) as u32
    }
}

impl Iterator for Samples {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        if self.check == 0 {
            self.check = REVERB_CHECK;
            let version = self.shared.version();
            if self.seen != Some(version) {
                self.seen = Some(version);
                let environment = self.shared.get();
                for reverb in &mut self.reverbs {
                    reverb.set(environment);
                }
            }
        }
        self.check -= 1;
        let channels = self.channel_count();
        if self.looped && self.next >= self.sound.samples.len() {
            self.next = 0;
        }
        let dry = match self.sound.samples.get(self.next) {
            Some(&sample) => {
                self.next += 1;
                Sample::from(sample) / 32768.0
            }
            None => {
                // The sound has ended: its echo, while the reverb rings.
                let rate = self.rate() as f32;
                let ringing = self.reverbs.first().map_or(0.0, Reverberator::tail_seconds);
                let left = self
                    .tail
                    .get_or_insert((ringing * rate) as usize * channels);
                if *left == 0 {
                    return None;
                }
                *left -= 1;
                0.0
            }
        };
        let channel = self.played % channels;
        self.played += 1;
        Some(match self.reverbs.get_mut(channel) {
            Some(reverb) => reverb.process(dry),
            None => dry,
        })
    }
}

impl Source for Samples {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        NonZero::new(self.channel_count() as u16).unwrap_or(NonZero::<u16>::MIN)
    }

    fn sample_rate(&self) -> SampleRate {
        NonZero::new(self.rate()).unwrap_or(NonZero::<u32>::MIN)
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Decodable for GameSound {
    type Decoder = Samples;

    fn decoder(&self) -> Samples {
        let channels = self.sound.channels.clamp(1, 8) as usize;
        let rate = self.sound.sample_rate.max(1) as u32;
        Samples {
            sound: self.sound.clone(),
            looped: self.looped && !self.sound.samples.is_empty(),
            next: 0,
            played: 0,
            shared: self.reverb.clone(),
            seen: None,
            check: 0,
            reverbs: (0..channels)
                .map(|channel| Reverberator::new(rate, channel))
                .collect(),
            tail: None,
        }
    }
}

/// The decoded sounds.
#[derive(Resource, Default)]
struct Sounds {
    /// Shared with the scripts' host, which asks sounds' lengths.
    cache: Arc<Mutex<SoundCache>>,
    /// The reverb every sound is played through.
    reverb: Arc<SharedReverb>,
}

impl Sounds {
    fn load(&self, game: &Path, path: &str) -> Result<Option<Arc<DecodedSound>>, String> {
        lock(&self.cache).load(game, path)
    }
}

/// Releases every decoded sound in the cache (`noolith.ClearCache`).
pub fn clear_cache(world: &mut World) {
    if let Some(sounds) = world.get_resource::<Sounds>() {
        *lock(&sounds.cache) = SoundCache::default();
    }
}

/// Describes the listener's active reverb preset and surface material underfoot
/// (`noolith.SoundEnv`).
pub fn describe_sound_env(world: &mut World, feet_bevy: Vec3) -> String {
    let env_name = world
        .get_resource::<LevelReverb>()
        .and_then(|reverb| {
            reverb
                .current
                .zip(reverb.library.as_ref())
                .and_then(|(idx, lib)| lib.environments().get(idx))
                .map(|env| env.name.clone())
        })
        .unwrap_or_else(|| "(none)".to_owned());
    let (surface, note) = match world.get_resource_mut::<LevelSurfaces>() {
        Some(mut level) => {
            let has_materials = level.surfaces.material(0).is_some();
            let pos = space::unreal_position(feet_bevy);
            let mat = level
                .surfaces
                .find_surface(pos, 50.0, 300.0, Skip::None)
                .and_then(|hit| hit.material)
                .and_then(|idx| level.surfaces.material(idx))
                .map_or_else(|| "(none)".to_owned(), |m| m.name.clone());
            let suffix = if has_materials {
                ""
            } else {
                " (level converted without gamemtl.xr)"
            };
            (mat, suffix)
        }
        None => ("(none)".to_owned(), ""),
    };
    format!("Noolith: sound environment '{env_name}', surface {surface}{note}")
}

fn lock(cache: &Mutex<SoundCache>) -> std::sync::MutexGuard<'_, SoundCache> {
    cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The decoded sounds, as something off the ECS (the scripts' host) reads
/// them.
#[derive(Clone)]
pub struct SoundFiles {
    cache: Arc<Mutex<SoundCache>>,
    game: std::path::PathBuf,
}

impl SoundFiles {
    /// The game's decoded sounds, for the game being played.
    pub fn of(world: &World, game: &Path) -> Option<SoundFiles> {
        Some(SoundFiles {
            cache: world.get_resource::<Sounds>()?.cache.clone(),
            game: game.to_path_buf(),
        })
    }

    /// A sound, decoded the first time; `None` if it isn't there.
    pub fn get(&self, path: &str) -> Option<Arc<DecodedSound>> {
        lock(&self.cache).load(&self.game, path).ok().flatten()
    }
}

/// Changes a playing sound, by what it belongs to: where it is, its volume
/// and pitch, and its distances.
#[derive(Message, Clone, Debug)]
pub struct RetuneSound {
    pub owner: Entity,
    pub at: Option<Vec3>,
    pub volume: f32,
    pub pitch: f32,
    pub distances: Option<(f32, f32)>,
}

/// The level's static sounds (level.snd_static), and which are heard now.
#[derive(Resource)]
struct LevelStatics {
    sounds: StaticSounds,
    playing: Vec<Option<Entity>>,
    /// How far each sound's file says it is heard (m), read from the file's
    /// start the first time it's wanted; `None` for a file that isn't there.
    reach: HashMap<String, Option<f32>>,
}

/// How far a sound is heard, without decoding it: X-Ray's distances are in the
/// comment at the file's start.
fn reach_of(reach: &mut HashMap<String, Option<f32>>, game: &Path, sound: &str) -> Option<f32> {
    *reach.entry(sound.to_owned()).or_insert_with(|| {
        let mut start = Vec::new();
        File::open(game.join(sound_file(sound)))
            .ok()?
            .take(64 * 1024)
            .read_to_end(&mut start)
            .ok()?;
        Some(read_ogg_params(&start).max_dist)
    })
}

impl LevelStatics {
    fn reach(&mut self, game: &Path, sound: &str) -> Option<f32> {
        reach_of(&mut self.reach, game, sound)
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
    occlusion: f32,
    next_occ_check: f64,
}

/// What's underfoot in the level being played, and the footsteps on it.
#[derive(Resource)]
pub struct LevelSurfaces {
    surfaces: Surfaces,
    footsteps: Footsteps,
}

impl LevelSurfaces {
    /// The level's collision triangles with their game materials, for what
    /// else strikes them (the bullets).
    pub fn surfaces(&mut self) -> &mut Surfaces {
        &mut self.surfaces
    }
}

pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<GameSound>()
            .add_message::<PlaySound>()
            .add_message::<RetuneSound>()
            .init_resource::<Sounds>()
            .init_resource::<ActiveSoundGame>()
            .init_resource::<LevelAmbient>()
            .add_systems(
                OnEnter(AppState::Playing),
                (read_surfaces, read_environments),
            )
            .add_systems(OnExit(AppState::Playing), |sounds: Res<Sounds>| {
                sounds.reverb.set(None, 0.0);
            })
            .add_systems(OnExit(AppState::Playing), |mut commands: Commands| {
                commands.remove_resource::<LevelSurfaces>();
                commands.remove_resource::<LevelStatics>();
                commands.remove_resource::<LevelReverb>();
                commands.remove_resource::<LevelSoundOcclusion>();
                commands.insert_resource(LevelAmbient::default());
            })
            .add_systems(
                Update,
                (play_sounds, stop_orphans, retune_sounds.after(play_sounds)).run_if(
                    |state: Res<State<AppState>>| {
                        matches!(state.get(), AppState::Menu | AppState::Playing)
                    },
                ),
            )
            .add_systems(
                Update,
                (
                    wade.before(crate::player::PlayerMoves),
                    footsteps
                        .after(crate::player::PlayerMoves)
                        .before(play_sounds),
                    listen,
                    wake_and_sleep.before(play_sounds),
                    static_sounds,
                    ambient_sounds.before(play_sounds),
                    fade_sounds,
                    update_reverb,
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

            looped: false,

            parent: None,

            distances: None,
        });
    }
}

/// Starts the sounds asked for.
#[allow(clippy::too_many_arguments)]
fn play_sounds(
    mut commands: Commands,
    mut asked: MessageReader<PlaySound>,
    choice: Option<Res<LevelChoice>>,
    active_game: Res<ActiveSoundGame>,
    state: Res<State<AppState>>,
    shell: Res<Shell>,
    sounds: Res<Sounds>,
    mut assets: ResMut<Assets<GameSound>>,
    listeners: Query<&GlobalTransform, With<SpatialListener>>,
) {
    let Some(game_dir) = choice
        .as_ref()
        .map(|c| c.game_dir.as_path())
        .or(active_game.0.as_deref())
    else {
        asked.clear();
        return;
    };
    let in_playing = *state.get() == AppState::Playing;
    let ears = listeners.iter().next().map(GlobalTransform::translation);
    for play in asked.read() {
        let sound = match sounds.load(game_dir, &play.sound) {
            Ok(Some(sound)) if !sound.samples.is_empty() => sound,
            Ok(_) => continue,
            Err(problem) => {
                debug!("Noolith: {problem}");
                continue;
            }
        };
        let unit = sound.params.base_volume * shell.settings.get("noolith.SoundVolume");
        let volume = play.volume * unit;
        let (min_distance, max_distance) = play
            .distances
            .unwrap_or((sound.params.min_dist, sound.params.max_dist));
        // A loop out of hearing waits until the listener comes to it; and before there is
        // a listener (a level's first frame, when its anomalies start their hums), every
        // loop waits, to be woken where it can be heard.
        if play.looped
            && let Some(at) = play.at
            && ears.is_none_or(|ears| at.distance(ears) > max_distance * SLEEPS_BEYOND)
        {
            sleep(&mut commands, play.clone(), max_distance, unit);
            continue;
        }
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
            AudioPlayer(assets.add(GameSound {
                sound,
                looped: play.looped,
                reverb: sounds.reverb.clone(),
            })),
            PlaybackSettings {
                mode: if play.looped {
                    PlaybackMode::Loop
                } else {
                    PlaybackMode::Despawn
                },
                volume: Volume::Linear(volume * fade),
                speed: play.pitch,
                spatial: play.at.is_some(),
                spatial_scale: Some(SpatialScale::new(NO_FADE)),
                ..default()
            },
        ));
        if in_playing {
            playing.insert(DespawnOnExit(AppState::Playing));
        }
        if let Some(at) = play.at {
            playing.insert((
                Transform::from_translation(at),
                Fading {
                    volume,
                    min_distance,
                    max_distance,
                    occlusion: 1.0,
                    next_occ_check: 0.0,
                },
            ));
        }
        if let Some(owner) = play.parent {
            playing.insert((SoundOf(owner), Unit(unit)));
        }
        if play.looped && play.at.is_some() {
            playing.insert(Replay(play.clone()));
        }
    }
}

/// How far beyond its furthest distance a looped 3D sound goes on before it
/// sleeps: a little, so that it isn't started and stopped at the edge.
const SLEEPS_BEYOND: f32 = 1.1;

/// A looped 3D sound out of hearing (an anomaly's hum, a script's loop):
/// not played until the listener comes within its furthest distance, as the
/// level's static sounds are. Every sound playing goes through the reverb
/// sample by sample, and a level's hundreds of anomalies' hums at once were
/// more than the audio could mix in time.
#[derive(Component)]
struct Asleep {
    play: PlaySound,
    max_distance: f32,
}

/// A looped 3D sound playing, as it was asked for: it sleeps again once out
/// of hearing.
#[derive(Component)]
struct Replay(PlaySound);

/// Puts a looped 3D sound to sleep where it is, belonging to what it did.
fn sleep(commands: &mut Commands, play: PlaySound, max_distance: f32, unit: f32) {
    let at = play.at.unwrap_or_default();
    let owner = play.parent;
    let mut asleep = commands.spawn((
        Asleep { play, max_distance },
        Transform::from_translation(at),
        DespawnOnExit(AppState::Playing),
    ));
    if let Some(owner) = owner {
        asleep.insert((SoundOf(owner), Unit(unit)));
    }
}

/// The sleeping loops the listener has come to start; the playing ones it
/// has left sleep.
fn wake_and_sleep(
    mut commands: Commands,
    listeners: Query<&GlobalTransform, With<SpatialListener>>,
    asleep: Query<(Entity, &Asleep, &Transform)>,
    // Where each is: its own Transform, as a sound has no parent, and as the world's
    // isn't worked out until the end of the frame it starts in (zero till then).
    playing: Query<(Entity, &Replay, &Fading, &Transform, Option<&Unit>)>,
    mut plays: MessageWriter<PlaySound>,
) {
    let Some(ears) = listeners.iter().next().map(GlobalTransform::translation) else {
        return;
    };
    for (entity, asleep, at) in &asleep {
        if at.translation.distance(ears) <= asleep.max_distance {
            commands.entity(entity).despawn();
            plays.write(PlaySound {
                at: Some(at.translation),
                ..asleep.play.clone()
            });
        }
    }
    for (entity, replay, fading, at, unit) in &playing {
        let at = at.translation;
        if at.distance(ears) > fading.max_distance * SLEEPS_BEYOND {
            commands.entity(entity).despawn();
            let play = PlaySound {
                at: Some(at),
                distances: Some((fading.min_distance, fading.max_distance)),
                ..replay.0.clone()
            };
            sleep(
                &mut commands,
                play,
                fading.max_distance,
                unit.map_or(1.0, |unit| unit.0),
            );
        }
    }
}

/// Converted game folder for 2D UI sounds and music while a game's own main
/// menu is open outside `AppState::Playing`.
#[derive(Resource, Clone, Debug, Default)]
pub struct ActiveSoundGame(pub Option<std::path::PathBuf>);

/// A sound that goes with what it belongs to.
#[derive(Component)]
pub struct SoundOf(pub Entity);

/// How loud a sound that belongs to something is at a volume of 1: its file's
/// own volume, by the Sound volume setting.
#[derive(Component)]
struct Unit(f32);

/// A sound that belongs to something, as it is retuned.
type Retuned<'a> = (
    &'a SoundOf,
    &'a Unit,
    Option<&'a mut Transform>,
    Option<&'a mut Fading>,
    Option<&'a mut SpatialAudioSink>,
    Option<&'a mut AudioSink>,
);

/// Retunes the sounds that belong to something (`RetuneSound`).
fn retune_sounds(mut asked: MessageReader<RetuneSound>, mut playing: Query<Retuned>) {
    for retune in asked.read() {
        for (of, unit, mut place, fading, spatial, mut flat) in &mut playing {
            if of.0 != retune.owner {
                continue;
            }
            if let (Some(at), Some(place)) = (retune.at, place.as_deref_mut()) {
                place.translation = at;
            }
            let volume = retune.volume * unit.0;
            match fading {
                Some(mut fading) => {
                    fading.volume = volume;
                    if let Some((min, max)) = retune.distances {
                        (fading.min_distance, fading.max_distance) = (min, max);
                    }
                }
                None => {
                    if let Some(flat) = flat.as_deref_mut() {
                        flat.set_volume(Volume::Linear(volume));
                    }
                }
            }
            if let Some(spatial) = spatial {
                spatial.set_speed(retune.pitch);
            }
            if let Some(flat) = flat {
                flat.set_speed(retune.pitch);
            }
        }
    }
}

/// Stops the sounds whose owners have gone.
fn stop_orphans(mut commands: Commands, sounds: Query<(Entity, &SoundOf)>, all: Query<()>) {
    for (sound, of) in &sounds {
        if !all.contains(of.0) {
            commands.entity(sound).despawn();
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

            looped: false,

            parent: None,

            distances: None,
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
    sounds: Res<Sounds>,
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
    let positions: Vec<Vec3> = statics
        .sounds
        .sounds()
        .iter()
        .map(|s| space::from_xray_position(s.position))
        .collect();
    let LevelStatics {
        sounds: static_sounds,
        playing,
        reach,
    } = statics;
    let is_playing = |index: usize| playing[index].is_some();
    let length = |index: usize, sound: &str| {
        // Out-of-hearing sounds wait without being read and Vorbis-decoded on
        // the main thread.
        let max_dist = reach_of(reach, game, sound)?;
        if positions[index].distance(ears) > max_dist {
            return None;
        }
        let sound = sounds.load(game, sound).ok().flatten()?;
        Some(sound.seconds())
    };
    let volume_setting =
        shell.settings.get("noolith.SoundVolume") * shell.settings.get("noolith.AmbientVolume");
    for command in static_sounds.update(now, game_ms, is_playing, length) {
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
        let sound = match sounds.load(game, &wanted.sound) {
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
                // A loop goes round by itself until it's stopped.
                AudioPlayer(assets.add(GameSound {
                    sound,
                    looped,
                    reverb: sounds.reverb.clone(),
                })),
                PlaybackSettings {
                    mode: PlaybackMode::Despawn,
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
                    occlusion: 1.0,
                    next_occ_check: 0.0,
                },
                StaticPlaying { looped },
                DespawnOnExit(AppState::Playing),
            ))
            .id();
        statics.playing[index] = Some(entity);
    }
}

/// The sound environments: the game's presets (senvironment.xr), the
/// level's geometry that says which applies where (level.snd_env, where it
/// has one), and the one the listener is in now.
#[derive(Resource, Default)]
struct LevelReverb {
    library: Option<SoundEnvironmentLibrary>,
    geometry: Option<SoundEnvironmentGeometry>,
    /// The preset applied, and at what strength.
    current: Option<usize>,
    strength: f32,
    /// When to look again, and where the space was last judged from.
    next_time: f64,
    judged_from: Option<Vec3>,
}

/// Reads the sound environments of the game and the level entered.
fn read_environments(mut commands: Commands, choice: Res<LevelChoice>) {
    let mut reverb = LevelReverb::default();
    let file = choice.game_dir.join("senvironment.xr");
    match std::fs::read(&file) {
        Ok(bytes) => {
            let mut library = SoundEnvironmentLibrary::default();
            match library.load(&bytes) {
                Ok(()) => {
                    debug!(
                        "Noolith: {} sound environments",
                        library.environments().len()
                    );
                    reverb.library = Some(library);
                }
                Err(error) => warn!("Noolith: {}: {error}", file.display()),
            }
        }
        Err(_) => debug!("Noolith: {} not found; no reverb", file.display()),
    }
    let level = choice.game_dir.join("levels").join(&choice.level);
    if let (Some(library), Ok(bytes)) =
        (&reverb.library, std::fs::read(level.join("level.snd_env")))
    {
        let mut geometry = SoundEnvironmentGeometry::default();
        match geometry.load(&bytes, library) {
            Ok(()) => {
                debug!(
                    "Noolith: level.snd_env, {} triangles",
                    geometry.triangle_count()
                );
                reverb.geometry = Some(geometry);
            }
            Err(error) => warn!("Noolith: level.snd_env: {error}"),
        }
    }
    let mut sound_occ = LevelSoundOcclusion::default();
    if let Ok(bytes) = std::fs::read(level.join("level.som")) {
        match read_som(&bytes) {
            Ok(som) => {
                debug!("Noolith: level.som, {} polygons", som.len());
                sound_occ.som = (!som.is_empty()).then_some(som);
            }
            Err(error) => warn!("Noolith: level.som: {error}"),
        }
    }
    commands.insert_resource(sound_occ);
    commands.insert_resource(reverb);
}

/// The reverb of where the listener is, looked at four times a second
/// (`UpdateReverb`): the preset level.snd_env gives there, or without one
/// the space judged from the level round the listener, again once it has
/// moved a metre.
fn update_reverb(
    time: Res<Time>,
    shell: Res<Shell>,
    sounds: Res<Sounds>,
    reverb: Option<ResMut<LevelReverb>>,
    query: SpatialQuery,
    listeners: Query<&GlobalTransform, With<SpatialListener>>,
) {
    let (Some(mut reverb), Some(ears)) = (
        reverb,
        listeners.iter().next().map(GlobalTransform::translation),
    ) else {
        return;
    };
    let now = time.elapsed_secs_f64();
    if now < reverb.next_time {
        return;
    }
    reverb.next_time = now + 0.25;
    let strength = shell.settings.get("noolith.Reverb").clamp(0.0, 2.0);
    let reverb = &mut *reverb;
    let mut preset = None;
    if let Some(library) = reverb.library.as_ref().filter(|_| strength > 0.0) {
        let moved = reverb
            .judged_from
            .is_none_or(|from| from.distance(ears) > 1.0);
        preset = match reverb
            .geometry
            .as_ref()
            .filter(|geometry| !geometry.is_empty())
        {
            Some(geometry) => geometry.query(space::unreal_position(ears)),
            None if moved || reverb.current.is_none() => {
                reverb.judged_from = Some(ears);
                let filter = SpatialQueryFilter::default();
                let reach = |direction: Vec3, reach: f32| {
                    Dir3::new(direction)
                        .ok()
                        .and_then(|direction| {
                            query.cast_ray(ears, direction, reach / 100.0, true, &filter)
                        })
                        .map_or(f32::MAX, |hit| hit.distance * 100.0)
                };
                let ceiling = reach(Vec3::Y, CEILING_REACH);
                let walls = std::array::from_fn(|i| {
                    let angle = std::f32::consts::TAU * i as f32 / 8.0;
                    reach(Vec3::new(angle.cos(), 0.0, angle.sin()), WALL_REACH)
                });
                guess_environment(ceiling, &walls).and_then(|name| library.index_of(name))
            }
            None => reverb.current,
        };
    }
    if preset == reverb.current && (reverb.strength - strength).abs() < 1e-4 {
        return;
    }
    reverb.current = preset;
    reverb.strength = strength;
    let environment = preset
        .zip(reverb.library.as_ref())
        .and_then(|(index, library)| library.environments().get(index));
    debug!(
        "Noolith: sound environment {}",
        environment.map_or("(none)", |environment| environment.name.as_str())
    );
    sounds
        .reverb
        .set(environment.map(to_reverb), reverb::level(strength));
}

/// Active `level.som` sound-occlusion mesh for the current level, if present.
#[derive(Resource, Default)]
struct LevelSoundOcclusion {
    som: Option<SomMesh>,
}

/// Evaluates direct-path sound transmission (`0.08..=1.0`) between `ears` and
/// `at` using `level.som` when present, or static world wall raycast +
/// `GameMaterial::sound_occlusion` on levels without `level.som`.
#[allow(clippy::too_many_arguments)]
fn sound_transmission(
    ears: Vec3,
    at: Vec3,
    som: Option<&SomMesh>,
    query: &SpatialQuery,
    colliders: &Query<&ColliderOf>,
    kinds: &Query<&RigidBody>,
    body_materials: &Query<&BodyMaterial>,
    physics_materials: Option<&PhysicsMaterials>,
) -> f32 {
    let to = at - ears;
    let dist = to.length();
    if !(0.6..=120.0).contains(&dist) {
        return 1.0;
    }
    if let Some(som) = som {
        return som
            .ray_transmission(space::xray_position(ears), space::xray_position(at))
            .clamp(0.08, 1.0);
    }
    let Ok(dir) = Dir3::new(to) else {
        return 1.0;
    };
    let filter = SpatialQueryFilter::default();
    let Some(hit) = query.cast_ray(ears, dir, dist - 0.35, true, &filter) else {
        return 1.0;
    };
    let body = colliders.get(hit.entity).map_or(hit.entity, |of| of.body);
    if kinds.get(body) != Ok(&RigidBody::Static) {
        return 1.0;
    }
    if let Some(lib) = physics_materials.and_then(|pm| pm.0.as_deref())
        && let Ok(bm) = body_materials
            .get(hit.entity)
            .or_else(|_| body_materials.get(body))
        && let Some(idx) = bm.0
        && let Some(mtl) = lib.materials().get(idx)
    {
        if mtl.flags & GameMaterial::PASSABLE != 0 {
            return 1.0;
        }
        if mtl.sound_occlusion > 0.0 {
            return (1.0 - mtl.sound_occlusion).clamp(0.12, 1.0);
        }
    }
    0.45
}

/// The 3D sounds' volume, attenuated by distance and smoothed `level.som` /
/// wall sound occlusion (`CSoundRender_Source` + `CSoundRender_Core::get_occlusion`).
#[allow(clippy::too_many_arguments)]
fn fade_sounds(
    time: Res<Time>,
    occlusion: Option<Res<LevelSoundOcclusion>>,
    physics_materials: Option<Res<PhysicsMaterials>>,
    query: SpatialQuery,
    colliders: Query<&ColliderOf>,
    kinds: Query<&RigidBody>,
    body_materials: Query<&BodyMaterial>,
    listeners: Query<&GlobalTransform, With<SpatialListener>>,
    mut playing: Query<(&mut Fading, &GlobalTransform, &mut SpatialAudioSink)>,
) {
    let Some(ears) = listeners.iter().next().map(GlobalTransform::translation) else {
        return;
    };
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs();
    let som = occlusion.as_deref().and_then(|o| o.som.as_ref());
    for (mut fading, at, mut sink) in &mut playing {
        let pos = at.translation();
        let distance = pos.distance(ears);
        let fade = attenuation(distance, fading.min_distance, fading.max_distance);
        if fade > 1e-4 && now >= fading.next_occ_check {
            let first_sample = fading.next_occ_check == 0.0;
            fading.next_occ_check = now + 0.10;
            let target = sound_transmission(
                ears,
                pos,
                som,
                &query,
                &colliders,
                &kinds,
                &body_materials,
                physics_materials.as_deref(),
            );
            if first_sample {
                fading.occlusion = target;
            } else {
                let blend = (dt * 10.0).clamp(0.05, 1.0);
                fading.occlusion += (target - fading.occlusion) * blend;
            }
        }
        sink.set_volume(Volume::Linear(fading.volume * fade * fading.occlusion));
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
        let source = GameSound {
            sound,
            looped: false,
            reverb: Arc::default(),
        }
        .decoder();
        assert_eq!(source.channels().get(), 2);
        assert_eq!(source.sample_rate().get(), 44100);
        assert_eq!(source.current_span_len(), None);
        let samples: Vec<Sample> = source.collect();
        assert_eq!(samples[..3], [0.0, 0.5, -1.0]);
        assert!((samples[3] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn som_and_static_walls_attenuate_3d_sound_transmission() {
        use avian3d::prelude::{Collider, PhysicsPlugins};
        use bevy::ecs::system::SystemState;
        use noolith_data::occlusion::SomPoly;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, PhysicsPlugins::default()));
        // Concrete wall at z = -4 blocking listener at origin from sound at z = -10.
        app.world_mut().spawn((
            RigidBody::Static,
            Collider::cuboid(8.0, 8.0, 0.5),
            Transform::from_xyz(0.0, 1.0, -4.0),
        ));
        app.finish();
        app.cleanup();
        for _ in 0..3 {
            app.update();
        }

        let som = SomMesh::from_polys(vec![SomPoly {
            v: [[-6.0, -6.0, 4.0], [-6.0, 6.0, 4.0], [6.0, 6.0, 4.0]],
            two_sided: true,
            occ: 0.25,
        }]);
        type OccQueries = (
            SpatialQuery<'static, 'static>,
            Query<'static, 'static, &'static ColliderOf>,
            Query<'static, 'static, &'static RigidBody>,
            Query<'static, 'static, &'static BodyMaterial>,
        );
        let mut state: SystemState<OccQueries> = SystemState::new(app.world_mut());
        let (query, colliders, kinds, body_materials) = state.get(app.world()).unwrap();

        // With `level.som`, transmission uses SOM polygon `occ` (0.25).
        let via_som = sound_transmission(
            Vec3::new(-2.0, 1.0, 0.0),
            Vec3::new(-2.0, 1.0, -10.0),
            Some(&som),
            &query,
            &colliders,
            &kinds,
            &body_materials,
            None,
        );
        assert!((via_som - 0.25).abs() < 1e-4, "{via_som}");

        // Without `level.som`, static wall raycast muffles behind the wall (0.45)
        // while clear line of sight stays unoccluded (1.0).
        let behind_wall = sound_transmission(
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, -10.0),
            None,
            &query,
            &colliders,
            &kinds,
            &body_materials,
            None,
        );
        let clear = sound_transmission(
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 8.0),
            None,
            &query,
            &colliders,
            &kinds,
            &body_materials,
            None,
        );
        assert!((behind_wall - 0.45).abs() < 1e-4, "{behind_wall}");
        assert!((clear - 1.0).abs() < 1e-4, "{clear}");
    }
}

#[cfg(test)]
mod reverb_tests {
    use super::*;
    use noolith_data::sound_environment::ReverbSettings;

    fn click(looped: bool, reverb: Arc<SharedReverb>) -> Samples {
        let sound = Arc::new(DecodedSound {
            channels: 1,
            sample_rate: 8000,
            samples: vec![16384, 0, 0, 0],
            ..DecodedSound::default()
        });
        GameSound {
            sound,
            looped,
            reverb,
        }
        .decoder()
    }

    fn hall() -> ReverbSettings {
        ReverbSettings {
            density: 1.0,
            diffusion: 1.0,
            gain: 0.3,
            gain_hf: 0.9,
            decay_time: 0.5,
            decay_hf_ratio: 0.8,
            reflections_gain: 0.1,
            reflections_delay: 0.01,
            late_gain: 1.2,
            late_delay: 0.01,
            air_absorption_gain_hf: 1.0,
            room_rolloff_factor: 0.0,
            silent: false,
        }
    }

    #[test]
    fn a_loop_goes_round_until_its_stopped() {
        let samples: Vec<Sample> = click(true, Arc::default()).take(10).collect();
        assert_eq!(samples, [0.5, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.5, 0.0]);
        // Once through, without an environment, ends with the sound.
        assert_eq!(click(false, Arc::default()).count(), 4);
    }

    #[test]
    fn the_reverb_rings_on_after_the_sound() {
        let shared = Arc::new(SharedReverb::default());
        shared.set(Some(hall()), 1.0);
        let samples: Vec<Sample> = click(false, shared.clone()).collect();
        // The sound, then the half second of decay and the two delays.
        assert_eq!(samples.len(), 4 + (0.52 * 8000.0) as usize);
        assert_eq!(samples[0], 0.5);
        assert!(samples[4..].iter().any(|sample| sample.abs() > 1e-4));
        // Leaving the room while it plays stops the echo.
        let mut playing = click(true, shared.clone());
        let before: Vec<Sample> = playing.by_ref().take(REVERB_CHECK * 2).collect();
        assert!(
            before[REVERB_CHECK..]
                .chunks(4)
                .any(|round| round[1].abs() > 1e-5)
        );
        shared.set(None, 0.0);
        let after: Vec<Sample> = playing.take(REVERB_CHECK * 2).collect();
        assert!(
            after[REVERB_CHECK..]
                .chunks(4)
                .all(|round| round[1..] == [0.0; 3])
        );
    }
}
