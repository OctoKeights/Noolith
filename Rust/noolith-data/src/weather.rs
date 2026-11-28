//! The games' day and night cycle and weather, as X-Ray's `CEnvironment`
//! (OpenXRay xrEngine/Environment.cpp and Environment_misc.cpp) reads and
//! blends them. The port of `Converter/NoolithData/src/Weather.cpp`. X-Ray
//! space (x right, y up, z forward) and X-Ray units (metres, radians, seconds
//! since midnight). The game module turns the result into Unreal's lights, fog
//! and sky.
//!
//! Reading ([`WeatherConfigs`]), from a game's config folder ("configs" or
//! "config"):
//! - Call of Pripyat: environment/weathers/<name>.ltx, one `[hh:mm:ss]` section
//!   per hour (`CEnvironment::load_weathers`, Call of Pripyat style).
//! - Shadow of Chernobyl and Clear Sky: `[weathers]` in
//!   weathers/environment.ltx (and the files it #includes), "name = cycle
//!   section", whose lines are "hh:mm:ss = hour section" (Shadow of Chernobyl
//!   style).
//! - Call of Pripyat's dynamic weather chances
//!   (environment/dynamic_weather_graphs.ltx).
//! - The ambient sound sets the hours name (`CEnvAmbient::load`,
//!   `SSndChannel::load`).
//! - The game clock of alife.ltx (`time_factor`, `start_time`).
//!
//! Blending ([`WeatherCycle`]): `CEnvironment::SelectEnvs`, `TimeWeight`,
//! `SetWeatherFX` / `StartWeatherFXFromTime` and `CEnvDescriptorMixer::lerp`,
//! with the sun from `CEnvDescriptorMixer::calculate_dynamic_sun_dir`. The
//! levels' environment modifiers (level.env_mod, `CEnvModifier`) are not here.
//!
//! Names and values out of the configs are game strings, as the ini has them.

use crate::cpp::{clamp_f32, f32_to_i32};
use crate::ini::{DiskFiles, Ini, IniFiles, Section, get_item, item_count};
use crate::text::{atof, from_game_bytes, lower, strtof, strtol};

/// X-Ray's `DAY_LENGTH` (Environment.h).
pub const WEATHER_DAY_LENGTH: f32 = 86400.0;

const PI: f32 = std::f32::consts::PI;
/// X-Ray's `EPS`.
const EPS: f32 = 0.000_010_0;

/// X-Ray's `Fvector3`: a colour (x, y, z = r, g, b) or a direction in X-Ray
/// space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeatherVec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// `Fvector4`: `clouds_color` (r, g, b, a = cover).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeatherVec4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

/// Towards the ground.
const DOWN: WeatherVec3 = WeatherVec3 {
    x: 0.0,
    y: -1.0,
    z: 0.0,
};

/// One hour of a weather: `CEnvDescriptor`, as `CEnvDescriptor::load` reads it.
/// Lines the game requires but a config lacks are left at the defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct WeatherKey {
    /// `exec_time`: seconds since midnight, from the "hh:mm:ss" name.
    pub time: f32,
    /// `sun_color`.
    pub sun_color: WeatherVec3,
    /// `hemisphere_color` (or `hemi_color`).
    pub hemi_color: WeatherVec3,
    /// `ambient_color` (Call of Pripyat) or `ambient` (the older games).
    pub ambient_color: WeatherVec3,
    /// `sky_color`, halved for Shadow of Chernobyl style weathers, as X-Ray does.
    pub sky_color: WeatherVec3,
    /// `fog_color`.
    pub fog_color: WeatherVec3,
    /// `fog_density`.
    pub fog_density: f32,
    /// `fog_distance`, in metres.
    pub fog_distance: f32,
    /// `far_plane`, in metres.
    pub far_plane: f32,
    /// `rain_density`, 0..1.
    pub rain_density: f32,
    /// `wind_direction`, in radians.
    pub wind_direction: f32,
    /// `wind_velocity` (`0..1000` in X-Ray weather configs).
    pub wind_velocity: f32,
    /// `sky_rotation`, in radians.
    pub sky_rotation: f32,
    /// `clouds_rotation` in radians, or `sky_rotation` if it is missing.
    pub clouds_rotation: f32,
    /// `clouds_color`: rgb x 0.5 x the fifth value (the multiplier), with w as
    /// given.
    pub clouds_color: WeatherVec4,
    /// `sun_azimuth` (radians, from 0..360 degrees), which turns the dynamic sun.
    pub sun_azimuth: f32,
    /// `sun_dir` (Shadow of Chernobyl and Clear Sky: "pitch, heading" in degrees)
    /// gives the hour its own fixed sun. Call of Pripyat's `sun_altitude` and
    /// `sun_longitude` are read into `sun_dir` too, but it uses the dynamic sun.
    pub own_sun_dir: bool,
    /// Towards the ground.
    pub sun_dir: WeatherVec3,
    /// `sky_texture`, such as "sky\\sky_14_cube".
    pub sky_texture: String,
    /// `clouds_texture`, such as "sky\\sky_oblaka".
    pub clouds_texture: String,
    /// The ambient sound set: "ambient" (Call of Pripyat) or "env_ambient" (the
    /// older games), in lower case.
    pub ambient: String,
}

impl Default for WeatherKey {
    fn default() -> WeatherKey {
        WeatherKey {
            time: 0.0,
            sun_color: WeatherVec3::default(),
            hemi_color: WeatherVec3::default(),
            ambient_color: WeatherVec3::default(),
            sky_color: WeatherVec3::default(),
            fog_color: WeatherVec3::default(),
            fog_density: 0.0,
            fog_distance: 1000.0,
            far_plane: 400.0,
            rain_density: 0.0,
            wind_direction: 0.0,
            wind_velocity: 0.0,
            sky_rotation: 0.0,
            clouds_rotation: 0.0,
            clouds_color: WeatherVec4::default(),
            sun_azimuth: 0.0,
            own_sun_dir: false,
            sun_dir: DOWN,
            sky_texture: String::new(),
            clouds_texture: String::new(),
            ambient: String::new(),
        }
    }
}

/// One of an ambient set's sound channels (`CEnvAmbient::SSndChannel`): random
/// sounds around the listener.
#[derive(Clone, Debug, PartialEq)]
pub struct WeatherSoundChannel {
    /// The sounds.
    pub sounds: Vec<String>,
    /// `sound_dist` or `min_distance`, in metres.
    pub min_distance: f32,
    /// `sound_dist` or `max_distance`.
    pub max_distance: f32,
    /// In ms: the first sound comes after [0]..[1], then one every [2]..[3].
    pub period: [i32; 4],
}

impl Default for WeatherSoundChannel {
    fn default() -> WeatherSoundChannel {
        WeatherSoundChannel {
            sounds: Vec::new(),
            min_distance: 10.0,
            max_distance: 50.0,
            period: [0; 4],
        }
    }
}

/// Call of Pripyat's dynamic weather chances: (weather, chance).
pub type WeatherChances = Vec<(String, f32)>;

/// The game clock (alife.ltx \[alife\]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameClock {
    /// `time_factor`: game seconds per real second.
    pub time_factor: f32,
    /// `start_time`.
    pub start_time: f32,
}

