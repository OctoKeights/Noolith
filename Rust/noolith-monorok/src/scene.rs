//! A converted level, read for Monorok: its cells' and trees' meshes, their
//! `.ntex` textures and [`Look`]s, static level & prop collision shapes,
//! `level.hom` view occlusion, `level.details` grass, skinned animated props,
//! physics props & items, anomalies, static particles, and lights. Port of
//! `scene.rs` (on `bevy-last`).

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use monorok::core::Vec3;
use monorok::ecs::Transform;
use monorok::{CompressedTextureAsset, RuntimeMeshAsset, RuntimeTextureAsset};
use noolith_data::game_materials::GameMaterialLibrary;
use noolith_data::level::{LevelLight, ManifestError, read_level_manifest};
use noolith_data::level_spawn::{StaticParticle, read_static_particles};
use noolith_data::mesh::{
    BlendMode, MATERIAL_ADDITIVE, MATERIAL_MODULATE, Mesh as Nmesh, MeshBone, MeshMaterial,
    NmeshSection, read_nmesh,
};
use noolith_data::occlusion::{HomMesh, read_hom};
use noolith_game::animation::{AnimSet, AnimSets, Key, ModelIndex, Skeleton, model_key};
use noolith_game::collision::{self, CollisionCell};
use noolith_game::grass::Grass;
use noolith_game::materials::{self, Surface, TerrainShaders, TextureIndex};
use noolith_game::physics::{DestroyableConfig, HangingLampState, PhysicsLibrary, Shell};
use noolith_game::spawn::{self, BreakableSpawn};
use noolith_game::surfaces::{Surfaces, read_library};

use crate::grass::GrassScene;
use crate::space;
use crate::textures;

/// How a look blends, from the material's blend mode and flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Blend {
    Opaque,
    Mask,
    Alpha,
    Add,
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

/// What a piece of the level is drawn with.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub blend: Blend,
    pub base: Option<usize>,
    pub kind: LookKind,
    pub ground: bool,
}

/// Which base material a look uses.
#[derive(Clone, Debug, PartialEq)]
pub enum LookKind {
    Surface {
        bump_normal: Option<usize>,
        foliage: bool,
    },
    Glass,
    Water,
    Wallmark,
    Terrain(TerrainLook),
}

/// Terrain mask and four detail channels.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainLook {
    pub mask: Option<usize>,
    pub details: [Option<usize>; 4],
    pub detail_scale: f32,
    pub uv_per_metre: f32,
}

impl Look {
    /// Solid and alpha-tested (`Blend::Mask`) pieces cast ray-traced shadows.
    #[must_use]
    pub fn traced(&self) -> bool {
        matches!(self.blend, Blend::Opaque | Blend::Mask)
    }
}

/// One static or prop mesh section placed in the level.
#[derive(Clone, Debug)]
pub struct Piece {
    pub mesh: usize,
    pub look: usize,
    pub transform: Transform,
    pub prop: bool,
}

#[derive(Default)]
struct Parts {
    pieces: Vec<(usize, usize)>,
    bounds: Option<([f32; 3], [f32; 3])>,
    bones: Vec<MeshBone>,
}

/// Skinned model template with bind-pose sections, skeleton, and animation sets.
pub struct ModelScene {
    pub key: String,
    pub parts: Vec<(usize, usize)>,
    pub skeleton: Arc<Skeleton>,
    pub sets: Vec<Arc<AnimSet>>,
    pub bounds: ([f32; 3], [f32; 3]),
}

/// Placed animated model instance.
#[derive(Clone, Debug)]
pub struct PlacedModel {
    pub model: usize,
    pub transform: Transform,
    pub motion: String,
    pub prop: bool,
}

/// Model moved by Jolt physics (`physics.rs`).
pub struct PhysicModel {
    pub parts: Vec<(usize, usize)>,
    pub skeleton: Option<Arc<Skeleton>>,
    pub sets: Vec<Arc<AnimSet>>,
    pub bounds: ([f32; 3], [f32; 3]),
    pub default_material: String,
    pub destroyable: Option<Arc<DestroyableConfig>>,
}

/// Placed physics prop or hanging lamp (`physics.rs`).
#[derive(Clone, Debug)]
pub struct PlacedPhysic {
    pub model: usize,
    pub transform: Transform,
    pub shell: Option<Arc<Shell>>,
    pub mass: f32,
    pub awake: bool,
    pub simulate: bool,
    pub lamp: Option<Box<HangingLampState>>,
    pub breakable: Option<BreakableSpawn>,
    pub pose: Option<Vec<Key>>,
    pub velocity: Vec3,
}

/// Placed lying inventory item (`items.rs`).
pub struct PlacedItem {
    pub physic: PlacedPhysic,
    pub section: String,
    pub spawn_key: String,
}

/// Static collider geometry for level cells and blocking props (`physics.rs`).
#[derive(Clone, Debug, PartialEq)]
pub enum StaticColliderShape {
    TriMesh {
        vertices: Vec<Vec3>,
        indices: Vec<[u32; 3]>,
    },
    Cuboid {
        half_extents: Vec3,
    },
}

