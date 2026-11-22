//! X-Ray's OGF models (meshes\*.ogf): static, hierarchical, progressive and
//! skinned. The port of `Converter/NoolithData/src/Ogf.cpp` (OpenXRay
//! xrCore/FMesh.hpp, Layers/xrRender/FVisual.cpp, FProgressive.cpp,
//! FHierrarhyVisual.cpp, SkeletonX.cpp and SkeletonCustom.cpp).

use crate::chunks::{ByteReader, ReadError};
use crate::mesh::{
    BlendMode, MATERIAL_TWO_SIDED, Mesh, MeshBone, MeshMaterial, NmeshSection, NmeshSkin,
    NmeshVertex, compute_tangents, shader_blend_from_shader, to_unreal, to_unreal_dir,
};
use crate::paths::normalize_game_path;
use crate::text::{from_game_bytes, lower};
use crate::texture_conversion::texture_key;
use std::fmt;

/// Why an OGF model could not be read. The messages are the C++'s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OgfError {
    /// The file ends early, or a chunk it needs is missing.
    Read(ReadError),
    UnsupportedVersion(u8),
    UnsupportedVertexFormat(u32),
    /// The sliding window (the highest level of detail) reaches past the
    /// indices.
    SlidingWindowOutside,
    /// An index past the vertices.
    IndexOutOfRange,
    /// Models inside models more than eight deep.
    TooDeep,
    UnsupportedModelType(u8),
}

impl fmt::Display for OgfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OgfError::Read(error) => error.fmt(f),
            OgfError::UnsupportedVersion(version) => write!(f, "unsupported OGF version {version}"),
            OgfError::UnsupportedVertexFormat(format) => {
                write!(f, "unsupported OGF vertex format {format}")
            }
            OgfError::SlidingWindowOutside => {
                f.write_str("OGF sliding window outside the index buffer")
            }
            OgfError::IndexOutOfRange => f.write_str("OGF index out of range"),
            OgfError::TooDeep => f.write_str("OGF nesting too deep"),
            OgfError::UnsupportedModelType(kind) => write!(f, "unsupported OGF model type {kind}"),
        }
    }
}

impl std::error::Error for OgfError {}

impl From<ReadError> for OgfError {
    fn from(error: ReadError) -> OgfError {
        OgfError::Read(error)
    }
}

/// For the callers that still report errors as text.
impl From<OgfError> for String {
    fn from(error: OgfError) -> String {
        error.to_string()
    }
}

/// Model types (the OGF header's "type").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OgfType(pub u8);

