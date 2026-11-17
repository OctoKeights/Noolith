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

use crate::chunks::ByteReader;
use crate::cpp::to_int;
use crate::file_io::{message, write_file_atomic};
use crate::json::json_escape;
use crate::mesh::{
    compute_bounds, to_unreal, to_unreal_dir, write_glb, write_nmesh, Mesh, MeshMaterial,
    NmeshSection, NmeshVertex, Vec3, NMESH_FLAG_COLLISION_ONLY, NMESH_FLAG_LIGHTMAP_UV,
    NMESH_FLAG_VERTEX_COLOR,
};
use crate::ogf::{make_material, OgfType};
use crate::parallel::parallel_for;
use crate::paths::{normalize_game_path, path_from_utf8, path_to_utf8, wildcard_match};
use crate::text::{format_g, to_game_bytes};
use crate::vfs::Vfs;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::Mutex;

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

/// A tree visual's geometry and shader, which its instances share.
type TreeKey = (u32, u32, u32, u32, u32, u32, u16);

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
        if m != 0 {
            f32::NAN
        } else {
            f32::INFINITY
        }
    } else {
        f32::from(m | 1024) * 2f32.powi(e - 25)
    };
    if s != 0 {
        -v
    } else {
        v
    }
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

fn decode_vertex(vb: &VertexBuffer, index: u32, tree: bool) -> NmeshVertex {
    let base = &vb.data[index as usize * vb.stride as usize..];
    let (mut pos, mut nrm, mut tan, mut bin) = (
        [0.0, 0.0, 0.0, 1.0f32],
        [0.5, 1.0, 0.5, 1.0f32],
        [1.0, 0.5, 0.5, 0.0f32],
        [0.5, 0.5, 1.0, 0.0f32],
    );
    let (mut tc0, mut tc1, mut col) = ([0.0f32; 4], [0.0f32; 4], [1.0f32; 4]);
    let (mut tc0_type, mut tc1_type, mut n_type, mut t_type) =
        (T_UNUSED, T_UNUSED, T_UNUSED, T_UNUSED);
    let (mut has_tc1, mut has_color) = (false, false);
    for e in &vb.decl {
        let p = &base[usize::from(e.offset)..];
        match e.usage {
            U_POSITION => read_element(p, e.kind, &mut pos),
            U_NORMAL => {
                read_element(p, e.kind, &mut nrm);
                n_type = e.kind;
            }
            U_TANGENT => {
                read_element(p, e.kind, &mut tan);
                t_type = e.kind;
            }
            U_BINORMAL => read_element(p, e.kind, &mut bin),
            U_TEXCOORD => {
                if e.usage_index == 0 {
                    read_element(p, e.kind, &mut tc0);
                    tc0_type = e.kind;
                } else if e.usage_index == 1 {
                    read_element(p, e.kind, &mut tc1);
                    tc1_type = e.kind;
                    has_tc1 = true;
                }
            }
            U_COLOR if e.usage_index == 0 => {
                read_element(p, e.kind, &mut col);
                has_color = true;
            }
            _ => {}
        }
    }

    let unpack_dir = |v: &[f32; 4], kind: u8| {
        let mut out = [v[0], v[1], v[2]];
        if kind == T_D3DCOLOR || kind == T_UBYTE4N {
            for c in &mut out {
                *c = *c * 2.0 - 1.0;
            }
        }
        normalize3(&mut out);
        out
    };
    let n = unpack_dir(
        &nrm,
        if n_type == T_UNUSED {
            T_D3DCOLOR
        } else {
            n_type
        },
    );
    let t = unpack_dir(
        &tan,
        if t_type == T_UNUSED {
            T_D3DCOLOR
        } else {
            t_type
        },
    );
    let b = unpack_dir(
        &bin,
        if t_type == T_UNUSED {
            T_D3DCOLOR
        } else {
            t_type
        },
    );

    let (u, v);
    if tree && (tc0_type == T_SHORT4 || tc0_type == T_SHORT2) {
        u = tc0[0] * TREE_TC_SCALE;
        v = tc0[1] * TREE_TC_SCALE;
    } else if tc0_type == T_SHORT2 || tc0_type == T_SHORT4 {
        // (tc + (T.w, B.w)) * 32/32768: the tangent and binormal alphas hold the
        // fractional part.
        let du = if t_type == T_D3DCOLOR { tan[3] } else { 0.0 };
        let dv = if t_type == T_D3DCOLOR { bin[3] } else { 0.0 };
        u = (tc0[0] + du) * BASE_TC_SCALE;
        v = (tc0[1] + dv) * BASE_TC_SCALE;
    } else {
        u = tc0[0];
        v = tc0[1];
    }

    let (mut lu, mut lv) = (u, v);
    if has_tc1 {
        if tc1_type == T_SHORT2 || tc1_type == T_SHORT4 {
            lu = tc1[0] * LMAP_TC_SCALE;
            lv = tc1[1] * LMAP_TC_SCALE;
        } else {
            lu = tc1[0];
            lv = tc1[1];
        }
    }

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
            if has_color { color_byte(col[0]) } else { 255 },
            if has_color { color_byte(col[1]) } else { 255 },
            if has_color { color_byte(col[2]) } else { 255 },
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

fn load_geometry(file: &[u8]) -> Result<Geometry<'_>, String> {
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

/// Extracts vertices [v_base, v_base + v_count) and triangles [i_start, i_start
/// + tri_count * 3) as a mesh.
#[allow(clippy::too_many_arguments)]
fn extract_mesh(
    g: &Geometry,
    vb_id: u32,
    v_base: u32,
    v_count: u32,
    ib_id: u32,
    i_start: u32,
    tri_count: u32,
    tree: bool,
    material: &MeshMaterial,
) -> Result<Mesh, String> {
    if vb_id as usize >= g.vbs.len() || ib_id as usize >= g.ibs.len() {
        return Err("geometry container out of range".to_string());
    }
    let vb = &g.vbs[vb_id as usize];
    let ib = &g.ibs[ib_id as usize];
    if u64::from(v_base) + u64::from(v_count) > u64::from(vb.count)
        || u64::from(i_start) + u64::from(tri_count) * 3 > u64::from(ib.count)
    {
        return Err("geometry range out of bounds".to_string());
    }

    let mut m = Mesh::default();
    m.vertices.reserve(v_count as usize);
    for i in 0..v_count {
        m.vertices.push(decode_vertex(vb, v_base + i, tree));
    }
    m.indices.reserve(tri_count as usize * 3);
    for i in 0..tri_count * 3 {
        let idx = index_at(ib, i_start + i);
        if u32::from(idx) >= v_count {
            return Err("index outside the visual's vertices".to_string());
        }
        m.indices.push(u32::from(idx));
    }
    m.sections.push(NmeshSection {
        first_index: 0,
        index_count: m.indices.len() as u32,
        material_index: 0,
    });
    m.materials.push(material.clone());
    m.flags = NMESH_FLAG_LIGHTMAP_UV | NMESH_FLAG_VERTEX_COLOR;
    Ok(m)
}

fn cell_of(x: f32, y: f32, cell_size: f32) -> (i32, i32) {
    (
        to_int((x / cell_size).floor()),
        to_int((y / cell_size).floor()),
    )
}

fn float_list(v: &[f32]) -> String {
    v.iter()
        .map(|&f| format_g(f64::from(f), 6))
        .collect::<Vec<_>>()
        .join(",")
}

fn write_file(path: &Path, data: &[u8], report: &mut LevelWriteReport) -> Result<(), String> {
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

/// Reads a level. `cell_size` is in cm (the converter's is 100 m: 10000), and
/// `threads` is how many to use (0 for one per core).
pub fn read_level(
    vfs: &Vfs,
    level_name: &str,
    cell_size: f32,
    threads: usize,
) -> Result<LevelData, String> {
    let mut level = LevelData {
        name: normalize_game_path(level_name),
        ..Default::default()
    };
    let dir = format!("levels\\{}\\", level.name);

    let (Some(level_file), Some(geom_file)) = (
        vfs.find(&format!("{dir}level")),
        vfs.find(&format!("{dir}level.geom")),
    ) else {
        return Err(format!(
            "level {} is missing its level or level.geom file",
            level.name
        ));
    };

    let level_bytes = vfs.read(level_file)?;
    let root = ByteReader::new(&level_bytes);
    if let Some(mut h) = root.chunk(FSL_HEADER) {
        level.xrlc_version = h.u16()?;
    }

    // Shaders: "shader/texture1,texture2". Entry 0 is reserved.
    let mut shaders: Vec<MeshMaterial> = Vec::new();
    {
        let mut r = root.require_chunk(FSL_SHADERS, "shaders")?;
        let count = r.u32()?;
        for _ in 0..count {
            let entry = r.string_z();
            let Some(slash) = entry.find('/').filter(|_| !entry.is_empty()) else {
                shaders.push(MeshMaterial::default());
                continue;
            };
            // Lightmap names ("lmap#1_1") live in the level folder.
            let mut textures = String::new();
            let mut start = slash + 1;
            while start <= entry.len() {
                let comma = entry[start..]
                    .find(',')
                    .map_or(entry.len(), |comma| start + comma);
                let mut t = entry[start..comma].to_string();
                if !t.is_empty() {
                    let lower = normalize_game_path(&t);
                    if vfs.find(&format!("{dir}{lower}.dds")).is_some()
                        || lower.starts_with("lmap#")
                    {
                        t = format!("{dir}{lower}");
                    }
                    if !textures.is_empty() {
                        textures.push(',');
                    }
                    textures += &t;
                }
                start = comma + 1;
            }
            shaders.push(make_material(&entry[..slash], &textures));
        }
    }

    let geom_bytes = vfs.read(geom_file)?;
    let geom = load_geometry(&geom_bytes)?;

    // Visuals.
    let mut cells: BTreeMap<(i32, i32), Mesh> = BTreeMap::new();
    // A tree's geometry (vertex buffer, base, count, index buffer, start,
    // triangles) and shader, to the group of that tree.
    let mut tree_index: HashMap<TreeKey, usize> = HashMap::new();
    let visuals = root.require_chunk(FSL_VISUALS, "visuals")?;
    let visual_chunks = numbered_chunks(&visuals);
    let no_material = MeshMaterial::default();
    for id in 0u32.. {
        let Some(&chunk) = visual_chunks.get(&id) else {
            break;
        };
        let v = ByteReader::new(chunk);
        level.visuals_total += 1;
        let mut visual = || -> Result<(), String> {
            let mut h = v.require_chunk(OGF_HEADER, "OGF_HEADER")?;
            h.u8()?;
            let kind = OgfType(h.u8()?);
            let shader_id = h.u16()?;
            if kind != OgfType::NORMAL
                && kind != OgfType::PROGRESSIVE
                && kind != OgfType::TREE_ST
                && kind != OgfType::TREE_PM
            {
                if kind != OgfType::HIERARCHY && kind != OgfType::LOD {
                    level.visuals_skipped += 1;
                }
                return Ok(()); // hierarchies and LOD billboards only group other visuals
            }
            let Some(mut gc) = v.chunk(OGF_GCONTAINER) else {
                level.visuals_skipped += 1;
                return Ok(());
            };
            let (vb_id, v_base, v_count) = (gc.u32()?, gc.u32()?, gc.u32()?);
            let (ib_id, i_base, i_count) = (gc.u32()?, gc.u32()?, gc.u32()?);
            let (mut i_start, mut tris) = (i_base, i_count / 3);

            if kind == OgfType::PROGRESSIVE {
                if let Some(mut swi) = v.chunk(OGF_SWIDATA) {
                    swi.skip(16)?;
                    if swi.u32()? > 0 {
                        i_start = i_base.wrapping_add(swi.u32()?);
                        tris = u32::from(swi.u16()?);
                    }
                }
            } else if kind == OgfType::TREE_PM {
                if let Some(mut sc) = v.chunk(OGF_SWICONTAINER) {
                    let swi_id = sc.u32()? as usize;
                    if let Some(first) = geom.swis.get(swi_id).and_then(|swi| swi.first()) {
                        i_start = i_base.wrapping_add(first.offset);
                        tris = u32::from(first.tris);
                    }
                }
            }

            let material = shaders.get(usize::from(shader_id)).unwrap_or(&no_material);
            let tree = kind == OgfType::TREE_ST || kind == OgfType::TREE_PM;

            if tree {
                let mut td = v.require_chunk(OGF_TREEDEF2, "OGF_TREEDEF2")?;
                let mut m = [0.0f32; 16];
                for value in &mut m {
                    *value = td.f32()?;
                }
                let key = (vb_id, v_base, v_count, ib_id, i_start, tris, shader_id);
                let group = match tree_index.get(&key) {
                    Some(&group) => group,
                    None => {
                        let mut mesh = extract_mesh(
                            &geom, vb_id, v_base, v_count, ib_id, i_start, tris, true, material,
                        )?;
                        mesh.flags &= !NMESH_FLAG_LIGHTMAP_UV;
                        tree_index.insert(key, level.trees.len());
                        level.trees.push(LevelTreeGroup {
                            mesh,
                            instances: Vec::new(),
                        });
                        level.trees.len() - 1
                    }
                };
                // X-Ray's rows i (0-2), j (4-6), k (8-10) and c (12-14). Unreal's rows are X =
                // perm(k), Y = perm(i) and Z = perm(j).
                let perm = |o: usize, s: f32| [m[o + 2] * s, m[o] * s, m[o + 1] * s];
                let (x, y, z, t) = (perm(8, 1.0), perm(0, 1.0), perm(4, 1.0), perm(12, 100.0));
                level.trees[group].instances.push([
                    x[0], x[1], x[2], y[0], y[1], y[2], z[0], z[1], z[2], t[0], t[1], t[2],
                ]);
            } else {
                let part = extract_mesh(
                    &geom, vb_id, v_base, v_count, ib_id, i_start, tris, false, material,
                )?;
                let (mn, mx) = compute_bounds(&part);
                cells
                    .entry(cell_of(
                        (mn[0] + mx[0]) * 0.5,
                        (mn[1] + mx[1]) * 0.5,
                        cell_size,
                    ))
                    .or_default()
                    .append(&part);
            }
            Ok(())
        };
        if let Err(error) = visual() {
            level.visuals_skipped += 1;
            if level.warnings.len() < 50 {
                level.warnings.push(format!("visual {id}: {error}"));
            }
        }
    }
    for ((x, y), mesh) in cells {
        level.cells.push(LevelCell { x, y, mesh });
    }
    {
        let slots: Vec<Mutex<&mut LevelCell>> = level.cells.iter_mut().map(Mutex::new).collect();
        parallel_for(slots.len(), threads, |i| {
            slots[i]
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .mesh
                .merge_sections();
            Ok(())
        })?;
    }

    // Collision (level.cform): a header {version, vertcount, facecount, aabb},
    // Fvector[] and TRI{u32 v[3], u32 data}[].
    if let Some(cform_file) = vfs.find(&format!("{dir}level.cform")) {
        let cform = vfs.read(cform_file)?;
        let mut r = ByteReader::new(&cform);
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
        #[derive(Default)]
        struct CellBuild {
            mesh: Mesh,
            remap: HashMap<u32, u32>,
            /// Game material index to indices.
            by_material: BTreeMap<u32, Vec<u32>>,
        }
        let mut collision_cells: BTreeMap<(i32, i32), CellBuild> = BTreeMap::new();
        for _ in 0..fcount {
            if r.remaining() < 16 {
                return Err("unexpected end of data".to_string());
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
            level.collision.push(LevelCell {
                x,
                y,
                mesh: cell.mesh,
            });
        }
    }

    // Static lights: u32 controller + Flight {type, diffuse, specular, ambient,
    // position, direction, range, ...}.
    if let Some(mut lights) = root.chunk(FSL_LIGHT_DYNAMIC) {
        const ELEMENT: usize = 4 + 104;
        for _ in 0..lights.size() / ELEMENT {
            let mut e = lights.sub(ELEMENT)?;
            let controller = e.u32()?;
            let light_type = e.u32()?;
            let diffuse = [e.f32()?, e.f32()?, e.f32()?, e.f32()?];
            e.skip(32)?; // specular, ambient
            let pos = [e.f32()?, e.f32()?, e.f32()?];
            let direction = [e.f32()?, e.f32()?, e.f32()?];
            let range = e.f32()? * 100.0;
            let p = to_unreal(pos[0], pos[1], pos[2]);
            let d = to_unreal_dir(direction[0], direction[1], direction[2]);
            level.lights.push(LevelLight {
                light_type,
                color: [diffuse[0], diffuse[1], diffuse[2]],
                position: [p.x, p.y, p.z],
                direction: [d.x, d.y, d.z],
                range,
                controller,
            });
        }
    }
    Ok(level)
}

/// Writes level.json and the .nmesh files to `<out_root>/levels/<name>/` (plus
/// .glb copies if asked), encoding them on `threads` threads (0 for one per
/// core). level.json is written last.
pub fn write_level(
    level: &LevelData,
    out_root: &Path,
    write_glb_too: bool,
    threads: usize,
) -> Result<LevelWriteReport, String> {
    let mut report = LevelWriteReport::default();
    let dir = out_root.join("levels").join(path_from_utf8(&level.name));
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("cannot create {}: {}", path_to_utf8(&dir), message(&error)))?;

    // Encode every file on all cores. The writing below stays in order.
    let (n_cells, n_trees) = (level.cells.len(), level.trees.len());
    let slots = |count: usize| -> Vec<Mutex<Vec<u8>>> {
        (0..count).map(|_| Mutex::new(Vec::new())).collect()
    };
    let (cell_files, cell_glbs) = (
        slots(n_cells),
        slots(if write_glb_too { n_cells } else { 0 }),
    );
    let (tree_files, tree_glbs) = (
        slots(n_trees),
        slots(if write_glb_too { n_trees } else { 0 }),
    );
    let collision_files = slots(level.collision.len());
    let put = |slot: &Mutex<Vec<u8>>, data: Vec<u8>| {
        *slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = data
    };
    parallel_for(n_cells + n_trees + level.collision.len(), threads, |i| {
        if i < n_cells {
            put(&cell_files[i], write_nmesh(&level.cells[i].mesh));
            if write_glb_too {
                put(&cell_glbs[i], write_glb(&level.cells[i].mesh));
            }
        } else if i < n_cells + n_trees {
            put(
                &tree_files[i - n_cells],
                write_nmesh(&level.trees[i - n_cells].mesh),
            );
            if write_glb_too {
                put(
                    &tree_glbs[i - n_cells],
                    write_glb(&level.trees[i - n_cells].mesh),
                );
            }
        } else {
            put(
                &collision_files[i - n_cells - n_trees],
                write_nmesh(&level.collision[i - n_cells - n_trees].mesh),
            );
        }
        Ok(())
    })?;
    let take = |files: Vec<Mutex<Vec<u8>>>| -> Vec<Vec<u8>> {
        files
            .into_iter()
            .map(|slot| {
                slot.into_inner()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
            })
            .collect()
    };
    let (cell_files, cell_glbs, tree_files, tree_glbs, collision_files) = (
        take(cell_files),
        take(cell_glbs),
        take(tree_files),
        take(tree_glbs),
        take(collision_files),
    );

    // The level's name is a game string, so the text is one too, and is written as
    // its bytes.
    let mut json = format!("{{\n  \"format\": \"noolith-level\",\n  \"version\": 1,\n  \"name\": \"{}\",\n  \"xrlcVersion\": {},\n  \"cells\": [", json_escape(&level.name), level.xrlc_version);
    let mut first = true;
    for (ci, c) in level.cells.iter().enumerate() {
        let name = format!("cell_{}_{}", c.x, c.y);
        write_file(
            &dir.join(format!("{name}.nmesh")),
            &cell_files[ci],
            &mut report,
        )?;
        if write_glb_too {
            write_file(
                &dir.join(format!("{name}.glb")),
                &cell_glbs[ci],
                &mut report,
            )?;
        }
        let (mn, mx) = compute_bounds(&c.mesh);
        json += if first { "\n" } else { ",\n" };
        json += &format!(
            "    {{\"mesh\": \"{name}.nmesh\", \"triangles\": {}, \"min\": [{}], \"max\": [{}]}}",
            c.mesh.triangle_count(),
            float_list(&mn),
            float_list(&mx)
        );
        report.triangles += c.mesh.triangle_count();
        first = false;
    }
    json += "\n  ],\n  \"trees\": [";
    first = true;
    for (i, t) in level.trees.iter().enumerate() {
        let name = format!("tree_{i}");
        write_file(
            &dir.join(format!("{name}.nmesh")),
            &tree_files[i],
            &mut report,
        )?;
        if write_glb_too {
            write_file(&dir.join(format!("{name}.glb")), &tree_glbs[i], &mut report)?;
        }
        json += if first { "\n" } else { ",\n" };
        json += &format!("    {{\"mesh\": \"{name}.nmesh\", \"instances\": [");
        for (k, instance) in t.instances.iter().enumerate() {
            json += if k != 0 { "," } else { "" };
            json += &format!("[{}]", float_list(instance));
        }
        json += "]}";
        report.triangles += t.mesh.triangle_count() * t.instances.len();
        report.tree_instances += t.instances.len();
        first = false;
    }
    json += "\n  ],\n  \"collision\": [";
    first = true;
    for (ci, c) in level.collision.iter().enumerate() {
        let name = format!("collision_{}_{}", c.x, c.y);
        write_file(
            &dir.join(format!("{name}.nmesh")),
            &collision_files[ci],
            &mut report,
        )?;
        json += if first { "" } else { "," };
        json += &format!("\n    \"{name}.nmesh\"");
        report.collision_triangles += c.mesh.triangle_count();
        first = false;
    }
    json += "\n  ],\n  \"lights\": [";
    first = true;
    for l in &level.lights {
        json += if first { "\n" } else { ",\n" };
        json += &format!(
            "    {{\"type\": {}, \"color\": [{}], \"position\": [{}], \"direction\": [{}], \"range\": {}, \"controller\": {}}}",
            l.light_type,
            float_list(&l.color),
            float_list(&l.position),
            float_list(&l.direction),
            format_g(f64::from(l.range), 6),
            l.controller
        );
        first = false;
    }
    json += "\n  ]\n}\n";
    write_file(&dir.join("level.json"), &to_game_bytes(&json), &mut report)?;
    Ok(report)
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
}
