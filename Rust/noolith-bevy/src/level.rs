//! A loaded level on screen: its pieces given to Bevy (and to Solari), the
//! sun, the sky and the view, and the corner showing which level it is
//! with the way back to the menu. The weather moves the sun and draws the
//! game's sky (`environment.rs`); without it, the sun stays where the level
//! has it, under Bevy's atmosphere. It is drawn with path tracing (Solari) or
//! Bevy's own lighting as the settings say, and drawn again when the
//! settings it's drawn with change. The level's part of what Unreal's
//! NoolithLevelActor.cpp built (the cells, trees, materials, lamps and grass
//! so far), and the level picker of NoolithLevelMenu.cpp, on the
//! `unreal-last` branch.
//!
//! Unreal's picker was a drop-down of every converted level; here the corner
//! has the menu button, and the menu's Play page lists the levels. Everything
//! spawned here goes when the level is left.

use avian3d::prelude::RigidBody;
use bevy::camera::{CameraMainTextureUsages, Exposure, Hdr};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::{
    Atmosphere, AtmosphereEnvironmentMapLight, GeneratedEnvironmentMapLight, NotShadowCaster,
    Skybox,
};
use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::pbr::AtmosphereSettings;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::render_resource::TextureUsages;
use bevy::render::renderer::RenderDevice;
use bevy::solari::prelude::{RaytracingMesh3d, SolariLighting, SolariPlugins};
use bevy::ui_widgets::{Activate, observe};

#[cfg(feature = "dlss")]
use bevy::anti_alias::dlss::{Dlss, DlssRayReconstructionFeature, DlssRayReconstructionSupported};
use bevy::anti_alias::taa::TemporalAntiAliasing;

use noolith_data::level::LevelLight;
use noolith_game::lamps::LampSettings;
use noolith_game::materials::ShininessSettings;

use crate::environment::{LevelEnvironment, SkyCubes, Sun};
use crate::game::Game;
use crate::game_menu::{GameMenu, OpenSettingsMenu};
use crate::game_ui::LoadedSave;
use crate::grass::LevelGrass;
use crate::items;
use crate::lamps;
use crate::loading::LevelChoice;
use crate::materials::{self, DrawSettings, Drawn, MaterialAssets, Raster};
use crate::models;
use crate::particles::LevelStaticParticles;
use crate::physics::{self, PhysicModel, PlacedPhysic, ShellOrigin};
use crate::player::LevelStart;
use crate::scene::{LevelScene, Look, ModelScene, Piece, PlacedItem, PlacedModel};
use crate::shell::Shell;
use crate::{AppState, space, ui};

/// The sun's illuminance: Unreal's noolith.SunIntensity, 10 lux for the
/// weather's sun colour of 1 (NoolithEnvironment.cpp). The game's lights are
/// all in these units: a lamp of colour 1 lights as much as 5 lux.
pub const SUN_LUX: f32 = 10.0;

/// The exposure for that sun: as bright as Bevy's raw sunlight at an EV100
/// of 13, which this sun is 2^13.7 times dimmer than. (Unreal adapted to the
/// light as the eye does, with a bias of -0.5 stops.)
pub const EV100: f32 = -0.67;

/// How the game draws now: Solari's path tracing, or Bevy's ordinary
/// lighting.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rendering {
    pub raster: bool,
}

/// Whether path tracing can be had: the GPU traces rays, and the command line
/// didn't ask for `--raster`.
#[derive(Resource, Clone, Copy, Debug)]
pub struct PathTracing {
    pub supported: bool,
    pub forced_off: bool,
}

/// Where the command line put the camera, if it did: where a level's camera
/// starts.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct StartCamera(pub Option<Transform>);

/// The level, until it is spawned.
#[derive(Resource)]
pub struct Level(pub Option<LevelScene>);

