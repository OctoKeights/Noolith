//! Detail objects (grass, flowers, small stones): levels\<name>\level.details.
//! The port of `Converter/NoolithData/src/Details.cpp` (OpenXRay
//! Layers/xrRender/DetailFormat.h, DetailModel.cpp and
//! DetailManager_Decompress.cpp).
//!
//! The file holds a few small meshes (the "objects") and a grid of 2 x 2 m
//! slots. Each slot names up to four objects with a 2 x 2 density map each. The
//! game scatters instances in a slot when the camera gets near
//! (`cache_Decompress`): a jittered grid, dithered against the density, with
//! each instance dropped onto the ground with a random yaw and scale.
//! `generate_slot` does the same, with the same random sequences, so the grass
//! lands where it does in the original.
//!
//! Everything here is in Unreal space (cm, X forward, Y right, Z up).

use crate::chunks::{ByteReader, ReadError};
use crate::mesh::{
    BlendMode, MATERIAL_TWO_SIDED, Mesh, MeshMaterial, NmeshSection, NmeshVertex, to_unreal,
    write_nmesh,
};

#[derive(Clone, Debug, PartialEq)]
pub struct DetailObject {
    /// Such as "details\\blend".
    pub shader: String,
    /// Such as "build_details", looked up as levels/<name>/<texture> first, then
    /// textures/<texture>.
    pub texture: String,
    /// 1 for one that doesn't sway in the wind.
    pub flags: u32,
    pub min_scale: f32,
    pub max_scale: f32,
    /// x, y, z (Unreal cm), u and v.
    pub vertices: Vec<[f32; 5]>,
    pub indices: Vec<u16>,
}

impl Default for DetailObject {
    fn default() -> DetailObject {
        DetailObject {
            shader: String::new(),
            texture: String::new(),
            flags: 0,
            min_scale: 1.0,
            max_scale: 1.0,
            vertices: Vec::new(),
            indices: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetailInstance {
    /// Index into `DetailData::objects`.
    pub object: u8,
    /// On the ground, Unreal cm.
    pub position: [f32; 3],
    /// Radians about Unreal Z.
    pub yaw: f32,
    pub scale: f32,
    /// The baked light in the slot (0..1).
    pub sun: f32,
    pub hemi: f32,
}

/// A slot's raw data, for placing its instances elsewhere (on the graphics
/// card) the same way `generate_slot` does. `xr_x` and `xr_z` are the X-Ray
/// slot coordinates (our sy and sx).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlotData {
    pub xr_x: i32,
    pub xr_z: i32,
    /// X-Ray metres.
    pub y_base: f32,
    pub y_height: f32,
    /// The object per part, 0x3F for empty.
    pub id: [u8; 4],
    /// Per part: four corner densities, 0..255.
    pub alpha: [[f32; 4]; 4],
    pub sun: f32,
    pub hemi: f32,
}

/// Metres (DETAIL_SLOT_SIZE).
const SLOT_SIZE: f32 = 2.0;
const EMPTY: u8 = 0x3F;

/// xrCore's `CRandom` (MSVC's `rand()`).
struct XrRandom {
    hold: i32,
}

impl XrRandom {
    fn new(seed: i32) -> XrRandom {
        XrRandom { hold: seed }
    }

    fn i(&mut self) -> i32 {
        self.hold = self.hold.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.hold >> 16) & 0x7fff
    }

    fn below(&mut self, max: i32) -> i32 {
        self.i() % max
    }

    fn f(&mut self) -> f32 {
        self.i() as f32 / 32767.0
    }

    fn between(&mut self, min: f32, max: f32) -> f32 {
        min + self.f() * (max - min)
    }

    fn signed(&mut self, range: f32) -> f32 {
        self.between(-range, range)
    }
}

/// DetailManager.cpp's `bwdithermap(2, ...)`.
fn bw_dither_map() -> [[i32; 16]; 16] {
    const MAGIC_4X4: [[i32; 4]; 4] = [[0, 14, 3, 13], [11, 5, 8, 6], [12, 2, 15, 1], [7, 9, 4, 10]];
    let n = 255.0f32 / (2 - 1) as f32;
    let magic_fact = (n - 1.0) / 16.0;
    let mut magic = [[0i32; 16]; 16];
    for i in 0..4 {
        for j in 0..4 {
            for k in 0..4 {
                for l in 0..4 {
                    magic[4 * k + i][4 * l + j] = (0.5
                        + f64::from(MAGIC_4X4[i][j] as f32 * magic_fact)
                        + (f64::from(MAGIC_4X4[k][l]) / 16.0) * f64::from(magic_fact))
                        as i32;
                }
            }
        }
    }
    magic
}

fn interpolate(base: &[f32; 4], x: u32, y: u32, size: u32) -> f32 {
    let f = size as f32;
    let (fx, fy) = (x as f32 / f, y as f32 / f);
    let (ifx, ify) = (1.0 - fx, 1.0 - fy);
    let c01 = base[0] * ifx + base[1] * fx;
    let c23 = base[2] * ifx + base[3] * fx;
    let c02 = base[0] * ify + base[2] * fy;
    let c13 = base[1] * ify + base[3] * fy;
    let cx = ify * c01 + fy * c23;
    let cy = ifx * c02 + fx * c13;
    (cx + cy) / 2.0
}

fn interpolate_and_dither(
    alpha255: &[f32; 4],
    x: u32,
    y: u32,
    sx: u32,
    sy: u32,
    size: u32,
    dither: &[[i32; 16]; 16],
) -> bool {
    let x = x.min(size.wrapping_sub(1));
    let y = y.min(size.wrapping_sub(1));
    let c = ((interpolate(alpha255, x, y, size) + 0.5).floor() as i32).clamp(0, 255);
    let row = (y.wrapping_add(sy) % 16) as usize;
    let col = (x.wrapping_add(sx) % 16) as usize;
    c > dither[col][row]
}

#[derive(Clone, Copy, Debug, Default)]
struct Slot {
    /// X-Ray metres.
    y_base: f32,
    y_height: f32,
    id: [u8; 4],
    sun: f32,
    hemi: f32,
    /// Per part: four corner densities, 0..255.
    alpha: [[f32; 4]; 4],
}

#[derive(Clone, Debug, Default)]
pub struct DetailData {
    objects: Vec<DetailObject>,
    slots: Vec<Slot>,
    offs_x: i32,
    offs_z: i32,
    size_x: u32,
    size_z: u32,
    dither: [[i32; 16]; 16],
}

/// Why level.details could not be read. The messages are the C++'s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetailsError {
    /// The data ends early, or a chunk it needs is missing.
    Read(ReadError),
    UnsupportedVersion(u32),
    /// The slot grid's size overflows.
    BadSlotGrid,
}

