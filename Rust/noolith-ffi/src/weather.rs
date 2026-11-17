//! The weather through the C interface (`noolith_data::weather`):
//!
//! - `NoolithWeatherConfigs`: a game's weathers, ambient sounds, dynamic
//!   weather chances and clock, read once.
//! - `NoolithWeatherCycle`: X-Ray's `CEnvironment` state, which blends a
//!   weather's hours.
//!
//! Unreal's NoolithEnvironment.cpp turns these into lights, fog and sky. X-Ray
//! space and units.

use crate::{Kept, NoolithEachStr, NoolithStr, each_text, guard};
use noolith_data::text::to_game_bytes;
use noolith_data::weather::{
    WeatherChances, WeatherConfigs, WeatherCycle, WeatherVec3, parse_game_time,
    pick_dynamic_weather, weather_hour_changed,
};
use std::cell::RefCell;
use std::ffi::c_void;

/// A game's weather configs.
pub struct NoolithWeatherConfigs {
    configs: WeatherConfigs,
    /// Call of Pripyat's dynamic weather chances, read with the configs.
    graph: WeatherChances,
    kept: Kept,
}

/// The game clock (alife.ltx \[alife\]).
#[repr(C)]
pub struct NoolithGameClock {
    /// Game seconds a real second.
    pub time_factor: f32,
    /// Seconds since midnight.
    pub start_time: f32,
}

/// One of an ambient set's sound channels: random sounds around the listener.
#[repr(C)]
pub struct NoolithAmbientChannel {
    pub sounds: *const NoolithStr,
    pub sound_count: usize,
    /// Metres.
    pub min_distance: f32,
    pub max_distance: f32,
    /// In ms: the first sound comes after \[0\]..\[1\], then one every
    /// \[2\]..\[3\].
    pub period: [i32; 4],
}

pub type NoolithEachAmbientChannel =
    Option<unsafe extern "C" fn(user: *mut c_void, channel: *const NoolithAmbientChannel)>;

/// The weather at a moment (`CEnvDescriptorMixer` after `lerp`).
#[repr(C)]
pub struct NoolithWeatherMix {
    pub time: f32,
    pub sun_color: [f32; 3],
    /// The way the sunlight goes (y < 0).
    pub sun_dir: [f32; 3],
    pub hemi_color: [f32; 3],
    pub ambient_color: [f32; 3],
    pub sky_color: [f32; 3],
    pub fog_color: [f32; 3],
    pub fog_density: f32,
    pub fog_distance: f32,
    pub fog_near: f32,
    pub fog_far: f32,
    pub far_plane: f32,
    pub rain_density: f32,
    pub sky_rotation: f32,
    pub clouds_rotation: f32,
    pub clouds_color: [f32; 4],
    pub sun_azimuth: f32,
    pub sky_texture: [NoolithStr; 2],
    pub clouds_texture: [NoolithStr; 2],
    pub blend: f32,
    pub ambient: NoolithStr,
}

/// A weather being played.
pub struct NoolithWeatherCycle {
    cycle: RefCell<WeatherCycle>,
    kept: Kept,
}

fn vec3(v: WeatherVec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

/// Reads a game's weather configs from its config folder on disk ("configs" or
/// "config"). A folder with none gives configs with no weathers.
///
/// # Safety
/// `config_dir` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_weather_configs_new(
    config_dir: NoolithStr,
) -> *mut NoolithWeatherConfigs {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let configs = WeatherConfigs::new(&config_dir.path());
            let graph = configs.dynamic_weather_graph();
            Ok(Box::into_raw(Box::new(NoolithWeatherConfigs {
                configs,
                graph,
                kept: Kept::default(),
            })))
        })
    }
}

/// # Safety
/// `configs` is null or a handle from `noolith_weather_configs_new`, not used
/// again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_weather_configs_free(configs: *mut NoolithWeatherConfigs) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !configs.is_null() {
            drop(Box::from_raw(configs));
        }
    }
}

/// Gives the weathers' names to `each`, lower case and sorted.
///
/// # Safety
/// `configs` is a live handle; `each` is null or callable with `user`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_weather_configs_each_name(
    configs: *const NoolithWeatherConfigs,
    each: NoolithEachStr,
    user: *mut c_void,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            if let Some(configs) = configs.as_ref() {
                for name in configs.configs.names() {
                    each_text(each, user, &name);
                }
            }
            Ok(())
        })
    }
}

