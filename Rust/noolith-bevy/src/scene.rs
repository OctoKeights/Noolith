//! A converted level, read for Bevy: its cells' and trees' meshes, their
//! textures and what they're drawn with, and the sun. The level is read whole
//! on the loading screen; a level that can't be read is reported.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use avian3d::prelude::Collider;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use noolith_data::game_materials::GameMaterialLibrary;
use noolith_data::level::LevelLight;
use noolith_data::level::{ManifestError, read_level_manifest};
use noolith_data::level_spawn::{StaticParticle, read_static_particles};
use noolith_data::mesh::{
    BlendMode, MATERIAL_ADDITIVE, MATERIAL_MODULATE, Mesh as Nmesh, MeshBone, MeshMaterial,
    NmeshSection, read_nmesh,
};
use noolith_data::occlusion::{HomMesh, read_hom};
use noolith_data::texture::read_ntex;
use noolith_game::animation::{AnimSet, AnimSets, ModelIndex, Skeleton, model_key};
use noolith_game::collision::{self, CollisionCell};
use noolith_game::grass::Grass;
use noolith_game::materials::{self, Surface, TerrainShaders, TextureIndex};
use noolith_game::physics::{DestroyableConfig, PhysicsLibrary, Shell};
use noolith_game::spawn;
use noolith_game::surfaces::Surfaces;
use noolith_game::surfaces::read_library;

use crate::grass::GrassScene;
use crate::physics::{PhysicModel, PlacedPhysic};
use crate::{space, textures};

/// How a look blends, from the material's blend mode and flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Blend {
    Opaque,
    /// Alpha test at X-Ray's alpha ref of 128.
    Mask,
    /// Alpha blend (glass, water).
    Alpha,
    /// Added to the frame (glows, light shafts).
    Add,
    /// Multiplies the frame (wallmarks).
    Multiply,
}

impl Blend {
    fn of(material: &MeshMaterial) -> Blend {
        match material.blend {
            BlendMode::Opaque => Blend::Opaque,
            BlendMode::Masked => Blend::Mask,
            BlendMode::Translucent if material.flags & MATERIAL_ADDITIVE != 0 => Blend::Add,
            BlendMode::Translucent if material.flags & MATERIAL_MODULATE != 0 => Blend::Multiply,
            BlendMode::Translucent => Blend::Alpha,
        }
    }
}

/// What a piece of the level is drawn with: one of Noolith's base materials,
/// with the scene's images (the material instances
/// `UNoolithAssetSubsystem::GetMaterial` made; materials.rs makes them
/// Bevy's).
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub blend: Blend,
    /// The texture drawn (the terrain's colour map).
    pub base: Option<usize>,
    pub kind: LookKind,
    /// The ground (terrain, grnd_* textures), which has its own shininess.
    pub ground: bool,
}

/// Which base material a look is.
#[derive(Clone, Debug, PartialEq)]
pub enum LookKind {
    /// Opaque, alpha-tested or see-through, with X-Ray's bump map and its
    /// error map if both could be read; leaves let light through.
    Surface {
        bump: Option<(usize, usize)>,
        foliage: bool,
    },
    Glass,
    Water,
    Wallmark,
    Terrain(TerrainLook),
}

/// The terrain's mask and details, with the scale they're drawn at.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainLook {
    pub mask: Option<usize>,
    /// The details of the mask's R, G, B and A.
    pub details: [Option<usize>; 4],
    /// Their bump maps, if all four could be read.
    pub detail_bumps: Option<[usize; 4]>,
    /// How often the details repeat across the colour map, before the
    /// player's Terrain detail repeat.
    pub detail_scale: f32,
    /// How much of the colour map there is to a metre (0 if it can't be
    /// told), for the details on steep ground.
    pub uv_per_metre: f32,
}

impl Look {
    /// Whether Solari traces rays against it: solid pieces, and alpha-tested
    /// ones (leaves, fences), which Noolith's Solari tests as Bevy's raster
    /// does (patched/bevy_solari/NOOLITH.md). A see-through piece would block
    /// light as a solid card: those are drawn, and lit, but cast no shadows.
    pub fn traced(&self) -> bool {
        matches!(self.blend, Blend::Opaque | Blend::Mask)
    }
}

/// One mesh of the scene drawn with one look, where it stands.
#[derive(Clone, Debug)]
pub struct Piece {
    pub mesh: usize,
    pub look: usize,
    pub transform: Transform,
    /// Placed from `level.spawn` (switched with the Level props setting).
    pub prop: bool,
}

/// What a .nmesh became: a mesh and look for each section, and its bounds
/// (cm, in its own space).
#[derive(Default)]
struct Parts {
    pieces: Vec<(usize, usize)>,
    bounds: Option<([f32; 3], [f32; 3])>,
    /// Its bones, if it was read as a skinned model.
    bones: Vec<MeshBone>,
}

/// A skinned model with motions to play: a mesh and look for each of its
/// sections (the vertices in its bind pose), its skeleton, and the animation
/// sets it plays.
pub struct ModelScene {
    pub key: String,
    pub parts: Vec<(usize, usize)>,
    pub skeleton: Arc<Skeleton>,
    pub sets: Vec<Arc<AnimSet>>,
    /// Its bounds in its own space (cm), for X-Ray's box round it.
    pub bounds: ([f32; 3], [f32; 3]),
}