impl StaticColliderShape {
    /// Local-space axis-aligned bounding box around `position` (unrotated).
    #[must_use]
    pub fn aabb_at(&self, position: Vec3) -> (Vec3, Vec3) {
        match self {
            Self::TriMesh { vertices, .. } => {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = Vec3::splat(f32::NEG_INFINITY);
                for &v in vertices {
                    let p = position + v;
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
                (lo, hi)
            }
            Self::Cuboid { half_extents } => (position - *half_extents, position + *half_extents),
        }
    }
}

/// Vertex bone indices and normalized weights for a skinned `.nmesh` section.
pub type Skin = (Vec<[u16; 4]>, Vec<[f32; 4]>);

const MAX_JOINTS: usize = 256;

/// Complete converted level ready to upload into Monorok's [`EngineAssetStore`]
/// and ECS [`monorok::ecs::World`].
pub struct LevelScene {
    pub name: String,
    pub meshes: Vec<RuntimeMeshAsset>,
    pub mesh_skins: Vec<Option<Skin>>,
    pub mesh_bounds: Vec<Option<(Vec3, Vec3)>>,
    pub images: Vec<CompressedTextureAsset>,
    pub looks: Vec<Look>,
    pub pieces: Vec<Piece>,
    pub premerged_chunks: Option<Vec<crate::level::MergedStaticChunk>>,
    pub hom: Option<Arc<HomMesh>>,
    pub models: Vec<ModelScene>,
    pub animated: Vec<PlacedModel>,
    pub physic_models: Vec<PhysicModel>,
    pub physic: Vec<PlacedPhysic>,
    pub items: Vec<PlacedItem>,
    pub zones: Vec<spawn::SpawnZone>,
    pub static_particles: Vec<StaticParticle>,
    pub sun: Vec3,
    pub lights: Vec<LevelLight>,
    pub grass: Option<GrassScene>,
    pub player_start: Option<(Vec3, f32)>,
    pub props: usize,
    pub colliders: Vec<(Transform, StaticColliderShape, Option<usize>)>,
    pub material_library: Option<Arc<GameMaterialLibrary>>,
    pub min: Vec3,
    pub max: Vec3,
    pub problems: Vec<String>,
}

impl LevelScene {
    fn empty() -> Self {
        Self {
            name: String::new(),
            meshes: Vec::new(),
            mesh_skins: Vec::new(),
            mesh_bounds: Vec::new(),
            images: Vec::new(),
            looks: Vec::new(),
            pieces: Vec::new(),
            premerged_chunks: None,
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

/// Standalone skinned model loaded at runtime (player hands, weapons, NPCs).
pub struct LoadedModel {
    pub meshes: Vec<RuntimeMeshAsset>,
    pub mesh_skins: Vec<Option<Skin>>,
    pub images: Vec<CompressedTextureAsset>,
    pub image_keys: Vec<String>,
    pub looks: Vec<Look>,
    pub model: ModelScene,
    pub problems: Vec<String>,
}

/// Standalone static `.nmesh` model loaded for `noolith.SpawnModel`.
pub struct LoadedStaticModel {
    pub key: String,
    pub meshes: Vec<RuntimeMeshAsset>,
    pub images: Vec<CompressedTextureAsset>,
    pub looks: Vec<Look>,
    pub parts: Vec<(usize, usize)>,
    pub triangles: usize,
    pub problems: Vec<String>,
}

/// Why a level couldn't be read at all.
#[derive(Debug)]
pub enum LoadError {
    Read(PathBuf, io::Error),
    Manifest(PathBuf, ManifestError),
    Empty(PathBuf),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Read(path, error) => write!(f, "cannot read {}: {error}", path.display()),
            LoadError::Manifest(path, error) => write!(f, "{}: {error}", path.display()),
            LoadError::Empty(path) => write!(
                f,
                "{}: none of the level's cells could be read",
                path.display()
            ),
        }
    }
}

impl std::error::Error for LoadError {}

/// One section of a `.nmesh` in Monorok's right-handed space, keeping only the
/// vertices referenced by that section.
#[derive(Debug, Default, PartialEq)]
pub struct Geometry {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub tangents: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
    pub skin: Option<Skin>,
}

impl Geometry {
    #[must_use]
    pub fn of_section(mesh: &Nmesh, section: &NmeshSection) -> Option<Geometry> {
        Geometry::of(mesh, section, false)
    }

    #[must_use]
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
                        let pos = space::position(vertex.position);
                        let nrm = space::direction(vertex.normal);
                        geometry.positions.push([pos.x, pos.y, pos.z]);
                        geometry.normals.push([nrm.x, nrm.y, nrm.z]);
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

