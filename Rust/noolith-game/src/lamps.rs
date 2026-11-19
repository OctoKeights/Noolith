//! The level's lamps: the port of `ANoolithLamp` (NoolithLamp.cpp) and of
//! `ANoolithLevelActor::AddLights` (NoolithLevelActor.cpp), on the
//! `unreal-last` branch. X-Ray loads every static level light but the sun as a
//! point light, spots included, with its own falloff, saturate(1 - d^2 /
//! range^2); Unreal's lamps had that falloff, an intensity without units (as
//! the game's), specular at 0.2 of the diffuse, shadows, and faded out at the
//! distance X-Ray stops drawing them. Here they are worked out; the front end
//! makes them lights.

use noolith_data::level::LevelLight;

/// X-Ray's light type of the sun.
pub const SUN: u32 = 3;

/// `noolith.LampFade`'s default: how far away lamps still light, as the
/// game's r2_slight_fade.
pub const DEFAULT_FADE: f32 = 0.5;

/// Specular at 0.2 of the diffuse, as the game sets it.
pub const SPECULAR_SCALE: f32 = 0.2;

/// The player's settings for the lamps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampSettings {
    /// `noolith.LampIntensity`: the intensity of a lamp whose game colour is
    /// 1.0.
    pub intensity: f32,
    /// `noolith.LampShadows`.
    pub shadows: bool,
    /// `noolith.LampFade` (0.2 to 1, bigger is farther; 0 = never).
    pub fade: f32,
}

impl Default for LampSettings {
    fn default() -> Self {
        LampSettings {
            intensity: 5.0,
            shadows: true,
            fade: DEFAULT_FADE,
        }
    }
}

/// A lamp as it lights the level.
#[derive(Clone, Debug, PartialEq)]
pub struct Lamp {
    /// Where it is in level.json's lights.
    pub index: usize,
    /// X-Ray's light controller (light group).
    pub controller: u32,
    /// In the converter's space, cm.
    pub position: [f32; 3],
    /// The game's colour with its brightest channel at 1 (black if it has
    /// none).
    pub colour: [f32; 3],
    /// Unreal's intensity without units: the game's brightness times the
    /// player's Lamp brightness.
    pub intensity: f32,
    /// Where the light has faded to nothing, cm (at least 1).
    pub range: f32,
    pub shadows: bool,
    /// Whether it lights at all: switched on, and not black.
    pub visible: bool,
    /// How far away it still lights, cm (0: always); it fades out over the
    /// last `fade_range` of that.
    pub max_distance: f32,
    pub fade_range: f32,
}

impl Lamp {
    /// A level light as a lamp, `brightness_scale` times the game's
    /// brightness (for dimming and flicker), on or off. `ANoolithLamp::Setup`
    /// and `Refresh`.
    pub fn new(
        index: usize,
        light: &LevelLight,
        settings: LampSettings,
        brightness_scale: f32,
        on: bool,
    ) -> Lamp {
        let colour = light.color.map(|channel| channel.max(0.0));
        let brightness = colour[0].max(colour[1]).max(colour[2]);
        // Unreal stores light colours as 8-bit, so brightness above 1 goes
        // into the intensity.
        let lit = brightness > 1e-4;
        Lamp {
            index,
            controller: light.controller,
            position: light.position,
            colour: if lit {
                colour.map(|channel| channel / brightness)
            } else {
                [0.0; 3]
            },
            intensity: brightness * brightness_scale.max(0.0) * settings.intensity,
            range: light.range.max(1.0),
            shadows: settings.shadows,
            visible: on && lit,
            max_distance: max_distance(light.range, settings.fade),
            fade_range: max_distance(light.range, settings.fade) * 0.2,
        }
    }

    /// How much of its light reaches as far as `distance` (cm) from it: 1,
    /// fading to 0 over the last fifth of its distance.
    pub fn fade_at(&self, distance: f32) -> f32 {
        if self.max_distance <= 0.0 {
            return 1.0;
        }
        let start = self.max_distance - self.fade_range;
        if distance <= start {
            1.0
        } else if self.fade_range <= 0.0 {
            0.0
        } else {
            ((self.max_distance - distance) / self.fade_range).clamp(0.0, 1.0)
        }
    }
}

