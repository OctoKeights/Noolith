//! A converted level, read for Bevy: its cells' and trees' meshes, their
//! textures, and the sun. The level is read whole before the app starts, so a
//! level that can't be read is reported on the command line.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::Face;
use noolith_data::level::{ManifestError, read_level_manifest};
use noolith_data::mesh::{
    BlendMode, MATERIAL_ADDITIVE, MATERIAL_MODULATE, MATERIAL_TWO_SIDED, Mesh as Nmesh,
    MeshMaterial, NmeshSection, read_nmesh,
};
use noolith_data::texture::read_ntex;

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

/// What a piece of the level looks like: one of the scene's images, and how
/// it blends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    pub texture: Option<usize>,
    pub blend: Blend,
    pub two_sided: bool,
}

impl Look {
    /// The look as a Bevy material, with the scene's images as handles.
    pub fn material(&self, images: &[Handle<Image>]) -> StandardMaterial {
        // Alpha-tested leaves and fences are seen from both sides.
        let two_sided = self.two_sided || self.blend == Blend::Mask;
        let texture = self.texture.and_then(|index| images.get(index)).cloned();
        StandardMaterial {
            base_color: if texture.is_some() {
                Color::WHITE
            } else {
                Color::srgb(0.5, 0.5, 0.5)
            },
            base_color_texture: texture,
            // X-Ray's surfaces are mostly matt.
            perceptual_roughness: 0.9,
            reflectance: 0.3,
            alpha_mode: match self.blend {
                Blend::Opaque => AlphaMode::Opaque,
                Blend::Mask => AlphaMode::Mask(0.5),
                Blend::Alpha => AlphaMode::Blend,
                Blend::Add => AlphaMode::Add,
                Blend::Multiply => AlphaMode::Multiply,
            },
            double_sided: two_sided,
            cull_mode: if two_sided { None } else { Some(Face::Back) },
            ..default()
        }
    }

    /// Whether Solari traces rays against it. Its materials have no alpha, so
    /// an alpha-tested or see-through piece would block light as a solid
    /// card: those are drawn, and lit, but cast no shadows yet.
    pub fn traced(&self) -> bool {
        self.blend == Blend::Opaque
    }
}

/// One mesh of the scene drawn with one look, where it stands.
#[derive(Clone, Debug)]
pub struct Piece {
    pub mesh: usize,
    pub look: usize,
    pub transform: Transform,
}

