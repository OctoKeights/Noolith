//! The level's lamps as Monorok's punctual ray-traced lights (`PointLight` /
//! `SpotLight`): port of `ANoolithLamp` (`NoolithLamp.cpp` on `unreal-last`)
//! and `lamps.rs` (on `bevy-last`), with the light curves in
//! `noolith_game::lamps`.
//!
//! Unlike Bevy Solari (which could not trace punctual `PointLight`/`SpotLight`
//! entities and required hidden glowing octahedra), Monorok's `VulkanAaaaPipeline`
//! natively samples `world.point_lights` and `world.spot_lights` in hardware
//! ReSTIR DI and volumetrics!

use std::collections::HashSet;
use std::f32::consts::PI;

use monorok::core::Vec3;
use monorok::ecs::{Entity, PointLight, SpotLight, Transform, World};
use noolith_game::lamps::Lamp;

use crate::space;

/// Maximum punctual lights kept active in `world.point_lights` + `world.spot_lights`
/// so `aaaa_pbr_gi_post.slang` evaluates all room, corridor, campfire, and
/// street lamps within its deterministic `lightCount <= 64` direct-light path
/// while leaving 16 slots of headroom for the player's torch, muzzle flash,
/// detector, and anomalies.
pub const ACTIVE_LIGHT_BUDGET: usize = 48;

/// Custom ECS component attached to spawned static and hanging level lamps.
#[derive(Clone, Debug)]
pub struct LevelLamp {
    pub lamp: Lamp,
    pub is_spot: bool,
    pub outer_cone_rad: f32,
    pub switched_off: bool,
}

/// Computes Monorok punctual luminous power matching X-Ray's attenuation
/// halfway to `lamp.range` (`evaluateLightAttenuation`: `P * window^2 / (d^2 + 0.25)`),
/// scaled by `PI` to account for Disney diffuse `albedo / PI`.
#[must_use]
pub fn lumens(lamp: &Lamp) -> f32 {
    lumens_of(lamp.intensity, lamp.range / 100.0)
}

/// Computes Monorok punctual luminous power for an X-Ray light of `intensity`
/// (`raw_brightness * noolith.LampIntensity`, default `5.0`) and `range` (metres),
/// accounting for Monorok's direct `I / (d^2 + 0.25)` shader attenuation (which
/// does not divide by `4 * PI` like Bevy).
#[must_use]
pub fn lumens_of(intensity: f32, range: f32) -> f32 {
    let half = (range * 0.5).clamp(0.5, 10.0);
    let illuminance = (intensity / 5.0) * 0.85 * PI;
    illuminance * (half * half + 0.25) / (1.0f32 - 0.0625).powi(2)
}

/// Spawns visible static level lamps into `world` and returns their entity IDs.
pub fn spawn_lamps(world: &mut World, lamps: &[Lamp]) -> Vec<Entity> {
    let mut spawned = Vec::new();
    for lamp in lamps.iter().filter(|l| l.visible) {
        let ent = world.spawn();
        world.transforms.insert_tracked(
            ent,
            Transform::from_position(space::position(lamp.position)),
            world.tick,
        );
        world.insert_custom(
            ent,
            LevelLamp {
                lamp: lamp.clone(),
                is_spot: false,
                outer_cone_rad: 0.75,
                switched_off: false,
            },
        );
        spawned.push(ent);
    }
    spawned
}

