//! The level's lamps as Bevy's lights: the port of `ANoolithLamp`
//! (NoolithLamp.cpp), on the `unreal-last` branch, with what it worked out in
//! `noolith_game::lamps`.
//!
//! Under Bevy's own lighting (`--raster`) a lamp is a point light, faded out
//! at the distance X-Ray stops drawing it. Solari has no point lights: there a
//! lamp is a small glowing ball that isn't drawn, only traced, giving off as
//! much light. Bevy's lights fall off with the square of the distance, X-Ray's
//! as 1 - d^2 / range^2; they are made as bright halfway to the lamp's range.

use std::f32::consts::PI;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::solari::prelude::RaytracingMesh3d;
use noolith_game::lamps::Lamp;

use crate::{AppState, space};

/// Bevy's illuminance (lux) of one of Unreal's units: Unreal's sun gave 10
/// lux for a weather sun colour of 1 (`noolith.SunIntensity`), and the sun
/// here is Bevy's raw sunlight, so the lamps keep their brightness next to
/// it.
pub const UNREAL_LUX: f32 = light_consts::lux::RAW_SUNLIGHT / 10.0;

/// The glowing ball a lamp is under Solari: an octahedron this far from its
/// middle to its corners (m).
const BALL: f32 = 0.08;

/// A lamp of the level, as worked out from the game's.
#[derive(Component, Clone, Debug)]
pub struct LevelLamp(pub Lamp);

pub struct LampsPlugin;

impl Plugin for LampsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, fade_lamps.run_if(in_state(AppState::Playing)));
    }
}

/// A Bevy light's lumens for a lamp: as much light halfway to its range as
/// the lamp gives there. Unreal's is intensity x (1 - 1/4) there; Bevy's is
/// lumens / (4 pi d^2), times its own smooth cut-off at the range, (1 -
/// (1/2)^4)^2.
pub fn lumens(lamp: &Lamp) -> f32 {
    let half = lamp.range / 100.0 / 2.0;
    let illuminance = lamp.intensity * UNREAL_LUX * 0.75;
    illuminance * 4.0 * PI * half * half / (1.0f32 - 0.0625).powi(2)
}

/// The lamps, where they are. Switched off or black ones give no light, so
/// aren't spawned.
pub fn spawn_lamps(
    commands: &mut Commands,
    lamps: &[Lamp],
    raster: bool,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let ball = (!raster).then(|| meshes.add(octahedron(BALL)));
    for lamp in lamps.iter().filter(|lamp| lamp.visible) {
        let at = Transform::from_translation(space::position(lamp.position));
        let colour = Color::linear_rgb(lamp.colour[0], lamp.colour[1], lamp.colour[2]);
        match &ball {
            None => {
                commands.spawn((
                    PointLight {
                        color: colour,
                        intensity: lumens(lamp),
                        range: lamp.range / 100.0,
                        radius: 0.0,
                        shadow_maps_enabled: lamp.shadows,
                        ..default()
                    },
                    at,
                    LevelLamp(lamp.clone()),
                    DespawnOnExit(AppState::Playing),
                ));
            }
            Some(ball) => {
                // A Lambertian glow gives off pi x radiance x its area.
                let area = 4.0 * 3f32.sqrt() * BALL * BALL;
                let radiance = lumens(lamp) / (PI * area);
                let glow = materials.add(StandardMaterial {
                    base_color: Color::BLACK,
                    emissive: (colour.to_linear() * radiance).with_alpha(1.0),
                    ..default()
                });
                commands.spawn((
                    RaytracingMesh3d(ball.clone()),
                    MeshMaterial3d(glow),
                    at,
                    LevelLamp(lamp.clone()),
                    DespawnOnExit(AppState::Playing),
                ));
            }
        }
    }
}

/// Fades the point lights out towards the distance X-Ray stops drawing them
/// at, from the camera.
fn fade_lamps(
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    mut lamps: Query<(
        &LevelLamp,
        &GlobalTransform,
        &mut PointLight,
        &mut Visibility,
    )>,
) {
    let Some(camera) = cameras.iter().next() else {
        return;
    };
    let eye = camera.translation();
    for (lamp, at, mut light, mut visibility) in &mut lamps {
        let distance = (at.translation() - eye).length() * 100.0;
        let fade = lamp.0.fade_at(distance);
        let shown = if fade > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(shown);
        let intensity = lumens(&lamp.0) * fade;
        if light.intensity != intensity {
            light.intensity = intensity;
        }
    }
}

/// An octahedron of a radius, with what Solari takes of a mesh: positions,
/// normals, UVs, tangents and 32-bit indices.
fn octahedron(radius: f32) -> Mesh {
    let corners = [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ];
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    // Each face its own three corners, so it is flat; counter-clockwise from
    // outside.
    for x in [0, 1] {
        for y in [2, 3] {
            for z in [4, 5] {
                let mut face = [corners[x], corners[y], corners[z]];
                let normal = (face[0] + face[1] + face[2]).normalize();
                if (face[1] - face[0]).cross(face[2] - face[0]).dot(normal) < 0.0 {
                    face.swap(1, 2);
                }
                for corner in face {
                    indices.push(positions.len() as u32);
                    positions.push((corner * radius).to_array());
                    normals.push(normal.to_array());
                }
            }
        }
    }
    let count = positions.len();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32, 0.0]; count])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_TANGENT,
        vec![[1.0f32, 0.0, 0.0, 1.0]; count],
    )
    .with_inserted_indices(Indices::U32(indices))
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
        // Bevy's, at 5 m: lumens / (4 pi 25) x (1 - (1/2)^4)^2.
        let bevy = lumens(&lamp) / (4.0 * PI * 25.0) * (1.0f32 - 0.0625).powi(2);
        let unreal = 5.0 * UNREAL_LUX * 0.75;
        assert!((bevy / unreal - 1.0).abs() < 1e-4);
    }

    #[test]
    fn the_ball_is_closed_and_faces_out() {
        let mesh = octahedron(1.0);
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("not 32-bit indices");
        };
        assert_eq!(indices.len(), 24);
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|positions| positions.as_float3())
            .unwrap();
        for face in indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(positions[face[i] as usize]));
            assert!((b - a).cross(c - a).dot(a + b + c) > 0.0);
        }
    }
}
