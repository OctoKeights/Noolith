//! The games' sounds through the C interface:
//!
//! - `NoolithDecodedSound` (`noolith_data::sound`): an .ogg decoded to 16-bit
//!   samples, with the distances and volume X-Ray keeps in its comment.
//! - `NoolithSoundEnvironments`: senvironment.xr's reverb presets.
//! - `NoolithSoundEnvironmentGeometry`: a level's level.snd_env, which says
//!   which preset is where.
//!
//! Unreal's NoolithSound.cpp plays these and turns them into reverb.

use crate::{Kept, NoolithStr, guard};
use noolith_data::mesh::to_unreal;
use noolith_data::sound::{DecodedSound, SoundParams, decode_ogg};
use noolith_data::sound_environment::{
    SoundEnvironmentGeometry, SoundEnvironmentLibrary, to_reverb,
};

/// A sound decoded.
pub struct NoolithDecodedSound {
    sound: DecodedSound,
}

/// What X-Ray keeps in a sound file's first Vorbis comment (xrSound's
/// `SoundRender_Source`).
#[repr(C)]
pub struct NoolithSoundParams {
    /// False if the file has none, and these are the defaults.
    pub from_file: bool,
    /// Full volume within this, in metres.
    pub min_distance: f32,
    /// Silent beyond this, in metres.
    pub max_distance: f32,
    pub base_volume: f32,
    pub game_type: u32,
    pub max_ai_distance: f32,
}

/// A sound's format.
#[repr(C)]
pub struct NoolithSoundInfo {
    pub channels: i32,
    pub sample_rate: i32,
    /// The samples of all the channels together.
    pub sample_count: usize,
    pub params: NoolithSoundParams,
}

fn params(p: &SoundParams) -> NoolithSoundParams {
    NoolithSoundParams {
        from_file: p.from_file,
        min_distance: p.min_dist,
        max_distance: p.max_dist,
        base_volume: p.base_volume,
        game_type: p.game_type,
        max_ai_distance: p.max_ai_dist,
    }
}

/// Decodes a whole .ogg file (Ogg Vorbis). Returns null, with the reason, if it
/// isn't one or has no audio.
///
/// # Safety
/// `ogg` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_sound_decode(ogg: NoolithStr) -> *mut NoolithDecodedSound {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            Ok(Box::into_raw(Box::new(NoolithDecodedSound {
                sound: decode_ogg(ogg.bytes())?,
            })))
        })
    }
}

/// # Safety
/// `sound` is null or a handle from `noolith_sound_decode`, not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_sound_free(sound: *mut NoolithDecodedSound) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !sound.is_null() {
            drop(Box::from_raw(sound));
        }
    }
}

/// # Safety
/// `sound` is a live handle; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_sound_info(
    sound: *const NoolithDecodedSound,
    out: *mut NoolithSoundInfo,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let s = &sound.as_ref().ok_or("no sound")?.sound;
            let out = out.as_mut().ok_or("nowhere to put the sound's format")?;
            *out = NoolithSoundInfo {
                channels: s.channels,
                sample_rate: s.sample_rate,
                sample_count: s.samples.len(),
                params: params(&s.params),
            };
            Ok(true)
        })
    }
}

/// Returns the samples, with the channels interleaved. They live as long as the
/// sound.
///
/// # Safety
/// `sound` is a live handle; `count` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_sound_samples(
    sound: *const NoolithDecodedSound,
    count: *mut usize,
) -> *const i16 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        let samples = guard(&[][..], || {
            Ok(sound.as_ref().map_or(&[][..], |s| &s.sound.samples[..]))
        });
        if let Some(count) = count.as_mut() {
            *count = samples.len();
        }
        if samples.is_empty() {
            std::ptr::null()
        } else {
            samples.as_ptr()
        }
    }
}

/// A game's reverb presets (senvironment.xr).
pub struct NoolithSoundEnvironments {
    library: SoundEnvironmentLibrary,
    kept: Kept,
}

/// One preset in X-Ray's units: EAX 2.0 levels in millibels, and times in
/// seconds.
#[repr(C)]
pub struct NoolithSoundEnvironment {
    pub name: NoolithStr,
    pub room: f32,
    pub room_hf: f32,
    pub room_rolloff_factor: f32,
    pub decay_time: f32,
    pub decay_hf_ratio: f32,
    pub reflections: f32,
    pub reflections_delay: f32,
    pub reverb: f32,
    pub reverb_delay: f32,
    /// Metres.
    pub environment_size: f32,
    pub environment_diffusion: f32,
    /// Millibels a metre.
    pub air_absorption_hf: f32,
}

/// The same preset as OpenAL EFX reverb (linear gains), as Unreal's
/// `UReverbEffect` has it.
#[repr(C)]
pub struct NoolithReverb {
    pub density: f32,
    pub diffusion: f32,
    pub gain: f32,
    pub gain_hf: f32,
    pub decay_time: f32,
    pub decay_hf_ratio: f32,
    pub reflections_gain: f32,
    pub reflections_delay: f32,
    pub late_gain: f32,
    pub late_delay: f32,
    pub air_absorption_gain_hf: f32,
    pub room_rolloff_factor: f32,
    /// The "identity" preset: no reverb at all.
    pub silent: bool,
}

/// Reads senvironment.xr's presets, leaving out those older than version 3.
/// Returns null, with the reason, on bad data.
///
/// # Safety
/// `bytes` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_sound_environments_load(
    bytes: NoolithStr,
) -> *mut NoolithSoundEnvironments {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let mut library = SoundEnvironmentLibrary::default();
            library.load(bytes.bytes())?;
            Ok(Box::into_raw(Box::new(NoolithSoundEnvironments {
                library,
                kept: Kept::default(),
            })))
        })
    }
}