impl std::fmt::Display for DetailsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DetailsError::Read(error) => error.fmt(f),
            DetailsError::UnsupportedVersion(version) => {
                write!(f, "unsupported level.details version {version}")
            }
            DetailsError::BadSlotGrid => f.write_str("level.details: bad slot grid"),
        }
    }
}

impl std::error::Error for DetailsError {}

impl From<ReadError> for DetailsError {
    fn from(error: ReadError) -> DetailsError {
        DetailsError::Read(error)
    }
}

/// For the callers that still report errors as text.
impl From<DetailsError> for String {
    fn from(error: DetailsError) -> String {
        error.to_string()
    }
}

/// Reads a detail object: its shader, texture, flags, scales, vertices
/// (`fvfVertexIn`: Fvector P, float u, v) and indices, of which one past the
/// vertices becomes 0.
fn read_object(mut c: ByteReader) -> Result<DetailObject, ReadError> {
    let mut o = DetailObject {
        shader: c.string_z(),
        texture: c.string_z(),
        flags: c.u32()?,
        min_scale: c.f32()?,
        max_scale: c.f32()?,
        ..DetailObject::default()
    };
    let vertex_count = c.u32()? as usize;
    let index_count = c.u32()? as usize;
    c.need_items(vertex_count, 20)?;
    o.vertices.reserve(vertex_count);
    for _ in 0..vertex_count {
        let p: [f32; 5] = c.get()?;
        let u = to_unreal(p[0], p[1], p[2]);
        o.vertices.push([u.x, u.y, u.z, p[3], p[4]]);
    }
    o.indices = c.array(index_count)?;
    for index in &mut o.indices {
        if usize::from(*index) >= vertex_count {
            *index = 0;
        }
    }
    Ok(o)
}

