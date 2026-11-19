//! The player's torch: what the game says it is, and its beam following the
//! view. The port of `FNoolithTorchDef` (NoolithTorch.cpp) and of the torch
//! in `ANoolithCharacter` (NoolithCharacter.cpp), on the `unreal-last`
//! branch, after X-Ray's `CTorch` (Torch.cpp).
//!
//! The game defines its torch as `CTorch::net_Spawn` reads it: `[device_torch]`
//! in the item configs names the torch's model, and the model's user data (or
//! the file it `#include`s, such as models\objects\light_night.ltx in Call of
//! Pripyat) holds `[torch_definition]`. The `*_r2` values are the ones the
//! game's DX9+ renderers use.
//!
//! The beam follows the view with a lag, faster the further behind it is and
//! never more than 30 degrees behind. It starts beside the head and turns in
//! to cross the view at half its range. A small light round the player, the
//! omni, goes with it.
//!
//! Lengths are in metres and angles in radians unless they say otherwise; the
//! places and directions are in X-Ray's space, as the player's view is
//! (`crate::player`).

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::path::Path;

use noolith_data::ini::{DiskFiles, Ini};
use noolith_data::json::{parse_json, read_text_file};

use crate::environment::config_dir;

/// `TORCH_DEFINITION`.
const DEFINITION: &str = "torch_definition";

/// `CTorch`'s inertia: the furthest the beam is behind the view, and how fast
/// it catches up at that and when it's there (radians a second).
const INERTIA_CLAMP: f32 = PI / 6.0;
const INERTIA_SPEED_MAX: f32 = 7.5;
const INERTIA_SPEED_MIN: f32 = 0.5;
/// Where the beam and the omni start from the eyes (`TORCH_OFFSET`,
/// `OMNI_OFFSET`): to the right, up and forward of the head.
const TORCH_OFFSET: [f32; 3] = [0.2, 0.1, -0.3];
const OMNI_OFFSET: [f32; 3] = [0.2, 0.1, -0.1];

/// The torch as the game defines it. The defaults are Call of Pripyat's.
#[derive(Clone, Debug, PartialEq)]
pub struct TorchDef {
    /// `color_r2`.
    pub colour: [f32; 3],
    /// `range_r2`, m.
    pub range: f32,
    /// `omni_color_r2`: the small light round the player.
    pub omni_colour: [f32; 3],
    /// `omni_range_r2`, m.
    pub omni_range: f32,
    /// `spot_angle`: the whole cone, degrees.
    pub spot_angle: f32,
    /// The beam's shape.
    pub spot_texture: String,
    /// `[device_torch]`'s `snd_turn_on` and `snd_turn_off`, if any.
    pub sound_on: String,
    pub sound_off: String,
}

impl Default for TorchDef {
    fn default() -> TorchDef {
        TorchDef {
            colour: [0.6, 0.55, 0.55],
            range: 15.0,
            omni_colour: [1.0, 1.0, 1.0],
            omni_range: 0.75,
            spot_angle: 75.0,
            spot_texture: "internal\\internal_light_torch_r2".to_owned(),
            sound_on: String::new(),
            sound_off: String::new(),
        }
    }
}

/// `r_fcolor`: "r,g,b[,a]".
fn colour(value: &str) -> Option<[f32; 3]> {
    let mut parts = value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(atof);
    Some([parts.next()?, parts.next()?, parts.next()?])
}

/// C's `atof`: the number a text starts with, 0 if it starts with none.
fn atof(text: &str) -> f32 {
    let text = text.trim_start();
    let mut end = 0;
    for (at, _) in text.char_indices().chain([(text.len(), ' ')]) {
        if text[..at].parse::<f32>().is_ok() {
            end = at;
        } else if at > 0 && !text[..at].ends_with(['-', '+', '.', 'e', 'E']) {
            break;
        }
    }
    text[..end].parse().unwrap_or(0.0)
}

