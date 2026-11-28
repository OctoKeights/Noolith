//! Day, night, weather cycles, sky hemisphere intensity, and fog on Monorok's
//! [`SceneEnvironment`]: port of `UNoolithEnvironmentSubsystem`
//! (`NoolithEnvironment.cpp` on `unreal-last`) and `environment.rs` (on
//! `bevy-last`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use monorok::core::Vec3;
use monorok::{
    DisplayTonemap, EngineAssetStore, RuntimeTextureAsset, SceneEnvironment, WeatherMode,
};
use noolith_data::weather::{WeatherSoundChannel, WeatherVec3};
use noolith_game::environment::{ClockSettings, Environment};

use crate::shell::Shell;
use crate::{log_debug, log_info, log_warn, space, textures};

/// Calibrated midday sun illuminance (`52_000.0` lux -> `sun_scale = 1.625`
/// for weather sun colour `1.0`) balanced for X-Ray diffuse albedo ranges,
/// Frostbite energy-conserving Disney diffuse, and `AgxPunchy` tonemapping.
pub const SUN_LUX: f32 = 52_000.0;

/// Base camera EV100 (`0.55` -> `exposure = 0.683`) centering Monorok's
/// Unreal-style bounded `[baseEv - 2.10, baseEv + 1.25]` eye-adaptation window
/// before user `noolith.Exposure` stops so outdoor skies and sunlit surfaces
/// retain rich highlight headroom without washing out.
pub const EV100: f32 = 0.55;

/// Parses `"HH:MM"` (24-hour clock) into seconds since midnight (`noolith.Time`).
#[must_use]
pub fn parse_time_of_day(text: &str) -> Option<f32> {
    let trimmed = text.trim();
    let (h_str, m_str) = trimmed.split_once(':')?;
    let h: u32 = h_str.trim().parse().ok()?;
    let m: u32 = m_str.trim().parse().ok()?;
    (h < 24 && m < 60).then_some((h * 3600 + m * 60) as f32)
}

/// Splits a weather RGB vector into `(tint_max_1, brightness)`.
#[must_use]
pub fn normalised(colour: WeatherVec3) -> (Vec3, f32) {
    let clamped = Vec3::new(colour.x, colour.y, colour.z).max(Vec3::ZERO);
    let brightness = clamped.x.max(clamped.y).max(clamped.z);
    if brightness > 1e-6 {
        (clamped / brightness, brightness)
    } else {
        (Vec3::ONE, 0.0)
    }
}

/// Maps X-Ray's interpolated rain factor, fog distance, and sun elevation onto
/// Monorok's procedural [`WeatherMode`] and `[0.0, 1.0]` intensity.
///
/// Rainy/stormy X-Ray presets map onto [`WeatherMode::OvercastFog`] so storm
/// clouds, sun damping, and atmospheric haze match without applying Monorok's
/// unoccluded global `clearcoat = 0.94` wet plastic sheen indoors and on cloth/weapons.
#[must_use]
pub fn weather_mode_for(rain_factor: f32, fog_far: f32, sun_dir_y: f32) -> (WeatherMode, f32) {
    let fog_t = if fog_far > 0.0 && fog_far < 220.0 {
        ((220.0 - fog_far) / 180.0).clamp(0.15, 1.0)
    } else {
        0.0
    };
    if rain_factor >= 0.15 || fog_t > 0.0 {
        (
            WeatherMode::OvercastFog,
            rain_factor.max(fog_t).clamp(0.15, 1.0),
        )
    } else if (-0.30..-0.02).contains(&sun_dir_y) {
        (WeatherMode::GoldenHour, 0.65)
    } else {
        (WeatherMode::Clear, 0.0)
    }
}

fn clock_settings(shell: &Shell) -> ClockSettings {
    ClockSettings {
        time_factor: shell.settings.get("noolith.TimeFactor"),
        dynamic_weather: shell.settings.is_on("noolith.DynamicWeather"),
    }
}

