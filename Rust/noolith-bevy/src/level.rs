//! A loaded level on screen: its pieces given to Bevy (and to Solari), the
//! sun, the sky and a free camera, and the corner showing which level it is
//! with the way back to the menu. The level's part of what Unreal's
//! NoolithLevelActor.cpp built (the cells, trees, materials, lamps and grass
//! so far), and the level picker of NoolithLevelMenu.cpp, on the
//! `unreal-last` branch.
//!
//! Unreal's picker was a drop-down of every converted level; here the corner
//! has the menu button, and the menu's Play page lists the levels. Everything
//! spawned here goes when the level is left.

use bevy::camera::{CameraMainTextureUsages, Exposure};
use bevy::camera_controller::free_camera::FreeCamera;
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::{Atmosphere, AtmosphereEnvironmentMapLight, NotShadowCaster};
use bevy::pbr::AtmosphereSettings;
use bevy::prelude::*;
use bevy::render::render_resource::TextureUsages;
use bevy::solari::prelude::{RaytracingMesh3d, SolariLighting};
use bevy::ui_widgets::{Activate, observe};

#[cfg(feature = "dlss")]
use bevy::anti_alias::dlss::{Dlss, DlssRayReconstructionFeature, DlssRayReconstructionSupported};

use crate::grass::LevelGrass;
use crate::lamps;
use crate::loading::LevelChoice;
use crate::materials::{self, Drawn, MaterialAssets, Raster};
use crate::scene::LevelScene;
use crate::{AppState, ui};

/// The sun's illuminance: Unreal's noolith.SunIntensity, 10 lux for the
/// weather's sun colour of 1 (NoolithEnvironment.cpp). The game's lights are
/// all in these units: a lamp of colour 1 lights as much as 5 lux.
pub const SUN_LUX: f32 = 10.0;

/// The exposure for that sun: as bright as Bevy's raw sunlight at an EV100
/// of 13, which this sun is 2^13.7 times dimmer than. (Unreal adapted to the
/// light as the eye does, with a bias of -0.5 stops.)
pub const EV100: f32 = -0.67;

/// How the game draws: Solari's path tracing, or Bevy's ordinary lighting
/// (`--raster`).
#[derive(Resource, Clone, Copy)]
pub struct Rendering {
    pub raster: bool,
}

/// The level, until it is spawned.
#[derive(Resource)]
pub struct Level(pub Option<LevelScene>);

/// Where the view starts and the sun shines from, with how it's drawn.
#[derive(Resource, Clone, Copy)]
pub struct LevelView {
    sun: Vec3,
    min: Vec3,
    max: Vec3,
    raster: bool,
}

impl LevelView {
    pub fn of(scene: &LevelScene, raster: bool) -> LevelView {
        LevelView {
            sun: scene.sun,
            min: scene.min,
            max: scene.max,
            raster,
        }
    }
}

pub struct LevelPlugin;

impl Plugin for LevelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::Playing),
            (spawn_level, spawn_view, spawn_corner),
        )
        .add_systems(Update, leave_on_escape.run_if(in_state(AppState::Playing)));
    }
}

