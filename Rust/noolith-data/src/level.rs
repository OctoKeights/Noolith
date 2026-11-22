//! X-Ray's compiled levels (`levels\<name>\level`, `level.geom`, `level.cform`)
//! to Noolith level data. The port of `Converter/NoolithData/src/Level.cpp`,
//! based on OpenXRay Common/LevelStructure.hpp,
//! Layers/xrRender_R2/r2_loader.cpp, FVisual.cpp, FProgressive.cpp,
//! FTreeVisual.cpp, Light_DB.cpp and xrCDB/xr_area.cpp (MIT, OpenXRay
//! contributors).
//!
//! The output (`<out>/levels/<name>/`):
//!
//! ```text
//! level.json            manifest: cells, tree groups with instance
//!                       transforms, collision, lights
//! cell_<x>_<y>.nmesh    static geometry merged per 100 m grid cell, one
//!                       section per material; uv1 = lightmap UV, vertex
//!                       colour = baked light (RGB) + sun/hemi (A)
//! tree_<n>.nmesh        one mesh per tree type, in its own space (placed by
//!                       instance transforms)
//! collision_<x>_<y>.nmesh
//!                       collision geometry (level.cform) per cell,
//!                       collision-only
//! ```
//!
//! All positions are in Unreal space (cm, X forward, Y right, Z up).
//!
//! `read_level_manifest` reads level.json back, for a front end to load the
//! level from.

use crate::chunks::{ByteReader, ReadError};
use crate::cpp::f32_to_i32;
use crate::file_io::{WriteError, message, write_file_atomic};
use crate::json::{JsonValue, json_escape, parse_json};
use crate::mesh::{
    Mesh, MeshMaterial, NMESH_FLAG_COLLISION_ONLY, NMESH_FLAG_LIGHTMAP_UV, NMESH_FLAG_VERTEX_COLOR,
    NmeshSection, NmeshVertex, Vec3, compute_bounds, to_unreal, to_unreal_dir, write_glb,
    write_nmesh,
};
use crate::ogf::{OgfType, make_material};
use crate::parallel::{parallel_each, parallel_map};
use crate::paths::{normalize_game_path, path_from_utf8, path_to_utf8, wildcard_match};
use crate::text::{format_g, from_game_bytes, to_game_bytes};
use crate::vfs::{Vfs, VfsError};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::{self, Write};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// Why a level could not be read or written. The messages are the C++'s.
#[derive(Debug)]
pub enum LevelError {
    /// A file ends early, or a chunk it needs is missing.
    Read(ReadError),
    /// A file could not be read from the install.
    Vfs(VfsError),
    /// The level has no "level" or no "level.geom" file. The name is the
    /// level's.
    MissingFiles(String),
    /// A visual names a vertex or index buffer that isn't there.
    ContainerOutOfRange,
    /// A visual's vertices or indices reach past their buffer.
    RangeOutOfBounds,
    /// A visual's index is past its own vertices.
    IndexOutsideVisual,
    /// The level's output folder could not be made.
    CreateFolder {
        path: PathBuf,
        source: io::Error,
    },
    Write(WriteError),
}

impl fmt::Display for LevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LevelError::Read(error) => error.fmt(f),
            LevelError::Vfs(error) => error.fmt(f),
            LevelError::MissingFiles(name) => {
                write!(f, "level {name} is missing its level or level.geom file")
            }
            LevelError::ContainerOutOfRange => f.write_str("geometry container out of range"),
            LevelError::RangeOutOfBounds => f.write_str("geometry range out of bounds"),
            LevelError::IndexOutsideVisual => f.write_str("index outside the visual's vertices"),
            LevelError::CreateFolder { path, source } => {
                write!(
                    f,
                    "cannot create {}: {}",
                    path_to_utf8(path),
                    message(source)
                )
            }
            LevelError::Write(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for LevelError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LevelError::Read(error) => Some(error),
            LevelError::Vfs(error) => Some(error),
            LevelError::CreateFolder { source, .. } => Some(source),
            LevelError::Write(error) => Some(error),
            LevelError::MissingFiles(_)
            | LevelError::ContainerOutOfRange
            | LevelError::RangeOutOfBounds
            | LevelError::IndexOutsideVisual => None,
        }
    }
}

impl From<ReadError> for LevelError {
    fn from(error: ReadError) -> LevelError {
        LevelError::Read(error)
    }
}

impl From<VfsError> for LevelError {
    fn from(error: VfsError) -> LevelError {
        LevelError::Vfs(error)
    }
}

impl From<WriteError> for LevelError {
    fn from(error: WriteError) -> LevelError {
        LevelError::Write(error)
    }
}

