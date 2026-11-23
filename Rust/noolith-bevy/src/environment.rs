//! The games' day, night and weather on screen: the port of what
//! `UNoolithEnvironmentSubsystem` (NoolithEnvironment.cpp, on the
//! `unreal-last` branch) sent to Unreal. The clock and the weather are
//! noolith-game's `environment`; here the weather of the moment becomes:
//!
//! - the sun: its direction, its colour, and its brightness, `SUN_LUX` for
//!   a sun colour of 1, fading out as it sets;
//! - the game's sky (`sky.rs`): the two hours' cube maps blended, tinted and
//!   clouded, round the level and lighting it. The light is 2 x the
//!   weather's hemisphere colour times the sky, as Unreal's sky light took it
//!   from its sky dome;
//! - the fog: linear from X-Ray's fog_near, full at its fog_far stretched by
//!   the Fog setting (Unreal's noolith.FogScale), in the fog's colour: Bevy's
//!   distance fog under its own lighting, and `fog.rs` under Solari.
//!
//! A sky or fog of 1 is as bright as a white surface in a sun of 1 (SUN_LUX
//! / pi cd/m²), as on X-Ray's screen, where they and the lit level are on
//! one scale. (Unreal's sky dome was pi / SUN_LUX as bright, under its eye
//! adaptation.) The clock stops while Noolith's menu is open over the level.
//! A game without weathers keeps the level's own sun and Bevy's sky, and the
//! Original skies setting off keeps Bevy's sky, lit by the weather's sun.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::asset::RenderAssetUsages;
use bevy::camera::Exposure;
use bevy::ecs::component::Mutable;
use bevy::light::{EnvironmentMapLight, GeneratedEnvironmentMapLight};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureUsages, TextureViewDescriptor, TextureViewDimension,
};
use noolith_data::texture::read_ntex;
use noolith_data::weather::{WeatherMix, WeatherSoundChannel, WeatherVec3};
use noolith_game::environment::{ClockSettings, Environment};
use noolith_game::materials::texture_key;

use crate::fog::GameFog;
use crate::game_menu::GameMenu;
use crate::game_ui::{GamePaused, LoadedSave};
use crate::level::{LevelPart, Rendering, SUN_LUX};
use crate::loading::LevelChoice;
use crate::shell::Shell;
use crate::sky::{GameSky, SKY_FORMAT, SkyUniform};
use crate::{AppState, space, textures};

/// The face size of the sky the camera sees: about a texel to two pixels
/// across a wide screen.
const DISPLAY_SIZE: u32 = 1024;

/// The face size of the sky that lights the level, as small as its light
/// can be.
const LIGHT_SIZE: u32 = 128;

/// The level's sun, which the weather turns and colours.
#[derive(Component)]
pub struct Sun;

/// The cube maps the game's sky is drawn into.
#[derive(Clone, Debug, PartialEq)]
pub struct SkyCubes {
    /// The sky the camera sees.
    pub display: Handle<Image>,
    /// The sky lighting the level.
    pub light: Handle<Image>,
}

/// The level's clock and weather, and what its sky is drawn with.
#[derive(Resource)]
pub struct LevelEnvironment {
    environment: Environment,
    game_dir: PathBuf,
    /// The sky and cloud textures by name; `None` for one that can't be
    /// drawn (said once).
    textures: HashMap<String, Option<Handle<Image>>>,
    /// The cube maps, if the game's sky can be drawn: its first cube map
    /// could be.
    pub cubes: Option<SkyCubes>,
    /// Real seconds the level has been played, for the clouds' drift.
    seconds: f32,
    /// Frames left to keep `GeneratedEnvironmentMapLight` running while a new
    /// camera's cubemap and blue-noise assets finish uploading.
    ibl_warmup: u8,
    /// What the environment light was last filtered from, so Bevy doesn't
    /// re-convolve all six faces every frame when the sky barely moved.
    last_ibl: Option<([String; 2], SkyUniform)>,
}

impl LevelEnvironment {
    /// Seconds since midnight, game time.
    pub fn time(&self) -> f32 {
        self.environment.time()
    }

