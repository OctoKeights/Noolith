//! The player's torch, switched with L: the game's own beam, range and
//! colour, lagging the view a little as X-Ray's head-mounted torch does, with
//! the small light round the player that goes with it. The torch of
//! `ANoolithCharacter` (NoolithCharacter.cpp, on the `unreal-last` branch),
//! worked out in `noolith_game::torch`.
//!
//! Under Bevy's own lighting the beam is a spot light with shadows and the
//! omni a point light, as bright as the level's lamps of the same colour
//! (`lamps::lumens_of`). Solari has neither: there the beam is a small
//! glowing disc at the back of a hood, whose walls keep its light to the
//! beam's cone, and the omni a small glowing ball just below the beam; none
//! of them is drawn, only traced. The hood's edge is soft: the beam is brightest in the middle and
//! gone at the cone's edge.
//!
//! Unreal shaped the beam with the game's spot texture as a light function;
//! Bevy's lights take none, so the beam is an even cone for now. The switch's
//! click is the game's, through sound.rs.

use std::f32::consts::PI;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::solari::prelude::RaytracingMesh3d;
use noolith_game::torch::{Torch, TorchDef};

use crate::game_menu::GameMenu;
use crate::lamps::{self, flat_mesh};
use crate::level::{LevelPart, Rendering};
use crate::loading::LevelChoice;
use crate::player::Player;
use crate::shell::Shell;
use crate::sound::PlaySound;
use crate::{AppState, space};

/// The glowing disc the beam is under Solari: its radius (m). Big enough
/// that its glow stays within what Solari's half floats hold.
const DISC: f32 = 0.04;
/// The omni's glowing ball under Solari (m): small, and this far below where
/// the omni is, as that is 20 cm along the beam from its disc, where a ball
/// would stand in the light. Here it is outside the beam's cone.
const OMNI_BALL: f32 = 0.015;
const OMNI_BALL_DROP: f32 = 0.2;

/// The torch of the game being played, read the first time it's switched on.
#[derive(Resource, Default)]
pub(crate) struct PlayerTorch(Option<(TorchDef, Torch)>);

impl PlayerTorch {
    pub(crate) fn is_on(&self) -> bool {
        self.0.as_ref().is_some_and(|(_, torch)| torch.on)
    }

    pub(crate) fn set_on(&mut self, game_dir: &std::path::Path, on: bool, yaw: f32, pitch: f32) {
        let (_, torch) = self.0.get_or_insert_with(|| {
            let def = TorchDef::read(game_dir);
            let torch = Torch::new(&def);
            (def, torch)
        });
        if torch.on != on {
            torch.switch(on, yaw, pitch);
        }
    }
}

/// Whether the command line asked for the torch to start switched on
/// (`--torch`), for unattended checks.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct StartTorch(pub bool);

/// The torch's lights: the beam, and the omni.
#[derive(Component)]
struct TorchBeam;

#[derive(Component)]
struct TorchOmni;

/// Cached Solari meshes for the torch's glowing disc and hood, so switching
/// the torch on and off reuses their BLASes.
#[derive(Resource, Default)]
struct TorchMeshes {
    disc: Option<Handle<Mesh>>,
    hood: Option<(u32, Handle<Mesh>)>,
}

pub struct TorchPlugin;

impl Plugin for TorchPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerTorch>()
            .init_resource::<StartTorch>()
            .init_resource::<TorchMeshes>()
            .add_systems(Update, switch_torch.run_if(in_state(AppState::Playing)))
            .add_systems(
                PostUpdate,
                shine_torch
                    .after(crate::player::follow_player)
                    .before(TransformSystems::Propagate)
                    .run_if(in_state(AppState::Playing)),
            )
            // The next level may be another game's.
            .add_systems(
                OnExit(AppState::Playing),
                |mut torch: ResMut<PlayerTorch>| {
                    torch.0 = None;
                },
            );
    }
}