/// For the callers that still report errors as text.
impl From<LevelError> for String {
    fn from(error: LevelError) -> String {
        error.to_string()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelLight {
    /// 1 for a point, 2 a spot and 3 directional (the sun).
    pub light_type: u32,
    /// Linear RGB (X-Ray's "diffuse").
    pub color: [f32; 3],
    /// In Unreal space, cm.
    pub position: [f32; 3],
    /// In Unreal space.
    pub direction: [f32; 3],
    /// In cm.
    pub range: f32,
    /// Spot falloff exponent (`Flight::falloff`).
    pub falloff: f32,
    /// Constant, linear and quadratic attenuation (`Flight::attenuation0..2`).
    pub attenuation: [f32; 3],
    /// Inner spot cone angle in radians (`Flight::theta`).
    pub theta: f32,
    /// Outer spot cone angle in radians (`Flight::phi`).
    pub phi: f32,
    /// The X-Ray light controller (light group) id.
    pub controller: u32,
}

impl Default for LevelLight {
    fn default() -> LevelLight {
        LevelLight {
            light_type: 1,
            color: [1.0; 3],
            position: [0.0; 3],
            direction: [0.0; 3],
            range: 0.0,
            falloff: 0.0,
            attenuation: [0.0; 3],
            theta: 0.0,
            phi: 0.0,
            controller: 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelTreeGroup {
    /// The tree's geometry, in its own space.
    pub mesh: Mesh,
    /// Row-major 3x4 transforms (rows: the X, Y and Z axes, then the translation),
    /// in Unreal space.
    pub instances: Vec<[f32; 12]>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelCell {
    pub x: i32,
    pub y: i32,
    pub mesh: Mesh,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelData {
    pub name: String,
    pub xrlc_version: u16,
    pub cells: Vec<LevelCell>,
    pub trees: Vec<LevelTreeGroup>,
    pub collision: Vec<LevelCell>,
    pub lights: Vec<LevelLight>,
    pub visuals_total: usize,
    pub visuals_skipped: usize,
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LevelWriteReport {
    pub files: usize,
    pub bytes: u64,
    pub triangles: usize,
    pub collision_triangles: usize,
    pub tree_instances: usize,
}

// Level file chunks (Common/LevelStructure.hpp).
const FSL_HEADER: u32 = 1;
const FSL_SHADERS: u32 = 2;
const FSL_VISUALS: u32 = 3;
const FSL_LIGHT_DYNAMIC: u32 = 6;
const FSL_VB: u32 = 9;
const FSL_IB: u32 = 10;
const FSL_SWIS: u32 = 11;

// OGF chunks used by level visuals.
const OGF_HEADER: u32 = 1;
const OGF_SWIDATA: u32 = 6;
const OGF_TREEDEF2: u32 = 12;
const OGF_SWICONTAINER: u32 = 20;
const OGF_GCONTAINER: u32 = 21;

// `D3DDECLTYPE`.
const T_FLOAT1: u8 = 0;
const T_FLOAT2: u8 = 1;
const T_FLOAT3: u8 = 2;
const T_FLOAT4: u8 = 3;
const T_D3DCOLOR: u8 = 4;
const T_UBYTE4: u8 = 5;
const T_SHORT2: u8 = 6;
const T_SHORT4: u8 = 7;
const T_UBYTE4N: u8 = 8;
const T_SHORT2N: u8 = 9;
const T_SHORT4N: u8 = 10;
const T_USHORT2N: u8 = 11;
const T_USHORT4N: u8 = 12;
const T_FLOAT16_2: u8 = 15;
const T_FLOAT16_4: u8 = 16;
const T_UNUSED: u8 = 17;

// `D3DDECLUSAGE`.
const U_POSITION: u8 = 0;
const U_NORMAL: u8 = 3;
const U_TEXCOORD: u8 = 5;
const U_TANGENT: u8 = 6;
const U_BINORMAL: u8 = 7;
const U_COLOR: u8 = 10;

/// `FTreeVisual_quant` = 32768 / 16.
const TREE_TC_SCALE: f32 = 1.0 / 2048.0;
/// `unpack_tc_base`.
const BASE_TC_SCALE: f32 = 32.0 / 32768.0;
/// `unpack_tc_lmap`.
const LMAP_TC_SCALE: f32 = 1.0 / 32768.0;

#[derive(Clone, Copy)]
struct Element {
    offset: u16,
    kind: u8,
    usage: u8,
    usage_index: u8,
}

#[derive(Default)]
struct VertexBuffer<'a> {
    decl: Vec<Element>,
    count: u32,
    stride: u32,
    data: &'a [u8],
}

#[derive(Default)]
struct IndexBuffer<'a> {
    count: u32,
    data: &'a [u8],
}

#[derive(Clone, Copy, Default)]
struct SlideWindow {
    offset: u32,
    tris: u16,
}

/// The part of a vertex buffer and of an index buffer that a visual draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct GeometryRange {
    vertex_buffer: u32,
    first_vertex: u32,
    vertex_count: u32,
    index_buffer: u32,
    first_index: u32,
    triangles: u32,
}

/// A tree visual's geometry and shader, which its instances share.
type TreeKey = (GeometryRange, u16);

fn type_size(kind: u8) -> u32 {
    match kind {
        T_FLOAT1 => 4,
        T_FLOAT2 => 8,
        T_FLOAT3 => 12,
        T_FLOAT4 => 16,
        T_SHORT4 | T_SHORT4N | T_USHORT4N | T_FLOAT16_4 => 8,
        T_UNUSED => 0,
        _ => 4,
    }
}

fn half(h: u16) -> f32 {
    let (s, e, m) = ((h >> 15) & 1, i32::from((h >> 10) & 31), h & 1023);
    // A power of two times the mantissa: exact, as `ldexp` is.
    let v = if e == 0 {
        f32::from(m) * 2f32.powi(-24)
    } else if e == 31 {
        if m != 0 { f32::NAN } else { f32::INFINITY }
    } else {
        f32::from(m | 1024) * 2f32.powi(e - 25)
    };
    if s != 0 { -v } else { v }
}

/// Reads one element as D3D would hand it to a vertex shader.
fn read_element(p: &[u8], kind: u8, out: &mut [f32; 4]) {
    *out = [0.0, 0.0, 0.0, 1.0];
    let s16 = |i: usize| i16::from_le_bytes([p[i * 2], p[i * 2 + 1]]);
    let u16 = |i: usize| u16::from_le_bytes([p[i * 2], p[i * 2 + 1]]);
    match kind {
        T_FLOAT1 | T_FLOAT2 | T_FLOAT3 | T_FLOAT4 => {
            for i in 0..(type_size(kind) / 4) as usize {
                out[i] = f32::from_le_bytes([p[i * 4], p[i * 4 + 1], p[i * 4 + 2], p[i * 4 + 3]]);
            }
        }
        // An ARGB dword to (R, G, B, A).
        T_D3DCOLOR => {
            *out = [
                f32::from(p[2]) / 255.0,
                f32::from(p[1]) / 255.0,
                f32::from(p[0]) / 255.0,
                f32::from(p[3]) / 255.0,
            ]
        }
        T_UBYTE4 => {
            for i in 0..4 {
                out[i] = f32::from(p[i]);
            }
        }
        T_UBYTE4N => {
            for i in 0..4 {
                out[i] = f32::from(p[i]) / 255.0;
            }
        }
        T_SHORT2 => {
            out[0] = f32::from(s16(0));
            out[1] = f32::from(s16(1));
        }
        T_SHORT4 => {
            for (i, v) in out.iter_mut().enumerate().take(4) {
                *v = f32::from(s16(i));
            }
        }
        T_SHORT2N => {
            out[0] = f32::from(s16(0)) / 32767.0;
            out[1] = f32::from(s16(1)) / 32767.0;
        }
        T_SHORT4N => {
            for (i, v) in out.iter_mut().enumerate().take(4) {
                *v = f32::from(s16(i)) / 32767.0;
            }
        }
        T_USHORT2N => {
            out[0] = f32::from(u16(0)) / 65535.0;
            out[1] = f32::from(u16(1)) / 65535.0;
        }
        T_USHORT4N => {
            for (i, v) in out.iter_mut().enumerate().take(4) {
                *v = f32::from(u16(i)) / 65535.0;
            }
        }
        T_FLOAT16_2 => {
            out[0] = half(u16(0));
            out[1] = half(u16(1));
        }
        T_FLOAT16_4 => {
            for (i, v) in out.iter_mut().enumerate().take(4) {
                *v = half(u16(i));
            }
        }
        _ => {}
    }
}

fn normalize3(v: &mut [f32; 3]) {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-12 {
        for c in v {
            *c /= l;
        }
    }
}

/// Returns a colour channel as a byte: `clamp(lround(f * 255), 0, 255)`. What
/// `lround` cannot give as a long comes out of the C++ build as the lowest long
/// there is, so as 0.
fn color_byte(f: f32) -> u8 {
    let v = f * 255.0;
    if v.is_nan() || v.abs() >= 9_223_372_036_854_775_808.0 {
        return 0;
    }
    (v.round() as i64).clamp(0, 255) as u8
}

/// What a vertex's declaration elements hold, with the type each direction and
/// texture coordinate was stored as (`T_UNUSED` where it is absent).
struct VertexElements {
    pos: [f32; 4],
    nrm: [f32; 4],
    tan: [f32; 4],
    bin: [f32; 4],
    tc0: [f32; 4],
    tc1: Option<[f32; 4]>,
    col: Option<[f32; 4]>,
    tc0_type: u8,
    tc1_type: u8,
    n_type: u8,
    t_type: u8,
}

impl VertexElements {
    fn read(vb: &VertexBuffer, index: u32) -> VertexElements {
        let base = &vb.data[index as usize * vb.stride as usize..];
        let mut e = VertexElements {
            pos: [0.0, 0.0, 0.0, 1.0],
            nrm: [0.5, 1.0, 0.5, 1.0],
            tan: [1.0, 0.5, 0.5, 0.0],
            bin: [0.5, 0.5, 1.0, 0.0],
            tc0: [0.0; 4],
            tc1: None,
            col: None,
            tc0_type: T_UNUSED,
            tc1_type: T_UNUSED,
            n_type: T_UNUSED,
            t_type: T_UNUSED,
        };
        for element in &vb.decl {
            let p = &base[usize::from(element.offset)..];
            let kind = element.kind;
            match (element.usage, element.usage_index) {
                (U_POSITION, _) => read_element(p, kind, &mut e.pos),
                (U_NORMAL, _) => {
                    read_element(p, kind, &mut e.nrm);
                    e.n_type = kind;
                }
                (U_TANGENT, _) => {
                    read_element(p, kind, &mut e.tan);
                    e.t_type = kind;
                }
                (U_BINORMAL, _) => read_element(p, kind, &mut e.bin),
                (U_TEXCOORD, 0) => {
                    read_element(p, kind, &mut e.tc0);
                    e.tc0_type = kind;
                }
                (U_TEXCOORD, 1) => {
                    read_element(p, kind, e.tc1.get_or_insert([0.0; 4]));
                    e.tc1_type = kind;
                }
                (U_COLOR, 0) => read_element(p, kind, e.col.get_or_insert([1.0; 4])),
                _ => {}
            }
        }
        e
    }

    /// The base texture coordinates: a tree's, a level's short ones (whose
    /// fractions are in the tangent's and binormal's alphas), or floats.
    fn base_uv(&self, tree: bool) -> [f32; 2] {
        let short = self.tc0_type == T_SHORT2 || self.tc0_type == T_SHORT4;
        if tree && short {
            [self.tc0[0] * TREE_TC_SCALE, self.tc0[1] * TREE_TC_SCALE]
        } else if short {
            // (tc + (T.w, B.w)) * 32/32768.
            let colour = self.t_type == T_D3DCOLOR;
            let du = if colour { self.tan[3] } else { 0.0 };
            let dv = if colour { self.bin[3] } else { 0.0 };
            [
                (self.tc0[0] + du) * BASE_TC_SCALE,
                (self.tc0[1] + dv) * BASE_TC_SCALE,
            ]
        } else {
            [self.tc0[0], self.tc0[1]]
        }
    }

    /// The lightmap's texture coordinates, or the base ones if there are none.
    fn lightmap_uv(&self, base: [f32; 2]) -> [f32; 2] {
        match self.tc1 {
            Some(tc1) if self.tc1_type == T_SHORT2 || self.tc1_type == T_SHORT4 => {
                [tc1[0] * LMAP_TC_SCALE, tc1[1] * LMAP_TC_SCALE]
            }
            Some(tc1) => [tc1[0], tc1[1]],
            None => base,
        }
    }
}

/// Returns a direction from an element: unpacked from 0..1 if it was stored as
/// bytes, and normalised.
fn unpack_dir(v: &[f32; 4], kind: u8) -> [f32; 3] {
    let mut out = [v[0], v[1], v[2]];
    if kind == T_D3DCOLOR || kind == T_UBYTE4N {
        for c in &mut out {
            *c = *c * 2.0 - 1.0;
        }
    }
    normalize3(&mut out);
    out
}

fn decode_vertex(vb: &VertexBuffer, index: u32, tree: bool) -> NmeshVertex {
    let e = VertexElements::read(vb, index);
    // A direction that isn't in the declaration is unpacked as bytes would be.
    let stored = |kind: u8| if kind == T_UNUSED { T_D3DCOLOR } else { kind };
    let n = unpack_dir(&e.nrm, stored(e.n_type));
    let t = unpack_dir(&e.tan, stored(e.t_type));
    let b = unpack_dir(&e.bin, stored(e.t_type));
    let [u, v] = e.base_uv(tree);
    let [lu, lv] = e.lightmap_uv([u, v]);
    let (pos, nrm, n_type) = (e.pos, e.nrm, e.n_type);
    let col = e.col;
    let p = to_unreal(pos[0], pos[1], pos[2]);
    let n = to_unreal_dir(n[0], n[1], n[2]);
    let t = to_unreal_dir(t[0], t[1], t[2]);
    let b = to_unreal_dir(b[0], b[1], b[2]);
    let c = [
        n.y * t.z - n.z * t.y,
        n.z * t.x - n.x * t.z,
        n.x * t.y - n.y * t.x,
    ];
    NmeshVertex {
        position: [p.x, p.y, p.z],
        normal: [n.x, n.y, n.z],
        tangent: [
            t.x,
            t.y,
            t.z,
            if (c[0] * b.x + c[1] * b.y + c[2] * b.z) < 0.0 {
                -1.0
            } else {
                1.0
            },
        ],
        uv0: [u, v],
        uv1: [lu, lv],
        color: [
            col.map_or(255, |col| color_byte(col[0])),
            col.map_or(255, |col| color_byte(col[1])),
            col.map_or(255, |col| color_byte(col[2])),
            // Hemi occlusion.
            if n_type == T_D3DCOLOR {
                color_byte(nrm[3])
            } else {
                255
            },
        ],
    }
}

#[derive(Default)]
struct Geometry<'a> {
    vbs: Vec<VertexBuffer<'a>>,
    ibs: Vec<IndexBuffer<'a>>,
    swis: Vec<Vec<SlideWindow>>,
}

fn load_geometry(file: &[u8]) -> Result<Geometry<'_>, ReadError> {
    let root = ByteReader::new(file);
    let mut g = Geometry::default();
    {
        let mut r = root.require_chunk(FSL_VB, "level.geom VB")?;
        let count = r.u32()? as usize;
        r.need_items(count, 8 + 4)?; // at least D3DDECL_END and the vertex count each
        for _ in 0..count {
            let mut vb = VertexBuffer::default();
            for _ in 0..64 {
                let stream = r.u16()?;
                let offset = r.u16()?;
                let kind = r.u8()?;
                let _method = r.u8()?;
                let usage = r.u8()?;
                let usage_index = r.u8()?;
                if stream == 0xFF || kind == T_UNUSED {
                    break;
                }
                vb.decl.push(Element {
                    offset,
                    kind,
                    usage,
                    usage_index,
                });
                vb.stride = vb.stride.max(u32::from(offset) + type_size(kind));
            }
            vb.count = r.u32()?;
            let size = (u64::from(vb.count) * u64::from(vb.stride)) as usize;
            let data = r.rest();
            r.skip(size)?;
            vb.data = &data[..size];
            g.vbs.push(vb);
        }
    }
    {
        let mut r = root.require_chunk(FSL_IB, "level.geom IB")?;
        let count = r.u32()? as usize;
        r.need_items(count, 4)?;
        for _ in 0..count {
            let count = r.u32()?;
            let size = count as usize * 2;
            let data = r.rest();
            r.skip(size)?;
            g.ibs.push(IndexBuffer {
                count,
                data: &data[..size],
            });
        }
    }
    if let Some(mut r) = root.chunk(FSL_SWIS) {
        let count = r.u32()? as usize;
        r.need_items(count, 16 + 4)?;
        for _ in 0..count {
            r.skip(16)?;
            let n = r.u32()? as usize;
            r.need_items(n, 8)?; // FSlideWindow
            let mut swi = Vec::with_capacity(n);
            for _ in 0..n {
                let offset = r.u32()?;
                let tris = r.u16()?;
                let _verts = r.u16()?;
                swi.push(SlideWindow { offset, tris });
            }
            g.swis.push(swi);
        }
    }
    Ok(g)
}

fn index_at(ib: &IndexBuffer, i: u32) -> u16 {
    let at = i as usize * 2;
    u16::from_le_bytes([ib.data[at], ib.data[at + 1]])
}

/// Extracts a visual's vertices and triangles as a mesh.
fn extract_mesh(
    g: &Geometry,
    range: GeometryRange,
    tree: bool,
    material: &MeshMaterial,
) -> Result<Mesh, LevelError> {
    let (Some(vb), Some(ib)) = (
        g.vbs.get(range.vertex_buffer as usize),
        g.ibs.get(range.index_buffer as usize),
    ) else {
        return Err(LevelError::ContainerOutOfRange);
    };
    if u64::from(range.first_vertex) + u64::from(range.vertex_count) > u64::from(vb.count)
        || u64::from(range.first_index) + u64::from(range.triangles) * 3 > u64::from(ib.count)
    {
        return Err(LevelError::RangeOutOfBounds);
    }
    let mut m = Mesh {
        vertices: (0..range.vertex_count)
            .map(|i| decode_vertex(vb, range.first_vertex + i, tree))
            .collect(),
        indices: (0..range.triangles * 3)
            .map(|i| u32::from(index_at(ib, range.first_index + i)))
            .collect(),
        flags: NMESH_FLAG_LIGHTMAP_UV | NMESH_FLAG_VERTEX_COLOR,
        ..Mesh::default()
    };
    if m.indices.iter().any(|&index| index >= range.vertex_count) {
        return Err(LevelError::IndexOutsideVisual);
    }
    m.sections.push(NmeshSection {
        first_index: 0,
        index_count: m.indices.len() as u32,
        material_index: 0,
    });
    m.materials.push(material.clone());
    Ok(m)
}

fn cell_of(x: f32, y: f32, cell_size: f32) -> (i32, i32) {
    (
        f32_to_i32((x / cell_size).floor()),
        f32_to_i32((y / cell_size).floor()),
    )
}

fn float_list(v: &[f32]) -> String {
    v.iter()
        .map(|&f| format_g(f64::from(f), 6))
        .collect::<Vec<_>>()
        .join(",")
}

fn write_file(path: &Path, data: &[u8], report: &mut LevelWriteReport) -> Result<(), WriteError> {
    write_file_atomic(path, data)?;
    report.files += 1;
    report.bytes += data.len() as u64;
    Ok(())
}

/// Returns the level names in an install: folders under `levels\` that have a
/// compiled "level" file.
pub fn list_levels(vfs: &Vfs) -> Vec<String> {
    let mut names = BTreeSet::new();
    for path in vfs.files().keys() {
        if wildcard_match("levels\\*\\level", path) {
            let rest = &path[7..];
            if rest.find('\\') == rest.rfind('\\') {
                names.insert(rest[..rest.find('\\').unwrap_or(rest.len())].to_string());
            }
        }
    }
    names.into_iter().collect()
}

/// Returns the chunks of a list numbered 0, 1, 2, ...: what `ByteReader::chunk`
/// finds for each id (the first chunk of that id, and none after a chunk that
/// says it is longer than the data), found in one pass.
fn numbered_chunks<'a>(list: &ByteReader<'a>) -> HashMap<u32, &'a [u8]> {
    let data = list.data();
    let mut found = HashMap::new();
    let mut p = 0usize;
    while p + 8 <= data.len() {
        let id = u32::from_le_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]) & 0x7FFF_FFFF;
        let size =
            u32::from_le_bytes([data[p + 4], data[p + 5], data[p + 6], data[p + 7]]) as usize;
        p += 8;
        if size > data.len() - p {
            break;
        }
        found.entry(id).or_insert(&data[p..p + size]);
        p += size;
    }
    found
}