/// The level being played: its assets and what's made of them, kept to be
/// spawned again when its settings change.
#[derive(Resource)]
struct LevelData {
    images: Vec<Handle<Image>>,
    meshes: Vec<Handle<Mesh>>,
    looks: Vec<Look>,
    pieces: Vec<Piece>,
    /// The animated models, what takes their bind poses into their bones,
    /// and each one placed.
    models: Vec<ModelScene>,
    bindposes: Vec<Handle<SkinnedMeshInverseBindposes>>,
    animated: Vec<PlacedModel>,
    /// The models the physics moves, their bind poses (for those with a
    /// skeleton), and each object of them.
    physic_models: Vec<PhysicModel>,
    physic_bindposes: Vec<Option<Handle<SkinnedMeshInverseBindposes>>>,
    physic: Vec<PlacedPhysic>,
    /// The items lying about.
    items: Vec<PlacedItem>,
    lights: Vec<LevelLight>,
    sun: Vec3,
    min: Vec3,
    max: Vec3,
}

/// The level's anomalies as its spawn has them, for anomalies.rs.
#[derive(Resource)]
pub struct LevelZones(pub Vec<noolith_game::spawn::SpawnZone>);

/// Marks the first body of `LevelData::physic[index]`, so redrawing the level
/// keeps doors, crates and barrels where they moved to.
#[derive(Component)]
struct LevelPhysic(usize);

/// The settings a level is spawned with. When they change, it is spawned
/// again (once Noolith's menu in the level is closed).
#[derive(Clone, Copy, Debug, PartialEq)]
struct SpawnSettings {
    draw: DrawSettings,
    lamps: Option<LampSettings>,
    /// The game's sky, not Bevy's atmosphere.
    game_sky: bool,
    /// `noolith.LevelProps`: the props of `level.spawn`.
    props: bool,
}

/// What the level's materials are drawn with now, for what comes into it
/// after it is spawned too (the player's hands).
pub fn draw_settings(shell: &Shell, rendering: Rendering) -> DrawSettings {
    let settings = &shell.settings;
    let defaults = ShininessSettings::default();
    DrawSettings {
        raster: rendering.raster,
        shininess: if defaults.matte {
            // While `matte` is on, `Shininess` changes nothing in the
            // materials, so moving its slider shouldn't respawn the level.
            defaults
        } else {
            ShininessSettings {
                shininess: settings.get("noolith.Shininess"),
                ..defaults
            }
        },
        terrain_detail_scale: settings.get("noolith.TerrainDetailScale"),
    }
}

impl SpawnSettings {
    fn of(shell: &Shell, rendering: Rendering, sky: bool) -> SpawnSettings {
        let settings = &shell.settings;
        SpawnSettings {
            game_sky: sky && settings.is_on("noolith.GameSky"),
            draw: draw_settings(shell, rendering),
            lamps: settings.is_on("noolith.LevelLights").then(|| LampSettings {
                intensity: settings.get("noolith.LampIntensity"),
                shadows: settings.is_on("noolith.LampShadows"),
                fade: noolith_game::lamps::DEFAULT_FADE,
            }),
            props: settings.is_on("noolith.LevelProps"),
        }
    }
}

/// What the level was last spawned with.
#[derive(Resource, Default)]
struct Spawned(Option<SpawnSettings>);

/// Spawned for the level: what goes when it is spawned again.
#[derive(Component)]
pub struct LevelPart;

pub struct LevelPlugin;

