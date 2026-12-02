//! The player's settings and the game folders they added: the port of
//! `FNoolithSettings` (Unreal's NoolithSettings.cpp, on the `unreal-last`
//! branch) and of the game folders kept by NoolithConversion.cpp.
//!
//! Unreal kept them in GameUserSettings.ini (`[Noolith]` and
//! `[Noolith.GameFolders]`). Here they are in a file of the same shape,
//! `Settings.ini` in the user's settings folder:
//!
//! ```text
//! [Noolith]
//! noolith.FOV=75.0
//! [Noolith.GameFolders]
//! Folder=C:\- Anomaly
//! ```
//!
//! Two of Unreal's settings have no counterpart and are left out: "Graphics
//! quality" (Unreal's scalability; the front end's `--raster` stands in for
//! it) and "Nanite levels".

use std::collections::BTreeMap;
use std::io;
use std::path::{Component, Path, PathBuf};

/// One adjustable setting shown on the menu's Settings page
/// (`FNoolithSetting`), with the default its console variable had.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setting {
    pub label: &'static str,
    /// The console variable Unreal kept it in, and the key it is saved under.
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    /// On or off, in place of a slider.
    pub toggle: bool,
}

const fn slider(
    label: &'static str,
    name: &'static str,
    min: f32,
    max: f32,
    default: f32,
) -> Setting {
    Setting {
        label,
        name,
        min,
        max,
        default,
        toggle: false,
    }
}

const fn toggle(label: &'static str, name: &'static str, default: bool) -> Setting {
    Setting {
        label,
        name,
        min: 0.0,
        max: 1.0,
        default: if default { 1.0 } else { 0.0 },
        toggle: true,
    }
}

/// The settings, in the Settings page's order (`FNoolithSettings::All`), and
/// the Bevy front end's own: Path tracing (Unreal had no Solari), Eye
/// adaptation (Unreal's was always on), and Exposure, as Unreal's
/// `noolith.Exposure` console variable was, which its page didn't show. Its
/// 0 is X-Ray's own brightness (the front end's exposure.rs), not Unreal's,
/// whose default was -0.5.
///
/// Then the picture's finish, the Bevy front end's too (picture.rs): bloom,
/// sharpening, and the colour grading's saturation and contrast, as a
/// post-processing injector such as ReShade gives a game.
pub const SETTINGS: &[Setting] = &[
    toggle("Path tracing (Solari)", "noolith.PathTracing", true),
    toggle("Eye adaptation", "noolith.EyeAdaptation", true),
    slider("Exposure (stops)", "noolith.Exposure", -3.0, 3.0, 0.0),
    slider("Bloom", "noolith.Bloom", 0.0, 0.5, 0.1),
    slider("Sharpening", "noolith.Sharpening", 0.0, 1.0, 0.3),
    slider("Saturation", "noolith.Saturation", 0.0, 2.0, 1.0),
    slider("Contrast", "noolith.Contrast", 0.5, 1.5, 1.0),
    slider("Field of view", "noolith.FOV", 60.0, 110.0, 75.0),
    slider("Render scale (FSR)", "noolith.RenderScale", 0.5, 1.0, 1.0),
    slider(
        "Mouse sensitivity",
        "noolith.MouseSensitivity",
        0.1,
        3.0,
        1.0,
    ),
    slider("Sound volume", "noolith.SoundVolume", 0.0, 1.0, 1.0),
    slider("Ambient volume", "noolith.AmbientVolume", 0.0, 1.0, 1.0),
    slider("Footstep volume", "noolith.FootstepVolume", 0.0, 2.0, 1.0),
    slider("Reverb", "noolith.Reverb", 0.0, 2.0, 1.0),
    slider(
        "Grass distance (m)",
        "noolith.GrassDistance",
        20.0,
        200.0,
        60.0,
    ),
    slider("Grass spacing (m)", "noolith.GrassDensity", 0.2, 0.6, 0.3),
    slider("Fog", "noolith.FogScale", 0.0, 1.0, 0.25),
    slider("Shininess", "noolith.Shininess", 0.0, 1.0, 0.5),
    slider("Lamp brightness", "noolith.LampIntensity", 0.0, 20.0, 5.0),
    slider(
        "Terrain detail repeat",
        "noolith.TerrainDetailScale",
        0.25,
        4.0,
        1.0,
    ),
    slider("Game time speed", "noolith.TimeFactor", -1.0, 600.0, -1.0),
    toggle("Original skies", "noolith.GameSky", true),
    toggle("Level lamps", "noolith.LevelLights", true),
    toggle("Lamp shadows", "noolith.LampShadows", true),
    toggle("Grass", "noolith.Grass", true),
    toggle("Particle effects", "noolith.Particles", true),
    slider(
        "Particle distance (m)",
        "noolith.ParticleDistance",
        20.0,
        500.0,
        150.0,
    ),
    toggle("GPU particles", "noolith.GpuParticles", true),
    toggle("GPU texture enhancing", "noolith.GpuTextures", true),
    toggle("Clouds", "noolith.Clouds", true),
    toggle("Changing weather", "noolith.DynamicWeather", true),
    toggle("Level props", "noolith.LevelProps", true),
    // The game's scripts start a game when a level is entered and the actor's
    // script runs every frame (Unreal's noolith.Scripts); the people and
    // monsters come from the game's A-Life simulation (noolith.ALife). Both
    // apply to levels entered afterwards.
    toggle("Game scripts", "noolith.Scripts", true),
    toggle("A-Life", "noolith.ALife", true),
    toggle("Fullscreen", "noolith.Fullscreen", true),
];