/// Reads the level's shaders ("shader/texture1,texture2", where entry 0 is
/// reserved) as materials. A texture in the level's folder (its lightmaps,
/// "lmap#1_1", are always there) is named with the folder.
fn read_shaders(root: &ByteReader, vfs: &Vfs, dir: &str) -> Result<Vec<MeshMaterial>, ReadError> {
    let mut r = root.require_chunk(FSL_SHADERS, "shaders")?;
    let count = r.u32()?;
    let mut shaders = Vec::new();
    for _ in 0..count {
        let entry = r.string_z();
        let Some((shader, list)) = entry.split_once('/') else {
            shaders.push(MeshMaterial::default());
            continue;
        };
        let textures: Vec<String> = list
            .split(',')
            .filter(|texture| !texture.is_empty())
            .map(|texture| {
                let lower = normalize_game_path(texture);
                if vfs.find(&format!("{dir}{lower}.dds")).is_some() || lower.starts_with("lmap#") {
                    format!("{dir}{lower}")
                } else {
                    texture.to_string()
                }
            })
            .collect();
        shaders.push(make_material(shader, &textures.join(",")));
    }
    Ok(shaders)
}

/// Reads the visuals into a level: static geometry into cells by where its
/// centre is, and trees into groups by their geometry and shader.
struct VisualReader<'a> {
    geometry: &'a Geometry<'a>,
    shaders: &'a [MeshMaterial],
    cell_size: f32,
    cells: BTreeMap<(i32, i32), Mesh>,
    tree_groups: HashMap<TreeKey, usize>,
}

