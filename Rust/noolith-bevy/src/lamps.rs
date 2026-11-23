//! The level's lamps as Bevy's lights: the port of `ANoolithLamp`
//! (NoolithLamp.cpp), on the `unreal-last` branch, with what it worked out in
//! `noolith_game::lamps`.
//!
//! Under Bevy's own lighting (`--raster`) a lamp is a point or spot light,
//! faded out at the distance X-Ray stops drawing it. Solari has neither: there
//! a lamp is a small glowing ball that isn't drawn, only traced, giving off as
//! much light, and faded out at the same distance: beyond it the ball is
//! taken out of what Solari traces, so that its light samples go to the sun
//! and the lamps near enough to show, not to every lamp of the level.
//! Bevy's lights fall off with the square of the distance, X-Ray's
//! as 1 - d^2 / range^2; they are made as bright halfway to the lamp's range.
//! The lamps' intensity is in the sun's units, lux (see `level::SUN_LUX`).

use std::f32::consts::PI;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::solari::prelude::RaytracingMesh3d;
use noolith_game::lamps::Lamp;

use crate::level::LevelPart;
use crate::{AppState, space};

/// The glowing ball a lamp is under Solari: an octahedron whose corners are
/// this share of the lamp's range from its middle, within these sizes (m).
/// A bigger lamp has a bigger ball, so that its glow stays within what
/// Solari's half floats hold.
const BALL: f32 = 0.02;
const BALL_SIZES: (f32, f32) = (0.05, 0.5);

/// How finely a ball's glow fades with the distance: each step is a change
/// to its material, which Solari takes up again.
const GLOW_STEPS: u32 = 16;

/// One octahedron of radius 1 m shared by every glowing ball Solari traces,
/// scaled to each light's size so its BLAS is built once.
#[derive(Resource, Clone, Debug)]
pub struct UnitBall(pub Handle<Mesh>);

/// A lamp of the level, as worked out from the game's.
#[derive(Component, Clone, Debug)]
pub struct LevelLamp(pub Lamp);

/// Marks a hanging or scripted lamp light turned off by `hanging_lamp:turn_off()`.
#[derive(Component, Clone, Copy, Debug)]
pub struct LampSwitchedOff;

/// A lamp's glowing ball under Solari: what it's traced with, its glow at
/// full strength, and how much of it shows now, in `GLOW_STEPS`ths.
#[derive(Component, Clone, Debug)]
pub struct LampGlow {
    ball: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    emissive: LinearRgba,
    step: u32,
}

pub struct LampsPlugin;

impl Plugin for LampsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, init_unit_ball).add_systems(
            Update,
            (fade_lamps, fade_glows).run_if(in_state(AppState::Playing)),
        );
    }
}

fn init_unit_ball(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    commands.insert_resource(UnitBall(meshes.add(octahedron(1.0))));
}

/// A Bevy light's lumens for a lamp: as much light halfway to its range as
/// the lamp gives there. Unreal's is intensity x (1 - 1/4) there; Bevy's is
/// lumens / (4 pi d^2), times its own smooth cut-off at the range, (1 -
/// (1/2)^4)^2.
pub fn lumens(lamp: &Lamp) -> f32 {
    lumens_of(lamp.intensity, lamp.range / 100.0)
}

/// The same for any light of X-Ray's: its intensity in Unreal's units, and
/// its range in metres.
pub fn lumens_of(intensity: f32, range: f32) -> f32 {
    let half = range / 2.0;
    let illuminance = intensity * 0.75;
    illuminance * 4.0 * PI * half * half / (1.0f32 - 0.0625).powi(2)
}

/// A lamp's glowing ball under Solari: its size (m) and the radiance of its
/// surface (nits). A Lambertian glow gives off pi x radiance x its area.
pub fn glow(lamp: &Lamp) -> (f32, f32) {
    let size = (lamp.range / 100.0 * BALL).clamp(BALL_SIZES.0, BALL_SIZES.1);
    let area = 4.0 * 3f32.sqrt() * size * size;
    (size, lumens(lamp) / (PI * area))
}

/// The components of a lamp's glowing ball under Solari (`fade_glows` adds it
/// to what Solari traces when the camera is within its distance).
pub fn glow_bundle(
    ball: Handle<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    lamp: Lamp,
    at: Transform,
) -> (
    LampGlow,
    MeshMaterial3d<StandardMaterial>,
    Transform,
    LevelLamp,
) {
    let colour = Color::linear_rgb(lamp.colour[0], lamp.colour[1], lamp.colour[2]);
    let (size, radiance) = glow(&lamp);
    let emissive = (colour.to_linear() * radiance).with_alpha(1.0);
    let material = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive,
        // No highlights, as no other material has.
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    });
    (
        LampGlow {
            ball,
            material: material.clone(),
            emissive,
            step: GLOW_STEPS,
        },
        MeshMaterial3d(material),
        at.with_scale(Vec3::splat(size)),
        LevelLamp(lamp),
    )
}