impl TorchDef {
    /// The torch of a `[torch_definition]`: the lines it has, over the
    /// defaults. `None` if the ini has no such section.
    pub fn of_definition(definition: &Ini) -> Option<TorchDef> {
        if !definition.section_exist(DEFINITION) {
            return None;
        }
        let read = |key: &str| definition.read_string(DEFINITION, key);
        // The *_r2 value if there is one, otherwise the plain one.
        let r2 = |key: &str| read(&format!("{key}_r2")).or_else(|| read(key));
        let mut torch = TorchDef::default();
        if let Some(value) = r2("color").and_then(colour) {
            torch.colour = value;
        }
        if let Some(value) = r2("omni_color").and_then(colour) {
            torch.omni_colour = value;
        }
        if let Some(value) = r2("range") {
            torch.range = atof(value);
        }
        if let Some(value) = r2("omni_range") {
            torch.omni_range = atof(value);
        }
        if let Some(value) = read("spot_angle") {
            torch.spot_angle = atof(value);
        }
        if let Some(value) = read("spot_texture") {
            torch.spot_texture = value.to_owned();
        }
        Some(torch)
    }

    /// The torch of a converted game (`ConvertedData/<game>`). Where the
    /// game's configs don't say, the defaults are kept.
    pub fn read(game: &Path) -> TorchDef {
        let configs = config_dir(game);
        let system = configs.join("system.ltx");
        if !system.is_file() {
            return TorchDef::default();
        }
        let settings = Ini::load_file(&system.to_string_lossy());
        let line = |key: &str| settings.read_string("device_torch", key);
        let sounds = |mut torch: TorchDef| {
            torch.sound_on = line("snd_turn_on").unwrap_or_default().to_owned();
            torch.sound_off = line("snd_turn_off").unwrap_or_default().to_owned();
            torch
        };
        // The model's user data, from the converted models' index. It is an
        // ini of its own (`CKinematics::LL_UserData`), whose #includes are
        // relative to the config folder.
        let defined = line("visual").and_then(|visual| {
            let mut model = visual.to_lowercase().replace('\\', "/");
            if model.ends_with(".ogf") {
                model.truncate(model.len() - 4);
            }
            let index = parse_json(&read_text_file(&game.join("models.json")))?;
            let entry = index.find("models")?.find(&format!("meshes/{model}"))?;
            let user_data = entry.find("userData")?.as_str()?;
            let definition = Ini::parse(user_data, &configs.to_string_lossy(), &DiskFiles);
            TorchDef::of_definition(&definition)
        });
        sounds(defined.unwrap_or_default())
    }
}

/// An angle within -pi..pi.
fn unwind(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

/// X-Ray's `angle_lerp`: `current` moved towards `target` by at most
/// `speed * dt`, the short way round.
fn angle_lerp(current: f32, target: f32, speed: f32, dt: f32) -> f32 {
    let difference = unwind(target - current);
    if difference.abs() < 1e-6 {
        return current;
    }
    current + difference.signum() * (speed * dt).min(difference.abs())
}

/// X-Ray's `angle_inertion_var`: `source` following `target`, faster the
/// further behind it is, and never more than `clamp` behind.
pub fn angle_inertia(
    source: f32,
    target: f32,
    min_speed: f32,
    max_speed: f32,
    clamp: f32,
    dt: f32,
) -> f32 {
    let (target, source) = (unwind(target), unwind(source));
    let speed = ((max_speed - min_speed) * unwind(target - source) / clamp).abs() + min_speed;
    let source = unwind(angle_lerp(source, target, speed, dt));
    let behind = unwind(source - target);
    source - (behind - behind.clamp(-clamp, clamp))
}

/// Where the torch shines this frame, from the eyes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    /// Where the beam starts, from the eyes (m).
    pub from: [f32; 3],
    /// The way it shines.
    pub direction: [f32; 3],
    /// Where the omni is, from the eyes (m).
    pub omni: [f32; 3],
}

