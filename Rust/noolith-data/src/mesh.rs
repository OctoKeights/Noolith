//! Meshes in Noolith's own representation, and the .nmesh file the Unreal
//! loader reads. The port of `Converter/NoolithData/src/Mesh.cpp`.
//!
//! All geometry here is already in Unreal space: centimetres, X forward, Y
//! right and Z up (left-handed, like X-Ray, so triangle winding is unchanged).
//! Please use `to_unreal` on X-Ray data.
//!
//! The .nmesh layout is little-endian. `write_nmesh`, `read_nmesh` and the C++
//! writer (`Converter/NoolithData/src/Mesh.cpp`) have the same layout, so
//! please keep the three in sync and bump `NMESH_VERSION` on any change.
//!
//! ```text
//! NmeshHeader                  64 bytes
//! NmeshVertex[vertexCount]     60 bytes each
//! NmeshSkin[vertexCount]       12 bytes each, only if NMESH_FLAG_SKINNED
//! u32 indices[indexCount]      triangle list in X-Ray (Direct3D) winding;
//!                              the Unreal loader reverses it
//! NmeshSection[sectionCount]   12 bytes each
//! materials[materialCount]     str shader, str textures, u32 blend,
//!                              u32 flags
//! bones[boneCount]             str name, i32 parent, f32 pos[3],
//!                              f32 rot[4] (x,y,z,w)
//! strings: u16 byte length + bytes
//! ```

use crate::chunks::{ByteReader, ReadError};
use crate::text::{format_g, from_game_bytes, lower, to_game_bytes};
use std::collections::BTreeMap;
use std::fmt::{self, Write};

/// "NMSH".
pub const NMESH_MAGIC: u32 = 0x4853_4D4E;
pub const NMESH_VERSION: u32 = 1;
pub const NMESH_FLAG_SKINNED: u32 = 1 << 0;
/// uv1 holds lightmap coordinates.
pub const NMESH_FLAG_LIGHTMAP_UV: u32 = 1 << 1;
pub const NMESH_FLAG_VERTEX_COLOR: u32 = 1 << 2;
pub const NMESH_FLAG_COLLISION_ONLY: u32 = 1 << 3;

