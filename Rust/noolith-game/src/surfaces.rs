//! What the level is made of underfoot: the X-Ray game materials
//! (gamemtl.xr) of its collision, and the surface under any point. The port of
//! `UNoolithSurfaceSubsystem` and `NoolithRemovePassableTriangles`
//! (NoolithSurfaces.cpp), on the `unreal-last` branch.
//!
//! The converter writes each collision cell (levels/<name>/
//! collision_<x>_<y>.nmesh) with one section per game material
//! ("gamemtl:<id>"). The cells are read on first use and kept in a 2 m grid,
//! so finding the surface under a foot or a blade of grass is a few triangle
//! tests and needs no physics. For placing grass and, later, footsteps. All in
//! the converter's space (cm, Z up).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use noolith_data::game_materials::{GameMaterial, GameMaterialLibrary};
use noolith_data::mesh::{Mesh, read_nmesh};
use noolith_data::particles_gpu::ParticleCollisionRegion;

/// The converter's level cells, 100 m (cm).
pub const CELL_SIZE: f32 = 10000.0;
/// The lookup grid inside a cell, 2 m (cm).
const BUCKET: f32 = 200.0;
/// How far into a neighbouring cell a triangle may reach: triangles belong
/// to the cell holding their centre (cm).
const NEIGHBOUR_REACH: f32 = 3000.0;

/// Which surfaces `find_surface` looks through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    None,
    /// Bushes, water...: what you walk through (grass placement).
    Passable,
    /// Invisible walls only, as the actor's material pick (footsteps: water
    /// and bushes count).
    ActorObstacle,
}

/// What's under a point: the level's collision triangle and its game
/// material.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceHit {
    /// cm.
    pub ground_z: f32,
    /// Its index in gamemtl.xr.
    pub material: Option<usize>,
    /// "materials\earth".
    pub material_name: String,
    /// Bushes and other things you walk through.
    pub passable: bool,
    pub liquid: bool,
}

/// The game material a collision section's shader names ("gamemtl:<id>",
/// level.cform keeping the material's id), as an index in the library.
pub fn material_of_shader(shader: &str, library: &GameMaterialLibrary) -> Option<usize> {
    let id = shader.strip_prefix("gamemtl:")?;
    library.index_of_id(atoi(id))
}

/// `FCString::Atoi`: the leading number of a text, 0 if there is none.
fn atoi(text: &str) -> u32 {
    let text = text.trim_start();
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let value = digits
        .bytes()
        .take_while(u8::is_ascii_digit)
        .fold(0i64, |value, digit| {
            (value * 10 + i64::from(digit - b'0')).min(i64::from(u32::MAX))
        });
    let value = if negative { -value } else { value };
    value as i32 as u32
}

/// Removes the triangles of walk-through game materials (bushes, grass:
/// "passable" in gamemtl.xr) from a collision cell, as X-Ray lets the player
/// and NPCs walk through them. Returns the number of triangles removed.
pub fn remove_passable_triangles(collision: &mut Mesh, library: &GameMaterialLibrary) -> usize {
    let materials = library.materials();
    let mut kept = Vec::with_capacity(collision.indices.len());
    let mut sections = Vec::new();
    let mut removed = 0;
    for section in &collision.sections {
        let passable = collision
            .materials
            .get(section.material_index as usize)
            .and_then(|material| material_of_shader(&material.shader, library))
            .and_then(|index| materials.get(index))
            .is_some_and(|material| material.flags & GameMaterial::PASSABLE != 0);
        let first = section.first_index as usize;
        let end = (first + section.index_count as usize).min(collision.indices.len());
        let indices = collision.indices.get(first..end).unwrap_or_default();
        if passable {
            removed += indices.len() / 3;
            continue;
        }
        let mut out = *section;
        out.first_index = kept.len() as u32;
        kept.extend_from_slice(indices);
        out.index_count = kept.len() as u32 - out.first_index;
        sections.push(out);
    }
    collision.indices = kept;
    collision.sections = sections;
    removed
}