/// The torch's state.
#[derive(Clone, Debug, PartialEq)]
pub struct Torch {
    pub on: bool,
    /// The beam's yaw and pitch, lagging the view.
    view: [f32; 2],
    /// How far the beam turns in to meet the view at half its range.
    converge: f32,
}

impl Torch {
    /// A torch of this definition, off.
    pub fn new(def: &TorchDef) -> Torch {
        Torch {
            on: false,
            view: [0.0; 2],
            converge: FRAC_PI_2 - (def.range * 0.5 / TORCH_OFFSET[0].abs()).atan(),
        }
    }

    /// Switches it on or off; switched on, the beam starts where the view
    /// looks. Returns whether it changed (the click is heard).
    pub fn switch(&mut self, on: bool, yaw: f32, pitch: f32) -> bool {
        if self.on == on {
            return false;
        }
        self.on = on;
        if on {
            self.view = [yaw, unwind(pitch)];
        }
        true
    }

    /// A frame of the beam following the view (yaw to the right, pitch up),
    /// and where it and the omni are beside the head as the head turns.
    pub fn update(&mut self, yaw: f32, pitch: f32, dt: f32) -> Beam {
        let follow = |from: f32, to: f32| {
            angle_inertia(
                from,
                to,
                INERTIA_SPEED_MIN,
                INERTIA_SPEED_MAX,
                INERTIA_CLAMP,
                dt,
            )
        };
        self.view = [
            follow(self.view[0], yaw),
            follow(self.view[1], unwind(pitch)),
        ];
        // The head's axes: forward where the view looks, right, and up.
        let forward = direction(yaw, pitch);
        let right = [yaw.cos(), 0.0, -yaw.sin()];
        let up = [
            forward[1] * right[2] - forward[2] * right[1],
            forward[2] * right[0] - forward[0] * right[2],
            forward[0] * right[1] - forward[1] * right[0],
        ];
        let beside = |offset: [f32; 3]| {
            [0, 1, 2].map(|i| right[i] * offset[0] + up[i] * offset[1] + forward[i] * offset[2])
        };
        Beam {
            from: beside(TORCH_OFFSET),
            direction: direction(self.view[0] - self.converge, self.view[1]),
            omni: beside(OMNI_OFFSET),
        }
    }
}