/// How far away a lamp of a range (cm) still lights, cm; 0 for no limit.
/// X-Ray stops drawing a (shadowed) static light once it covers too little of
/// the screen (light::get_LOD, checked in r__dsgraph_build): ssa =
/// r2_slight_fade * range / distance^2 against r__ssa_glod_end (64) scaled by
/// the screen, g_fSCREEN = width * height * (90 / fov)^2 * r__geometry_lod
/// (r2_R_calculate.cpp). Taken at 1920x1080, the game's 67.5 degree field of
/// view and r__geometry_lod 0.75: about 55 m x sqrt(range in m) at the
/// default fade.
pub fn max_distance(range: f32, fade: f32) -> f32 {
    let fade = fade.clamp(0.0, 4.0);
    if fade <= 0.0 {
        return 0.0;
    }
    let reference_screen = 1920.0 * 1080.0 * (90.0f32 / 67.5).powi(2) * 0.75;
    let ssa_end = (64.0f32 / 3.0).powi(2) / reference_screen;
    let range_metres = (range / 100.0).max(0.01);
    (fade * range_metres / ssa_end).sqrt() * 100.0
}

/// The lamps of a level's lights: every light but the sun, on, at the game's
/// brightness. `AddLights`.
pub fn lamps(lights: &[LevelLight], settings: LampSettings) -> Vec<Lamp> {
    lights
        .iter()
        .enumerate()
        .filter(|(_, light)| light.light_type != SUN)
        .map(|(index, light)| Lamp::new(index, light, settings, 1.0, true))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(light_type: u32, color: [f32; 3], range: f32) -> LevelLight {
        LevelLight {
            light_type,
            color,
            position: [100.0, 200.0, 300.0],
            range,
            controller: 7,
            ..LevelLight::default()
        }
    }

    #[test]
    fn every_light_but_the_sun_is_a_lamp() {
        let lights = [
            light(3, [1.0; 3], 0.0),
            light(1, [2.0, 1.0, 0.5], 1000.0),
            light(2, [0.0; 3], 0.0),
        ];
        let lamps = lamps(&lights, LampSettings::default());
        assert_eq!(lamps.len(), 2);
        let bright = &lamps[0];
        assert_eq!(bright.index, 1);
        assert_eq!(bright.controller, 7);
        assert_eq!(bright.colour, [1.0, 0.5, 0.25]);
        assert_eq!(bright.intensity, 10.0);
        assert!(bright.visible && bright.shadows);
        // A black light lights nothing; no range is a range of 1 cm.
        assert!(!lamps[1].visible);
        assert_eq!(lamps[1].range, 1.0);
    }

    #[test]
    fn lamps_fade_where_x_ray_stops_drawing_them() {
        // About 55 m x sqrt(range in m) at the default.
        let ten = max_distance(1000.0, DEFAULT_FADE);
        assert!((ten / 100.0 / 10f32.sqrt() - 55.0).abs() < 1.0, "{ten}");
        assert_eq!(max_distance(1000.0, 0.0), 0.0);
        let lamp = Lamp::new(
            0,
            &light(1, [1.0; 3], 1000.0),
            LampSettings::default(),
            1.0,
            true,
        );
        assert_eq!(lamp.fade_at(0.0), 1.0);
        assert_eq!(lamp.fade_at(lamp.max_distance * 0.79), 1.0);
        assert!((lamp.fade_at(lamp.max_distance * 0.9) - 0.5).abs() < 1e-3);
        assert_eq!(lamp.fade_at(lamp.max_distance * 2.0), 0.0);
        let always = Lamp::new(
            0,
            &light(1, [1.0; 3], 1000.0),
            LampSettings {
                fade: 0.0,
                ..LampSettings::default()
            },
            1.0,
            true,
        );
        assert_eq!(always.fade_at(1e9), 1.0);
    }

    #[test]
    fn dimmed_and_switched_off_lamps() {
        let bulb = light(1, [0.5; 3], 500.0);
        let dim = Lamp::new(0, &bulb, LampSettings::default(), 0.5, true);
        assert_eq!(dim.intensity, 1.25);
        assert!(!Lamp::new(0, &bulb, LampSettings::default(), 1.0, false).visible);
    }
}
