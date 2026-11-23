//! The console's variables as the games' scripts and option dialogs see them.
//! The port of `Converter/NoolithData/src/Console.cpp` (OpenXRay
//! xrEngine/XR_IOConsole: `get_float`, `get_bool`, the token lists and "name
//! value" commands).
//!
//! It has typed values with their ranges and token tables, the game's defaults
//! for the ones the menus edit, and a user.ltx-like file to keep the player's
//! choices. The host applies the ones it honours through the change callback.

use crate::cpp::clamp_f32;
use crate::text::{atof, format_g, lower, strtof, strtol};
use std::collections::BTreeMap;

/// One entry of a token variable's table (`xr_token`): a name the string table
/// may translate, and its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsoleToken {
    pub name: String,
    pub id: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VariableType {
    Bool,
    Int,
    Float,
    #[default]
    String,
    Token,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Variable {
    pub kind: VariableType,
    /// Bools as "0" or "1", ints and floats as text, and tokens by name.
    pub value: String,
    /// Ints and floats.
    pub min: f32,
    pub max: f32,
    pub tokens: Vec<ConsoleToken>,
}

impl Default for Variable {
    fn default() -> Variable {
        Variable {
            kind: VariableType::String,
            value: String::new(),
            min: 0.0,
            max: 1.0,
            tokens: Vec::new(),
        }
    }
}

/// Called with a variable's name after it changes.
pub type ChangedFn = Box<dyn FnMut(&str)>;

pub struct Console {
    variables: BTreeMap<String, Variable>,
    /// Called with the name after a variable changes, for the host to apply it.
    pub on_changed: Option<ChangedFn>,
}

fn trim(text: &str) -> &str {
    text.trim_matches(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
}

fn float_text(value: f32) -> String {
    format_g(f64::from(value), 6)
}

fn tokens(names: &[&str]) -> Vec<ConsoleToken> {
    names
        .iter()
        .enumerate()
        .map(|(id, name)| ConsoleToken {
            name: (*name).to_string(),
            id: id as i32,
        })
        .collect()
}

fn truthy(text: &str) -> bool {
    matches!(lower(text).as_str(), "1" | "on" | "true" | "yes")
}

impl Default for Console {
    fn default() -> Console {
        Console::new()
    }
}

impl Console {
    /// Registers the variables the games' option dialogs edit, with X-Ray's
    /// defaults.
    pub fn new() -> Console {
        let mut c = Console {
            variables: BTreeMap::new(),
            on_changed: None,
        };
        c.register_video();
        c.register_render_options();
        c.register_sound();
        c.register_gameplay();
        c.register_controls();
        c
    }

    /// Video: the renderer, the preset, the screen and the picture
    /// (xrEngine/xr_ioc_cmd.cpp, Layers/xrRender/xrRender_console.cpp).
    fn register_video(&mut self) {
        self.register_token(
            "renderer",
            &tokens(&[
                "renderer_r1",
                "renderer_r2a",
                "renderer_r2",
                "renderer_r2.5",
                "renderer_r3",
                "renderer_r4",
            ]),
            2,
        );
        self.register_token(
            "_preset",
            &tokens(&["Minimum", "Low", "Default", "High", "Extreme"]),
            2,
        );
        self.register_token(
            "vid_mode",
            &tokens(&[
                "1024x768",
                "1280x720",
                "1280x800",
                "1366x768",
                "1600x900",
                "1680x1050",
                "1920x1080",
                "2560x1440",
                "3840x2160",
            ]),
            6,
        );
        self.register_bool("rs_fullscreen", true);
        self.register_float("rs_c_gamma", 1.0, 0.5, 1.5);
        self.register_float("rs_c_brightness", 1.0, 0.5, 1.5);
        self.register_float("rs_c_contrast", 1.0, 0.5, 1.5);
        self.register_float("rs_vis_distance", 1.0, 0.4, 1.5);
        self.register_float("r__geometry_lod", 1.2, 0.1, 3.0);
        self.register_float("r__detail_density", 0.3, 0.2, 0.6);
        self.register_int("texture_lod", 1, 0, 4);
        self.register_int("r__tf_aniso", 4, 1, 16);
        self.register_int("r__supersample", 1, 1, 4);
    }

    /// The renderers' options: antialiasing, the sun, ambient occlusion and the
    /// effects (Layers/xrRender/xrRender_console.cpp).
    fn register_render_options(&mut self) {
        self.register_token("r3_msaa", &tokens(&["st_opt_off", "2x", "4x", "8x"]), 0);
        self.register_token(
            "r3_msaa_alphatest",
            &tokens(&[
                "st_opt_off",
                "st_opt_atest_msaa_dx10_0",
                "st_opt_atest_msaa_dx10_1",
            ]),
            0,
        );
        self.register_bool("r3_msaa_opt", false);
        self.register_bool("r2_sun", true);
        self.register_token(
            "r2_sun_quality",
            &tokens(&[
                "st_opt_low",
                "st_opt_medium",
                "st_opt_high",
                "st_opt_ultra",
                "st_opt_extreme",
            ]),
            1,
        );
        self.register_token(
            "r2_sun_shafts",
            &tokens(&["st_opt_off", "st_opt_low", "st_opt_medium", "st_opt_high"]),
            2,
        );
        self.register_token(
            "r2_ssao_mode",
            &tokens(&["disabled", "default", "hdao", "hbao"]),
            1,
        );
        self.register_token(
            "r2_ssao",
            &tokens(&[
                "st_opt_off",
                "st_opt_low",
                "st_opt_medium",
                "st_opt_high",
                "st_opt_ultra",
            ]),
            3,
        );
        self.register_bool("r1_detail_textures", true);
        self.register_bool("r2_detail_bump", true);
        self.register_bool("r2_steep_parallax", false);
        self.register_bool("r3_dynamic_wet_surfaces", true);
        self.register_bool("r3_volumetric_smoke", true);
        self.register_float("r2_slight_fade", 1.0, 0.2, 1.0);
        self.register_float("r2_ls_squality", 1.0, 0.5, 1.0);
        self.register_bool("ai_use_torch_dynamic_lights", true);
        self.register_bool("rs_v_sync", false);
        self.register_bool("rs_refresh_60hz", false);
        self.register_bool("r2_soft_water", true);
        self.register_bool("r2_soft_particles", true);
        self.register_bool("r2_dof_enable", true);
        self.register_bool("r2_volumetric_lights", true);
        self.register_bool("r4_enable_tessellation", false);
    }

    /// Sound: the volumes, the device and the music.
    fn register_sound(&mut self) {
        self.register_float("snd_volume_eff", 1.0, 0.0, 1.0);
        self.register_float("snd_volume_music", 1.0, 0.0, 1.0);
        self.register_token("snd_device", &tokens(&["OpenAL Soft"]), 0);
        self.register_bool("snd_efx", true);
        self.register_bool("g_dynamic_music", false);
        // Clear Sky Enhanced Edition's dynamic music volume (`xrs_dyn_music`).
        self.register_float("snd_volume_dyn_music", 1.0, 0.0, 1.0);
    }

    /// Gameplay (xrGame/console_commands.cpp).
    fn register_gameplay(&mut self) {
        self.register_token(
            "g_game_difficulty",
            &tokens(&["gd_novice", "gd_stalker", "gd_veteran", "gd_master"]),
            1,
        );
        self.register_bool("hud_crosshair", true);
        self.register_bool("cl_dynamiccrosshair", true);
        self.register_bool("hud_weapon", true);
        self.register_bool("hud_crosshair_dist", false);
        self.register_bool("hud_info", true);
        self.register_bool("hud_draw", true);
        self.register_bool("g_crouch_toggle", false);
        self.register_bool("g_important_save", true);
        self.register_bool("g_always_run", true);
        self.register_bool("g_autopickup", true);
        self.register_int("g_sleep_time", 1, 1, 24);
    }

    /// Controls: the mouse.
    fn register_controls(&mut self) {
        self.register_float("mouse_sens", 0.12, 0.001, 0.6);
        self.register_bool("mouse_invert", false);
        self.register_float("cam_inert", 0.0, 0.0, 1.0);
    }

    fn variable(&mut self, name: &str) -> &mut Variable {
        self.variables.entry(name.to_string()).or_default()
    }

    pub fn register_bool(&mut self, name: &str, value: bool) {
        let v = self.variable(name);
        v.kind = VariableType::Bool;
        v.value = if value { "1" } else { "0" }.to_string();
    }

    pub fn register_int(&mut self, name: &str, value: i32, min: i32, max: i32) {
        let v = self.variable(name);
        v.kind = VariableType::Int;
        v.min = min as f32;
        v.max = max as f32;
        v.value = (if value < min {
            min
        } else if max < value {
            max
        } else {
            value
        })
        .to_string();
    }

    pub fn register_float(&mut self, name: &str, value: f32, min: f32, max: f32) {
        let v = self.variable(name);
        v.kind = VariableType::Float;
        v.min = min;
        v.max = max;
        v.value = float_text(clamp_f32(value, min, max));
    }

    pub fn register_string(&mut self, name: &str, value: &str) {
        let v = self.variable(name);
        v.kind = VariableType::String;
        v.value = value.to_string();
    }

    pub fn register_token(&mut self, name: &str, tokens: &[ConsoleToken], value: i32) {
        let v = self.variable(name);
        v.kind = VariableType::Token;
        v.tokens = tokens.to_vec();
        v.value.clear();
        for token in tokens {
            if token.id == value {
                v.value = token.name.clone();
            }
        }
        if v.value.is_empty()
            && let Some(first) = tokens.first()
        {
            v.value = first.name.clone();
        }
    }

    /// Replaces a token variable's table (the host's display modes, sound devices),
    /// keeping the value if it's still there.
    pub fn set_tokens(&mut self, name: &str, tokens: &[ConsoleToken]) {
        let v = self.variable(name);
        v.kind = VariableType::Token;
        v.tokens = tokens.to_vec();
        if !tokens.iter().any(|token| token.name == v.value) {
            v.value = tokens
                .first()
                .map(|token| token.name.clone())
                .unwrap_or_default();
        }
    }

    pub fn has(&self, name: &str) -> bool {
        self.variables.contains_key(name)
    }

    pub fn find(&self, name: &str) -> Option<&Variable> {
        self.variables.get(name)
    }

    /// Returns a variable's value as a number, with its range: `(value, min, max)`.
    /// A token variable's value is its token's id.
    pub fn float_range(&self, name: &str) -> (f32, f32, f32) {
        let Some(v) = self.find(name) else {
            return (0.0, 0.0, 1.0);
        };
        let value = if v.kind == VariableType::Token {
            self.get_token_id(name) as f32
        } else {
            atof(&v.value) as f32
        };
        (value, v.min, v.max)
    }

    pub fn get_float(&self, name: &str) -> f32 {
        self.float_range(name).0
    }

    /// As [`Console::float_range`], in whole numbers.
    pub fn int_range(&self, name: &str) -> (i32, i32, i32) {
        let (value, min, max) = self.float_range(name);
        (value.round() as i32, min as i32, max as i32)
    }

    pub fn get_int(&self, name: &str) -> i32 {
        self.int_range(name).0
    }

    pub fn get_bool(&self, name: &str) -> bool {
        self.find(name).is_some_and(|v| truthy(&v.value))
    }

    pub fn get_string(&self, name: &str) -> String {
        self.find(name).map(|v| v.value.clone()).unwrap_or_default()
    }

    /// Returns a token variable's current token name, such as "gd_stalker", or the
    /// string value.
    pub fn get_token(&self, name: &str) -> String {
        self.get_string(name)
    }

    pub fn get_token_id(&self, name: &str) -> i32 {
        let Some(v) = self.find(name) else { return -1 };
        v.tokens
            .iter()
            .find(|token| token.name == v.value)
            .map(|token| token.id)
            .unwrap_or(-1)
    }

    pub fn get_tokens(&self, name: &str) -> Option<&[ConsoleToken]> {
        self.find(name)
            .filter(|v| v.kind == VariableType::Token)
            .map(|v| v.tokens.as_slice())
    }

    /// Sets a variable by name and text. Returns false if there's no such variable.
    pub fn set(&mut self, name: &str, raw_value: &str) -> bool {
        let Some(v) = self.variables.get_mut(name) else {
            return false;
        };
        let value = trim(raw_value);
        let accepted = match v.kind {
            VariableType::Bool => match lower(value).as_str() {
                "1" | "on" | "true" | "yes" => "1".to_string(),
                "0" | "off" | "false" | "no" => "0".to_string(),
                _ => return true, // X-Ray: "invalid syntax", the value stays
            },
            VariableType::Int => {
                let (number, length) = strtol(value);
                if length == 0 {
                    return true;
                }
                let (min, max) = (v.min as i32, v.max as i32);
                (if number < min {
                    min
                } else if max < number {
                    max
                } else {
                    number
                })
                .to_string()
            }
            VariableType::Float => {
                let (number, length) = strtof(value);
                if length == 0 {
                    return true;
                }
                float_text(clamp_f32(number, v.min, v.max))
            }
            VariableType::String => value.to_string(),
            VariableType::Token => {
                let mut accepted = v
                    .tokens
                    .iter()
                    .rev()
                    .find(|token| token.name == value)
                    .map(|token| token.name.clone())
                    .unwrap_or_default();
                if accepted.is_empty() {
                    // By id too ("g_game_difficulty 2"), as the console takes it.
                    let (id, length) = strtol(value);
                    if length != 0 && length == value.len() {
                        accepted = v
                            .tokens
                            .iter()
                            .rev()
                            .find(|token| token.id == id)
                            .map(|token| token.name.clone())
                            .unwrap_or_default();
                    }
                }
                if accepted.is_empty() {
                    return true;
                }
                accepted
            }
        };
        if accepted == v.value {
            return true;
        }
        v.value = accepted;
        if let Some(changed) = self.on_changed.as_mut() {
            changed(name);
        }
        true
    }

    /// Sets a variable from "name value": a bool from 1, 0, on, off, true or false,
    /// a token by name or id, and numbers clamped to their range. Returns true if
    /// the command named a variable, whether or not the value was accepted, and
    /// false for anything else (a command the engine or the host answers).
    pub fn execute(&mut self, command: &str) -> bool {
        let text = trim(command);
        let space = text.find([' ', '\t']);
        let name = space.map(|at| &text[..at]).unwrap_or(text);
        if !self.has(name) {
            return false;
        }
        // Without a value, X-Ray prints the variable, so there is nothing to set.
        if let Some(at) = space {
            self.set(name, &text[at + 1..]);
        }
        true
    }

    /// Returns user.ltx: one "name value" per line, with the variables that are at
    /// their defaults too.
    pub fn save_text(&self) -> String {
        self.variables
            .iter()
            .map(|(name, v)| format!("{name} {}\n", v.value))
            .collect()
    }

    pub fn load_text(&mut self, text: &str) {
        for line in text.split('\n') {
            let line = trim(line);
            if line.is_empty() || line.starts_with(';') || line.starts_with('/') {
                continue;
            }
            self.execute(line);
        }
    }

    pub fn variables(&self) -> &BTreeMap<String, Variable> {
        &self.variables
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn variables_and_commands() {
        let mut console = Console::new();
        let changed = Rc::new(RefCell::new(Vec::new()));
        let log = changed.clone();
        console.on_changed = Some(Box::new(move |name| {
            log.borrow_mut().push(name.to_string())
        }));

        // X-Ray's defaults, in their types.
        assert_eq!(console.float_range("mouse_sens"), (0.12, 0.001, 0.6));
        assert_eq!(console.int_range("r__tf_aniso"), (4, 1, 16));
        assert_eq!(console.int_range("g_sleep_time"), (1, 1, 24));
        assert!(
            console.get_bool("rs_fullscreen")
                && !console.get_bool("mouse_invert")
                && !console.get_bool("no_such")
        );
        assert_eq!(
            (
                console.get_token("g_game_difficulty").as_str(),
                console.get_token_id("g_game_difficulty")
            ),
            ("gd_stalker", 1)
        );
        assert_eq!(console.get_float("g_game_difficulty"), 1.0);
        assert_eq!(console.float_range("no_such"), (0.0, 0.0, 1.0));
        assert!(
            console.get_tokens("vid_mode").unwrap().len() == 9
                && console.get_tokens("mouse_sens").is_none()
        );

        // Commands: numbers are clamped, bools taken by word, and tokens by name or id.
        assert!(console.execute("  mouse_sens 5 "));
        assert_eq!(console.get_string("mouse_sens"), "0.6");
        assert!(console.execute("r__tf_aniso\t8.9x") && console.get_int("r__tf_aniso") == 8);
        assert!(console.execute("mouse_invert ON") && console.get_bool("mouse_invert"));
        // Invalid, so the value stays.
        assert!(console.execute("mouse_invert maybe") && console.get_bool("mouse_invert"));
        assert!(
            console.execute("g_game_difficulty gd_master")
                && console.get_token_id("g_game_difficulty") == 3
        );
        assert!(
            console.execute("g_game_difficulty 0")
                && console.get_token("g_game_difficulty") == "gd_novice"
        );
        assert!(
            console.execute("g_game_difficulty 7")
                && console.execute("g_game_difficulty 1x")
                && console.get_token_id("g_game_difficulty") == 0
        );
        assert!(
            console.execute("rs_c_gamma")
                && console.execute("rs_c_gamma abc")
                && console.get_float("rs_c_gamma") == 1.0
        );
        assert!(!console.execute("quit") && !console.execute("") && !console.set("no_such", "1"));
        assert!(console.execute("mouse_sens 0.6")); // no change, no call
        assert_eq!(
            *changed.borrow(),
            [
                "mouse_sens",
                "r__tf_aniso",
                "mouse_invert",
                "g_game_difficulty",
                "g_game_difficulty"
            ]
        );

        // The host's own token table: the value is kept if it is still there.
        let modes = [
            ConsoleToken {
                name: "800x600".into(),
                id: 0,
            },
            ConsoleToken {
                name: "1920x1080".into(),
                id: 1,
            },
        ];
        console.set_tokens("vid_mode", &modes);
        assert_eq!(
            (
                console.get_token("vid_mode").as_str(),
                console.get_token_id("vid_mode")
            ),
            ("1920x1080", 1)
        );
        console.set_tokens("vid_mode", &modes[..1]);
        assert_eq!(console.get_token("vid_mode"), "800x600");
        console.register_string("user_name", "Strelok");
        assert!(
            console.execute("user_name  Marked One ")
                && console.get_string("user_name") == "Marked One"
        );
    }

    #[test]
    fn user_ltx() {
        let mut console = Console::new();
        console.load_text("; comment\r\n// another\r\nsnd_volume_music 0.25\r\n\r\nrs_v_sync on\nunknown_command 1\ntexture_lod 9\n");
        assert!(
            console.get_float("snd_volume_music") == 0.25
                && console.get_bool("rs_v_sync")
                && console.get_int("texture_lod") == 4
        );
        let saved = console.save_text();
        assert!(
            saved.contains("snd_volume_music 0.25\n")
                && saved.contains("g_game_difficulty gd_stalker\n")
                && saved.contains("r__geometry_lod 1.2\n")
        );
        assert_eq!(saved.lines().count(), console.variables().len());
        // What was saved loads into the same values.
        let mut other = Console::new();
        other.load_text(&saved);
        assert_eq!(other.save_text(), saved);
    }
}