/// One animated model of the scene, where it stands, and the motion it
/// starts in (its idle, if that is empty or it has no such motion).
#[derive(Clone, Debug)]
pub struct PlacedModel {
    pub model: usize,
    pub transform: Transform,
    pub motion: String,
    pub prop: bool,
}

/// One of the level's own items, lying where level.spawn has it: the object
/// the physics moves, and what it is to the game.
pub struct PlacedItem {
    pub physic: PlacedPhysic,
    /// "medkit", "wpn_pm", "ammo_9x18_fmj".
    pub section: String,
    /// "zaton:1234": once taken, it stays taken.
    pub spawn_key: String,
}

/// A level, read and converted to Bevy's space.
pub struct LevelScene {
    pub name: String,
    pub meshes: Vec<Mesh>,
    pub mesh_bounds: Vec<Option<(Vec3, Vec3)>>,
    pub images: Vec<Image>,
    pub looks: Vec<Look>,
    pub pieces: Vec<Piece>,
    /// The level's `level.hom` view-occlusion mesh, if present.
    pub hom: Option<Arc<HomMesh>>,
    /// The skinned models with motions, and each one placed.
    pub models: Vec<ModelScene>,
    pub animated: Vec<PlacedModel>,
    /// The models the physics moves, and each object of them.
    pub physic_models: Vec<PhysicModel>,
    pub physic: Vec<PlacedPhysic>,
    /// The items lying about, of the same models.
    pub items: Vec<PlacedItem>,
    /// The anomalies, as level.spawn has them.
    pub zones: Vec<spawn::SpawnZone>,
    /// The static particle effects of `level.ps_static`.
    pub static_particles: Vec<StaticParticle>,
    /// The way the sunlight goes, downwards.
    pub sun: Vec3,
    /// Its lights (the sun and the lamps), as level.json has them.
    pub lights: Vec<LevelLight>,
    /// The grass, if the level has any.
    pub grass: Option<GrassScene>,
    /// The level's player start, if it has one: where it stands on the
    /// ground, and its yaw in X-Ray's space (radians).
    pub player_start: Option<(Vec3, f32)>,
    /// How many props were placed, for the log.
    pub props: usize,
    /// What the physics bumps into, where: the collision cells (with their
    /// `gamemtl.xr` material index), and boxes round the props.
    pub colliders: Vec<(Transform, Collider, Option<usize>)>,
    /// The game's material library (`gamemtl.xr`), shared by physics bodies and
    /// static level colliders.
    pub material_library: Option<Arc<GameMaterialLibrary>>,
    /// The corners of the cells' bounds.
    pub min: Vec3,
    pub max: Vec3,
    /// What couldn't be read (meshes and textures left out), for the log.
    pub problems: Vec<String>,
}

impl LevelScene {
    /// A scene with nothing in it.
    fn empty() -> LevelScene {
        LevelScene {
            name: String::new(),
            meshes: Vec::new(),
            mesh_bounds: Vec::new(),
            images: Vec::new(),
            looks: Vec::new(),
            pieces: Vec::new(),
            hom: None,
            models: Vec::new(),
            animated: Vec::new(),
            physic_models: Vec::new(),
            physic: Vec::new(),
            items: Vec::new(),
            zones: Vec::new(),
            static_particles: Vec::new(),
            sun: Vec3::NEG_Y,
            lights: Vec::new(),
            grass: None,
            player_start: None,
            props: 0,
            colliders: Vec::new(),
            material_library: None,
            min: Vec3::ZERO,
            max: Vec3::ZERO,
            problems: Vec::new(),
        }
    }
}

/// A skinned model read by itself, for what comes into a level after it is
/// loaded (the player's hands and the item in them): its meshes, the images
/// and looks they're drawn with, and the model of them.
pub struct LoadedModel {
    pub meshes: Vec<Mesh>,
    pub images: Vec<Image>,
    pub looks: Vec<Look>,
    pub model: ModelScene,
    /// What couldn't be read of it (textures left out), for the log.
    pub problems: Vec<String>,
}

/// Why a level couldn't be read at all.
#[derive(Debug)]
pub enum LoadError {
    /// The level.json couldn't be read: its path and why.
    Read(PathBuf, io::Error),
    /// The level.json isn't what the converter writes.
    Manifest(PathBuf, ManifestError),
    /// The level has no cells that could be read.
    Empty(PathBuf),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Read(path, error) => write!(f, "cannot read {}: {error}", path.display()),
            LoadError::Manifest(path, error) => write!(f, "{}: {error}", path.display()),
            LoadError::Empty(path) => {
                write!(
                    f,
                    "{}: none of the level's cells could be read",
                    path.display()
                )
            }
        }
    }
}

impl std::error::Error for LoadError {}

/// A skinned section's vertices' bones, and their weights.
pub type Skin = (Vec<[u16; 4]>, Vec<[f32; 4]>);

/// The most bones Bevy skins a mesh by.
const MAX_JOINTS: usize = 256;

/// One section of a .nmesh in Bevy's space, with only the vertices it uses.
#[derive(Debug, Default, PartialEq)]
pub struct Geometry {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub tangents: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
    /// A skinned model's: each vertex's bones and their weights.
    pub skin: Option<Skin>,
}

impl Geometry {
    /// A section's triangles, wound counter-clockwise for Bevy (the .nmesh
    /// keeps X-Ray's clockwise order). `None` if it has no whole triangle, or
    /// indices outside the mesh.
    pub fn of_section(mesh: &Nmesh, section: &NmeshSection) -> Option<Geometry> {
        Geometry::of(mesh, section, false)
    }