impl VisualReader<'_> {
    fn read(&mut self, v: &ByteReader, level: &mut LevelData) -> Result<(), LevelError> {
        let mut h = v.require_chunk(OGF_HEADER, "OGF_HEADER")?;
        h.u8()?;
        let kind = OgfType(h.u8()?);
        let shader_id = h.u16()?;
        if !matches!(
            kind,
            OgfType::NORMAL | OgfType::PROGRESSIVE | OgfType::TREE_ST | OgfType::TREE_PM
        ) {
            if kind != OgfType::HIERARCHY && kind != OgfType::LOD {
                level.visuals_skipped += 1;
            }
            return Ok(()); // hierarchies and LOD billboards only group other visuals
        }
        let Some(mut gc) = v.chunk(OGF_GCONTAINER) else {
            level.visuals_skipped += 1;
            return Ok(());
        };
        let (vertex_buffer, first_vertex, vertex_count) = (gc.u32()?, gc.u32()?, gc.u32()?);
        let (index_buffer, first_index, index_count) = (gc.u32()?, gc.u32()?, gc.u32()?);
        let mut range = GeometryRange {
            vertex_buffer,
            first_vertex,
            vertex_count,
            index_buffer,
            first_index,
            triangles: index_count / 3,
        };
        // The highest level of detail: the first sliding window.
        if kind == OgfType::PROGRESSIVE {
            if let Some(mut swi) = v.chunk(OGF_SWIDATA) {
                swi.skip(16)?;
                if swi.u32()? > 0 {
                    range.first_index = first_index.wrapping_add(swi.u32()?);
                    range.triangles = u32::from(swi.u16()?);
                }
            }
        } else if kind == OgfType::TREE_PM
            && let Some(mut sc) = v.chunk(OGF_SWICONTAINER)
        {
            let swi_id = sc.u32()? as usize;
            if let Some(first) = self.geometry.swis.get(swi_id).and_then(|swi| swi.first()) {
                range.first_index = first_index.wrapping_add(first.offset);
                range.triangles = u32::from(first.tris);
            }
        }

        let no_material = MeshMaterial::default();
        let material = self
            .shaders
            .get(usize::from(shader_id))
            .unwrap_or(&no_material);
        if kind == OgfType::TREE_ST || kind == OgfType::TREE_PM {
            let mut td = v.require_chunk(OGF_TREEDEF2, "OGF_TREEDEF2")?;
            let mut m = [0.0f32; 16];
            for value in &mut m {
                *value = td.f32()?;
            }
            let group = self.tree_group(range, shader_id, material, level)?;
            // X-Ray's rows i (0-2), j (4-6), k (8-10) and c (12-14). Unreal's rows are X =
            // perm(k), Y = perm(i) and Z = perm(j).
            let perm = |o: usize, s: f32| [m[o + 2] * s, m[o] * s, m[o + 1] * s];
            let (x, y, z, t) = (perm(8, 1.0), perm(0, 1.0), perm(4, 1.0), perm(12, 100.0));
            level.trees[group].instances.push([
                x[0], x[1], x[2], y[0], y[1], y[2], z[0], z[1], z[2], t[0], t[1], t[2],
            ]);
        } else {
            let part = extract_mesh(self.geometry, range, false, material)?;
            let (mn, mx) = compute_bounds(&part);
            let centre = cell_of((mn[0] + mx[0]) * 0.5, (mn[1] + mx[1]) * 0.5, self.cell_size);
            self.cells.entry(centre).or_default().append(&part);
        }
        Ok(())
    }

    /// Returns the tree group of this geometry and shader, made the first time.
    fn tree_group(
        &mut self,
        range: GeometryRange,
        shader_id: u16,
        material: &MeshMaterial,
        level: &mut LevelData,
    ) -> Result<usize, LevelError> {
        let key = (range, shader_id);
        if let Some(&group) = self.tree_groups.get(&key) {
            return Ok(group);
        }
        let mut mesh = extract_mesh(self.geometry, range, true, material)?;
        mesh.flags &= !NMESH_FLAG_LIGHTMAP_UV;
        self.tree_groups.insert(key, level.trees.len());
        level.trees.push(LevelTreeGroup {
            mesh,
            instances: Vec::new(),
        });
        Ok(level.trees.len() - 1)
    }
}