    /// Game seconds per real second: the Game time speed setting, or else the
    /// game's own.
    pub fn time_factor(&self, shell: &Shell) -> f32 {
        self.environment.time_factor(clock_settings(shell))
    }

    /// The game's weathers, by name.
    pub fn weathers(&self) -> Vec<String> {
        self.environment.names()
    }

    /// The game's weather effects (`fx_surge_day_3`, ...), by name.
    pub fn fx_weathers(&self) -> Vec<String> {
        self.environment.fx_names()
    }

    /// The weather now (`CurrentWeatherName`: active FX if playing, else regular weather).
    pub fn weather_name(&self) -> &str {
        self.environment.weather()
    }

    /// The regular weather beneath any active weather effect.
    pub fn base_weather_name(&self) -> &str {
        self.environment.base_weather()
    }

    /// The scripts' `level.set_weather`: from the first, the game's own
    /// weather manager chooses the weather.
    pub fn set_script_weather(&mut self, name: &str, now: bool) -> bool {
        self.environment.set_script_weather(name, now)
    }

    pub fn start_weather_fx(&mut self, name: &str, from_time: f32) -> bool {
        self.environment.start_weather_fx(name, from_time)
    }

    pub fn stop_weather_fx(&mut self) {
        self.environment.stop_weather_fx();
    }

    pub fn is_wfx_playing(&self) -> bool {
        self.environment.is_wfx_playing()
    }

    pub fn wfx_time(&self) -> f32 {
        self.environment.wfx_time()
    }

    pub fn rain_factor(&mut self) -> f32 {
        self.environment.rain_factor()
    }

    /// Sets the time of day in seconds since midnight (`noolith.Time`).
    pub fn set_time_of_day(&mut self, seconds: f32) {
        self.environment.set_time(seconds);
    }

    /// Switches to `name` immediately (`noolith.Weather`).
    pub fn set_weather(&mut self, name: &str) -> bool {
        self.environment.set_weather(name)
    }

    /// Formats `"HH:MM (<weather>)"` (`UNoolithEnvironmentSubsystem::Describe`).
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

    /// The ambient sound set the weather names now, and a set's sound
    /// channels.
    pub fn ambient(&mut self) -> String {
        self.environment.mix().ambient
    }

    pub fn ambient_channels(&self, ambient: &str) -> Vec<WeatherSoundChannel> {
        self.environment.ambient_channels(ambient)
    }

    /// A sky (cube) or clouds (2D) texture by name, read the first time.
    fn texture(
        &mut self,
        name: &str,
        cube: bool,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        if name.is_empty() {
            return None;
        }
        if let Some(found) = self.textures.get(name) {
            return found.clone();
        }
        let handle = match read_texture(&self.game_dir, name, cube) {
            Ok(image) => Some(images.add(image)),
            Err(problem) => {
                let what = if cube { "sky" } else { "clouds" };
                warn!("Noolith: {what} {name}: {problem}");
                None
            }
        };
        self.textures.insert(name.to_owned(), handle.clone());
        handle
    }
}

/// A converted texture by its game name, if it is a cube map (or isn't).
fn read_texture(game_dir: &Path, name: &str, cube: bool) -> Result<Image, String> {
    let key = texture_key(name).ok_or("no texture named")?;
    let path = game_dir.join(format!("{key}.ntex"));
    let bytes = fs::read(&path).map_err(|_| format!("{} not found", path.display()))?;
    let ntex = read_ntex(&bytes).map_err(|error| error.to_string())?;
    let image = textures::image(ntex).ok_or("its data can't be drawn")?;
    let is_cube = image
        .texture_view_descriptor
        .as_ref()
        .and_then(|view| view.dimension)
        == Some(TextureViewDimension::Cube);
    match (cube, is_cube) {
        (true, false) => Err("not a cube map".to_owned()),
        (false, true) => Err("a cube map".to_owned()),
        _ => Ok(image),
    }
}