/// Gives the level's meshes, images and materials to Bevy, and spawns every
/// piece. Under Solari, the pieces it can trace rays against are added to its
/// scene too.
fn spawn_level(
    mut commands: Commands,
    mut level: ResMut<Level>,
    view: Res<LevelView>,
    mut mesh_assets: ResMut<Assets<Mesh>>,
    mut image_assets: ResMut<Assets<Image>>,
    mut material_assets: MaterialAssets,
) {
    let Some(scene) = level.0.take() else {
        return;
    };
    let images: Vec<Handle<Image>> = scene
        .images
        .into_iter()
        .map(|image| image_assets.add(image))
        .collect();
    let looks: Vec<Drawn> = scene
        .looks
        .iter()
        .map(|look| materials::draw(look, &images, view.raster, &mut material_assets))
        .collect();
    let meshes: Vec<Handle<Mesh>> = scene
        .meshes
        .into_iter()
        .map(|mesh| mesh_assets.add(mesh))
        .collect();
    for piece in scene.pieces {
        let drawn = &looks[piece.look];
        let mesh = &meshes[piece.mesh];
        let mut entity = commands.spawn((
            Mesh3d(mesh.clone()),
            piece.transform,
            DespawnOnExit(AppState::Playing),
        ));
        match &drawn.raster {
            Raster::Standard(material) => entity.insert(MeshMaterial3d(material.clone())),
            Raster::Surface(material) => entity.insert(MeshMaterial3d(material.clone())),
            Raster::Terrain(material) => entity.insert(MeshMaterial3d(material.clone())),
            Raster::Water(material) => entity.insert(MeshMaterial3d(material.clone())),
        };
        if !drawn.casts_shadows {
            entity.insert(NotShadowCaster);
        }
        let Some(traced) = drawn.traced.as_ref().filter(|_| !view.raster) else {
            continue;
        };
        // Solari traces the piece itself, or a stand-in of its colour that
        // isn't drawn.
        if drawn.traces_itself() {
            entity.insert(RaytracingMesh3d(mesh.clone()));
        } else {
            commands.spawn((
                RaytracingMesh3d(mesh.clone()),
                MeshMaterial3d(traced.clone()),
                piece.transform,
                DespawnOnExit(AppState::Playing),
            ));
        }
    }
    if let Some(grass) = scene.grass {
        commands.insert_resource(LevelGrass::new(
            grass,
            &images,
            &mut material_assets.standard,
        ));
    }
    lamps::spawn_lamps(
        &mut commands,
        &scene.lamps,
        view.raster,
        &mut mesh_assets,
        &mut material_assets.standard,
    );
}

/// The sun, the sky, and a free camera above the middle of the level, looking
/// down into it.
fn spawn_view(
    mut commands: Commands,
    view: Res<LevelView>,
    mut media: ResMut<Assets<ScatteringMedium>>,
    #[cfg(feature = "dlss")] dlss: Option<Res<DlssRayReconstructionSupported>>,
) {
    // Bevy's own ambient light, 80 nits, is made for its default exposure:
    // at the sun's it would flood the level. The sky lights the shadows.
    commands.insert_resource(GlobalAmbientLight::NONE);
    commands.spawn((
        DirectionalLight {
            // The sun above the air: the atmosphere takes off what it scatters.
            illuminance: SUN_LUX,
            // Solari traces the sun's shadows itself.
            shadow_maps_enabled: view.raster,
            ..default()
        },
        Transform::default().looking_to(view.sun, Vec3::Y),
        DespawnOnExit(AppState::Playing),
    ));
    commands.spawn((
        Atmosphere::earth(media.add(ScatteringMedium::earth(256, 256))),
        DespawnOnExit(AppState::Playing),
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
        Exposure { ev100: EV100 },
        // Bevy's multisampling left only the sky in the screenshots once
        // the water's transmission was drawn; Solari draws without it too.
        Msaa::Off,
        DespawnOnExit(AppState::Playing),
    ));
    if !view.raster {
        camera.insert((
            SolariLighting::default(),
            // Solari writes the view as storage.
            CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
        ));
        // Ray Reconstruction denoises Solari's lighting, where the GPU has it.
        #[cfg(feature = "dlss")]
        if dlss.is_some() {
            camera.insert(Dlss::<DlssRayReconstructionFeature>::default());
        }
    }
}

/// The corner: "cop_original / zaton", and the button back to the menu
/// (`FNoolithLevelMenu::Show`).
fn spawn_corner(mut commands: Commands, choice: Res<LevelChoice>) {
    let current = format!("{} / {}", choice.game, choice.level);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(12),
                top: px(12),
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                padding: UiRect::axes(px(8), px(6)),
                ..default()
            },
            BackgroundColor(Color::BLACK.with_alpha(0.6)),
            GlobalZIndex(100),
            DespawnOnExit(AppState::Playing),
        ))
        .with_children(|corner| {
            corner.spawn(ui::label(current, 11.0, ui::TEXT));
            corner.spawn((
                ui::button("Main menu", 11.0, None),
                observe(|_: On<Activate>, mut next: ResMut<NextState<AppState>>| {
                    next.set(AppState::Menu);
                }),
            ));
            corner.spawn(ui::label("Escape: the main menu", 8.0, ui::DIM));
        });
}

fn leave_on_escape(keys: Res<ButtonInput<KeyCode>>, mut next: ResMut<NextState<AppState>>) {
    if keys.just_pressed(KeyCode::Escape) {
        next.set(AppState::Menu);
    }
}