/// A collision cell while level.cform is read.
#[derive(Default)]
struct CollisionCell {
    mesh: Mesh,
    /// level.cform's vertex index to the cell's.
    remap: HashMap<u32, u32>,
    /// Game material index to indices.
    by_material: BTreeMap<u32, Vec<u32>>,
}

/// Reads level.cform, the collision: a header {version, vertcount, facecount,
/// aabb}, Fvector[] and TRI{u32 v[3], u32 data}[], into cells by where each
/// triangle's centre is, with a section per game material.
fn read_collision(cform: &[u8], cell_size: f32) -> Result<Vec<LevelCell>, ReadError> {
    let mut r = ByteReader::new(cform);
    r.u32()?;
    let vcount = r.u32()?;
    let fcount = r.u32()?;
    r.skip(24)?;
    r.need_items(vcount as usize, 12)?;
    let mut verts: Vec<Vec3> = Vec::with_capacity(vcount as usize);
    for _ in 0..vcount {
        let p = [r.f32()?, r.f32()?, r.f32()?];
        verts.push(to_unreal(p[0], p[1], p[2]));
    }
    let mut collision_cells: BTreeMap<(i32, i32), CollisionCell> = BTreeMap::new();
    for _ in 0..fcount {
        if r.remaining() < 16 {
            return Err(ReadError::UnexpectedEnd);
        }
        let tri = [r.u32()?, r.u32()?, r.u32()?, r.u32()?];
        if tri[0] >= vcount || tri[1] >= vcount || tri[2] >= vcount {
            continue;
        }
        let (a, b, c) = (
            verts[tri[0] as usize],
            verts[tri[1] as usize],
            verts[tri[2] as usize],
        );
        let cx = (a.x + b.x + c.x) / 3.0;
        let cy = (a.y + b.y + c.y) / 3.0;
        let cell = collision_cells
            .entry(cell_of(cx, cy, cell_size))
            .or_default();
        for &corner in &tri[..3] {
            let next = cell.mesh.vertices.len() as u32;
            let index = *cell.remap.entry(corner).or_insert_with(|| {
                let p = verts[corner as usize];
                cell.mesh.vertices.push(NmeshVertex {
                    position: [p.x, p.y, p.z],
                    normal: [0.0, 0.0, 1.0],
                    tangent: [1.0, 0.0, 0.0, 1.0],
                    ..Default::default()
                });
                next
            });
            // `CDB::TRI`: material:14 (the game material id, which the game turns into an
            // index on load, `CLevel::Load_GameSpecific_CFORM`), suppress_shadows:1,
            // suppress_wm:1 and sector:16.
            cell.by_material
                .entry(tri[3] & 0x3FFF)
                .or_default()
                .push(index);
        }
    }
    // One section per game material ("gamemtl:<id>"), so that footsteps and detail
    // placement can tell what a triangle is made of.
    let mut collision = Vec::new();
    for ((x, y), mut cell) in collision_cells {
        cell.mesh.flags = NMESH_FLAG_COLLISION_ONLY;
        for (mtl, indices) in &cell.by_material {
            let first = cell.mesh.indices.len() as u32;
            cell.mesh.indices.extend_from_slice(indices);
            cell.mesh.sections.push(NmeshSection {
                first_index: first,
                index_count: indices.len() as u32,
                material_index: cell.mesh.materials.len() as u32,
            });
            cell.mesh.materials.push(MeshMaterial {
                shader: format!("gamemtl:{mtl}"),
                ..Default::default()
            });
        }
        collision.push(LevelCell {
            x,
            y,
            mesh: cell.mesh,
        });
    }
    Ok(collision)
}