/// A level, read and converted to Bevy's space.
pub struct LevelScene {
    pub name: String,
    pub meshes: Vec<Mesh>,
    pub images: Vec<Image>,
    pub looks: Vec<Look>,
    pub pieces: Vec<Piece>,
    /// The way the sunlight goes, downwards.
    pub sun: Vec3,
    /// The corners of the cells' bounds.
    pub min: Vec3,
    pub max: Vec3,
    /// What couldn't be read (meshes and textures left out), for the log.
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

/// The key a material's texture is kept under, from the material's list of
/// textures: the first, in lower case, with forward slashes and without an
/// extension, under "textures/" unless it is a level's. As
/// `UNoolithAssetSubsystem::NormalizeTexturePath`, on the first entry that
/// `ParseIntoArray` keeps.
pub fn texture_key(textures: &str) -> Option<String> {
    let first = textures.split(',').find(|entry| !entry.is_empty())?;
    let lower = first.to_lowercase().replace('\\', "/");
    let mut path = lower.trim().trim_start_matches('/');
    // fix_texture_name: X-Ray drops these extensions.
    for extension in [".dds", ".tga", ".bmp", ".ogm", ".ntex"] {
        if let Some(stem) = path.strip_suffix(extension) {
            path = stem;
            break;
        }
    }
    if path.is_empty() {
        return None;
    }
    if path.starts_with("textures/") || path.starts_with("levels/") {
        Some(path.to_owned())
    } else {
        Some(format!("textures/{path}"))
    }
}

/// One section of a .nmesh in Bevy's space, with only the vertices it uses.
#[derive(Debug, Default, PartialEq)]
pub struct Geometry {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub tangents: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl Geometry {
    /// A section's triangles, wound counter-clockwise for Bevy (the .nmesh
    /// keeps X-Ray's clockwise order). `None` if it has no whole triangle, or
    /// indices outside the mesh.
    pub fn of_section(mesh: &Nmesh, section: &NmeshSection) -> Option<Geometry> {
        let first = section.first_index as usize;
        let indices = mesh
            .indices
            .get(first..first.checked_add(section.index_count as usize)?)?;
        let (triangles, _) = indices.as_chunks::<3>();
        if triangles.is_empty() {
            return None;
        }
        let mut geometry = Geometry::default();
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
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, self.tangents)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// The scene as it is built up: meshes, and the images and looks they share.
struct Builder<'a> {
    root: &'a Path,
    scene: LevelScene,
    images: HashMap<String, Option<usize>>,
    looks: HashMap<Look, usize>,
    missing_textures: Vec<String>,
}

impl Builder<'_> {
    /// The scene's image for a texture key, read the first time it is asked
    /// for. `None` if it isn't in the converted data, or can't be drawn.
    fn image(&mut self, key: &str) -> Option<usize> {
        if let Some(&index) = self.images.get(key) {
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
                self.missing_textures.push(key.to_owned());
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

    fn look(&mut self, material: &MeshMaterial) -> usize {
        let texture = texture_key(&material.textures).and_then(|key| self.image(&key));
        let look = Look {
            texture,
            blend: Blend::of(material),
            two_sided: material.flags & MATERIAL_TWO_SIDED != 0,
        };
        *self.looks.entry(look).or_insert_with(|| {
            self.scene.looks.push(look);
            self.scene.looks.len() - 1
        })
    }

    /// A .nmesh of the level's folder, a mesh and look for each of its
    /// sections. Empty, with the problem noted, if it can't be read.
    fn nmesh(&mut self, folder: &Path, file: &str) -> Vec<(usize, usize)> {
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
                return Vec::new();
            }
        };
        let mut parts = Vec::new();
        for section in &mesh.sections {
            let Some(geometry) = Geometry::of_section(&mesh, section) else {
                continue;
            };
            let Some(material) = mesh.materials.get(section.material_index as usize) else {
                continue;
            };
            let look = self.look(material);
            self.scene.meshes.push(geometry.into_mesh());
            parts.push((self.scene.meshes.len() - 1, look));
        }
        parts
    }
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
/// whole: every cell, and every tree where it stands. The collision cells are
/// left out: nothing walks yet.
///
/// `progress` hears of each stage ("cells", "trees") with the items done and
/// how many there are.
pub fn load(
    root: &Path,
    level: &str,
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

    let mut builder = Builder {
        root,
        scene: LevelScene {
            name: manifest.name.clone(),
            meshes: Vec::new(),
            images: Vec::new(),
            looks: Vec::new(),
            pieces: Vec::new(),
            sun: sun_direction(sun),
            min,
            max,
            problems: Vec::new(),
        },
        images: HashMap::new(),
        looks: HashMap::new(),
        missing_textures: Vec::new(),
    };

    // The cells' vertices are where they stand in the level.
    let cells = manifest.cells.len();
    for (done, cell) in manifest.cells.iter().enumerate() {
        progress("cells", done, cells);
        for (mesh, look) in builder.nmesh(&folder, &cell.mesh) {
            builder.scene.pieces.push(Piece {
                mesh,
                look,
                transform: Transform::IDENTITY,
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
        let parts = builder.nmesh(&folder, &trees.mesh);
        for instance in &trees.instances {
            let transform = space::instance(instance);
            for &(mesh, look) in &parts {
                builder.scene.pieces.push(Piece {
                    mesh,
                    look,
                    transform,
                });
            }
        }
    }

    progress("trees", kinds, kinds);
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

    #[test]
    fn texture_keys_as_unreal_has_them() {
        assert_eq!(
            texture_key("Wood\\Wood_Board1,levels\\zaton\\lmap#1_1").as_deref(),
            Some("textures/wood/wood_board1")
        );
        assert_eq!(
            texture_key(",levels/l11_hospital/terrain/terrain_dry_gully_1.dds").as_deref(),
            Some("levels/l11_hospital/terrain/terrain_dry_gully_1")
        );
        assert_eq!(
            texture_key(" /textures/act/act_body.ntex").as_deref(),
            Some("textures/act/act_body")
        );
        assert_eq!(texture_key(""), None);
    }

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
    fn the_sun_shines_down() {
        assert_eq!(sun_direction(Some([0.0, 0.0, 1.0])), Vec3::NEG_Y);
        assert_eq!(sun_direction(Some([0.0, 0.0, -2.0])), Vec3::NEG_Y);
        assert!(sun_direction(None).y < 0.0);
        assert!(sun_direction(Some([0.0; 3])).y < 0.0);
    }
}