    /// The same of a skinned model, with each vertex's bones and weights: its
    /// vertices are where they are in the bind pose.
    pub fn of_skinned_section(mesh: &Nmesh, section: &NmeshSection) -> Option<Geometry> {
        Geometry::of(mesh, section, true)
    }

    fn of(mesh: &Nmesh, section: &NmeshSection, skinned: bool) -> Option<Geometry> {
        let first = section.first_index as usize;
        let indices = mesh
            .indices
            .get(first..first.checked_add(section.index_count as usize)?)?;
        let (triangles, _) = indices.as_chunks::<3>();
        if triangles.is_empty() {
            return None;
        }
        let mut geometry = Geometry {
            skin: skinned.then(Default::default),
            ..Geometry::default()
        };
        let mut remap: HashMap<u32, u32> = HashMap::new();
        geometry.indices.reserve(triangles.len() * 3);
        for &[a, b, c] in triangles {
            for index in [a, c, b] {
                let local = match remap.get(&index) {
                    Some(&local) => local,
                    None => {
                        let vertex = mesh.vertices.get(index as usize)?;
                        let local = geometry.positions.len() as u32;
                        geometry
                            .positions
                            .push(space::position(vertex.position).into());
                        geometry
                            .normals
                            .push(space::direction(vertex.normal).into());
                        geometry.uvs.push(vertex.uv0);
                        geometry.tangents.push(space::tangent(vertex.tangent));
                        if let Some((bones, weights)) = &mut geometry.skin {
                            let skin = mesh.skin.get(index as usize)?;
                            bones.push(skin.bones);
                            weights.push(skin.weights.map(|weight| f32::from(weight) / 255.0));
                        }
                        remap.insert(index, local);
                        local
                    }
                };
                geometry.indices.push(local);
            }
        }
        Some(geometry)
    }

    /// The geometry as a Bevy mesh, with the attributes and the 32-bit
    /// indices Solari takes.
    pub fn into_mesh(self) -> Mesh {
        let skinned = self.skin.is_some();
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, self.tangents)
        .with_inserted_indices(Indices::U32(self.indices));
        // Solari can't trace skinned meshes, so don't build BLASes for them.
        mesh.enable_raytracing = !skinned;
        match self.skin {
            Some((bones, weights)) => mesh
                .with_inserted_attribute(
                    Mesh::ATTRIBUTE_JOINT_INDEX,
                    VertexAttributeValues::Uint16x4(bones),
                )
                .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights),
            None => mesh,
        }
    }
}

/// The scene as it is built up: meshes, and the images and looks they share.
struct Builder<'a> {
    root: &'a Path,
    texture_index: TextureIndex,
    terrain_shaders: TerrainShaders,
    scene: LevelScene,
    images: HashMap<String, Option<usize>>,
    /// The looks by material, as Unreal kept its material instances:
    /// "shader|textures|blend|flags".
    looks: HashMap<String, usize>,
    missing_textures: Vec<String>,
    /// The game's skinned models and animation sets, the sets read so far,
    /// and the scene's models by key (`None` for one that stands still).
    index: ModelIndex,
    sets: AnimSets,
    models: HashMap<String, Option<usize>>,
}