/// Writes the game clock of alife.ltx: 10 game seconds a second from 9 in the
/// morning if it has none.
///
/// # Safety
/// `configs` is a live handle; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_weather_configs_clock(
    configs: *const NoolithWeatherConfigs,
    out: *mut NoolithGameClock,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let configs = configs.as_ref().ok_or("no weather configs")?;
            let out = out.as_mut().ok_or("nowhere to put the clock")?;
            let clock = configs.configs.clock();
            *out = NoolithGameClock {
                time_factor: clock.time_factor,
                start_time: clock.start_time,
            };
            Ok(true)
        })
    }
}

/// Gives the sound channels of an ambient set (a name the weather's hours give)
/// to `each`, one at a time. The channel and its text live for the call.
///
/// # Safety
/// `configs` is a live handle; `ambient` as [`NoolithStr::bytes`]; `each` is
/// null or callable with `user`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_weather_configs_each_ambient_channel(
    configs: *const NoolithWeatherConfigs,
    ambient: NoolithStr,
    each: NoolithEachAmbientChannel,
    user: *mut c_void,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            let (Some(configs), Some(each)) = (configs.as_ref(), each) else {
                return Ok(());
            };
            for channel in configs.configs.ambient_channels(&ambient.game()) {
                let bytes: Vec<Vec<u8>> = channel.sounds.iter().map(|s| to_game_bytes(s)).collect();
                let sounds: Vec<NoolithStr> = bytes.iter().map(|b| NoolithStr::of(b)).collect();
                let out = NoolithAmbientChannel {
                    sounds: if sounds.is_empty() {
                        std::ptr::null()
                    } else {
                        sounds.as_ptr()
                    },
                    sound_count: sounds.len(),
                    min_distance: channel.min_distance,
                    max_distance: channel.max_distance,
                    period: channel.period,
                };
                each(user, &out);
            }
            Ok(())
        })
    }
}

/// Returns whether the game has dynamic weather chances (Call of Pripyat).
///
/// # Safety
/// `configs` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_weather_configs_has_dynamic(
    configs: *const NoolithWeatherConfigs,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            Ok(configs.as_ref().is_some_and(|c| !c.graph.is_empty()))
        })
    }
}

/// Returns the next dynamic weather by the chances (level_weathers.script) for
/// a random number from 0 to 1, or empty if the game has none. The text lives
/// in the configs until their next call that gives text.
///
/// # Safety
/// `configs` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_weather_configs_pick_dynamic(
    configs: *const NoolithWeatherConfigs,
    random: f32,
) -> NoolithStr {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(NoolithStr::EMPTY, || {
            let Some(configs) = configs.as_ref() else {
                return Ok(NoolithStr::EMPTY);
            };
            let next = pick_dynamic_weather(&configs.graph, random).unwrap_or("");
            let [next] = configs.kept.keep([next]);
            Ok(next)
        })
    }
}

/// Returns whether a new game hour has begun between two times of day, when the
/// dynamic weather picks again.
#[unsafe(no_mangle)]
pub extern "C" fn noolith_weather_hour_changed(previous_time: f32, time: f32) -> bool {
    weather_hour_changed(previous_time, time)
}

/// Reads "9:00:00" or "21:30" as seconds since midnight. Returns false if it
/// isn't a time.
///
/// # Safety
/// `text` as [`NoolithStr::bytes`]; `seconds` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_weather_parse_time(text: NoolithStr, seconds: *mut f32) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let Some(time) = parse_game_time(&text.game()) else {
                return Ok(false);
            };
            if let Some(seconds) = seconds.as_mut() {
                *seconds = time;
            }
            Ok(true)
        })
    }
}

/// Makes a weather cycle with no weather yet.
#[unsafe(no_mangle)]
pub extern "C" fn noolith_weather_cycle_new() -> *mut NoolithWeatherCycle {
    Box::into_raw(Box::new(NoolithWeatherCycle {
        cycle: RefCell::new(WeatherCycle::default()),
        kept: Kept::default(),
    }))
}

/// # Safety
/// `cycle` is null or a handle from `noolith_weather_cycle_new`, not used
/// again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_weather_cycle_free(cycle: *mut NoolithWeatherCycle) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !cycle.is_null() {
            drop(Box::from_raw(cycle));
        }
    }
}