/// A cube map for the sky shader to draw into, of a face size.
fn sky_cube(size: u32, images: &mut Assets<Image>) -> Handle<Image> {
    let mut image = Image::new_uninit(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        SKY_FORMAT,
        // The environment light looks for it in the main world too.
        RenderAssetUsages::all(),
    );
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING | TextureUsages::COPY_SRC;
    images.add(image)
}

pub struct EnvironmentPlugin;

impl Plugin for EnvironmentPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Playing), start_environment)
            .add_systems(OnExit(AppState::Playing), |mut commands: Commands| {
                commands.remove_resource::<LevelEnvironment>();
                commands.remove_resource::<GameSky>();
            })
            .add_systems(
                Update,
                run_environment
                    .run_if(in_state(AppState::Playing))
                    .run_if(resource_exists::<LevelEnvironment>),
            );
    }
}

/// The player's clock settings.
fn clock_settings(shell: &Shell) -> ClockSettings {
    ClockSettings {
        time_factor: shell.settings.get("noolith.TimeFactor"),
        dynamic_weather: shell.settings.is_on("noolith.DynamicWeather"),
    }
}

/// The game's clock and weather, from its configs, for the level being
/// entered; and the cube maps for its sky, if its first one can be drawn.
fn start_environment(
    mut commands: Commands,
    choice: Res<LevelChoice>,
    shell: Res<Shell>,
    saved: Option<Res<LoadedSave>>,
    mut images: ResMut<Assets<Image>>,
) {
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |since| since.as_nanos() as u64);
    let mut environment = match Environment::new(&choice.game_dir, seed) {
        Ok(environment) => environment,
        Err(problem) => {
            warn!("Noolith: {problem}, so the level keeps its own sun and Bevy's sky");
            return;
        }
    };
    if let Some(saved) = saved.as_deref() {
        environment.set_time(saved.time_of_day);
        if !saved.weather.is_empty() {
            environment.set_weather(&saved.weather);
        }
    }
    info!("Noolith: {}", environment.describe(clock_settings(&shell)));
    let mut level = LevelEnvironment {
        environment,
        game_dir: choice.game_dir.clone(),
        textures: HashMap::new(),
        cubes: None,
        seconds: 0.0,
        ibl_warmup: 8,
        last_ibl: None,
    };
    let first = level.environment.mix().sky_texture[0].clone();
    if level.texture(&first, true, &mut images).is_some() {
        level.cubes = Some(SkyCubes {
            display: sky_cube(DISPLAY_SIZE, &mut images),
            light: sky_cube(LIGHT_SIZE, &mut images),
        });
    }
    commands.insert_resource(level);
}

/// A colour as a tint, brightest channel 1, and its brightness.
fn normalised(colour: WeatherVec3) -> (Vec3, f32) {
    let clamped = Vec3::new(colour.x, colour.y, colour.z).max(Vec3::ZERO);
    let brightness = clamped.max_element();
    if brightness > 1e-6 {
        (clamped / brightness, brightness)
    } else {
        (Vec3::ONE, 0.0)
    }
}

/// A colour of the weather's as a vector.
fn vector(colour: WeatherVec3) -> Vec3 {
    Vec3::new(colour.x, colour.y, colour.z)
}

/// What a sky, fog or light of 1 is: a white surface in a sun of 1.
const SKY_LUMINANCE: f32 = SUN_LUX / PI;

/// The level's camera, with its fogs, exposure, projection and sky light.
type LevelCameras<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Option<&'static mut DistanceFog>,
        Option<&'static mut GameFog>,
        Option<&'static Exposure>,
        Option<&'static Projection>,
        Has<EnvironmentMapLight>,
        Has<GeneratedEnvironmentMapLight>,
    ),
    (With<Camera3d>, With<LevelPart>),
>;

