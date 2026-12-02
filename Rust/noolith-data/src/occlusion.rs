//! X-Ray's view-occlusion (`level.hom`) and sound-occlusion (`level.som`)
//! meshes, from OpenXRay `Layers/xrRender/HOM.cpp`, `occRasterizer.cpp` and
//! `xrSound/SoundRender_Core.cpp`.
//!
//! - [`read_hom`] reads `level.hom` (chunk `0` version `0`, chunk `1` 40-byte
//!   `occTri` records in X-Ray metres with bit 0 = two-sided).
//! - [`HomRasterizer`] rasterizes occluder triangles into a low-resolution
//!   (`160x90`) perspective-correct `1/w` depth buffer with an `8x8` tile
//!   minimum pyramid for conservative AABB occlusion queries.
//! - [`read_som`] reads `level.som` (chunk `0` version `0`, chunk `1` 44-byte
//!   `SOM_Poly` records with `two_sided` and transmission `occ` in `0..=1`) into
//!   a 2D XZ grid for segment-triangle sound transmission queries.

use crate::chunks::{ByteReader, ReadError};

const CHUNK_VERSION: u32 = 0;
const CHUNK_POLYS: u32 = 1;
const HOM_TRI_BYTES: usize = 40;
const SOM_POLY_BYTES: usize = 44;

/// Software HOM rasterizer width in pixels.
pub const HOM_WIDTH: usize = 160;
/// Software HOM rasterizer height in pixels.
pub const HOM_HEIGHT: usize = 90;
const TILE_SIZE: usize = 8;
const TILES_X: usize = HOM_WIDTH / TILE_SIZE;
const TILES_Y: usize = HOM_HEIGHT / TILE_SIZE;
const NEAR_W: f32 = 0.08;
const SOM_CELL_M: f32 = 8.0;

/// One occluder triangle from `level.hom`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HomTriangle {
    pub v: [[f32; 3]; 3],
    pub two_sided: bool,
}

/// Parsed `level.hom` occluder mesh (vertices in X-Ray metres).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HomMesh {
    triangles: Vec<HomTriangle>,
}

impl HomMesh {
    pub fn triangles(&self) -> &[HomTriangle] {
        &self.triangles
    }

    pub fn len(&self) -> usize {
        self.triangles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// Maps vertices into a front-end world space, optionally swapping `v[1]`
    /// and `v[2]` when converting from left-handed X-Ray to right-handed space.
    pub fn transformed(
        &self,
        map_point: impl Fn([f32; 3]) -> [f32; 3],
        flip_winding: bool,
    ) -> Vec<HomTriangle> {
        self.triangles
            .iter()
            .map(|tri| {
                let (a, b, c) = if flip_winding {
                    (tri.v[0], tri.v[2], tri.v[1])
                } else {
                    (tri.v[0], tri.v[1], tri.v[2])
                };
                HomTriangle {
                    v: [map_point(a), map_point(b), map_point(c)],
                    two_sided: tri.two_sided,
                }
            })
            .collect()
    }
}

/// Parses a `level.hom` binary buffer.
pub fn read_hom(data: &[u8]) -> Result<HomMesh, ReadError> {
    let root = ByteReader::new(data);
    let mut ver = root.require_chunk(CHUNK_VERSION, "HOM version")?;
    let _version = ver.u32()?;
    let mut polys = root.require_chunk(CHUNK_POLYS, "HOM triangles")?;
    let count = polys.remaining() / HOM_TRI_BYTES;
    let mut triangles = Vec::with_capacity(count);
    for _ in 0..count {
        let v0: [f32; 3] = polys.get()?;
        let v1: [f32; 3] = polys.get()?;
        let v2: [f32; 3] = polys.get()?;
        let flags = polys.u32()?;
        triangles.push(HomTriangle {
            v: [v0, v1, v2],
            two_sided: flags & 1 != 0,
        });
    }
    Ok(HomMesh { triangles })
}

fn mul_mat4(m: &[f32; 16], p: [f32; 4]) -> [f32; 4] {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12] * p[3],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13] * p[3],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14] * p[3],
        m[3] * p[0] + m[7] * p[1] + m[11] * p[2] + m[15] * p[3],
    ]
}