/// L switches the torch, its beam starting where the player looks. The
/// command line's `--torch` switches it on as the player comes into the
/// level.
fn switch_torch(
    keys: Res<ButtonInput<KeyCode>>,
    menu: Res<GameMenu>,
    choice: Res<LevelChoice>,
    start: Res<StartTorch>,
    players: Query<(&Player, &Transform)>,
    mut torch: ResMut<PlayerTorch>,
    mut sounds: MessageWriter<PlaySound>,
) {
    let Ok((player, place)) = players.single() else {
        return;
    };
    let starting = start.0 && torch.0.is_none() && !player.rules.waiting;
    let pressed = !menu.open && keys.just_pressed(KeyCode::KeyL);
    if !starting && !pressed {
        return;
    }
    let (def, torch) = torch.0.get_or_insert_with(|| {
        let def = TorchDef::read(&choice.game_dir);
        let torch = Torch::new(&def);
        (def, torch)
    });
    let on = !torch.on;
    torch.switch(on, player.rules.yaw, player.rules.pitch);
    // Its click, at the player's eyes.
    let click = if on { &def.sound_on } else { &def.sound_off };
    if !click.is_empty() {
        let eyes = place.translation + Vec3::Y * player.rules.eye_above_middle();
        sounds.write(PlaySound::at(click, eyes));
    }
}

/// How bright a light of the game's colour is, and the colour with its
/// brightest channel at 1 (`SetLightColour`): Unreal's intensity for the
/// player's Lamp brightness, as the level's lamps.
fn brightness(colour: [f32; 3], lamp_intensity: f32) -> (Color, f32) {
    let brightest = colour[0].max(colour[1]).max(colour[2]);
    if brightest <= 1e-4 {
        return (Color::BLACK, 0.0);
    }
    let [r, g, b] = colour.map(|channel| channel / brightest);
    (Color::linear_rgb(r, g, b), brightest * lamp_intensity)
}

/// The radiance (nits) of the beam's disc: as bright along the beam as a
/// light of these lumens, whose candela are lumens / 4 pi; a glowing
/// surface's are its radiance times its area.
pub fn disc_radiance(lumens: f32) -> f32 {
    lumens / (4.0 * PI) / (PI * DISC * DISC)
}

/// How deep the hood is for a cone of this whole angle (radians): light from
/// the disc's far edge just clears the hood's rim at the cone's edge.
pub fn hood_depth(spot_angle: f32) -> f32 {
    2.0 * DISC / (spot_angle * 0.5).tan().max(0.05)
}

/// The beam's disc, glowing forwards (-z), at the back of the hood.
fn disc() -> Mesh {
    const SIDES: usize = 12;
    let rim = |i: usize| {
        let angle = std::f32::consts::TAU * (i % SIDES) as f32 / SIDES as f32;
        Vec3::new(angle.cos(), angle.sin(), 0.0) * DISC
    };
    // Counter-clockwise seen from the front, which is -z.
    let faces: Vec<[Vec3; 3]> = (0..SIDES)
        .map(|i| [Vec3::ZERO, rim(i + 1), rim(i)])
        .collect();
    flat_mesh(&faces)
}

/// The hood round the disc: a tube of the disc's width and this depth
/// forwards, closed behind the disc. Its walls face both ways, so that
/// nothing gets through them whichever way a ray meets them.
fn hood(depth: f32) -> Mesh {
    const SIDES: usize = 12;
    let radius = DISC * 1.05;
    let rim = |i: usize, z: f32| {
        let angle = std::f32::consts::TAU * (i % SIDES) as f32 / SIDES as f32;
        Vec3::new(angle.cos() * radius, angle.sin() * radius, z)
    };
    let behind = 0.005;
    let mut faces = Vec::new();
    for i in 0..SIDES {
        let (a, b) = (rim(i, behind), rim(i + 1, behind));
        let (c, d) = (rim(i + 1, -depth), rim(i, -depth));
        let back = Vec3::new(0.0, 0.0, behind);
        for face in [[a, b, c], [a, c, d], [back, a, b]] {
            faces.push(face);
            faces.push([face[0], face[2], face[1]]);
        }
    }
    flat_mesh(&faces)
}

