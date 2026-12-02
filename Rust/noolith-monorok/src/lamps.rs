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

#[derive(Clone, Copy)]
struct LampEval {
    ent: Entity,
    active: bool,
    is_spot: bool,
    shadows: bool,
    outer_cone_rad: f32,
    intensity_lumens: f32,
    range_m: f32,
    color: Vec3,
}

/// Reusable scratch buffers for [`fade_lamps_cached`] so per-frame lamp culling
/// never clones [`Lamp`] structs or allocates temporary `Vec`s / `HashSet`s.
#[derive(Default)]
pub struct LampFadeCache {
    lamp_set: HashSet<Entity>,
    evals: Vec<LampEval>,
    candidates: Vec<(f32, usize)>,
    chosen: Vec<bool>,
}

impl LampFadeCache {
    pub fn invalidate(&mut self) {
        self.lamp_set.clear();
        self.evals.clear();
        self.candidates.clear();
        self.chosen.clear();
    }
}

/// Fades point and spot lamps by camera distance (`Lamp::fade_at`) and mounts
/// `PointLight` / `SpotLight` components ONLY on the nearest active lamps within
/// [`ACTIVE_LIGHT_BUDGET`] so `VulkanAaaaPipeline` evaluates every room lamp
/// deterministically on every pixel without RIS noise.
pub fn fade_lamps(world: &mut World, eye: Vec3) {
    let mut scratch = LampFadeCache::default();
    fade_lamps_cached(world, eye, &mut scratch);
}