impl Builder<'_> {
    /// The scene's image for a texture key, read the first time it is asked
    /// for. `None` if it isn't in the converted data, or can't be drawn; a
    /// missing texture is reported if `report` (`LoadTexture`), and not for a
    /// lookup that may well miss (`TryLoadTexture`).
    fn image(&mut self, key: &str, report: bool) -> Option<usize> {
        if let Some(&index) = self.images.get(key) {
            if index.is_none() && report && !self.missing_textures.iter().any(|k| k == key) {
                self.missing_textures.push(key.to_owned());
            }
            return index;
        }
        let path = self.root.join(format!("{key}.ntex"));
        let image = match fs::read(&path) {
            Ok(bytes) => match read_ntex(&bytes) {
                Ok(ntex) => textures::image(ntex),
                Err(error) => {
                    self.scene
                        .problems
                        .push(format!("{}: {error}", path.display()));
                    None
                }
            },
            Err(_) => {
                if report {
                    self.missing_textures.push(key.to_owned());
                }
                None
            }
        };
        let index = image.map(|image| {
            self.scene.images.push(image);
            self.scene.images.len() - 1
        });
        self.images.insert(key.to_owned(), index);
        index
    }

    /// The look of a material, made the first time it is asked for.
    fn look(&mut self, material: &MeshMaterial) -> usize {
        let key = format!(
            "{}|{}|{}|{}",
            material.shader, material.textures, material.blend as u32, material.flags
        );
        if let Some(&index) = self.looks.get(&key) {
            return index;
        }
        let plan = materials::plan(material, &self.texture_index, &self.terrain_shaders, 1.0);
        let blend = Blend::of(material);
        let ground = plan.ground;
        let look = match plan.surface {
            Surface::Terrain(terrain) => {
                let base = plan.base.as_deref().and_then(|key| self.image(key, false));
                let [first, second] = &terrain.masks;
                let mask = self
                    .image(first, false)
                    .or_else(|| self.image(second, false));
                let details = terrain.details.each_ref().map(|key| self.image(key, false));
                let bumps = terrain
                    .detail_bumps
                    .each_ref()
                    .map(|key| self.image(key, false));
                Look {
                    blend,
                    base,
                    kind: LookKind::Terrain(TerrainLook {
                        mask,
                        details,
                        detail_bumps: bumps
                            .iter()
                            .all(Option::is_some)
                            .then(|| bumps.map(Option::unwrap_or_default)),
                        detail_scale: terrain.detail_scale,
                        uv_per_metre: 0.0,
                    }),
                    ground,
                }
            }
            surface => {
                let base = plan.base.as_deref().and_then(|key| self.image(key, true));
                let bump = plan.bump.as_deref().and_then(|bump| {
                    let normal = self.image(bump, false)?;
                    let error = self.image(&format!("{bump}#"), false)?;
                    Some((normal, error))
                });
                let kind = match surface {
                    Surface::Water => LookKind::Water,
                    Surface::Glass => LookKind::Glass,
                    Surface::Wallmark => LookKind::Wallmark,
                    Surface::Foliage => LookKind::Surface {
                        bump,
                        foliage: true,
                    },
                    Surface::Plain | Surface::Terrain(_) => LookKind::Surface {
                        bump,
                        foliage: false,
                    },
                };
                Look {
                    blend,
                    base,
                    kind,
                    ground,
                }
            }
        };
        self.scene.looks.push(look);
        let index = self.scene.looks.len() - 1;
        self.looks.insert(key, index);
        index
    }

    /// The level's grass, its detail objects' meshes and their textures;
    /// `None` if it has none (or it can't be read, noted).
    fn grass(&mut self, folder: &Path, level: &str) -> Option<GrassScene> {
        let grass = match Grass::read(folder) {
            Ok(grass) => grass?,
            Err(problem) => {
                self.scene.problems.push(problem);
                return None;
            }
        };
        let root = self.root;
        let objects = (0..grass.objects().len())
            .map(|index| {
                let key = Grass::texture_key(&grass.objects()[index], level, |key| {
                    root.join(format!("{key}.ntex")).is_file()
                });
                let mesh = grass.object_mesh(index, &key)?;
                Some((mesh, self.image(&key, true)))
            })
            .collect();
        let surfaces = Surfaces::new(root, folder);
        self.scene
            .problems
            .extend(surfaces.problems.iter().cloned());
        Some(GrassScene {
            grass,
            surfaces,
            objects,
        })
    }

    /// A .nmesh of the level's folder, a mesh and look for each of its
    /// sections, and its bounds (cm). Empty, with the problem noted, if it
    /// can't be read.
    fn nmesh(&mut self, folder: &Path, file: &str) -> Parts {
        self.nmesh_as(folder, file, false)
    }

    /// The same; `skinned` keeps a skinned model's bones and its vertices'
    /// weights (a model without a skin, or with more bones than Bevy skins
    /// by, comes back without bones, to stand still).
    fn nmesh_as(&mut self, folder: &Path, file: &str, skinned: bool) -> Parts {
        let path = folder.join(file);
        let mesh = match fs::read(&path) {
            Ok(bytes) => read_nmesh(&bytes).map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        let mesh = match mesh {
            Ok(mesh) => mesh,
            Err(error) => {
                self.scene
                    .problems
                    .push(format!("{}: {error}", path.display()));
                return Parts::default();
            }
        };
        let skinned = skinned
            && !mesh.bones.is_empty()
            && mesh.bones.len() <= MAX_JOINTS
            && mesh.skin.len() == mesh.vertices.len();
        let mut parts = Parts {
            bounds: collision::bounds(&mesh),
            bones: if skinned {
                mesh.bones.clone()
            } else {
                Vec::new()
            },
            ..Parts::default()
        };
        for section in &mesh.sections {
            let geometry = if skinned {
                Geometry::of_skinned_section(&mesh, section)
            } else {
                Geometry::of_section(&mesh, section)
            };
            let Some(geometry) = geometry else {
                continue;
            };
            let Some(material) = mesh.materials.get(section.material_index as usize) else {
                continue;
            };
            let look = self.look(material);
            // The terrain's colour map is mapped straight down onto it: its
            // scale, for the details on steep ground, comes from its
            // vertices (the last section's, as the material is shared).
            if let LookKind::Terrain(terrain) = &mut self.scene.looks[look].kind
                && let Some(per_cm) = materials::terrain_uv_per_cm(&mesh, section)
            {
                terrain.uv_per_metre = per_cm * 100.0;
            }
            let section_bounds = (!geometry.positions.is_empty()).then(|| {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = Vec3::splat(f32::NEG_INFINITY);
                for &p in &geometry.positions {
                    let v = Vec3::from(p);
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
                (lo, hi)
            });
            self.scene.meshes.push(geometry.into_mesh());
            self.scene.mesh_bounds.push(section_bounds);
            parts.pieces.push((self.scene.meshes.len() - 1, look));
        }
        parts
    }
}

impl Builder<'_> {
    /// The scene's model of a key ("meshes/actors/stalker/stalker_1"), read
    /// the first time it's asked for: `None` unless it is skinned and has
    /// motions to play (`UNoolithSkeletalSubsystem::IsAnimated`), and its
    /// mesh and at least one of its sets could be read.
    fn model(&mut self, key: &str) -> Option<usize> {
        if let Some(&known) = self.models.get(key) {
            return known;
        }
        let model = self
            .index
            .is_animated(key)
            .then(|| self.skinned(key))
            .flatten()
            .filter(|model| !model.sets.is_empty())
            .map(|model| {
                self.scene.models.push(model);
                self.scene.models.len() - 1
            });
        self.models.insert(key.to_owned(), model);
        model
    }
}