impl Default for GameClock {
    fn default() -> GameClock {
        GameClock {
            time_factor: 10.0,
            start_time: 9.0 * 3600.0,
        }
    }
}

fn deg_to_rad(degrees: f32) -> f32 {
    degrees * (PI / 180.0)
}

fn value<'a>(s: &'a Section, line: &str) -> Option<&'a str> {
    s.find(line)
        .filter(|item| item.has_value)
        .map(|item| item.value.as_str())
}

fn has(s: &Section, line: &str) -> bool {
    s.find(line).is_some()
}

/// `sscanf(value, "%f,%f,...")` or `"%d,%d,..."`, as `CInifile`'s
/// `r_fvector*` and `r_ivector*`: reads numbers with `parse` (which gives a
/// number and the bytes it took) into `out` while they are separated by
/// commas, and returns how many it read.
fn scan<T>(value: Option<&str>, out: &mut [T], parse: fn(&str) -> (T, usize)) -> usize {
    let Some(mut p) = value else { return 0 };
    let mut n = 0;
    for slot in out.iter_mut() {
        let (v, length) = parse(p);
        if length == 0 {
            break;
        }
        *slot = v;
        n += 1;
        let Some(rest) = p[length..].strip_prefix(',') else {
            break;
        };
        p = rest;
    }
    n
}

fn scan_floats(value: Option<&str>, out: &mut [f32]) -> usize {
    scan(value, out, strtof)
}

fn scan_ints(value: Option<&str>, out: &mut [i32]) -> usize {
    scan(value, out, strtol)
}

/// C's `atoi`.
fn atoi(text: &str) -> i32 {
    strtol(text).0
}

/// `r_float` (`atof`), or `fallback` if the line is missing.
fn float(s: &Section, line: &str, fallback: f32) -> f32 {
    match value(s, line) {
        Some(v) => atof(v) as f32,
        None if has(s, line) => 0.0,
        None => fallback,
    }
}

/// `r_fvector3`: missing numbers stay 0.
fn vec3(s: &Section, line: &str) -> WeatherVec3 {
    let mut v = [0.0f32; 3];
    scan_floats(value(s, line), &mut v);
    WeatherVec3 {
        x: v[0],
        y: v[1],
        z: v[2],
    }
}

fn string(s: &Section, line: &str) -> String {
    value(s, line).unwrap_or_default().to_string()
}

fn lerp3(a: &WeatherVec3, b: &WeatherVec3, f: f32) -> WeatherVec3 {
    WeatherVec3 {
        x: a.x + (b.x - a.x) * f,
        y: a.y + (b.y - a.y) * f,
        z: a.z + (b.z - a.z) * f,
    }
}

fn lerp4(a: &WeatherVec4, b: &WeatherVec4, f: f32) -> WeatherVec4 {
    WeatherVec4 {
        x: a.x + (b.x - a.x) * f,
        y: a.y + (b.y - a.y) * f,
        z: a.z + (b.z - a.z) * f,
        w: a.w + (b.w - a.w) * f,
    }
}

fn lerp(a: f32, b: f32, f: f32) -> f32 {
    (1.0 - f) * a + f * b
}

fn normalize(v: WeatherVec3) -> WeatherVec3 {
    let length = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
    if length > 1e-12 {
        WeatherVec3 {
            x: v.x / length,
            y: v.y / length,
            z: v.z / length,
        }
    } else {
        DOWN
    }
}

/// `CEnvDescriptor::load`. `old_style` is for a Shadow of Chernobyl or Clear
/// Sky hour section (section given), with the older names.
fn make_key(time: f32, s: &Section, old_style: bool) -> WeatherKey {
    let mut key = WeatherKey {
        time,
        sky_texture: string(s, "sky_texture"),
        clouds_texture: string(s, "clouds_texture"),
        ..Default::default()
    };

    // `clouds_color` = r, g, b, a[, multiplier]: rgb x 0.5 x multiplier. `sscanf`
    // leaves a missing multiplier at 0, so four values give black clouds.
    if let Some(clouds) = value(s, "clouds_color") {
        let mut v = [1.0f32, 1.0, 1.0, 1.0, 0.0];
        scan_floats(Some(clouds), &mut v);
        key.clouds_color = WeatherVec4 {
            x: v[0] * 0.5 * v[4],
            y: v[1] * 0.5 * v[4],
            z: v[2] * 0.5 * v[4],
            w: v[3],
        };
    }

    key.sky_color = vec3(s, "sky_color");
    if old_style {
        key.sky_color.x *= 0.5;
        key.sky_color.y *= 0.5;
        key.sky_color.z *= 0.5;
    }
    key.sky_rotation = if has(s, "sky_rotation") {
        deg_to_rad(float(s, "sky_rotation", 0.0))
    } else {
        0.0
    };
    key.clouds_rotation = if has(s, "clouds_rotation") {
        deg_to_rad(float(s, "clouds_rotation", 0.0))
    } else {
        key.sky_rotation
    };

    key.far_plane = float(s, "far_plane", key.far_plane);
    key.fog_color = vec3(s, "fog_color");
    key.fog_density = float(s, "fog_density", 0.0);
    key.fog_distance = float(s, "fog_distance", key.fog_distance);
    key.rain_density = clamp_f32(float(s, "rain_density", 0.0), 0.0, 1.0);
    key.wind_direction = deg_to_rad(float(s, "wind_direction", 0.0));
    key.wind_velocity = clamp_f32(float(s, "wind_velocity", 0.0), 0.0, 1000.0);

    key.hemi_color = if has(s, "hemisphere_color") {
        vec3(s, "hemisphere_color")
    } else {
        vec3(s, "hemi_color")
    };
    key.sun_color = vec3(s, "sun_color");
    key.ambient_color = vec3(
        s,
        if old_style {
            "ambient"
        } else {
            "ambient_color"
        },
    );
    key.ambient = lower(&string(
        s,
        if old_style { "env_ambient" } else { "ambient" },
    ));

    // `sun_dir` = pitch, heading (degrees): the hour's own sun. Otherwise
    // `sun_altitude` and `sun_longitude`, as `sun_dir.setHP(deg2rad(y),
    // deg2rad(x))`.
    let mut sun = [0.0f32; 2];
    if has(s, "sun_dir") {
        scan_floats(value(s, "sun_dir"), &mut sun);
        key.own_sun_dir = true;
        key.sun_dir = direction_from_hp(deg_to_rad(sun[1]), deg_to_rad(sun[0]));
    } else if has(s, "sun_altitude") || has(s, "sun_longitude") {
        sun[1] = float(s, "sun_altitude", 0.0);
        sun[0] = float(s, "sun_longitude", 0.0);
        key.sun_dir = direction_from_hp(deg_to_rad(sun[1]), deg_to_rad(sun[0]));
    }

    // `sun_azimuth`, or else openxray.ltx's [environment] `sun_dir_azimuth` (0),
    // clamped to 0..360 degrees.
    key.sun_azimuth = deg_to_rad(clamp_f32(float(s, "sun_azimuth", 0.0), 0.0, 360.0));
    key
}