impl OgfType {
    pub const NORMAL: OgfType = OgfType(0);
    pub const HIERARCHY: OgfType = OgfType(1);
    pub const PROGRESSIVE: OgfType = OgfType(2);
    pub const SKELETON_ANIM: OgfType = OgfType(3);
    pub const SKELETON_GEOM_PM: OgfType = OgfType(4);
    pub const SKELETON_GEOM_ST: OgfType = OgfType(5);
    pub const LOD: OgfType = OgfType(6);
    pub const TREE_ST: OgfType = OgfType(7);
    pub const PARTICLE_EFFECT: OgfType = OgfType(8);
    pub const PARTICLE_GROUP: OgfType = OgfType(9);
    pub const SKELETON_RIGID: OgfType = OgfType(10);
    pub const TREE_PM: OgfType = OgfType(11);
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OgfModelInfo {
    pub kind: OgfType,
    /// Geometry leaves merged into the mesh.
    pub parts: usize,
    pub skeleton: bool,
    /// `OGF_S_MOTION_REFS(2)`: the animation files this model uses.
    pub motion_refs: String,
    /// `OGF_S_USERDATA`'s ini text.
    pub user_data: String,
}

const OGF_HEADER: u32 = 1;
const OGF_TEXTURE: u32 = 2;
const OGF_VERTICES: u32 = 3;
const OGF_INDICES: u32 = 4;
const OGF_SWIDATA: u32 = 6;
const OGF_CHILDREN: u32 = 9;
const OGF_S_BONE_NAMES: u32 = 13;
const OGF_S_IKDATA: u32 = 16;
const OGF_S_USERDATA: u32 = 17;
const OGF_S_MOTION_REFS: u32 = 19;
const OGF_S_MOTION_REFS2: u32 = 24;

const FVF_1L: u32 = 0x1207_1980;
const FVF_2L: u32 = 0x1207_1980u32.wrapping_mul(2);
const FVF_3L: u32 = 0x1207_1980u32.wrapping_mul(4);
const FVF_4L: u32 = 0x1207_1980u32.wrapping_mul(5);

// D3D FVF bits used by static OGF vertices.
const D3DFVF_XYZ: u32 = 0x002;
const D3DFVF_NORMAL: u32 = 0x010;
const D3DFVF_PSIZE: u32 = 0x020;
const D3DFVF_DIFFUSE: u32 = 0x040;
const D3DFVF_SPECULAR: u32 = 0x080;

#[derive(Clone, Copy)]
struct Header {
    kind: OgfType,
}

fn read_header(r: &ByteReader) -> Result<Header, OgfError> {
    let mut h = r.require_chunk(OGF_HEADER, "OGF_HEADER")?;
    let version = h.u8()?;
    let kind = OgfType(h.u8()?);
    h.u16()?; // shader id
    if version != 4 && version != 3 {
        return Err(OgfError::UnsupportedVersion(version));
    }
    Ok(Header { kind })
}

fn is_skinned_format(format: u32) -> bool {
    matches!(format, FVF_1L | FVF_2L | FVF_3L | FVF_4L)
}

fn set_vertex(
    p: [f32; 3],
    n: [f32; 3],
    tangents: Option<([f32; 3], [f32; 3])>,
    u: f32,
    v: f32,
) -> NmeshVertex {
    let position = to_unreal(p[0], p[1], p[2]);
    let normal = to_unreal_dir(n[0], n[1], n[2]);
    let tangent = match tangents {
        Some((t, b)) => {
            let t = to_unreal_dir(t[0], t[1], t[2]);
            let b = to_unreal_dir(b[0], b[1], b[2]);
            // The sign: is B on the same side as cross(N, T)?
            let c = [
                normal.y * t.z - normal.z * t.y,
                normal.z * t.x - normal.x * t.z,
                normal.x * t.y - normal.y * t.x,
            ];
            [
                t.x,
                t.y,
                t.z,
                if (c[0] * b.x + c[1] * b.y + c[2] * b.z) < 0.0 {
                    -1.0
                } else {
                    1.0
                },
            ]
        }
        None => [0.0, 0.0, 0.0, 1.0],
    };
    NmeshVertex {
        position: [position.x, position.y, position.z],
        normal: [normal.x, normal.y, normal.z],
        tangent,
        uv0: [u, v],
        uv1: [u, v],
        color: [255; 4],
    }
}

fn to_weight(w: f32) -> u8 {
    ((w * 255.0).round() as i64).clamp(0, 255) as u8
}

fn make_skin(bones: &[u16; 4], weights: &[f32; 4], count: usize) -> NmeshSkin {
    let mut s = NmeshSkin::default();
    s.bones[..count].copy_from_slice(&bones[..count]);
    for (out, &weight) in s.weights.iter_mut().zip(weights).take(count) {
        *out = to_weight(weight);
    }
    let sum: i32 = s.weights[..count]
        .iter()
        .map(|&weight| i32::from(weight))
        .sum();
    // Make the weights add up to exactly 255, adjusting the largest (the first of
    // the largest).
    let largest = (1..count).fold(0, |largest, i| {
        if s.weights[i] > s.weights[largest] {
            i
        } else {
            largest
        }
    });
    s.weights[largest] = (i32::from(s.weights[largest]) + (255 - sum)).clamp(0, 255) as u8;
    s
}

/// Reads a skinned vertex (`vertBoned1W`..`4W`, SkeletonX.cpp) of `links`
/// bones: bone indices, P, N, T, B, weights and uv (in that order for two
/// bones and more; one bone's index comes last, as a u32).
fn read_skinned_vertex(
    vr: &mut ByteReader,
    links: usize,
) -> Result<(NmeshVertex, NmeshSkin), ReadError> {
    let mut bones = [0u16; 4];
    let mut weights = [1.0f32, 0.0, 0.0, 0.0];
    let (p, n, t, b): ([f32; 3], [f32; 3], [f32; 3], [f32; 3]);
    let uv: [f32; 2];
    match links {
        1 => {
            (p, n, t, b, uv) = (vr.get()?, vr.get()?, vr.get()?, vr.get()?, vr.get()?);
            bones[0] = vr.u32()? as u16;
        }
        2 => {
            bones[0] = vr.u16()?;
            bones[1] = vr.u16()?;
            (p, n, t, b) = (vr.get()?, vr.get()?, vr.get()?, vr.get()?);
            let w = vr.f32()?;
            uv = vr.get()?;
            weights[0] = 1.0 - w;
            weights[1] = w;
        }
        _ => {
            for bone in bones.iter_mut().take(links) {
                *bone = vr.u16()?;
            }
            (p, n, t, b) = (vr.get()?, vr.get()?, vr.get()?, vr.get()?);
            let mut last = 1.0f32;
            for weight in weights.iter_mut().take(links - 1) {
                *weight = vr.f32()?;
                last -= *weight;
            }
            weights[links - 1] = last;
            uv = vr.get()?;
        }
    }
    Ok((
        set_vertex(p, n, Some((t, b)), uv[0], uv[1]),
        make_skin(&bones, &weights, links),
    ))
}

/// Reads a static D3D FVF vertex: its position, the normal if it has one, and
/// the first of its texture coordinates.
fn read_static_vertex(vr: &mut ByteReader, format: u32) -> Result<NmeshVertex, ReadError> {
    let has = |bit: u32| format & bit != 0;
    let p: [f32; 3] = vr.get()?;
    let n = if has(D3DFVF_NORMAL) {
        vr.get()?
    } else {
        [0.0f32, 1.0, 0.0]
    };
    for bit in [D3DFVF_PSIZE, D3DFVF_DIFFUSE, D3DFVF_SPECULAR] {
        if has(bit) {
            vr.skip(4)?;
        }
    }
    let mut uv = [0.0f32; 2];
    for k in 0..(format >> 8) & 0xF {
        let tc: [f32; 2] = vr.get()?;
        if k == 0 {
            uv = tc;
        }
    }
    Ok(set_vertex(p, n, None, uv[0], uv[1]))
}

/// The bytes of a static D3D FVF vertex.
fn static_vertex_stride(format: u32) -> usize {
    let optional = [
        (D3DFVF_NORMAL, 12),
        (D3DFVF_PSIZE, 4),
        (D3DFVF_DIFFUSE, 4),
        (D3DFVF_SPECULAR, 4),
    ];
    let present: usize = optional
        .iter()
        .filter(|(bit, _)| format & bit != 0)
        .map(|(_, size)| size)
        .sum();
    12 + present + 8 * ((format >> 8) & 0xF) as usize
}

/// Reads a leaf's indices: those of its first sliding window (the highest
/// level of detail), if it has one, or all of them.
fn read_indices(r: &ByteReader, vertex_count: usize) -> Result<Vec<u32>, OgfError> {
    let mut ir = r.require_chunk(OGF_INDICES, "OGF_INDICES")?;
    let index_count = ir.u32()? as usize;
    let indices: Vec<u16> = ir.array(index_count)?;
    let (mut first, mut used) = (0usize, index_count);
    if let Some(mut swi) = r.chunk(OGF_SWIDATA) {
        swi.skip(16)?;
        let windows = swi.u32()?;
        if windows > 0 {
            first = swi.u32()? as usize;
            used = usize::from(swi.u16()?) * 3;
        }
    }
    let window = indices
        .get(first..first + used)
        .ok_or(OgfError::SlidingWindowOutside)?;
    window
        .iter()
        .map(|&index| {
            (usize::from(index) < vertex_count)
                .then_some(u32::from(index))
                .ok_or(OgfError::IndexOutOfRange)
        })
        .collect()
}

/// Reads a geometry leaf: vertices, indices and the first sliding window
/// (highest detail), if present.
fn read_leaf(
    r: &ByteReader,
    header: Header,
    out: &mut Mesh,
    material: &MeshMaterial,
) -> Result<(), OgfError> {
    let mut vr = r.require_chunk(OGF_VERTICES, "OGF_VERTICES")?;
    let format = vr.u32()?;
    let count = vr.u32()? as usize;
    let mut part = Mesh::default();
    let skinned = is_skinned_format(format)
        || ((1..=4).contains(&format)
            && matches!(
                header.kind,
                OgfType::SKELETON_GEOM_PM | OgfType::SKELETON_GEOM_ST
            ));
    if skinned {
        let links: usize = match format {
            FVF_2L | 2 => 2,
            FVF_3L | 3 => 3,
            FVF_4L | 4 => 4,
            _ => 1,
        };
        let stride = if links == 1 {
            60
        } else {
            2 * links + 48 + 4 * (links - 1) + 8
        };
        vr.need_items(count, stride)?;
        part.vertices.reserve(count);
        part.skin.reserve(count);
        for _ in 0..count {
            let (vertex, skin) = read_skinned_vertex(&mut vr, links)?;
            part.vertices.push(vertex);
            part.skin.push(skin);
        }
    } else {
        if format & D3DFVF_XYZ == 0 {
            return Err(OgfError::UnsupportedVertexFormat(format));
        }
        vr.need_items(count, static_vertex_stride(format))?;
        part.vertices = (0..count)
            .map(|_| read_static_vertex(&mut vr, format))
            .collect::<Result<_, _>>()?;
    }
    part.indices = read_indices(r, count)?;
    part.sections.push(NmeshSection {
        first_index: 0,
        index_count: part.indices.len() as u32,
        material_index: 0,
    });
    part.materials.push(material.clone());
    if !skinned {
        compute_tangents(&mut part);
    }
    out.append(&part);
    Ok(())
}

/// Returns `Fmatrix::setHPB`'s rotation rows.
fn hpb_rows(h: f32, p: f32, b: f32) -> [[f32; 3]; 3] {
    let (sh, ch, sp, cp, sb, cb) = (h.sin(), h.cos(), p.sin(), p.cos(), b.sin(), b.cos());
    let (cc, cs, sc, ss) = (ch * cb, ch * sb, sh * cb, sh * sb);
    [
        [cc - sp * ss, -cp * sb, sp * cs + sc],
        [sp * sc + cs, cp * cb, ss - sp * cc],
        [-cp * sh, sp, cp * ch],
    ]
}

fn read_skeleton(r: &ByteReader, out: &mut Mesh) -> Result<(), ReadError> {
    let Some(mut names) = r.chunk(OGF_S_BONE_NAMES) else {
        return Ok(());
    };
    let count = names.u32()?;
    let mut parents = Vec::new();
    for _ in 0..count {
        let name = lower(&names.string_z());
        parents.push(lower(&names.string_z()));
        names.skip(60)?; // Fobb
        out.bones.push(MeshBone {
            name,
            ..MeshBone::default()
        });
    }
    for (i, parent) in parents.iter().enumerate() {
        if parent.is_empty() {
            continue;
        }
        // The last bone of that name, as the C++ keeps looking.
        if let Some(j) = out.bones.iter().rposition(|bone| bone.name == *parent) {
            out.bones[i].parent = j as i32;
        }
    }
    // The bind pose from the IK data: XYZ rotation (inverse) and translation,
    // relative to the parent.
    if let Some(mut ik) = r.chunk(OGF_S_IKDATA) {
        for bone in &mut out.bones {
            let version = ik.u32()?;
            // The game material.
            ik.string_z();
            // `SBoneShape`.
            ik.skip(112)?;
            // The joint type, limits, spring, damping, flags, and break force and torque.
            ik.skip(4 + 48 + 4 + 4 + 4 + 4 + 4)?;
            if version > 0 {
                // Friction.
                ik.skip(4)?;
            }
            let xyz: [f32; 3] = ik.get()?;
            let position: [f32; 3] = ik.get()?;
            // Mass, and the centre of mass.
            ik.skip(4 + 12)?;
            // `setXYZi(x, y, z)` == `setHPB(-y, -x, -z)` (OpenXRay xrCore/_matrix.h,
            // xrMiscMath/matrix.cpp).
            bone.rotation = xray_rotation_to_unreal_quat(&hpb_rows(-xyz[1], -xyz[0], -xyz[2]));
            let t = to_unreal(position[0], position[1], position[2]);
            bone.position = [t.x, t.y, t.z];
        }
    }
    Ok(())
}

fn read_visual(
    r: &ByteReader,
    out: &mut Mesh,
    info: &mut OgfModelInfo,
    depth: u32,
) -> Result<(), OgfError> {
    if depth > 8 {
        return Err(OgfError::TooDeep);
    }
    let header = read_header(r)?;
    if depth == 0 {
        info.kind = header.kind;
    }
    let mut material = MeshMaterial::default();
    if let Some(mut tex) = r.chunk(OGF_TEXTURE) {
        let texture = tex.string_z();
        let shader = tex.string_z();
        material = make_material(&shader, &texture);
    }
    match header.kind {
        OgfType::NORMAL
        | OgfType::PROGRESSIVE
        | OgfType::SKELETON_GEOM_PM
        | OgfType::SKELETON_GEOM_ST => {
            read_leaf(r, header, out, &material)?;
            info.parts += 1;
        }
        OgfType::HIERARCHY | OgfType::SKELETON_ANIM | OgfType::SKELETON_RIGID | OgfType::LOD => {
            if matches!(
                header.kind,
                OgfType::SKELETON_ANIM | OgfType::SKELETON_RIGID
            ) {
                info.skeleton = true;
                read_skeleton(r, out)?;
                if let Some(user_data) = r.chunk(OGF_S_USERDATA) {
                    info.user_data = from_game_bytes(user_data.data());
                }
                if let Some(mut refs) = r.chunk(OGF_S_MOTION_REFS2) {
                    let count = refs.u32()?;
                    for i in 0..count {
                        if i != 0 {
                            info.motion_refs.push(',');
                        }
                        info.motion_refs.push_str(&refs.string_z());
                    }
                } else if let Some(mut refs) = r.chunk(OGF_S_MOTION_REFS) {
                    info.motion_refs = refs.string_z();
                }
            }
            let Some(children) = r.chunk(OGF_CHILDREN) else {
                return Ok(());
            };
            let by_id = children.chunk_map();
            for child in (0u32..).map_while(|id| by_id.get(&id).copied()) {
                read_visual(&child, out, info, depth + 1)?;
            }
        }
        other => return Err(OgfError::UnsupportedModelType(other.0)),
    }
    Ok(())
}

/// Makes a material for an X-Ray shader and texture pair (the texture is an
/// X-Ray name, such as "wood\wood_board1").
pub fn make_material(shader: &str, texture_list: &str) -> MeshMaterial {
    let mut m = MeshMaterial {
        shader: normalize_game_path(shader),
        ..MeshMaterial::default()
    };
    // "tex1,tex2" to texture keys. Level textures already include the level folder.
    let mut keys = String::new();
    for name in texture_list.split(',') {
        let mut name = normalize_game_path(name);
        if name.is_empty() {
            continue;
        }
        if !name.starts_with("levels\\") && !name.starts_with("textures\\") {
            name = format!("textures\\{name}");
        }
        if !keys.is_empty() {
            keys.push(',');
        }
        keys += &texture_key(&name);
    }
    m.textures = keys;
    let blend = shader_blend_from_shader(&m.shader);
    m.blend = blend.blend;
    m.flags |= blend.flags;
    if m.blend == BlendMode::Masked {
        m.flags |= MATERIAL_TWO_SIDED;
    }
    m
}

/// Converts an X-Ray 3x3 rotation (rows i, j, k) into an Unreal-space
/// quaternion (x, y, z, w).
pub fn xray_rotation_to_unreal_quat(r: &[[f32; 3]; 3]) -> [f32; 4] {
    // Unreal's rows: X axis = perm(row k), Y = perm(row i) and Z = perm(row j),
    // with perm(v) = (v.z, v.x, v.y).
    let perm = |v: &[f32; 3]| [v[2], v[0], v[1]];
    let m = [perm(&r[2]), perm(&r[0]), perm(&r[1])];
    // `FQuat(const FMatrix&)` from Unreal (rows are axes).
    let mut q = [0.0f32; 4];
    let trace = m[0][0] + m[1][1] + m[2][2];
    if trace > 0.0 {
        let inv_s = 1.0 / (trace + 1.0).sqrt();
        q[3] = 0.5 * (1.0 / inv_s);
        let s = 0.5 * inv_s;
        q[0] = (m[1][2] - m[2][1]) * s;
        q[1] = (m[2][0] - m[0][2]) * s;
        q[2] = (m[0][1] - m[1][0]) * s;
    } else {
        let mut i = 0;
        if m[1][1] > m[0][0] {
            i = 1;
        }
        if m[2][2] > m[i][i] {
            i = 2;
        }
        let next = [1, 2, 0];
        let (j, k) = (next[i], next[next[i]]);
        let s = m[i][i] - m[j][j] - m[k][k] + 1.0;
        let inv_s = 1.0 / s.sqrt();
        q[i] = 0.5 * (1.0 / inv_s);
        let s = 0.5 * inv_s;
        q[3] = (m[j][k] - m[k][j]) * s;
        q[j] = (m[i][j] + m[j][i]) * s;
        q[k] = (m[i][k] + m[k][i]) * s;
    }
    let length = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    for c in &mut q {
        *c /= length;
    }
    q
}

/// Reads a standalone OGF file into a single mesh. Every geometry part becomes
/// a section with its own material, and the highest level of detail is used.
/// Skinned models keep their bones and weights (the vertices are in bind pose).
pub fn read_ogf(file: &[u8]) -> Result<(Mesh, OgfModelInfo), OgfError> {
    let mut info = OgfModelInfo::default();
    let mut mesh = Mesh::default();
    read_visual(&ByteReader::new(file), &mut mesh, &mut info, 0)?;
    mesh.merge_sections();
    Ok((mesh, info))
}

/// The physics of one bone of a skeleton (`OGF_S_IKDATA`: X-Ray's `SBoneShape`,
/// `SJointIKData` and mass), in Unreal space and units (cm), in the bone's own
/// frame as the .nmesh bind pose gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct BonePhysics {
    /// Lower case.
    pub name: String,
    pub parent: String,
    /// The game material, such as "objects\\metal_box".
    pub material: String,
    /// `SBoneShape::EShapeType`: 0 none, 1 box, 2 sphere and 3 cylinder.
    pub shape_type: u16,
    /// 1 not pickable, 2 removed after a break, 4 no physics and 8 no fog collider.
    pub shape_flags: u16,
    /// A quaternion (x, y, z, w).
    pub box_rotation: [f32; 4],
    pub box_center: [f32; 3],
    pub box_half: [f32; 3],
    pub sphere_center: [f32; 3],
    pub sphere_radius: f32,
    pub cylinder_center: [f32; 3],
    pub cylinder_direction: [f32; 3],
    pub cylinder_height: f32,
    pub cylinder_radius: f32,
    /// `EJointType`: 0 rigid, 1 cloth, 2 joint, 3 wheel, 4 none and 5 slider.
    pub joint_type: u32,
    /// Per X-Ray bone axis (X, Y, Z): the limits as the editor stores them
    /// (radians, or for a slider's first one, metres), then the spring and damping
    /// factors.
    pub limits: [[f32; 4]; 3],
    pub spring: f32,
    pub damping: f32,
    /// 1 for breakable.
    pub ik_flags: u32,
    pub break_force: f32,
    pub break_torque: f32,
    pub friction: f32,
    pub mass: f32,
    pub center_of_mass: [f32; 3],
}