/// Reads the static lights: u32 controller + Flight {type, diffuse, specular,
/// ambient, position, direction, range, ...}.
fn read_lights(mut lights: ByteReader) -> Result<Vec<LevelLight>, ReadError> {
    const ELEMENT: usize = 4 + 104;
    let mut out = Vec::new();
    for _ in 0..lights.size() / ELEMENT {
        let mut e = lights.sub(ELEMENT)?;
        let controller = e.u32()?;
        let light_type = e.u32()?;
        let diffuse = [e.f32()?, e.f32()?, e.f32()?, e.f32()?];
        e.skip(32)?; // specular, ambient
        let pos = [e.f32()?, e.f32()?, e.f32()?];
        let direction = [e.f32()?, e.f32()?, e.f32()?];
        let range = e.f32()? * 100.0;
        let falloff = e.f32()?;
        let attenuation = [e.f32()?, e.f32()?, e.f32()?];
        let theta = e.f32()?;
        let phi = e.f32()?;
        let p = to_unreal(pos[0], pos[1], pos[2]);
        let d = to_unreal_dir(direction[0], direction[1], direction[2]);
        out.push(LevelLight {
            light_type,
            color: [diffuse[0], diffuse[1], diffuse[2]],
            position: [p.x, p.y, p.z],
            direction: [d.x, d.y, d.z],
            range,
            falloff,
            attenuation,
            theta,
            phi,
            controller,
        });
    }
    Ok(out)
}

/// Reads a level. `cell_size` is in cm (the converter's is 100 m: 10000), and
/// `threads` is how many to use (0 for one per core).
pub fn read_level(
    vfs: &Vfs,
    level_name: &str,
    cell_size: f32,
    threads: usize,
) -> Result<LevelData, LevelError> {
    let mut level = LevelData {
        name: normalize_game_path(level_name),
        ..Default::default()
    };
    let dir = format!("levels\\{}\\", level.name);
    let (Some(level_file), Some(geom_file)) = (
        vfs.find(&format!("{dir}level")),
        vfs.find(&format!("{dir}level.geom")),
    ) else {
        return Err(LevelError::MissingFiles(level.name));
    };

    let level_bytes = vfs.read(level_file)?;
    let root = ByteReader::new(&level_bytes);
    if let Some(mut h) = root.chunk(FSL_HEADER) {
        level.xrlc_version = h.u16()?;
    }
    let shaders = read_shaders(&root, vfs, &dir)?;
    let geom_bytes = vfs.read(geom_file)?;
    let geometry = load_geometry(&geom_bytes)?;

    let visuals = root.require_chunk(FSL_VISUALS, "visuals")?;
    let visual_chunks = numbered_chunks(&visuals);
    let mut reader = VisualReader {
        geometry: &geometry,
        shaders: &shaders,
        cell_size,
        cells: BTreeMap::new(),
        tree_groups: HashMap::new(),
    };
    for (id, &chunk) in (0u32..).map_while(|id| visual_chunks.get(&id).map(|chunk| (id, chunk))) {
        level.visuals_total += 1;
        if let Err(error) = reader.read(&ByteReader::new(chunk), &mut level) {
            level.visuals_skipped += 1;
            if level.warnings.len() < 50 {
                level.warnings.push(format!("visual {id}: {error}"));
            }
        }
    }
    level.cells = reader
        .cells
        .into_iter()
        .map(|((x, y), mesh)| LevelCell { x, y, mesh })
        .collect();
    let cells: Vec<Mutex<&mut LevelCell>> = level.cells.iter_mut().map(Mutex::new).collect();
    parallel_each(cells.len(), threads, |i| {
        cells[i]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .mesh
            .merge_sections();
    });
    drop(cells);

    if let Some(cform_file) = vfs.find(&format!("{dir}level.cform")) {
        level.collision = read_collision(&vfs.read(cform_file)?, cell_size)?;
    }
    if let Some(lights) = root.chunk(FSL_LIGHT_DYNAMIC) {
        level.lights = read_lights(lights)?;
    }
    Ok(level)
}

/// A level's files, encoded: .nmesh and .glb data for each cell and tree group,
/// and .nmesh data for each collision cell.
struct EncodedLevel {
    cells: Vec<(Vec<u8>, Option<Vec<u8>>)>,
    trees: Vec<(Vec<u8>, Option<Vec<u8>>)>,
    collision: Vec<Vec<u8>>,
}

impl EncodedLevel {
    /// Encodes every file on all cores.
    fn new(level: &LevelData, write_glb_too: bool, threads: usize) -> EncodedLevel {
        let meshes: Vec<(&Mesh, bool)> = level
            .cells
            .iter()
            .map(|cell| (&cell.mesh, write_glb_too))
            .chain(level.trees.iter().map(|tree| (&tree.mesh, write_glb_too)))
            .chain(level.collision.iter().map(|cell| (&cell.mesh, false)))
            .collect();
        let mut files = parallel_map(meshes.len(), threads, |i| {
            let (mesh, glb) = meshes[i];
            (write_nmesh(mesh), glb.then(|| write_glb(mesh)))
        })
        .into_iter();
        let mut take = |count: usize| files.by_ref().take(count).collect::<Vec<_>>();
        let cells = take(level.cells.len());
        let trees = take(level.trees.len());
        let collision = take(level.collision.len())
            .into_iter()
            .map(|(nmesh, _)| nmesh)
            .collect();
        EncodedLevel {
            cells,
            trees,
            collision,
        }
    }
}

/// Writes a mesh's .nmesh (and .glb, if there is one) as `name`.
fn write_mesh_files(
    dir: &Path,
    name: &str,
    (nmesh, glb): &(Vec<u8>, Option<Vec<u8>>),
    report: &mut LevelWriteReport,
) -> Result<(), WriteError> {
    write_file(&dir.join(format!("{name}.nmesh")), nmesh, report)?;
    if let Some(glb) = glb {
        write_file(&dir.join(format!("{name}.glb")), glb, report)?;
    }
    Ok(())
}

