//! The level's lamps as Monorok's punctual ray-traced lights (`PointLight` /
//! `SpotLight`): port of `ANoolithLamp` (`NoolithLamp.cpp` on `unreal-last`)
//! and `lamps.rs` (on `bevy-last`), with the light curves in
//! `noolith_game::lamps`.
//!
//! Unlike Bevy Solari (which could not trace punctual `PointLight`/`SpotLight`
//! entities and required hidden glowing octahedra), Monorok's `VulkanAaaaPipeline`
//! natively samples `world.point_lights` and `world.spot_lights` in hardware
//! ReSTIR DI and volumetrics!

use std::f32::consts::PI;

use monorok::core::Vec3;
use monorok::ecs::{Entity, PointLight, Transform, World};
use noolith_game::lamps::Lamp;

use crate::space;

/// Maximum number of lamps casting shadows simultaneously (the nearest to the
/// camera).
pub const SHADOWED_LAMPS: usize = 8;

/// Custom ECS component attached to spawned static and hanging level lamps.
#[derive(Clone, Debug)]
pub struct LevelLamp {
    pub lamp: Lamp,
    pub switched_off: bool,
}

/// Computes physical lumens matching X-Ray's attenuation `1 - d^2 / range^2`
/// halfway to `lamp.range`.
#[must_use]
pub fn lumens(lamp: &Lamp) -> f32 {
    lumens_of(lamp.intensity, lamp.range / 100.0)
}

/// Computes physical lumens for an X-Ray light of `intensity` (lux-scaled) and
/// `range` (metres).
#[must_use]
pub fn lumens_of(intensity: f32, range: f32) -> f32 {
    let half = range / 2.0;
    let illuminance = intensity * 0.75;
    illuminance * 4.0 * PI * half * half / (1.0f32 - 0.0625).powi(2)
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
        world.point_lights.insert_tracked(
            ent,
            PointLight {
                color: Vec3::new(lamp.colour[0], lamp.colour[1], lamp.colour[2]),
                intensity_lumens: lumens(lamp),
                range_m: (lamp.range / 100.0).max(0.1),
                source_radius_m: 0.05,
                cast_shadows: false,
            },
            world.tick,
        );
        world.insert_custom(
            ent,
            LevelLamp {
                lamp: lamp.clone(),
                switched_off: false,
            },
        );
        spawned.push(ent);
    }
    spawned
}

/// Fades point and spot lamps by camera distance (`Lamp::fade_at`) and enables
/// shadows on the [`SHADOWED_LAMPS`] nearest shadow-configured lamps.
pub fn fade_lamps(world: &mut World, eye: Vec3) {
    let Some(col) = world.custom_column::<LevelLamp>() else {
        return;
    };
    let entries: Vec<(Entity, Lamp, bool)> = col
        .iter()
        .map(|(ent, ll)| (ent, ll.lamp.clone(), ll.switched_off))
        .collect();

    let mut nearest: Vec<(f32, Entity)> = Vec::new();
    let tick = world.tick;
    for (ent, lamp, switched_off) in &entries {
        let has_light = world.point_lights.contains(*ent) || world.spot_lights.contains(*ent);
        if !has_light {
            continue;
        }
        let pos = world
            .transforms
            .get(*ent)
            .map_or(Vec3::ZERO, |t| t.position);
        let distance_cm = (pos - eye).length() * 100.0;
        let fade = if *switched_off {
            0.0
        } else {
            lamp.fade_at(distance_cm)
        };
        let intensity = lumens(lamp) * fade;
        if let Some(pl) = world.point_lights.get_mut_tracked(*ent, tick) {
            pl.intensity_lumens = intensity;
        }
        if let Some(sl) = world.spot_lights.get_mut_tracked(*ent, tick) {
            sl.intensity_lumens = intensity;
        }
        if lamp.shadows && fade > 0.0 {
            let score = (distance_cm - lamp.range).max(0.0) + distance_cm * 1e-3;
            nearest.push((score, *ent));
        }
    }

    nearest.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (ent, _, _) in &entries {
        let cast = nearest
            .iter()
            .take(SHADOWED_LAMPS)
            .any(|&(_, chosen)| chosen == *ent);
        if let Some(pl) = world.point_lights.get_mut_tracked(*ent, tick) {
            pl.cast_shadows = cast;
        }
        if let Some(sl) = world.spot_lights.get_mut_tracked(*ent, tick) {
            sl.cast_shadows = cast;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use monorok::ecs::SpotLight;
    use noolith_data::level::LevelLight;
    use noolith_game::lamps::LampSettings;

    #[test]
    fn as_bright_halfway_as_x_ray() {
        let light = LevelLight {
            range: 1000.0,
            ..LevelLight::default()
        };
        let lamp = Lamp::new(0, &light, LampSettings::default(), 1.0, true);
        let mono = lumens(&lamp) / (4.0 * PI * 25.0) * (1.0f32 - 0.0625).powi(2);
        let unreal = 5.0 * 0.75;
        assert!((mono / unreal - 1.0).abs() < 1e-4);
    }

    #[test]
    fn fade_lamps_fades_far_lights_and_caps_shadows_across_points_and_spots() {
        let mut world = World::new();
        let make = || {
            let light = LevelLight {
                color: [1.0; 3],
                range: 1000.0,
                ..LevelLight::default()
            };
            Lamp::new(0, &light, LampSettings::default(), 1.0, true)
        };
        let mut spawned = Vec::new();
        for i in 0..(SHADOWED_LAMPS + 3) {
            let ent = world.spawn();
            world
                .transforms
                .insert(ent, Transform::from_xyz((i as f32 + 1.0) * 5.0, 0.0, 0.0));
            if i % 2 == 0 {
                world.point_lights.insert(ent, PointLight::default());
            } else {
                world.spot_lights.insert(ent, SpotLight::default());
            }
            world.insert_custom(
                ent,
                LevelLamp {
                    lamp: make(),
                    switched_off: false,
                },
            );
            spawned.push(ent);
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
                switched_off: false,
            },
        );

        fade_lamps(&mut world, Vec3::ZERO);
        assert_eq!(world.point_lights.get(far).unwrap().intensity_lumens, 0.0);

        let shadowed = spawned
            .iter()
            .filter(|&&e| {
                world.point_lights.get(e).is_some_and(|p| p.cast_shadows)
                    || world.spot_lights.get(e).is_some_and(|s| s.cast_shadows)
            })
            .count();
        assert_eq!(shadowed, SHADOWED_LAMPS);
    }
}