/// # Safety
/// `environments` is null or a handle from `noolith_sound_environments_load`,
/// not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_sound_environments_free(
    environments: *mut NoolithSoundEnvironments,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !environments.is_null() {
            drop(Box::from_raw(environments));
        }
    }
}

/// # Safety
/// `environments` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_sound_environments_count(
    environments: *const NoolithSoundEnvironments,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            Ok(environments
                .as_ref()
                .map_or(0, |e| e.library.environments().len()))
        })
    }
}

/// Returns a preset by name, in any case, or -1 if there is none.
///
/// # Safety
/// `environments` is a live handle or null; `name` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_sound_environments_index_of(
    environments: *const NoolithSoundEnvironments,
    name: NoolithStr,
) -> i32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(-1, || {
            Ok(environments
                .as_ref()
                .and_then(|e| e.library.index_of(&name.game()))
                .map_or(-1, |i| i as i32))
        })
    }
}

/// Writes a preset as X-Ray has it. Its name lives in the handle until its next
/// call that gives text. Returns false if there is no such index.
///
/// # Safety
/// `environments` is a live handle; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_sound_environments_get(
    environments: *const NoolithSoundEnvironments,
    index: usize,
    out: *mut NoolithSoundEnvironment,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let environments = environments.as_ref().ok_or("no sound environments")?;
            let out = out.as_mut().ok_or("nowhere to put the preset")?;
            let Some(e) = environments.library.environments().get(index) else {
                return Ok(false);
            };
            let [name] = environments.kept.keep([&e.name]);
            *out = NoolithSoundEnvironment {
                name,
                room: e.room,
                room_hf: e.room_hf,
                room_rolloff_factor: e.room_rolloff_factor,
                decay_time: e.decay_time,
                decay_hf_ratio: e.decay_hf_ratio,
                reflections: e.reflections,
                reflections_delay: e.reflections_delay,
                reverb: e.reverb,
                reverb_delay: e.reverb_delay,
                environment_size: e.environment_size,
                environment_diffusion: e.environment_diffusion,
                air_absorption_hf: e.air_absorption_hf,
            };
            Ok(true)
        })
    }
}

/// Writes a preset as EFX reverb. Returns false if there is no such index.
///
/// # Safety
/// `environments` is a live handle; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_sound_environments_reverb(
    environments: *const NoolithSoundEnvironments,
    index: usize,
    out: *mut NoolithReverb,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let environments = environments.as_ref().ok_or("no sound environments")?;
            let out = out.as_mut().ok_or("nowhere to put the reverb")?;
            let Some(e) = environments.library.environments().get(index) else {
                return Ok(false);
            };
            let r = to_reverb(e);
            *out = NoolithReverb {
                density: r.density,
                diffusion: r.diffusion,
                gain: r.gain,
                gain_hf: r.gain_hf,
                decay_time: r.decay_time,
                decay_hf_ratio: r.decay_hf_ratio,
                reflections_gain: r.reflections_gain,
                reflections_delay: r.reflections_delay,
                late_gain: r.late_gain,
                late_delay: r.late_delay,
                air_absorption_gain_hf: r.air_absorption_gain_hf,
                room_rolloff_factor: r.room_rolloff_factor,
                silent: r.silent,
            };
            Ok(true)
        })
    }
}

/// A level's level.snd_env: triangles, each naming the preset on either side.
pub struct NoolithSoundEnvironmentGeometry {
    geometry: SoundEnvironmentGeometry,
}

/// Reads level.snd_env, finding its presets' names in the presets given (an
/// unknown one is the first preset). Returns null, with the reason, on bad
/// data.
///
/// # Safety
/// `bytes` as [`NoolithStr::bytes`]; `environments` is a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_sound_environment_geometry_load(
    bytes: NoolithStr,
    environments: *const NoolithSoundEnvironments,
) -> *mut NoolithSoundEnvironmentGeometry {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let environments = environments.as_ref().ok_or("no sound environments")?;
            let mut geometry = SoundEnvironmentGeometry::default();
            geometry.load(bytes.bytes(), &environments.library)?;
            Ok(Box::into_raw(Box::new(NoolithSoundEnvironmentGeometry {
                geometry,
            })))
        })
    }
}

/// # Safety
/// `geometry` is null or a handle from
/// `noolith_sound_environment_geometry_load`, not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_sound_environment_geometry_free(
    geometry: *mut NoolithSoundEnvironmentGeometry,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !geometry.is_null() {
            drop(Box::from_raw(geometry));
        }
    }
}

/// # Safety
/// `geometry` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_sound_environment_geometry_triangle_count(
    geometry: *const NoolithSoundEnvironmentGeometry,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            Ok(geometry.as_ref().map_or(0, |g| g.geometry.triangle_count()))
        })
    }
}

/// Returns the preset under a listener at a position in X-Ray space, by X-Ray's
/// ray straight down: an index of the presets it was read with, or -1 if
/// nothing is below. The geometry is kept in Unreal space (cm), as the C++ kept
/// it, so the position is turned into that.
///
/// # Safety
/// `geometry` is a live handle or null; `position` is three readable floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_sound_environment_geometry_query(
    geometry: *const NoolithSoundEnvironmentGeometry,
    position: *const f32,
) -> i32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(-1, || {
            let (Some(geometry), false) = (geometry.as_ref(), position.is_null()) else {
                return Ok(-1);
            };
            let p = std::slice::from_raw_parts(position, 3);
            let at = to_unreal(p[0], p[1], p[2]);
            Ok(geometry
                .geometry
                .query([at.x, at.y, at.z])
                .map_or(-1, |i| i as i32))
        })
    }
}