/// Developer console variables (not listed on the player's Settings page, but
/// readable, writable and persisted in `Settings.ini` under `[Noolith]`).
pub const DEV_SETTINGS: &[Setting] = &[
    slider("Walk speed", "noolith.WalkSpeed", 0.5, 3.0, 1.4),
    slider(
        "Max texture size",
        "noolith.MaxTextureSize",
        512.0,
        4096.0,
        4096.0,
    ),
    toggle("Log level load times", "noolith.LoadTimes", false),
    toggle("Profile script startup", "noolith.ScriptProfile", false),
    toggle("Log script print output", "noolith.ScriptLog", false),
];

/// The setting or developer console variable of a name (case-insensitive on the
/// console, returning its canonical definition), if there is one.
pub fn setting(name: &str) -> Option<&'static Setting> {
    SETTINGS
        .iter()
        .chain(DEV_SETTINGS.iter())
        .find(|setting| setting.name.eq_ignore_ascii_case(name))
}

/// Every adjustable setting and developer console variable.
pub fn all_settings() -> impl Iterator<Item = &'static Setting> {
    SETTINGS.iter().chain(DEV_SETTINGS.iter())
}

/// Where a value came from. One set by the player (the Settings page, the
/// command line) isn't replaced by the saved one, as a console variable set
/// with a higher priority than `ECVF_SetByGameSetting` wasn't.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SetBy {
    #[default]
    Default,
    Saved,
    Player,
}

const SECTION: &str = "Noolith";
const FOLDERS_SECTION: &str = "Noolith.GameFolders";

/// The settings' values and the added game folders.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    values: BTreeMap<String, (f32, SetBy)>,
    /// What the file had under `[Noolith]` that isn't a setting here, written
    /// back as it was.
    other: BTreeMap<String, String>,
    folders: Vec<String>,
}

/// The settings file in the user's settings folder: `%APPDATA%\Noolith` on
/// Windows, `$XDG_CONFIG_HOME/noolith` (or `~/.config/noolith`) elsewhere.
pub fn default_path() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let folder = if cfg!(windows) {
        PathBuf::from(var("APPDATA")?).join("Noolith")
    } else if let Some(config) = var("XDG_CONFIG_HOME") {
        PathBuf::from(config).join("noolith")
    } else {
        PathBuf::from(var("HOME")?).join(".config").join("noolith")
    };
    Some(folder.join("Settings.ini"))
}

/// A value as `FString::SanitizeFloat` writes it: "75.0", "0.3".
fn sanitize_float(value: f32) -> String {
    let text = value.to_string();
    if text.contains(['.', 'e', 'i', 'N']) {
        text
    } else {
        format!("{text}.0")
    }
}

/// The leading number of a value, as `FCString::Atof` reads it (0 if none).
pub(crate) fn atof(text: &str) -> f64 {
    let text = text.trim_start();
    let bytes = text.as_bytes();
    let mut end = 0;
    let mut seen_digit = false;
    let mut seen_dot = false;
    let mut seen_exp = false;
    while end < bytes.len() {
        let c = bytes[end];
        let ok = match c {
            b'0'..=b'9' => {
                seen_digit = true;
                true
            }
            b'+' | b'-' => end == 0 || matches!(bytes[end - 1], b'e' | b'E'),
            b'.' if !seen_dot && !seen_exp => {
                seen_dot = true;
                true
            }
            b'e' | b'E' if seen_digit && !seen_exp => {
                seen_exp = true;
                true
            }
            _ => false,
        };
        if !ok {
            break;
        }
        end += 1;
    }
    // An exponent with no digits after it isn't part of the number.
    let mut number = &text[..end];
    while number.ends_with(['e', 'E', '+', '-']) {
        number = &number[..number.len() - 1];
    }
    number.parse().unwrap_or(0.0)
}