pub const NMESH_HEADER_SIZE: usize = 64;
pub const NMESH_VERTEX_SIZE: usize = 60;
pub const NMESH_SKIN_SIZE: usize = 12;
pub const NMESH_SECTION_SIZE: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Turns X-Ray (metres, X right, Y up, Z forward) into Unreal (centimetres, X
/// forward, Y right, Z up).
pub fn to_unreal(x: f32, y: f32, z: f32) -> Vec3 {
    to_unreal_scaled(x, y, z, 100.0)
}

pub fn to_unreal_scaled(x: f32, y: f32, z: f32, scale: f32) -> Vec3 {
    Vec3 {
        x: z * scale,
        y: x * scale,
        z: y * scale,
    }
}

pub fn to_unreal_dir(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x: z, y: x, z: y }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NmeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// xyz, with the binormal sign in w.
    pub tangent: [f32; 4],
    pub uv0: [f32; 2],
    /// The lightmap UV for level geometry, or else a copy of uv0.
    pub uv1: [f32; 2],
    /// RGBA. For level geometry, RGB is the light and A the sun and hemi.
    pub color: [u8; 4],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NmeshSkin {
    pub bones: [u16; 4],
    /// They sum to 255.
    pub weights: [u8; 4],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NmeshSection {
    pub first_index: u32,
    pub index_count: u32,
    pub material_index: u32,
}

/// The blend modes the Unreal side has base materials for. It treats every
/// value above 2 as 2, and keeps only Opaque and Masked meshes in Nanite.
/// Additive and multiplying shaders are Translucent, with `MATERIAL_ADDITIVE`
/// and `MATERIAL_MODULATE` saying how X-Ray really blends them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlendMode {
    #[default]
    Opaque = 0,
    /// Alpha test.
    Masked = 1,
    /// Alpha blend (glass, water), and the additive and multiplying shaders.
    Translucent = 2,
}

pub const MATERIAL_TWO_SIDED: u32 = 1 << 0;
/// X-Ray adds it to the frame (`D3DBLEND_ONE` or `SRCALPHA`, `ONE`): glows,
/// light shafts.
pub const MATERIAL_ADDITIVE: u32 = 1 << 1;
/// X-Ray multiplies the frame by it (`D3DBLEND_DESTCOLOR`, ...): wallmarks,
/// shadows.
pub const MATERIAL_MODULATE: u32 = 1 << 2;

/// How an X-Ray shader blends: a blend mode plus `MATERIAL_ADDITIVE` or
/// `MATERIAL_MODULATE`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShaderBlend {
    pub blend: BlendMode,
    pub flags: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshMaterial {
    /// The X-Ray shader, such as "models\model" or "def_shaders\def_aref".
    pub shader: String,
    /// Texture keys, comma-separated, such as
    /// "textures/wood/wood_board1,levels/zaton/lmap#1_1".
    pub textures: String,
    pub blend: BlendMode,
    pub flags: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeshBone {
    pub name: String,
    pub parent: i32,
    /// Parent-local, in Unreal space.
    pub position: [f32; 3],
    /// A parent-local quaternion (x, y, z, w), in Unreal space.
    pub rotation: [f32; 4],
}

impl Default for MeshBone {
    fn default() -> MeshBone {
        MeshBone {
            name: String::new(),
            parent: -1,
            position: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<NmeshVertex>,
    /// Empty, or one per vertex.
    pub skin: Vec<NmeshSkin>,
    pub indices: Vec<u32>,
    pub sections: Vec<NmeshSection>,
    pub materials: Vec<MeshMaterial>,
    pub bones: Vec<MeshBone>,
    pub flags: u32,
}

impl Mesh {
    /// Returns the index of an existing identical material, or of a new one.
    pub fn add_material(&mut self, material: &MeshMaterial) -> u32 {
        if let Some(index) = self.materials.iter().position(|m| m == material) {
            return index as u32;
        }
        self.materials.push(material.clone());
        (self.materials.len() - 1) as u32
    }

    /// Appends geometry from another mesh, merging materials.
    pub fn append(&mut self, other: &Mesh) {
        let vertex_base = self.vertices.len() as u32;
        let index_base = self.indices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        if !other.skin.is_empty() || !self.skin.is_empty() {
            let unskinned = NmeshSkin {
                bones: [0; 4],
                weights: [255, 0, 0, 0],
            };
            self.skin.resize(vertex_base as usize, unskinned);
            if other.skin.is_empty() {
                self.skin.resize(self.vertices.len(), unskinned);
            } else {
                self.skin.extend_from_slice(&other.skin);
            }
        }
        self.indices
            .extend(other.indices.iter().map(|i| i.wrapping_add(vertex_base)));
        for s in &other.sections {
            let material = other
                .materials
                .get(s.material_index as usize)
                .cloned()
                .unwrap_or_default();
            let material_index = self.add_material(&material);
            self.sections.push(NmeshSection {
                first_index: s.first_index.wrapping_add(index_base),
                index_count: s.index_count,
                material_index,
            });
        }
        self.flags |= other.flags;
    }

    /// Merges sections that share a material (after `append`), so that each
    /// material is drawn once.
    pub fn merge_sections(&mut self) {
        let mut by_material: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for s in &self.sections {
            let first = (s.first_index as usize).min(self.indices.len());
            let end = first
                .saturating_add(s.index_count as usize)
                .min(self.indices.len());
            by_material
                .entry(s.material_index)
                .or_default()
                .extend_from_slice(&self.indices[first..end]);
        }
        self.indices.clear();
        self.sections.clear();
        for (material, indices) in by_material {
            self.sections.push(NmeshSection {
                first_index: self.indices.len() as u32,
                index_count: indices.len() as u32,
                material_index: material,
            });
            self.indices.extend(indices);
        }
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(v: &mut [f32; 3]) {
    let length = dot(*v, *v).sqrt();
    if length > 1e-12 {
        for component in v {
            *component /= length;
        }
    }
}

/// Computes per-vertex tangents from positions, normals and uv0, for data
/// without tangents.
pub fn compute_tangents(mesh: &mut Mesh) {
    let count = mesh.vertices.len();
    // The tangents and bitangents of the triangles each vertex is in, summed.
    let mut tangents = vec![[0.0f32; 3]; count];
    let mut bitangents = vec![[0.0f32; 3]; count];
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let i = triangle.map(|index| index as usize);
        if i.iter().any(|&index| index >= count) {
            continue;
        }
        let [a, b, c] = i.map(|index| mesh.vertices[index]);
        let e1 = sub(b.position, a.position);
        let e2 = sub(c.position, a.position);
        let (du1, dv1) = (b.uv0[0] - a.uv0[0], b.uv0[1] - a.uv0[1]);
        let (du2, dv2) = (c.uv0[0] - a.uv0[0], c.uv0[1] - a.uv0[1]);
        let det = du1 * dv2 - du2 * dv1;
        if det.abs() < 1e-12 {
            continue;
        }
        let r = 1.0 / det;
        for k in 0..3 {
            let tk = (e1[k] * dv2 - e2[k] * dv1) * r;
            let bk = (e2[k] * du1 - e1[k] * du2) * r;
            for v in i {
                tangents[v][k] += tk;
                bitangents[v][k] += bk;
            }
        }
    }
    for ((vertex, mut t), bitangent) in mesh.vertices.iter_mut().zip(tangents).zip(bitangents) {
        let n = vertex.normal;
        // Gram-Schmidt against the normal.
        let d = dot(n, t);
        for k in 0..3 {
            t[k] -= n[k] * d;
        }
        if dot(t, t) < 1e-12 {
            // Any vector perpendicular to the normal.
            let flat = n[2].abs() < 0.9;
            let up = [
                if flat { 0.0 } else { 1.0 },
                0.0,
                if flat { 1.0 } else { 0.0 },
            ];
            t = cross(up, n);
        }
        normalize(&mut t);
        let sign = if dot(cross(n, t), bitangent) < 0.0 {
            -1.0
        } else {
            1.0
        };
        vertex.tangent = [t[0], t[1], t[2], sign];
    }
}

/// Returns the bounding box of all vertices: `(min, max)`.
pub fn compute_bounds(mesh: &Mesh) -> ([f32; 3], [f32; 3]) {
    let empty = mesh.vertices.is_empty();
    let mut min = [if empty { 0.0 } else { f32::MAX }; 3];
    let mut max = [if empty { 0.0 } else { f32::MIN }; 3];
    for v in &mesh.vertices {
        for k in 0..3 {
            if v.position[k] < min[k] {
                min[k] = v.position[k];
            }
            if max[k] < v.position[k] {
                max[k] = v.position[k];
            }
        }
    }
    (min, max)
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_floats(out: &mut Vec<u8>, values: &[f32]) {
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
}

/// Writes a string as the converter's files hold it: a u16 byte length, then
/// the bytes.
pub(crate) fn put_string(out: &mut Vec<u8>, text: &str) {
    let bytes = to_game_bytes(text);
    let length = bytes.len().min(65535);
    out.extend_from_slice(&(length as u16).to_le_bytes());
    out.extend_from_slice(&bytes[..length]);
}

impl NmeshVertex {
    /// Writes the vertex as .nmesh holds it: position, normal, tangent, uv0, uv1
    /// and colour.
    fn put(&self, out: &mut Vec<u8>) {
        put_floats(out, &self.position);
        put_floats(out, &self.normal);
        put_floats(out, &self.tangent);
        put_floats(out, &self.uv0);
        put_floats(out, &self.uv1);
        out.extend_from_slice(&self.color);
    }
}

impl NmeshSkin {
    /// Writes the four bone indices, then the four weights.
    fn put(&self, out: &mut Vec<u8>) {
        for bone in self.bones {
            out.extend_from_slice(&bone.to_le_bytes());
        }
        out.extend_from_slice(&self.weights);
    }
}

impl NmeshSection {
    fn put(&self, out: &mut Vec<u8>) {
        for value in [self.first_index, self.index_count, self.material_index] {
            put_u32(out, value);
        }
    }
}

impl MeshMaterial {
    fn put(&self, out: &mut Vec<u8>) {
        put_string(out, &self.shader);
        put_string(out, &self.textures);
        put_u32(out, self.blend as u32);
        put_u32(out, self.flags);
    }
}

impl MeshBone {
    fn put(&self, out: &mut Vec<u8>) {
        put_string(out, &self.name);
        out.extend_from_slice(&self.parent.to_le_bytes());
        put_floats(out, &self.position);
        put_floats(out, &self.rotation);
    }
}

/// Writes the .nmesh header: the magic, version, flags and counts, the bounds
/// and 8 reserved bytes.
fn put_nmesh_header(out: &mut Vec<u8>, mesh: &Mesh, flags: u32) {
    for value in [
        NMESH_MAGIC,
        NMESH_VERSION,
        flags,
        mesh.vertices.len() as u32,
        mesh.indices.len() as u32,
        mesh.sections.len() as u32,
        mesh.materials.len() as u32,
        mesh.bones.len() as u32,
    ] {
        put_u32(out, value);
    }
    let (bounds_min, bounds_max) = compute_bounds(mesh);
    put_floats(out, &bounds_min);
    put_floats(out, &bounds_max);
    out.extend_from_slice(&[0u8; 8]);
}

/// Returns the mesh as a .nmesh file: the header, then the vertices, the skin
/// (if the mesh has one), the indices, the sections, the materials and the
/// bones.
pub fn write_nmesh(mesh: &Mesh) -> Vec<u8> {
    let skinned = !mesh.skin.is_empty();
    let flags = mesh.flags | if skinned { NMESH_FLAG_SKINNED } else { 0 };
    let mut out = Vec::with_capacity(
        NMESH_HEADER_SIZE
            + mesh.vertices.len() * (NMESH_VERTEX_SIZE + NMESH_SKIN_SIZE)
            + mesh.indices.len() * 4,
    );
    put_nmesh_header(&mut out, mesh, flags);
    for vertex in &mesh.vertices {
        vertex.put(&mut out);
    }
    if skinned {
        for skin in &mesh.skin {
            skin.put(&mut out);
        }
    }
    for &index in &mesh.indices {
        put_u32(&mut out, index);
    }
    for section in &mesh.sections {
        section.put(&mut out);
    }
    for material in &mesh.materials {
        material.put(&mut out);
    }
    for bone in &mesh.bones {
        bone.put(&mut out);
    }
    out
}

/// Why a .nmesh file could not be read. The messages are the Unreal loader's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NmeshError {
    /// The file is shorter than a header, or doesn't start with "NMSH".
    NotNmesh,
    /// A version this reader doesn't know: the version.
    OtherVersion(u32),
    /// More vertices, indices or sections than a converted mesh has.
    TooLarge,
    /// The file ends before what its header says it holds.
    Truncated,
    /// A section reaches past the indices, or names a material that isn't
    /// there.
    SectionOutOfRange,
    /// An index past the vertices.
    IndexOutOfRange,
}

impl fmt::Display for NmeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NmeshError::NotNmesh => f.write_str("not a .nmesh file"),
            NmeshError::OtherVersion(version) => write!(
                f,
                "unsupported .nmesh version {version} (expected {NMESH_VERSION}); reconvert the game data"
            ),
            NmeshError::TooLarge => f.write_str("unreasonable mesh size"),
            NmeshError::Truncated => f.write_str("truncated .nmesh file"),
            NmeshError::SectionOutOfRange => f.write_str("section out of range"),
            NmeshError::IndexOutOfRange => f.write_str("index out of range"),
        }
    }
}

impl std::error::Error for NmeshError {}

impl From<ReadError> for NmeshError {
    fn from(_: ReadError) -> Self {
        NmeshError::Truncated
    }
}

impl BlendMode {
    /// The blend mode a .nmesh file's number stands for. As in the Unreal
    /// loader, every value above 2 is Translucent.
    pub fn from_u32(value: u32) -> BlendMode {
        match value {
            0 => BlendMode::Opaque,
            1 => BlendMode::Masked,
            _ => BlendMode::Translucent,
        }
    }
}

/// Reads a string as `put_string` writes it.
fn read_string(r: &mut ByteReader) -> Result<String, ReadError> {
    let length = r.u16()?;
    Ok(from_game_bytes(r.read(usize::from(length))?))
}

impl NmeshVertex {
    fn read(r: &mut ByteReader) -> Result<NmeshVertex, ReadError> {
        Ok(NmeshVertex {
            position: r.get()?,
            normal: r.get()?,
            tangent: r.get()?,
            uv0: r.get()?,
            uv1: r.get()?,
            color: r.get()?,
        })
    }
}

impl NmeshSkin {
    fn read(r: &mut ByteReader) -> Result<NmeshSkin, ReadError> {
        Ok(NmeshSkin {
            bones: r.get()?,
            weights: r.get()?,
        })
    }
}

impl NmeshSection {
    fn read(r: &mut ByteReader) -> Result<NmeshSection, ReadError> {
        Ok(NmeshSection {
            first_index: r.u32()?,
            index_count: r.u32()?,
            material_index: r.u32()?,
        })
    }
}

impl MeshMaterial {
    fn read(r: &mut ByteReader) -> Result<MeshMaterial, ReadError> {
        Ok(MeshMaterial {
            shader: read_string(r)?,
            textures: read_string(r)?,
            blend: BlendMode::from_u32(r.u32()?),
            flags: r.u32()?,
        })
    }
}

impl MeshBone {
    fn read(r: &mut ByteReader) -> Result<MeshBone, ReadError> {
        Ok(MeshBone {
            name: read_string(r)?,
            parent: r.get()?,
            position: r.get()?,
            rotation: r.get()?,
        })
    }
}

/// Reads `count` items of `size` bytes each, failing before it allocates if
/// the file is too short for them.
fn read_items<'a, T>(
    r: &mut ByteReader<'a>,
    count: u32,
    size: usize,
    read: impl Fn(&mut ByteReader<'a>) -> Result<T, ReadError>,
) -> Result<Vec<T>, NmeshError> {
    r.need_items(count as usize, size)?;
    (0..count).map(|_| Ok(read(r)?)).collect()
}

/// Reads a .nmesh file as `write_nmesh` writes it, checking it as Unreal's
/// loader did (`FNoolithMeshData::Parse`, NoolithMeshLoader.cpp on the
/// `unreal-last` branch).
///
/// The triangles keep the file's order, X-Ray's (Direct3D front faces,
/// clockwise): each front end turns them into its own. The bounds in the
/// header aren't kept: `compute_bounds` gives them from the vertices.
pub fn read_nmesh(bytes: &[u8]) -> Result<Mesh, NmeshError> {
    if bytes.len() < NMESH_HEADER_SIZE {
        return Err(NmeshError::NotNmesh);
    }
    let mut r = ByteReader::new(bytes);
    let [
        magic,
        version,
        flags,
        vertex_count,
        index_count,
        section_count,
        material_count,
        bone_count,
    ] = r.get::<[u32; 8]>()?;
    if magic != NMESH_MAGIC {
        return Err(NmeshError::NotNmesh);
    }
    if version != NMESH_VERSION {
        return Err(NmeshError::OtherVersion(version));
    }
    if vertex_count > 50_000_000 || index_count > 150_000_000 || section_count > 65_536 {
        return Err(NmeshError::TooLarge);
    }
    // The bounds and the reserved words.
    r.skip(NMESH_HEADER_SIZE - 8 * 4)?;
    let vertices = read_items(&mut r, vertex_count, NMESH_VERTEX_SIZE, NmeshVertex::read)?;
    let skin = if flags & NMESH_FLAG_SKINNED != 0 {
        read_items(&mut r, vertex_count, NMESH_SKIN_SIZE, NmeshSkin::read)?
    } else {
        Vec::new()
    };
    let indices = read_items(&mut r, index_count, 4, ByteReader::u32)?;
    let sections = read_items(
        &mut r,
        section_count,
        NMESH_SECTION_SIZE,
        NmeshSection::read,
    )?;
    // Materials and bones have strings, so the least each can be.
    let materials = read_items(&mut r, material_count, 12, MeshMaterial::read)?;
    let bones = read_items(&mut r, bone_count, 34, MeshBone::read)?;
    let material_limit = materials.len().max(1);
    for section in &sections {
        let end = u64::from(section.first_index) + u64::from(section.index_count);
        if end > indices.len() as u64 || section.material_index as usize >= material_limit {
            return Err(NmeshError::SectionOutOfRange);
        }
    }
    if indices
        .iter()
        .any(|&index| index as usize >= vertices.len())
    {
        return Err(NmeshError::IndexOutOfRange);
    }
    Ok(Mesh {
        vertices,
        skin,
        indices,
        sections,
        materials,
        bones,
        flags,
    })
}

const OPAQUE: BlendMode = BlendMode::Opaque;
const MASKED: BlendMode = BlendMode::Masked;
const TRANSLUCENT: BlendMode = BlendMode::Translucent;

/// The games' shaders (shaders.xr), by blender class and its blend setting:
/// - `CBlender_default_aref` and `CBlender_Vertex_aref` ("Alpha-blend": off is
///   alpha test, on is blend).
/// - `CBlender_Tree` and `CBlender_Detail_Still` (R2 draws them alpha-tested:
///   `uber_deffer` with aref).
/// - `CBlender_LmEbB` and `CBlender_Model_EbB` ("Alpha-Blend": on is blend, off
///   is alpha masking the reflection).
/// - `CBlender_Model` ("Use alpha-channel" is alpha blend; model_aref's alpha
///   ref 128 is a cut-out).
/// - `CBlender_Screen_SET` and `CBlender_Particle` ("Blending": SET, BLEND,
///   ADD, MUL, MUL_2X, ALPHA-ADD, ...).
/// - R2 scripts (gamedata\shaders\r2\*.s) that replace a blender: the light
///   planes are added (blend.srcalpha, blend.one), and water is the reflective
///   water shader.
const KNOWN_SHADERS: &[(&str, BlendMode, u32)] = &[
    ("default", OPAQUE, 0),
    ("default_hm", OPAQUE, 0),
    ("default_pn", OPAQUE, 0),
    ("default_pn_hm", OPAQUE, 0),
    ("selflight", OPAQUE, 0),
    ("def_shaders\\def_vertex", OPAQUE, 0),
    ("def_shaders\\def_vertex_hm", OPAQUE, 0),
    ("def_shaders\\def_vertex_pn", OPAQUE, 0),
    ("def_shaders\\def_vertex_pn_hm", OPAQUE, 0),
    ("def_shaders\\def_aref", MASKED, 0),
    ("def_shaders\\def_aref_v", MASKED, 0),
    ("def_shaders\\def_trans", TRANSLUCENT, 0),
    ("def_shaders\\def_trans_v", TRANSLUCENT, 0),
    ("def_shaders\\def_trans_v_tuchi", TRANSLUCENT, 0),
    ("def_shaders\\lod_old", TRANSLUCENT, 0),
    ("def_shaders\\def_objects_lod_trans", MASKED, 0),
    ("def_shaders\\def_refl_alpha", OPAQUE, 0),
    ("def_shaders\\def_refl_alpha_heli", OPAQUE, 0),
    ("def_shaders\\def_refl_trans", TRANSLUCENT, 0),
    ("def_shaders\\def_add", TRANSLUCENT, MATERIAL_ADDITIVE),
    ("flora\\leaf_wave", MASKED, 0),
    ("flora\\trunk_wave", OPAQUE, 0),
    ("details\\blend", MASKED, 0),
    ("details\\set", MASKED, 0),
    ("models\\model", OPAQUE, 0),
    ("models\\model_hm", OPAQUE, 0),
    ("models\\model_pn", OPAQUE, 0),
    ("models\\model_pn_hm", OPAQUE, 0),
    ("models\\selflight", OPAQUE, 0),
    ("models\\selflight_det", OPAQUE, 0),
    ("models\\selflightl", OPAQUE, 0),
    ("models\\artefact", OPAQUE, 0),
    ("models\\artefact2", OPAQUE, 0),
    ("models\\mirror", OPAQUE, 0),
    ("models\\weapons", OPAQUE, 0),
    ("models\\window", TRANSLUCENT, 0),
    ("models\\model_aref", MASKED, 0),
    ("models\\model_fur", TRANSLUCENT, 0),
    ("models\\pautina", TRANSLUCENT, 0),
    ("models\\transparent", TRANSLUCENT, 0),
    ("models\\xanomaly", TRANSLUCENT, 0),
    ("models\\xdistort", TRANSLUCENT, 0),
    ("models\\xdistortcolor", TRANSLUCENT, 0),
    ("models\\xdistortcolorl", TRANSLUCENT, 0),
    ("models\\xdistortinv", TRANSLUCENT, 0),
    ("models\\xmonolith", TRANSLUCENT, 0),
    ("models\\xwindows", TRANSLUCENT, 0),
    ("models\\lightplanes", TRANSLUCENT, MATERIAL_ADDITIVE),
    ("effects\\lightplanes", TRANSLUCENT, MATERIAL_ADDITIVE),
    ("effects\\glow", TRANSLUCENT, MATERIAL_ADDITIVE),
    ("effects\\flare", TRANSLUCENT, MATERIAL_ADDITIVE),
    ("effects\\sun", TRANSLUCENT, MATERIAL_ADDITIVE),
    ("effects\\flame", TRANSLUCENT, MATERIAL_ADDITIVE),
    ("effects\\lightning", TRANSLUCENT, MATERIAL_ADDITIVE),
    ("effects\\bullet_tracer", TRANSLUCENT, MATERIAL_ADDITIVE),
    ("effects\\wallmark", TRANSLUCENT, MATERIAL_MODULATE),
    ("effects\\wallmarkmult", TRANSLUCENT, MATERIAL_MODULATE),
    ("effects\\wallmarkblend", TRANSLUCENT, 0),
    ("effects\\shadow", TRANSLUCENT, MATERIAL_MODULATE),
    ("effects\\moon", TRANSLUCENT, 0),
    ("effects\\rain", TRANSLUCENT, 0),
    ("effects\\water", TRANSLUCENT, 0),
    ("effects\\waterryaska", TRANSLUCENT, 0),
    ("effects\\waterstuden", TRANSLUCENT, 0),
    ("effects\\fx_refl_pod", OPAQUE, 0),
    ("glass", TRANSLUCENT, 0),
    ("particles\\set", MASKED, 0),
    ("particles\\blend", TRANSLUCENT, 0),
    ("particles\\add", TRANSLUCENT, MATERIAL_ADDITIVE),
    ("particles\\alpha_add", TRANSLUCENT, MATERIAL_ADDITIVE),
    ("particles\\dark", TRANSLUCENT, MATERIAL_MODULATE),
    ("particles\\xadd", TRANSLUCENT, MATERIAL_ADDITIVE),
    ("particles\\xblend", TRANSLUCENT, 0),
    ("particles\\xdistort", TRANSLUCENT, 0),
];

/// Returns how an X-Ray shader ("effects\wallmarkblend") blends: from a table
/// of the games' shaders (shaders.xr and the R2 .s scripts), and for other
/// names (mods), a guess from the name.
pub fn shader_blend_from_shader(shader: &str) -> ShaderBlend {
    let s = lower(shader).replace('/', "\\");
    if let Some(&(_, blend, flags)) = KNOWN_SHADERS.iter().find(|known| known.0 == s) {
        return ShaderBlend { blend, flags };
    }
    // A shader the games don't have (mods): a guess from the name.
    if s.contains("wallmark") || s.contains("wmark") {
        return ShaderBlend {
            blend: TRANSLUCENT,
            flags: if s.contains("blend") {
                0
            } else {
                MATERIAL_MODULATE
            },
        };
    }
    if ["lightplane", "_add", "\\add", "xadd", "glow", "flare"]
        .iter()
        .any(|key| s.contains(key))
    {
        return ShaderBlend {
            blend: TRANSLUCENT,
            flags: MATERIAL_ADDITIVE,
        };
    }
    if [
        "glass",
        "window",
        "transparent",
        "water",
        "_trans",
        "translucent",
        "lens",
        "distort",
    ]
    .iter()
    .any(|key| s.contains(key))
        && !s.contains("aref")
    {
        return ShaderBlend {
            blend: TRANSLUCENT,
            flags: 0,
        };
    }
    if [
        "aref", "alpha", "branch", "leaf", "leaves", "grass", "tree", "fence", "detail",
    ]
    .iter()
    .any(|key| s.contains(key))
    {
        return ShaderBlend {
            blend: MASKED,
            flags: 0,
        };
    }
    ShaderBlend {
        blend: OPAQUE,
        flags: 0,
    }
}

pub fn blend_mode_from_shader(shader: &str) -> BlendMode {
    shader_blend_from_shader(shader).blend
}

/// Writes binary glTF 2.0 (.glb) for inspection in Blender or an image viewer:
/// geometry, uv0 and one material per texture name, with no textures embedded
/// and no skinning. Converts Unreal space back to glTF conventions (metres, Y
/// up, right-handed).
pub fn write_glb(mesh: &Mesh) -> Vec<u8> {
    let buffer = GlbBuffer::new(mesh);
    let mut json = to_game_bytes(&glb_json(mesh, &buffer));
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let bin = buffer.bytes;
    let mut glb = Vec::new();
    put_u32(&mut glb, 0x4654_6C67); // "glTF"
    put_u32(&mut glb, 2);
    put_u32(&mut glb, (12 + 8 + json.len() + 8 + bin.len()) as u32);
    put_u32(&mut glb, json.len() as u32);
    put_u32(&mut glb, 0x4E4F_534A); // JSON
    glb.extend_from_slice(&json);
    put_u32(&mut glb, bin.len() as u32);
    put_u32(&mut glb, 0x004E_4942); // BIN
    glb.extend_from_slice(&bin);
    glb
}

/// A .glb's binary chunk: positions, normals and uv0, then indices per
/// section, with where each part starts and the positions' bounds.
struct GlbBuffer {
    bytes: Vec<u8>,
    normal_offset: usize,
    uv_offset: usize,
    index_offsets: Vec<usize>,
    min: [f32; 3],
    max: [f32; 3],
}

impl GlbBuffer {
    fn new(mesh: &Mesh) -> GlbBuffer {
        let mut bytes: Vec<u8> = Vec::new();
        let mut min = [f32::MAX; 3];
        let mut max = [f32::MIN; 3];
        for v in &mesh.vertices {
            // Unreal (cm, X forward, Y right, Z up, left-handed) to X-Ray to glTF (m, Y
            // up, right-handed: z negated).
            let p = [
                v.position[1] / 100.0,
                v.position[2] / 100.0,
                -v.position[0] / 100.0,
            ];
            put_floats(&mut bytes, &p);
            for k in 0..3 {
                if p[k] < min[k] {
                    min[k] = p[k];
                }
                if max[k] < p[k] {
                    max[k] = p[k];
                }
            }
        }
        let normal_offset = bytes.len();
        for v in &mesh.vertices {
            put_floats(&mut bytes, &[v.normal[1], v.normal[2], -v.normal[0]]);
        }
        let uv_offset = bytes.len();
        for v in &mesh.vertices {
            put_floats(&mut bytes, &v.uv0);
        }
        let mut index_offsets = Vec::new();
        for s in &mesh.sections {
            index_offsets.push(bytes.len());
            let index = |at: u32| {
                mesh.indices
                    .get(s.first_index as usize + at as usize)
                    .copied()
                    .unwrap_or(0)
            };
            for t in (0..s.index_count / 3).map(|triangle| triangle * 3) {
                // Mirroring z flips handedness, so the winding is reversed.
                for corner in [index(t), index(t + 2), index(t + 1)] {
                    put_u32(&mut bytes, corner);
                }
            }
        }
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
        GlbBuffer {
            bytes,
            normal_offset,
            uv_offset,
            index_offsets,
            min,
            max,
        }
    }
}

/// Escapes a name for a JSON string.
fn glb_escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A .glb's JSON chunk: the scene, buffer views, accessors, materials and one
/// primitive per section.
fn glb_json(mesh: &Mesh, buffer: &GlbBuffer) -> String {
    let count = mesh.vertices.len();
    let separator = |i: usize| if i != 0 { "," } else { "" };
    // Writing to a String can't fail.
    let mut json = String::from(
        "{\"asset\":{\"version\":\"2.0\",\"generator\":\"NoolithConverter\"},\"scene\":0,\"scenes\":[{\"nodes\":[0]}],\"nodes\":[{\"mesh\":0}],",
    );
    let _ = write!(
        json,
        "\"buffers\":[{{\"byteLength\":{}}}],",
        buffer.bytes.len()
    );
    let _ = write!(
        json,
        "\"bufferViews\":[{{\"buffer\":0,\"byteOffset\":0,\"byteLength\":{},\"target\":34962}},{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{},\"target\":34962}},{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{},\"target\":34962}}",
        count * 12,
        buffer.normal_offset,
        count * 12,
        buffer.uv_offset,
        count * 8
    );
    for (s, offset) in mesh.sections.iter().zip(&buffer.index_offsets) {
        let _ = write!(
            json,
            ",{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{},\"target\":34963}}",
            (s.index_count / 3) as usize * 12
        );
    }
    json += "],\"accessors\":[";
    let g = |value: f32| format_g(f64::from(if count != 0 { value } else { 0.0 }), 6);
    let [min, max] = [buffer.min, buffer.max].map(|bound| bound.map(g));
    let _ = write!(
        json,
        "{{\"bufferView\":0,\"componentType\":5126,\"count\":{count},\"type\":\"VEC3\",\"min\":[{},{},{}],\"max\":[{},{},{}]}},",
        min[0], min[1], min[2], max[0], max[1], max[2]
    );
    let _ = write!(
        json,
        "{{\"bufferView\":1,\"componentType\":5126,\"count\":{count},\"type\":\"VEC3\"}},"
    );
    let _ = write!(
        json,
        "{{\"bufferView\":2,\"componentType\":5126,\"count\":{count},\"type\":\"VEC2\"}}"
    );
    for (i, s) in mesh.sections.iter().enumerate() {
        let _ = write!(
            json,
            ",{{\"bufferView\":{},\"componentType\":5125,\"count\":{},\"type\":\"SCALAR\"}}",
            3 + i,
            (s.index_count / 3) * 3
        );
    }
    json += "],\"materials\":[";
    for (i, m) in mesh.materials.iter().enumerate() {
        let texture = m.textures.split(',').next().unwrap_or("");
        let alpha = match m.blend {
            BlendMode::Masked => ",\"alphaMode\":\"MASK\"",
            BlendMode::Translucent => ",\"alphaMode\":\"BLEND\"",
            BlendMode::Opaque => "",
        };
        let _ = write!(
            json,
            "{}{{\"name\":\"{}\",\"doubleSided\":{}{alpha}}}",
            separator(i),
            glb_escape(&format!("{texture} | {}", m.shader)),
            m.flags & MATERIAL_TWO_SIDED != 0,
        );
    }
    if mesh.materials.is_empty() {
        json += "{\"name\":\"default\"}";
    }
    json += "],\"meshes\":[{\"primitives\":[";
    for (i, s) in mesh.sections.iter().enumerate() {
        let material = if mesh.materials.is_empty() {
            0
        } else {
            s.material_index
        };
        let _ = write!(
            json,
            "{}{{\"attributes\":{{\"POSITION\":0,\"NORMAL\":1,\"TEXCOORD_0\":2}},\"indices\":{},\"material\":{material}}}",
            separator(i),
            3 + i,
        );
    }
    json += "]}]}";
    json
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_xray_to_unreal() {
        // X-Ray (x right, y up, z forward, metres) to Unreal (X forward, Y right, Z up,
        // cm).
        assert_eq!(
            to_unreal(1.0, 2.0, 3.0),
            Vec3 {
                x: 300.0,
                y: 100.0,
                z: 200.0
            }
        );
        assert_eq!(
            to_unreal_dir(1.0, 2.0, 3.0),
            Vec3 {
                x: 3.0,
                y: 1.0,
                z: 2.0
            }
        );
    }

    #[test]
    fn blend_modes_from_shader_names() {
        assert_eq!(
            blend_mode_from_shader("def_shaders\\def_aref"),
            BlendMode::Masked
        );
        assert_eq!(
            blend_mode_from_shader("models\\window"),
            BlendMode::Translucent
        );
        assert_eq!(blend_mode_from_shader("models\\model"), BlendMode::Opaque);
        let wallmark = shader_blend_from_shader("effects\\wallmarkmult");
        let lightplanes = shader_blend_from_shader("Effects/LightPlanes");
        assert!(
            wallmark.blend == BlendMode::Translucent && wallmark.flags & MATERIAL_MODULATE != 0
        );
        assert!(
            lightplanes.blend == BlendMode::Translucent
                && lightplanes.flags & MATERIAL_ADDITIVE != 0
        );
        assert_eq!(
            shader_blend_from_shader("effects\\wallmarkblend"),
            ShaderBlend {
                blend: BlendMode::Translucent,
                flags: 0
            }
        );
        // Shaders the games don't have: a guess from the name.
        assert_eq!(
            shader_blend_from_shader("mod\\my_wmark"),
            ShaderBlend {
                blend: BlendMode::Translucent,
                flags: MATERIAL_MODULATE
            }
        );
        assert_eq!(
            shader_blend_from_shader("mod\\big_glow"),
            ShaderBlend {
                blend: BlendMode::Translucent,
                flags: MATERIAL_ADDITIVE
            }
        );
        assert_eq!(
            blend_mode_from_shader("mod\\window_aref"),
            BlendMode::Masked
        );
        assert_eq!(
            blend_mode_from_shader("mod\\new_glass"),
            BlendMode::Translucent
        );
        assert_eq!(blend_mode_from_shader("mod\\plain"), BlendMode::Opaque);
    }

    fn triangle(material: &str) -> Mesh {
        let mut mesh = Mesh::default();
        for (position, uv) in [
            ([0.0, 0.0, 0.0], [0.0, 0.0]),
            ([100.0, 0.0, 0.0], [1.0, 0.0]),
            ([0.0, 100.0, 0.0], [0.0, 1.0]),
        ] {
            mesh.vertices.push(NmeshVertex {
                position,
                normal: [0.0, 0.0, 1.0],
                uv0: uv,
                ..NmeshVertex::default()
            });
        }
        mesh.indices = vec![0, 1, 2];
        mesh.sections.push(NmeshSection {
            first_index: 0,
            index_count: 3,
            material_index: 0,
        });
        mesh.materials.push(MeshMaterial {
            shader: material.to_string(),
            textures: "textures/a,textures/b".to_string(),
            ..MeshMaterial::default()
        });
        mesh
    }

    #[test]
    fn nmesh_size_and_layout() {
        let mesh = triangle("");
        let data = write_nmesh(&mesh);
        // The C++ test's mesh: a triangle, one section and one material with empty
        // strings.
        let mut plain = mesh.clone();
        plain.materials[0].textures.clear();
        assert_eq!(
            write_nmesh(&plain).len(),
            NMESH_HEADER_SIZE + 3 * NMESH_VERTEX_SIZE + 12 + 12 + 2 + 2 + 4 + 4
        );
        assert_eq!(&data[..4], b"NMSH");
        assert_eq!(u32::from_le_bytes(data[12..16].try_into().unwrap()), 3); // vertices

        // Bounds: min (0, 0, 0) and max (100, 100, 0).
        assert_eq!(f32::from_le_bytes(data[44..48].try_into().unwrap()), 100.0);
        assert_eq!(compute_bounds(&Mesh::default()), ([0.0; 3], [0.0; 3]));
        assert_eq!(mesh.triangle_count(), 1);
    }

    #[test]
    fn appending_merging_and_tangents() {
        let mut mesh = triangle("models\\model");
        let mut skinned = triangle("models\\model");
        skinned.skin = vec![
            NmeshSkin {
                bones: [1, 0, 0, 0],
                weights: [255, 0, 0, 0]
            };
            3
        ];
        skinned.flags = NMESH_FLAG_VERTEX_COLOR;
        mesh.append(&skinned);
        mesh.append(&triangle("glass"));
        mesh.append(&triangle("models\\model"));
        assert!(
            mesh.vertices.len() == 12
                && mesh.skin.len() == 12
                && mesh.materials.len() == 2
                && mesh.sections.len() == 4
        );
        assert!(
            mesh.skin[0].weights == [255, 0, 0, 0]
                && mesh.skin[3].bones[0] == 1
                && mesh.flags == NMESH_FLAG_VERTEX_COLOR
        );
        assert_eq!(mesh.indices[3..6], [3, 4, 5]);
        mesh.merge_sections();
        // Each material once: the three triangles of the first, then the glass.
        assert_eq!(
            mesh.sections,
            [
                NmeshSection {
                    first_index: 0,
                    index_count: 9,
                    material_index: 0
                },
                NmeshSection {
                    first_index: 9,
                    index_count: 3,
                    material_index: 1
                }
            ]
        );
        assert_eq!(mesh.indices, [0, 1, 2, 3, 4, 5, 9, 10, 11, 6, 7, 8]);
        assert!(write_nmesh(&mesh)[8] & 1 == 1); // skinned

        compute_tangents(&mut mesh);
        // u runs along X, v along Y and the normal is Z: tangent +X, binormal sign +.
        assert_eq!(mesh.vertices[0].tangent, [1.0, 0.0, 0.0, 1.0]);
        // A vertex no triangle uses still gets a tangent perpendicular to its normal.
        let mut lone = Mesh::default();
        lone.vertices.push(NmeshVertex {
            normal: [0.0, 0.0, 1.0],
            ..NmeshVertex::default()
        });
        compute_tangents(&mut lone);
        assert_eq!(
            lone.vertices[0].tangent[..3]
                .iter()
                .map(|t| t.abs())
                .sum::<f32>(),
            1.0
        );
    }

    #[test]
    fn glb() {
        let glb = write_glb(&triangle("def_shaders\\def_aref"));
        assert!(&glb[..4] == b"glTF" && glb.len().is_multiple_of(4));
        assert_eq!(
            u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize,
            glb.len()
        );
        let json_length = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let json = String::from_utf8_lossy(&glb[20..20 + json_length]).into_owned();
        assert!(
            json.contains("\"name\":\"textures/a | def_shaders\\\\def_aref\"")
                && json.contains("\"min\":[0,0,-1],\"max\":[1,0,-0]")
        );
        assert!(
            json.contains("\"count\":3,\"type\":\"SCALAR\"")
                && json.contains("\"doubleSided\":false")
        );
        assert!(write_glb(&Mesh::default()).len() > 100);
    }

    /// A mesh with every part a .nmesh holds: two sections, a skin, game text
    /// and a bone.
    fn full_mesh() -> Mesh {
        let mut mesh = triangle("models\\model");
        mesh.append(&triangle("def_shaders\\def_aref"));
        for (i, vertex) in mesh.vertices.iter_mut().enumerate() {
            vertex.tangent = [1.0, 0.0, 0.0, if i % 2 == 0 { 1.0 } else { -1.0 }];
            vertex.uv1 = [0.25, 0.75];
            vertex.color = [10, 20, 30, i as u8];
        }
        mesh.skin = vec![
            NmeshSkin {
                bones: [1, 2, 0, 0],
                weights: [200, 55, 0, 0]
            };
            mesh.vertices.len()
        ];
        // A game string: each char one of the file's bytes ("дерево" in
        // Windows-1251).
        mesh.materials[1].textures = "textures/\u{e4}\u{e5}\u{f0}\u{e5}\u{e2}\u{ee}".to_string();
        mesh.materials[1].blend = BlendMode::Masked;
        mesh.materials[1].flags = MATERIAL_ADDITIVE;
        mesh.bones.push(MeshBone {
            name: "bip01_spine".to_string(),
            parent: -1,
            position: [1.0, 2.0, 3.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
        });
        mesh.flags = NMESH_FLAG_SKINNED | NMESH_FLAG_LIGHTMAP_UV;
        mesh
    }

    #[test]
    fn nmesh_reads_back_what_was_written() {
        let mesh = full_mesh();
        let data = write_nmesh(&mesh);
        assert_eq!(read_nmesh(&data), Ok(mesh.clone()));
        // Without a skin, the flag isn't set and no skin is read.
        let mut plain = mesh;
        plain.skin.clear();
        plain.flags = NMESH_FLAG_VERTEX_COLOR;
        assert_eq!(read_nmesh(&write_nmesh(&plain)), Ok(plain));
        assert_eq!(
            read_nmesh(&write_nmesh(&Mesh::default())),
            Ok(Mesh::default())
        );
        // A blend this version doesn't write is Translucent, as Unreal takes it.
        assert_eq!(BlendMode::from_u32(7), BlendMode::Translucent);
    }

    #[test]
    fn nmesh_reader_refuses_what_unreal_refuses() {
        let data = write_nmesh(&full_mesh());
        let changed = |at: usize, value: u32| {
            let mut copy = data.clone();
            copy[at..at + 4].copy_from_slice(&value.to_le_bytes());
            read_nmesh(&copy)
        };
        assert_eq!(read_nmesh(&data[..63]), Err(NmeshError::NotNmesh));
        assert_eq!(changed(0, 0x4853_4D4F), Err(NmeshError::NotNmesh));
        assert_eq!(changed(4, 2), Err(NmeshError::OtherVersion(2)));
        assert_eq!(changed(12, 50_000_001), Err(NmeshError::TooLarge));
        assert_eq!(changed(16, 150_000_001), Err(NmeshError::TooLarge));
        assert_eq!(changed(20, 65_537), Err(NmeshError::TooLarge));
        for end in [64, 100, data.len() - 1] {
            assert_eq!(read_nmesh(&data[..end]), Err(NmeshError::Truncated));
        }
        // Past the vertices, the skin (six vertices) comes before the indices.
        let indices = NMESH_HEADER_SIZE + 6 * (NMESH_VERTEX_SIZE + NMESH_SKIN_SIZE);
        assert_eq!(changed(indices, 6), Err(NmeshError::IndexOutOfRange));
        let sections = indices + 6 * 4;
        assert_eq!(changed(sections + 4, 7), Err(NmeshError::SectionOutOfRange));
        assert_eq!(changed(sections + 8, 2), Err(NmeshError::SectionOutOfRange));
        assert_eq!(
            NmeshError::OtherVersion(2).to_string(),
            "unsupported .nmesh version 2 (expected 1); reconvert the game data"
        );
    }
}