/// `CEnvironment::SetWeather`, with the weather's hours read from the configs
/// (in any case): at once when forced, otherwise over to the new weather from
/// its next hour. Returns false, with the reason, if the game has no such
/// weather. `key_count`, if not null, gets its number of hours.
///
/// # Safety
/// `cycle` and `configs` are live handles; `name` as [`NoolithStr::bytes`];
/// `key_count` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_weather_cycle_set(
    cycle: *const NoolithWeatherCycle,
    configs: *const NoolithWeatherConfigs,
    name: NoolithStr,
    forced: bool,
    key_count: *mut usize,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let cycle = cycle.as_ref().ok_or("no weather cycle")?;
            let configs = configs.as_ref().ok_or("no weather configs")?;
            let name = name.game();
            let keys = configs.configs.load(&name);
            if keys.is_empty() {
                return Err(format!("no weather {name}"));
            }
            if let Some(key_count) = key_count.as_mut() {
                *key_count = keys.len();
            }
            cycle.cycle.borrow_mut().set_weather(&name, keys, forced);
            Ok(true)
        })
    }
}

/// `CEnvironment::Invalidate`: chooses the hours to blend again, after the
/// clock jumps.
///
/// # Safety
/// `cycle` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_weather_cycle_invalidate(cycle: *const NoolithWeatherCycle) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            if let Some(cycle) = cycle.as_ref() {
                cycle.cycle.borrow_mut().invalidate();
            }
            Ok(())
        })
    }
}

/// # Safety
/// `cycle` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_weather_cycle_has_weather(
    cycle: *const NoolithWeatherCycle,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            Ok(cycle
                .as_ref()
                .is_some_and(|c| c.cycle.borrow().has_weather()))
        })
    }
}

/// Returns the weather's name as it was set. It lives in the cycle until its
/// next call that gives text.
///
/// # Safety
/// `cycle` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_weather_cycle_name(
    cycle: *const NoolithWeatherCycle,
) -> NoolithStr {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(NoolithStr::EMPTY, || {
            let Some(cycle) = cycle.as_ref() else {
                return Ok(NoolithStr::EMPTY);
            };
            let name = cycle.cycle.borrow().name().to_string();
            let [name] = cycle.kept.keep([&name]);
            Ok(name)
        })
    }
}

/// Writes the weather at a time of day (seconds since midnight). Its text lives
/// in the cycle until its next call that gives text. Returns false if the cycle
/// has no weather.
///
/// # Safety
/// `cycle` is a live handle; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_weather_cycle_evaluate(
    cycle: *const NoolithWeatherCycle,
    time_of_day: f32,
    out: *mut NoolithWeatherMix,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let cycle = cycle.as_ref().ok_or("no weather cycle")?;
            let out = out.as_mut().ok_or("nowhere to put the weather")?;
            if !cycle.cycle.borrow().has_weather() {
                return Ok(false);
            }
            let m = cycle.cycle.borrow_mut().evaluate(time_of_day);
            let [sky0, sky1, clouds0, clouds1, ambient] = cycle.kept.keep([
                &m.sky_texture[0],
                &m.sky_texture[1],
                &m.clouds_texture[0],
                &m.clouds_texture[1],
                &m.ambient,
            ]);
            *out = NoolithWeatherMix {
                time: m.time,
                sun_color: vec3(m.sun_color),
                sun_dir: vec3(m.sun_dir),
                hemi_color: vec3(m.hemi_color),
                ambient_color: vec3(m.ambient_color),
                sky_color: vec3(m.sky_color),
                fog_color: vec3(m.fog_color),
                fog_density: m.fog_density,
                fog_distance: m.fog_distance,
                fog_near: m.fog_near,
                fog_far: m.fog_far,
                far_plane: m.far_plane,
                rain_density: m.rain_density,
                sky_rotation: m.sky_rotation,
                clouds_rotation: m.clouds_rotation,
                clouds_color: [
                    m.clouds_color.x,
                    m.clouds_color.y,
                    m.clouds_color.z,
                    m.clouds_color.w,
                ],
                sun_azimuth: m.sun_azimuth,
                sky_texture: [sky0, sky1],
                clouds_texture: [clouds0, clouds1],
                blend: m.blend,
                ambient,
            };
            Ok(true)
        })
    }
}
