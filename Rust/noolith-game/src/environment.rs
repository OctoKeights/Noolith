//! The games' day and night and their weather: the port of the clock and the
//! weather choices of `UNoolithEnvironmentSubsystem` (NoolithEnvironment.cpp,
//! on the `unreal-last` branch). X-Ray's `CEnvironment`, which reads the
//! weathers and blends their hours, is noolith-data's `weather`; this runs it:
//!
//! - game time runs at alife.ltx's `time_factor` (10 in Call of Pripyat: a
//!   day lasts 2.4 hours), from its `start_time`, or as fast as the player
//!   sets (`noolith.TimeFactor`);
//! - the weather starts as the game's default ("default" in Shadow of
//!   Chernobyl and Clear Sky, "default_clear" in Call of Pripyat);
//! - a weather change blends over to the new weather's next hour, as X-Ray's
//!   does, unless it is made at once;
//! - in Call of Pripyat the weather changes by itself every game hour, by the
//!   chances in environment/dynamic_weather_graphs.ltx, as its weather
//!   manager does, until the game's scripts set it (`noolith.DynamicWeather`
//!   keeps it as it is).
//!
//! The front end turns the weather of the moment (`mix`) into its sun, sky
//! and fog.

use std::path::{Path, PathBuf};

use noolith_data::weather::{
    WEATHER_DAY_LENGTH, WeatherChances, WeatherConfigs, WeatherCycle, WeatherMix,
    WeatherSoundChannel, pick_dynamic_weather, weather_hour_changed,
};

/// The game's config folder: "configs" in Clear Sky and Call of Pripyat,
/// "config" in Shadow of Chernobyl.
pub fn config_dir(game: &Path) -> PathBuf {
    ["configs", "config"]
        .iter()
        .map(|name| game.join(name))
        .find(|dir| dir.is_dir())
        .unwrap_or_else(|| game.join("configs"))
}

/// The player's settings for the clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClockSettings {
    /// `noolith.TimeFactor`: game seconds per real second, below 0 for the
    /// game's own, 0 to stop the clock.
    pub time_factor: f32,
    /// `noolith.DynamicWeather`.
    pub dynamic_weather: bool,
}

impl Default for ClockSettings {
    fn default() -> Self {
        ClockSettings {
            time_factor: -1.0,
            dynamic_weather: true,
        }
    }
}

/// The weather's random choices: xorshift64*, as Unreal's `FMath::FRand` and
/// X-Ray's `::Random` are each their own.
#[derive(Clone, Debug)]
pub(crate) struct Dice(u64);

impl Dice {
    pub(crate) fn new(seed: u64) -> Dice {
        Dice(seed | 1)
    }

    /// A number in 0..1.
    pub(crate) fn roll(&mut self) -> f32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40;
        bits as f32 / (1u64 << 24) as f32
    }
}

/// A game's clock and weather.
#[derive(Clone, Debug)]
pub struct Environment {
    configs: WeatherConfigs,
    /// X-Ray's weather state: the weather and the two hours being blended.
    cycle: WeatherCycle,
    /// Call of Pripyat's dynamic weather: (weather, chance).
    graph: WeatherChances,
    weather: String,
    /// Seconds since midnight, game time.
    time: f32,
    game_time_factor: f32,
    /// The game's scripts set the weather: it no longer changes by itself.
    scripted: bool,
    dice: Dice,
}