/// The game materials of a converted game's folder (its gamemtl.xr), with
/// what went wrong noted in `problems`. `None` without one.
pub fn read_library(game_dir: &Path, problems: &mut Vec<String>) -> Option<GameMaterialLibrary> {
    let file = game_dir.join("gamemtl.xr");
    match std::fs::read(&file) {
        Ok(bytes) => {
            let mut library = GameMaterialLibrary::default();
            match library.load(&bytes) {
                Ok(()) => Some(library),
                Err(error) => {
                    problems.push(format!("gamemtl.xr: {error}"));
                    None
                }
            }
        }
        Err(_) => {
            problems.push(format!(
                "{} not found; no surface materials (footsteps use one sound)",
                file.display()
            ));
            None
        }
    }
}

/// One collision cell, in a flat CSR grid of 2 m buckets of the triangles over them.
#[derive(Default)]
struct Cell {
    positions: Vec<[f32; 3]>,
    indices: Vec<u32>,
    /// Each triangle's game material.
    materials: Vec<Option<usize>>,
    min: [f32; 2],
    size_x: i32,
    size_y: i32,
    /// Prefix-sum offsets (`len == size_x * size_y + 1`, empty when cell has no geometry).
    grid_offsets: Vec<u32>,
    /// Contiguous triangle indices across all buckets (`2` allocations per 100 m cell instead of `~2,500`).
    grid_tris: Vec<u32>,
}

impl Cell {
    fn triangle(&self, t: u32) -> [[f32; 3]; 3] {
        let t = t as usize * 3;
        [0, 1, 2].map(|k| self.positions[self.indices[t + k] as usize])
    }

    fn is_empty_grid(&self) -> bool {
        self.grid_offsets.len() < 2
    }

    fn bucket_at(&self, bucket_idx: usize) -> &[u32] {
        let Some(&start) = self.grid_offsets.get(bucket_idx) else {
            return &[];
        };
        let Some(&end) = self.grid_offsets.get(bucket_idx + 1) else {
            return &[];
        };
        self.grid_tris
            .get(start as usize..end as usize)
            .unwrap_or(&[])
    }

    /// The bucket of a point, if it is in the cell's grid.
    fn bucket(&self, x: f32, y: f32) -> Option<&[u32]> {
        let gx = ((x - self.min[0]) / BUCKET).floor() as i32;
        let gy = ((y - self.min[1]) / BUCKET).floor() as i32;
        if gx < 0 || gy < 0 || gx >= self.size_x || gy >= self.size_y || self.is_empty_grid() {
            return None;
        }
        Some(self.bucket_at((gy * self.size_x + gx) as usize))
    }
}

/// The surfaces of a level.
pub struct Surfaces {
    level_dir: PathBuf,
    library: Option<GameMaterialLibrary>,
    /// "default" in gamemtl.xr, for triangles that name none.
    default_material: Option<usize>,
    cells: HashMap<(i32, i32), Cell>,
    /// Whether any cell read named its materials.
    pub has_materials: bool,
    /// What couldn't be read, for the log.
    pub problems: Vec<String>,
}

impl Surfaces {
    /// The surfaces of a level's folder, with the game materials of the
    /// converted game's folder. Without a gamemtl.xr there are no materials
    /// (and footsteps use one sound).
    pub fn new(game_dir: &Path, level_dir: &Path) -> Surfaces {
        let mut problems = Vec::new();
        let library = read_library(game_dir, &mut problems);
        Surfaces::with_library(level_dir, library, problems)
    }

    /// The surfaces of a level's folder with game materials already read.
    pub fn with_library(
        level_dir: &Path,
        library: Option<GameMaterialLibrary>,
        problems: Vec<String>,
    ) -> Surfaces {
        Surfaces {
            level_dir: level_dir.to_owned(),
            default_material: library
                .as_ref()
                .and_then(|library| library.index_of("default")),
            library,
            cells: HashMap::new(),
            has_materials: false,
            problems,
        }
    }