impl Builder<'_> {
    /// A skinned model of a key with the animation sets it plays, if it has
    /// any: `None` if it has no skin, or its mesh can't be read.
    fn skinned(&mut self, key: &str) -> Option<ModelScene> {
        let sets = self
            .sets
            .load(self.root, &self.index, key, &mut self.scene.problems);
        let parts = self.nmesh_as(self.root, &format!("{key}.nmesh"), true);
        (!parts.bones.is_empty() && !parts.pieces.is_empty()).then(|| ModelScene {
            key: key.to_owned(),
            parts: parts.pieces,
            skeleton: Arc::new(Skeleton::of(&parts.bones)),
            sets,
            bounds: parts.bounds.unwrap_or_default(),
        })
    }
}

/// Reads one skinned model of a converted game (`root`), by its key or as
/// the configs name it ("dynamicsweaponswpn_pmwpn_pm_hud"), with or
/// without motions of its own (`UNoolithSkeletalSubsystem::LoadSkeletalMesh`
/// and `LoadAnimSets`). The game's indexes are read each time: what's loaded
/// is for its caller to keep.
pub fn load_model(root: &Path, model: &str) -> Result<LoadedModel, String> {
    let key = model_key(model);
    let mut problems = Vec::new();
    let texture_index = TextureIndex::read(root).unwrap_or_else(|problem| {
        problems.push(problem);
        TextureIndex::default()
    });
    let mut builder = Builder {
        root,
        texture_index,
        terrain_shaders: TerrainShaders::read(root),
        scene: LevelScene {
            problems,
            ..LevelScene::empty()
        },
        images: HashMap::new(),
        looks: HashMap::new(),
        missing_textures: Vec::new(),
        index: ModelIndex::read(root),
        sets: AnimSets::default(),
        models: HashMap::new(),
    };
    let Some(model) = builder.skinned(&key) else {
        let mut problems = builder.scene.problems;
        problems.push(format!("{key} isn't a skinned model"));
        return Err(problems.join("; "));
    };
    let mut scene = builder.scene;
    if !builder.missing_textures.is_empty() {
        scene.problems.push(format!(
            "{key}: textures missing (drawn grey): {}",
            builder.missing_textures.join(", ")
        ));
    }
    Ok(LoadedModel {
        meshes: scene.meshes,
        images: scene.images,
        looks: scene.looks,
        model,
        problems: scene.problems,
    })
}

/// Static `.nmesh` sections, textures and looks read on demand for
/// `noolith.SpawnModel`.
pub struct LoadedStaticModel {
    pub key: String,
    pub meshes: Vec<Mesh>,
    pub images: Vec<Image>,
    pub looks: Vec<Look>,
    pub parts: Vec<(usize, usize)>,
    pub triangles: usize,
    pub problems: Vec<String>,
}

/// Reads a static `.nmesh` model of a converted game (`root`) by path or model
/// key (`UNoolithAssetSubsystem::LoadModel`).
pub fn load_static_model(root: &Path, model: &str) -> Result<LoadedStaticModel, String> {
    let key = model_key(model);
    let mut problems = Vec::new();
    let texture_index = TextureIndex::read(root).unwrap_or_else(|problem| {
        problems.push(problem);
        TextureIndex::default()
    });
    let mut builder = Builder {
        root,
        texture_index,
        terrain_shaders: TerrainShaders::read(root),
        scene: LevelScene {
            problems,
            ..LevelScene::empty()
        },
        images: HashMap::new(),
        looks: HashMap::new(),
        missing_textures: Vec::new(),
        index: ModelIndex::read(root),
        sets: AnimSets::default(),
        models: HashMap::new(),
    };
    let mut parts = builder.nmesh_as(root, &format!("{key}.nmesh"), false);
    if parts.pieces.is_empty() && !key.starts_with("meshes/") {
        parts = builder.nmesh_as(root, &format!("meshes/{key}.nmesh"), false);
    }
    if parts.pieces.is_empty() {
        let mut problems = builder.scene.problems;
        problems.push(format!("model {key} not found in {}", root.display()));
        return Err(problems.join("; "));
    }
    let triangles: usize = builder
        .scene
        .meshes
        .iter()
        .map(|mesh| match mesh.indices() {
            Some(Indices::U16(idx)) => idx.len() / 3,
            Some(Indices::U32(idx)) => idx.len() / 3,
            None => 0,
        })
        .sum();
    let mut scene = builder.scene;
    if !builder.missing_textures.is_empty() {
        scene.problems.push(format!(
            "{key}: textures missing (drawn grey): {}",
            builder.missing_textures.join(", ")
        ));
    }
    Ok(LoadedStaticModel {
        key,
        meshes: scene.meshes,
        images: scene.images,
        looks: scene.looks,
        parts: parts.pieces,
        triangles,
        problems: scene.problems,
    })
}

/// A collision cell as a triangle mesh collider in Bevy's space, wound
/// counter-clockwise as the drawn meshes are. `None` without triangles.
fn cell_collider(cell: CollisionCell) -> Option<Collider> {
    if cell.triangles.is_empty() {
        return None;
    }
    let vertices = cell.positions.into_iter().map(space::position).collect();
    let triangles = cell
        .triangles
        .into_iter()
        .map(|[a, b, c]| [a, c, b])
        .collect();
    Some(Collider::trimesh(vertices, triangles))
}