/// One of the torch's lights, to be put where it goes: not the other, nor the
/// camera it's placed by.
type Placed<'w, 's, This, Other> = Query<
    'w,
    's,
    (Entity, &'static mut Transform),
    (With<This>, Without<Other>, Without<Camera3d>),
>;

/// The torch's lights, made when it's switched on (and again when the level
/// is drawn again, with path tracing or without), put beside the player's
/// head every frame, and gone when it's switched off.
#[allow(clippy::too_many_arguments)]
fn shine_torch(
    mut commands: Commands,
    time: Res<Time>,
    shell: Res<Shell>,
    rendering: Res<Rendering>,
    mut torch: ResMut<PlayerTorch>,
    players: Query<&Player>,
    cameras: Query<&Transform, (With<Camera3d>, With<LevelPart>)>,
    mut beams: Placed<TorchBeam, TorchOmni>,
    mut omnis: Placed<TorchOmni, TorchBeam>,
    unit_ball: Option<Res<lamps::UnitBall>>,
    mut torch_meshes: ResMut<TorchMeshes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let on = torch.0.as_ref().is_some_and(|(_, torch)| torch.on);
    let (Some((def, torch)), Ok(player), Some(eyes), true) = (
        torch.0.as_mut(),
        players.single(),
        cameras.iter().next(),
        on,
    ) else {
        for (entity, _) in beams.iter().chain(omnis.iter()) {
            commands.entity(entity).despawn();
        }
        return;
    };
    let beam = torch.update(player.rules.yaw, player.rules.pitch, time.delta_secs());
    let beside = |offset: [f32; 3]| eyes.translation + space::xray_direction(offset);
    let beam_at = Transform::from_translation(beside(beam.from))
        .looking_to(space::xray_direction(beam.direction), Vec3::Y);
    let omni_at = if rendering.raster {
        Transform::from_translation(beside(beam.omni))
    } else {
        Transform::from_translation(beside(beam.omni) - Vec3::Y * OMNI_BALL_DROP)
            .with_scale(Vec3::splat(OMNI_BALL))
    };
    if let Ok((_, mut transform)) = beams.single_mut() {
        *transform = beam_at;
        if let Ok((_, mut transform)) = omnis.single_mut() {
            *transform = omni_at;
        }
        return;
    }

    let lamp_intensity = shell.settings.get("noolith.LampIntensity");
    let (colour, intensity) = brightness(def.colour, lamp_intensity);
    let (omni_colour, omni_intensity) = brightness(def.omni_colour, lamp_intensity);
    let lumens = lamps::lumens_of(intensity, def.range.max(0.01));
    let omni_lumens = lamps::lumens_of(omni_intensity, def.omni_range.max(0.01));
    let spot_angle = def.spot_angle.to_radians();
    let part = || (LevelPart, DespawnOnExit(AppState::Playing));
    if rendering.raster {
        commands.spawn((
            SpotLight {
                color: colour,
                intensity: lumens,
                range: def.range.max(0.01),
                radius: 0.0,
                // X-Ray's spot_angle is the whole cone.
                outer_angle: spot_angle * 0.5,
                inner_angle: spot_angle * 0.5 * 0.95,
                // The game's torch casts shadows.
                shadow_maps_enabled: true,
                ..default()
            },
            beam_at,
            TorchBeam,
            part(),
        ));
        commands.spawn((
            PointLight {
                color: omni_colour,
                intensity: omni_lumens,
                range: def.omni_range.max(0.01),
                radius: 0.0,
                shadow_maps_enabled: false,
                ..default()
            },
            omni_at,
            TorchOmni,
            part(),
        ));
        return;
    }
    // No highlights, as no other material has (`materials.rs`).
    let glowing = |colour: Color, radiance: f32| StandardMaterial {
        base_color: Color::BLACK,
        emissive: (colour.to_linear() * radiance).with_alpha(1.0),
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    };
    let black = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    });
    let disc_mesh = torch_meshes
        .disc
        .get_or_insert_with(|| meshes.add(disc()))
        .clone();
    let depth = hood_depth(spot_angle);
    let depth_bits = depth.to_bits();
    let hood_mesh = match &torch_meshes.hood {
        Some((bits, handle)) if *bits == depth_bits => handle.clone(),
        _ => {
            let handle = meshes.add(hood(depth));
            torch_meshes.hood = Some((depth_bits, handle.clone()));
            handle
        }
    };
    let omni_mesh = unit_ball
        .as_ref()
        .map_or_else(|| meshes.add(lamps::octahedron(1.0)), |ball| ball.0.clone());
    commands
        .spawn((
            RaytracingMesh3d(disc_mesh),
            MeshMaterial3d(materials.add(glowing(colour, disc_radiance(lumens)))),
            beam_at,
            TorchBeam,
            part(),
        ))
        .with_child((
            RaytracingMesh3d(hood_mesh),
            MeshMaterial3d(black),
            NotShadowCaster,
            Transform::IDENTITY,
        ));
    let ball_area = 4.0 * 3f32.sqrt() * OMNI_BALL * OMNI_BALL;
    commands.spawn((
        RaytracingMesh3d(omni_mesh),
        MeshMaterial3d(materials.add(glowing(omni_colour, omni_lumens / (PI * ball_area)))),
        omni_at,
        TorchOmni,
        part(),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::Indices;

    #[test]
    fn colours_are_split_into_hue_and_brightness() {
        let (colour, intensity) = brightness([0.6, 0.3, 0.3], 5.0);
        assert_eq!(colour, Color::linear_rgb(1.0, 0.5, 0.5));
        assert_eq!(intensity, 3.0);
        assert_eq!(brightness([0.0; 3], 5.0), (Color::BLACK, 0.0));
    }

    #[test]
    fn the_disc_is_as_bright_as_the_spot_light_and_fits_half_floats() {
        // Call of Pripyat's torch at the default Lamp brightness.
        let def = TorchDef::default();
        let lumens = lamps::lumens_of(0.6 * 5.0, def.range);
        let radiance = disc_radiance(lumens);
        // Along the beam: radiance x area candela, the spot light's lumens / 4 pi.
        let candela = radiance * PI * DISC * DISC;
        assert!((candela / (lumens / (4.0 * PI)) - 1.0).abs() < 1e-5);
        assert!(radiance < 65504.0 / 2.0, "{radiance}");
        // The brightest the settings allow, a white torch at 20, still fits.
        assert!(disc_radiance(lamps::lumens_of(20.0, 15.0)) < 65504.0 * 4.0);
    }

    #[test]
    fn the_hood_keeps_the_light_to_the_cone() {
        // At the cone's edge, a ray from the disc's far edge meets the rim.
        let angle = 75f32.to_radians();
        let depth = hood_depth(angle);
        assert!(((2.0 * DISC / depth).atan() - angle / 2.0).abs() < 1e-5);
        // The disc faces forwards, the hood both ways.
        let facing = |mesh: &Mesh| {
            let positions = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .and_then(|positions| positions.as_float3())
                .unwrap()
                .to_vec();
            let Some(Indices::U32(indices)) = mesh.indices() else {
                panic!("not 32-bit indices");
            };
            indices
                .chunks(3)
                .map(|face| {
                    let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(positions[face[i] as usize]));
                    (b - a).cross(c - a).normalize()
                })
                .collect::<Vec<Vec3>>()
        };
        assert!(facing(&disc()).iter().all(|normal| normal.z < -0.999));
        let hood = facing(&hood(depth));
        assert_eq!(hood.len(), 12 * 6);
        assert!((hood.iter().copied().sum::<Vec3>()).length() < 1e-3);
    }
}