/// Reads a slot (`DetailSlot`: its height, the objects of its four parts,
/// its light and each part's density palette). A part with no density, or
/// with an object past the `object_count` there are, is empty.
fn read_slot(slots: &mut ByteReader, object_count: usize) -> Result<Slot, ReadError> {
    let (lo, hi) = (slots.u32()?, slots.u32()?);
    let palette: [u16; 4] = slots.get()?;
    let mut s = Slot {
        y_base: (lo & 0xFFF) as f32 * 0.2 - 200.0,
        y_height: ((lo >> 12) & 0xFF) as f32 * 0.1,
        id: [
            ((lo >> 20) & 0x3F) as u8,
            ((lo >> 26) & 0x3F) as u8,
            (hi & 0x3F) as u8,
            ((hi >> 6) & 0x3F) as u8,
        ],
        sun: ((hi >> 12) & 0xF) as f32 / 15.0,
        hemi: ((hi >> 16) & 0xF) as f32 / 15.0,
        alpha: [[0.0; 4]; 4],
    };
    for ((alpha, id), &density) in s.alpha.iter_mut().zip(&mut s.id).zip(&palette) {
        for (k, value) in alpha.iter_mut().enumerate() {
            *value = 255.0 * f32::from((density >> (4 * k)) & 0xF) / 15.0;
        }
        // `process_pallete`: an all-zero density map empties the part.
        if density == 0 || usize::from(*id) >= object_count {
            *id = EMPTY;
        }
    }
    Ok(s)
}

impl DetailData {
    /// Parses level.details (version 3). Returns an error on bad data.
    pub fn load(&mut self, data: &[u8]) -> Result<(), DetailsError> {
        self.objects.clear();
        self.slots.clear();
        let root = ByteReader::new(data);
        let mut header = root.require_chunk(0, "details header")?;
        let version = header.u32()?;
        if version != 3 {
            return Err(DetailsError::UnsupportedVersion(version));
        }
        let object_count = header.u32()?;
        self.offs_x = header.u32()? as i32;
        self.offs_z = header.u32()? as i32;
        self.size_x = header.u32()?;
        self.size_z = header.u32()?;

        let objects = root.require_chunk(1, "details objects")?;
        let by_id = objects.chunk_map();
        // Slots name objects with 6 bits, 0x3F meaning none, so only the first 63 can
        // be used.
        for i in 0..object_count.min(u32::from(EMPTY)) {
            let object = match by_id.get(&i).copied() {
                Some(c) => read_object(c)?,
                None => DetailObject::default(),
            };
            self.objects.push(object);
        }

        let mut slots = root.require_chunk(2, "details slots")?;
        let count = (self.size_x as usize)
            .checked_mul(self.size_z as usize)
            .ok_or(DetailsError::BadSlotGrid)?;
        slots.need_items(count, 16)?; // DetailSlot
        self.slots = (0..count)
            .map(|_| read_slot(&mut slots, self.objects.len()))
            .collect::<Result<_, _>>()?;
        self.dither = bw_dither_map();
        Ok(())
    }

    pub fn objects(&self) -> &[DetailObject] {
        &self.objects
    }

    /// Our slot (sx, sy) is X-Ray's slot (x = sy, z = sx): Unreal X is X-Ray z, and
    /// Unreal Y is X-Ray x.
    fn at(&self, sx: i32, sy: i32) -> Option<&Slot> {
        let db_x = i64::from(sy) + i64::from(self.offs_x);
        let db_z = i64::from(sx) + i64::from(self.offs_z);
        if db_x < 0
            || db_z < 0
            || db_x >= i64::from(self.size_x as i32)
            || db_z >= i64::from(self.size_z as i32)
        {
            return None;
        }
        self.slots
            .get(db_z as usize * self.size_x as usize + db_x as usize)
    }

    pub fn get_slot(&self, sx: i32, sy: i32) -> Option<SlotData> {
        let s = self.at(sx, sy)?;
        Some(SlotData {
            xr_x: sy,
            xr_z: sx,
            y_base: s.y_base,
            y_height: s.y_height,
            id: s.id,
            alpha: s.alpha,
            sun: s.sun,
            hemi: s.hemi,
        })
    }

    /// Returns the slot grid, `(min_x, min_y, max_x, max_y)`. Slot (sx, sy) covers
    /// Unreal X [sx*200, sx*200+200) cm and Y [sy*200, ...). Returns nothing when
    /// there are no slots.
    pub fn slot_range(&self) -> Option<(i32, i32, i32, i32)> {
        if self.slots.is_empty() {
            return None;
        }
        Some((
            self.offs_z.wrapping_neg(),
            self.offs_x.wrapping_neg(),
            (self.size_z as i32)
                .wrapping_sub(self.offs_z)
                .wrapping_sub(1),
            (self.size_x as i32)
                .wrapping_sub(self.offs_x)
                .wrapping_sub(1),
        ))
    }

