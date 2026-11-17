//! X-Ray's sound environments (reverb): the EAX presets in senvironment.xr and,
//! where a level has one, the level.snd_env geometry that says which preset
//! applies where. The port of `Converter/NoolithData/src/SoundEnvironment.cpp`
//! (OpenXRay xrSound/SoundRender_Environment.cpp and SoundRender_Scene.cpp).
//!
//! X-Ray picks the environment under the listener: a ray straight down hits the
//! snd_env geometry, and the triangle's front or back face (seen from above or
//! below) names the preset.

use crate::chunks::ByteReader;
use crate::mesh::to_unreal;
use crate::text::lower;

/// One EAX 2.0 listener preset, in X-Ray's units (levels in millibels, times in
/// seconds).
#[derive(Clone, Debug, PartialEq)]
pub struct SoundEnvironment {
    pub name: String,
    /// -10000..0 mB.
    pub room: f32,
    /// -10000..0 mB.
    pub room_hf: f32,
    pub room_rolloff_factor: f32,
    /// Seconds.
    pub decay_time: f32,
    pub decay_hf_ratio: f32,
    /// -10000..1000 mB.
    pub reflections: f32,
    /// Seconds.
    pub reflections_delay: f32,
    /// -10000..2000 mB.
    pub reverb: f32,
    /// Seconds.
    pub reverb_delay: f32,
    /// Metres.
    pub environment_size: f32,
    pub environment_diffusion: f32,
    /// mB per metre.
    pub air_absorption_hf: f32,
}

impl Default for SoundEnvironment {
    fn default() -> SoundEnvironment {
        SoundEnvironment {
            name: String::new(),
            room: -10000.0,
            room_hf: -100.0,
            room_rolloff_factor: 0.0,
            decay_time: 1.49,
            decay_hf_ratio: 0.83,
            reflections: -2602.0,
            reflections_delay: 0.007,
            reverb: 200.0,
            reverb_delay: 0.011,
            environment_size: 7.5,
            environment_diffusion: 1.0,
            air_absorption_hf: -5.0,
        }
    }
}

/// The same preset as OpenAL EFX reverb parameters (linear gains), which
/// Unreal's `UReverbEffect` uses too. The conversion is as in the EFX "EAX
/// reverb" mapping (Creative's EFX guide).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReverbSettings {
    /// 0..1.
    pub density: f32,
    /// 0..1.
    pub diffusion: f32,
    /// 0..1.
    pub gain: f32,
    /// 0..1.
    pub gain_hf: f32,
    /// 0.1..20 s.
    pub decay_time: f32,
    /// 0.1..2.
    pub decay_hf_ratio: f32,
    /// 0..3.16.
    pub reflections_gain: f32,
    pub reflections_delay: f32,
    /// 0..10.
    pub late_gain: f32,
    pub late_delay: f32,
    /// 0.892..1.
    pub air_absorption_gain_hf: f32,
    pub room_rolloff_factor: f32,
    /// The "identity" preset: no reverb at all.
    pub silent: bool,
}

fn mb_to_gain(millibels: f32) -> f32 {
    10.0f32.powf(millibels / 2000.0)
}

/// `std::min(hi, std::max(lo, v))`: a value that is not a number becomes `lo`.
fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    let raised = if lo < v { v } else { lo };
    if raised < hi {
        raised
    } else {
        hi
    }
}

pub fn to_reverb(e: &SoundEnvironment) -> ReverbSettings {
    ReverbSettings {
        silent: e.room <= -9999.0,
        // The EAX environment size drives the EFX density (size^3 / 16, capped at 1).
        density: clamp(
            e.environment_size * e.environment_size * e.environment_size / 16.0,
            0.0,
            1.0,
        ),
        diffusion: clamp(e.environment_diffusion, 0.0, 1.0),
        gain: clamp(mb_to_gain(e.room), 0.0, 1.0),
        gain_hf: clamp(mb_to_gain(e.room_hf), 0.0, 1.0),
        decay_time: clamp(e.decay_time, 0.1, 20.0),
        decay_hf_ratio: clamp(e.decay_hf_ratio, 0.1, 2.0),
        reflections_gain: clamp(mb_to_gain(e.reflections), 0.0, 3.16),
        reflections_delay: clamp(e.reflections_delay, 0.0, 0.3),
        late_gain: clamp(mb_to_gain(e.reverb), 0.0, 10.0),
        late_delay: clamp(e.reverb_delay, 0.0, 0.1),
        air_absorption_gain_hf: clamp(mb_to_gain(e.air_absorption_hf), 0.892, 1.0),
        room_rolloff_factor: clamp(e.room_rolloff_factor, 0.0, 10.0),
    }
}