/// Clips a clip-space triangle against `clip.w >= NEAR_W`, writing 0, 3, or 4
/// vertices into `out` and returning the vertex count.
fn clip_near(tri: [[f32; 4]; 3], out: &mut [[f32; 4]; 4]) -> usize {
    let mut len = 0usize;
    for i in 0..3 {
        let cur = tri[i];
        let next = tri[(i + 1) % 3];
        let cur_in = cur[3] >= NEAR_W;
        let next_in = next[3] >= NEAR_W;
        if cur_in {
            out[len] = cur;
            len += 1;
        }
        if cur_in != next_in {
            let denom = next[3] - cur[3];
            if denom.abs() > 1e-8 {
                let t = ((NEAR_W - cur[3]) / denom).clamp(0.0, 1.0);
                out[len] = [0, 1, 2, 3].map(|k| cur[k] + (next[k] - cur[k]) * t);
                out[len][3] = NEAR_W;
                len += 1;
            }
        }
    }
    len
}

/// CPU software `1/w` depth rasterizer for `level.hom` occluder culling.
#[derive(Clone, Debug)]
pub struct HomRasterizer {
    inv_w: Vec<f32>,
    tile_min_inv_w: Vec<f32>,
    active: bool,
}

impl Default for HomRasterizer {
    fn default() -> Self {
        HomRasterizer {
            inv_w: vec![0.0; HOM_WIDTH * HOM_HEIGHT],
            tile_min_inv_w: vec![0.0; TILES_X * TILES_Y],
            active: false,
        }
    }
}

impl HomRasterizer {
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Projects and rasterizes world-space HOM triangles using column-major
    /// `view_proj` (`clip_from_world`). Front-facing triangles are expected to
    /// wind counter-clockwise in NDC `(+X right, +Y up)`.
    pub fn prepare(&mut self, tris: &[HomTriangle], view_proj: &[f32; 16]) {
        self.prepare_with_eye(tris, view_proj, None);
    }

    /// Projects and rasterizes world-space HOM triangles with optional world-space
    /// backface rejection for one-sided occluders before clip-space transformation.
    pub fn prepare_with_eye(
        &mut self,
        tris: &[HomTriangle],
        view_proj: &[f32; 16],
        eye: Option<[f32; 3]>,
    ) {
        self.inv_w.fill(0.0);
        self.tile_min_inv_w.fill(0.0);
        self.active = false;
        if tris.is_empty() || (view_proj[3] == 0.0 && view_proj[7] == 0.0 && view_proj[11] == 0.0) {
            return;
        }
        let mut clipped = [[0.0f32; 4]; 4];
        for tri in tris {
            if !tri.two_sided
                && let Some(e) = eye
            {
                let ab = [
                    tri.v[1][0] - tri.v[0][0],
                    tri.v[1][1] - tri.v[0][1],
                    tri.v[1][2] - tri.v[0][2],
                ];
                let ac = [
                    tri.v[2][0] - tri.v[0][0],
                    tri.v[2][1] - tri.v[0][1],
                    tri.v[2][2] - tri.v[0][2],
                ];
                let nx = ab[1] * ac[2] - ab[2] * ac[1];
                let ny = ab[2] * ac[0] - ab[0] * ac[2];
                let nz = ab[0] * ac[1] - ab[1] * ac[0];
                let vx = e[0] - tri.v[0][0];
                let vy = e[1] - tri.v[0][1];
                let vz = e[2] - tri.v[0][2];
                if nx * vx + ny * vy + nz * vz <= 0.0 {
                    continue;
                }
            }
            let c0 = mul_mat4(view_proj, [tri.v[0][0], tri.v[0][1], tri.v[0][2], 1.0]);
            let c1 = mul_mat4(view_proj, [tri.v[1][0], tri.v[1][1], tri.v[1][2], 1.0]);
            let c2 = mul_mat4(view_proj, [tri.v[2][0], tri.v[2][1], tri.v[2][2], 1.0]);
            if (c0[3] < NEAR_W && c1[3] < NEAR_W && c2[3] < NEAR_W)
                || (c0[0] < -c0[3] && c1[0] < -c1[3] && c2[0] < -c2[3])
                || (c0[0] > c0[3] && c1[0] > c1[3] && c2[0] > c2[3])
                || (c0[1] < -c0[3] && c1[1] < -c1[3] && c2[1] < -c2[3])
                || (c0[1] > c0[3] && c1[1] > c1[3] && c2[1] > c2[3])
            {
                continue;
            }
            let n = clip_near([c0, c1, c2], &mut clipped);
            if n >= 3 {
                self.rasterize_tri(clipped[0], clipped[1], clipped[2], tri.two_sided);
            }
            if n == 4 {
                self.rasterize_tri(clipped[0], clipped[2], clipped[3], tri.two_sided);
            }
        }
        self.build_tiles();
    }