    pub fn slot_empty(&self, sx: i32, sy: i32) -> bool {
        self.at(sx, sy).is_none_or(|s| s.id == [EMPTY; 4])
    }

    /// Returns the height range of a slot in cm: `(bottom, top)`.
    pub fn slot_height(&self, sx: i32, sy: i32) -> (f32, f32) {
        match self.at(sx, sy) {
            Some(s) => (s.y_base * 100.0, (s.y_base + s.y_height) * 100.0),
            None => (0.0, 0.0),
        }
    }

    /// Returns the instances of one slot, as the game would place them.
    ///
    /// `density` is the spacing in metres (the game's `r__detail_density`, 0.3 by
    /// default; larger for fewer), and `height_scale` is `r__detail_height` (1).
    /// `ground(x, y, top, bottom)` gives the ground height under (x, y) between top
    /// and bottom (cm), or nothing if there is none (or the ground there shouldn't
    /// get grass, such as a passable material).
    pub fn generate_slot(
        &self,
        sx: i32,
        sy: i32,
        density: f32,
        height_scale: f32,
        ground: &mut dyn FnMut(f32, f32, f32, f32) -> Option<f32>,
        out: &mut Vec<DetailInstance>,
    ) {
        let Some(slot) = self.at(sx, sy) else { return };
        if self.slot_empty(sx, sy) || density <= 0.0 {
            return;
        }
        // X-Ray slot coordinates and box, in metres.
        let (xr_x, xr_z) = (sy, sx);
        let (min_x, min_z) = (xr_x as f32 * SLOT_SIZE, xr_z as f32 * SLOT_SIZE);
        let (min_y, max_y) = (slot.y_base, slot.y_base + slot.y_height);
        let jitter = density / 1.7;
        let d_size = (SLOT_SIZE / density).ceil() as u32;
        let seed = 0x1207_1980 ^ xr_x.wrapping_mul(xr_z);
        let (mut r_selection, mut r_jitter, mut r_yaw, mut r_scale) = (
            XrRandom::new(seed),
            XrRandom::new(seed),
            XrRandom::new(seed),
            XrRandom::new(seed),
        );
        for z in 0..=d_size {
            for x in 0..=d_size {
                let shift_x = r_jitter.below(16) as u32;
                let shift_z = r_jitter.below(16) as u32;
                let mut selected = [0usize; 4];
                let mut n = 0;
                for p in 0..4 {
                    if slot.id[p] != EMPTY
                        && interpolate_and_dither(
                            &slot.alpha[p],
                            x,
                            z,
                            shift_x,
                            shift_z,
                            d_size,
                            &self.dither,
                        )
                    {
                        selected[n] = p;
                        n += 1;
                    }
                }
                if n == 0 {
                    continue;
                }
                let part = if n == 1 {
                    selected[0]
                } else {
                    selected[r_selection.below(n as i32) as usize]
                };
                let object = &self.objects[usize::from(slot.id[part])];
                let rx = (x as f32 / d_size as f32) * SLOT_SIZE + min_x;
                let rz = (z as f32 / d_size as f32) * SLOT_SIZE + min_z;
                // `Fvector::set(a, b, c)` with the jitter calls as arguments: MSVC evaluates
                // them right to left.
                let jz = r_jitter.signed(jitter);
                let jx = r_jitter.signed(jitter);
                let (px, pz) = (rx + jx, rz + jz);
                // Unreal: X = X-Ray z, and Y = X-Ray x.
                let Some(ground_z) = ground(
                    pz * 100.0,
                    px * 100.0,
                    max_y * 100.0,
                    (min_y - 0.05) * 100.0,
                ) else {
                    continue;
                };
                if ground_z < min_y * 100.0 {
                    continue;
                }
                let scale =
                    r_scale.between(object.min_scale * 0.5, object.max_scale * 0.9) * height_scale;
                let yaw = r_yaw.between(0.0, std::f32::consts::TAU);
                out.push(DetailInstance {
                    object: slot.id[part],
                    position: [pz * 100.0, px * 100.0, ground_z],
                    yaw,
                    scale,
                    sun: slot.sun,
                    hemi: slot.hemi,
                });
            }
        }
    }