/// A prop's box from its model's bounds (cm, in its own space): where its
/// middle is in the model's space in Bevy's, and the box.
fn prop_box(min: [f32; 3], max: [f32; 3]) -> (Vec3, Collider) {
    let centre = space::position([0, 1, 2].map(|i| (min[i] + max[i]) / 2.0));
    let size = (space::position(max) - space::position(min)).abs();
    (centre, Collider::cuboid(size.x, size.y, size.z))
}

/// The way the sun's light goes, downwards: the level's sun if it has one.
fn sun_direction(unreal: Option<[f32; 3]>) -> Vec3 {
    let fallback = Vec3::new(-0.4, -1.0, -0.3).normalize();
    let Some(direction) = unreal.map(space::direction) else {
        return fallback;
    };
    let direction = direction.normalize_or_zero();
    if direction == Vec3::ZERO {
        fallback
    } else if direction.y > 0.0 {
        -direction
    } else {
        direction
    }
}

/// Reads a level of a converted game folder ("ConvertedData/cop_original")
/// whole: every cell, every tree where it stands, the props and player start
/// of its level.spawn (`noolith_game::spawn`), and its collision cells and
/// the props' boxes as the physics' colliders (`noolith_game::collision`).
///
/// Props are drawn where they stand; the physic objects, the hanging lamps
/// and the items lying about are the physics'. The anomalies come with
/// theirs (stage 6).
///
/// Skinned props with motions are the scene's animated models, playing their
/// idle. `character` is a model and a motion the command line asked for, put
/// in front of the player start (Unreal's `noolith.SpawnCharacter`).
///
/// `progress` hears of each stage ("cells", "trees", "props") with the items
/// done and how many there are.
pub fn load(
    root: &Path,
    level: &str,
    character: Option<&(String, String)>,
    progress: &dyn Fn(&str, usize, usize),
) -> Result<LevelScene, LoadError> {
    let folder = root.join("levels").join(level);
    let manifest_path = folder.join("level.json");
    let bytes =
        fs::read(&manifest_path).map_err(|error| LoadError::Read(manifest_path.clone(), error))?;
    let manifest = read_level_manifest(&bytes)
        .map_err(|error| LoadError::Manifest(manifest_path.clone(), error))?;

    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for cell in &manifest.cells {
        for corner in [space::position(cell.min), space::position(cell.max)] {
            min = min.min(corner);
            max = max.max(corner);
        }
    }
    let sun = manifest
        .lights
        .iter()
        .find(|light| light.light_type == 3)
        .map(|light| light.direction);

    let mut problems = Vec::new();
    let texture_index = TextureIndex::read(root).unwrap_or_else(|problem| {
        problems.push(problem);
        TextureIndex::default()
    });
    let mut builder = Builder {
        root,
        texture_index,
        terrain_shaders: TerrainShaders::read(root),
        scene: LevelScene {
            name: manifest.name.clone(),
            sun: sun_direction(sun),
            lights: manifest.lights.clone(),
            min,
            max,
            problems,
            ..LevelScene::empty()
        },
        images: HashMap::new(),
        looks: HashMap::new(),
        missing_textures: Vec::new(),
        index: ModelIndex::read(root),
        sets: AnimSets::default(),
        models: HashMap::new(),
    };

    // The cells' vertices are where they stand in the level.
    let cells = manifest.cells.len();
    for (done, cell) in manifest.cells.iter().enumerate() {
        progress("cells", done, cells);
        for (mesh, look) in builder.nmesh(&folder, &cell.mesh).pieces {
            builder.scene.pieces.push(Piece {
                mesh,
                look,
                transform: Transform::IDENTITY,
                prop: false,
            });
        }
    }
    if builder.scene.pieces.is_empty() {
        return Err(LoadError::Empty(manifest_path));
    }
    progress("cells", cells, cells);
    // A tree type's mesh is read once, for every tree of it.
    let kinds = manifest.trees.len();
    for (done, trees) in manifest.trees.iter().enumerate() {
        progress("trees", done, kinds);
        if trees.instances.is_empty() {
            continue;
        }
        let parts = builder.nmesh(&folder, &trees.mesh).pieces;
        for instance in &trees.instances {
            let transform = space::instance(instance);
            for &(mesh, look) in &parts {
                builder.scene.pieces.push(Piece {
                    mesh,
                    look,
                    transform,
                    prop: false,
                });
            }
        }
    }

    progress("trees", kinds, kinds);
    if let Some(spawn) = spawn::read(root, level) {
        builder.scene.player_start = spawn
            .player_start
            .map(|start| (space::position(start.position), start.yaw.to_radians()));
        // The anomalies, for anomalies.rs to set up with the game's configs.
        builder.scene.zones = spawn.zones.clone();
        // A model's mesh is read once, for every prop of it.
        let groups = spawn.props.len();
        for (done, group) in spawn.props.iter().enumerate() {
            progress("props", done, groups);
            // Skinned models with motions (animated props; people and monsters
            // come with the simulation) play their idle.
            if let Some(model) = builder.model(&group.model) {
                builder.scene.props += group.instances.len();
                for instance in &group.instances {
                    builder.scene.animated.push(PlacedModel {
                        model,
                        transform: space::instance(instance),
                        motion: String::new(),
                        prop: true,
                    });
                }
                continue;
            }
            let parts = builder.nmesh(root, &format!("{}.nmesh", group.model));
            if parts.pieces.is_empty() {
                continue;
            }
            builder.scene.props += group.instances.len();
            // Something to bump into, for anything bigger than a bottle.
            let block = parts
                .bounds
                .filter(|&(min, max)| collision::prop_blocks(&group.model, min, max))
                .map(|(min, max)| prop_box(min, max));
            for instance in &group.instances {
                let transform = space::instance(instance);
                for &(mesh, look) in &parts.pieces {
                    builder.scene.pieces.push(Piece {
                        mesh,
                        look,
                        transform,
                        prop: true,
                    });
                }
                if let Some((centre, collider)) = &block {
                    builder.scene.colliders.push((
                        transform * Transform::from_translation(*centre),
                        collider.clone(),
                        None,
                    ));
                }
            }
        }
        // What the physics moves: boxes, barrels, doors, hanging lamps. A
        // model with bone physics (or of X-Ray's box type) is read with its
        // skeleton, once, and its shell built once for each way it's spawned.
        let library = PhysicsLibrary::read(root);
        let mut models: HashMap<(&str, bool), usize> = HashMap::new();
        let mut shells: HashMap<(usize, String), Option<Arc<Shell>>> = HashMap::new();
        // The items lying about are moved by the physics too (X-Ray's
        // `CPhysicItem`): they sleep until touched.
        let moved = spawn
            .physic
            .iter()
            .map(|physic| (physic.clone(), None))
            .chain(spawn.items.iter().map(|item| {
                let physic = spawn::PhysicSpawn {
                    model: item.model.clone(),
                    transform: item.transform,
                    settings: item.settings.clone(),
                    awake: false,
                    simulate: true,
                    lamp: None,
                    breakable: None,
                };
                (physic, Some(item))
            }))
            .collect::<Vec<_>>();
        for (physic, item) in &moved {
            let bones = library
                .as_ref()
                .and_then(|library| library.find(&physic.model));
            let is_animated = builder.index.is_animated(&physic.model);
            let skinned = bones.is_some()
                || physic.settings.kind == 0
                || is_animated
                || physic.breakable.is_some();
            let key = (physic.model.as_str(), skinned);
            let model = match models.get(&key) {
                Some(&model) => model,
                None => {
                    let parts = builder.nmesh_as(root, &format!("{}.nmesh", physic.model), skinned);
                    let sets = if !parts.bones.is_empty() && is_animated {
                        builder.sets.load(
                            root,
                            &builder.index,
                            &physic.model,
                            &mut builder.scene.problems,
                        )
                    } else {
                        Vec::new()
                    };
                    builder.scene.physic_models.push(PhysicModel {
                        skeleton: (!parts.bones.is_empty())
                            .then(|| Arc::new(Skeleton::of(&parts.bones))),
                        sets,
                        bounds: parts.bounds.unwrap_or_default(),
                        parts: parts.pieces,
                        default_material: bones
                            .and_then(|list| {
                                list.iter()
                                    .find(|b| !b.material.is_empty())
                                    .map(|b| b.material.clone())
                            })
                            .unwrap_or_default(),
                        destroyable: builder
                            .index
                            .user_data(&physic.model)
                            .and_then(|ud| DestroyableConfig::parse(ud, root))
                            .map(Arc::new),
                    });
                    models.insert(key, builder.scene.physic_models.len() - 1);
                    builder.scene.physic_models.len() - 1
                }
            };
            let read = &builder.scene.physic_models[model];
            if read.parts.is_empty() {
                continue;
            }
            let settings = &physic.settings;
            let shell = read.skeleton.as_ref().and_then(|skeleton| {
                let how = format!(
                    "{}|{}|{:?}",
                    settings.kind, settings.mass, settings.fixed_bones
                );
                shells
                    .entry((model, how))
                    .or_insert_with(|| {
                        Shell::of_model(skeleton, bones, settings, read.bounds).map(Arc::new)
                    })
                    .clone()
            });
            builder.scene.props += 1;
            let placed = PlacedPhysic {
                model,
                transform: space::instance(&physic.transform),
                shell,
                mass: settings.mass,
                awake: physic.awake,
                simulate: physic.simulate,
                lamp: physic.lamp.clone(),
                breakable: physic.breakable,
                pose: None,
                velocity: Vec3::ZERO,
            };
            match item {
                Some(item) => builder.scene.items.push(PlacedItem {
                    physic: placed,
                    section: item.section.clone(),
                    spawn_key: item.spawn_key.clone(),
                }),
                None => builder.scene.physic.push(placed),
            }
        }
        progress("props", groups, groups);
    }
    // The model the command line asked for, 3 m in front of the player start
    // and facing it.
    if let Some((model, motion)) = character {
        let key = model_key(model);
        match (builder.scene.player_start, builder.model(&key)) {
            (Some((ground, yaw)), Some(model)) => {
                let ahead = space::xray_direction([yaw.sin(), 0.0, yaw.cos()]);
                builder.scene.animated.push(PlacedModel {
                    model,
                    transform: Transform::from_translation(ground + ahead * 3.0)
                        .looking_to(-ahead, Vec3::Y),
                    motion: motion.clone(),
                    prop: false,
                });
            }
            (None, _) => builder.scene.problems.push(format!(
                "--character: {level} has no player start to put {key} by"
            )),
            (_, None) => builder.scene.problems.push(format!(
                "--character: {key} isn't a skinned model with motions"
            )),
        }
    }
    // The collision cells, split by game material without what's walked through.
    let library = read_library(root, &mut builder.scene.problems).map(Arc::new);
    let cells = manifest.collision.len();
    for (done, file) in manifest.collision.iter().enumerate() {
        progress("collision", done, cells);
        match CollisionCell::read_by_material(&folder.join(file), library.as_deref()) {
            Ok(groups) => {
                for (material, cell) in groups {
                    if let Some(collider) = cell_collider(cell) {
                        builder
                            .scene
                            .colliders
                            .push((Transform::IDENTITY, collider, material));
                    }
                }
            }
            Err(problem) => builder.scene.problems.push(problem),
        }
    }
    builder.scene.material_library = library;
    progress("collision", cells, cells);
    builder.scene.grass = builder.grass(&folder, level);
    if let Ok(bytes) = fs::read(folder.join("level.ps_static")) {
        builder.scene.static_particles = read_static_particles(&bytes);
    }
    if let Ok(bytes) = fs::read(folder.join("level.hom")) {
        match read_hom(&bytes) {
            Ok(hom) if !hom.is_empty() => builder.scene.hom = Some(Arc::new(hom)),
            Ok(_) => {}
            Err(err) => builder.scene.problems.push(format!("level.hom: {err}")),
        }
    }
    let missing = std::mem::take(&mut builder.missing_textures);
    if !missing.is_empty() {
        let shown: Vec<&str> = missing.iter().take(5).map(String::as_str).collect();
        let more = if missing.len() > shown.len() {
            ", ..."
        } else {
            ""
        };
        builder.scene.problems.push(format!(
            "{} textures aren't in {} (drawn grey): {}{more}",
            missing.len(),
            root.display(),
            shown.join(", ")
        ));
    }
    Ok(builder.scene)
}