/// Writes level.json and the .nmesh files to `<out_root>/levels/<name>/` (plus
/// .glb copies if asked), encoding them on `threads` threads (0 for one per
/// core). level.json is written last.
pub fn write_level(
    level: &LevelData,
    out_root: &Path,
    write_glb_too: bool,
    threads: usize,
) -> Result<LevelWriteReport, LevelError> {
    let mut report = LevelWriteReport::default();
    let dir = out_root.join("levels").join(path_from_utf8(&level.name));
    std::fs::create_dir_all(&dir).map_err(|source| LevelError::CreateFolder {
        path: dir.clone(),
        source,
    })?;
    let encoded = EncodedLevel::new(level, write_glb_too, threads);
    // Each list's items come after "\n" or ",\n". Writing to a String can't fail.
    let separator = |i: usize| if i == 0 { "\n" } else { ",\n" };

    // The level's name is a game string, so the text is one too, and is written as
    // its bytes.
    let mut json = format!(
        "{{\n  \"format\": \"noolith-level\",\n  \"version\": 1,\n  \"name\": \"{}\",\n  \"xrlcVersion\": {},\n  \"cells\": [",
        json_escape(&level.name),
        level.xrlc_version
    );
    for (i, (c, files)) in level.cells.iter().zip(&encoded.cells).enumerate() {
        let name = format!("cell_{}_{}", c.x, c.y);
        write_mesh_files(&dir, &name, files, &mut report)?;
        let (mn, mx) = compute_bounds(&c.mesh);
        let _ = write!(
            json,
            "{}    {{\"mesh\": \"{name}.nmesh\", \"triangles\": {}, \"min\": [{}], \"max\": [{}]}}",
            separator(i),
            c.mesh.triangle_count(),
            float_list(&mn),
            float_list(&mx)
        );
        report.triangles += c.mesh.triangle_count();
    }
    json += "\n  ],\n  \"trees\": [";
    for (i, (t, files)) in level.trees.iter().zip(&encoded.trees).enumerate() {
        let name = format!("tree_{i}");
        write_mesh_files(&dir, &name, files, &mut report)?;
        let instances: Vec<String> = t
            .instances
            .iter()
            .map(|instance| format!("[{}]", float_list(instance)))
            .collect();
        let _ = write!(
            json,
            "{}    {{\"mesh\": \"{name}.nmesh\", \"instances\": [{}]}}",
            separator(i),
            instances.join(",")
        );
        report.triangles += t.mesh.triangle_count() * t.instances.len();
        report.tree_instances += t.instances.len();
    }
    json += "\n  ],\n  \"collision\": [";
    for (i, (c, nmesh)) in level.collision.iter().zip(&encoded.collision).enumerate() {
        let name = format!("collision_{}_{}", c.x, c.y);
        write_file(&dir.join(format!("{name}.nmesh")), nmesh, &mut report)?;
        let _ = write!(
            json,
            "{}\n    \"{name}.nmesh\"",
            if i == 0 { "" } else { "," }
        );
        report.collision_triangles += c.mesh.triangle_count();
    }
    json += "\n  ],\n  \"lights\": [";
    for (i, l) in level.lights.iter().enumerate() {
        let _ = write!(
            json,
            "{}    {{\"type\": {}, \"color\": [{}], \"position\": [{}], \"direction\": [{}], \"range\": {}, \"falloff\": {}, \"attenuation\": [{}], \"theta\": {}, \"phi\": {}, \"controller\": {}}}",
            separator(i),
            l.light_type,
            float_list(&l.color),
            float_list(&l.position),
            float_list(&l.direction),
            format_g(f64::from(l.range), 6),
            format_g(f64::from(l.falloff), 6),
            float_list(&l.attenuation),
            format_g(f64::from(l.theta), 6),
            format_g(f64::from(l.phi), 6),
            l.controller
        );
    }
    json += "\n  ]\n}\n";
    write_file(&dir.join("level.json"), &to_game_bytes(&json), &mut report)?;
    Ok(report)
}

/// A cell of a level's geometry, as level.json has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManifestCell {
    /// The .nmesh file, in the level's folder.
    pub mesh: String,
    pub triangles: usize,
    /// The bounds, in Unreal space (cm).
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// A tree type, as level.json has it: its mesh, and where each of its trees
/// stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManifestTrees {
    /// The .nmesh file, in the level's folder.
    pub mesh: String,
    /// As `LevelTreeGroup::instances`: row-major 3x4 transforms (the X, Y and
    /// Z axes, then the translation), in Unreal space.
    pub instances: Vec<[f32; 12]>,
}

/// A level's level.json, read: what `write_level` wrote for a front end to
/// load.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelManifest {
    pub name: String,
    pub xrlc_version: u32,
    pub cells: Vec<ManifestCell>,
    pub trees: Vec<ManifestTrees>,
    /// The collision cells' .nmesh files.
    pub collision: Vec<String>,
    /// Every light, the sun (type 3) included.
    pub lights: Vec<LevelLight>,
}

/// Why a level.json could not be read. The message is the Unreal loader's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    /// The text isn't a JSON object.
    NotJson,
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ManifestError::NotJson => f.write_str("level.json is not valid JSON"),
        }
    }
}

impl std::error::Error for ManifestError {}

/// The numbers of a JSON array, as many as fit, and zero for any it lacks.
fn manifest_floats<const N: usize>(value: Option<&JsonValue>) -> [f32; N] {
    let mut out = [0.0; N];
    let items = value.map(JsonValue::array).unwrap_or_default();
    for (slot, item) in out.iter_mut().zip(items) {
        *slot = item.as_f64().unwrap_or(0.0) as f32;
    }
    out
}