    /// Returns the 16 x 16 dither matrix `generate_slot` compares densities against
    /// (`[column][row]`).
    pub fn dither_matrix(&self) -> &[[i32; 16]; 16] {
        &self.dither
    }

    /// Returns an object as an .nmesh (a two-sided masked material with its
    /// texture), for the Unreal loader.
    pub fn object_nmesh(&self, object: usize, texture_key: &str) -> Vec<u8> {
        let mut mesh = Mesh::default();
        let Some(o) = self.objects.get(object) else {
            return write_nmesh(&mesh);
        };
        for v in &o.vertices {
            mesh.vertices.push(NmeshVertex {
                position: [v[0], v[1], v[2]],
                normal: [0.0, 0.0, 1.0], // grass is lit like the ground under it
                tangent: [1.0, 0.0, 0.0, 1.0],
                uv0: [v[3], v[4]],
                uv1: [v[3], v[4]],
                color: [255; 4],
            });
        }
        mesh.indices = o.indices.iter().map(|&index| u32::from(index)).collect();
        mesh.materials.push(MeshMaterial {
            shader: o.shader.clone(),
            textures: texture_key.to_string(),
            blend: BlendMode::Masked,
            flags: MATERIAL_TWO_SIDED,
        });
        mesh.sections.push(NmeshSection {
            first_index: 0,
            index_count: mesh.indices.len() as u32,
            material_index: 0,
        });
        write_nmesh(&mesh)
    }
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