/// Zero-allocation, zero-clone variant of [`fade_lamps`] reusing `cache`.
pub fn fade_lamps_cached(world: &mut World, eye: Vec3, cache: &mut LampFadeCache) {
    cache.lamp_set.clear();
    cache.evals.clear();
    cache.candidates.clear();

    let non_lamp_lights = {
        let Some(col) = world.custom_column::<LevelLamp>() else {
            return;
        };
        for (ent, ll) in col.iter() {
            cache.lamp_set.insert(ent);
            let idx = cache.evals.len();
            if ll.switched_off || !ll.lamp.visible {
                cache.evals.push(LampEval {
                    ent,
                    active: false,
                    is_spot: ll.is_spot,
                    shadows: false,
                    outer_cone_rad: ll.outer_cone_rad,
                    intensity_lumens: 0.0,
                    range_m: 0.5,
                    color: Vec3::ZERO,
                });
                continue;
            }
            let pos = world.transforms.get(ent).map_or(Vec3::ZERO, |t| t.position);
            let dist_sq = (pos - eye).length_sq();
            let raw_range_m = (ll.lamp.range / 100.0).max(0.1);
            let max_reach_m = raw_range_m + 24.0;
            if dist_sq > max_reach_m * max_reach_m {
                cache.evals.push(LampEval {
                    ent,
                    active: false,
                    is_spot: ll.is_spot,
                    shadows: false,
                    outer_cone_rad: ll.outer_cone_rad,
                    intensity_lumens: 0.0,
                    range_m: 0.5,
                    color: Vec3::ZERO,
                });
                continue;
            }
            let dist_m = dist_sq.sqrt();
            let fade = ll.lamp.fade_at(dist_m * 100.0);
            if fade <= 1e-4 {
                cache.evals.push(LampEval {
                    ent,
                    active: false,
                    is_spot: ll.is_spot,
                    shadows: false,
                    outer_cone_rad: ll.outer_cone_rad,
                    intensity_lumens: 0.0,
                    range_m: 0.5,
                    color: Vec3::ZERO,
                });
                continue;
            }
            let outside = (dist_m - raw_range_m).max(0.0);
            // Rank by effective irradiance at `eye` (with a 4x priority boost when
            // `eye` lies inside `raw_range_m`) so room lamps right next to the player
            // always beat distant high-wattage outdoor tower floodlights.
            let in_range_boost = if outside <= 0.0 { 4.0 } else { 1.0 };
            let intensity_lumens = lumens(&ll.lamp) * fade;
            let neg_irradiance = -(intensity_lumens * in_range_boost / (dist_sq + 0.35));
            // Match X-Ray's `1 - d^2 / R^2` outer-room reach against Monorok's steeper
            // `(1 - (d / R_eff)^4)^2 / (d^2 + 0.25)` Karis window (`1.08x` cutoff radius).
            let range_m = (ll.lamp.range / 100.0 * 1.08).clamp(0.5, 18.0);
            let color = Vec3::new(ll.lamp.colour[0], ll.lamp.colour[1], ll.lamp.colour[2]);
            cache.evals.push(LampEval {
                ent,
                active: true,
                is_spot: ll.is_spot,
                shadows: ll.lamp.shadows,
                outer_cone_rad: ll.outer_cone_rad,
                intensity_lumens,
                range_m,
                color,
            });
            cache.candidates.push((neg_irradiance, idx));
        }

        world
            .point_lights
            .iter()
            .filter(|(e, _)| !cache.lamp_set.contains(e))
            .count()
            + world
                .spot_lights
                .iter()
                .filter(|(e, _)| !cache.lamp_set.contains(e))
                .count()
    };

    let budget = ACTIVE_LIGHT_BUDGET.saturating_sub(non_lamp_lights);
    cache.candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    cache.chosen.clear();
    cache.chosen.resize(cache.evals.len(), false);
    for &(_, idx) in cache.candidates.iter().take(budget) {
        cache.chosen[idx] = true;
    }

    let tick = world.tick;
    for (idx, eval) in cache.evals.iter().enumerate() {
        if !cache.chosen[idx] || !eval.active {
            if world.point_lights.get(eval.ent).is_some() {
                world.point_lights.remove(eval.ent);
            }
            if world.spot_lights.get(eval.ent).is_some() {
                world.spot_lights.remove(eval.ent);
            }
            continue;
        }

        if eval.is_spot {
            if world.point_lights.get(eval.ent).is_some() {
                world.point_lights.remove(eval.ent);
            }
            let outer = eval.outer_cone_rad.clamp(0.1, 1.45);
            let inner = outer * 0.72;
            let unchanged = world.spot_lights.get(eval.ent).is_some_and(|cur| {
                (cur.intensity_lumens - eval.intensity_lumens).abs() <= 1e-3
                    && (cur.range_m - eval.range_m).abs() <= 1e-3
                    && (cur.outer_cone_rad - outer).abs() <= 1e-4
                    && cur.cast_shadows == eval.shadows
                    && (cur.color - eval.color).length_sq() <= 1e-6
            });
            if !unchanged {
                world.spot_lights.insert_tracked(
                    eval.ent,
                    SpotLight {
                        color: eval.color,
                        intensity_lumens: eval.intensity_lumens,
                        range_m: eval.range_m,
                        inner_cone_rad: inner,
                        outer_cone_rad: outer,
                        // `>= 0.25` enables Monorok's cage-clearing opaque wall-shadow ray (`lDist - 0.52`),
                        // preventing 50 cm lantern cages from self-occluding while stopping lamps from
                        // bleeding through walls, floors, and ceilings into adjacent rooms!
                        source_radius_m: 0.52,
                        cast_shadows: eval.shadows,
                    },
                    tick,
                );
            }
        } else {
            if world.spot_lights.get(eval.ent).is_some() {
                world.spot_lights.remove(eval.ent);
            }
            let unchanged = world.point_lights.get(eval.ent).is_some_and(|cur| {
                (cur.intensity_lumens - eval.intensity_lumens).abs() <= 1e-3
                    && (cur.range_m - eval.range_m).abs() <= 1e-3
                    && cur.cast_shadows == eval.shadows
                    && (cur.color - eval.color).length_sq() <= 1e-6
            });
            if !unchanged {
                world.point_lights.insert_tracked(
                    eval.ent,
                    PointLight {
                        color: eval.color,
                        intensity_lumens: eval.intensity_lumens,
                        range_m: eval.range_m,
                        source_radius_m: 0.52,
                        cast_shadows: eval.shadows,
                    },
                    tick,
                );
            }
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