/// The way a yaw and pitch look.
fn direction(yaw: f32, pitch: f32) -> [f32; 3] {
    let level = pitch.cos();
    [yaw.sin() * level, pitch.sin(), yaw.cos() * level]
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::ini::NoFiles;

    #[test]
    fn the_definition_is_read_over_the_defaults() {
        let ini = Ini::parse(
            "[torch_definition]\ncolor = 1,1,1\ncolor_r2 = 0.9, 0.8, 0.7, 0.2\nrange = 20\n\
             range_r2 = 30.5\nomni_range = 1.5\nspot_angle = 60\nspot_texture = lights\\torch\n",
            "",
            &NoFiles,
        );
        let torch = TorchDef::of_definition(&ini).unwrap();
        assert_eq!(torch.colour, [0.9, 0.8, 0.7]);
        assert_eq!(torch.range, 30.5);
        assert_eq!(torch.omni_range, 1.5);
        assert_eq!(torch.omni_colour, [1.0; 3]);
        assert_eq!(torch.spot_angle, 60.0);
        assert_eq!(torch.spot_texture, "lights\\torch");
        assert!(TorchDef::of_definition(&Ini::parse("[other]\n", "", &NoFiles)).is_none());
    }

    #[test]
    fn numbers_as_c_reads_them() {
        assert_eq!(atof(" 1.5 ; m"), 1.5);
        assert_eq!(atof("-2e1x"), -20.0);
        assert_eq!(atof("x"), 0.0);
        assert_eq!(colour("0.1, 0.2"), None);
    }

    #[test]
    fn a_converted_games_torch() {
        let game = std::env::temp_dir().join(format!("noolith-torch-{}", std::process::id()));
        let configs = game.join("configs");
        std::fs::create_dir_all(configs.join("models/objects")).unwrap();
        std::fs::write(
            configs.join("system.ltx"),
            "[device_torch]\nvisual = Dynamics\\Devices\\dev_torch.ogf\nsnd_turn_on = device\\on\n",
        )
        .unwrap();
        std::fs::write(
            configs.join("models/objects/light_night.ltx"),
            "[torch_definition]\nrange_r2 = 22\nomni_color_r2 = 0.5,0.5,0.4\n",
        )
        .unwrap();
        std::fs::write(
            game.join("models.json"),
            "{\"models\": {\"meshes/dynamics/devices/dev_torch\": {\"userData\": \
             \"#include \\\"models\\\\objects\\\\light_night.ltx\\\"\"}}}",
        )
        .unwrap();
        let torch = TorchDef::read(&game);
        std::fs::remove_dir_all(&game).ok();
        assert_eq!(torch.range, 22.0);
        assert_eq!(torch.omni_colour, [0.5, 0.5, 0.4]);
        assert_eq!(torch.sound_on, "device\\on");
        assert_eq!(torch.sound_off, "");
        // A game without configs has Call of Pripyat's.
        assert_eq!(TorchDef::read(&game), TorchDef::default());
    }

    #[test]
    fn the_beam_lags_the_view_and_catches_up() {
        // 20 degrees behind: 0.5 + 7 x 20/30 radians a second.
        let behind = 20f32.to_radians();
        let after = angle_inertia(0.0, behind, 0.5, 7.5, PI / 6.0, 0.01);
        assert!((after - (0.5 + 7.0 * 2.0 / 3.0) * 0.01).abs() < 1e-5);
        // Never more than 30 degrees behind, either way round.
        let after = angle_inertia(0.0, 2.0, 0.5, 7.5, PI / 6.0, 0.01);
        assert!((after - (2.0 - PI / 6.0)).abs() < 1e-5);
        let after = angle_inertia(3.0, -3.0, 0.5, 7.5, PI / 6.0, 0.0);
        assert!((unwind(after - 3.0)).abs() < 1e-5);
        // There in the end.
        let mut angle = 0.0;
        for _ in 0..200 {
            angle = angle_inertia(angle, 0.4, 0.5, 7.5, PI / 6.0, 0.01);
        }
        assert!((angle - 0.4).abs() < 1e-4);
    }

    #[test]
    fn the_torch_is_beside_the_head_and_turns_in() {
        let def = TorchDef::default();
        let mut torch = Torch::new(&def);
        assert!(torch.switch(true, 0.0, 0.0) && !torch.switch(true, 1.0, 0.0));
        let beam = torch.update(0.0, 0.0, 0.016);
        // 20 cm to the right (x), 10 cm up and 30 cm back.
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5);
        assert!(near(beam.from, [0.2, 0.1, -0.3]), "{:?}", beam.from);
        assert!(near(beam.omni, [0.2, 0.1, -0.1]));
        // It crosses the view at half its range: 7.5 m ahead of where it starts.
        let reach = 7.5 / beam.direction[2];
        assert!((beam.from[0] + beam.direction[0] * reach).abs() < 1e-3);
        assert!(beam.direction[0] < 0.0 && beam.direction[1].abs() < 1e-6);
        // Looking right and up, the head's axes turn with it.
        let beam = torch.update(FRAC_PI_2, 0.0, 0.016);
        assert!(near(beam.from, [-0.3, 0.1, -0.2]), "{:?}", beam.from);
        let mut torch = Torch::new(&def);
        torch.switch(true, 0.0, FRAC_PI_2 - 0.001);
        let beam = torch.update(0.0, FRAC_PI_2 - 0.001, 0.016);
        // Up is now back along -z, forward is up.
        assert!((beam.from[1] + 0.3).abs() < 1e-2 && (beam.from[2] + 0.1).abs() < 1e-2);
        assert!(torch.switch(false, 0.0, 0.0) && !torch.on);
    }
}