    pub fn library(&self) -> Option<&GameMaterialLibrary> {
        self.library.as_ref()
    }

    /// A game material by its index.
    pub fn material(&self, index: usize) -> Option<&GameMaterial> {
        self.library.as_ref()?.materials().get(index)
    }

    /// A collision cell, read the first time it is asked for.
    fn cell(&mut self, x: i32, y: i32) -> &Cell {
        if !self.cells.contains_key(&(x, y)) {
            let cell = self.read_cell(x, y);
            self.cells.insert((x, y), cell);
        }
        &self.cells[&(x, y)]
    }

    fn read_cell(&mut self, x: i32, y: i32) -> Cell {
        let file = self.level_dir.join(format!("collision_{x}_{y}.nmesh"));
        let Ok(bytes) = std::fs::read(&file) else {
            return Cell::default(); // nothing in this cell
        };
        let mesh = match read_nmesh(&bytes) {
            Ok(mesh) => mesh,
            Err(error) => {
                self.problems.push(format!("{}: {error}", file.display()));
                return Cell::default();
            }
        };
        let mut cell = Cell {
            positions: mesh.vertices.iter().map(|vertex| vertex.position).collect(),
            materials: vec![self.default_material; mesh.indices.len() / 3],
            indices: mesh.indices,
            ..Cell::default()
        };
        for section in &mesh.sections {
            let mut material = self.default_material;
            if let Some(shader) = mesh
                .materials
                .get(section.material_index as usize)
                .map(|material| material.shader.as_str())
                && shader.starts_with("gamemtl:")
            {
                material = self
                    .library
                    .as_ref()
                    .and_then(|library| material_of_shader(shader, library))
                    .or(self.default_material);
                self.has_materials = true;
            }
            let first = section.first_index as usize / 3;
            let count = section.index_count as usize / 3;
            let end = (first + count).min(cell.materials.len());
            for triangle in cell.materials.get_mut(first..end).unwrap_or_default() {
                *triangle = material;
            }
        }

        // Bucket the triangles by their 2D bounds into a flat CSR array (2 allocations per cell).
        if cell.positions.is_empty() {
            return cell;
        }
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        for p in &cell.positions {
            for k in 0..2 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        cell.min = min;
        cell.size_x = (((max[0] - min[0]) / BUCKET).ceil() as i32 + 1).max(1);
        cell.size_y = (((max[1] - min[1]) / BUCKET).ceil() as i32 + 1).max(1);
        let bucket_count = (cell.size_x * cell.size_y) as usize;
        let mut counts = vec![0u32; bucket_count + 1];
        let triangles = (cell.indices.len() / 3) as u32;
        let tri_bounds = |cell_ref: &Cell, t: u32| -> (i32, i32, i32, i32) {
            let [a, b, c] = cell_ref.triangle(t);
            let x0 = (((a[0].min(b[0]).min(c[0]) - min[0]) / BUCKET).floor() as i32).max(0);
            let x1 = (((a[0].max(b[0]).max(c[0]) - min[0]) / BUCKET).floor() as i32)
                .min(cell_ref.size_x - 1);
            let y0 = (((a[1].min(b[1]).min(c[1]) - min[1]) / BUCKET).floor() as i32).max(0);
            let y1 = (((a[1].max(b[1]).max(c[1]) - min[1]) / BUCKET).floor() as i32)
                .min(cell_ref.size_y - 1);
            (x0, x1, y0, y1)
        };
        for t in 0..triangles {
            let (x0, x1, y0, y1) = tri_bounds(&cell, t);
            for gy in y0..=y1 {
                let row = (gy * cell.size_x) as usize;
                for gx in x0..=x1 {
                    counts[row + gx as usize + 1] += 1;
                }
            }
        }
        for i in 1..counts.len() {
            counts[i] += counts[i - 1];
        }
        let total_entries = counts[bucket_count] as usize;
        let mut write_heads = counts.clone();
        let mut grid_tris = vec![0u32; total_entries];
        for t in 0..triangles {
            let (x0, x1, y0, y1) = tri_bounds(&cell, t);
            for gy in y0..=y1 {
                let row = (gy * cell.size_x) as usize;
                for gx in x0..=x1 {
                    let b_idx = row + gx as usize;
                    let dst = write_heads[b_idx] as usize;
                    grid_tris[dst] = t;
                    write_heads[b_idx] += 1;
                }
            }
        }
        cell.grid_offsets = counts;
        cell.grid_tris = grid_tris;
        cell
    }

    /// Pre-loads all 100 m collision cells overlapping `radius_cm` around `point` (converter cm).
    pub fn warm_around(&mut self, point: [f32; 3], radius_cm: f32) {
        let reach = radius_cm.max(0.0) + NEIGHBOUR_REACH;
        let cx0 = ((point[0] - reach) / CELL_SIZE).floor() as i32;
        let cx1 = ((point[0] + reach) / CELL_SIZE).floor() as i32;
        let cy0 = ((point[1] - reach) / CELL_SIZE).floor() as i32;
        let cy1 = ((point[1] + reach) / CELL_SIZE).floor() as i32;
        for cy in cy0..=cy1 {
            for cx in cx0..=cx1 {
                let _ = self.cell(cx, cy);
            }
        }
    }

    /// Returns whether collision cell `(x, y)` is already resident in memory.
    #[must_use]
    pub fn is_cell_loaded(&self, x: i32, y: i32) -> bool {
        self.cells.contains_key(&(x, y))
    }

    /// What a triangle's game material is: its flags and name.
    fn hit(&self, ground_z: f32, material: Option<usize>) -> SurfaceHit {
        let found = material.and_then(|index| self.material(index));
        let flags = found.map_or(0, |material| material.flags);
        SurfaceHit {
            ground_z,
            material,
            material_name: found
                .map(|material| material.name.clone())
                .unwrap_or_default(),
            passable: flags & GameMaterial::PASSABLE != 0,
            liquid: flags & GameMaterial::LIQUID != 0,
        }
    }

    /// Zero-allocation cell height + material index query (`(ground_z, material_idx)`).
    fn query_cell_raw(
        &mut self,
        key: (i32, i32),
        point: [f32; 3],
        top: f32,
        bottom: f32,
        skip: Skip,
    ) -> Option<(f32, Option<usize>)> {
        if !self.cells.contains_key(&key) {
            let loaded = self.read_cell(key.0, key.1);
            self.cells.insert(key, loaded);
        }
        let default_material = self.default_material;
        let materials_lib = self.library.as_ref().map(GameMaterialLibrary::materials);
        let cell = self.cells.get(&key)?;
        let (px, py) = (point[0], point[1]);
        let mut best: Option<(f32, Option<usize>)> = None;
        for &t in cell.bucket(px, py)? {
            let [a, b, c] = cell.triangle(t);
            let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
            if d.abs() < 1.0 {
                continue; // vertical (a wall) or degenerate
            }
            let u = ((b[1] - c[1]) * (px - c[0]) + (c[0] - b[0]) * (py - c[1])) / d;
            let v = ((c[1] - a[1]) * (px - c[0]) + (a[0] - c[0]) * (py - c[1])) / d;
            let w = 1.0 - u - v;
            if u < -1e-4 || v < -1e-4 || w < -1e-4 {
                continue;
            }
            let z = u * a[2] + v * b[2] + w * c[2];
            if z > top || z < bottom || best.is_some_and(|(best_z, _)| z <= best_z) {
                continue;
            }
            let material = cell
                .materials
                .get(t as usize)
                .copied()
                .unwrap_or(default_material);
            let flags = material
                .and_then(|index| materials_lib?.get(index))
                .map_or(0, |m| m.flags);
            let skipped = match skip {
                Skip::None => false,
                Skip::Passable => flags & GameMaterial::PASSABLE != 0,
                Skip::ActorObstacle => flags & GameMaterial::ACTOR_OBSTACLE != 0,
            };
            if !skipped {
                best = Some((z, material));
            }
        }
        best
    }

    /// Zero-allocation highest surface query returning `(ground_z_cm, is_liquid)` (`0` `String` clones!).
    pub fn find_ground_height(
        &mut self,
        point: [f32; 3],
        up: f32,
        down: f32,
        skip: Skip,
    ) -> Option<(f32, bool)> {
        let cx = (point[0] / CELL_SIZE).floor() as i32;
        let cy = (point[1] / CELL_SIZE).floor() as i32;
        let (top, bottom) = (point[2] + up, point[2] - down);
        let mut best: Option<(f32, Option<usize>)> = None;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let edge = |d: i32, p: f32, c: i32| match d {
                    -1 => p - c as f32 * CELL_SIZE,
                    1 => (c + 1) as f32 * CELL_SIZE - p,
                    _ => 0.0,
                };
                if edge(dx, point[0], cx) > NEIGHBOUR_REACH
                    || edge(dy, point[1], cy) > NEIGHBOUR_REACH
                {
                    continue;
                }
                if let Some(cand) =
                    self.query_cell_raw((cx + dx, cy + dy), point, top, bottom, skip)
                    && best.is_none_or(|(bz, _)| cand.0 > bz)
                {
                    best = Some(cand);
                }
            }
        }
        let (z, material) = best?;
        let liquid = material
            .and_then(|index| self.material(index))
            .is_some_and(|m| m.flags & GameMaterial::LIQUID != 0);
        Some((z, liquid))
    }

    /// The highest level surface at (x, y) between z + `up` and z - `down`
    /// (cm), looking through what `skip` says. `FindSurface`.
    pub fn find_surface(
        &mut self,
        point: [f32; 3],
        up: f32,
        down: f32,
        skip: Skip,
    ) -> Option<SurfaceHit> {
        let cx = (point[0] / CELL_SIZE).floor() as i32;
        let cy = (point[1] / CELL_SIZE).floor() as i32;
        let (top, bottom) = (point[2] + up, point[2] - down);
        let mut best: Option<(f32, Option<usize>)> = None;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let edge = |d: i32, p: f32, c: i32| match d {
                    -1 => p - c as f32 * CELL_SIZE,
                    1 => (c + 1) as f32 * CELL_SIZE - p,
                    _ => 0.0,
                };
                if edge(dx, point[0], cx) > NEIGHBOUR_REACH
                    || edge(dy, point[1], cy) > NEIGHBOUR_REACH
                {
                    continue; // more than 30 m from that neighbour
                }
                if let Some(cand) =
                    self.query_cell_raw((cx + dx, cy + dy), point, top, bottom, skip)
                    && best.is_none_or(|(bz, _)| cand.0 > bz)
                {
                    best = Some(cand);
                }
            }
        }
        best.map(|(z, material)| self.hit(z, material))
    }

    /// Zero-allocation nearest surface material index query (`0` `String` clones!).
    pub fn find_material_index_at(&mut self, point: [f32; 3], tolerance: f32) -> Option<usize> {
        self.find_material_raw(point, tolerance)
            .and_then(|(_, m)| m)
    }

    fn find_material_raw(
        &mut self,
        point: [f32; 3],
        tolerance: f32,
    ) -> Option<(f32, Option<usize>)> {
        let cx = (point[0] / CELL_SIZE).floor() as i32;
        let cy = (point[1] / CELL_SIZE).floor() as i32;
        let p = point;
        let mut best_distance = tolerance;
        let mut best: Option<(f32, Option<usize>)> = None;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let key = (cx + dx, cy + dy);
                if !self.cells.contains_key(&key) {
                    let loaded = self.read_cell(key.0, key.1);
                    self.cells.insert(key, loaded);
                }
                let default_material = self.default_material;
                let Some(cell) = self.cells.get(&key) else {
                    continue;
                };
                let Some(bucket) = cell.bucket(p[0], p[1]) else {
                    continue;
                };
                for &t in bucket {
                    let [a, b, c] = cell.triangle(t);
                    let mut n = cross(sub(b, a), sub(c, a));
                    let area = length(n);
                    if area < 1e-3 {
                        continue;
                    }
                    n = n.map(|k| k / area);
                    let along = dot(sub(p, a), n);
                    let distance = along.abs();
                    if distance > best_distance {
                        continue;
                    }
                    let q = [0, 1, 2].map(|k| p[k] - n[k] * along);
                    let slack = -area * 0.01;
                    let inside = [(a, b), (b, c), (c, a)]
                        .iter()
                        .all(|&(from, to)| dot(cross(sub(to, from), sub(q, from)), n) >= slack);
                    if !inside {
                        continue;
                    }
                    let material = cell
                        .materials
                        .get(t as usize)
                        .copied()
                        .unwrap_or(default_material);
                    best_distance = distance;
                    best = Some((q[2], material));
                }
            }
        }
        best
    }

    /// The surface nearest a point, within `tolerance` (cm) of its plane, in
    /// any direction (a wall, a ceiling). `FindMaterialAt`.
    pub fn find_material_at(&mut self, point: [f32; 3], tolerance: f32) -> Option<SurfaceHit> {
        self.find_material_raw(point, tolerance)
            .map(|(z, material)| self.hit(z, material))
    }

    /// Gathers static collision triangles overlapping a box in converter space
    /// (`min_x..=max_x`, `min_y..=max_y`, `bottom..=top`, in cm), returning
    /// three `[x, y, z, w]` entries per triangle in X-Ray metres (`w = 1.0` on
    /// the first vertex when the surface is liquid). Port of
    /// `UNoolithSurfaceSubsystem::GatherTriangles` (`NoolithSurfaces.cpp`).
    pub fn gather_triangles(
        &mut self,
        min: [f32; 2],
        max: [f32; 2],
        bottom: f32,
        top: f32,
        skip_passable: bool,
    ) -> Vec<[f32; 4]> {
        let cx0 = ((min[0] - NEIGHBOUR_REACH) / CELL_SIZE).floor() as i32;
        let cx1 = ((max[0] + NEIGHBOUR_REACH) / CELL_SIZE).floor() as i32;
        let cy0 = ((min[1] - NEIGHBOUR_REACH) / CELL_SIZE).floor() as i32;
        let cy1 = ((max[1] + NEIGHBOUR_REACH) / CELL_SIZE).floor() as i32;
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for cy in cy0..=cy1 {
            for cx in cx0..=cx1 {
                let key = (cx, cy);
                if !self.cells.contains_key(&key) {
                    let loaded = self.read_cell(cx, cy);
                    self.cells.insert(key, loaded);
                }
                let default_material = self.default_material;
                let materials_lib = self.library.as_ref().map(GameMaterialLibrary::materials);
                let Some(cell) = self.cells.get(&key) else {
                    continue;
                };
                if cell.is_empty_grid() {
                    continue;
                }
                let gx0 = (((min[0] - cell.min[0]) / BUCKET).floor() as i32).max(0);
                let gx1 = (((max[0] - cell.min[0]) / BUCKET).floor() as i32).min(cell.size_x - 1);
                let gy0 = (((min[1] - cell.min[1]) / BUCKET).floor() as i32).max(0);
                let gy1 = (((max[1] - cell.min[1]) / BUCKET).floor() as i32).min(cell.size_y - 1);
                seen.clear();
                for gy in gy0..=gy1 {
                    for gx in gx0..=gx1 {
                        for &t in cell.bucket_at((gy * cell.size_x + gx) as usize) {
                            if !seen.insert(t) {
                                continue;
                            }
                            let [a, b, c] = cell.triangle(t);
                            if a[2].max(b[2]).max(c[2]) < bottom
                                || a[2].min(b[2]).min(c[2]) > top
                                || a[0].max(b[0]).max(c[0]) < min[0]
                                || a[0].min(b[0]).min(c[0]) > max[0]
                                || a[1].max(b[1]).max(c[1]) < min[1]
                                || a[1].min(b[1]).min(c[1]) > max[1]
                            {
                                continue;
                            }
                            let material = cell
                                .materials
                                .get(t as usize)
                                .copied()
                                .unwrap_or(default_material);
                            let flags = material
                                .and_then(|index| materials_lib?.get(index))
                                .map_or(0, |m| m.flags);
                            if skip_passable && flags & GameMaterial::PASSABLE != 0 {
                                continue;
                            }
                            let liquid = if flags & GameMaterial::LIQUID != 0 {
                                1.0
                            } else {
                                0.0
                            };
                            out.push([a[1] * 0.01, a[2] * 0.01, a[0] * 0.01, liquid]);
                            out.push([b[1] * 0.01, b[2] * 0.01, b[0] * 0.01, 0.0]);
                            out.push([c[1] * 0.01, c[2] * 0.01, c[0] * 0.01, 0.0]);
                        }
                    }
                }
            }
        }
        out
    }

    /// Gathers a 40 m x 60 m x 40 m collision region (2 m cells) in X-Ray
    /// metres around `xray_centre`, including passable triangles (bushes), as
    /// `UNoolithParticleSubsystem::GatherRegion` (`NoolithParticles.cpp`) does.
    pub fn gather_particle_region(
        &mut self,
        xray_centre: [f32; 3],
        half_xz_m: f32,
        half_y_m: f32,
    ) -> ParticleCollisionRegion {
        let cx = xray_centre[2] * 100.0;
        let cy = xray_centre[0] * 100.0;
        let cz = xray_centre[1] * 100.0;
        let half_xz_cm = half_xz_m * 100.0;
        let half_y_cm = half_y_m * 100.0;
        let tris = self.gather_triangles(
            [cx - half_xz_cm, cy - half_xz_cm],
            [cx + half_xz_cm, cy + half_xz_cm],
            cz - half_y_cm,
            cz + half_y_cm,
            false,
        );
        let cell_size = 2.0;
        let dim = ((half_xz_m * 2.0) / cell_size).ceil().max(1.0) as u32;
        let mut triangles = Vec::with_capacity(tris.len() / 3);
        for &[a, b, c] in tris.as_chunks::<3>().0 {
            triangles.push([a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]]);
        }
        ParticleCollisionRegion {
            min_x: xray_centre[0] - half_xz_m,
            min_z: xray_centre[2] - half_xz_m,
            cell_size,
            dim_x: dim,
            dim_z: dim,
            triangles,
        }
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::mesh::{MeshMaterial, NmeshSection, NmeshVertex, write_nmesh};

    /// A cell of two squares, 10 m across, one at 1 m high and one, passable,
    /// at 3 m over it.
    fn cell() -> Mesh {
        let vertex = |x: f32, y: f32, z: f32| NmeshVertex {
            position: [x, y, z],
            ..NmeshVertex::default()
        };
        let mut mesh = Mesh::default();
        for z in [100.0, 300.0] {
            let first = mesh.vertices.len() as u32;
            for (x, y) in [(0.0, 0.0), (1000.0, 0.0), (1000.0, 1000.0), (0.0, 1000.0)] {
                mesh.vertices.push(vertex(x, y, z));
            }
            mesh.indices
                .extend([first, first + 1, first + 3, first + 1, first + 2, first + 3]);
        }
        mesh.sections = vec![
            NmeshSection {
                first_index: 0,
                index_count: 6,
                material_index: 0,
            },
            NmeshSection {
                first_index: 6,
                index_count: 6,
                material_index: 1,
            },
        ];
        mesh.materials = ["gamemtl:5", "gamemtl:9"]
            .map(|shader| MeshMaterial {
                shader: shader.to_owned(),
                ..MeshMaterial::default()
            })
            .to_vec();
        mesh
    }

    fn chunk(id: u32, data: &[u8]) -> Vec<u8> {
        let mut out = id.to_le_bytes().to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    /// gamemtl.xr of earth (id 5) and a passable bush (id 9).
    fn library() -> GameMaterialLibrary {
        let material = |index: u32, id: u32, name: &str, flags: u32| {
            let main = [&id.to_le_bytes()[..], name.as_bytes(), &[0]].concat();
            chunk(
                index,
                &[chunk(0x1000, &main), chunk(0x1001, &flags.to_le_bytes())].concat(),
            )
        };
        let materials = [
            material(0, 5, "materials\\earth", 0),
            material(1, 9, "materials\\bush", GameMaterial::PASSABLE),
        ]
        .concat();
        let mut library = GameMaterialLibrary::default();
        library.load(&chunk(0x1002, &materials)).unwrap();
        library
    }

    #[test]
    fn walk_through_triangles_are_removed() {
        let mut mesh = cell();
        assert_eq!(remove_passable_triangles(&mut mesh, &library()), 2);
        assert_eq!(mesh.indices.len(), 6);
        assert_eq!(mesh.sections.len(), 1);
        assert_eq!(atoi("12x"), 12);
        assert_eq!(atoi("x"), 0);
    }

    #[test]
    fn the_surface_under_a_point() {
        let folder = std::env::temp_dir().join(format!("noolith-surfaces-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("collision_0_0.nmesh"), write_nmesh(&cell())).unwrap();
        let mut surfaces = Surfaces::with_library(&folder, Some(library()), Vec::new());

        let top = surfaces
            .find_surface([500.0, 500.0, 1000.0], 0.0, 2000.0, Skip::None)
            .unwrap();
        assert!((top.ground_z - 300.0).abs() < 1e-3);
        assert!(top.passable);
        assert_eq!(top.material_name, "materials\\bush");
        let ground = surfaces
            .find_surface([500.0, 500.0, 1000.0], 0.0, 2000.0, Skip::Passable)
            .unwrap();
        assert!((ground.ground_z - 100.0).abs() < 1e-3);
        assert_eq!(ground.material, Some(0));
        assert!(surfaces.has_materials);
        // Not between the top and the bottom, or not over the cell.
        assert!(
            surfaces
                .find_surface([500.0, 500.0, 50.0], 10.0, 10.0, Skip::None)
                .is_none()
        );
        assert!(
            surfaces
                .find_surface([-500.0, 500.0, 1000.0], 0.0, 2000.0, Skip::None)
                .is_none()
        );

        let near = surfaces
            .find_material_at([200.0, 300.0, 120.0], 50.0)
            .unwrap();
        assert!((near.ground_z - 100.0).abs() < 1e-3);
        assert!(
            surfaces
                .find_material_at([200.0, 300.0, 200.0], 50.0)
                .is_none()
        );
        // Particle collision regions keep passable bush triangles as well as solid ground.
        let solid_only = surfaces.gather_triangles([0.0, 0.0], [1000.0, 1000.0], 0.0, 500.0, true);
        assert_eq!(solid_only.len(), 6);
        let region = surfaces.gather_particle_region([5.0, 5.0, 5.0], 20.0, 30.0);
        assert_eq!(region.triangles.len(), 4);
        let hit = noolith_data::particles_gpu::region_ray_pick(
            &region,
            noolith_data::particles::PVec::new(5.0, 5.0, 5.0),
            noolith_data::particles::PVec::new(0.0, -1.0, 0.0),
            10.0,
        );
        assert!(hit.is_some_and(|(dist, _)| (dist - 2.0).abs() < 1e-3));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