/// Active game clock and weather state driving [`SceneEnvironment`] and
/// streaming dual `sky2` cubemap strips + scrolling cloud textures.
pub struct LevelEnvironment {
    game_dir: PathBuf,
    environment: Environment,
    seconds: f32,
    sky_cache: HashMap<String, Option<RuntimeTextureAsset>>,
    clouds_cache: HashMap<String, Option<RuntimeTextureAsset>>,
    uploaded_sky: [String; 2],
    uploaded_clouds: String,
    pending_sky: [String; 2],
    pending_clouds: String,
}

impl LevelEnvironment {
    pub fn load(game_dir: &Path, shell: &Shell, saved_time: Option<(f32, &str)>) -> Option<Self> {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |since| since.as_nanos() as u64);
        let mut environment = match Environment::new(game_dir, seed) {
            Ok(env) => env,
            Err(problem) => {
                log_warn!("Noolith: {problem}, so the level keeps its own sun and Monorok's sky");
                return None;
            }
        };
        if let Some((tod, weather)) = saved_time {
            environment.set_time(tod);
            if !weather.is_empty() {
                environment.set_weather(weather);
            }
        }
        log_info!("Noolith: {}", environment.describe(clock_settings(shell)));
        Some(Self {
            game_dir: game_dir.to_path_buf(),
            environment,
            seconds: 0.0,
            sky_cache: HashMap::new(),
            clouds_cache: HashMap::new(),
            uploaded_sky: [String::new(), String::new()],
            uploaded_clouds: String::new(),
            pending_sky: [String::new(), String::new()],
            pending_clouds: String::new(),
        })
    }

    #[must_use]
    pub fn time(&self) -> f32 {
        self.environment.time()
    }

    #[must_use]
    pub fn time_factor(&self, shell: &Shell) -> f32 {
        self.environment.time_factor(clock_settings(shell))
    }

    #[must_use]
    pub fn weathers(&self) -> Vec<String> {
        self.environment.names()
    }

    #[must_use]
    pub fn fx_weathers(&self) -> Vec<String> {
        self.environment.fx_names()
    }

    #[must_use]
    pub fn weather_name(&self) -> &str {
        self.environment.weather()
    }

    #[must_use]
    pub fn base_weather_name(&self) -> &str {
        self.environment.base_weather()
    }

    pub fn set_script_weather(&mut self, name: &str, now: bool) -> bool {
        self.environment.set_script_weather(name, now)
    }

    pub fn start_weather_fx(&mut self, name: &str, from_time: f32) -> bool {
        self.environment.start_weather_fx(name, from_time)
    }

    pub fn stop_weather_fx(&mut self) {
        self.environment.stop_weather_fx();
    }

    #[must_use]
    pub fn is_wfx_playing(&self) -> bool {
        self.environment.is_wfx_playing()
    }

    #[must_use]
    pub fn wfx_time(&self) -> f32 {
        self.environment.wfx_time()
    }

    pub fn rain_factor(&mut self) -> f32 {
        self.environment.rain_factor()
    }

    pub fn set_time_of_day(&mut self, seconds: f32) {
        self.environment.set_time(seconds);
    }

    pub fn set_weather(&mut self, name: &str) -> bool {
        self.environment.set_weather(name)
    }

    #[must_use]
    pub fn describe(&self) -> String {
        let total_minutes = (self.environment.time() / 60.0).floor() as i32;
        let minutes = total_minutes.rem_euclid(24 * 60);
        format!(
            "{:02}:{:02} ({})",
            minutes / 60,
            minutes % 60,
            self.environment.weather()
        )
    }

    pub fn ambient(&mut self) -> String {
        self.environment.mix().ambient
    }

    #[must_use]
    pub fn ambient_channels(&self, ambient: &str) -> Vec<WeatherSoundChannel> {
        self.environment.ambient_channels(ambient)
    }

    /// Advances the game clock when `!paused` and writes sun, sky, fog,
    /// weather, and post-processing parameters into `env`.
    pub fn step(&mut self, dt: f32, paused: bool, shell: &Shell, env: &mut SceneEnvironment) {
        if !paused {
            self.seconds += dt;
            if let Some(weather) = self.environment.advance(dt, clock_settings(shell)) {
                log_debug!("Noolith: the weather turns {weather}");
            }
        }
        let mix = self.environment.mix();
        let rain = self.environment.rain_factor();

        let (tint, brightness) = normalised(mix.sun_color);
        let mut dir = space::xray_direction([mix.sun_dir.x, mix.sun_dir.y, mix.sun_dir.z])
            .normalize_or_zero();
        if dir == Vec3::ZERO {
            dir = Vec3::new(-0.4, -0.8, -0.3).normalize_or_zero();
        } else if dir.y > 0.0 {
            dir = -dir;
        }
        env.sun_direction = dir;
        env.sun_color = Vec3::new(tint.x.powf(1.35), tint.y.powf(1.35), tint.z.powf(1.35));
        env.sun_illuminance_lux = brightness * SUN_LUX;

        let hemi_luma =
            mix.hemi_color.x * 0.2126 + mix.hemi_color.y * 0.7152 + mix.hemi_color.z * 0.0722;
        let amb_luma = mix.ambient_color.x * 0.2126
            + mix.ambient_color.y * 0.7152
            + mix.ambient_color.z * 0.0722;
        env.sky_intensity = (hemi_luma * 1.15).clamp(0.14, 1.15);
        env.ambient_gi_boost = ((hemi_luma * 0.85 + amb_luma * 1.6) * 0.85).clamp(0.10, 0.75);

        let fog_scale = shell.settings.get("noolith.FogScale");
        env.volumetric_fog_density = 0.0;
        if fog_scale > 0.0 {
            let density_scale = (fog_scale / 0.25).sqrt().clamp(0.35, 2.0);
            let raw_far = mix.fog_far.max(45.0);
            let raw_near = mix.fog_near.clamp(0.0, raw_far * 0.80);
            let min_clear = if raw_far < 120.0 { 12.0 } else { 28.0 };
            let start = (raw_near / density_scale).max(min_clear);
            let span = (raw_far - raw_near).max(45.0) / density_scale;
            let end = (start + span).clamp(start + 35.0, 420.0);
            let rad_scale = env.sky_intensity * 0.64;
            let fog_lin = Vec3::new(
                mix.fog_color.x.max(0.0).powf(2.2),
                mix.fog_color.y.max(0.0).powf(2.2),
                mix.fog_color.z.max(0.0).powf(2.2),
            ) * rad_scale;
            env.fog_color = Some(fog_lin);
            env.fog_start_m = start;
            env.fog_end_m = end;
        } else {
            env.fog_color = None;
            env.fog_start_m = 0.0;
            env.fog_end_m = 0.0;
        }

        let (w_mode, w_int) = weather_mode_for(rain, mix.fog_far, dir.y);
        env.weather_mode = w_mode;
        env.weather_intensity = w_int;

        let inv_sky_int = 1.0 / env.sky_intensity.max(0.14);
        env.sky_blend = mix.blend.clamp(0.0, 1.0);
        env.sky_rotation_rad = [-mix.sky_rotation, -mix.sky_rotation];
        env.sky_tint = Vec3::new(mix.sky_color.x, mix.sky_color.y, mix.sky_color.z).max(Vec3::ZERO)
            * (1.55 * inv_sky_int);
        env.clouds_rotation_rad = -mix.clouds_rotation;
        env.clouds_color = Vec3::new(mix.clouds_color.x, mix.clouds_color.y, mix.clouds_color.z)
            .max(Vec3::ZERO)
            * (1.55 * inv_sky_int);
        env.clouds_alpha = mix.clouds_color.w.clamp(0.0, 1.0);
        env.clouds_offset = [
            (self.seconds * 0.0035).fract(),
            (self.seconds * 0.0018).fract(),
        ];

        let wind_ang = if mix.wind_direction.abs() > 1e-4 {
            mix.wind_direction
        } else {
            mix.clouds_rotation + 0.65
        };
        let wind_speed =
            (0.45 + rain * 1.65 + (mix.wind_velocity * 0.004).min(3.5)).clamp(0.25, 5.5);
        let wind_dir = space::xray_direction([wind_ang.sin(), 0.0, wind_ang.cos()]);
        env.wind_velocity = [wind_dir.x * wind_speed, wind_dir.z * wind_speed];

        self.pending_sky = mix.sky_texture;
        let [c0, c1] = mix.clouds_texture;
        self.pending_clouds = if mix.blend < 0.5 || c1.is_empty() {
            c0
        } else {
            c1
        };

        apply_post_settings(shell, env);
    }

    fn resolve_sky_ntex_path(game_dir: &Path, raw_key: &str) -> Option<PathBuf> {
        let norm = raw_key
            .trim()
            .trim_end_matches(".dds")
            .trim_end_matches(".ntex")
            .replace('\\', "/");
        if norm.is_empty() {
            return None;
        }
        let base = norm.strip_suffix("#small").unwrap_or(&norm);
        [
            game_dir.join("textures").join(format!("{base}.ntex")),
            game_dir.join(format!("{base}.ntex")),
            game_dir.join("textures").join(format!("{norm}.ntex")),
            game_dir.join(format!("{norm}.ntex")),
        ]
        .into_iter()
        .find(|candidate| candidate.is_file())
    }

    /// Streams changed weather skybox cubemaps (`gSkyCubemapStripA/B`) and
    /// 2D cloud dome textures (`gSkyCloudsTex`) into `assets` without rebuilding BLASes.
    pub fn sync_sky_assets(&mut self, assets: &mut EngineAssetStore) {
        let mut any_missing_cube = false;
        for slot in 0..2 {
            let key = self.pending_sky[slot].trim().to_ascii_lowercase();
            if key.is_empty() {
                any_missing_cube = true;
                continue;
            }
            if self.uploaded_sky[slot] == key && assets.sky_cubemap_strip(slot).is_some() {
                continue;
            }
            if !self.sky_cache.contains_key(&key) {
                let decoded = Self::resolve_sky_ntex_path(&self.game_dir, &self.pending_sky[slot])
                    .and_then(|p| {
                        textures::decode_ntex_cubemap_file_strip(
                            &p,
                            textures::MAX_SKY_CUBE_FACE_SIDE,
                        )
                    });
                self.sky_cache.insert(key.clone(), decoded);
            }
            if let Some(Some(tex)) = self.sky_cache.get(&key) {
                if assets.set_sky_cubemap_strip(slot, tex.width, tex.height, tex.rgba8.clone()) {
                    self.uploaded_sky[slot] = key;
                } else {
                    any_missing_cube = true;
                }
            } else {
                any_missing_cube = true;
            }
        }
        if any_missing_cube {
            assets.clear_sky_cubemaps();
            self.uploaded_sky = [String::new(), String::new()];
        }

        let c_key = self.pending_clouds.trim().to_ascii_lowercase();
        if c_key.is_empty() {
            if assets.sky_clouds_texture().is_some() {
                assets.clear_sky_clouds();
            }
            self.uploaded_clouds.clear();
            return;
        }
        if self.uploaded_clouds == c_key && assets.sky_clouds_texture().is_some() {
            return;
        }
        if !self.clouds_cache.contains_key(&c_key) {
            let decoded = Self::resolve_sky_ntex_path(&self.game_dir, &self.pending_clouds)
                .and_then(|p| {
                    textures::decode_ntex_file_srgb_to_linear_rgba8(
                        &p,
                        textures::MAX_SCENE_TEXTURE_SIDE,
                    )
                });
            self.clouds_cache.insert(c_key.clone(), decoded);
        }
        if let Some(Some(tex)) = self.clouds_cache.get(&c_key) {
            if assets.set_sky_clouds_rgba8(tex.width, tex.height, tex.rgba8.clone()) {
                self.uploaded_clouds = c_key;
            }
        } else {
            assets.clear_sky_clouds();
            self.uploaded_clouds.clear();
        }
    }
}