fn sort_keys(keys: &mut [WeatherKey]) {
    // A stable sort, as `std::stable_sort`: hours of one time stay in the order
    // they were read.
    keys.sort_by(|a, b| {
        a.time
            .partial_cmp(&b.time)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

/// Returns the first hour at or after a time.
fn first_at_or_after(keys: &[WeatherKey], time: f32) -> usize {
    keys.partition_point(|k| k.time < time)
}

/// Reads "9:00:00" or "21:30" as seconds since midnight. Returns nothing if it
/// isn't a time.
pub fn parse_game_time(text: &str) -> Option<f32> {
    let parts: Vec<&str> = text.split(':').collect();
    if !(2..=3).contains(&parts.len()) || !parts.iter().all(|part| is_digits(part)) {
        return None;
    }
    let number = |part: &str| atoi(part) as f32;
    let seconds = parts.get(2).map_or(0.0, |part| number(part));
    Some(number(parts[0]) * 3600.0 + number(parts[1]) * 60.0 + seconds)
}

/// `Fvector::setHP(heading, pitch)`: returns the direction with that heading
/// and pitch (radians).
pub fn direction_from_hp(heading: f32, pitch: f32) -> WeatherVec3 {
    let (ch, cp, sh, sp) = (heading.cos(), pitch.cos(), heading.sin(), pitch.sin());
    WeatherVec3 {
        x: -cp * sh,
        y: sp,
        z: cp * ch,
    }
}

/// `CEnvDescriptorMixer::calculate_dynamic_sun_dir`: the sun's real position at
/// the game time (seconds), at the Zone (latitude 50.27 and longitude -30.4, as
/// in the game), turned by `azimuth` (radians). With it comes the blend: the
/// sun's colour fades out below 1..3 degrees of elevation.
pub fn dynamic_sun_direction(game_time: f32, azimuth: f32) -> (WeatherVec3, f32) {
    let g = deg_to_rad((360.0 / 365.25) * (180.0 + game_time / WEATHER_DAY_LENGTH));

    // Declination.
    let d = 0.396372 - 22.91327 * g.cos() + 4.02543 * g.sin() - 0.387205 * (2.0 * g).cos()
        + 0.051967 * (2.0 * g).sin()
        - 0.154527 * (3.0 * g).cos()
        + 0.084798 * (3.0 * g).sin();

    // The time correction for the solar angle.
    let tc = 0.004297 + 0.107029 * g.cos()
        - 1.837877 * g.sin()
        - 0.837378 * (2.0 * g).cos()
        - 2.340475 * (2.0 * g).sin();

    let longitude: f32 = -30.4; // degrees
    let mut sha = (game_time / (WEATHER_DAY_LENGTH / 24.0) - 12.0) * 15.0 + longitude + tc;
    if sha > 180.0 {
        sha -= 360.0;
    }
    if sha < -180.0 {
        sha += 360.0;
    }

    let latitude_r = deg_to_rad(50.27);
    let cos_sza = clamp_f32(
        latitude_r.sin() * deg_to_rad(d).sin()
            + latitude_r.cos() * deg_to_rad(d).cos() * deg_to_rad(sha).cos(),
        -1.0,
        1.0,
    );
    let sza = cos_sza.acos();
    let mut sea = PI / 2.0 - sza;

    let mut cos_az = 0.0f32;
    let sin_sza_cos_lat = sza.sin() * latitude_r.cos();
    if sin_sza_cos_lat.abs() >= 0.000_000_1 {
        // `!fis_zero` (`EPS_S`).
        cos_az = (deg_to_rad(d).sin() - latitude_r.sin() * sza.cos()) / sin_sza_cos_lat;
    }
    cos_az = clamp_f32(cos_az, -1.0, 1.0);
    let mut az = cos_az.acos() + azimuth;

    let (min_elevation, full_elevation) = (deg_to_rad(1.0), deg_to_rad(3.0));
    if sea < min_elevation {
        sea = min_elevation;
    }
    let blend = clamp_f32(
        (sea - min_elevation) / (full_elevation - min_elevation),
        0.0,
        1.0,
    );
    sea = -sea;
    if sha < 0.0 {
        az = 2.0 * PI - az;
    }
    (direction_from_hp(az, sea), blend)
}

/// `CEnvironment::TimeWeight`: returns how far `val` is from `min_time` to
/// `max_time` (times of day, wrapping at midnight), or 0 outside.
pub fn weather_time_weight(val: f32, min_time: f32, max_time: f32) -> f32 {
    // `TimeDiff`: from prev to cur, through midnight if need be.
    let time_diff = |prev: f32, cur: f32| {
        if prev > cur {
            (WEATHER_DAY_LENGTH - prev) + cur
        } else {
            cur - prev
        }
    };
    let mut weight = 0.0f32;
    let length = time_diff(min_time, max_time);
    if length.abs() >= EPS {
        if min_time > max_time {
            if val >= min_time || val <= max_time {
                weight = time_diff(min_time, val) / length;
            }
        } else if val >= min_time && val <= max_time {
            weight = time_diff(min_time, val) / length;
        }
        weight = clamp_f32(weight, 0.0, 1.0);
    }
    weight
}

/// The weather at a moment: `CEnvDescriptorMixer` after `lerp`.
#[derive(Clone, Debug, PartialEq)]
pub struct WeatherMix {
    /// The game time it is for.
    pub time: f32,
    /// Faded near the horizon when the sun is dynamic.
    pub sun_color: WeatherVec3,
    /// The way the sunlight goes (y < 0).
    pub sun_dir: WeatherVec3,
    pub hemi_color: WeatherVec3,
    pub ambient_color: WeatherVec3,
    pub sky_color: WeatherVec3,
    pub fog_color: WeatherVec3,
    pub fog_density: f32,
    pub fog_distance: f32,
    /// (1 - fog_density) * 0.85 * fog_distance: X-Ray's fog starts here (metres).
    pub fog_near: f32,
    /// 0.99 * fog_distance: and is full here.
    pub fog_far: f32,
    pub far_plane: f32,
    pub rain_density: f32,
    pub wind_direction: f32,
    pub wind_velocity: f32,
    pub sky_rotation: f32,
    pub clouds_rotation: f32,
    pub clouds_color: WeatherVec4,
    pub sun_azimuth: f32,
    /// The two hours' sky cube maps, mixed by `blend`. X-Ray draws both when both
    /// hours name one, and otherwise the nearer hour's is in both.
    pub sky_texture: [String; 2],
    /// The two hours' cloud textures, the same way.
    pub clouds_texture: [String; 2],
    pub blend: f32,
    /// The nearer hour's ambient set. X-Ray draws it at random each frame with the
    /// blend as the chance: the same thing, without switching back and forth.
    pub ambient: String,
}

impl Default for WeatherMix {
    fn default() -> WeatherMix {
        WeatherMix {
            time: 0.0,
            sun_color: WeatherVec3::default(),
            sun_dir: DOWN,
            hemi_color: WeatherVec3::default(),
            ambient_color: WeatherVec3::default(),
            sky_color: WeatherVec3::default(),
            fog_color: WeatherVec3::default(),
            fog_density: 0.0,
            fog_distance: 1000.0,
            fog_near: 0.0,
            fog_far: 0.0,
            far_plane: 400.0,
            rain_density: 0.0,
            wind_direction: 0.0,
            wind_velocity: 0.0,
            sky_rotation: 0.0,
            clouds_rotation: 0.0,
            clouds_color: WeatherVec4::default(),
            sun_azimuth: 0.0,
            sky_texture: [String::new(), String::new()],
            clouds_texture: [String::new(), String::new()],
            blend: 0.0,
            ambient: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
struct ActiveWeatherFx {
    name: String,
    keys: Vec<WeatherKey>,
    time: f32,
    end_time: f32,
}

fn mix_keys(a: &WeatherKey, b: &WeatherKey, f: f32, game_time: f32) -> WeatherMix {
    let mut m = WeatherMix {
        time: game_time,
        clouds_color: lerp4(&a.clouds_color, &b.clouds_color, f),
        sky_rotation: lerp(a.sky_rotation, b.sky_rotation, f),
        clouds_rotation: lerp(a.clouds_rotation, b.clouds_rotation, f),
        far_plane: lerp(a.far_plane, b.far_plane, f),
        fog_color: lerp3(&a.fog_color, &b.fog_color, f),
        fog_density: lerp(a.fog_density, b.fog_density, f),
        fog_distance: lerp(a.fog_distance, b.fog_distance, f),
        rain_density: lerp(a.rain_density, b.rain_density, f),
        wind_direction: lerp(a.wind_direction, b.wind_direction, f),
        wind_velocity: lerp(a.wind_velocity, b.wind_velocity, f),
        sky_color: lerp3(&a.sky_color, &b.sky_color, f),
        ambient_color: lerp3(&a.ambient_color, &b.ambient_color, f),
        hemi_color: lerp3(&a.hemi_color, &b.hemi_color, f),
        sun_color: lerp3(&a.sun_color, &b.sun_color, f),
        sun_azimuth: lerp(a.sun_azimuth, b.sun_azimuth, f),
        blend: f,
        ambient: if f < 0.5 {
            a.ambient.clone()
        } else {
            b.ambient.clone()
        },
        ..Default::default()
    };
    m.fog_near = (1.0 - m.fog_density) * 0.85 * m.fog_distance;
    m.fog_far = 0.99 * m.fog_distance;
    if a.own_sun_dir && b.own_sun_dir {
        m.sun_dir = normalize(lerp3(&a.sun_dir, &b.sun_dir, f));
    } else {
        let (direction, blend) = dynamic_sun_direction(game_time, m.sun_azimuth);
        m.sun_dir = direction;
        m.sun_color.x *= blend;
        m.sun_color.y *= blend;
        m.sun_color.z *= blend;
    }
    let pair = |x: &str, y: &str| -> [String; 2] {
        if !x.is_empty() && !y.is_empty() {
            [x.to_string(), y.to_string()]
        } else {
            let nearer = if f < 0.5 { x } else { y };
            [nearer.to_string(), nearer.to_string()]
        }
    };
    m.sky_texture = pair(&a.sky_texture, &b.sky_texture);
    m.clouds_texture = pair(&a.clouds_texture, &b.clouds_texture);
    m
}

fn key_from_mix(time: f32, m: &WeatherMix, template: &WeatherKey) -> WeatherKey {
    let pick = |pair: &[String; 2]| {
        if m.blend < 0.5 {
            pair[0].clone()
        } else {
            pair[1].clone()
        }
    };
    WeatherKey {
        time,
        sun_color: m.sun_color,
        hemi_color: m.hemi_color,
        ambient_color: m.ambient_color,
        sky_color: m.sky_color,
        fog_color: m.fog_color,
        fog_density: m.fog_density,
        fog_distance: m.fog_distance,
        far_plane: m.far_plane,
        rain_density: m.rain_density,
        wind_direction: m.wind_direction,
        wind_velocity: m.wind_velocity,
        sky_rotation: m.sky_rotation,
        clouds_rotation: m.clouds_rotation,
        clouds_color: m.clouds_color,
        sun_azimuth: m.sun_azimuth,
        own_sun_dir: template.own_sun_dir,
        sun_dir: m.sun_dir,
        sky_texture: pick(&m.sky_texture),
        clouds_texture: pick(&m.clouds_texture),
        ambient: m.ambient.clone(),
    }
}

/// `CEnvironment`'s weather state: the current weather, and the two hours it is
/// blending between. Weather changes made with `forced` = false keep the hours
/// being blended, and the new weather's take over as the clock passes the next
/// one (`CEnvironment::SelectEnvs`): the weather turns over an hour.
#[derive(Clone, Debug, Default)]
pub struct WeatherCycle {
    name: String,
    keys: Vec<WeatherKey>,
    /// `Current\[0\]` and `Current\[1\]`: copies (they can be from the previous
    /// weather).
    current: [WeatherKey; 2],
    selected: bool,
    fx: Option<ActiveWeatherFx>,
}

impl WeatherCycle {
    /// `CEnvironment::SetWeather`. `keys` are sorted by time
    /// ([`WeatherConfigs::load`]), at least one. With `forced`, the change is at
    /// once, and otherwise it goes over to the new weather from its next hour.
    pub fn set_weather(&mut self, name: &str, keys: Vec<WeatherKey>, forced: bool) {
        if keys.is_empty() {
            return;
        }
        self.name = name.to_string();
        self.keys = keys;
        if forced {
            self.selected = false;
        }
    }

    /// `CEnvironment::StartWeatherFXFromTime` / `SetWeatherFX`: plays a one-shot
    /// weather effect (`fx_surge_day_3`, ...) starting `from_time` game seconds in.
    pub fn start_weather_fx(
        &mut self,
        name: &str,
        mut keys: Vec<WeatherKey>,
        from_time: f32,
        game_time: f32,
    ) -> bool {
        if keys.is_empty() || !from_time.is_finite() || from_time < 0.0 {
            return false;
        }
        let end_time = keys.last().map_or(0.0, |k| k.time);
        if end_time <= 0.0 || from_time >= end_time {
            return false;
        }
        if from_time == 0.0 && !self.keys.is_empty() && keys.len() >= 2 && keys[1].time > 0.0 {
            self.fx = None;
            let now = self.evaluate(game_time);
            keys[0] = key_from_mix(0.0, &now, &keys[0]);
        }
        self.fx = Some(ActiveWeatherFx {
            name: name.to_string(),
            keys,
            time: from_time,
            end_time,
        });
        true
    }

    /// `CEnvironment::StopWFX`: ends any playing weather effect and resumes the
    /// regular weather cycle.
    pub fn stop_weather_fx(&mut self) {
        if self.fx.take().is_some() {
            self.selected = false;
        }
    }

    /// Advances an active weather effect by `game_seconds`, stopping it once it
    /// reaches its final key.
    pub fn advance_fx(&mut self, game_seconds: f32) {
        let finished = if let Some(fx) = &mut self.fx {
            fx.time += game_seconds.max(0.0);
            fx.time >= fx.end_time
        } else {
            false
        };
        if finished {
            self.stop_weather_fx();
        }
    }

    pub fn is_wfx_playing(&self) -> bool {
        self.fx.is_some()
    }

    pub fn wfx_time(&self) -> f32 {
        self.fx.as_ref().map_or(0.0, |fx| fx.time)
    }

    pub fn fx_name(&self) -> Option<&str> {
        self.fx.as_ref().map(|fx| fx.name.as_str())
    }

    /// `CEnvironment::Invalidate`: the hours are chosen again, after the clock
    /// jumps.
    pub fn invalidate(&mut self) {
        self.selected = false;
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn has_weather(&self) -> bool {
        !self.keys.is_empty()
    }

    pub fn keys(&self) -> &[WeatherKey] {
        &self.keys
    }

    fn select(&mut self, game_time: f32) {
        let keys = &self.keys;
        if !self.selected {
            // The first or a forced start: `SelectEnvs(envs, e0, e1, gt)`.
            let at = first_at_or_after(keys, game_time);
            if at == keys.len() {
                self.current = [keys[keys.len() - 1].clone(), keys[0].clone()];
            } else {
                self.current = [
                    keys[if at == 0 { keys.len() - 1 } else { at - 1 }].clone(),
                    keys[at].clone(),
                ];
            }
            self.selected = true;
            return;
        }
        // Past the hour being blended to: it becomes the one blended from, and the next
        // comes from the (possibly new) weather.
        let next = if self.current[0].time > self.current[1].time {
            game_time > self.current[1].time && game_time < self.current[0].time
        // Across midnight.
        } else {
            game_time > self.current[1].time
        };
        if next {
            // `CEnvironment::SelectEnv`: the first hour at or after the time, or else the
            // first.
            let at = first_at_or_after(keys, game_time);
            let chosen = keys[if at == keys.len() { 0 } else { at }].clone();
            self.current[0] = std::mem::replace(&mut self.current[1], chosen);
        }
    }

    /// `CEnvironment::lerp` at a game time (seconds since midnight): the hours
    /// around it (`SelectEnvs`), their weight (`TimeWeight`) and the blend
    /// (`CEnvDescriptorMixer::lerp`). The sun is the hours' own `sun_dir` if both
    /// have one (Shadow of Chernobyl, Clear Sky), and otherwise the dynamic sun
    /// (Call of Pripyat, OpenXRay's `dynamic_sun_dir`). Without a weather, the
    /// defaults.
    pub fn evaluate(&mut self, game_time: f32) -> WeatherMix {
        if let Some(fx) = &self.fx {
            let at = first_at_or_after(&fx.keys, fx.time);
            let (a, b, f) = if at == 0 {
                (&fx.keys[0], &fx.keys[0], 0.0)
            } else if at >= fx.keys.len() {
                let last = &fx.keys[fx.keys.len() - 1];
                (last, last, 1.0)
            } else {
                let (a, b) = (&fx.keys[at - 1], &fx.keys[at]);
                let span = (b.time - a.time).max(EPS);
                (a, b, clamp_f32((fx.time - a.time) / span, 0.0, 1.0))
            };
            return mix_keys(a, b, f, game_time);
        }
        if self.keys.is_empty() {
            return WeatherMix {
                time: game_time,
                ..Default::default()
            };
        }
        self.select(game_time);
        let (a, b) = (&self.current[0], &self.current[1]);
        let f = weather_time_weight(game_time, a.time, b.time);
        mix_keys(a, b, f, game_time)
    }
}

/// A game's weather configs, read once.
#[derive(Clone, Debug, Default)]
pub struct WeatherConfigs {
    config_dir: String,
    /// weathers/environment.ltx (Shadow of Chernobyl, Clear Sky).
    old_style: Ini,
    /// environment/ambients.ltx (Call of Pripyat).
    ambients: Ini,
    /// environment/sound_channels.ltx (Call of Pripyat).
    sound_channels: Ini,
    /// environment/weathers/*.ltx: each file's name, and its name as a game string
    /// (its bytes).
    new_style_files: Vec<(String, String)>,
    /// environment/weather_effects/*.ltx (Call of Pripyat).
    effect_files: Vec<(String, String)>,
}

impl WeatherConfigs {
    /// Reads the configs. `config_dir` is the game's config folder on disk.
    pub fn new(config_dir: &str) -> WeatherConfigs {
        let mut config_dir = config_dir.replace('\\', "/");
        if config_dir.ends_with('/') {
            config_dir.pop();
        }
        let ambients = Ini::load_file(&format!("{config_dir}/environment/ambients.ltx"));
        let sound_channels =
            Ini::load_file(&format!("{config_dir}/environment/sound_channels.ltx"));
        let list_ltx = |sub: &str| -> Vec<(String, String)> {
            DiskFiles
                .list(&format!("{config_dir}/{sub}"), "*.ltx")
                .into_iter()
                .map(|file| {
                    let game = from_game_bytes(file.as_bytes());
                    (file, game)
                })
                .collect()
        };
        let new_style_files = list_ltx("environment/weathers");
        let effect_files = list_ltx("environment/weather_effects");
        // Call of Pripyat still ships the older games' weathers\environment.ltx, but
        // its system.ltx doesn't include it, and `CEnvironment` reads only
        // $game_weathers$. With weathers there, the old list (whose "default" names a
        // sky Call of Pripyat doesn't have) isn't read.
        let old_style = if new_style_files.is_empty() {
            Ini::load_file(&format!("{config_dir}/weathers/environment.ltx"))
        } else {
            Ini::default()
        };
        WeatherConfigs {
            config_dir,
            old_style,
            ambients,
            sound_channels,
            new_style_files,
            effect_files,
        }
    }

    /// Returns the file of a Call of Pripyat style weather, if there is one.
    fn new_style_file(&self, weather: &str) -> Option<String> {
        let wanted = format!("{}.ltx", lower(weather));
        self.new_style_files
            .iter()
            .find(|(_, game)| lower(game) == wanted)
            .map(|(file, _)| format!("{}/environment/weathers/{file}", self.config_dir))
    }

    /// Returns the file of a Call of Pripyat weather effect (`fx_surge_day_3`).
    fn effect_file(&self, effect: &str) -> Option<String> {
        let wanted = format!("{}.ltx", lower(effect));
        self.effect_files
            .iter()
            .find(|(_, game)| lower(game) == wanted)
            .map(|(file, _)| format!("{}/environment/weather_effects/{file}", self.config_dir))
    }

    /// Returns the weather effect names of both formats, in lower case and sorted.
    pub fn effect_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        if let Some(list) = self.old_style.find_section("weather_effects") {
            names.extend(list.data.iter().map(|item| lower(&item.name)));
        }
        for (_, game) in &self.effect_files {
            let length = game.chars().count();
            if length > 4 {
                names.push(lower(&game.chars().take(length - 4).collect::<String>()));
            }
        }
        names.sort();
        names.dedup();
        names
    }

    /// Loads a weather effect's keys sorted by `exec_time` (`CEnvironment::load_weather_effects`).
    pub fn load_effect(&self, effect: &str) -> Vec<WeatherKey> {
        let mut keys = Vec::new();
        let wanted = lower(effect);
        if let Some(list) = self.old_style.find_section("weather_effects")
            && let Some(item) = list
                .data
                .iter()
                .find(|item| lower(&item.name) == wanted && item.has_value)
            && let Some(cycle) = self.old_style.find_section(&item.value)
        {
            for hour in &cycle.data {
                let section = if hour.has_value {
                    self.old_style.find_section(&hour.value)
                } else {
                    None
                };
                if let (Some(section), Some(time)) = (section, parse_game_time(&hour.name)) {
                    keys.push(make_key(time, section, true));
                }
            }
        }
        if keys.is_empty()
            && let Some(file) = self.effect_file(effect)
        {
            let config = Ini::load_file(&file);
            for section in config.sections() {
                if let Some(time) = parse_game_time(&section.name) {
                    keys.push(make_key(time, section, false));
                }
            }
        }
        sort_keys(&mut keys);
        keys
    }

    /// Returns the weathers of both formats, in lower case and sorted
    /// (`CEnvironment::WeatherCycles` is a map).
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        if let Some(list) = self.old_style.find_section("weathers") {
            names.extend(list.data.iter().map(|item| lower(&item.name)));
        }
        for (_, game) in &self.new_style_files {
            // More than the ".ltx": the name's bytes without their last four.
            let length = game.chars().count();
            if length > 4 {
                names.push(lower(&game.chars().take(length - 4).collect::<String>()));
            }
        }
        names.sort();
        names.dedup();
        names
    }

    /// Returns a weather's hours sorted by time (`CEnvironment::load_weathers` and
    /// `CEnvDescriptor::load`), or none if there is no such weather. Shadow of
    /// Chernobyl style first, then Call of Pripyat style, in any case.
    pub fn load(&self, weather: &str) -> Vec<WeatherKey> {
        let mut keys: Vec<WeatherKey> = Vec::new();
        let wanted = lower(weather);

        // Shadow of Chernobyl style: [weathers] name = cycle section, whose lines are
        // hh:mm:ss = hour section.
        if let Some(list) = self.old_style.find_section("weathers")
            && let Some(item) = list
                .data
                .iter()
                .find(|item| lower(&item.name) == wanted && item.has_value)
            && let Some(cycle) = self.old_style.find_section(&item.value)
        {
            for hour in &cycle.data {
                let section = if hour.has_value {
                    self.old_style.find_section(&hour.value)
                } else {
                    None
                };
                if let (Some(section), Some(time)) = (section, parse_game_time(&hour.name)) {
                    keys.push(make_key(time, section, true));
                }
            }
        }

        // Call of Pripyat style: one file per weather, with one [hh:mm:ss] section per
        // hour.
        if keys.is_empty()
            && let Some(file) = self.new_style_file(weather)
        {
            let config = Ini::load_file(&file);
            for section in config.sections() {
                if let Some(time) = parse_game_time(&section.name) {
                    keys.push(make_key(time, section, false));
                }
            }
        }
        sort_keys(&mut keys);
        keys
    }

    /// Returns Call of Pripyat's dynamic weather: \[dynamic_default\] of
    /// environment/dynamic_weather_graphs.ltx, "state = chance", as (weather,
    /// chance). The state "clear" is the weather default_clear (as
    /// level_weathers.script names it), or "clear" itself if only that exists.
    /// States with no weather are left out. Empty in the older games.
    pub fn dynamic_weather_graph(&self) -> WeatherChances {
        let mut graph = WeatherChances::new();
        let graphs = Ini::load_file(&format!(
            "{}/environment/dynamic_weather_graphs.ltx",
            self.config_dir
        ));
        if let Some(states) = graphs.find_section("dynamic_default") {
            for state in &states.data {
                let with_default = format!("default_{}", state.name);
                let weather = if self.new_style_file(&with_default).is_some() {
                    with_default
                } else {
                    state.name.clone()
                };
                if self.new_style_file(&weather).is_some() {
                    graph.push((
                        lower(&weather),
                        if state.has_value {
                            atof(&state.value) as f32
                        } else {
                            0.0
                        },
                    ));
                }
            }
        }
        graph
    }

    /// Returns the sound channels of an ambient set (`CEnvAmbient::load`): Call of
    /// Pripyat's environment/ambients.ltx and sound_channels.ltx, or the older
    /// games' sections in weathers/environment.ltx, where the ambient section can
    /// be its own channel (Shadow of Chernobyl).
    pub fn ambient_channels(&self, ambient: &str) -> Vec<WeatherSoundChannel> {
        let mut channels = Vec::new();
        // Call of Pripyat: ambients.ltx names channels of sound_channels.ltx. The older
        // games keep both in the weathers' configs (X-Ray: `pSettings`).
        let Some(set) = self
            .ambients
            .find_section(ambient)
            .or_else(|| self.old_style.find_section(ambient))
        else {
            return channels;
        };
        let find_channel = |name: &str| {
            [&self.sound_channels, &self.old_style, &self.ambients]
                .into_iter()
                .find_map(|ini| ini.find_section(name))
        };

        // `SSndChannel::load`.
        let read_channel = |s: &Section| -> Option<WeatherSoundChannel> {
            let mut c = WeatherSoundChannel::default();
            if has(s, "sound_dist") {
                let mut d = [0.0f32; 2];
                scan_floats(value(s, "sound_dist"), &mut d);
                // `std::min` and `std::max`: the first of the two unless the second is lower,
                // or higher.
                c.min_distance = if d[1] < d[0] { d[1] } else { d[0] };
                c.max_distance = if d[0] < d[1] { d[1] } else { d[0] };
            }
            c.min_distance = float(s, "min_distance", c.min_distance);
            c.max_distance = float(s, "max_distance", c.max_distance);

            // Before Clear Sky, `sound_period` is four seconds, and in Shadow of Chernobyl
            // two (first = later), with period0..3 (seconds) over them in both. Call of
            // Pripyat has period0..3 in ms.
            let period_lines = |p: &mut [i32; 4]| {
                for (i, line) in ["period0", "period1", "period2", "period3"]
                    .into_iter()
                    .enumerate()
                {
                    if has(s, line) {
                        p[i] = atoi(&string(s, line));
                    }
                }
            };
            let mut p = [0i32; 4];
            if has(s, "sound_period") {
                if scan_ints(value(s, "sound_period"), &mut p) != 4 {
                    p[0] = 0;
                    p[1] = 0;
                    scan_ints(value(s, "sound_period"), &mut p[..2]);
                    p[2] = p[0];
                    p[3] = p[1];
                }
                period_lines(&mut p);
                for v in &mut p {
                    *v = v.wrapping_mul(1000);
                }
            } else {
                period_lines(&mut p);
            }
            c.period = p;

            let sounds = string(s, "sounds");
            for k in 0..item_count(&sounds, ',') {
                let sound = get_item(&sounds, k, ',');
                if !sound.is_empty() {
                    c.sounds.push(sound);
                }
            }
            (!c.sounds.is_empty()).then_some(c)
        };

        // `CEnvAmbient::load`: `sound_channels` (Call of Pripyat), or else
        // `snd_channels` (before Clear Sky), or else the ambient section is the channel
        // itself (Shadow of Chernobyl: it has "sounds").
        let list = if has(set, "sound_channels") {
            value(set, "sound_channels")
        } else {
            value(set, "snd_channels")
        };
        if has(set, "sound_channels") || has(set, "snd_channels") {
            let names = list.unwrap_or_default();
            for i in 0..item_count(names, ',') {
                if let Some(channel) = find_channel(&get_item(names, i, ',')).and_then(read_channel)
                {
                    channels.push(channel);
                }
            }
        } else if let Some(channel) = read_channel(set) {
            channels.push(channel);
        }
        channels
    }

    /// Returns alife.ltx's game clock.
    pub fn clock(&self) -> GameClock {
        let mut clock = GameClock::default();
        let alife = Ini::load_file(&format!("{}/alife.ltx", self.config_dir));
        if let Some(s) = alife.find_section("alife") {
            clock.time_factor = float(s, "time_factor", clock.time_factor);
            if let Some(start) = value(s, "start_time").and_then(parse_game_time) {
                clock.start_time = start;
            }
        }
        clock
    }
}

/// level_weathers.script's `get_next_state`: picks one of the graph's weathers
/// by its chance, for `random` in 0..1. Returns nothing if the graph is empty.
///
/// The script picks the next state an hour ahead. With chances that don't
/// depend on the current state, that makes no difference, so the pick is made
/// on the hour itself.
pub fn pick_dynamic_weather(graph: &[(String, f32)], random: f32) -> Option<&str> {
    let mut sum = 0.0f32;
    for state in graph {
        sum += state.1;
    }
    let mut rnd = random * sum;
    let mut next = None;
    for state in graph {
        next = Some(state.0.as_str());
        rnd -= state.1;
        if rnd <= 0.0 {
            break;
        }
    }
    next
}

/// `WeatherManager:update`: returns whether a new game hour has begun between
/// two times, when the dynamic weather picks again.
pub fn weather_hour_changed(previous_time: f32, time: f32) -> bool {
    f32_to_i32((previous_time / 3600.0).floor()) != f32_to_i32((time / 3600.0).floor())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_io::{test_folder, write_file_atomic};

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    fn near_vec(v: WeatherVec3, x: f32, y: f32, z: f32) -> bool {
        near(v.x, x) && near(v.y, y) && near(v.z, z)
    }

    fn test_key(hours: f32, fog: f32, sky: &str, ambient: &str) -> WeatherKey {
        WeatherKey {
            time: hours * 3600.0,
            fog_distance: fog,
            sun_color: WeatherVec3 {
                x: fog / 1000.0,
                y: 0.0,
                z: 0.0,
            },
            sky_texture: sky.to_string(),
            ambient: ambient.to_string(),
            own_sun_dir: true,
            sun_dir: direction_from_hp(0.0, -1.0),
            ..Default::default()
        }
    }

    #[test]
    fn blending() {
        // hh:mm:ss times.
        assert_eq!(
            (
                parse_game_time("9:00:00"),
                parse_game_time("21:30"),
                parse_game_time("sky"),
                parse_game_time("1:2:3:4")
            ),
            (Some(32400.0), Some(77400.0), None, None)
        );
        // `TimeWeight` across midnight, and 0 outside.
        assert!(
            near(weather_time_weight(23.5 * 3600.0, 23.0 * 3600.0, 0.0), 0.5)
                && near(
                    weather_time_weight(6.0 * 3600.0, 9.0 * 3600.0, 10.0 * 3600.0),
                    0.0
                )
        );

        let mut cycle = WeatherCycle::default();
        cycle.set_weather(
            "test",
            vec![
                test_key(0.0, 100.0, "sky0", "night"),
                test_key(12.0, 300.0, "sky12", "day"),
                test_key(23.0, 500.0, "", "late"),
            ],
            true,
        );
        // Hours are blended linearly, with both skies.
        let m = cycle.evaluate(3.0 * 3600.0);
        assert!(
            near(m.fog_distance, 150.0)
                && near(m.blend, 0.25)
                && m.sky_texture == ["sky0", "sky12"]
                && m.ambient == "night"
        );
        // `fog_near` and `fog_far`, and the own sun keeps its colour: both hours' own
        // `sun_dir`.
        assert!(
            near(m.fog_near, 0.85 * 150.0)
                && near(m.fog_far, 0.99 * 150.0)
                && near(m.sun_color.x, 0.15)
        );
        assert!(near_vec(m.sun_dir, 0.0, (-1.0f32).sin(), (-1.0f32).cos()));
        // The nearer hour's ambient.
        assert_eq!(cycle.evaluate(9.0 * 3600.0).ambient, "day");

        // Across midnight, and one sky missing gives the nearer hour's in both.
        cycle.invalidate();
        let m = cycle.evaluate(23.5 * 3600.0);
        assert!(
            near(m.fog_distance, 300.0) && near(m.blend, 0.5) && m.sky_texture == ["sky0", "sky0"]
        );

        // A gradual change keeps the hour being blended to, and the new weather's
        // follow from there.
        cycle.invalidate();
        cycle.evaluate(6.0 * 3600.0); // blending 00:00 -> 12:00
        cycle.set_weather(
            "other",
            vec![
                test_key(0.0, 2000.0, "o0", "o"),
                test_key(18.0, 4000.0, "o18", "o"),
            ],
            false,
        );
        let m = cycle.evaluate(9.0 * 3600.0);
        assert!(near(m.fog_distance, 100.0 + 200.0 * 0.75) && m.sky_texture[1] == "sky12");
        let m = cycle.evaluate(15.0 * 3600.0);
        assert!(
            near(m.fog_distance, 300.0 + (4000.0 - 300.0) * 0.5)
                && m.sky_texture == ["sky12", "o18"]
        );
        // A forced change at once.
        let keys = cycle.keys().to_vec();
        cycle.set_weather("other", keys, true);
        assert!(near(
            cycle.evaluate(15.0 * 3600.0).fog_distance,
            2000.0 + 2000.0 * (15.0 / 18.0)
        ));

        // `get_next_state` by chance.
        let graph: WeatherChances = vec![
            ("a".to_string(), 0.4),
            ("b".to_string(), 0.4),
            ("c".to_string(), 0.2),
        ];
        assert_eq!(
            (
                pick_dynamic_weather(&graph, 0.0),
                pick_dynamic_weather(&graph, 0.5),
                pick_dynamic_weather(&graph, 0.99),
                pick_dynamic_weather(&[], 0.5)
            ),
            (Some("a"), Some("b"), Some("c"), None)
        );
        assert!(
            weather_hour_changed(3599.0, 3601.0)
                && !weather_hour_changed(3601.0, 7199.0)
                && weather_hour_changed(86399.0, 1.0)
        );
    }

    #[test]
    fn sun_direction() {
        // `Fvector::setHP`: a heading of 90 degrees turns forward (+z) to -x.
        assert!(
            near_vec(
                direction_from_hp(std::f32::consts::FRAC_PI_2, 0.0),
                -1.0,
                0.0,
                0.0
            ) && near_vec(
                direction_from_hp(0.0, -std::f32::consts::FRAC_PI_2),
                0.0,
                -1.0,
                0.0
            )
        );

        // Worked out from `calculate_dynamic_sun_dir` in double precision (latitude
        // 50.27, longitude -30.4).
        let (d, blend) = dynamic_sun_direction(12.0 * 3600.0, 0.0);
        assert!(near_vec(d, 0.476552, -0.805422, -0.352410) && near(blend, 1.0));
        let (d, blend) = dynamic_sun_direction(18.5 * 3600.0, 0.0);
        assert!(near_vec(d, -0.841319, -0.539538, -0.032888) && near(blend, 1.0));
        // Below the horizon it is held at 1 degree, and faded out.
        let (d, blend) = dynamic_sun_direction(3.0 * 3600.0, 0.0);
        assert!(near_vec(d, 0.227169, -0.017452, 0.973699) && near(blend, 0.0));
        // `sun_azimuth` turns it.
        assert!(near_vec(
            dynamic_sun_direction(12.0 * 3600.0, std::f32::consts::FRAC_PI_2).0,
            -0.352410,
            -0.805422,
            -0.476552
        ));

        // Without their own `sun_dir` (Call of Pripyat), the hours use the dynamic sun,
        // with its colour faded.
        let mut cycle = WeatherCycle::default();
        let hour = |hours| WeatherKey {
            own_sun_dir: false,
            ..test_key(hours, 1000.0, "", "")
        };
        cycle.set_weather("cop", vec![hour(0.0), hour(12.0)], true);
        let m = cycle.evaluate(3.0 * 3600.0);
        assert!(near_vec(m.sun_dir, 0.227169, -0.017452, 0.973699) && near(m.sun_color.x, 0.0));
    }

    #[test]
    fn configs() {
        // Shadow of Chernobyl style, written here.
        let root = test_folder("weather");
        let write =
            |name: &str, text: &str| write_file_atomic(&root.join(name), text.as_bytes()).unwrap();
        write(
            "config/weathers/environment.ltx",
            "#include \"weather_default.ltx\"\n[weathers]\nDefault = sect_default\n[amb_day]\nsounds = ambient\\a1, ambient\\a2\nsound_dist = 50, 20\nsound_period = 3, 6\n",
        );
        write(
            "config/weathers/weather_default.ltx",
            "[sect_default]\n12:00:00 = w12\n00:00:00 = w0\n\
             [w_base]\nsky_texture = sky\\sky_1\nsky_color = 1, 0.8, 0.6\nfog_distance = 400\nfog_density = 0.5\n\
             hemi_color = 0.2, 0.3, 0.4\nclouds_color = 1, 1, 1, 0.5, 2\nsun_dir = -30, 45\n\
             [w0]:w_base\nenv_ambient = Amb_Day\nsun_color = 0, 0, 0\n\
             [w12]:w_base\nenv_ambient = amb_day\nsun_color = 1, 1, 1\nsky_rotation = 90\n",
        );
        write(
            "config/alife.ltx",
            "[alife]\ntime_factor = 12 ; faster\nstart_time = 06:30:00\n",
        );
        let soc = WeatherConfigs::new(&format!("{}/config", root.to_string_lossy()));
        let keys = soc.load("DEFAULT");
        // The [weathers] cycle, with the hours sorted.
        assert_eq!(soc.names(), ["default"]);
        assert_eq!(
            keys.iter().map(|key| key.time).collect::<Vec<_>>(),
            [0.0, 43200.0]
        );
        // The hour's values, inherited, with `sky_color` halved.
        let k = &keys[1];
        assert!(
            near(k.sky_color.x, 0.5)
                && near(k.sky_color.z, 0.3)
                && k.sky_texture == "sky\\sky_1"
                && near(k.hemi_color.y, 0.3)
        );
        assert!(
            near(k.sky_rotation, std::f32::consts::FRAC_PI_2)
                && near(k.fog_distance, 400.0)
                && k.ambient == "amb_day"
                && keys[0].ambient == "amb_day"
        );
        // `clouds_color` x 0.5 x multiplier.
        assert!(near(k.clouds_color.x, 1.0) && near(k.clouds_color.w, 0.5));
        // `sun_dir` = pitch, heading.
        let (p, h) = (
            -30.0 * std::f32::consts::PI / 180.0,
            45.0 * std::f32::consts::PI / 180.0,
        );
        assert!(
            k.own_sun_dir && near_vec(k.sun_dir, -p.cos() * h.sin(), p.sin(), p.cos() * h.cos())
        );
        // The set is its channel, with a two-value period in seconds.
        let channels = soc.ambient_channels("amb_day");
        assert_eq!(channels.len(), 1);
        assert_eq!(channels[0].sounds, ["ambient\\a1", "ambient\\a2"]);
        assert!(
            near(channels[0].min_distance, 20.0)
                && near(channels[0].max_distance, 50.0)
                && channels[0].period == [3000, 6000, 3000, 6000]
        );
        // alife.ltx: `time_factor` and `start_time`, and no dynamic weather.
        let clock = soc.clock();
        assert!(near(clock.time_factor, 12.0) && near(clock.start_time, 6.5 * 3600.0));
        assert!(soc.dynamic_weather_graph().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn weather_effects_blend_and_finish() {
        let root = test_folder("weather_fx");
        let write =
            |name: &str, text: &str| write_file_atomic(&root.join(name), text.as_bytes()).unwrap();
        write(
            "configs/environment/weathers/default_clear.ltx",
            "[00:00:00]\nsky_texture = sky\\clear\nfog_distance = 800\n\
             [12:00:00]\nsky_texture = sky\\clear\nfog_distance = 800\n",
        );
        write(
            "configs/environment/weather_effects/fx_surge_day_3.ltx",
            "[00:00:00]\nsky_texture = sky\\surge0\nfog_distance = 400\n\
             [00:10:00]\nsky_texture = sky\\surge1\nfog_distance = 200\n\
             [00:20:00]\nsky_texture = sky\\surge2\nfog_distance = 100\n",
        );
        let cfg = WeatherConfigs::new(&format!("{}/configs", root.to_string_lossy()));
        assert_eq!(cfg.effect_names(), ["fx_surge_day_3"]);
        let mut cycle = WeatherCycle::default();
        cycle.set_weather("default_clear", cfg.load("default_clear"), true);
        let fx_keys = cfg.load_effect("FX_SURGE_DAY_3");
        assert_eq!(fx_keys.len(), 3);
        assert!(cycle.start_weather_fx("fx_surge_day_3", fx_keys, 0.0, 9.0 * 3600.0));
        assert!(cycle.is_wfx_playing());
        assert_eq!(cycle.fx_name(), Some("fx_surge_day_3"));
        // At t = 0, blends smoothly from current weather (fog 800) toward [00:10:00] (fog 200).
        assert!(near(cycle.evaluate(9.0 * 3600.0).fog_distance, 800.0));
        cycle.advance_fx(300.0);
        assert!(near(cycle.wfx_time(), 300.0));
        assert!(near(cycle.evaluate(9.0 * 3600.0).fog_distance, 500.0));
        cycle.advance_fx(1000.0);
        assert!(!cycle.is_wfx_playing());
        assert!(near(cycle.evaluate(9.0 * 3600.0).fog_distance, 800.0));
        let _ = std::fs::remove_dir_all(&root);
    }
}