#[cfg(test)]
mod tests {
    use super::*;
    use avian3d::prelude::SimpleCollider;
    use noolith_data::mesh::NmeshVertex;

    /// A mesh of two triangles of four vertices, the second section using
    /// only the last three.
    fn two_triangles() -> Nmesh {
        let vertex = |x: f32| NmeshVertex {
            position: [x * 100.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            tangent: [1.0, 0.0, 0.0, 1.0],
            ..NmeshVertex::default()
        };
        Nmesh {
            vertices: (0..4).map(|i| vertex(i as f32)).collect(),
            indices: vec![0, 1, 2, 1, 2, 3],
            sections: vec![
                NmeshSection {
                    first_index: 0,
                    index_count: 3,
                    material_index: 0,
                },
                NmeshSection {
                    first_index: 3,
                    index_count: 3,
                    material_index: 0,
                },
            ],
            ..Nmesh::default()
        }
    }

    #[test]
    fn sections_keep_their_own_vertices_and_turn_round() {
        let mesh = two_triangles();
        let second = Geometry::of_section(&mesh, &mesh.sections[1]).unwrap();
        // Vertices 1, 3 and 2, in the order the swapped triangle meets them.
        assert_eq!(second.indices, [0, 1, 2]);
        assert_eq!(second.positions.len(), 3);
        // Unreal's X (forward) is Bevy's -Z, in metres.
        assert_eq!(second.positions[0], [0.0, 0.0, -1.0]);
        assert_eq!(second.positions[1], [0.0, 0.0, -3.0]);
        assert_eq!(second.normals[0], [0.0, 1.0, 0.0]);
    }

    #[test]
    fn sections_outside_the_mesh_are_left_out() {
        let mut mesh = two_triangles();
        mesh.sections[1].index_count = 6;
        assert!(Geometry::of_section(&mesh, &mesh.sections[1]).is_none());
        mesh.sections[1].index_count = 2;
        assert!(Geometry::of_section(&mesh, &mesh.sections[1]).is_none());
        mesh.indices[5] = 9;
        mesh.sections[1].index_count = 3;
        assert!(Geometry::of_section(&mesh, &mesh.sections[1]).is_none());
    }

    #[test]
    fn a_collision_cell_is_where_the_level_is() {
        // A square of 2 m on the ground, 3 m forward and 1 m up.
        let cell = CollisionCell {
            positions: vec![
                [300.0, 0.0, 100.0],
                [500.0, 0.0, 100.0],
                [500.0, 200.0, 100.0],
                [300.0, 200.0, 100.0],
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
        };
        let collider = cell_collider(cell).unwrap();
        let aabb = collider.aabb(Vec3::ZERO, Quat::IDENTITY, 0.0);
        assert!((aabb.min - Vec3::new(0.0, 1.0, -5.0)).length() < 1e-4);
        assert!((aabb.max - Vec3::new(2.0, 1.0, -3.0)).length() < 1e-4);
        assert!(cell_collider(CollisionCell::default()).is_none());
    }

    #[test]
    fn a_props_box_is_round_its_model() {
        // 40 cm forward, 60 cm across and 80 cm high, standing on its middle.
        let (centre, collider) = prop_box([-20.0, -30.0, 0.0], [20.0, 30.0, 80.0]);
        assert!((centre - Vec3::new(0.0, 0.4, 0.0)).length() < 1e-5);
        let aabb = collider.aabb(centre, Quat::IDENTITY, 0.0);
        assert!((aabb.min - Vec3::new(-0.3, 0.0, -0.2)).length() < 1e-4);
        assert!((aabb.max - Vec3::new(0.3, 0.8, 0.2)).length() < 1e-4);
    }

    #[test]
    fn the_sun_shines_down() {
        assert_eq!(sun_direction(Some([0.0, 0.0, 1.0])), Vec3::NEG_Y);
        assert_eq!(sun_direction(Some([0.0, 0.0, -2.0])), Vec3::NEG_Y);
        assert!(sun_direction(None).y < 0.0);
        assert!(sun_direction(Some([0.0; 3])).y < 0.0);
    }
}