/// Whether two folders are the same (`FPaths::IsSamePath`): made absolute,
/// `.` and `..` resolved, a trailing separator ignored, and on Windows letter
/// case too.
pub fn same_path(a: &Path, b: &Path) -> bool {
    fn normal(path: &Path) -> Vec<String> {
        let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let mut parts: Vec<String> = Vec::new();
        for component in absolute.components() {
            match component {
                Component::CurDir => {}
                Component::ParentDir => {
                    parts.pop();
                }
                other => {
                    let part = other.as_os_str().to_string_lossy();
                    parts.push(if cfg!(windows) {
                        part.to_lowercase()
                    } else {
                        part.into_owned()
                    });
                }
            }
        }
        parts
    }
    normal(a) == normal(b)
}

impl Settings {
    /// Every setting at its default, and no folders.
    pub fn new() -> Settings {
        Settings::default()
    }

    /// Reads a settings file. One that isn't there gives the defaults.
    pub fn read(path: &Path) -> io::Result<Settings> {
        let mut settings = Settings::new();
        match std::fs::read_to_string(path) {
            Ok(text) => settings.load_text(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        Ok(settings)
    }

    /// Applies a settings file's text (`FNoolithSettings::Load`): a value the
    /// player has set already keeps that value. The folders replace those
    /// there were.
    pub fn load_text(&mut self, text: &str) {
        let mut section = String::new();
        let mut folders = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = name.trim().to_owned();
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            if section == SECTION {
                if let Some(setting) = setting(key) {
                    if !value.is_empty() && self.set_by(key) <= SetBy::Saved {
                        self.put(setting, atof(value) as f32, SetBy::Saved);
                    }
                } else {
                    self.other.insert(key.to_owned(), value.to_owned());
                }
            } else if section == FOLDERS_SECTION
                && key.trim_start_matches('+') == "Folder"
                && !value.is_empty()
            {
                folders.push(value.to_owned());
            }
        }
        self.folders = folders;
    }

    /// The file's text (`FNoolithSettings::Save`): every setting, then the
    /// folders.
    pub fn to_text(&self) -> String {
        let mut text = format!("[{SECTION}]\n");
        for setting in SETTINGS {
            text.push_str(&format!(
                "{}={}\n",
                setting.name,
                sanitize_float(self.get(setting.name))
            ));
        }
        for setting in DEV_SETTINGS {
            if self.set_by(setting.name) != SetBy::Default {
                text.push_str(&format!(
                    "{}={}\n",
                    setting.name,
                    sanitize_float(self.get(setting.name))
                ));
            }
        }
        for (key, value) in &self.other {
            text.push_str(&format!("{key}={value}\n"));
        }
        if !self.folders.is_empty() {
            text.push_str(&format!("[{FOLDERS_SECTION}]\n"));
            for folder in &self.folders {
                text.push_str(&format!("Folder={folder}\n"));
            }
        }
        text
    }

    /// Writes the settings file, making its folder if need be.
    pub fn write(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(path, self.to_text())
    }

    /// A setting's value, or its default; 0 for a name that isn't a setting.
    pub fn get(&self, name: &str) -> f32 {
        let Some(setting) = setting(name) else {
            return 0.0;
        };
        match self.values.get(setting.name) {
            Some(&(value, _)) => value,
            None => setting.default,
        }
    }

    /// Whether a toggle is on (its value at least a half).
    pub fn is_on(&self, name: &str) -> bool {
        self.get(name) >= 0.5
    }

    /// Where a setting's value came from.
    pub fn set_by(&self, name: &str) -> SetBy {
        let Some(setting) = setting(name) else {
            return SetBy::Default;
        };
        self.values
            .get(setting.name)
            .map_or(SetBy::Default, |&(_, by)| by)
    }

    fn put(&mut self, setting: &Setting, value: f32, by: SetBy) {
        let mut value = value.clamp(setting.min, setting.max);
        if setting.toggle {
            value = if value >= 0.5 { 1.0 } else { 0.0 };
        }
        self.values.insert(setting.name.to_owned(), (value, by));
    }

    /// Sets a setting as the player does (`FNoolithSettings::Set`), kept in
    /// its range, a toggle at 0 or 1. False for a name that isn't a setting.
    pub fn set(&mut self, name: &str, value: f32) -> bool {
        let Some(setting) = setting(name) else {
            return false;
        };
        self.put(setting, value, SetBy::Player);
        true
    }

    /// The game folders the player added, in the order added.
    pub fn game_folders(&self) -> &[String] {
        &self.folders
    }

    /// Adds a game folder unless it is there already. True if added.
    pub fn add_game_folder(&mut self, folder: &str) -> bool {
        if self
            .folders
            .iter()
            .any(|known| same_path(Path::new(known), Path::new(folder)))
        {
            return false;
        }
        self.folders.push(folder.to_owned());
        true
    }

    /// Forgets a game folder (`NoolithRemoveGameFolder`). True if it was
    /// there.
    pub fn remove_game_folder(&mut self, folder: &str) -> bool {
        let before = self.folders.len();
        self.folders
            .retain(|known| !same_path(Path::new(known), Path::new(folder)));
        self.folders.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_stay_in_their_range() {
        let mut settings = Settings::new();
        assert_eq!(settings.get("noolith.FOV"), 75.0);
        assert!(settings.set("noolith.FOV", 200.0));
        assert_eq!(settings.get("noolith.FOV"), 110.0);
        settings.set("noolith.Grass", 0.4);
        assert!(!settings.is_on("noolith.Grass"));
        settings.set("noolith.Grass", 0.7);
        assert_eq!(settings.get("noolith.Grass"), 1.0);
        assert!(!settings.set("noolith.Nothing", 1.0));
        assert_eq!(settings.get("noolith.Nothing"), 0.0);
    }

    #[test]
    fn the_file_round_trips() {
        let mut settings = Settings::new();
        settings.set("noolith.GrassDensity", 0.45);
        settings.set("noolith.Clouds", 0.0);
        settings.add_game_folder("C:\\- Anomaly");
        let text = settings.to_text();
        assert!(text.starts_with(
            "[Noolith]\nnoolith.PathTracing=1.0\nnoolith.EyeAdaptation=1.0\n\
             noolith.Exposure=0.0\nnoolith.Bloom=0.1\nnoolith.Sharpening=0.3\n\
             noolith.Saturation=1.0\nnoolith.Contrast=1.0\nnoolith.FOV=75.0\n"
        ));
        assert!(text.contains("noolith.GrassDensity=0.45\n"));
        assert!(text.contains("noolith.Clouds=0.0\n"));
        assert!(text.ends_with("[Noolith.GameFolders]\nFolder=C:\\- Anomaly\n"));
        let mut read = Settings::new();
        read.load_text(&text);
        assert_eq!(read.get("noolith.GrassDensity"), 0.45);
        assert!(!read.is_on("noolith.Clouds"));
        assert_eq!(read.set_by("noolith.Clouds"), SetBy::Saved);
        assert_eq!(read.game_folders(), ["C:\\- Anomaly"]);
    }

    #[test]
    fn what_the_player_set_beats_the_file() {
        let mut settings = Settings::new();
        settings.set("noolith.FOV", 90.0);
        settings.load_text(
            "; a comment\n[Noolith]\nnoolith.FOV=100\nnoolith.Reverb=1.5x\nnoolith.Later=7\n\
             noolith.Fog=\n[Other]\nnoolith.SoundVolume=0.2\n",
        );
        assert_eq!(settings.get("noolith.FOV"), 90.0);
        assert_eq!(settings.get("noolith.Reverb"), 1.5);
        assert_eq!(settings.get("noolith.SoundVolume"), 1.0);
        // A key that isn't a setting here is kept for the next save.
        assert!(settings.to_text().contains("noolith.Later=7\n"));
    }

    #[test]
    fn numbers_as_atof_reads_them() {
        assert_eq!(atof(" 12.5abc"), 12.5);
        assert_eq!(atof("-3e2"), -300.0);
        assert_eq!(atof("4e"), 4.0);
        assert_eq!(atof("x"), 0.0);
        assert_eq!(sanitize_float(-1.0), "-1.0");
        assert_eq!(sanitize_float(0.3), "0.3");
    }

    #[test]
    fn a_folder_is_added_once() {
        let mut settings = Settings::new();
        assert!(settings.add_game_folder("/games/anomaly"));
        assert!(!settings.add_game_folder("/games/./anomaly/"));
        assert!(!settings.add_game_folder("/games/x/../anomaly"));
        assert!(settings.remove_game_folder("/games/anomaly/"));
        assert!(settings.game_folders().is_empty());
    }
}