    fn object(texture: &str) -> Vec<u8> {
        let mut out = b"details\\blend\0".to_vec();
        out.extend_from_slice(texture.as_bytes());
        out.push(0);
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&0.5f32.to_le_bytes());
        out.extend_from_slice(&1.5f32.to_le_bytes());
        out.extend_from_slice(&3u32.to_le_bytes());
        out.extend_from_slice(&3u32.to_le_bytes());
        for vertex in [
            [0.0f32, 0.0, 0.0, 0.0, 1.0],
            [0.1, 0.0, 0.0, 1.0, 1.0],
            [0.0, 0.5, 0.0, 0.0, 0.0],
        ] {
            for value in vertex {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        for index in [0u16, 1, 9] {
            out.extend_from_slice(&index.to_le_bytes());
        }
        out
    }

    /// Makes a slot: base height (0.2 m steps from -200 m), height (0.1 m steps),
    /// four object ids, light and four density maps.
    fn slot(base: u32, height: u32, ids: [u32; 4], palettes: [u16; 4]) -> Vec<u8> {
        let lo = base | (height << 12) | (ids[0] << 20) | (ids[1] << 26);
        let hi = ids[2] | (ids[3] << 6) | (15 << 12) | (5 << 16);
        let mut out = [&lo.to_le_bytes()[..], &hi.to_le_bytes()[..]].concat();
        for palette in palettes {
            out.extend_from_slice(&palette.to_le_bytes());
        }
        out
    }

    /// Makes a 2 x 2 grid whose slot (0, 0) is X-Ray's slot (1, 1) of the file: one
    /// full slot of grass, one with two objects, one empty, and one naming an
    /// object that isn't there.
    fn file() -> Vec<u8> {
        let mut header = Vec::new();
        for value in [3u32, 2, 1, 1, 2, 2] {
            header.extend_from_slice(&value.to_le_bytes());
        }
        let objects = [
            chunk(0, &object("build_details")),
            chunk(1, &object("grass2")),
        ]
        .concat();
        let slots = [
            slot(1000, 20, [0, 63, 63, 63], [0xFFFF, 0, 0, 0]),
            slot(1000, 20, [0, 1, 63, 63], [0xFFFF, 0xFFFF, 0, 0]),
            slot(1000, 20, [63, 63, 63, 63], [0; 4]),
            slot(1005, 10, [7, 0, 63, 63], [0xFFFF, 0, 0, 0]),
        ]
        .concat();
        [chunk(0, &header), chunk(1, &objects), chunk(2, &slots)].concat()
    }

    #[test]
    fn objects_and_slots() {
        let mut details = DetailData::default();
        details.load(&file()).unwrap();
        assert_eq!(details.objects().len(), 2);
        let grass = &details.objects()[0];
        assert!(
            grass.shader == "details\\blend"
                && grass.texture == "build_details"
                && grass.flags == 1
                && grass.min_scale == 0.5
                && grass.max_scale == 1.5
        );
        assert_eq!(grass.vertices[2], [0.0, 0.0, 50.0, 0.0, 0.0]); // X-Ray y 0.5 m up
        assert_eq!(grass.indices, [0, 1, 0]); // an index past the vertices becomes 0

        assert_eq!(details.slot_range(), Some((-1, -1, 0, 0)));
        assert!(
            !details.slot_empty(-1, -1)
                && !details.slot_empty(-1, 0)
                && details.slot_empty(0, -1)
                && details.slot_empty(0, 0)
                && details.slot_empty(5, 5)
        );
        assert_eq!(details.slot_height(-1, -1), (0.0, 200.0));
        let data = details.get_slot(-1, 0).unwrap();
        assert!(
            data.xr_x == 0
                && data.xr_z == -1
                && data.id == [0, 1, 63, 63]
                && data.alpha[1] == [255.0; 4]
                && data.sun == 1.0
                && (data.hemi - 1.0 / 3.0).abs() < 1e-6
        );
        assert!(details.get_slot(2, 2).is_none());
        // The dither matrix: every level 0..=254 appears, in X-Ray's order.
        assert!(
            details.dither_matrix()[0][0] == 0
                && details
                    .dither_matrix()
                    .iter()
                    .flatten()
                    .all(|&level| (0..255).contains(&level))
        );

        let nmesh = details.object_nmesh(0, "levels/l/build_details");
        assert!(&nmesh[..4] == b"NMSH" && details.object_nmesh(9, "x").len() == 64);

        assert_eq!(
            DetailData::default().load(&chunk(0, &2u32.to_le_bytes())),
            Err(DetailsError::UnsupportedVersion(2))
        );
        assert!(
            DetailData::default().load(b"").is_err()
                && DetailData::default().slot_range().is_none()
        );
    }

    #[test]
    fn grass_where_the_game_puts_it() {
        let mut details = DetailData::default();
        details.load(&file()).unwrap();
        let mut flat = |_: f32, _: f32, _: f32, bottom: f32| Some(bottom + 10.0);
        let mut first = Vec::new();
        details.generate_slot(-1, -1, 0.3, 1.0, &mut flat, &mut first);
        // A full density map: every point of the jittered grid (ceil(2 / 0.3) + 1 = 8 a
        // side).
        assert_eq!(first.len(), 64);
        // The same slot gives the same grass every time.
        let mut again = Vec::new();
        details.generate_slot(-1, -1, 0.3, 1.0, &mut flat, &mut again);
        assert_eq!(first, again);
        for instance in &first {
            assert!(
                instance.object == 0 && instance.sun == 1.0 && (0.0..=6.3).contains(&instance.yaw)
            );
            assert!((0.25..=1.35).contains(&instance.scale)); // 0.5 * min .. 0.9 * max

            // Inside the slot (2 m square at -2 m), give or take the jitter.
            assert!(
                (-220.0..=20.0).contains(&instance.position[0])
                    && (-220.0..=20.0).contains(&instance.position[1])
                    && instance.position[2] == 5.0
            );
        }
        // Two objects in a slot, and both appear.
        let mut two = Vec::new();
        details.generate_slot(-1, 0, 0.3, 2.0, &mut flat, &mut two);
        assert!(
            two.iter().any(|i| i.object == 0)
                && two.iter().any(|i| i.object == 1)
                && two.len() == 64
        );
        // No ground, ground under the slot, an empty slot or no density: nothing.
        let mut none = Vec::new();
        details.generate_slot(-1, -1, 0.3, 1.0, &mut |_, _, _, _| None, &mut none);
        details.generate_slot(
            -1,
            -1,
            0.3,
            1.0,
            &mut |_, _, _, bottom| Some(bottom - 1.0),
            &mut none,
        );
        details.generate_slot(0, -1, 0.3, 1.0, &mut flat, &mut none);
        details.generate_slot(-1, -1, 0.0, 1.0, &mut flat, &mut none);
        assert!(none.is_empty());
    }

    #[test]
    fn the_games_random_numbers() {
        // MSVC's `rand()` from seed 1: 41, 18467, 6334.
        let mut random = XrRandom::new(1);
        assert_eq!([random.i(), random.i(), random.i()], [41, 18467, 6334]);
    }
}