/// Whether the sky lighting the level has changed enough to re-filter Bevy's
/// irradiance and specular environment maps.
fn ibl_changed(
    previous: &Option<([String; 2], SkyUniform)>,
    textures: &[String; 2],
    sky: &SkyUniform,
) -> bool {
    let Some((last_textures, last)) = previous else {
        return true;
    };
    last_textures != textures
        || (last.colour - sky.colour).abs().max_element() > 0.01
        || (last.scale - sky.scale).abs().max_element() > SKY_LUMINANCE * 0.01
        || (last.blend - sky.blend).abs() > 0.01
        || (last.rotation - sky.rotation).abs() > 0.02
        || (sky.clouds.w > 0.01 && (sky.time - last.time).abs() >= 2.0)
}

/// Runs the clock, and gives the weather of the moment to the sun, the sky
/// and the fog.
#[allow(clippy::too_many_arguments)]
fn run_environment(
    mut commands: Commands,
    mut level: ResMut<LevelEnvironment>,
    mut current_sky: Option<ResMut<GameSky>>,
    shell: Res<Shell>,
    rendering: Res<Rendering>,
    menu: Res<GameMenu>,
    paused: Option<Res<GamePaused>>,
    time: Res<Time>,
    mut images: ResMut<Assets<Image>>,
    mut suns: Query<(&mut DirectionalLight, &mut Transform), With<Sun>>,
    mut cameras: LevelCameras,
) {
    let level = &mut *level;
    if !menu.open && !paused.is_some_and(|p| p.0) {
        level.seconds += time.delta_secs();
        let turned = level
            .environment
            .advance(time.delta_secs(), clock_settings(&shell));
        if let Some(weather) = turned {
            debug!("Noolith: the weather turns {weather}");
        }
    }
    let mix = level.environment.mix();

    for (mut light, mut transform) in &mut suns {
        let (tint, brightness) = normalised(mix.sun_color);
        light.color = Color::linear_rgb(tint.x, tint.y, tint.z);
        light.illuminance = brightness * SUN_LUX;
        let direction = space::xray_direction([mix.sun_dir.x, mix.sun_dir.y, mix.sun_dir.z]);
        let up = if direction.y.abs() > 0.999 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        *transform = Transform::default().looking_to(direction, up);
    }

    let sky = shell
        .settings
        .is_on("noolith.GameSky")
        .then(|| game_sky(level, &mix, &shell, &mut images))
        .flatten();
    let refresh_ibl = sky
        .as_ref()
        .is_some_and(|sky| ibl_changed(&level.last_ibl, &mix.sky_texture, &sky.light_sky));
    if let Some(ref sky) = sky
        && refresh_ibl
    {
        level.last_ibl = Some((mix.sky_texture.clone(), sky.light_sky));
    }

    let fog_scale = shell.settings.get("noolith.FogScale");
    for (camera, distance_fog, traced_fog, exposure, projection, has_ibl, has_gen) in &mut cameras {
        if sky.is_some() && !has_ibl {
            level.ibl_warmup = 8;
        }
        let fog = (fog_scale > 0.0).then(|| {
            // Mixed into light already exposed.
            let exposure = exposure.copied().unwrap_or_default().exposure();
            let colour = vector(mix.fog_color) * SKY_LUMINANCE * exposure;
            let span = (mix.fog_far - mix.fog_near).max(1.0) / fog_scale;
            (colour, mix.fog_near, mix.fog_near + span)
        });
        // Bevy's own lighting fogs the level as it draws it; Solari's
        // doesn't, and fog.rs does it after.
        let distance = fog
            .filter(|_| rendering.raster)
            .map(|(colour, start, end)| DistanceFog {
                color: Color::linear_rgb(colour.x, colour.y, colour.z),
                directional_light_color: Color::NONE,
                directional_light_exponent: 8.0,
                falloff: FogFalloff::Linear { start, end },
            });
        let traced = fog
            .filter(|_| !rendering.raster)
            .map(|(colour, start, end)| {
                let (near, scale) = match projection {
                    Some(Projection::Perspective(perspective)) => {
                        let y = 1.0 / (perspective.fov / 2.0).tan();
                        let x = y / perspective.aspect_ratio;
                        (perspective.near, Vec2::new(x, y))
                    }
                    _ => (0.1, Vec2::ONE),
                };
                GameFog {
                    colour,
                    start,
                    end,
                    near,
                    scale,
                }
            });
        let mut entity = commands.entity(camera);
        replace(&mut entity, distance_fog, distance);
        replace(&mut entity, traced_fog, traced);
        if let Some(ref sky) = sky {
            let filter_this_frame = level.ibl_warmup > 0 || refresh_ibl;
            if filter_this_frame && !has_gen {
                entity.insert(GeneratedEnvironmentMapLight {
                    environment_map: sky.light.clone(),
                    intensity: 1.0,
                    ..default()
                });
            } else if !filter_this_frame && has_gen {
                entity.remove::<GeneratedEnvironmentMapLight>();
            }
        }
    }
    if level.ibl_warmup > 0 {
        level.ibl_warmup -= 1;
    }
    match sky {
        Some(sky) => match current_sky.as_mut() {
            Some(current) => {
                current.set_if_neq(sky);
            }
            None => commands.insert_resource(sky),
        },
        None if current_sky.is_some() => commands.remove_resource::<GameSky>(),
        None => {}
    }
}