/// The lamps, where they are. Switched off or black ones give no light, so
/// aren't spawned.
pub fn spawn_lamps(
    commands: &mut Commands,
    lamps: &[Lamp],
    raster: bool,
    ball: Option<&Handle<Mesh>>,
    materials: &mut Assets<StandardMaterial>,
) {
    for lamp in lamps.iter().filter(|lamp| lamp.visible) {
        let at = Transform::from_translation(space::position(lamp.position));
        let colour = Color::linear_rgb(lamp.colour[0], lamp.colour[1], lamp.colour[2]);
        match (raster, ball) {
            (false, Some(ball)) => {
                commands.spawn((
                    glow_bundle(ball.clone(), materials, lamp.clone(), at),
                    LevelPart,
                    DespawnOnExit(AppState::Playing),
                ));
            }
            _ => {
                commands.spawn((
                    PointLight {
                        color: colour,
                        intensity: lumens(lamp),
                        range: lamp.range / 100.0,
                        radius: 0.0,
                        // fade_lamps gives the nearest few their shadows.
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    at,
                    LevelLamp(lamp.clone()),
                    LevelPart,
                    DespawnOnExit(AppState::Playing),
                ));
            }
        }
    }
}

/// How many lamps cast shadows at once, the nearest the camera. Bevy draws
/// each shadowed lamp's shadows in six directions every frame, so with a
/// level's hundreds the game crawled; Unreal kept its lamps' shadows from
/// frame to frame. A lamp further away lights without them.
pub const SHADOWED_LAMPS: usize = 8;

/// A raster lamp's light: a point light, or a hanging lamp's spot light.
type RasterLampQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static LevelLamp,
        &'static GlobalTransform,
        Option<&'static mut PointLight>,
        Option<&'static mut SpotLight>,
        &'static mut Visibility,
        Has<LampSwitchedOff>,
    ),
>;

/// Fades the point and spot lights out towards the distance X-Ray stops
/// drawing them at, from the camera, and gives the nearest few their shadows.
fn fade_lamps(
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    mut lamps: RasterLampQuery,
    mut nearest: Local<Vec<(f32, Entity)>>,
) {
    let Some(camera) = cameras.iter().next() else {
        return;
    };
    let eye = camera.translation();
    nearest.clear();
    for (entity, lamp, at, point, spot, mut visibility, switched_off) in &mut lamps {
        if point.is_none() && spot.is_none() {
            continue;
        }
        let distance = (at.translation() - eye).length() * 100.0;
        let fade = if switched_off {
            0.0
        } else {
            lamp.0.fade_at(distance)
        };
        let shown = if fade > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(shown);
        let intensity = lumens(&lamp.0) * fade;
        if let Some(mut light) = point
            && light.intensity != intensity
        {
            light.intensity = intensity;
        }
        if let Some(mut light) = spot
            && light.intensity != intensity
        {
            light.intensity = intensity;
        }
        if lamp.0.shadows && fade > 0.0 {
            // How far the camera is outside the lamp's light, so that the
            // lamps it stands in come first.
            nearest.push(((distance - lamp.0.range).max(0.0) + distance * 1e-3, entity));
        }
    }
    nearest.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (entity, _, _, point, spot, _, _) in &mut lamps {
        let shadows = nearest
            .iter()
            .take(SHADOWED_LAMPS)
            .any(|&(_, chosen)| chosen == entity);
        if let Some(mut light) = point
            && light.shadow_maps_enabled != shadows
        {
            light.shadow_maps_enabled = shadows;
        }
        if let Some(mut light) = spot
            && light.shadow_maps_enabled != shadows
        {
            light.shadow_maps_enabled = shadows;
        }
    }
}

/// How much of a lamp's glow shows at a share of its light (`Lamp::fade_at`),
/// in `GLOW_STEPS`ths: none only where the lamp isn't drawn.
fn glow_step(fade: f32) -> u32 {
    (fade.clamp(0.0, 1.0) * GLOW_STEPS as f32).ceil() as u32
}

