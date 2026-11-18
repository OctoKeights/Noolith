//! Noolith's Rust front end, as it starts: a converted level drawn by Bevy and
//! lit by Solari's path tracing, to fly round with a free camera. In time it
//! takes Unreal's place, the game core driving it as it drives Unreal now (see
//! docs/BEVY_FRONT_END.md).
//!
//! `noolith-bevy <converted game folder> <level> [--raster]`, such as
//! `noolith-bevy ConvertedData/cop_original zaton`. `--raster` draws with
//! Bevy's ordinary lighting, for a GPU without ray tracing.

#![forbid(unsafe_code)]

mod scene;
mod space;
mod textures;

use std::path::PathBuf;

use bevy::camera::{CameraMainTextureUsages, Exposure};
use bevy::camera_controller::free_camera::{FreeCamera, FreeCameraPlugin};
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::{Atmosphere, AtmosphereEnvironmentMapLight};
use bevy::pbr::AtmosphereSettings;
use bevy::prelude::*;
use bevy::render::render_resource::TextureUsages;
use bevy::solari::prelude::{RaytracingMesh3d, SolariLighting, SolariPlugins};

#[cfg(feature = "dlss")]
use bevy::anti_alias::dlss::{
    Dlss, DlssProjectId, DlssRayReconstructionFeature, DlssRayReconstructionSupported,
};

use scene::LevelScene;

const USAGE: &str = "usage: noolith-bevy <converted game folder> <level> [--raster]
  such as: noolith-bevy ConvertedData/cop_original zaton
  --raster  draw with Bevy's ordinary lighting, for a GPU without ray tracing";

/// What the command line asks for.
#[derive(Debug, PartialEq)]
struct Options {
    root: PathBuf,
    level: String,
    raster: bool,
}

/// The command line's options, or what is wrong with them. `Ok(None)` when it
/// asks for help.
fn options(args: impl IntoIterator<Item = String>) -> Result<Option<Options>, String> {
    let mut places = Vec::new();
    let mut raster = false;
    for arg in args {
        match arg.as_str() {
            "--raster" => raster = true,
            "--help" | "-h" => return Ok(None),
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            _ => places.push(arg),
        }
    }
    let mut places = places.into_iter();
    match (places.next(), places.next(), places.next()) {
        (Some(root), Some(level), None) => Ok(Some(Options {
            root: PathBuf::from(root),
            level,
            raster,
        })),
        (_, _, Some(extra)) => Err(format!("unexpected {extra}")),
        _ => Err("a converted game folder and a level, please".to_owned()),
    }
}

/// The level, until it is spawned.
#[derive(Resource)]
struct Level(Option<LevelScene>);

/// Where the view starts and the sun shines from, with how it's drawn.
#[derive(Resource, Clone, Copy)]
struct View {
    sun: Vec3,
    min: Vec3,
    max: Vec3,
    raster: bool,
}

// Identifies Noolith to NVIDIA's driver, as DLSS asks of every program.
#[cfg(feature = "dlss")]
const DLSS_PROJECT_ID: bevy::asset::uuid::Uuid =
    bevy::asset::uuid::Uuid::from_u128(0x57af_c95b_c1ae_4183_a6a0_627f_8c03_0b62);

fn main() -> AppExit {
    let options = match options(std::env::args().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => {
            println!("{USAGE}");
            return AppExit::Success;
        }
        Err(message) => {
            eprintln!("{message}\n{USAGE}");
            return AppExit::error();
        }
    };
    let scene = match scene::load(&options.root, &options.level) {
        Ok(scene) => scene,
        Err(error) => {
            eprintln!("{error}");
            return AppExit::error();
        }
    };
    for problem in &scene.problems {
        eprintln!("warning: {problem}");
    }
    println!(
        "{}: {} pieces of {} meshes, {} textures",
        scene.name,
        scene.pieces.len(),
        scene.meshes.len(),
        scene.images.len()
    );
    let view = View {
        sun: scene.sun,
        min: scene.min,
        max: scene.max,
        raster: options.raster,
    };

    let mut app = App::new();
    // DLSS has to know the program before the renderer starts.
    #[cfg(feature = "dlss")]
    app.insert_resource(DlssProjectId(DLSS_PROJECT_ID));
    app.add_plugins((
        DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: format!("Noolith: {}", scene.name),
                ..default()
            }),
            ..default()
        }),
        FreeCameraPlugin,
    ));
    if !options.raster {
        app.add_plugins(SolariPlugins);
    }
    app.insert_resource(Level(Some(scene)))
        .insert_resource(view)
        .add_systems(Startup, (spawn_level, spawn_view))
        .run()
}