impl Plugin for LevelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Spawned>()
            .add_systems(OnEnter(AppState::Playing), (take_level, spawn_corner))
            .add_systems(OnExit(AppState::Playing), forget_level)
            .add_systems(Update, choose_rendering)
            .add_systems(
                Update,
                spawn_level
                    .after(choose_rendering)
                    .run_if(in_state(AppState::Playing))
                    .run_if(resource_exists::<LevelData>)
                    .run_if(|menu: Res<GameMenu>| !menu.open),
            );
    }

    /// Whether the GPU can trace rays, now that the renderer has it.
    fn finish(&self, app: &mut App) {
        let supported = app.get_sub_app(RenderApp).is_some_and(|render| {
            render
                .world()
                .get_resource::<RenderDevice>()
                .is_some_and(|device| {
                    device
                        .features()
                        .contains(SolariPlugins::required_wgpu_features())
                })
        });
        if let Some(mut path_tracing) = app.world_mut().get_resource_mut::<PathTracing>() {
            path_tracing.supported = supported;
        }
        if !supported {
            info!("Noolith: this GPU can't trace rays, so the game draws with Bevy's own lighting");
        }
        // Built with DLSS: say whether this GPU and its driver denoise with it.
        #[cfg(feature = "dlss")]
        if supported {
            if app
                .world()
                .contains_resource::<DlssRayReconstructionSupported>()
            {
                info!("Noolith: DLSS Ray Reconstruction denoises the path tracing");
            } else {
                warn!(
                    "Noolith: DLSS Ray Reconstruction isn't there (it needs an RTX GPU, a recent \
                     driver and Vulkan), so the path tracing stays noisy"
                );
            }
        }
    }
}

/// Path tracing, unless it's turned off in the settings or can't be had.
fn choose_rendering(
    shell: Res<Shell>,
    path_tracing: Res<PathTracing>,
    mut rendering: ResMut<Rendering>,
) {
    let raster = path_tracing.forced_off
        || !path_tracing.supported
        || !shell.settings.is_on("noolith.PathTracing");
    rendering.set_if_neq(Rendering { raster });
}

/// Gives the loaded level's meshes and images to Bevy, to be kept while it's
/// played.
#[allow(clippy::too_many_arguments)]
fn take_level(
    mut commands: Commands,
    start: Res<StartCamera>,
    saved: Option<Res<LoadedSave>>,
    pending_change: Option<Res<crate::scripts::PendingLevelChange>>,
    mut level: ResMut<Level>,
    mut spawned: ResMut<Spawned>,
    mut mesh_assets: ResMut<Assets<Mesh>>,
    mut bindpose_assets: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    mut image_assets: ResMut<Assets<Image>>,
) {
    let Some(scene) = level.0.take() else {
        return;
    };
    spawned.0 = None;
    let images: Vec<Handle<Image>> = scene
        .images
        .into_iter()
        .map(|image| image_assets.add(image))
        .collect();
    // What the physics bumps into stays as long as the level: drawing it
    // again leaves it be.
    let material_library = scene.material_library;
    let colliders = scene.colliders.len();
    for (transform, collider, material) in scene.colliders {
        let mut entity = commands.spawn((
            RigidBody::Static,
            collider,
            transform,
            DespawnOnExit(AppState::Playing),
        ));
        physics::insert_static_material(&mut entity, material_library.as_deref(), material);
    }
    commands.insert_resource(physics::PhysicsMaterials(material_library));
    debug!("Noolith: {colliders} colliders");
    let level_start = if let Some(saved) = saved.as_deref() {
        LevelStart {
            view: None,
            start: Some((saved.feet, saved.yaw)),
            pitch: saved.pitch,
            min: scene.min,
            max: scene.max,
            collision: colliders > 0,
        }
    } else if let Some(change) = pending_change.as_deref() {
        LevelStart {
            view: None,
            start: Some((
                space::from_xray_position(change.0.position),
                change.0.angles[1],
            )),
            pitch: change.0.angles[0],
            min: scene.min,
            max: scene.max,
            collision: colliders > 0,
        }
    } else {
        LevelStart {
            view: start.0,
            start: scene.player_start,
            pitch: 0.0,
            min: scene.min,
            max: scene.max,
            collision: colliders > 0,
        }
    };
    commands.insert_resource(level_start);
    let meshes: Vec<Handle<Mesh>> = scene
        .meshes
        .into_iter()
        .map(|mesh| mesh_assets.add(mesh))
        .collect();
    if let Some(grass) = scene.grass {
        commands.insert_resource(LevelGrass::new(grass, &images));
    }
    let bindposes = scene
        .models
        .iter()
        .map(|model| bindpose_assets.add(models::inverse_bindposes(&model.skeleton)))
        .collect();
    let physic_bindposes = scene
        .physic_models
        .iter()
        .map(|model| {
            let skeleton = model.skeleton.as_ref()?;
            Some(bindpose_assets.add(models::inverse_bindposes(skeleton)))
        })
        .collect();
    commands.insert_resource(LevelZones(scene.zones));
    commands.insert_resource(LevelStaticParticles(scene.static_particles));
    commands.insert_resource(LevelData {
        images,
        meshes,
        looks: scene.looks,
        pieces: scene.pieces,
        models: scene.models,
        bindposes,
        animated: scene.animated,
        physic_models: scene.physic_models,
        physic_bindposes,
        physic: scene.physic,
        items: scene.items,
        lights: scene.lights,
        sun: scene.sun,
        min: scene.min,
        max: scene.max,
    });
}