/// Fades the glowing balls out towards the distance X-Ray stops drawing
/// their lamps at, from the camera, as `fade_lamps` does the point lights,
/// and takes those beyond it out of what Solari traces.
#[allow(clippy::type_complexity)]
fn fade_glows(
    mut commands: Commands,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    mut glows: Query<(
        Entity,
        &LevelLamp,
        &GlobalTransform,
        &mut LampGlow,
        Has<RaytracingMesh3d>,
        Has<LampSwitchedOff>,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(camera) = cameras.iter().next() else {
        return;
    };
    let eye = camera.translation();
    for (entity, lamp, at, mut glow, traced, switched_off) in &mut glows {
        let distance = (at.translation() - eye).length() * 100.0;
        let step = if switched_off {
            0
        } else {
            glow_step(lamp.0.fade_at(distance))
        };
        if step == 0 {
            if traced {
                commands.entity(entity).remove::<RaytracingMesh3d>();
            }
            continue;
        }
        if step != glow.step {
            if let Some(mut material) = materials.get_mut(&glow.material) {
                let share = step as f32 / GLOW_STEPS as f32;
                material.emissive = (glow.emissive * share).with_alpha(1.0);
            }
            glow.step = step;
        }
        if !traced {
            commands
                .entity(entity)
                .insert(RaytracingMesh3d(glow.ball.clone()));
        }
    }
}

/// An octahedron of a radius.
pub fn octahedron(radius: f32) -> Mesh {
    let corners = [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ];
    // Counter-clockwise from outside.
    let mut faces = Vec::new();
    for x in [0, 1] {
        for y in [2, 3] {
            for z in [4, 5] {
                let mut face = [corners[x], corners[y], corners[z]];
                let normal = (face[0] + face[1] + face[2]).normalize();
                if (face[1] - face[0]).cross(face[2] - face[0]).dot(normal) < 0.0 {
                    face.swap(1, 2);
                }
                faces.push(face.map(|corner| corner * radius));
            }
        }
    }
    flat_mesh(&faces)
}

/// A mesh of flat triangles, each counter-clockwise from its front and with
/// its own three corners, with what Solari takes of a mesh: positions,
/// normals, UVs, tangents and 32-bit indices.
pub fn flat_mesh(faces: &[[Vec3; 3]]) -> Mesh {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();
    for face in faces {
        let normal = (face[1] - face[0])
            .cross(face[2] - face[0])
            .normalize_or_zero();
        // UVs that cover a triangle too: Solari works out texture detail
        // from them, and a face of no UV area divides by 0.
        for (corner, uv) in face.iter().zip([[0.0f32, 0.0], [1.0, 0.0], [0.0, 1.0]]) {
            indices.push(positions.len() as u32);
            positions.push(corner.to_array());
            normals.push(normal.to_array());
            uvs.push(uv);
        }
    }
    let count = positions.len();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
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
    fn a_glow_fades_in_steps_and_goes_only_at_nothing() {
        assert_eq!(glow_step(1.0), GLOW_STEPS);
        assert_eq!(glow_step(0.5), GLOW_STEPS / 2);
        assert_eq!(glow_step(0.01), 1);
        assert_eq!(glow_step(0.0), 0);
        assert_eq!(glow_step(-1.0), 0);
    }

    #[test]
    fn as_bright_halfway_as_x_ray() {
        let light = LevelLight {
            range: 1000.0,
            ..LevelLight::default()
        };
        let lamp = Lamp::new(0, &light, LampSettings::default(), 1.0, true);
        // Bevy's, at 5 m: lumens / (4 pi 25) x (1 - (1/2)^4)^2.
        let bevy = lumens(&lamp) / (4.0 * PI * 25.0) * (1.0f32 - 0.0625).powi(2);
        let unreal = 5.0 * 0.75;
        assert!((bevy / unreal - 1.0).abs() < 1e-4);
    }

    #[test]
    fn glows_fit_in_half_floats() {
        // The brightest lamps (the game's colour 4, Lamp brightness 5), from
        // 1 to 50 m of range.
        for range in [100.0, 400.0, 1000.0, 3000.0, 5000.0] {
            let light = LevelLight {
                color: [4.0; 3],
                range,
                ..LevelLight::default()
            };
            let lamp = Lamp::new(0, &light, LampSettings::default(), 1.0, true);
            let (_, radiance) = glow(&lamp);
            assert!(radiance < 65504.0 / 2.0, "{range}: {radiance}");
        }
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

    #[test]
    fn fade_lamps_hides_far_lights_and_caps_shadows_across_points_and_spots() {
        let mut app = App::new();
        app.add_systems(Update, fade_lamps);
        app.world_mut()
            .spawn((Camera3d::default(), GlobalTransform::IDENTITY));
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
            let at = GlobalTransform::from_xyz((i as f32 + 1.0) * 5.0, 0.0, 0.0);
            let lamp = LevelLamp(make());
            let entity = if i % 2 == 0 {
                app.world_mut()
                    .spawn((PointLight::default(), Visibility::Inherited, at, lamp))
                    .id()
            } else {
                app.world_mut()
                    .spawn((SpotLight::default(), Visibility::Inherited, at, lamp))
                    .id()
            };
            spawned.push(entity);
        }
        let far = app
            .world_mut()
            .spawn((
                SpotLight {
                    shadow_maps_enabled: true,
                    ..default()
                },
                Visibility::Inherited,
                GlobalTransform::from_xyz(500.0, 0.0, 0.0),
                LevelLamp(make()),
            ))
            .id();
        app.update();
        for (i, entity) in spawned.into_iter().enumerate() {
            let expected = i < SHADOWED_LAMPS;
            let actual = app
                .world()
                .get::<PointLight>(entity)
                .map(|l| l.shadow_maps_enabled)
                .or_else(|| {
                    app.world()
                        .get::<SpotLight>(entity)
                        .map(|l| l.shadow_maps_enabled)
                })
                .unwrap();
            assert_eq!(actual, expected, "lamp {i}");
        }
        assert_eq!(
            app.world().get::<Visibility>(far),
            Some(&Visibility::Hidden)
        );
        assert!(
            !app.world()
                .get::<SpotLight>(far)
                .unwrap()
                .shadow_maps_enabled
        );
    }
}