#[derive(Clone, Debug, Default)]
pub struct SoundEnvironmentLibrary {
    environments: Vec<SoundEnvironment>,
}

impl SoundEnvironmentLibrary {
    /// Parses senvironment.xr (one chunk per preset, ids 0, 1, 2, ...).
    pub fn load(&mut self, data: &[u8]) -> Result<(), String> {
        self.environments.clear();
        for mut r in ByteReader::new(data).sub_chunks() {
            let version = r.u32()?;
            if version < 3 {
                continue;
            }
            let e = SoundEnvironment {
                name: r.string_z(),
                room: r.f32()?,
                room_hf: r.f32()?,
                room_rolloff_factor: r.f32()?,
                decay_time: r.f32()?,
                decay_hf_ratio: r.f32()?,
                reflections: r.f32()?,
                reflections_delay: r.f32()?,
                reverb: r.f32()?,
                reverb_delay: r.f32()?,
                environment_size: r.f32()?,
                environment_diffusion: r.f32()?,
                air_absorption_hf: r.f32()?,
            };
            self.environments.push(e);
        }
        Ok(())
    }

    pub fn environments(&self) -> &[SoundEnvironment] {
        &self.environments
    }

    /// Finds a preset by name, in any case.
    pub fn index_of(&self, name: &str) -> Option<usize> {
        let key = lower(name);
        self.environments.iter().position(|e| lower(&e.name) == key)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Tri {
    v: [[f32; 3]; 3],
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
    front: u16,
    back: u16,
}

/// A coarse 2D grid over the triangles (a cell is `CELL` cm).
const CELL: f32 = 1000.0;

/// `std::min` and `std::max` over three values.
fn min3(a: f32, b: f32, c: f32) -> f32 {
    let m = if b < a { b } else { a };
    if c < m {
        c
    } else {
        m
    }
}

fn max3(a: f32, b: f32, c: f32) -> f32 {
    let m = if a < b { b } else { a };
    if m < c {
        c
    } else {
        m
    }
}

/// level.snd_env: triangles (Unreal space, cm), tagged with the presets on each
/// side.
#[derive(Clone, Debug, Default)]
pub struct SoundEnvironmentGeometry {
    tris: Vec<Tri>,
    min_x: f32,
    min_y: f32,
    size_x: i32,
    size_y: i32,
    grid: Vec<Vec<u32>>,
}

impl SoundEnvironmentGeometry {
    /// Parses level.snd_env, and resolves its preset names against the library.
    /// Returns an error on bad data.
    pub fn load(&mut self, data: &[u8], library: &SoundEnvironmentLibrary) -> Result<(), String> {
        self.tris.clear();
        self.grid.clear();
        let root = ByteReader::new(data);
        // Chunk 0: preset names (stringZ...). Chunk 1: hdrCFORM + Fvector[] + TRI{u32
        // v[3], u32 dummy}[].
        let mut ids: Vec<u16> = Vec::new();
        let mut names = root.require_chunk(0, "snd_env names")?;
        while !names.at_end() {
            let name = names.string_z();
            ids.push(library.index_of(&name).unwrap_or(0) as u16);
        }
        let mut geometry = root.require_chunk(1, "snd_env geometry")?;
        geometry.u32()?; // version
        let vertex_count = geometry.u32()? as usize;
        let face_count = geometry.u32()? as usize;
        geometry.skip(24)?; // bounding box
        geometry.need_items(vertex_count, 12)?;
        let mut vertices = Vec::with_capacity(vertex_count);
        for _ in 0..vertex_count {
            let p: [f32; 3] = geometry.get()?;
            vertices.push(to_unreal(p[0], p[1], p[2]));
        }
        geometry.need_items(face_count, 16)?; // CDB::TRI
        self.tris.reserve(face_count);
        for _ in 0..face_count {
            let t: [u32; 4] = geometry.get()?;
            if t[..3].iter().any(|&index| index as usize >= vertex_count) {
                continue;
            }
            let mut tri = Tri::default();
            for k in 0..3 {
                let vertex = vertices[t[k] as usize];
                tri.v[k] = [vertex.x, vertex.y, vertex.z];
            }
            let (front, back) = ((t[3] & 0xFFFF) as usize, (t[3] >> 16) as usize);
            tri.front = ids.get(front).copied().unwrap_or(0);
            tri.back = ids.get(back).copied().unwrap_or(0);
            tri.min_x = min3(tri.v[0][0], tri.v[1][0], tri.v[2][0]);
            tri.max_x = max3(tri.v[0][0], tri.v[1][0], tri.v[2][0]);
            tri.min_y = min3(tri.v[0][1], tri.v[1][1], tri.v[2][1]);
            tri.max_y = max3(tri.v[0][1], tri.v[1][1], tri.v[2][1]);
            self.tris.push(tri);
        }
        let Some(first) = self.tris.first() else {
            return Ok(());
        };
        let (mut max_x, mut max_y) = (first.max_x, first.max_y);
        self.min_x = first.min_x;
        self.min_y = first.min_y;
        for t in &self.tris {
            if t.min_x < self.min_x {
                self.min_x = t.min_x;
            }
            if t.min_y < self.min_y {
                self.min_y = t.min_y;
            }
            if max_x < t.max_x {
                max_x = t.max_x;
            }
            if max_y < t.max_y {
                max_y = t.max_y;
            }
        }
        self.size_x = (((max_x - self.min_x) / CELL) as i32)
            .saturating_add(1)
            .max(1);
        self.size_y = (((max_y - self.min_y) / CELL) as i32)
            .saturating_add(1)
            .max(1);
        self.grid = vec![Vec::new(); self.size_x as usize * self.size_y as usize];
        for (i, t) in self.tris.iter().enumerate() {
            let (x0, x1) = (
                ((t.min_x - self.min_x) / CELL) as i32,
                ((t.max_x - self.min_x) / CELL) as i32,
            );
            let (y0, y1) = (
                ((t.min_y - self.min_y) / CELL) as i32,
                ((t.max_y - self.min_y) / CELL) as i32,
            );
            let mut y = y0;
            while y <= y1 && y < self.size_y {
                let mut x = x0;
                while x <= x1 && x < self.size_x {
                    self.grid[y as usize * self.size_x as usize + x as usize].push(i as u32);
                    x += 1;
                }
                y += 1;
            }
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.tris.is_empty()
    }

    pub fn triangle_count(&self) -> usize {
        self.tris.len()
    }

    /// Returns the preset index (into the library) for a listener at p (Unreal
    /// space, cm), by X-Ray's ray straight down. Returns nothing if nothing is
    /// below.
    pub fn query(&self, p: [f32; 3]) -> Option<usize> {
        if self.tris.is_empty() {
            return None;
        }
        let gx = ((p[0] - self.min_x) / CELL).floor() as i32;
        let gy = ((p[1] - self.min_y) / CELL).floor() as i32;
        if gx < 0 || gy < 0 || gx >= self.size_x || gy >= self.size_y {
            return None;
        }
        const RANGE: f32 = 1000.0 * 100.0; // X-Ray: 1000 m
        let mut best_distance = RANGE;
        let mut best = None;
        for &i in &self.grid[gy as usize * self.size_x as usize + gx as usize] {
            let t = &self.tris[i as usize];
            if p[0] < t.min_x || p[0] > t.max_x || p[1] < t.min_y || p[1] > t.max_y {
                continue;
            }
            // A barycentric test in the XY plane, then the height of the triangle at p.
            let (a, b, c) = (t.v[0], t.v[1], t.v[2]);
            let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
            if d.abs() < 1e-6 {
                continue;
            }
            let u = ((b[1] - c[1]) * (p[0] - c[0]) + (c[0] - b[0]) * (p[1] - c[1])) / d;
            let v = ((c[1] - a[1]) * (p[0] - c[0]) + (a[0] - c[0]) * (p[1] - c[1])) / d;
            let w = 1.0 - u - v;
            if u < 0.0 || v < 0.0 || w < 0.0 {
                continue;
            }
            let z = u * a[2] + v * b[2] + w * c[2];
            let distance = p[2] - z;
            if distance < 0.0 || distance >= best_distance {
                continue;
            }
            best_distance = distance;
            // The ray points down, so a face whose normal points up is seen from its front.
            // This is X-Ray's normal (v1 - v0) x (v2 - v0) up component, written with the
            // Unreal axes (X-Ray's x, y, z = Unreal's y, z, x).
            let up = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            best = Some(usize::from(if up > 0.0 { t.front } else { t.back }));
        }
        best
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

    fn preset(version: u32, name: &str, room: f32, size: f32) -> Vec<u8> {
        let mut out = version.to_le_bytes().to_vec();
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        for value in [
            room, -500.0, 0.0, 2.0, 0.5, -1000.0, 0.02, 100.0, 0.03, size, 0.9, -5.0,
        ] {
            out.extend_from_slice(&f32::to_le_bytes(value));
        }
        out
    }

    fn library() -> SoundEnvironmentLibrary {
        let file = [
            chunk(0, &preset(4, "identity", -10000.0, 7.5)),
            chunk(1, &preset(2, "too_old", 0.0, 1.0)),
            chunk(2, &preset(4, "Cave", -1000.0, 2.0)),
            chunk(3, &preset(4, "field", -3000.0, 50.0)),
        ]
        .concat();
        let mut library = SoundEnvironmentLibrary::default();
        library.load(&file).unwrap();
        library
    }

    #[test]
    fn presets_and_reverb() {
        let library = library();
        assert_eq!(library.environments().len(), 3); // the old-version one is left out
        assert_eq!(
            (library.index_of("CAVE"), library.index_of("too_old")),
            (Some(1), None)
        );
        let cave = to_reverb(&library.environments()[1]);
        assert!(
            !cave.silent && cave.density == 0.5 && cave.diffusion == 0.9 && cave.decay_time == 2.0
        );
        assert!(
            (cave.gain - 0.316_227_8).abs() < 1e-6 && (cave.late_gain - 1.122_018_5).abs() < 1e-6
        );
        assert!(
            (cave.air_absorption_gain_hf - 0.994_26).abs() < 1e-5
                && cave.late_delay == 0.03
                && cave.reflections_delay == 0.02
        );
        assert!(
            to_reverb(&library.environments()[0]).silent
                && to_reverb(&library.environments()[2]).density == 1.0
        );
        assert_eq!(clamp(f32::NAN, 0.25, 1.0), 0.25);
        // A preset cut short is an error.
        let mut broken = SoundEnvironmentLibrary::default();
        assert!(broken
            .load(&chunk(0, &preset(4, "cut", 0.0, 1.0)[..20]))
            .is_err());
    }

    #[test]
    fn the_preset_under_the_listener() {
        let library = library();
        // A floor of two triangles 2 m up (X-Ray's y), 20 m square, with a cave above
        // and a field below, and a higher triangle over one corner, facing down.
        let names = b"cave\0field\0unknown\0".to_vec();
        let vertices: [[f32; 3]; 7] = [
            [0.0, 2.0, 0.0],
            [20.0, 2.0, 0.0],
            [20.0, 2.0, 20.0],
            [0.0, 2.0, 20.0],
            [0.0, 6.0, 0.0],
            [5.0, 6.0, 0.0],
            [0.0, 6.0, 5.0],
        ];
        let triangles: [[u32; 4]; 4] = [
            [0, 2, 1, 1 << 16],
            [0, 3, 2, 1 << 16],
            [4, 5, 6, 1 << 16],
            [0, 1, 99, 0],
        ];
        let mut geometry = Vec::new();
        for value in [4u32, vertices.len() as u32, triangles.len() as u32] {
            geometry.extend_from_slice(&value.to_le_bytes());
        }
        geometry.extend_from_slice(&[0u8; 24]);
        for vertex in vertices.iter().flatten() {
            geometry.extend_from_slice(&vertex.to_le_bytes());
        }
        for index in triangles.iter().flatten() {
            geometry.extend_from_slice(&index.to_le_bytes());
        }
        let file = [chunk(0, &names), chunk(1, &geometry)].concat();
        let mut level = SoundEnvironmentGeometry::default();
        level.load(&file, &library).unwrap();
        // The one with a bad index is left out.
        assert!(!level.is_empty() && level.triangle_count() == 3);

        // Unreal space: X = X-Ray z, Y = X-Ray x, Z = X-Ray y, in cm.
        assert_eq!(level.query([1000.0, 1000.0, 300.0]), Some(1)); // above the floor: cave
        assert_eq!(level.query([1000.0, 1000.0, 100.0]), None); // under it: nothing below
        assert_eq!(level.query([100.0, 100.0, 700.0]), Some(2)); // over the high one, from its back
        assert_eq!(level.query([100.0, 100.0, 500.0]), Some(1)); // between the two: the floor
        assert_eq!(level.query([5000.0, 1000.0, 300.0]), None); // off the geometry
        assert_eq!(level.query([-10.0, 1000.0, 300.0]), None);

        assert!(level.load(&chunk(0, &names), &library).is_err()); // no geometry chunk
        assert!(SoundEnvironmentGeometry::default()
            .query([0.0, 0.0, 0.0])
            .is_none());
    }
}