impl Environment {
    /// A converted game's clock and default weather, from its configs.
    /// `seed` starts the dynamic weather's choices. An error says why there
    /// is no weather.
    pub fn new(game: &Path, seed: u64) -> Result<Environment, String> {
        let dir = config_dir(game);
        let configs = WeatherConfigs::new(&dir.to_string_lossy());
        let clock = configs.clock();
        let mut environment = Environment {
            graph: configs.dynamic_weather_graph(),
            configs,
            cycle: WeatherCycle::default(),
            weather: String::new(),
            time: clock.start_time,
            game_time_factor: clock.time_factor,
            scripted: false,
            dice: Dice::new(seed),
        };
        let defaults = ["default", "default_clear", "[default]"];
        if defaults.iter().any(|name| environment.set_weather(name)) {
            return Ok(environment);
        }
        if let Some(first) = environment.names().first().cloned()
            && environment.set_weather(&first)
        {
            return Ok(environment);
        }
        Err(format!("no weather in {}", dir.display()))
    }

    /// The game's weathers, in lower case and sorted.
    pub fn names(&self) -> Vec<String> {
        self.configs.names()
    }

    /// The game's weather effects (`fx_surge_day_3`, ...), in lower case and sorted.
    pub fn fx_names(&self) -> Vec<String> {
        self.configs.effect_names()
    }

    /// The weather now (`CEnvironment::CurrentWeatherName`): the active weather
    /// effect while one plays, and otherwise the regular weather.
    pub fn weather(&self) -> &str {
        self.cycle.fx_name().unwrap_or(&self.weather)
    }

    /// The regular weather beneath any active weather effect.
    pub fn base_weather(&self) -> &str {
        &self.weather
    }

    /// Seconds since midnight, game time.
    pub fn time(&self) -> f32 {
        self.time
    }

    /// Game seconds per real second: the player's, or else the game's.
    pub fn time_factor(&self, settings: ClockSettings) -> f32 {
        if settings.time_factor >= 0.0 {
            settings.time_factor
        } else {
            self.game_time_factor
        }
    }

    /// Sets the time of day. The hours to blend are chosen again, as the
    /// game's forced weather change on a new time does.
    pub fn set_time(&mut self, seconds: f32) {
        self.time = seconds.rem_euclid(WEATHER_DAY_LENGTH);
        self.cycle.invalidate();
    }

    /// Changes to a weather by name at once; false if there's none of the
    /// name.
    pub fn set_weather(&mut self, name: &str) -> bool {
        self.change_weather(name, false)
    }

    /// Changes to a weather over to its next hour, as the game does.
    pub fn blend_to_weather(&mut self, name: &str) -> bool {
        self.change_weather(name, true)
    }

    /// The scripts' `level.set_weather(name, now)`. From the first, the
    /// game's own weather manager chooses the weather, and it no longer
    /// changes here by itself.
    pub fn set_script_weather(&mut self, name: &str, now: bool) -> bool {
        self.scripted = true;
        self.change_weather(name, !now)
    }

    /// Starts a one-shot weather effect (`level.set_weather_fx` /
    /// `level.start_weather_fx_from_time`).
    pub fn start_weather_fx(&mut self, name: &str, from_time: f32) -> bool {
        let name = name.to_lowercase();
        let keys = self.configs.load_effect(&name);
        self.cycle
            .start_weather_fx(&name, keys, from_time, self.time)
    }

    /// Stops any active weather effect (`level.stop_weather_fx`).
    pub fn stop_weather_fx(&mut self) {
        self.cycle.stop_weather_fx();
    }

    pub fn is_wfx_playing(&self) -> bool {
        self.cycle.is_wfx_playing()
    }

    pub fn wfx_time(&self) -> f32 {
        self.cycle.wfx_time()
    }

    pub fn rain_factor(&mut self) -> f32 {
        self.mix().rain_density
    }

    /// `CEnvironment::SetWeather`: at once (forced), or blending on from the
    /// hour being blended to into the new weather's next one.
    fn change_weather(&mut self, name: &str, smooth: bool) -> bool {
        let name = name.to_lowercase();
        let keys = self.configs.load(&name);
        if keys.is_empty() {
            return false;
        }
        let forced = !smooth || name == self.weather;
        self.cycle.set_weather(&name, keys, forced);
        self.weather = name;
        true
    }