/// Fades point and spot lamps by camera distance (`Lamp::fade_at`) and mounts
/// `PointLight` / `SpotLight` components ONLY on the nearest active lamps within
/// [`ACTIVE_LIGHT_BUDGET`] so `VulkanAaaaPipeline` evaluates every room lamp
/// deterministically on every pixel without RIS noise.
pub fn fade_lamps(world: &mut World, eye: Vec3) {
    let Some(col) = world.custom_column::<LevelLamp>() else {
        return;
    };
    let entries: Vec<(Entity, LevelLamp)> = col.iter().map(|(ent, ll)| (ent, ll.clone())).collect();
    let lamp_set: HashSet<Entity> = entries.iter().map(|&(e, _)| e).collect();

    let non_lamp_lights = world
        .point_lights
        .iter()
        .filter(|(e, _)| !lamp_set.contains(e))
        .count()
        + world
            .spot_lights
            .iter()
            .filter(|(e, _)| !lamp_set.contains(e))
            .count();
    let budget = ACTIVE_LIGHT_BUDGET.saturating_sub(non_lamp_lights);

    let mut candidates: Vec<(f32, usize)> = Vec::new();
    for (idx, (ent, ll)) in entries.iter().enumerate() {
        if ll.switched_off || !ll.lamp.visible {
            continue;
        }
        let pos = world
            .transforms
            .get(*ent)
            .map_or(Vec3::ZERO, |t| t.position);
        let dist_m = (pos - eye).length();
        let fade = ll.lamp.fade_at(dist_m * 100.0);
        if fade <= 1e-4 {
            continue;
        }
        let range_m = (ll.lamp.range / 100.0).max(0.1);
        let outside = (dist_m - range_m).max(0.0);
        if outside > 24.0 {
            continue;
        }
        // Rank by effective irradiance at `eye` (with a 4x priority boost when
        // `eye` lies inside `range_m`) so room lamps right next to the player
        // always beat distant high-wattage outdoor tower floodlights.
        let in_range_boost = if outside <= 0.0 { 4.0 } else { 1.0 };
        let irradiance = lumens(&ll.lamp) * fade * in_range_boost / (dist_m * dist_m + 0.35);
        candidates.push((-irradiance, idx));
    }

    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut chosen = vec![false; entries.len()];
    for &(_, idx) in candidates.iter().take(budget) {
        chosen[idx] = true;
    }

    let tick = world.tick;
    for (idx, (ent, ll)) in entries.iter().enumerate() {
        if !chosen[idx] {
            world.point_lights.remove(*ent);
            world.spot_lights.remove(*ent);
            continue;
        }
        let pos = world
            .transforms
            .get(*ent)
            .map_or(Vec3::ZERO, |t| t.position);
        let fade = ll.lamp.fade_at((pos - eye).length() * 100.0);
        let intensity_lumens = lumens(&ll.lamp) * fade;
        let color = Vec3::new(ll.lamp.colour[0], ll.lamp.colour[1], ll.lamp.colour[2]);
        // Match X-Ray's `1 - d^2 / R^2` outer-room reach against Monorok's steeper
        // `(1 - (d / R_eff)^4)^2 / (d^2 + 0.25)` Karis window (`1.08x` cutoff radius).
        let range_m = (ll.lamp.range / 100.0 * 1.08).clamp(0.5, 18.0);

        if ll.is_spot {
            world.point_lights.remove(*ent);
            let outer = ll.outer_cone_rad.clamp(0.1, 1.45);
            world.spot_lights.insert_tracked(
                *ent,
                SpotLight {
                    color,
                    intensity_lumens,
                    range_m,
                    inner_cone_rad: outer * 0.72,
                    outer_cone_rad: outer,
                    // `>= 0.25` enables Monorok's cage-clearing opaque wall-shadow ray (`lDist - 0.52`),
                    // preventing 50 cm lantern cages from self-occluding while stopping lamps from
                    // bleeding through walls, floors, and ceilings into adjacent rooms!
                    source_radius_m: 0.52,
                    cast_shadows: ll.lamp.shadows,
                },
                tick,
            );
        } else {
            world.spot_lights.remove(*ent);
            world.point_lights.insert_tracked(
                *ent,
                PointLight {
                    color,
                    intensity_lumens,
                    range_m,
                    source_radius_m: 0.52,
                    cast_shadows: ll.lamp.shadows,
                },
                tick,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::level::LevelLight;
    use noolith_game::lamps::LampSettings;

    #[test]
    fn as_bright_halfway_as_x_ray() {
        let light = LevelLight {
            range: 1000.0,
            ..LevelLight::default()
        };
        let lamp = Lamp::new(0, &light, LampSettings::default(), 1.0, true);
        let mono = lumens(&lamp) / (25.0 + 0.25) * (1.0f32 - 0.0625).powi(2);
        let target = 0.85 * PI;
        assert!((mono / target - 1.0).abs() < 1e-4);
    }

    #[test]
    fn fade_lamps_culls_distant_lights_to_deterministic_forty_eight_light_budget() {
        let mut world = World::new();
        let make = || {
            let light = LevelLight {
                color: [1.0; 3],
                range: 1000.0,
                ..LevelLight::default()
            };
            Lamp::new(0, &light, LampSettings::default(), 1.0, true)
        };
        for i in 0..(ACTIVE_LIGHT_BUDGET + 6) {
            let ent = world.spawn();
            world
                .transforms
                .insert(ent, Transform::from_xyz((i as f32 + 1.0) * 0.5, 0.0, 0.0));
            world.insert_custom(
                ent,
                LevelLamp {
                    lamp: make(),
                    is_spot: i % 2 == 1,
                    outer_cone_rad: 0.6,
                    switched_off: false,
                },
            );
        }

        let far = world.spawn();
        world
            .transforms
            .insert(far, Transform::from_xyz(500.0, 0.0, 0.0));
        world.point_lights.insert(far, PointLight::default());
        world.insert_custom(
            far,
            LevelLamp {
                lamp: make(),
                is_spot: false,
                outer_cone_rad: 0.6,
                switched_off: false,
            },
        );

        fade_lamps(&mut world, Vec3::ZERO);
        assert!(world.point_lights.get(far).is_none());
        assert_eq!(
            world.point_lights.len() + world.spot_lights.len(),
            ACTIVE_LIGHT_BUDGET
        );
    }
}