impl Default for BonePhysics {
    fn default() -> BonePhysics {
        BonePhysics {
            name: String::new(),
            parent: String::new(),
            material: String::new(),
            shape_type: 0,
            shape_flags: 0,
            box_rotation: [0.0, 0.0, 0.0, 1.0],
            box_center: [0.0; 3],
            box_half: [0.0; 3],
            sphere_center: [0.0; 3],
            sphere_radius: 0.0,
            cylinder_center: [0.0; 3],
            cylinder_direction: [0.0; 3],
            cylinder_height: 0.0,
            cylinder_radius: 0.0,
            joint_type: 0,
            limits: [[0.0; 4]; 3],
            spring: 1.0,
            damping: 1.0,
            ik_flags: 0,
            break_force: 0.0,
            break_torque: 0.0,
            friction: 0.0,
            mass: 0.0,
            center_of_mass: [0.0; 3],
        }
    }
}

/// Reads the bones' physics of a skeleton OGF, in OGF bone order, or none for a
/// model without a skeleton. Returns an error on a broken file.
pub fn read_ogf_physics(file: &[u8]) -> Result<Vec<BonePhysics>, OgfError> {
    let mut out = Vec::new();
    let r = ByteReader::new(file);
    let header = read_header(&r)?;
    if !matches!(
        header.kind,
        OgfType::SKELETON_ANIM | OgfType::SKELETON_RIGID
    ) {
        return Ok(out);
    }
    let (Some(mut names), Some(mut ik)) = (r.chunk(OGF_S_BONE_NAMES), r.chunk(OGF_S_IKDATA)) else {
        return Ok(out);
    };
    let count = names.u32()?;
    for _ in 0..count {
        let name = lower(&names.string_z());
        let parent = lower(&names.string_z());
        names.skip(60)?; // Fobb
        out.push(BonePhysics {
            name,
            parent,
            ..BonePhysics::default()
        });
    }
    let unreal = |v: [f32; 3]| {
        let p = to_unreal(v[0], v[1], v[2]);
        [p.x, p.y, p.z]
    };
    for b in &mut out {
        // `CBoneData::Load_1` (OpenXRay Layers/xrRender/SkeletonCustom.cpp).
        let version = ik.u32()?;
        b.material = ik.string_z();
        // `SBoneShape` (xrCore/Animation/Bone.hpp): type, flags, `Fobb` box, `Fsphere`
        // and `Fcylinder`, in bone space.
        b.shape_type = ik.u16()?;
        b.shape_flags = ik.u16()?;
        let rotate: [[f32; 3]; 3] = ik.get()?;
        let translate: [f32; 3] = ik.get()?;
        let half: [f32; 3] = ik.get()?;
        b.box_rotation = xray_rotation_to_unreal_quat(&rotate);
        b.box_center = unreal(translate);
        b.box_half = unreal(half); // the box's own axes, permuted the same way
        b.sphere_center = unreal(ik.get()?);
        b.sphere_radius = ik.f32()? * 100.0;
        let center: [f32; 3] = ik.get()?;
        let direction: [f32; 3] = ik.get()?;
        b.cylinder_center = unreal(center);
        let d = to_unreal_dir(direction[0], direction[1], direction[2]);
        b.cylinder_direction = [d.x, d.y, d.z];
        b.cylinder_height = ik.f32()? * 100.0;
        b.cylinder_radius = ik.f32()? * 100.0;
        // `SJointIKData::Import`.
        b.joint_type = ik.u32()?;
        b.limits = ik.get()?; // per axis: Fvector2 limit, spring factor, damping factor
        b.spring = ik.f32()?;
        b.damping = ik.f32()?;
        b.ik_flags = ik.u32()?;
        b.break_force = ik.f32()?;
        b.break_torque = ik.f32()?;
        if version > 0 {
            b.friction = ik.f32()?;
        }
        ik.skip(24)?; // bind rotation and position (read with the skeleton)
        b.mass = ik.f32()?;
        b.center_of_mass = unreal(ik.get()?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(id: u32, data: &[u8]) -> Vec<u8> {
        let mut out = id.to_le_bytes().to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    fn floats(values: &[f32]) -> Vec<u8> {
        values.iter().flat_map(|f| f.to_le_bytes()).collect()
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn rotations() {
        let identity =
            xray_rotation_to_unreal_quat(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        assert!(
            near(identity[0], 0.0)
                && near(identity[1], 0.0)
                && near(identity[2], 0.0)
                && near(identity[3], 1.0)
        );
        // An X-Ray yaw of +90 degrees (`setHPB(h)`) turns the x axis to +z (forward).
        // In Unreal, Y (right) turns to X (forward): a rotation about Z by -90 degrees,
        // the quaternion (0, 0, -sin 45, cos 45).
        let yaw =
            xray_rotation_to_unreal_quat(&[[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]]);
        assert!(
            near(yaw[0], 0.0)
                && near(yaw[1], 0.0)
                && near(yaw[2], -0.707_106_77)
                && near(yaw[3], 0.707_106_77)
        );
        // A half turn (the trace under zero) takes the other branch.
        let half =
            xray_rotation_to_unreal_quat(&[[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]]);
        assert!(near(half[2].abs(), 1.0) && near(half[3], 0.0));
    }

    #[test]
    fn materials() {
        let m = make_material(
            "Def_Shaders/Def_Aref",
            "Wood\\Wood_Board1.dds,levels\\zaton\\lmap#1_1,,textures\\x",
        );
        assert_eq!(m.shader, "def_shaders\\def_aref");
        assert_eq!(
            m.textures,
            "textures/wood/wood_board1,levels/zaton/lmap#1_1,textures/x"
        );
        assert!(m.blend == BlendMode::Masked && m.flags == MATERIAL_TWO_SIDED);
        assert!(make_material("models\\model", "").textures.is_empty());
    }

    /// Makes a static leaf: a quad of two triangles with normals and one UV set,
    /// and a sliding window that keeps only the first triangle.
    fn leaf(with_window: bool) -> Vec<u8> {
        let header = [4u8, 0, 0, 0];
        let mut vertices = [&0x112u32.to_le_bytes()[..], &4u32.to_le_bytes()[..]].concat();
        for (p, uv) in [
            ([0.0, 0.0, 0.0], [0.0, 0.0]),
            ([1.0, 0.0, 0.0], [1.0, 0.0]),
            ([1.0, 0.0, 1.0], [1.0, 1.0]),
            ([0.0, 0.0, 1.0], [0.0, 1.0]),
        ] {
            vertices.extend_from_slice(&floats(&p));
            vertices.extend_from_slice(&floats(&[0.0, 1.0, 0.0]));
            vertices.extend_from_slice(&floats(&uv));
        }
        let mut indices = 6u32.to_le_bytes().to_vec();
        for index in [0u16, 1, 2, 0, 2, 3] {
            indices.extend_from_slice(&index.to_le_bytes());
        }
        let mut file = [
            chunk(OGF_HEADER, &header),
            chunk(OGF_TEXTURE, b"wood\\board\0default\0"),
            chunk(OGF_VERTICES, &vertices),
            chunk(OGF_INDICES, &indices),
        ]
        .concat();
        if with_window {
            let mut swi = vec![0u8; 16];
            swi.extend_from_slice(&1u32.to_le_bytes());
            swi.extend_from_slice(&0u32.to_le_bytes());
            swi.extend_from_slice(&1u16.to_le_bytes());
            swi.extend_from_slice(&3u16.to_le_bytes());
            file.extend_from_slice(&chunk(OGF_SWIDATA, &swi));
        }
        file
    }

    #[test]
    fn a_static_model() {
        let (mesh, info) = read_ogf(&leaf(false)).unwrap();
        assert!(info.kind == OgfType::NORMAL && info.parts == 1 && !info.skeleton);
        assert!(
            mesh.vertices.len() == 4 && mesh.indices == [0, 1, 2, 0, 2, 3] && mesh.skin.is_empty()
        );
        // X-Ray's (1, 0, 1) m is Unreal's (100, 100, 0) cm, and the normal +Y is
        // Unreal's +Z.
        assert_eq!(mesh.vertices[2].position, [100.0, 100.0, 0.0]);
        assert_eq!(mesh.vertices[0].normal, [0.0, 0.0, 1.0]);
        assert!(mesh.vertices[0].tangent[3].abs() == 1.0 && mesh.vertices[0].color == [255; 4]);
        assert!(
            mesh.materials[0].shader == "default"
                && mesh.materials[0].textures == "textures/wood/board"
        );
        // Only the highest detail's window.
        assert_eq!(read_ogf(&leaf(true)).unwrap().0.indices, [0, 1, 2]);

        // A hierarchy of two leaves with the same material is drawn as one section.
        let children = [chunk(0, &leaf(false)), chunk(1, &leaf(true))].concat();
        let (mesh, info) = read_ogf(
            &[
                chunk(OGF_HEADER, &[4, 1, 0, 0]),
                chunk(OGF_CHILDREN, &children),
            ]
            .concat(),
        )
        .unwrap();
        assert!(
            info.kind == OgfType::HIERARCHY
                && info.parts == 2
                && mesh.vertices.len() == 8
                && mesh.sections.len() == 1
                && mesh.indices.len() == 9
        );

        assert_eq!(
            read_ogf(b"junk").err().map(|error| error.to_string()),
            Some("missing chunk: OGF_HEADER".to_string())
        );
        assert_eq!(
            read_ogf(&chunk(OGF_HEADER, &[2, 0, 0, 0]))
                .err()
                .map(|error| error.to_string()),
            Some("unsupported OGF version 2".to_string())
        );
        assert_eq!(
            read_ogf(&chunk(OGF_HEADER, &[4, 8, 0, 0]))
                .err()
                .map(|error| error.to_string()),
            Some("unsupported OGF model type 8".to_string())
        );
        assert!(read_ogf_physics(&leaf(false)).unwrap().is_empty());
    }

    #[test]
    fn a_skinned_model_and_its_physics() {
        // Two bones, and one leaf of three vertices skinned to two bones each.
        let mut names = 2u32.to_le_bytes().to_vec();
        for (name, parent) in [("Root", ""), ("Arm", "root")] {
            names.extend_from_slice(name.as_bytes());
            names.push(0);
            names.extend_from_slice(parent.as_bytes());
            names.push(0);
            names.extend_from_slice(&[0u8; 60]);
        }
        let mut ik = Vec::new();
        for (x, mass) in [(0.0f32, 10.0f32), (0.5, 2.0)] {
            ik.extend_from_slice(&1u32.to_le_bytes());
            ik.extend_from_slice(b"objects\\metal\0");
            // A box, with flags 2.
            ik.extend_from_slice(&[1, 0, 2, 0]);
            // The box's rotation.
            ik.extend_from_slice(&floats(&[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]));
            // The box's centre and half size.
            ik.extend_from_slice(&floats(&[0.0, 0.1, 0.0, 0.2, 0.3, 0.4]));
            // The sphere.
            ik.extend_from_slice(&floats(&[0.0, 0.0, 0.0, 0.25]));
            // The cylinder.
            ik.extend_from_slice(&floats(&[0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.5, 0.1]));
            // The joint.
            ik.extend_from_slice(&2u32.to_le_bytes());
            ik.extend_from_slice(&floats(&[
                -1.0, 1.0, 0.5, 0.25, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0,
            ]));
            ik.extend_from_slice(&floats(&[3.0, 4.0]));
            ik.extend_from_slice(&1u32.to_le_bytes());
            // Break force, torque and friction.
            ik.extend_from_slice(&floats(&[100.0, 200.0, 0.7]));
            // The bind rotation and position.
            ik.extend_from_slice(&floats(&[0.0, 0.0, 0.0, x, 0.0, 0.0]));
            ik.extend_from_slice(&floats(&[mass, 0.0, 0.1, 0.0]));
        }
        let mut vertices = [&2u32.to_le_bytes()[..], &3u32.to_le_bytes()[..]].concat();
        for (p, weight) in [
            ([0.0f32, 0.0, 0.0], 0.0f32),
            ([1.0, 0.0, 0.0], 0.25),
            ([0.0, 1.0, 0.0], 1.0),
        ] {
            // Bones 0 and 1.
            vertices.extend_from_slice(&[0, 0, 1, 0]);
            vertices.extend_from_slice(&floats(&p));
            // N, T and B.
            vertices.extend_from_slice(&floats(&[0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]));
            vertices.extend_from_slice(&floats(&[weight, 0.5, 0.5]));
        }
        let mut indices = 3u32.to_le_bytes().to_vec();
        for index in [0u16, 1, 2] {
            indices.extend_from_slice(&index.to_le_bytes());
        }
        let leaf = [
            chunk(OGF_HEADER, &[4, 5, 0, 0]),
            chunk(OGF_TEXTURE, b"act\\act_arm\0models\\model\0"),
            chunk(OGF_VERTICES, &vertices),
            chunk(OGF_INDICES, &indices),
        ]
        .concat();
        let mut refs = 2u32.to_le_bytes().to_vec();
        refs.extend_from_slice(b"actors\\a\0actors\\b\0");
        let file = [
            chunk(OGF_HEADER, &[4, 3, 0, 0]),
            chunk(OGF_S_BONE_NAMES, &names),
            chunk(OGF_S_IKDATA, &ik),
            chunk(OGF_S_USERDATA, b"[x]\r\n"),
            chunk(OGF_S_MOTION_REFS2, &refs),
            chunk(OGF_CHILDREN, &chunk(0, &leaf)),
        ]
        .concat();

        let (mesh, info) = read_ogf(&file).unwrap();
        assert!(
            info.kind == OgfType::SKELETON_ANIM
                && info.skeleton
                && info.parts == 1
                && info.motion_refs == "actors\\a,actors\\b"
                && info.user_data == "[x]\r\n"
        );
        assert_eq!(mesh.bones.len(), 2);
        assert!(
            mesh.bones[0].name == "root"
                && mesh.bones[0].parent == -1
                && mesh.bones[1].name == "arm"
                && mesh.bones[1].parent == 0
        );
        assert!(mesh.bones[1].position == [0.0, 50.0, 0.0] && near(mesh.bones[1].rotation[3], 1.0));
        // Weights add up to 255 on each vertex.
        assert_eq!(
            mesh.skin
                .iter()
                .map(|s| (s.bones[..2].to_vec(), s.weights[..2].to_vec()))
                .collect::<Vec<_>>(),
            [
                (vec![0, 1], vec![255, 0]),
                (vec![0, 1], vec![191, 64]),
                (vec![0, 1], vec![0, 255])
            ]
        );
        // The file's own tangents: T = X-Ray +x (Unreal +Y), B = +y and N = +z, so
        // left-handed with sign +.
        assert_eq!(mesh.vertices[0].tangent, [0.0, 1.0, 0.0, 1.0]);

        let physics = read_ogf_physics(&file).unwrap();
        assert_eq!(physics.len(), 2);
        let arm = &physics[1];
        assert!(
            arm.name == "arm"
                && arm.parent == "root"
                && arm.material == "objects\\metal"
                && arm.shape_type == 1
                && arm.shape_flags == 2
        );
        assert!(
            arm.box_center == [0.0, 0.0, 10.0]
                && near(arm.box_half[0], 40.0)
                && near(arm.box_half[1], 20.0)
                && near(arm.box_half[2], 30.0)
                && arm.sphere_radius == 25.0
        );
        assert!(
            arm.cylinder_direction == [0.0, 0.0, 1.0]
                && arm.cylinder_height == 50.0
                && arm.cylinder_radius == 10.0
        );
        assert!(
            arm.joint_type == 2
                && arm.limits[0] == [-1.0, 1.0, 0.5, 0.25]
                && arm.spring == 3.0
                && arm.damping == 4.0
                && arm.ik_flags == 1
        );
        assert!(
            arm.break_force == 100.0
                && arm.break_torque == 200.0
                && arm.friction == 0.7
                && arm.mass == 2.0
                && arm.center_of_mass == [0.0, 0.0, 10.0]
        );
        // Bone data cut short is an error, not a guess.
        let cut = [
            chunk(OGF_HEADER, &[4, 3, 0, 0]),
            chunk(OGF_S_BONE_NAMES, &names),
            chunk(OGF_S_IKDATA, &ik[..ik.len() - 10]),
        ]
        .concat();
        assert_eq!(
            read_ogf_physics(&cut).err().map(|error| error.to_string()),
            Some("unexpected end of data".to_string())
        );
        assert!(read_ogf(&cut).is_err());
    }
}