    /// Moves the clock on by real seconds. On each new game hour Call of
    /// Pripyat's weather may change; it returns the weather it turned to.
    pub fn advance(&mut self, seconds: f32, settings: ClockSettings) -> Option<String> {
        let previous = self.time;
        let game_seconds = seconds * self.time_factor(settings);
        self.time = (self.time + game_seconds).rem_euclid(WEATHER_DAY_LENGTH);
        self.cycle.advance_fx(game_seconds);
        if self.graph.is_empty()
            || self.scripted
            || !settings.dynamic_weather
            || !weather_hour_changed(previous, self.time)
        {
            return None;
        }
        let roll = self.dice.roll();
        let next = pick_dynamic_weather(&self.graph, roll)?.to_owned();
        (next != self.weather && self.blend_to_weather(&next)).then_some(next)
    }

    /// The sound channels of an ambient set the weather names
    /// (`CEnvAmbient::load`), from the game's configs.
    pub fn ambient_channels(&self, ambient: &str) -> Vec<WeatherSoundChannel> {
        self.configs.ambient_channels(ambient)
    }

    /// The weather now, as X-Ray blends it (in X-Ray's units and space).
    pub fn mix(&mut self) -> WeatherMix {
        self.cycle.evaluate(self.time)
    }

    /// "09:00 (default_clear, x10)".
    pub fn describe(&self, settings: ClockSettings) -> String {
        let minutes = (self.time / 60.0).floor() as u32;
        let weather = if self.weather.is_empty() {
            "no weather"
        } else {
            &self.weather
        };
        format!(
            "{:02}:{:02} ({weather}, x{})",
            minutes / 60,
            minutes % 60,
            self.time_factor(settings)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A Call of Pripyat style game: two weathers of two hours each, a clock
    /// and a dynamic weather graph.
    fn game(name: &str, graph: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("noolith-environment-{name}-{}", std::process::id()));
        let weathers = root.join("configs/environment/weathers");
        fs::create_dir_all(&weathers).unwrap();
        let hours = |sky: &str, sun: f32| {
            format!(
                "[00:00:00]\nsky_texture = sky\\{sky}_night\nsun_color = 0, 0, 0\n\
                 hemisphere_color = 0.1, 0.1, 0.1, 1\nsky_color = 0.2, 0.2, 0.2\n\n\
                 [12:00:00]\nsky_texture = sky\\{sky}_day\nsun_color = {sun}, {sun}, {sun}\n\
                 hemisphere_color = 0.5, 0.5, 0.5, 1\nsky_color = 0.8, 0.8, 0.8\n"
            )
        };
        fs::write(weathers.join("default_clear.ltx"), hours("clear", 1.0)).unwrap();
        fs::write(weathers.join("default_rain.ltx"), hours("rain", 0.3)).unwrap();
        fs::write(
            root.join("configs/alife.ltx"),
            "[alife]\ntime_factor = 12\nstart_time = 06:00:00\n",
        )
        .unwrap();
        fs::write(
            root.join("configs/environment/dynamic_weather_graphs.ltx"),
            format!("[dynamic_default]\n{graph}\n"),
        )
        .unwrap();
        root
    }

    #[test]
    fn it_starts_with_the_games_clock_and_default_weather() {
        let root = game("start", "");
        let environment = Environment::new(&root, 1).unwrap();
        assert_eq!(environment.weather(), "default_clear");
        assert_eq!(environment.time(), 6.0 * 3600.0);
        let settings = ClockSettings::default();
        assert_eq!(environment.time_factor(settings), 12.0);
        assert_eq!(environment.describe(settings), "06:00 (default_clear, x12)");
        assert_eq!(environment.names(), ["default_clear", "default_rain"]);
        let faster = ClockSettings {
            time_factor: 60.0,
            ..settings
        };
        assert_eq!(environment.time_factor(faster), 60.0);
        let missing = std::env::temp_dir().join("noolith-environment-none");
        assert!(Environment::new(&missing, 1).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_clock_runs_round_the_day_and_blends_the_hours() {
        let root = game("clock", "");
        let mut environment = Environment::new(&root, 1).unwrap();
        // Six game hours, at 12 game seconds a second: noon.
        environment.advance(1800.0, ClockSettings::default());
        assert_eq!(environment.time(), 12.0 * 3600.0);
        let noon = environment.mix();
        assert!((noon.sun_color.x - 1.0).abs() < 1e-3);
        // At the hour itself, blended all the way to it.
        assert_eq!(noon.sky_texture[1], "sky\\clear_day");
        assert!((noon.blend - 1.0).abs() < 1e-3);
        // Round past midnight.
        environment.set_time(23.0 * 3600.0);
        environment.advance(600.0, ClockSettings::default());
        assert!((environment.time() - 3600.0).abs() < 1e-2);
        environment.set_time(-3600.0);
        assert_eq!(environment.time(), 23.0 * 3600.0);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_weather_changes_on_the_hour_until_the_scripts_set_it() {
        let root = game("dynamic", "rain = 1\n");
        let mut environment = Environment::new(&root, 7).unwrap();
        let settings = ClockSettings::default();
        // Within the hour: nothing.
        assert_eq!(environment.advance(10.0, settings), None);
        // Over it: rain, the only state ("rain" is the weather default_rain).
        assert_eq!(
            environment.advance(300.0, settings).as_deref(),
            Some("default_rain")
        );
        assert_eq!(environment.weather(), "default_rain");
        // Turned off, or once the scripts set the weather, it stays.
        assert!(environment.set_weather("default_clear"));
        let still = ClockSettings {
            dynamic_weather: false,
            ..settings
        };
        assert_eq!(environment.advance(300.0, still), None);
        assert!(environment.set_script_weather("default_clear", true));
        assert_eq!(environment.advance(300.0, settings), None);
        assert_eq!(environment.weather(), "default_clear");
        assert!(!environment.set_weather("snow"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_dice_roll_between_nought_and_one() {
        let mut dice = Dice::new(42);
        let rolls: Vec<f32> = (0..1000).map(|_| dice.roll()).collect();
        assert!(rolls.iter().all(|roll| (0.0..1.0).contains(roll)));
        let mean = rolls.iter().sum::<f32>() / rolls.len() as f32;
        assert!((mean - 0.5).abs() < 0.05);
    }

    #[test]
    fn weather_fx_overrides_weather_and_restores_when_finished() {
        let root = game("wfx", "");
        let effects = root.join("configs/environment/weather_effects");
        fs::create_dir_all(&effects).unwrap();
        fs::write(
            effects.join("fx_surge_day_3.ltx"),
            "[00:00:00]\nsky_texture = sky\\surge0\nrain_density = 0.2\n\
             [00:10:00]\nsky_texture = sky\\surge1\nrain_density = 0.8\n",
        )
        .unwrap();
        let mut env = Environment::new(&root, 1).unwrap();
        assert_eq!(env.fx_names(), ["fx_surge_day_3"]);
        assert!(env.start_weather_fx("fx_surge_day_3", 0.0));
        assert!(env.is_wfx_playing());
        assert_eq!(env.weather(), "fx_surge_day_3");
        assert_eq!(env.base_weather(), "default_clear");
        // 25 real seconds at x12 = 300 game seconds (halfway to 600s).
        env.advance(25.0, ClockSettings::default());
        assert!((env.wfx_time() - 300.0).abs() < 1e-3);
        assert!((env.rain_factor() - 0.4).abs() < 1e-2);
        // Past 600 game seconds: stops automatically and restores regular weather.
        env.advance(30.0, ClockSettings::default());
        assert!(!env.is_wfx_playing());
        assert_eq!(env.weather(), "default_clear");
        fs::remove_dir_all(root).unwrap();
    }
}