    #[must_use]
    pub fn into_runtime_mesh(self) -> (RuntimeMeshAsset, Option<Skin>) {
        let deformable = self.skin.is_some();
        (
            RuntimeMeshAsset {
                positions: self.positions,
                normals: self.normals,
                uvs: self.uvs,
                indices: self.indices,
                deformable,
            },
            self.skin,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum ImageJobKind {
    SrgbAlbedo(String),
    LinearMask([String; 2]),
    XrayBump(String),
}

impl ImageJobKind {
    fn cache_key(&self) -> String {
        match self {
            Self::SrgbAlbedo(key) => key.clone(),
            Self::LinearMask(masks) => format!("mask:{}", masks[0]),
            Self::XrayBump(bump) => format!("bump:{bump}"),
        }
    }
}

fn is_hero_albedo_key(key: &str) -> bool {
    let norm = key.replace('\\', "/").to_ascii_lowercase();
    let rel = norm.strip_prefix("textures/").unwrap_or(&norm);
    [
        "detail/", "terrain/", "grnd/", "act/", "wpn/", "item/", "brick/", "crete/", "wood/",
        "mtl/", "ston/", "tile/", "roof/", "wall/", "prop/", "door/", "veh/", "trees/", "sign/",
        "decal/", "fbr/", "wind/", "glas/",
    ]
    .iter()
    .any(|prefix| rel.starts_with(prefix))
}

fn is_hero_bump_key(key: &str) -> bool {
    let norm = key.replace('\\', "/").to_ascii_lowercase();
    let rel = norm.strip_prefix("textures/").unwrap_or(&norm);
    [
        "brick/", "crete/", "wood/", "mtl/", "ston/", "wpn/", "act/", "grnd/", "door/",
    ]
    .iter()
    .any(|prefix| rel.starts_with(prefix))
}

struct Builder<'a> {
    root: &'a Path,
    texture_index: &'a TextureIndex,
    terrain_shaders: &'a TerrainShaders,
    scene: LevelScene,
    images: HashMap<ImageJobKind, usize>,
    image_jobs: Vec<(ImageJobKind, bool)>,
    image_keys: Vec<String>,
    looks: HashMap<String, usize>,
    missing_textures: Vec<String>,
    index: &'a ModelIndex,
    shared_indices: Option<&'a SharedModelIndices>,
    sets: AnimSets,
    models: HashMap<String, Option<usize>>,
}

struct ParsedStaticSection {
    mesh: RuntimeMeshAsset,
    bounds: Option<(Vec3, Vec3)>,
    material: MeshMaterial,
    terrain_uv_per_cm: Option<f32>,
}

struct ParsedStaticNmesh {
    bounds: Option<([f32; 3], [f32; 3])>,
    sections: Vec<ParsedStaticSection>,
}

/// Returns `true` for invisible X-Ray editor helper meshes (`prop_fake_*`),
/// fake DirectX 8 R1 baked drop-shadow cards (`effects\shadow`), static additive
/// glow cards (`Blend::Add` lightplanes, sun shafts, lamp halos), and fake
/// translucent fog sheets (`fx_volumefog*`).
fn is_untraced_additive_or_fog_card(material: &MeshMaterial) -> bool {
    let tex = material.textures.replace('\\', "/").to_ascii_lowercase();
    let shd = material.shader.replace('\\', "/").to_ascii_lowercase();
    if tex.contains("prop_fake_") || shd.contains("invisible") || shd == "effects/shadow" {
        return true;
    }
    if material.blend != BlendMode::Translucent {
        return false;
    }
    if material.flags & MATERIAL_ADDITIVE != 0 {
        return true;
    }
    tex.contains("fx_volumefog")
        || tex.contains("fx_gradient")
        || shd.contains("lightplanes")
        || shd.contains("volumefog")
}

fn parse_static_nmesh_file(path: &Path) -> Result<ParsedStaticNmesh, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mesh = read_nmesh(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let bounds = collision::bounds(&mesh);
    let mut sections = Vec::with_capacity(mesh.sections.len());
    for section in &mesh.sections {
        let Some(material) = mesh.materials.get(section.material_index as usize).cloned() else {
            continue;
        };
        if is_untraced_additive_or_fog_card(&material) {
            continue;
        }
        let Some(geometry) = Geometry::of_section(&mesh, section) else {
            continue;
        };
        let section_bounds = (!geometry.positions.is_empty()).then(|| {
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for &p in &geometry.positions {
                let v = Vec3::new(p[0], p[1], p[2]);
                lo = lo.min(v);
                hi = hi.max(v);
            }
            (lo, hi)
        });
        let terrain_uv_per_cm = materials::terrain_uv_per_cm(&mesh, section);
        let (rt_mesh, _) = geometry.into_runtime_mesh();
        sections.push(ParsedStaticSection {
            mesh: rt_mesh,
            bounds: section_bounds,
            material,
            terrain_uv_per_cm,
        });
    }
    Ok(ParsedStaticNmesh { bounds, sections })
}

pub(crate) fn parallel_decode_ui_textures(
    game_dir: &Path,
    keys: &[String],
) -> Vec<Option<(RuntimeTextureAsset, [u32; 2])>> {
    parallel_map(keys, |key, _| {
        let path = game_dir.join("textures").join(key).with_extension("ntex");
        textures::decode_ntex_file_with_orig_size(&path, textures::MAX_UI_TEXTURE_SIDE)
    })
}

pub(crate) fn parallel_read_compressed_srgb_files(
    paths: &[PathBuf],
    max_side: u32,
) -> Vec<Option<CompressedTextureAsset>> {
    parallel_map(paths, |path, _| {
        textures::read_ntex_file_compressed(path, true, max_side)
    })
}

fn parallel_map<T, R, F>(items: &[T], func: F) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T, usize) -> R + Sync,
{
    parallel_map_progress(items, "", &|_, _, _| {}, func)
}

fn parallel_map_progress<T, R, F>(
    items: &[T],
    stage: &str,
    progress: &dyn Fn(&str, usize, usize),
    func: F,
) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T, usize) -> R + Sync,
{
    let len = items.len();
    if len == 0 {
        return Vec::new();
    }
    if len <= 2 {
        return items
            .iter()
            .enumerate()
            .map(|(i, it)| {
                progress(stage, i, len);
                func(it, i)
            })
            .collect();
    }
    let workers = std::thread::available_parallelism()
        .map_or(4, std::num::NonZeroUsize::get)
        .clamp(2, 12)
        .min(len);
    let cursor = AtomicUsize::new(0);
    let completed = AtomicUsize::new(0);
    let slots: Vec<std::sync::Mutex<Option<R>>> =
        (0..len).map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 1..workers {
            scope.spawn(|| {
                loop {
                    let idx = cursor.fetch_add(1, Ordering::Relaxed);
                    if idx >= len {
                        break;
                    }
                    let val = func(&items[idx], idx);
                    if let Ok(mut guard) = slots[idx].lock() {
                        *guard = Some(val);
                    }
                    completed.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        loop {
            let idx = cursor.fetch_add(1, Ordering::Relaxed);
            if idx >= len {
                break;
            }
            let val = func(&items[idx], idx);
            if let Ok(mut guard) = slots[idx].lock() {
                *guard = Some(val);
            }
            let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
            progress(stage, done.min(len), len);
        }
    });
    slots
        .into_iter()
        .map(|m| {
            m.into_inner()
                .ok()
                .flatten()
                .expect("worker completed slot")
        })
        .collect()
}

impl Builder<'_> {
    fn enqueue_job(&mut self, kind: ImageJobKind, report: bool) -> Option<usize> {
        if let Some(&job_idx) = self.images.get(&kind) {
            if report {
                self.image_jobs[job_idx].1 = true;
            }
            return Some(job_idx);
        }
        let job_idx = self.image_jobs.len();
        self.image_jobs.push((kind.clone(), report));
        self.images.insert(kind, job_idx);
        Some(job_idx)
    }

    fn image(&mut self, key: &str, report: bool) -> Option<usize> {
        self.enqueue_job(ImageJobKind::SrgbAlbedo(key.to_owned()), report)
    }

    fn terrain_mask(&mut self, masks: [String; 2]) -> Option<usize> {
        self.enqueue_job(ImageJobKind::LinearMask(masks), false)
    }

    fn bump_image(&mut self, key: &str) -> Option<usize> {
        self.enqueue_job(ImageJobKind::XrayBump(key.to_owned()), false)
    }

    fn finish_images(&mut self) {
        if self.image_jobs.is_empty() {
            return;
        }
        let root = self.root;
        let jobs = std::mem::take(&mut self.image_jobs);
        let decoded: Vec<Option<CompressedTextureAsset>> =
            parallel_map(&jobs, |(kind, _), _| match kind {
                ImageJobKind::SrgbAlbedo(key) => {
                    let path = root.join(format!("{key}.ntex"));
                    let max_side = if is_hero_albedo_key(key) {
                        textures::MAX_BINDLESS_TEXTURE_SIDE
                    } else {
                        textures::MAX_HERO_TEXTURE_SIDE
                    };
                    textures::read_ntex_file_compressed(&path, true, max_side)
                }
                ImageJobKind::LinearMask(masks) => masks.iter().find_map(|key| {
                    let path = root.join(format!("{key}.ntex"));
                    textures::read_ntex_file_compressed(
                        &path,
                        false,
                        textures::MAX_HERO_TEXTURE_SIDE,
                    )
                }),
                ImageJobKind::XrayBump(bump) => {
                    let bump_side = if is_hero_bump_key(bump) {
                        textures::MAX_BINDLESS_BUMP_SIDE
                    } else {
                        textures::MAX_HERO_BUMP_SIDE
                    };
                    let bump_path = root.join(format!("{bump}.ntex"));
                    let bump_tex = textures::decode_ntex_file_linear_rgba8(&bump_path, bump_side)?;
                    let err_path = root.join(format!("{bump}#.ntex"));
                    let err_tex = textures::decode_ntex_file_linear_rgba8(&err_path, bump_side)?;
                    let base = textures::reconstruct_xray_normal_map(&bump_tex, Some(&err_tex));
                    Some(textures::build_normal_map_mip_asset(base))
                }
            });
        let mut remap: Vec<Option<usize>> = Vec::with_capacity(jobs.len());
        for ((kind, report), maybe_tex) in jobs.into_iter().zip(decoded) {
            let key = kind.cache_key();
            match maybe_tex {
                Some(tex) => {
                    let final_idx = self.scene.images.len();
                    self.scene.images.push(tex);
                    self.image_keys.push(key);
                    remap.push(Some(final_idx));
                }
                None => {
                    if report && !self.missing_textures.iter().any(|k| k == &key) {
                        self.missing_textures.push(key);
                    }
                    remap.push(None);
                }
            }
        }
        let remap_slot = |slot: Option<usize>| slot.and_then(|i| remap.get(i).copied().flatten());
        for look in &mut self.scene.looks {
            look.base = remap_slot(look.base);
            match &mut look.kind {
                LookKind::Surface { bump_normal, .. } => {
                    *bump_normal = remap_slot(*bump_normal);
                }
                LookKind::Terrain(terrain) => {
                    terrain.mask = remap_slot(terrain.mask);
                    for detail in &mut terrain.details {
                        *detail = remap_slot(*detail);
                    }
                }
                LookKind::Glass | LookKind::Water | LookKind::Wallmark => {}
            }
        }
        if let Some(ref mut grass) = self.scene.grass {
            for (_, tex_slot) in grass.objects.iter_mut().flatten() {
                *tex_slot = remap_slot(*tex_slot);
            }
        }
    }

    fn ingest_parsed_static(&mut self, parsed: Result<ParsedStaticNmesh, String>) -> Parts {
        let parsed = match parsed {
            Ok(p) => p,
            Err(problem) => {
                self.scene.problems.push(problem);
                return Parts::default();
            }
        };
        let mut parts = Parts {
            bounds: parsed.bounds,
            bones: Vec::new(),
            pieces: Vec::with_capacity(parsed.sections.len()),
        };
        for sec in parsed.sections {
            let look = self.look(&sec.material);
            if let LookKind::Terrain(terrain) = &mut self.scene.looks[look].kind
                && let Some(per_cm) = sec.terrain_uv_per_cm
            {
                terrain.uv_per_metre = per_cm * 100.0;
            }
            self.scene.meshes.push(sec.mesh);
            self.scene.mesh_skins.push(None);
            self.scene.mesh_bounds.push(sec.bounds);
            parts.pieces.push((self.scene.meshes.len() - 1, look));
        }
        parts
    }

    fn look(&mut self, material: &MeshMaterial) -> usize {
        let key = format!(
            "{}|{}|{}|{}",
            material.shader, material.textures, material.blend as u32, material.flags
        );
        if let Some(&index) = self.looks.get(&key) {
            return index;
        }
        let plan = materials::plan(material, self.texture_index, self.terrain_shaders, 1.0);
        let blend = Blend::of(material);
        let ground = plan.ground;
        let look = match plan.surface {
            Surface::Terrain(terrain) => {
                let base = plan.base.as_deref().and_then(|k| self.image(k, false));
                let mask = self.terrain_mask(terrain.masks);
                let details = [
                    self.image(&terrain.details[0], false),
                    self.image(&terrain.details[1], false),
                    self.image(&terrain.details[2], false),
                    self.image(&terrain.details[3], false),
                ];
                Look {
                    blend,
                    base,
                    kind: LookKind::Terrain(TerrainLook {
                        mask,
                        details,
                        detail_scale: terrain.detail_scale,
                        uv_per_metre: 0.0,
                    }),
                    ground,
                }
            }
            surface => {
                let base = plan.base.as_deref().and_then(|k| self.image(k, true));
                let bump_normal = plan.bump.as_deref().and_then(|k| self.bump_image(k));
                let kind = match surface {
                    Surface::Water => LookKind::Water,
                    Surface::Glass => LookKind::Glass,
                    Surface::Wallmark => LookKind::Wallmark,
                    Surface::Foliage => LookKind::Surface {
                        bump_normal,
                        foliage: true,
                    },
                    Surface::Plain | Surface::Terrain(_) => LookKind::Surface {
                        bump_normal,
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

    fn nmesh(&mut self, folder: &Path, file: &str) -> Parts {
        self.nmesh_as(folder, file, false)
    }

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
            if !skinned && is_untraced_additive_or_fog_card(material) {
                continue;
            }
            let look = self.look(material);
            if let LookKind::Terrain(terrain) = &mut self.scene.looks[look].kind
                && let Some(per_cm) = materials::terrain_uv_per_cm(&mesh, section)
            {
                terrain.uv_per_metre = per_cm * 100.0;
            }
            let section_bounds = (!geometry.positions.is_empty()).then(|| {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = Vec3::splat(f32::NEG_INFINITY);
                for &p in &geometry.positions {
                    let v = Vec3::new(p[0], p[1], p[2]);
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
                (lo, hi)
            });
            let (rt_mesh, skin) = geometry.into_runtime_mesh();
            self.scene.meshes.push(rt_mesh);
            self.scene.mesh_skins.push(skin);
            self.scene.mesh_bounds.push(section_bounds);
            parts.pieces.push((self.scene.meshes.len() - 1, look));
        }
        parts
    }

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

    fn skinned(&mut self, key: &str) -> Option<ModelScene> {
        let sets = match self.shared_indices {
            Some(shared) => shared.load_sets(self.root, key, &mut self.scene.problems),
            None => self
                .sets
                .load(self.root, self.index, key, &mut self.scene.problems),
        };
        let mut parts = self.nmesh_as(self.root, &format!("{key}.nmesh"), true);
        if parts.pieces.is_empty() && !key.starts_with("meshes/") {
            parts = self.nmesh_as(self.root, &format!("meshes/{key}.nmesh"), true);
        }
        (!parts.bones.is_empty() && !parts.pieces.is_empty()).then(|| ModelScene {
            key: key.to_owned(),
            parts: parts.pieces,
            skeleton: Arc::new(Skeleton::of(&parts.bones)),
            sets,
            bounds: parts.bounds.unwrap_or_default(),
        })
    }
}

type CachedAnimSlot = Arc<std::sync::OnceLock<Result<Arc<AnimSet>, String>>>;

/// Shared per-game index metadata and `.nanim` animation sets cached across
/// runtime model loads so worker threads never re-parse `textures.json`,
/// `models.json`, or `stalker_animation.nanim` (`20+ MB`) per stalker.
pub struct SharedModelIndices {
    pub texture_index: TextureIndex,
    pub terrain_shaders: TerrainShaders,
    pub model_index: ModelIndex,
    anim_cache: std::sync::Mutex<HashMap<String, CachedAnimSlot>>,
}

impl SharedModelIndices {
    #[must_use]
    pub fn read(root: &Path) -> Self {
        Self {
            texture_index: TextureIndex::read(root).unwrap_or_default(),
            terrain_shaders: TerrainShaders::read(root),
            model_index: ModelIndex::read(root),
            anim_cache: std::sync::Mutex::new(HashMap::new()),
        }
    }

    pub fn load_sets(
        &self,
        root: &Path,
        key: &str,
        problems: &mut Vec<String>,
    ) -> Vec<Arc<AnimSet>> {
        let set_keys = self.model_index.set_keys(key);
        let mut out = Vec::with_capacity(set_keys.len());
        for sk in set_keys {
            let cell = {
                let Ok(mut guard) = self.anim_cache.lock() else {
                    continue;
                };
                Arc::clone(
                    guard
                        .entry(sk.clone())
                        .or_insert_with(|| Arc::new(std::sync::OnceLock::new())),
                )
            };
            let res = cell.get_or_init(|| {
                let path = root.join(format!("{sk}.nanim"));
                let bytes = fs::read(&path).map_err(|err| format!("{}: {err}", path.display()))?;
                AnimSet::read(&bytes)
                    .map(Arc::new)
                    .map_err(|err| format!("{}: {err}", path.display()))
            });
            match res {
                Ok(arc) => out.push(Arc::clone(arc)),
                Err(err) => problems.push(err.clone()),
            }
        }
        out
    }
}

/// Loads one standalone skinned model using pre-loaded [`SharedModelIndices`].
pub fn load_model_with_indices(
    root: &Path,
    model: &str,
    indices: &SharedModelIndices,
) -> Result<LoadedModel, String> {
    let key = model_key(model);
    let mut builder = Builder {
        root,
        texture_index: &indices.texture_index,
        terrain_shaders: &indices.terrain_shaders,
        scene: LevelScene::empty(),
        images: HashMap::new(),
        image_jobs: Vec::new(),
        image_keys: Vec::new(),
        looks: HashMap::new(),
        missing_textures: Vec::new(),
        index: &indices.model_index,
        shared_indices: Some(indices),
        sets: AnimSets::default(),
        models: HashMap::new(),
    };
    let Some(model) = builder.skinned(&key) else {
        let mut problems = builder.scene.problems;
        problems.push(format!("{key} isn't a skinned model"));
        return Err(problems.join("; "));
    };
    builder.finish_images();
    let mut scene = builder.scene;
    if !builder.missing_textures.is_empty() {
        scene.problems.push(format!(
            "{key}: textures missing (drawn grey): {}",
            builder.missing_textures.join(", ")
        ));
    }
    Ok(LoadedModel {
        meshes: scene.meshes,
        mesh_skins: scene.mesh_skins,
        images: scene.images,
        image_keys: builder.image_keys,
        looks: scene.looks,
        model,
        problems: scene.problems,
    })
}

/// Loads one standalone skinned model of a converted game (`root`).
pub fn load_model(root: &Path, model: &str) -> Result<LoadedModel, String> {
    let indices = SharedModelIndices::read(root);
    load_model_with_indices(root, model, &indices)
}

/// Loads one standalone static `.nmesh` model for `noolith.SpawnModel`.
pub fn load_static_model(root: &Path, model: &str) -> Result<LoadedStaticModel, String> {
    let key = model_key(model);
    let mut problems = Vec::new();
    let texture_index = TextureIndex::read(root).unwrap_or_else(|problem| {
        problems.push(problem);
        TextureIndex::default()
    });
    let terrain_shaders = TerrainShaders::read(root);
    let model_index = ModelIndex::read(root);
    let mut builder = Builder {
        root,
        texture_index: &texture_index,
        terrain_shaders: &terrain_shaders,
        scene: LevelScene {
            problems,
            ..LevelScene::empty()
        },
        images: HashMap::new(),
        image_jobs: Vec::new(),
        image_keys: Vec::new(),
        looks: HashMap::new(),
        missing_textures: Vec::new(),
        index: &model_index,
        shared_indices: None,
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
    builder.finish_images();
    let triangles: usize = builder
        .scene
        .meshes
        .iter()
        .map(|m| m.indices.len() / 3)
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

/// Converts a static level [`CollisionCell`] into a counter-clockwise Monorok
/// [`StaticColliderShape::TriMesh`].
#[must_use]
pub fn cell_collider(cell: CollisionCell) -> Option<StaticColliderShape> {
    if cell.triangles.is_empty() {
        return None;
    }
    let vertices = cell.positions.into_iter().map(space::position).collect();
    let indices = cell
        .triangles
        .into_iter()
        .map(|[a, b, c]| [a, c, b])
        .collect();
    Some(StaticColliderShape::TriMesh { vertices, indices })
}

/// Builds a blocking prop's local centre and [`StaticColliderShape::Cuboid`]
/// from its `.nmesh` bounds (cm).
#[must_use]
pub fn prop_box(min: [f32; 3], max: [f32; 3]) -> (Vec3, StaticColliderShape) {
    let centre = space::position([0, 1, 2].map(|i| (min[i] + max[i]) / 2.0));
    let size = (space::position(max) - space::position(min)).abs();
    (
        centre,
        StaticColliderShape::Cuboid {
            half_extents: size * 0.5,
        },
    )
}

/// Resolves the level's downward sun direction in Monorok space.
#[must_use]
pub fn sun_direction(unreal: Option<[f32; 3]>) -> Vec3 {
    let fallback = Vec3::new(-0.4, -1.0, -0.3).normalize_or_zero();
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

/// Loads an entire converted level (`root/levels/<level>/level.json`) on a
/// worker thread.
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
    let terrain_shaders = TerrainShaders::read(root);
    let model_index = ModelIndex::read(root);
    let mut builder = Builder {
        root,
        texture_index: &texture_index,
        terrain_shaders: &terrain_shaders,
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
        image_jobs: Vec::new(),
        image_keys: Vec::new(),
        looks: HashMap::new(),
        missing_textures: Vec::new(),
        index: &model_index,
        shared_indices: None,
        sets: AnimSets::default(),
        models: HashMap::new(),
    };

    let cells = manifest.cells.len();
    progress("cells", 0, cells);
    let parsed_cells = parallel_map_progress(&manifest.cells, "cells", progress, |cell, _| {
        parse_static_nmesh_file(&folder.join(&cell.mesh))
    });
    for parsed in parsed_cells {
        for (mesh, look) in builder.ingest_parsed_static(parsed).pieces {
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

    let kinds = manifest.trees.len();
    progress("trees", 0, kinds);
    let parsed_trees: Vec<Option<Result<ParsedStaticNmesh, String>>> =
        parallel_map_progress(&manifest.trees, "trees", progress, |trees, _| {
            (!trees.instances.is_empty())
                .then(|| parse_static_nmesh_file(&folder.join(&trees.mesh)))
        });
    for (trees, maybe_parsed) in manifest.trees.iter().zip(parsed_trees) {
        let Some(parsed) = maybe_parsed else {
            continue;
        };
        let parts = builder.ingest_parsed_static(parsed).pieces;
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
        builder.scene.zones = spawn.zones.clone();

        let groups = spawn.props.len();
        for (done, group) in spawn.props.iter().enumerate() {
            progress("props", done, groups);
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
            let block = parts
                .bounds
                .filter(|&(bmin, bmax)| collision::prop_blocks(&group.model, bmin, bmax))
                .map(|(bmin, bmax)| prop_box(bmin, bmax));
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
                        transform.mul_transform(&Transform::from_position(*centre)),
                        collider.clone(),
                        None,
                    ));
                }
            }
        }

        let library = PhysicsLibrary::read(root);
        let mut models: HashMap<(&str, bool), usize> = HashMap::new();
        let mut shells: HashMap<(usize, String), Option<Arc<Shell>>> = HashMap::new();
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
            let bones = library.as_ref().and_then(|lib| lib.find(&physic.model));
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
                            builder.index,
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

    if let Some((model, motion)) = character {
        let key = model_key(model);
        match (builder.scene.player_start, builder.model(&key)) {
            (Some((ground, yaw)), Some(model)) => {
                let ahead = space::xray_direction([yaw.sin(), 0.0, yaw.cos()]);
                builder.scene.animated.push(PlacedModel {
                    model,
                    transform: space::transform_looking_to(ground + ahead * 3.0, -ahead, Vec3::Y),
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

    type ParsedCellColliders = Vec<(Option<usize>, StaticColliderShape)>;
    type SectorColKey = (Option<usize>, i32, i32);
    type TriMeshAccum = (Vec<Vec3>, Vec<[u32; 3]>);

    let library = read_library(root, &mut builder.scene.problems).map(Arc::new);
    let cells = manifest.collision.len();
    progress("collision", 0, cells);
    let lib_ref = library.as_deref();
    let parsed_cols: Vec<Result<ParsedCellColliders, String>> =
        parallel_map_progress(&manifest.collision, "collision", progress, |file, _| {
            CollisionCell::read_by_material(&folder.join(file), lib_ref).map(|groups| {
                groups
                    .into_iter()
                    .filter_map(|(material, cell)| cell_collider(cell).map(|col| (material, col)))
                    .collect()
            })
        });
    let mut merged_col_order: Vec<SectorColKey> = Vec::new();
    let mut merged_col_map: HashMap<SectorColKey, TriMeshAccum> = HashMap::new();
    for res in parsed_cols {
        match res {
            Ok(colliders) => {
                for (material, collider) in colliders {
                    match collider {
                        StaticColliderShape::TriMesh { vertices, indices } => {
                            let Some(&v0) = vertices.first() else {
                                continue;
                            };
                            let sx = (v0.x * (1.0 / 256.0)).floor() as i32;
                            let sz = (v0.z * (1.0 / 256.0)).floor() as i32;
                            let key = (material, sx, sz);
                            if !merged_col_map.contains_key(&key) {
                                merged_col_order.push(key);
                            }
                            let (dst_v, dst_i) = merged_col_map.entry(key).or_default();
                            let Ok(base) = u32::try_from(dst_v.len()) else {
                                continue;
                            };
                            let Ok(add) = u32::try_from(vertices.len()) else {
                                continue;
                            };
                            if base.checked_add(add).is_none() {
                                continue;
                            }
                            dst_v.extend(vertices);
                            dst_i.reserve(indices.len());
                            for [a, b, c] in indices {
                                dst_i.push([base + a, base + b, base + c]);
                            }
                        }
                        other => {
                            builder
                                .scene
                                .colliders
                                .push((Transform::IDENTITY, other, material));
                        }
                    }
                }
            }
            Err(problem) => builder.scene.problems.push(problem),
        }
    }
    for key in merged_col_order {
        if let Some((vertices, indices)) = merged_col_map.remove(&key)
            && !indices.is_empty()
        {
            builder.scene.colliders.push((
                Transform::IDENTITY,
                StaticColliderShape::TriMesh { vertices, indices },
                key.0,
            ));
        }
    }
    builder.scene.material_library = library;
    progress("collision", cells, cells);

    builder.scene.grass = builder.grass(&folder, level);
    let tex_count = builder.image_jobs.len();
    progress("textures", 0, tex_count);
    builder.finish_images();
    progress("textures", tex_count, tex_count);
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
    let mut canonical_look: Vec<usize> = Vec::with_capacity(builder.scene.looks.len());
    for (i, look) in builder.scene.looks.iter().enumerate() {
        let first = builder.scene.looks[..i]
            .iter()
            .position(|prev| prev == look)
            .unwrap_or(i);
        canonical_look.push(first);
    }
    let dedup_pieces: Vec<Piece> = builder
        .scene
        .pieces
        .iter()
        .map(|p| Piece {
            mesh: p.mesh,
            look: canonical_look.get(p.look).copied().unwrap_or(p.look),
            transform: p.transform,
            prop: p.prop,
        })
        .collect();
    builder.scene.premerged_chunks = Some(crate::level::merge_static_pieces(
        &dedup_pieces,
        &builder.scene.meshes,
        &builder.scene.mesh_bounds,
        &builder.scene.looks,
    ));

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
    use noolith_data::mesh::NmeshVertex;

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
        assert_eq!(second.indices, [0, 1, 2]);
        assert_eq!(second.positions.len(), 3);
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
        let (lo, hi) = collider.aabb_at(Vec3::ZERO);
        assert!((lo - Vec3::new(0.0, 1.0, -5.0)).length() < 1e-4);
        assert!((hi - Vec3::new(2.0, 1.0, -3.0)).length() < 1e-4);
        assert!(cell_collider(CollisionCell::default()).is_none());
    }

    #[test]
    fn a_props_box_is_round_its_model() {
        let (centre, collider) = prop_box([-20.0, -30.0, 0.0], [20.0, 30.0, 80.0]);
        assert!((centre - Vec3::new(0.0, 0.4, 0.0)).length() < 1e-5);
        let (lo, hi) = collider.aabb_at(centre);
        assert!((lo - Vec3::new(-0.3, 0.0, -0.2)).length() < 1e-4);
        assert!((hi - Vec3::new(0.3, 0.8, 0.2)).length() < 1e-4);
    }

    #[test]
    fn the_sun_shines_down() {
        assert_eq!(sun_direction(Some([0.0, 0.0, 1.0])), Vec3::NEG_Y);
        assert_eq!(sun_direction(Some([0.0, 0.0, -2.0])), Vec3::NEG_Y);
        assert!(sun_direction(None).y < 0.0);
        assert!(sun_direction(Some([0.0; 3])).y < 0.0);
    }
}