fn forget_level(mut commands: Commands, mut spawned: ResMut<Spawned>) {
    commands.remove_resource::<LevelData>();
    spawned.0 = None;
}

/// The level's materials, pieces, lamps, sun, sky and camera, spawned when
/// it is entered and again when its settings have changed: the camera stays
/// where it was. Under Solari, the pieces it can trace rays against are added
/// to its scene too.
#[allow(clippy::too_many_arguments)]
fn spawn_level(
    mut commands: Commands,
    mut data: ResMut<LevelData>,
    shell: Res<Shell>,
    rendering: Res<Rendering>,
    mut spawned: ResMut<Spawned>,
    parts: Query<Entity, With<LevelPart>>,
    moved_physic: Query<(&LevelPhysic, &Transform, Option<&ShellOrigin>)>,
    cameras: Query<&Transform, (With<Camera3d>, With<LevelPart>)>,
    mut grass: Option<ResMut<LevelGrass>>,
    unit_ball: Option<Res<lamps::UnitBall>>,
    physics_materials: Option<Res<physics::PhysicsMaterials>>,
    mut material_assets: MaterialAssets,
    mut media: ResMut<Assets<ScatteringMedium>>,
    environment: Option<Res<LevelEnvironment>>,
    game: Option<NonSend<Game>>,
    #[cfg(feature = "dlss")] dlss: Option<Res<DlssRayReconstructionSupported>>,
) {
    let cubes = environment.and_then(|environment| environment.cubes.clone());
    let settings = SpawnSettings::of(&shell, *rendering, cubes.is_some());
    if spawned.0 == Some(settings) {
        return;
    }
    if spawned.0.is_some() {
        info!(
            "Noolith: drawing the level again with {}",
            if settings.draw.raster {
                "Bevy's own lighting"
            } else {
                "path tracing"
            }
        );
        // Keep physics props and items where they moved to before despawning.
        for (index, at, origin) in &moved_physic {
            if let Some(placed) = data.physic.get_mut(index.0) {
                placed.transform = match origin {
                    Some(origin) => {
                        *at * Transform::from_matrix(Mat4::from(
                            origin.0.compute_affine().inverse(),
                        ))
                    }
                    None => *at,
                };
            }
        }
        if let Some(game) = game.as_deref() {
            let world = game.player.world().borrow();
            for item in &mut data.items {
                if let Some(found) = world
                    .items()
                    .iter()
                    .find(|w| !item.spawn_key.is_empty() && w.spawn_key == item.spawn_key)
                {
                    item.physic.transform.translation = space::from_xray_position(found.position);
                }
            }
        }
    }
    let data = &*data;
    spawned.0 = Some(settings);
    // Where the camera was: the player puts it at its eyes (player.rs).
    let camera = cameras.iter().next().copied();
    for entity in &parts {
        commands.entity(entity).despawn();
    }

    let looks: Vec<Drawn> = data
        .looks
        .iter()
        .map(|look| materials::draw(look, &data.images, &settings.draw, &mut material_assets))
        .collect();
    let raster = settings.draw.raster;
    for piece in data
        .pieces
        .iter()
        .filter(|piece| settings.props || !piece.prop)
    {
        let drawn = &looks[piece.look];
        let mesh = &data.meshes[piece.mesh];
        let mut entity = commands.spawn((
            Mesh3d(mesh.clone()),
            piece.transform,
            LevelPart,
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
        let Some(traced) = drawn.traced.as_ref().filter(|_| !raster) else {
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
                LevelPart,
                DespawnOnExit(AppState::Playing),
            ));
        }
    }
    for placed in data
        .animated
        .iter()
        .filter(|placed| settings.props || !placed.prop)
    {
        models::spawn(
            &mut commands,
            &data.models[placed.model],
            placed,
            &data.meshes,
            &looks,
            &data.bindposes[placed.model],
        );
    }
    // What the physics moves, and the items lying about that the player
    // hasn't taken (the game's world knows which: items.rs).
    let lying = data.items.iter().filter_map(|item| {
        let id = game
            .as_deref()
            .and_then(|game| items::register(game, item))?;
        Some((None, &item.physic, Some((id, item.section.as_str()))))
    });
    let props_physic = data
        .physic
        .iter()
        .enumerate()
        .filter(|_| settings.props)
        .map(|(index, object)| (Some(index), object, None));
    let moved = props_physic.chain(lying);
    let mut placed = 0;
    let ball = unit_ball.as_ref().map(|ball| &ball.0);
    let mtl_lib = physics_materials
        .as_deref()
        .and_then(|res| res.0.as_deref());
    for (physic_index, object, item) in moved {
        let drawing = physics::Drawing {
            meshes: &data.meshes,
            looks: &looks,
            bindposes: data.physic_bindposes[object.model].as_ref(),
            materials: mtl_lib,
            raster,
            lamps: settings.lamps,
        };
        let mut light_assets = physics::LightAssets {
            ball,
            materials: &mut material_assets.standard,
        };
        let model = &data.physic_models[object.model];
        let parts = physics::spawn(&mut commands, model, object, &drawing, &mut light_assets);
        if let (Some(index), Some(&first)) = (physic_index, parts.first()) {
            commands.entity(first).insert(LevelPhysic(index));
        }
        if let Some((id, section)) = item {
            items::mark(&mut commands, parts, id, section, model);
            placed += 1;
        }
    }
    if !data.items.is_empty() {
        debug!("Noolith: {placed} items lying about");
    }
    if let Some(grass) = grass.as_mut() {
        grass.redraw(&mut commands, &mut material_assets.standard, raster);
    }
    if let Some(lamp_settings) = settings.lamps {
        lamps::spawn_lamps(
            &mut commands,
            &noolith_game::lamps::lamps(&data.lights, lamp_settings),
            raster,
            ball,
            &mut material_assets.standard,
        );
    }
    // Ray Reconstruction denoises Solari's lighting, where the GPU has it.
    #[cfg(feature = "dlss")]
    let denoise = dlss.is_some();
    #[cfg(not(feature = "dlss"))]
    let denoise = false;
    let sky = cubes.filter(|_| settings.game_sky);
    let view = View {
        raster,
        camera,
        sky,
        denoise,
    };
    spawn_view(&mut commands, data, view, &mut media);
}