    fn rasterize_tri(&mut self, a: [f32; 4], b: [f32; 4], c: [f32; 4], two_sided: bool) {
        let project = |p: [f32; 4]| -> (f32, f32, f32) {
            let iw = 1.0 / p[3].max(NEAR_W);
            let sx = (p[0] * iw * 0.5 + 0.5) * HOM_WIDTH as f32;
            let sy = (p[1] * iw * 0.5 + 0.5) * HOM_HEIGHT as f32;
            (sx, sy, iw)
        };
        let (x0, y0, iw0) = project(a);
        let (mut x1, mut y1, mut iw1) = project(b);
        let (mut x2, mut y2, mut iw2) = project(c);
        let mut area2 = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0);
        if area2 < 0.0 {
            if !two_sided {
                return;
            }
            std::mem::swap(&mut x1, &mut x2);
            std::mem::swap(&mut y1, &mut y2);
            std::mem::swap(&mut iw1, &mut iw2);
            area2 = -area2;
        }
        if area2 <= 1e-5 {
            return;
        }
        let min_x = x0.min(x1).min(x2).floor().max(0.0) as usize;
        let max_x = (x0.max(x1).max(x2).ceil() as isize).clamp(0, HOM_WIDTH as isize - 1) as usize;
        let min_y = y0.min(y1).min(y2).floor().max(0.0) as usize;
        let max_y = (y0.max(y1).max(y2).ceil() as isize).clamp(0, HOM_HEIGHT as isize - 1) as usize;
        if min_x > max_x || min_y > max_y {
            return;
        }
        let inv_area = 1.0 / area2;
        let a12 = y1 - y2;
        let b12 = x2 - x1;
        let a20 = y2 - y0;
        let b20 = x0 - x2;
        let start_fx = min_x as f32 + 0.5;
        let start_fy = min_y as f32 + 0.5;
        let mut w0_row = (x1 - start_fx) * (y2 - start_fy) - (y1 - start_fy) * (x2 - start_fx);
        let mut w1_row = (x2 - start_fx) * (y0 - start_fy) - (y2 - start_fy) * (x0 - start_fx);
        let iw0_s = iw0 * inv_area;
        let iw1_s = iw1 * inv_area;
        let iw2_s = iw2 * inv_area;
        for py in min_y..=max_y {
            let row = py * HOM_WIDTH;
            let mut w0 = w0_row;
            let mut w1 = w1_row;
            for px in min_x..=max_x {
                let w2 = area2 - w0 - w1;
                if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                    let iw = w0 * iw0_s + w1 * iw1_s + w2 * iw2_s;
                    if iw > self.inv_w[row + px] {
                        self.inv_w[row + px] = iw;
                    }
                }
                w0 += a12;
                w1 += a20;
            }
            w0_row += b12;
            w1_row += b20;
        }
    }

    fn build_tiles(&mut self) {
        let mut any = false;
        for ty in 0..TILES_Y {
            for tx in 0..TILES_X {
                let mut m = f32::INFINITY;
                for dy in 0..TILE_SIZE {
                    let row = (ty * TILE_SIZE + dy) * HOM_WIDTH + tx * TILE_SIZE;
                    for dx in 0..TILE_SIZE {
                        let v = self.inv_w[row + dx];
                        if v > 0.0 {
                            any = true;
                        }
                        if v < m {
                            m = v;
                        }
                    }
                }
                self.tile_min_inv_w[ty * TILES_X + tx] = m;
            }
        }
        self.active = any;
    }

    /// Returns `false` only when the world-space AABB `(min, max)` is strictly
    /// in front of the near plane, inside the screen, and every covered pixel
    /// (with a 1-pixel silhouette guard) is occluded by closer HOM geometry.
    pub fn is_aabb_visible(&self, view_proj: &[f32; 16], min: [f32; 3], max: [f32; 3]) -> bool {
        if !self.active {
            return true;
        }
        let base = mul_mat4(view_proj, [min[0], min[1], min[2], 1.0]);
        let dx = max[0] - min[0];
        let dy = max[1] - min[1];
        let dz = max[2] - min[2];
        let step_x = [
            view_proj[0] * dx,
            view_proj[1] * dx,
            view_proj[2] * dx,
            view_proj[3] * dx,
        ];
        let step_y = [
            view_proj[4] * dy,
            view_proj[5] * dy,
            view_proj[6] * dy,
            view_proj[7] * dy,
        ];
        let step_z = [
            view_proj[8] * dz,
            view_proj[9] * dz,
            view_proj[10] * dz,
            view_proj[11] * dz,
        ];
        let mut ndc_min_x = f32::INFINITY;
        let mut ndc_max_x = f32::NEG_INFINITY;
        let mut ndc_min_y = f32::INFINITY;
        let mut ndc_max_y = f32::NEG_INFINITY;
        let mut nearest_w = f32::INFINITY;
        for mask in 0..8u8 {
            let mut cx = base[0];
            let mut cy = base[1];
            let mut cw = base[3];
            if mask & 1 != 0 {
                cx += step_x[0];
                cy += step_x[1];
                cw += step_x[3];
            }
            if mask & 2 != 0 {
                cx += step_y[0];
                cy += step_y[1];
                cw += step_y[3];
            }
            if mask & 4 != 0 {
                cx += step_z[0];
                cy += step_z[1];
                cw += step_z[3];
            }
            if cw <= NEAR_W {
                return true;
            }
            nearest_w = nearest_w.min(cw);
            let iw = 1.0 / cw;
            let nx = cx * iw;
            let ny = cy * iw;
            ndc_min_x = ndc_min_x.min(nx);
            ndc_max_x = ndc_max_x.max(nx);
            ndc_min_y = ndc_min_y.min(ny);
            ndc_max_y = ndc_max_y.max(ny);
        }
        if ndc_max_x < -1.0 || ndc_min_x > 1.0 || ndc_max_y < -1.0 || ndc_min_y > 1.0 {
            return true;
        }
        let w = HOM_WIDTH as f32;
        let h = HOM_HEIGHT as f32;
        let x0 = (((ndc_min_x.max(-1.0) * 0.5 + 0.5) * w).floor() as isize - 1)
            .clamp(0, HOM_WIDTH as isize - 1) as usize;
        let x1 = (((ndc_max_x.min(1.0) * 0.5 + 0.5) * w).ceil() as isize)
            .clamp(0, HOM_WIDTH as isize - 1) as usize;
        let y0 = (((ndc_min_y.max(-1.0) * 0.5 + 0.5) * h).floor() as isize - 1)
            .clamp(0, HOM_HEIGHT as isize - 1) as usize;
        let y1 = (((ndc_max_y.min(1.0) * 0.5 + 0.5) * h).ceil() as isize)
            .clamp(0, HOM_HEIGHT as isize - 1) as usize;
        let aabb_inv_w = (1.0 / nearest_w) * 1.005 + 1e-4;
        !self.rect_occluded(x0, y0, x1, y1, aabb_inv_w)
    }

    fn rect_occluded(&self, x0: usize, y0: usize, x1: usize, y1: usize, aabb_inv_w: f32) -> bool {
        let tx0 = x0 / TILE_SIZE;
        let tx1 = x1 / TILE_SIZE;
        let ty0 = y0 / TILE_SIZE;
        let ty1 = y1 / TILE_SIZE;
        for ty in ty0..=ty1 {
            let py_start = (ty * TILE_SIZE).max(y0);
            let py_end = (ty * TILE_SIZE + TILE_SIZE - 1).min(y1);
            let full_y = py_start == ty * TILE_SIZE && py_end == ty * TILE_SIZE + TILE_SIZE - 1;
            for tx in tx0..=tx1 {
                let px_start = (tx * TILE_SIZE).max(x0);
                let px_end = (tx * TILE_SIZE + TILE_SIZE - 1).min(x1);
                let full_x = px_start == tx * TILE_SIZE && px_end == tx * TILE_SIZE + TILE_SIZE - 1;
                if full_x && full_y {
                    if self.tile_min_inv_w[ty * TILES_X + tx] <= aabb_inv_w {
                        return false;
                    }
                    continue;
                }
                for py in py_start..=py_end {
                    let row = py * HOM_WIDTH;
                    for px in px_start..=px_end {
                        if self.inv_w[row + px] <= aabb_inv_w {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }
}

/// One sound-occluder polygon from `level.som` (vertices in X-Ray metres).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SomPoly {
    pub v: [[f32; 3]; 3],
    pub two_sided: bool,
    /// Sound transmission factor in `0.0..=1.0` (`0.05` heavy concrete, `0.6` wood).
    pub occ: f32,
}

/// Spatial sound-occlusion mesh (`level.som`), indexed in a 2D XZ grid.
#[derive(Clone, Debug, Default)]
pub struct SomMesh {
    polys: Vec<SomPoly>,
    min_x: f32,
    min_z: f32,
    cols: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
}

/// Parses a `level.som` binary buffer and builds its XZ spatial index.
pub fn read_som(data: &[u8]) -> Result<SomMesh, ReadError> {
    let root = ByteReader::new(data);
    let mut ver = root.require_chunk(CHUNK_VERSION, "SOM version")?;
    let _version = ver.u32()?;
    let mut chunk = root.require_chunk(CHUNK_POLYS, "SOM polygons")?;
    let count = chunk.remaining() / SOM_POLY_BYTES;
    let mut polys = Vec::with_capacity(count);
    for _ in 0..count {
        let v0: [f32; 3] = chunk.get()?;
        let v1: [f32; 3] = chunk.get()?;
        let v2: [f32; 3] = chunk.get()?;
        let two_sided = chunk.u32()? != 0;
        let occ = chunk.f32()?.clamp(0.0, 1.0);
        polys.push(SomPoly {
            v: [v0, v1, v2],
            two_sided,
            occ,
        });
    }
    Ok(SomMesh::from_polys(polys))
}

impl SomMesh {
    pub fn from_polys(polys: Vec<SomPoly>) -> SomMesh {
        if polys.is_empty() {
            return SomMesh::default();
        }
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_z = f32::INFINITY;
        let mut max_z = f32::NEG_INFINITY;
        for poly in &polys {
            for p in poly.v {
                min_x = min_x.min(p[0]);
                max_x = max_x.max(p[0]);
                min_z = min_z.min(p[2]);
                max_z = max_z.max(p[2]);
            }
        }
        let cols = (((max_x - min_x) / SOM_CELL_M).floor() as usize + 1).clamp(1, 512);
        let rows = (((max_z - min_z) / SOM_CELL_M).floor() as usize + 1).clamp(1, 512);
        let mut mesh = SomMesh {
            polys,
            min_x,
            min_z,
            cols,
            rows,
            cells: vec![Vec::new(); cols * rows],
        };
        mesh.populate_grid();
        mesh
    }

    fn populate_grid(&mut self) {
        for (idx, poly) in self.polys.iter().enumerate() {
            let x0 = self.cell_x(poly.v[0][0].min(poly.v[1][0]).min(poly.v[2][0]));
            let x1 = self.cell_x(poly.v[0][0].max(poly.v[1][0]).max(poly.v[2][0]));
            let z0 = self.cell_z(poly.v[0][2].min(poly.v[1][2]).min(poly.v[2][2]));
            let z1 = self.cell_z(poly.v[0][2].max(poly.v[1][2]).max(poly.v[2][2]));
            for gz in z0..=z1 {
                for gx in x0..=x1 {
                    self.cells[gz * self.cols + gx].push(idx as u32);
                }
            }
        }
    }

    fn cell_x(&self, x: f32) -> usize {
        (((x - self.min_x) / SOM_CELL_M).floor() as isize).clamp(0, self.cols as isize - 1) as usize
    }

    fn cell_z(&self, z: f32) -> usize {
        (((z - self.min_z) / SOM_CELL_M).floor() as isize).clamp(0, self.rows as isize - 1) as usize
    }

    pub fn len(&self) -> usize {
        self.polys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.polys.is_empty()
    }

    pub fn polys(&self) -> &[SomPoly] {
        &self.polys
    }

    /// Evaluates cumulative sound transmission (`0.0..=1.0`) along the segment
    /// `from -> to` in X-Ray metres (`CSoundRender_Core::get_occlusion_to`).
    pub fn ray_transmission(&self, from: [f32; 3], to: [f32; 3]) -> f32 {
        if self.polys.is_empty() {
            return 1.0;
        }
        let dir = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        if dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2] < 1e-6 {
            return 1.0;
        }
        let x0 = self.cell_x(from[0].min(to[0]));
        let x1 = self.cell_x(from[0].max(to[0]));
        let z0 = self.cell_z(from[2].min(to[2]));
        let z1 = self.cell_z(from[2].max(to[2]));
        let mut transmission = 1.0f32;
        for gz in z0..=z1 {
            for gx in x0..=x1 {
                for &idx in &self.cells[gz * self.cols + gx] {
                    let poly = &self.polys[idx as usize];
                    if let Some(t) = segment_hits_poly(from, dir, poly) {
                        let hx = from[0] + dir[0] * t;
                        let hz = from[2] + dir[2] * t;
                        if self.cell_x(hx) == gx && self.cell_z(hz) == gz {
                            transmission *= poly.occ;
                            if transmission <= 0.01 {
                                return transmission;
                            }
                        }
                    }
                }
            }
        }
        transmission
    }
}

fn segment_hits_poly(origin: [f32; 3], dir: [f32; 3], poly: &SomPoly) -> Option<f32> {
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let e1 = sub(poly.v[1], poly.v[0]);
    let e2 = sub(poly.v[2], poly.v[0]);
    let pvec = cross(dir, e2);
    let det = dot(e1, pvec);
    if !poly.two_sided && det <= 1e-7 {
        return None;
    }
    if det.abs() <= 1e-7 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = sub(origin, poly.v[0]);
    let u = dot(tvec, pvec) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = cross(tvec, e1);
    let v = dot(dir, qvec) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = dot(e2, qvec) * inv_det;
    (1e-4..1.0 - 1e-4).contains(&t).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(id: u32, payload: &[u8]) -> Vec<u8> {
        let mut out = id.to_le_bytes().to_vec();
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(payload);
        out
    }

    fn perspective_rh_at_origin() -> [f32; 16] {
        // 90 deg FOV, aspect 1.0, camera at origin looking down -Z (`clip.w = -z`).
        [
            1.0, 0.0, 0.0, 0.0, // col 0
            0.0, 1.0, 0.0, 0.0, // col 1
            0.0, 0.0, 0.0, -1.0, // col 2 (`clip.w = -z`)
            0.0, 0.0, 0.1, 0.0, // col 3 (reverse-Z infinite near=0.1)
        ]
    }

    #[test]
    fn hom_binary_parses_and_rasterizer_culls_hidden_aabbs() {
        // Two triangles forming a two-sided wall [-6..6, -6..2.5] at X-Ray z = +5
        // (mapped to Bevy z = -5, top at ndc_y = +0.5).
        let push_tri = |buf: &mut Vec<u8>, v0: [f32; 3], v1: [f32; 3], v2: [f32; 3], flags: u32| {
            for v in [v0, v1, v2] {
                for c in v {
                    buf.extend_from_slice(&c.to_le_bytes());
                }
            }
            buf.extend_from_slice(&flags.to_le_bytes());
        };
        let mut polys = Vec::new();
        push_tri(
            &mut polys,
            [-6.0, -6.0, 5.0],
            [-6.0, 2.5, 5.0],
            [6.0, 2.5, 5.0],
            1,
        );
        push_tri(
            &mut polys,
            [-6.0, -6.0, 5.0],
            [6.0, 2.5, 5.0],
            [6.0, -6.0, 5.0],
            1,
        );
        let bytes = [chunk(0, &0u32.to_le_bytes()), chunk(1, &polys)].concat();
        let hom = read_hom(&bytes).unwrap();
        assert_eq!(hom.len(), 2);
        assert!(hom.triangles()[0].two_sided);

        let world_tris = hom.transformed(|[x, y, z]| [x, y, -z], true);
        let vp = perspective_rh_at_origin();
        let mut rast = HomRasterizer::default();
        rast.prepare(&world_tris, &vp);
        assert!(rast.is_active());

        // Crate completely behind the wall at z = -12..-10 (y in -1..1) is occluded.
        assert!(!rast.is_aabb_visible(&vp, [-1.0, -1.0, -12.0], [1.0, 1.0, -10.0]));
        // Crate in front of the wall at z = -3..-2 stays visible.
        assert!(rast.is_aabb_visible(&vp, [-0.5, -0.5, -3.0], [0.5, 0.5, -2.0]));
        // Tall tower sticking above the wall (y up to +8 at z = -10, ndc_y = +0.8) stays visible.
        assert!(rast.is_aabb_visible(&vp, [-1.0, -1.0, -11.0], [1.0, 8.0, -10.0]));
        // AABB containing the camera (straddling z = 0) is never culled.
        assert!(rast.is_aabb_visible(&vp, [-1.0, -1.0, -2.0], [1.0, 1.0, 2.0]));
    }

    #[test]
    fn hom_one_sided_triangles_only_occlude_from_front() {
        let vp = perspective_rh_at_origin();
        // CCW seen from origin looking down -Z: front-facing.
        let front = HomTriangle {
            v: [[-6.0, -6.0, -5.0], [6.0, -6.0, -5.0], [0.0, 8.0, -5.0]],
            two_sided: false,
        };
        let back = HomTriangle {
            v: [front.v[0], front.v[2], front.v[1]],
            two_sided: false,
        };
        let mut rast = HomRasterizer::default();
        rast.prepare(&[front], &vp);
        assert!(!rast.is_aabb_visible(&vp, [-0.5, -1.0, -10.0], [0.5, 0.5, -9.0]));

        rast.prepare(&[back], &vp);
        assert!(rast.is_aabb_visible(&vp, [-0.5, -1.0, -10.0], [0.5, 0.5, -9.0]));
    }

    #[test]
    fn som_binary_parses_and_multiplies_wall_transmission() {
        let push_som =
            |buf: &mut Vec<u8>, v0: [f32; 3], v1: [f32; 3], v2: [f32; 3], two: u32, occ: f32| {
                for v in [v0, v1, v2] {
                    for c in v {
                        buf.extend_from_slice(&c.to_le_bytes());
                    }
                }
                buf.extend_from_slice(&two.to_le_bytes());
                buf.extend_from_slice(&occ.to_le_bytes());
            };
        let mut polys = Vec::new();
        push_som(
            &mut polys,
            [-5.0, -5.0, 4.0],
            [-5.0, 5.0, 4.0],
            [5.0, 5.0, 4.0],
            1,
            0.6,
        );
        push_som(
            &mut polys,
            [-5.0, -5.0, 8.0],
            [-5.0, 5.0, 8.0],
            [5.0, 5.0, 8.0],
            1,
            0.5,
        );
        let bytes = [chunk(0, &0u32.to_le_bytes()), chunk(1, &polys)].concat();
        let som = read_som(&bytes).unwrap();
        assert_eq!(som.len(), 2);

        // Clear line of sight (z = 0 -> 2): 1.0.
        assert!((som.ray_transmission([0.0, 1.0, 0.0], [0.0, 1.0, 2.0]) - 1.0).abs() < 1e-6);
        // Through first wall (z = 0 -> 6, x = -2, y = 1): 0.6.
        assert!((som.ray_transmission([-2.0, 1.0, 0.0], [-2.0, 1.0, 6.0]) - 0.6).abs() < 1e-5);
        // Through both walls (z = 0 -> 12, x = -2, y = 1): 0.6 * 0.5 = 0.3.
        assert!((som.ray_transmission([-2.0, 1.0, 0.0], [-2.0, 1.0, 12.0]) - 0.3).abs() < 1e-5);
    }
}