/// Sets a component of an entity's, gives it one, or takes it away.
fn replace<C: Component<Mutability = Mutable>>(
    entity: &mut EntityCommands,
    current: Option<Mut<C>>,
    wanted: Option<C>,
) {
    match (current, wanted) {
        (Some(mut current), Some(wanted)) => *current = wanted,
        (None, Some(wanted)) => {
            entity.insert(wanted);
        }
        (Some(_), None) => {
            entity.remove::<C>();
        }
        (None, None) => {}
    }
}

/// The game's sky for this frame, if it has cube maps and the hours' sky
/// textures can be drawn.
fn game_sky(
    level: &mut LevelEnvironment,
    mix: &WeatherMix,
    shell: &Shell,
    images: &mut Assets<Image>,
) -> Option<GameSky> {
    let cubes = level.cubes.clone()?;
    let first = level.texture(&mix.sky_texture[0], true, images)?;
    let second = level
        .texture(&mix.sky_texture[1], true, images)
        .unwrap_or_else(|| first.clone());
    let clouds = if shell.settings.is_on("noolith.Clouds") {
        let first = level.texture(&mix.clouds_texture[0], false, images);
        let second = level.texture(&mix.clouds_texture[1], false, images);
        let second = second.or_else(|| first.clone());
        [first, second]
    } else {
        [None, None]
    };
    let cover = mix.clouds_color;
    let sky = SkyUniform {
        colour: vector(mix.sky_color),
        blend: mix.blend,
        clouds: if clouds[0].is_some() {
            Vec4::new(cover.x, cover.y, cover.z, cover.w)
        } else {
            Vec4::ZERO
        },
        scale: Vec3::splat(SKY_LUMINANCE),
        rotation: mix.sky_rotation,
        time: level.seconds,
    };
    Some(GameSky {
        display: cubes.display,
        light: cubes.light,
        skies: [first, second],
        clouds,
        display_sky: sky,
        light_sky: SkyUniform {
            scale: 2.0 * vector(mix.hemi_color) * SKY_LUMINANCE,
            ..sky
        },
    })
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
    fn sky_light_refilters_only_when_it_moves_noticeably() {
        let skies = ["sky_1".to_owned(), "sky_2".to_owned()];
        let base = SkyUniform {
            colour: Vec3::splat(0.8),
            blend: 0.25,
            clouds: Vec4::new(1.0, 1.0, 1.0, 0.5),
            scale: Vec3::splat(SKY_LUMINANCE),
            rotation: 0.0,
            time: 10.0,
        };
        assert!(ibl_changed(&None, &skies, &base));
        let prev = Some((skies.clone(), base));
        assert!(!ibl_changed(
            &prev,
            &skies,
            &SkyUniform {
                blend: 0.255,
                time: 10.5,
                ..base
            }
        ));
        assert!(ibl_changed(
            &prev,
            &skies,
            &SkyUniform {
                blend: 0.27,
                ..base
            }
        ));
        assert!(ibl_changed(
            &prev,
            &skies,
            &SkyUniform { time: 12.1, ..base }
        ));
    }
}