/// Reads a level.json as `write_level` writes it, as leniently as Unreal's
/// loader did (`ANoolithLevelActor`, NoolithLevelActor.cpp on the
/// `unreal-last` branch): what is missing reads as empty or zero, and a tree
/// whose transform hasn't 12 numbers is left out.
pub fn read_level_manifest(bytes: &[u8]) -> Result<LevelManifest, ManifestError> {
    let root = parse_json(&from_game_bytes(bytes))
        .filter(JsonValue::is_object)
        .ok_or(ManifestError::NotJson)?;
    let list = |key: &str| root.find(key).map(JsonValue::array).unwrap_or_default();
    let cells = list("cells")
        .iter()
        .map(|cell| ManifestCell {
            mesh: cell.string_or("mesh", ""),
            triangles: cell.number_or("triangles", 0.0) as usize,
            min: manifest_floats(cell.find("min")),
            max: manifest_floats(cell.find("max")),
        })
        .collect();
    let trees = list("trees")
        .iter()
        .map(|tree| ManifestTrees {
            mesh: tree.string_or("mesh", ""),
            instances: tree
                .find("instances")
                .map(JsonValue::array)
                .unwrap_or_default()
                .iter()
                .filter(|instance| instance.array().len() == 12)
                .map(|instance| manifest_floats(Some(instance)))
                .collect(),
        })
        .collect();
    let lights = list("lights")
        .iter()
        .map(|light| LevelLight {
            light_type: light.number_or("type", 0.0) as u32,
            color: manifest_floats(light.find("color")),
            position: manifest_floats(light.find("position")),
            direction: manifest_floats(light.find("direction")),
            range: light.number_or("range", 0.0) as f32,
            falloff: light.number_or("falloff", 0.0) as f32,
            attenuation: manifest_floats(light.find("attenuation")),
            theta: light.number_or("theta", 0.0) as f32,
            phi: light.number_or("phi", 0.0) as f32,
            controller: light.number_or("controller", 0.0) as u32,
        })
        .collect();
    Ok(LevelManifest {
        name: root.string_or("name", ""),
        xrlc_version: root.number_or("xrlcVersion", 0.0) as u32,
        cells,
        trees,
        collision: list("collision")
            .iter()
            .map(|file| file.text().to_string())
            .collect(),
        lights,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_and_elements() {
        assert_eq!(half(0x3C00), 1.0);
        assert_eq!(half(0xC000), -2.0);
        assert_eq!(half(0x0001), 2f32.powi(-24));
        assert_eq!(half(0x7C00), f32::INFINITY);
        assert!(half(0x7E00).is_nan());
        let mut out = [9.0f32; 4];
        read_element(&[0x00, 0x80, 0xFF, 0x7F], T_SHORT2N, &mut out);
        assert_eq!(out, [-32768.0 / 32767.0, 1.0, 0.0, 1.0]);
        read_element(&[255, 0, 51, 102], T_D3DCOLOR, &mut out);
        assert_eq!(out, [0.2, 0.0, 1.0, 0.4]);
        // A type the reader does not know: the defaults.
        read_element(&[1, 2, 3, 4], 13, &mut out);
        assert_eq!(out, [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn bytes_and_cells() {
        assert_eq!(
            (
                color_byte(0.5),
                color_byte(-1.0),
                color_byte(2.0),
                color_byte(f32::NAN),
                color_byte(f32::INFINITY)
            ),
            (128, 0, 255, 0, 0)
        );
        assert_eq!(cell_of(-0.5, 19999.0, 10000.0), (-1, 1));
        assert_eq!(cell_of(f32::NAN, 1e30, 10000.0), (i32::MIN, i32::MIN));
        assert_eq!(float_list(&[1.0, -0.5, 1e-7]), "1,-0.5,1e-07");
    }

    #[test]
    fn chunks_by_number() {
        // 0, 1 (flagged compressed), 0 again, then one that says it is longer than the
        // data.
        let mut data = Vec::new();
        for (id, body) in [(0u32, &b"a"[..]), (0x8000_0001, b"bc"), (0, b"d")] {
            data.extend_from_slice(&id.to_le_bytes());
            data.extend_from_slice(&(body.len() as u32).to_le_bytes());
            data.extend_from_slice(body);
        }
        data.extend_from_slice(&2u32.to_le_bytes());
        data.extend_from_slice(&100u32.to_le_bytes());
        let reader = ByteReader::new(&data);
        let found = numbered_chunks(&reader);
        assert_eq!(
            (
                found.get(&0).copied(),
                found.get(&1).copied(),
                found.get(&2)
            ),
            (Some(&b"a"[..]), Some(&b"bc"[..]), None)
        );
        assert_eq!(reader.chunk(1).map(|chunk| chunk.data()), Some(&b"bc"[..]));
    }

    /// A cell's mesh: one triangle at a height.
    fn cell_mesh(height: f32) -> Mesh {
        let mut mesh = Mesh::default();
        for position in [
            [0.0, 0.0, height],
            [100.0, 0.0, height],
            [0.0, 250.5, height],
        ] {
            mesh.vertices.push(NmeshVertex {
                position,
                ..NmeshVertex::default()
            });
        }
        mesh.indices = vec![0, 1, 2];
        mesh.sections.push(NmeshSection {
            first_index: 0,
            index_count: 3,
            material_index: 0,
        });
        mesh.materials.push(MeshMaterial::default());
        mesh
    }

    #[test]
    fn level_json_reads_back_what_was_written() {
        let level = LevelData {
            name: "l01_escape".to_string(),
            xrlc_version: 12,
            cells: vec![
                LevelCell {
                    x: -1,
                    y: 2,
                    mesh: cell_mesh(-3.25),
                },
                LevelCell {
                    x: 0,
                    y: 0,
                    mesh: cell_mesh(1e-3),
                },
            ],
            trees: vec![LevelTreeGroup {
                mesh: cell_mesh(0.0),
                instances: vec![
                    [
                        1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 10.0, -20.0, 30.5,
                    ],
                    [0.0, -0.5, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 1e6, 2.0, 3.0],
                ],
            }],
            collision: vec![LevelCell {
                x: 3,
                y: -4,
                mesh: cell_mesh(0.0),
            }],
            lights: vec![
                LevelLight {
                    light_type: 3,
                    color: [1.0, 0.9, 0.8],
                    direction: [0.25, -0.5, -0.75],
                    ..LevelLight::default()
                },
                LevelLight {
                    light_type: 2,
                    color: [0.5, 0.25, 0.125],
                    position: [100.0, 200.0, 300.0],
                    direction: [0.0, 0.0, -1.0],
                    range: 1250.0,
                    falloff: 1.0,
                    attenuation: [1.0, 0.25, 0.0625],
                    theta: 0.5,
                    phi: 1.25,
                    controller: 4,
                },
            ],
            ..LevelData::default()
        };
        let root = crate::file_io::test_folder("level_json");
        write_level(&level, &root, false, 1).unwrap();
        let folder = root.join("levels").join("l01_escape");
        let manifest = read_level_manifest(&std::fs::read(folder.join("level.json")).unwrap());
        let mesh = std::fs::read(folder.join("cell_-1_2.nmesh")).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        let manifest = manifest.unwrap();
        assert_eq!(
            crate::mesh::read_nmesh(&mesh),
            Ok(level.cells[0].mesh.clone())
        );
        assert_eq!(
            manifest,
            LevelManifest {
                name: "l01_escape".to_string(),
                xrlc_version: 12,
                cells: vec![
                    ManifestCell {
                        mesh: "cell_-1_2.nmesh".to_string(),
                        triangles: 1,
                        min: [0.0, 0.0, -3.25],
                        max: [100.0, 250.5, -3.25],
                    },
                    ManifestCell {
                        mesh: "cell_0_0.nmesh".to_string(),
                        triangles: 1,
                        min: [0.0, 0.0, 1e-3],
                        max: [100.0, 250.5, 1e-3],
                    },
                ],
                trees: vec![ManifestTrees {
                    mesh: "tree_0.nmesh".to_string(),
                    instances: level.trees[0].instances.clone(),
                }],
                collision: vec!["collision_3_-4.nmesh".to_string()],
                lights: level.lights.clone(),
            }
        );
    }

    #[test]
    fn level_json_is_read_leniently() {
        let manifest = read_level_manifest(
            br#"{"cells": [{"mesh": "cell_0_0.nmesh", "min": [1]}],
                 "trees": [{"mesh": "t.nmesh", "instances": [[1, 2], [0,0,0,0,0,0,0,0,0,0,0,7]]}],
                 "lights": [{"color": [0.5, 0.5, 0.5, 9]}]}"#,
        )
        .unwrap();
        assert_eq!(manifest.cells[0].min, [1.0, 0.0, 0.0]);
        assert_eq!(manifest.trees[0].instances.len(), 1);
        assert_eq!(manifest.trees[0].instances[0][11], 7.0);
        assert_eq!(manifest.lights[0].color, [0.5; 3]);
        assert_eq!(manifest.lights[0].light_type, 0);
        assert!(manifest.collision.is_empty());
        assert_eq!(read_level_manifest(b"[1, 2]"), Err(ManifestError::NotJson));
        assert_eq!(read_level_manifest(b"{"), Err(ManifestError::NotJson));
    }
}