/// How the view is spawned.
struct View {
    raster: bool,
    /// Where the camera was, or where the command line put it.
    camera: Option<Transform>,
    /// The game's sky, or else Bevy's atmosphere.
    sky: Option<SkyCubes>,
    /// Ray Reconstruction denoises Solari's lighting.
    denoise: bool,
}

/// The sun, the sky, and the camera: where it was, until the player puts it
/// at its eyes (player.rs).
fn spawn_view(
    commands: &mut Commands,
    data: &LevelData,
    view: View,
    media: &mut Assets<ScatteringMedium>,
) {
    let View {
        raster,
        camera,
        sky,
        denoise,
    } = view;
    // Bevy's own ambient light, 80 nits, is made for its default exposure:
    // at the sun's it would flood the level. The sky lights the shadows.
    commands.insert_resource(GlobalAmbientLight::NONE);
    commands.spawn((
        DirectionalLight {
            // A sun of 1, where the level has it: the weather turns it and
            // sets how bright it is (environment.rs).
            illuminance: SUN_LUX,
            // Solari traces the sun's shadows itself.
            shadow_maps_enabled: raster,
            ..default()
        },
        Transform::default().looking_to(data.sun, Vec3::Y),
        Sun,
        LevelPart,
        DespawnOnExit(AppState::Playing),
    ));
    if sky.is_none() {
        commands.spawn((
            Atmosphere::earth(media.add(ScatteringMedium::earth(256, 256))),
            LevelPart,
            DespawnOnExit(AppState::Playing),
        ));
    }

    let transform = camera.unwrap_or_else(|| {
        let centre = (data.min + data.max) / 2.0;
        let size = (data.max - data.min).max(Vec3::splat(1.0));
        let eye = Vec3::new(
            centre.x,
            data.max.y + size.y.max(20.0),
            centre.z + size.z * 0.25,
        );
        Transform::from_translation(eye).looking_at(centre, Vec3::Y)
    });
    let mut camera = commands.spawn((
        Camera3d::default(),
        transform,
        // Far enough to see across a level (X-Ray's are a few km).
        Projection::from(PerspectiveProjection {
            far: 5000.0,
            // The hands are drawn small and near the eye (hands.rs): 5 mm
            // is 2.5 cm of them. Bevy's depth is reversed, so the level
            // far off keeps its precision.
            near: 0.005,
            ..default()
        }),
        // Eye adaptation sets the exposure from here (exposure.rs).
        Exposure { ev100: EV100 },
        // The sky is brighter than 1, so it's tonemapped with the rest, as
        // Solari's view is.
        Hdr,
        // ACES, which Unreal's filmic tonemapper follows.
        Tonemapping::AcesFitted,
        // Bevy's multisampling left only the sky in the screenshots once
        // the water's transmission was drawn; Solari draws without it too.
        Msaa::Off,
        LevelPart,
        DespawnOnExit(AppState::Playing),
    ));
    // The sky round the level lights the shadows, under Solari too.
    match sky {
        Some(cubes) => camera.insert((
            Skybox {
                image: Some(cubes.display),
                brightness: 1.0,
                ..default()
            },
            GeneratedEnvironmentMapLight {
                environment_map: cubes.light,
                intensity: 1.0,
                ..default()
            },
        )),
        None => camera.insert((
            AtmosphereSettings::default(),
            AtmosphereEnvironmentMapLight::default(),
        )),
    };
    if !raster {
        camera.insert((
            SolariLighting::default(),
            // Solari writes the view as storage.
            CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
        ));
        #[cfg(feature = "dlss")]
        if denoise {
            camera.insert(Dlss::<DlssRayReconstructionFeature>::default());
        }
        // Without Ray Reconstruction, Bevy's temporal anti-aliasing blends
        // each pixel over the frames before it: much of the path tracing's
        // grain averages out.
        if !denoise {
            camera.insert(TemporalAntiAliasing::default());
        }
    }
}

/// The corner: "cop_original / zaton", Noolith's settings button and the
/// button back to the launcher (`FNoolithLevelMenu::Show`).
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
            corner
                .spawn(Node {
                    column_gap: px(6),
                    ..default()
                })
                .with_children(|buttons| {
                    buttons.spawn((
                        ui::button("Settings", 11.0, None),
                        observe(
                            |_: On<Activate>, mut open: MessageWriter<OpenSettingsMenu>| {
                                open.write(OpenSettingsMenu);
                            },
                        ),
                    ));
                    buttons.spawn((
                        ui::button("Launcher", 11.0, None),
                        observe(|_: On<Activate>, mut next: ResMut<NextState<AppState>>| {
                            next.set(AppState::Menu);
                        }),
                    ));
                });
            corner.spawn(ui::label("Esc: menu  F10: settings", 8.0, ui::DIM));
        });
}