/// Gives the level's meshes, images and materials to Bevy, and spawns every
/// piece. Under Solari, the pieces it can trace rays against are added to its
/// scene too.
fn spawn_level(
    mut commands: Commands,
    mut level: ResMut<Level>,
    view: Res<View>,
    mut mesh_assets: ResMut<Assets<Mesh>>,
    mut image_assets: ResMut<Assets<Image>>,
    mut material_assets: ResMut<Assets<StandardMaterial>>,
) {
    let Some(scene) = level.0.take() else {
        return;
    };
    let images: Vec<Handle<Image>> = scene
        .images
        .into_iter()
        .map(|image| image_assets.add(image))
        .collect();
    let looks: Vec<(Handle<StandardMaterial>, bool)> = scene
        .looks
        .iter()
        .map(|look| (material_assets.add(look.material(&images)), look.traced()))
        .collect();
    let meshes: Vec<Handle<Mesh>> = scene
        .meshes
        .into_iter()
        .map(|mesh| mesh_assets.add(mesh))
        .collect();
    for piece in scene.pieces {
        let (material, traced) = &looks[piece.look];
        let mesh = &meshes[piece.mesh];
        let mut entity = commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            piece.transform,
        ));
        if *traced && !view.raster {
            entity.insert(RaytracingMesh3d(mesh.clone()));
        }
    }
}

/// The sun, the sky, and a free camera above the middle of the level, looking
/// down into it.
fn spawn_view(
    mut commands: Commands,
    view: Res<View>,
    mut media: ResMut<Assets<ScatteringMedium>>,
    #[cfg(feature = "dlss")] dlss: Option<Res<DlssRayReconstructionSupported>>,
) {
    commands.spawn((
        DirectionalLight {
            // The sun above the air: the atmosphere takes off what it scatters.
            illuminance: light_consts::lux::RAW_SUNLIGHT,
            // Solari traces the sun's shadows itself.
            shadow_maps_enabled: view.raster,
            ..default()
        },
        Transform::default().looking_to(view.sun, Vec3::Y),
    ));
    commands.spawn(Atmosphere::earth(
        media.add(ScatteringMedium::earth(256, 256)),
    ));

    let centre = (view.min + view.max) / 2.0;
    let size = (view.max - view.min).max(Vec3::splat(1.0));
    let eye = Vec3::new(
        centre.x,
        view.max.y + size.y.max(20.0),
        centre.z + size.z * 0.25,
    );
    let mut camera = commands.spawn((
        Camera3d::default(),
        Transform::from_translation(eye).looking_at(centre, Vec3::Y),
        // Far enough to see across a level (X-Ray's are a few km).
        Projection::from(PerspectiveProjection {
            far: 5000.0,
            ..default()
        }),
        FreeCamera {
            walk_speed: 10.0,
            run_speed: 60.0,
            ..default()
        },
        AtmosphereSettings::default(),
        // The sky lights the shadows, under Solari too.
        AtmosphereEnvironmentMapLight::default(),
        // Bright enough for sunlight.
        Exposure { ev100: 13.0 },
    ));
    if !view.raster {
        camera.insert((
            SolariLighting::default(),
            // Solari writes the view as storage, and draws without MSAA.
            CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
            Msaa::Off,
        ));
        // Ray Reconstruction denoises Solari's lighting, where the GPU has it.
        #[cfg(feature = "dlss")]
        if dlss.is_some() {
            camera.insert(Dlss::<DlssRayReconstructionFeature>::default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn the_command_line() {
        assert_eq!(
            options(args("ConvertedData/cop_original zaton --raster")),
            Ok(Some(Options {
                root: PathBuf::from("ConvertedData/cop_original"),
                level: "zaton".to_owned(),
                raster: true,
            }))
        );
        assert_eq!(options(args("--help")), Ok(None));
        assert!(options(args("ConvertedData/cop_original")).is_err());
        assert!(options(args("a b c")).is_err());
        assert!(options(args("a b --fast")).is_err());
    }
}