/// Applies Noolith exposure, bloom, contrast, saturation, and tonemap settings
/// to `env` (shared between games with and without weather configs).
///
/// Camera vertical FOV (`env.fov_y_degrees`) is intentionally NOT touched here:
/// [`crate::player::LevelPlayer::sync_camera`] converts X-Ray's 4:3 horizontal
/// `noolith.FOV` (and any active weapon ADS/scope zoom or `.anm` camera
/// effector) into aspect-correct vertical FOV every frame.
pub fn apply_post_settings(shell: &Shell, env: &mut SceneEnvironment) {
    // Enable Monorok's Unreal-style center-weighted eye adaptation (`[baseEv - 1.55,
    // baseEv + 1.35]`) so stepping inside dark buildings smoothly opens up indoor
    // detail over ~1.1 s while stepping back into daylight adapts down over ~0.35 s.
    env.auto_exposure = true;
    // Disable sub-pixel primary-ray Halton jitter so thin wires, window frames,
    // and alpha-cutout foliage stay rock-steady without 1-px temporal crawl.
    env.enable_taa_jitter = false;
    // In `noolith.Exposure`, positive stops brighten the picture (lower EV100).
    env.exposure_ev100 = EV100 - shell.settings.get("noolith.Exposure");
    env.bloom_intensity = (shell.settings.get("noolith.Bloom") * 0.28).clamp(0.0, 0.20);
    env.contrast = (shell.settings.get("noolith.Contrast") * 1.10).clamp(0.5, 2.0);
    env.saturation = (shell.settings.get("noolith.Saturation") * 1.24).clamp(0.0, 2.5);
    env.enable_volumetric_god_rays = false;
    env.god_ray_intensity = 0.0;
    env.chromatic_aberration = 0.0;
    env.vignette_intensity = 0.0;
    env.film_grain = 0.0;
    env.motion_blur_strength = 0.0;
    env.tonemap_mode = DisplayTonemap::AgxPunchy;
    env.ppe_color_base = Vec3::splat(0.5);
    env.ppe_gray = 0.0;
    env.ppe_color_gray = Vec3::new(0.333, 0.333, 0.333);
    env.ppe_color_add = Vec3::ZERO;
    env.ppe_duality = [0.0, 0.0];
    env.ppe_noise = [0.0, 1.0, 30.0];
    env.ppe_blur = 0.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_a_tint_and_a_brightness() {
        let (tint, brightness) = normalised(WeatherVec3 {
            x: 0.5,
            y: 0.25,
            z: -1.0,
        });
        assert_eq!((tint, brightness), (Vec3::new(1.0, 0.5, 0.0), 0.5));
        assert_eq!(normalised(WeatherVec3::default()), (Vec3::ONE, 0.0));
    }

    #[test]
    fn weather_factors_map_to_monorok_modes() {
        assert_eq!(
            weather_mode_for(0.8, 500.0, -0.6).0,
            WeatherMode::OvercastFog
        );
        assert_eq!(
            weather_mode_for(0.3, 500.0, -0.6).0,
            WeatherMode::OvercastFog
        );
        assert_eq!(
            weather_mode_for(0.0, 120.0, -0.6).0,
            WeatherMode::OvercastFog
        );
        assert_eq!(
            weather_mode_for(0.0, 600.0, -0.12).0,
            WeatherMode::GoldenHour
        );
        assert_eq!(weather_mode_for(0.0, 600.0, -0.7).0, WeatherMode::Clear);
    }

    #[test]
    fn post_settings_apply_punchy_tonemap_contrast_and_vibrance() {
        let shell = Shell::new(None, std::path::PathBuf::from("/tmp/noolith_env"));
        let mut env = SceneEnvironment {
            fov_y_degrees: 54.8,
            ..SceneEnvironment::default()
        };
        apply_post_settings(&shell, &mut env);
        assert_eq!(env.tonemap_mode, DisplayTonemap::AgxPunchy);
        assert!(env.contrast > 1.0 && env.contrast <= 2.0);
        assert!(env.saturation > 1.0 && env.saturation <= 2.5);
        assert!(env.auto_exposure);
        assert!(!env.enable_taa_jitter);
        // Must preserve vertical FOV computed by `LevelPlayer::sync_camera`!
        assert!((env.fov_y_degrees - 54.8).abs() < 1e-4);
    }
}
