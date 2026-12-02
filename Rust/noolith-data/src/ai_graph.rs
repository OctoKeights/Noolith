//! X-Ray's AI graphs, the port of `Converter/NoolithData/src/AiGraph.cpp`
//! (OpenXRay xrAICore/Navigation):
//!
//! - The level graph (`level.ai`): the walkable nodes of a level, a grid of
//!   cells with up to four links each, a cover value and the ground plane.
//! - The game graph (`game.graph`, or chunk 4 of Call of Pripyat's
//!   `all.spawn`): the Zone's A-Life vertices with their level, position and
//!   edges.
//! - The cross table between them (`level.gct`, or inside the game graph): each
//!   level node's nearest game vertex.
//!
//! They are read from the files as they are, with positions in X-Ray's space
//! (metres: x right, y up, z forward).

use crate::chunks::{ByteReader, ReadError};
use crate::cpp::{f32_to_i32, f32_to_u32, pop_heap, push_heap};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

pub const INVALID_VERTEX: u32 = 0xFFFF_FFFF;
pub const INVALID_GAME_VERTEX: u16 = 0xFFFF;

const LINK_MASK_23: u32 = (1 << 23) - 1;
const LINK_MASK_25: u32 = (1 << 25) - 1;
const LINK_MASK_26: u32 = (1 << 26) - 1;

/// Why a level graph, cross table or game graph could not be read. The
/// messages are the C++'s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GraphError {
    /// The data ends early.
    Read(ReadError),
    LevelGraphTooShort,
    UnsupportedLevelGraphVersion,
    BadCellSize,
    /// More level graph vertices than the file has room for.
    VertexCountTooLarge,
    BadBoundingBox,
    NotCrossTable,
    CrossTableTooShort,
    UnsupportedCrossTableVersion,
    /// Fewer cross table cells than its count.
    CrossTableShorterThanCount,
    UnsupportedGameGraphVersion,
}

impl std::fmt::Display for GraphError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            GraphError::Read(error) => return error.fmt(f),
            GraphError::LevelGraphTooShort => "too short for a level graph",
            GraphError::UnsupportedLevelGraphVersion => "unsupported level graph version",
            GraphError::BadCellSize => "bad cell size",
            GraphError::VertexCountTooLarge => "vertex count larger than the file",
            GraphError::BadBoundingBox => "bad bounding box",
            GraphError::NotCrossTable => "not a cross table",
            GraphError::CrossTableTooShort => "too short for a cross table",
            GraphError::UnsupportedCrossTableVersion => "unsupported cross table version",
            GraphError::CrossTableShorterThanCount => "cross table shorter than its count",
            GraphError::UnsupportedGameGraphVersion => "unsupported game graph version",
        })
    }
}

impl std::error::Error for GraphError {}

impl From<ReadError> for GraphError {
    fn from(error: ReadError) -> GraphError {
        GraphError::Read(error)
    }
}

/// For the callers that still report errors as text.
impl From<GraphError> for String {
    fn from(error: GraphError) -> String {
        error.to_string()
    }
}

fn read_u32(p: &[u8]) -> u32 {
    u32::from_le_bytes([p[0], p[1], p[2], p[3]])
}

fn read_u16(p: &[u8]) -> u16 {
    u16::from_le_bytes([p[0], p[1]])
}

fn read_f32(p: &[u8]) -> f32 {
    f32::from_bits(read_u32(p))
}

/// Returns lower case as C's `tolower` makes it (the letters A to Z only).
fn lower(text: &str) -> String {
    text.to_ascii_lowercase()
}

// ---- Compressed normals (xrCore/_compressed_normal.cpp) ----

/// `pvDecompress`: X-Ray's 16-bit compressed unit vector.
pub fn decompress_normal(m: u16) -> [f32; 3] {
    let mut xbits = i32::from((m & 0x1f80) >> 7);
    let mut ybits = i32::from(m & 0x007f);
    if xbits + ybits >= 127 {
        xbits = 127 - xbits;
        ybits = 127 - ybits;
    }
    let (x, y, z) = (xbits as f32, ybits as f32, (126 - xbits - ybits) as f32);
    let len = (x * x + y * y + z * z).sqrt();
    let adj = if len > 0.0 { 1.0 / len } else { 0.0 };
    [
        adj * x * if m & 0x8000 != 0 { -1.0 } else { 1.0 },
        adj * y * if m & 0x4000 != 0 { -1.0 } else { 1.0 },
        adj * z * if m & 0x2000 != 0 { -1.0 } else { 1.0 },
    ]
}

// ---- LevelGraph ----

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LevelVertex {
    /// The neighbouring vertices ([`INVALID_VERTEX`] for none).
    pub links: [u32; 4],
    /// Four 4-bit covers. Shadow of Chernobyl has only these.
    pub high_cover: u16,
    pub low_cover: u16,
    /// The ground's normal, compressed (`pvCompress`).
    pub plane: u16,
    /// The packed cell: x * row_length + z.
    pub xz: u32,
    /// 0..65535 over `factor_y`.
    pub y: u16,
}

/// `CLevelGraph`: level.ai.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelGraph {
    version: u32,
    cell_size: f32,
    factor_y: f32,
    box_min: [f32; 3],
    box_max: [f32; 3],
    row_length: u32,
    column_length: u32,
    /// Sorted by xz, as the compiler writes them.
    vertices: Vec<LevelVertex>,
    /// L1-resident per-column start offsets (`len == column_length + 1`) bounding `first_of_cell`.
    row_offsets: Vec<u32>,
}

impl Default for LevelGraph {
    fn default() -> LevelGraph {
        LevelGraph {
            version: 0,
            cell_size: 0.7,
            factor_y: 1.0,
            box_min: [0.0; 3],
            box_max: [0.0; 3],
            row_length: 1,
            column_length: 1,
            vertices: Vec::new(),
            row_offsets: Vec::new(),
        }
    }
}

/// The search's per-vertex costs and links back, kept between searches (one set
/// a thread) and marked with the search they belong to instead of being
/// cleared, as X-Ray's graph engine keeps its data storage. A level graph has
/// hundreds of thousands of cells, and clearing them for each search cost more
/// than the search.
#[derive(Default)]
struct LevelSearchStorage {
    g: Vec<f32>,
    came: Vec<u32>,
    mark: Vec<u32>,
    search: u32,
}

impl LevelSearchStorage {
    fn begin(&mut self, vertices: usize) {
        if self.mark.len() != vertices {
            self.g = vec![0.0; vertices];
            self.came = vec![INVALID_VERTEX; vertices];
            self.mark = vec![0; vertices];
            self.search = 0;
        }
        self.search = self.search.wrapping_add(1);
        if self.search == 0 {
            self.mark.fill(0);
            self.search = 1;
        }
    }

    fn g(&self, v: u32) -> f32 {
        if self.mark[v as usize] == self.search {
            self.g[v as usize]
        } else {
            f32::MAX
        }
    }

    fn set(&mut self, v: u32, cost: f32, from: u32) {
        self.mark[v as usize] = self.search;
        self.g[v as usize] = cost;
        self.came[v as usize] = from;
    }
}

thread_local! {
    static LEVEL_SEARCH: RefCell<LevelSearchStorage> = RefCell::new(LevelSearchStorage::default());
}

impl LevelGraph {
    /// Reads level.ai (versions 8 to 13). Returns the reason if it isn't one.
    pub fn read(data: &[u8]) -> Result<LevelGraph, GraphError> {
        // `hdrNODES8`: version, count, size, size_y, aabb and guid (56 bytes, packed
        // 8).
        if data.len() < 56 {
            return Err(GraphError::LevelGraphTooShort);
        }
        let mut graph = LevelGraph {
            version: read_u32(data),
            cell_size: read_f32(&data[8..]),
            factor_y: read_f32(&data[12..]),
            ..Default::default()
        };
        let count = read_u32(&data[4..]);
        for i in 0..3 {
            graph.box_min[i] = read_f32(&data[16 + i * 4..]);
            graph.box_max[i] = read_f32(&data[28 + i * 4..]);
        }
        let version = graph.version;
        if !(8..=13).contains(&version) {
            return Err(GraphError::UnsupportedLevelGraphVersion);
        }
        if graph.cell_size <= 0.0 {
            return Err(GraphError::BadCellSize);
        }
        let node_size: usize = match version {
            8 | 9 => 21, // NodeCompressed7: links 12, cover 2, plane 2, position 5
            10 => 23,    // NodeCompressed10: links 12, high 2, low 2, plane 2, position 5
            11 => 24,    // NodeCompressed11: links 13 (25-bit), high, low, plane, position 5
            _ => 25,     // NodeCompressed12 and 13: links 13 (26-bit), high, low, plane, position 6
        };
        if count as usize > (data.len() - 56) / node_size {
            return Err(GraphError::VertexCountTooLarge);
        }
        graph.row_length = f32_to_u32(
            ((graph.box_max[2] - graph.box_min[2]) / graph.cell_size + 0.0001 + 1.5).floor(),
        );
        graph.column_length = f32_to_u32(
            ((graph.box_max[0] - graph.box_min[0]) / graph.cell_size + 0.0001 + 1.5).floor(),
        );
        if graph.row_length == 0 || graph.column_length == 0 {
            return Err(GraphError::BadBoundingBox);
        }
        graph.vertices.reserve(count as usize);
        for p in data[56..].chunks_exact(node_size).take(count as usize) {
            let mut v = LevelVertex::default();
            let mut q = p;
            if version <= 10 {
                v.links = [
                    read_u32(q) & LINK_MASK_23,
                    (read_u32(&q[2..]) >> 7) & LINK_MASK_23,
                    (read_u32(&q[5..]) >> 6) & LINK_MASK_23,
                    (read_u32(&q[8..]) >> 5) & LINK_MASK_23,
                ];
                q = &q[12..];
            } else if version <= 12 {
                v.links = [
                    read_u32(q) & LINK_MASK_25,
                    (read_u32(&q[3..]) >> 1) & LINK_MASK_25,
                    (read_u32(&q[6..]) >> 2) & LINK_MASK_25,
                    (read_u32(&q[9..]) >> 3) & LINK_MASK_25,
                ];
                q = &q[13..];
            } else {
                v.links = [
                    read_u32(q) & LINK_MASK_26,
                    (read_u32(&q[3..]) >> 2) & LINK_MASK_26,
                    (read_u32(&q[6..]) >> 4) & LINK_MASK_26,
                    (read_u32(&q[9..]) >> 6) & LINK_MASK_26,
                ];
                q = &q[13..];
            }
            v.high_cover = read_u16(q);
            q = &q[2..];
            if version >= 10 {
                v.low_cover = read_u16(q);
                q = &q[2..];
            } else {
                v.low_cover = v.high_cover;
            }
            v.plane = read_u16(q);
            q = &q[2..];
            if version >= 12 {
                v.xz = read_u32(q);
                v.y = read_u16(&q[4..]);
            } else {
                v.xz = read_u32(q) & 0x00ff_ffff; // three bytes, then y
                v.y = read_u16(&q[3..]);
            }
            for link in &mut v.links {
                if *link >= count {
                    *link = INVALID_VERTEX; // the compiler's "no link" is all bits set
                }
            }
            graph.vertices.push(v);
        }
        graph.build_row_offsets();
        Ok(graph)
    }

    fn build_row_offsets(&mut self) {
        let cols = self.column_length as usize;
        let row_len = self.row_length.max(1);
        let mut offsets = vec![0u32; cols + 1];
        let mut cur_col = 0usize;
        for (idx, v) in self.vertices.iter().enumerate() {
            let v_col = ((v.xz / row_len) as usize).min(cols);
            while cur_col < v_col {
                cur_col += 1;
                offsets[cur_col] = idx as u32;
            }
        }
        let total = self.vertices.len() as u32;
        while cur_col < cols {
            cur_col += 1;
            offsets[cur_col] = total;
        }
        self.row_offsets = offsets;
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn vertex_count(&self) -> u32 {
        self.vertices.len() as u32
    }

    pub fn cell_size(&self) -> f32 {
        self.cell_size
    }

    pub fn vertices(&self) -> &[LevelVertex] {
        &self.vertices
    }

    pub fn box_min(&self) -> [f32; 3] {
        self.box_min
    }

    pub fn box_max(&self) -> [f32; 3] {
        self.box_max
    }

    pub fn valid_vertex_id(&self, id: u32) -> bool {
        (id as usize) < self.vertices.len()
    }

    fn unpack_xz(&self, xz: u32) -> (f32, f32) {
        (
            (xz / self.row_length) as f32 * self.cell_size + self.box_min[0],
            (xz % self.row_length) as f32 * self.cell_size + self.box_min[2],
        )
    }

    fn pack_xz(&self, position: &[f32; 3]) -> Option<u32> {
        let cx = f32_to_i32(((position[0] - self.box_min[0]) / self.cell_size + 0.5).floor());
        let cz = f32_to_i32(((position[2] - self.box_min[2]) / self.cell_size + 0.5).floor());
        if cx < 0 || cz < 0 || cz >= self.row_length as i32 || cx >= self.column_length as i32 {
            return None;
        }
        Some(
            (cx as u32)
                .wrapping_mul(self.row_length)
                .wrapping_add(cz as u32),
        )
    }

    /// Returns the first vertex of a cell, which those after it follow (the
    /// vertices are sorted by cell).
    fn first_of_cell(&self, xz: u32) -> usize {
        let col = (xz / self.row_length.max(1)) as usize;
        if col + 1 < self.row_offsets.len() {
            let start = self.row_offsets[col] as usize;
            let end = (self.row_offsets[col + 1] as usize).min(self.vertices.len());
            if start <= end {
                return start + self.vertices[start..end].partition_point(|v| v.xz < xz);
            }
        }
        self.vertices.partition_point(|v| v.xz < xz)
    }

    /// Returns the vertex's position (its cell's centre on its ground plane), in
    /// X-Ray metres.
    pub fn position(&self, id: u32) -> [f32; 3] {
        let Some(v) = self.vertices.get(id as usize) else {
            return [0.0; 3];
        };
        let (x, z) = self.unpack_xz(v.xz);
        [
            x,
            (f32::from(v.y) / 65535.0) * self.factor_y + self.box_min[1],
            z,
        ]
    }

    /// Returns the ground plane's normal.
    pub fn normal(&self, id: u32) -> [f32; 3] {
        match self.vertices.get(id as usize) {
            Some(v) => decompress_normal(v.plane),
            None => [0.0, 1.0, 0.0],
        }
    }

    /// Returns the ground's height at (x, z) on the vertex's plane
    /// (`CLevelGraph::vertex_plane_y`).
    pub fn plane_y(&self, id: u32, x: f32, z: f32) -> f32 {
        // The plane through the vertex's position with its normal, met by a vertical
        // line at (x, z).
        let p = self.position(id);
        let n = self.normal(id);
        if n[1].abs() < 1e-6 {
            return p[1];
        }
        // n . (q - p) = 0 with q = (x, y, z), so y = p.y - (n.x (x - p.x) + n.z (z -
        // p.z)) / n.y.
        p[1] - (n[0] * (x - p[0]) + n[2] * (z - p[2])) / n[1]
    }

    pub fn inside_box(&self, position: &[f32; 3]) -> bool {
        position[0] >= self.box_min[0]
            && position[0] <= self.box_max[0]
            && position[2] >= self.box_min[2]
            && position[2] <= self.box_max[2]
    }

    /// `CLevelGraph::vertex_id`: returns the vertex whose cell holds the position
    /// (the one nearest in height), or [`INVALID_VERTEX`].
    pub fn vertex_id(&self, position: &[f32; 3]) -> u32 {
        if self.vertices.is_empty() {
            return INVALID_VERTEX;
        }
        let Some(xz) = self.pack_xz(position) else {
            return INVALID_VERTEX;
        };
        let first = self.first_of_cell(xz);
        if first == self.vertices.len() || self.vertices[first].xz != xz {
            return INVALID_VERTEX;
        }
        // Several vertices in one cell (floors): the one whose ground is nearest below
        // the position (`CLevelGraph::vertex_id`).
        let mut best = first as u32;
        let mut y = self.plane_y(best, position[0], position[2]);
        for id in first + 1..self.vertices.len() {
            if self.vertices[id].xz != xz {
                break;
            }
            let id = id as u32;
            let ny = self.plane_y(id, position[0], position[2]);
            if y <= position[1] {
                if ny <= position[1] && position[1] - ny < position[1] - y {
                    y = ny;
                    best = id;
                }
            } else if ny <= position[1] || ny - position[1] < y - position[1] {
                y = ny;
                best = id;
            }
        }
        best
    }

    /// Returns the straight distance between two vertices.
    pub fn distance(&self, a: u32, b: u32) -> f32 {
        let (pa, pb) = (self.position(a), self.position(b));
        let (dx, dy, dz) = (pa[0] - pb[0], pa[1] - pb[1], pa[2] - pb[2]);
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    /// `CLevelGraph::vertex(position)`: returns the vertex nearest a position,
    /// looking at every one (slow), or [`INVALID_VERTEX`] when there are none.
    pub fn nearest_vertex(&self, position: &[f32; 3]) -> u32 {
        let mut best = INVALID_VERTEX;
        let mut best_dist = f32::MAX;
        for i in 0..self.vertices.len() as u32 {
            let p = self.position(i);
            let (dx, dy, dz) = (p[0] - position[0], p[1] - position[1], p[2] - position[2]);
            let d = dx * dx + dy * dy + dz * dz;
            if d < best_dist {
                best_dist = d;
                best = i;
            }
        }
        best
    }

    /// Returns the vertex for a position: its cell's, or else the nearest in the
    /// cells around, or else the nearest of all.
    pub fn vertex_near(&self, position: &[f32; 3]) -> u32 {
        if self.vertices.is_empty() {
            return INVALID_VERTEX;
        }
        let id = self.vertex_id(position);
        if id != INVALID_VERTEX {
            return id;
        }
        // The cells around, widening up to a few metres, as `CLevelGraph::vertex` does
        // with its neighbourhood.
        let mut best = INVALID_VERTEX;
        let mut best_dist = f32::MAX;
        let mut radius = 1i32;
        while radius <= 8 && best == INVALID_VERTEX {
            for dx in -radius..=radius {
                for dz in -radius..=radius {
                    if dx.abs().max(dz.abs()) != radius {
                        continue;
                    }
                    let probe = [
                        position[0] + dx as f32 * self.cell_size,
                        position[1],
                        position[2] + dz as f32 * self.cell_size,
                    ];
                    let Some(xz) = self.pack_xz(&probe) else {
                        continue;
                    };
                    for id in self.first_of_cell(xz)..self.vertices.len() {
                        if self.vertices[id].xz != xz {
                            break;
                        }
                        let p = self.position(id as u32);
                        let (ex, ey, ez) =
                            (p[0] - position[0], p[1] - position[1], p[2] - position[2]);
                        let d = ex * ex + ey * ey + ez * ez;
                        if d < best_dist {
                            best_dist = d;
                            best = id as u32;
                        }
                    }
                }
            }
            radius += 1;
        }
        if best != INVALID_VERTEX {
            best
        } else {
            self.nearest_vertex(position)
        }
    }

    /// A* over the links (`CGraphEngine::search`): returns the vertices from `from`
    /// to `to`, both included, or none when there's no way. `max_visited` is how
    /// many vertices to look at before giving up (0 for any number).
    pub fn find_path(&self, from: u32, to: u32, max_visited: u32) -> Vec<u32> {
        let mut path = Vec::new();
        if !self.valid_vertex_id(from) || !self.valid_vertex_id(to) {
            return path;
        }
        if from == to {
            return vec![from];
        }
        #[derive(Clone, Copy)]
        struct Node {
            f: f32,
            id: u32,
        }
        // `std::priority_queue` with `std::greater`: the lowest f on top.
        let greater = |a: &Node, b: &Node| a.f > b.f;
        LEVEL_SEARCH.with(|storage| {
            let mut storage = storage.borrow_mut();
            storage.begin(self.vertices.len());
            let mut open: Vec<Node> = Vec::with_capacity(256);
            storage.set(from, 0.0, INVALID_VERTEX);
            open.push(Node {
                f: self.distance(from, to),
                id: from,
            });
            push_heap(&mut open, greater);
            let mut visited = 0u32;
            while let Some(n) = pop_heap(&mut open, greater) {
                if n.id == to {
                    let mut v = to;
                    while v != INVALID_VERTEX {
                        path.push(v);
                        v = storage.came[v as usize];
                    }
                    path.reverse();
                    return;
                }
                let gn = storage.g(n.id);
                if n.f > gn + self.distance(n.id, to) + 1e-4 {
                    continue; // a stale entry
                }
                if max_visited != 0 {
                    visited += 1;
                    if visited > max_visited {
                        break;
                    }
                }
                for link in self.vertices[n.id as usize].links {
                    if link == INVALID_VERTEX {
                        continue;
                    }
                    let ng = gn + self.distance(n.id, link);
                    if ng < storage.g(link) {
                        storage.set(link, ng, n.id);
                        open.push(Node {
                            f: ng + self.distance(link, to),
                            id: link,
                        });
                        push_heap(&mut open, greater);
                    }
                }
            }
        });
        path
    }
}

// ---- CrossTable ----

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrossCell {
    pub game_vertex: u16,
    pub distance: f32,
}

/// `CGameLevelCrossTable`: the game vertex each level vertex belongs to, with
/// the distance to it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CrossTable {
    version: u32,
    game_vertex_count: u32,
    cells: Vec<CrossCell>,
}

impl CrossTable {
    /// Reads a cross table from a level.gct file (`chunked`: chunks 0, the header,
    /// and 1, the cells), or from the bare header and cells inside a game graph.
    pub fn read(data: &[u8], chunked: bool) -> Result<CrossTable, GraphError> {
        let (header, cell_data): (&[u8], &[u8]);
        if chunked {
            let r = ByteReader::new(data);
            match (r.chunk(0), r.chunk(1)) {
                (Some(h), Some(c)) if h.size() >= 44 => {
                    header = h.data();
                    cell_data = c.data();
                }
                _ => return Err(GraphError::NotCrossTable),
            }
        } else {
            if data.len() < 44 {
                return Err(GraphError::CrossTableTooShort);
            }
            header = data;
            cell_data = &data[44..];
        }
        // `CHeader` (packed 2): version u32, node count u32, graph point count u32,
        // level guid and game guid.
        let version = read_u32(header);
        let count = read_u32(&header[4..]) as usize;
        let game_vertex_count = read_u32(&header[8..]);
        if !(8..=13).contains(&version) {
            return Err(GraphError::UnsupportedCrossTableVersion);
        }
        if count > cell_data.len() / 6 {
            return Err(GraphError::CrossTableShorterThanCount);
        }
        let cells = (0..count)
            .map(|i| CrossCell {
                game_vertex: read_u16(&cell_data[i * 6..]),
                distance: read_f32(&cell_data[i * 6 + 2..]),
            })
            .collect();
        Ok(CrossTable {
            version,
            game_vertex_count,
            cells,
        })
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn level_vertex_count(&self) -> u32 {
        self.cells.len() as u32
    }

    pub fn game_vertex_count(&self) -> u32 {
        self.game_vertex_count
    }

    /// Returns the cell of a level vertex, or [`INVALID_GAME_VERTEX`] and 0 past
    /// the end.
    pub fn vertex(&self, level_vertex: u32) -> CrossCell {
        self.cells
            .get(level_vertex as usize)
            .copied()
            .unwrap_or(CrossCell {
                game_vertex: INVALID_GAME_VERTEX,
                distance: 0.0,
            })
    }
}

// ---- GameGraph ----

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameLevel {
    /// Such as "zaton".
    pub name: String,
    pub offset: [f32; 3],
    pub id: u8,
    pub section: String,
    pub guid: [u8; 16],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GameVertex {
    /// On its level, in the level's own space.
    pub level_point: [f32; 3],
    /// On the Zone, with the level's offset added.
    pub game_point: [f32; 3],
    pub level_id: u8,
    pub level_vertex_id: u32,
    /// The terrain's location types (the simulation's masks).
    pub vertex_types: [u8; 4],
    /// Into the edges.
    pub edge_offset: u32,
    pub death_point_offset: u32,
    pub edge_count: u8,
    pub death_point_count: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GameEdge {
    pub vertex: u16,
    pub distance: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DeathPoint {
    pub point: [f32; 3],
    pub level_vertex_id: u32,
    pub distance: f32,
}

/// `CGameGraph`: the A-Life graph of all the levels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameGraph {
    version: u32,
    guid: [u8; 16],
    levels: BTreeMap<u8, GameLevel>,
    vertices: Vec<GameVertex>,
    edges: Vec<GameEdge>,
    death_points: Vec<DeathPoint>,
    cross_tables: BTreeMap<u8, CrossTable>,
}

fn floats3(r: &mut ByteReader) -> Result<[f32; 3], ReadError> {
    // All twelve bytes or none, as the C++ reads them.
    let bytes = r.read(12)?;
    Ok([
        read_f32(bytes),
        read_f32(&bytes[4..]),
        read_f32(&bytes[8..]),
    ])
}

fn bytes16(r: &mut ByteReader) -> Result<[u8; 16], ReadError> {
    let mut out = [0u8; 16];
    out.copy_from_slice(r.read(16)?);
    Ok(out)
}

/// A game graph's counts, from its header.
struct GameGraphCounts {
    levels: u32,
    vertices: u32,
    edges: u32,
    death_points: u32,
}

/// Reads a game graph's header into `graph` (its version and guid), and
/// returns its counts. Shadow of Chernobyl's patched game.graph (version 8)
/// already has the short header: only a version stored as a u32 (its next three
/// bytes zero) means the long one.
fn read_game_header(
    data: &[u8],
    r: &mut ByteReader,
    graph: &mut GameGraph,
) -> Result<GameGraphCounts, ReadError> {
    if data.len() > 4 && data[0] <= 8 && data[1..4] == [0, 0, 0] {
        // The long header: u32 version, u32 levels, u32 vertices, u32 edges, u32 death
        // points and guid.
        graph.version = r.u32()?;
        let counts = GameGraphCounts {
            levels: r.u32()?,
            vertices: r.u32()?,
            edges: r.u32()?,
            death_points: r.u32()?,
        };
        graph.guid = bytes16(r)?;
        Ok(counts)
    } else {
        // Clear Sky and Call of Pripyat (9, 10): u8 version, u16 vertices, u32 edges,
        // u32 death points, guid and u8 levels.
        graph.version = u32::from(r.u8()?);
        let vertices = u32::from(r.u16()?);
        let edges = r.u32()?;
        let death_points = r.u32()?;
        graph.guid = bytes16(r)?;
        Ok(GameGraphCounts {
            levels: u32::from(r.u8()?),
            vertices,
            edges,
            death_points,
        })
    }
}

/// Reads a game level: its name, offset, id, section and guid.
fn read_game_level(r: &mut ByteReader) -> Result<GameLevel, ReadError> {
    Ok(GameLevel {
        name: r.string_z(),
        offset: floats3(r)?,
        id: r.u8()?,
        section: r.string_z(),
        guid: bytes16(r)?,
    })
}

/// Reads a `CGameVertex` (packed 1): 12 + 12 + 4 + 4 + 4 + 4 + 1 + 1 = 42
/// bytes.
fn read_game_vertex(r: &mut ByteReader) -> Result<GameVertex, ReadError> {
    let level_point = floats3(r)?;
    let game_point = floats3(r)?;
    let level_and_node = r.u32()?;
    let types = r.read(4)?;
    Ok(GameVertex {
        level_point,
        game_point,
        level_id: (level_and_node & 0xFF) as u8,
        level_vertex_id: level_and_node >> 8,
        vertex_types: [types[0], types[1], types[2], types[3]],
        edge_offset: r.u32()?,
        death_point_offset: r.u32()?,
        edge_count: r.u8()?,
        death_point_count: r.u8()?,
    })
}

impl GameVertex {
    /// Turns the vertex's byte offsets (from the vertices' start) into indexes
    /// of edges and death points, and drops lists that run past the end.
    fn offsets_to_indexes(&mut self, counts: &GameGraphCounts) {
        let edges_start = u64::from(counts.vertices) * 42;
        let points_start = edges_start + u64::from(counts.edges) * 6;
        self.edge_offset = if u64::from(self.edge_offset) >= edges_start {
            ((u64::from(self.edge_offset) - edges_start) / 6) as u32
        } else {
            0
        };
        self.death_point_offset = if u64::from(self.death_point_offset) >= points_start {
            ((u64::from(self.death_point_offset) - points_start) / 20) as u32
        } else {
            0
        };
        if self.edge_offset.wrapping_add(u32::from(self.edge_count)) > counts.edges {
            self.edge_count = 0;
        }
        if self
            .death_point_offset
            .wrapping_add(u32::from(self.death_point_count))
            > counts.death_points
        {
            self.death_point_count = 0;
        }
    }
}

impl GameGraph {
    /// Reads a game graph (game.graph, or all.spawn's chunk 4 payload).
    pub fn read(data: &[u8]) -> Result<GameGraph, GraphError> {
        let mut graph = GameGraph::default();
        let mut r = ByteReader::new(data);
        let counts = read_game_header(data, &mut r, &mut graph)?;
        if !(8..=13).contains(&graph.version) {
            return Err(GraphError::UnsupportedGameGraphVersion);
        }
        for _ in 0..counts.levels {
            let level = read_game_level(&mut r)?;
            graph.levels.insert(level.id, level);
        }
        r.need_items(counts.vertices as usize, 42)?;
        graph.vertices = (0..counts.vertices)
            .map(|_| read_game_vertex(&mut r))
            .collect::<Result<_, _>>()?;
        // The edges and death points follow the vertices, and the offsets count bytes
        // from the vertices' start.
        r.need_items(counts.edges as usize, 6)?;
        graph.edges = (0..counts.edges)
            .map(|_| {
                Ok(GameEdge {
                    vertex: r.u16()?,
                    distance: r.f32()?,
                })
            })
            .collect::<Result<_, ReadError>>()?;
        r.need_items(counts.death_points as usize, 20)?;
        graph.death_points = (0..counts.death_points)
            .map(|_| {
                Ok(DeathPoint {
                    point: floats3(&mut r)?,
                    level_vertex_id: r.u32()?,
                    distance: r.f32()?,
                })
            })
            .collect::<Result<_, ReadError>>()?;
        for v in &mut graph.vertices {
            v.offsets_to_indexes(&counts);
        }
        if graph.version >= 9 {
            graph.read_cross_tables(&mut r)?;
        }
        Ok(graph)
    }

    /// Reads the cross tables that versions 9 and up carry for every level:
    /// {u32 size (itself included), header, cells} per level, in the levels'
    /// order.
    fn read_cross_tables(&mut self, r: &mut ByteReader) -> Result<(), ReadError> {
        let ids: Vec<u8> = self.levels.keys().copied().collect();
        for id in ids {
            if r.remaining() < 4 {
                break;
            }
            let block = r.u32()? as usize;
            if block < 4 || block - 4 > r.remaining() {
                break;
            }
            if let Ok(table) = CrossTable::read(&r.rest()[..block - 4], false) {
                self.cross_tables.insert(id, table);
            }
            r.skip(block - 4)?;
        }
        Ok(())
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn levels(&self) -> &BTreeMap<u8, GameLevel> {
        &self.levels
    }

    pub fn vertices(&self) -> &[GameVertex] {
        &self.vertices
    }

    pub fn vertex_count(&self) -> u32 {
        self.vertices.len() as u32
    }

    pub fn valid_vertex_id(&self, id: u32) -> bool {
        (id as usize) < self.vertices.len()
    }

    /// Returns the edges out of a vertex.
    pub fn edges(&self, vertex: u32) -> &[GameEdge] {
        match self.vertices.get(vertex as usize) {
            Some(v) if v.edge_count != 0 => {
                &self.edges
                    [v.edge_offset as usize..v.edge_offset as usize + usize::from(v.edge_count)]
            }
            _ => &[],
        }
    }

    pub fn death_points(&self, vertex: u32) -> &[DeathPoint] {
        match self.vertices.get(vertex as usize) {
            Some(v) if v.death_point_count != 0 => {
                &self.death_points[v.death_point_offset as usize
                    ..v.death_point_offset as usize + usize::from(v.death_point_count)]
            }
            _ => &[],
        }
    }

    /// `CGameGraph::distance`: returns the edge's length between neighbours, or a
    /// negative number when they're not.
    pub fn edge_distance(&self, from: u32, to: u32) -> f32 {
        self.edges(from)
            .iter()
            .find(|e| u32::from(e.vertex) == to)
            .map_or(-1.0, |e| e.distance)
    }

    /// Returns the level with a name (a lower-case compare).
    pub fn find_level(&self, name: &str) -> Option<&GameLevel> {
        let name = lower(name);
        self.levels
            .values()
            .find(|level| lower(&level.name) == name)
    }

    pub fn level_by_id(&self, id: u8) -> Option<&GameLevel> {
        self.levels.get(&id)
    }

    /// Returns the first vertex on a level
    /// (`CGameGraph::m_current_level_some_vertex_id`), or [`INVALID_VERTEX`].
    pub fn some_vertex_of_level(&self, level_id: u8) -> u32 {
        self.vertices
            .iter()
            .position(|v| v.level_id == level_id)
            .map_or(INVALID_VERTEX, |i| i as u32)
    }

    /// Returns the vertex of a level nearest a point in the level's own space, or
    /// [`INVALID_VERTEX`].
    pub fn nearest_vertex_on_level(&self, level_id: u8, p: &[f32; 3]) -> u32 {
        let mut best = INVALID_VERTEX;
        let mut best_dist = f32::MAX;
        for (i, v) in self.vertices.iter().enumerate() {
            if v.level_id != level_id {
                continue;
            }
            let (dx, dy, dz) = (
                v.level_point[0] - p[0],
                v.level_point[1] - p[1],
                v.level_point[2] - p[2],
            );
            let d = dx * dx + dy * dy + dz * dz;
            if d < best_dist {
                best_dist = d;
                best = i as u32;
            }
        }
        best
    }

    /// Returns the cross table of a level when the graph holds them (versions 9 and
    /// up), or none otherwise (Shadow of Chernobyl's level.gct).
    pub fn cross_table_of(&self, level_id: u8) -> Option<&CrossTable> {
        self.cross_tables.get(&level_id)
    }

    /// Dijkstra over the edges (`CGraphEngine::search` on the game graph): returns
    /// the vertices from `from` to `to`, inclusive.
    pub fn find_path(&self, from: u32, to: u32) -> Vec<u32> {
        self.find_path_through(from, to, None)
    }

    /// The same, through the vertices `accessible(vertex)` lets in (`SGameVertex`:
    /// a creature's location types). Returns none if there is no way.
    pub fn find_path_through(
        &self,
        from: u32,
        to: u32,
        accessible: Option<&dyn Fn(u32) -> bool>,
    ) -> Vec<u32> {
        let mut path = Vec::new();
        if !self.valid_vertex_id(from) || !self.valid_vertex_id(to) {
            return path;
        }
        if from == to {
            return vec![from];
        }
        #[derive(Clone, Copy)]
        struct Node {
            d: f32,
            id: u32,
        }
        let greater = |a: &Node, b: &Node| a.d > b.d;
        let mut dist = vec![f32::MAX; self.vertices.len()];
        let mut came = vec![INVALID_VERTEX; self.vertices.len()];
        let mut open: Vec<Node> = Vec::new();
        dist[from as usize] = 0.0;
        open.push(Node { d: 0.0, id: from });
        push_heap(&mut open, greater);
        while let Some(n) = pop_heap(&mut open, greater) {
            if n.d > dist[n.id as usize] {
                continue;
            }
            if n.id == to {
                let mut v = to;
                while v != INVALID_VERTEX {
                    path.push(v);
                    v = came[v as usize];
                }
                path.reverse();
                return path;
            }
            for e in self.edges(n.id) {
                let next = u32::from(e.vertex);
                if !self.valid_vertex_id(next)
                    || accessible.is_some_and(|accessible| !accessible(next))
                {
                    continue;
                }
                let nd = n.d + e.distance;
                if nd < dist[next as usize] {
                    dist[next as usize] = nd;
                    came[next as usize] = n.id;
                    open.push(Node { d: nd, id: next });
                    push_heap(&mut open, greater);
                }
            }
        }
        path
    }
}

// ---- AiGraphs ----

/// The graphs of a converted game, read on first use from its data folder: the
/// game graph (all.spawn's chunk 4, or else game.graph or ai\game.graph), and
/// per level its level.ai and cross table.
#[derive(Debug, Default)]
pub struct AiGraphs {
    data_dir: String,
    game_tried: bool,
    game: Option<Rc<GameGraph>>,
    level_graphs: BTreeMap<String, Option<Rc<LevelGraph>>>,
    cross_tables: BTreeMap<String, Option<Rc<CrossTable>>>,
    warnings: Vec<String>,
}

fn read_whole_file(path: &str) -> Option<Vec<u8>> {
    std::fs::read(Path::new(path)).ok()
}

impl AiGraphs {
    pub fn new(data_dir: &str) -> AiGraphs {
        AiGraphs {
            data_dir: data_dir.trim_end_matches(['/', '\\']).to_string(),
            ..Default::default()
        }
    }

    pub fn data_dir(&self) -> &str {
        &self.data_dir
    }

    /// Returns what was read and what failed, for the log.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    fn load_game(&mut self) {
        if self.game_tried {
            return;
        }
        self.game_tried = true;
        // Call of Pripyat has chunk 4 of all.spawn, and Shadow of Chernobyl and Clear
        // Sky have game.graph.
        if let Some(bytes) = read_whole_file(&format!("{}/spawns/all.spawn", self.data_dir))
            && let Some(chunk) = ByteReader::new(&bytes).chunk(4)
        {
            match GameGraph::read(chunk.data()) {
                Ok(graph) => {
                    self.game = Some(Rc::new(graph));
                    return;
                }
                Err(error) => self
                    .warnings
                    .push(format!("all.spawn's game graph: {error}")),
            }
        }
        for file in ["/game.graph", "/ai/game.graph"] {
            if let Some(bytes) = read_whole_file(&format!("{}{file}", self.data_dir)) {
                match GameGraph::read(&bytes) {
                    Ok(graph) => {
                        self.game = Some(Rc::new(graph));
                        return;
                    }
                    Err(error) => self.warnings.push(format!("{}: {error}", &file[1..])),
                }
            }
        }
        self.warnings
            .push("no game graph (all.spawn chunk 4 or game.graph)".to_string());
    }

    fn load_level(&mut self, key: &str) {
        if self.level_graphs.contains_key(key) {
            return;
        }
        let graph = match read_whole_file(&format!("{}/levels/{key}/level.ai", self.data_dir)) {
            Some(bytes) => match LevelGraph::read(&bytes) {
                Ok(graph) => Some(Rc::new(graph)),
                Err(error) => {
                    self.warnings.push(format!("{key}/level.ai: {error}"));
                    None
                }
            },
            None => {
                self.warnings.push(format!("{key}/level.ai: not found"));
                None
            }
        };
        self.level_graphs.insert(key.to_string(), graph);
    }

    /// Returns the id of the level whose cross table the game graph holds, if it
    /// does.
    fn cross_in_game(&self, key: &str) -> Option<u8> {
        let game = self.game.as_ref()?;
        let id = game.find_level(key)?.id;
        game.cross_table_of(id).map(|_| id)
    }

    fn load_cross(&mut self, key: &str) {
        self.load_game();
        if self.cross_in_game(key).is_some() || self.cross_tables.contains_key(key) {
            return;
        }
        let table = read_whole_file(&format!("{}/levels/{key}/level.gct", self.data_dir)).and_then(
            |bytes| match CrossTable::read(&bytes, true) {
                Ok(table) => Some(Rc::new(table)),
                Err(error) => {
                    self.warnings.push(format!("{key}/level.gct: {error}"));
                    None
                }
            },
        );
        self.cross_tables.insert(key.to_string(), table);
    }

    fn cross_loaded(&self, key: &str) -> Option<&CrossTable> {
        match self.cross_in_game(key) {
            Some(id) => self.game.as_ref()?.cross_table_of(id),
            None => self.cross_tables.get(key)?.as_deref(),
        }
    }

    /// Returns the game graph, or none when the game has none readable.
    pub fn game(&mut self) -> Option<&GameGraph> {
        self.load_game();
        self.game.as_deref()
    }

    /// Returns a shared handle to the game graph so callers can release any
    /// borrow of `AiGraphs` before running callbacks.
    pub fn game_rc(&mut self) -> Option<Rc<GameGraph>> {
        self.load_game();
        self.game.clone()
    }

    /// Returns a level's graph, if it has one that reads.
    pub fn level(&mut self, level: &str) -> Option<&LevelGraph> {
        let key = lower(level);
        self.load_level(&key);
        self.level_graphs.get(&key)?.as_deref()
    }

    /// Returns a shared handle to a level's graph so callers can release any
    /// borrow of `AiGraphs` before running callbacks.
    pub fn level_rc(&mut self, level: &str) -> Option<Rc<LevelGraph>> {
        let key = lower(level);
        self.load_level(&key);
        self.level_graphs.get(&key)?.clone()
    }

    /// Returns a level's cross table: the game graph's own, or else the level's
    /// level.gct, or none when there is neither.
    pub fn cross(&mut self, level: &str) -> Option<&CrossTable> {
        let key = lower(level);
        self.load_cross(&key);
        self.cross_loaded(&key)
    }

    /// Returns a level's graph and its cross table together (each as `level` and
    /// `cross` give them).
    pub fn level_and_cross(&mut self, level: &str) -> (Option<&LevelGraph>, Option<&CrossTable>) {
        let key = lower(level);
        self.load_level(&key);
        self.load_cross(&key);
        (
            self.level_graphs.get(&key).and_then(Option::as_deref),
            self.cross_loaded(&key),
        )
    }

    /// Returns the level's id in the game graph, or 0xFF.
    pub fn level_id(&mut self, level: &str) -> u8 {
        self.game()
            .and_then(|game| game.find_level(level))
            .map_or(0xFF, |level| level.id)
    }

    /// Returns the game vertex a level position belongs to (through the level's
    /// graph and cross table), or [`INVALID_GAME_VERTEX`].
    pub fn game_vertex_at(&mut self, level: &str, position: &[f32; 3]) -> u16 {
        let key = lower(level);
        self.load_level(&key);
        self.load_cross(&key);
        let (Some(Some(graph)), Some(table)) =
            (self.level_graphs.get(&key), self.cross_loaded(&key))
        else {
            return INVALID_GAME_VERTEX;
        };
        let id = graph.vertex_near(position);
        if id == INVALID_VERTEX {
            INVALID_GAME_VERTEX
        } else {
            table.vertex(id).game_vertex
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn u16(b: &mut Vec<u8>, v: u16) {
        b.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(b: &mut Vec<u8>, v: u32) {
        b.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(b: &mut Vec<u8>, v: f32) {
        b.extend_from_slice(&v.to_le_bytes());
    }
    fn text(b: &mut Vec<u8>, t: &str) {
        b.extend_from_slice(t.as_bytes());
        b.push(0);
    }

    /// Makes a level graph (version 10): 3 x 3 cells of a metre on flat ground,
    /// with the middle one not linked (a hole to walk round) and the others linked
    /// to their neighbours.
    pub(crate) fn level_file() -> Vec<u8> {
        let mut b = Vec::new();
        const NONE: u32 = 0x7F_FFFF;
        u32(&mut b, 10);
        u32(&mut b, 9);
        f32(&mut b, 1.0);
        f32(&mut b, 1.0);
        for v in [0.0, 0.0, 0.0, 2.0, 1.0, 2.0] {
            f32(&mut b, v);
        }
        b.extend_from_slice(&[0; 16]);
        for xz in 0..9i32 {
            let (x, z) = (xz / 3, xz % 3);
            let mut links = [NONE; 4];
            for (slot, (lx, lz)) in [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)]
                .into_iter()
                .enumerate()
            {
                if !(xz == 4 || lx < 0 || lz < 0 || lx > 2 || lz > 2 || (lx == 1 && lz == 1)) {
                    links[slot] = (lx * 3 + lz) as u32;
                }
            }
            // Four 23-bit links packed into 12 bytes.
            let mut packed = [0u8; 12];
            for (l, link) in links.iter().enumerate() {
                for bit in 0..23 {
                    if link & (1 << bit) != 0 {
                        let at = l * 23 + bit;
                        packed[at / 8] |= 1 << (at % 8);
                    }
                }
            }
            b.extend_from_slice(&packed);
            u16(&mut b, 0);
            u16(&mut b, 0); // covers
            u16(&mut b, 126); // the plane's normal, straight up (pvCompress of (0, 1, 0))
            b.extend_from_slice(&[xz as u8, 0, 0]); // xz in three bytes
            u16(&mut b, 0); // y: the box's bottom
        }
        b
    }

    /// Makes its cross table (bare, as a game graph holds it): the left two columns
    /// on game vertex 0, and the right on 1.
    fn cross_file() -> Vec<u8> {
        let mut b = Vec::new();
        u32(&mut b, 10);
        u32(&mut b, 9);
        u32(&mut b, 2);
        b.extend_from_slice(&[0; 32]);
        for xz in 0..9u16 {
            u16(&mut b, if xz < 6 { 0 } else { 1 });
            f32(&mut b, f32::from(xz));
        }
        b
    }

    /// Makes a game graph of one level with two vertices joined both ways, with the
    /// cross table after it. Shadow of Chernobyl's has the long header (u32
    /// version) or, as the patched game ships it, the short one at version 8.
    fn game_file(shadow_of_chernobyl: bool, long_header: bool) -> Vec<u8> {
        let mut b = Vec::new();
        if long_header {
            for v in [8, 1, 2, 2, 0] {
                u32(&mut b, v);
            }
            b.extend_from_slice(&[0; 16]);
        } else {
            b.push(if shadow_of_chernobyl { 8 } else { 10 });
            u16(&mut b, 2);
            u32(&mut b, 2);
            u32(&mut b, 0);
            b.extend_from_slice(&[0; 16]);
            b.push(1);
        }
        text(&mut b, "Test_Level");
        for v in [100.0, 0.0, 0.0] {
            f32(&mut b, v);
        }
        b.push(7);
        text(&mut b, "level7");
        b.extend_from_slice(&[0; 16]);
        let edges_at = 2 * 42;
        for v in 0..2u32 {
            let lp = [if v == 0 { 0.5 } else { 2.0 }, 0.0, 1.0];
            for c in lp {
                f32(&mut b, c);
            }
            for c in [lp[0] + 100.0, lp[1], lp[2]] {
                f32(&mut b, c);
            }
            u32(&mut b, 7 | ((if v == 0 { 1 } else { 8 }) << 8)); // level 7, level vertex 1 or 8
            u32(&mut b, 0); // vertex types
            u32(&mut b, edges_at + v * 6);
            u32(&mut b, edges_at + 12);
            b.extend_from_slice(&[1, 0]);
        }
        u16(&mut b, 1);
        f32(&mut b, 2.5);
        u16(&mut b, 0);
        f32(&mut b, 2.5);
        if !shadow_of_chernobyl {
            let cross = cross_file();
            u32(&mut b, 4 + cross.len() as u32);
            b.extend_from_slice(&cross);
        }
        b
    }

    #[test]
    fn level_graph() {
        let level = LevelGraph::read(&level_file()).unwrap();
        assert_eq!((level.vertex_count(), level.cell_size()), (9, 1.0));
        assert_eq!(level.position(4), [1.0, 0.0, 1.0]);
        assert!((level.normal(4)[1] - 1.0).abs() < 1e-4);
        assert_eq!(level.vertex_id(&[1.2, 0.1, 0.9]), 4);
        let far_off = [10.0, 0.0, -5.0];
        assert_eq!(
            (level.vertex_id(&far_off), level.vertex_near(&far_off)),
            (INVALID_VERTEX, 6)
        );
        // Links unpacked (the middle cell isn't linked).
        assert_eq!(
            level.vertices()[3].links,
            [0, 6, INVALID_VERTEX, INVALID_VERTEX]
        );
        // A* walks round the hole.
        let path = level.find_path(3, 5, 0);
        assert!(path.len() == 5 && path[0] == 3 && path[4] == 5 && !path.contains(&4));
        assert!(level.find_path(4, 0, 0).is_empty() && level.find_path(2, 2, 0) == [2]);
        assert!((level.distance(0, 8) - 8f32.sqrt()).abs() < 1e-4);
        assert!(LevelGraph::read(&[0x11; 40]).is_err());
    }

    #[test]
    fn cross_table() {
        let table = CrossTable::read(&cross_file(), false).unwrap();
        assert_eq!(
            (table.level_vertex_count(), table.game_vertex_count()),
            (9, 2)
        );
        assert_eq!(
            (
                table.vertex(7).game_vertex,
                table.vertex(2).game_vertex,
                table.vertex(99).game_vertex
            ),
            (1, 0, INVALID_GAME_VERTEX)
        );
    }

    #[test]
    fn game_graph() {
        for variant in 0..3 {
            let soc = variant != 0;
            let graph = GameGraph::read(&game_file(soc, variant == 1)).unwrap();
            assert_eq!(
                (graph.version(), graph.vertex_count(), graph.levels().len()),
                (if soc { 8 } else { 10 }, 2, 1)
            );
            // The level by name, in lower case.
            let found = graph.find_level("test_level").unwrap();
            assert_eq!(
                (found.id, found.section.as_str(), found.offset[0]),
                (7, "level7", 100.0)
            );
            assert_eq!(graph.level_by_id(7), Some(found));
            let v = graph.vertices()[1];
            assert_eq!(
                (v.level_id, v.level_vertex_id, v.game_point[0]),
                (7, 8, 102.0)
            );
            // Edges by their byte offsets.
            assert_eq!(
                graph.edges(0),
                [GameEdge {
                    vertex: 1,
                    distance: 2.5
                }]
            );
            assert!(graph.edge_distance(1, 0) == 2.5 && graph.edge_distance(0, 0) < 0.0);
            assert_eq!(graph.find_path(0, 1), [0, 1]);
            assert!(
                graph
                    .find_path_through(0, 1, Some(&|vertex| vertex != 1))
                    .is_empty()
            );
            assert_eq!(
                (graph.some_vertex_of_level(7), graph.some_vertex_of_level(3)),
                (0, INVALID_VERTEX)
            );
            assert_eq!(graph.nearest_vertex_on_level(7, &[1.9, 0.0, 1.0]), 1);
            // Shadow of Chernobyl keeps the cross tables in level.gct.
            match graph.cross_table_of(7) {
                None => assert!(soc),
                Some(embedded) => assert!(
                    !soc && embedded.level_vertex_count() == 9
                        && embedded.vertex(8).game_vertex == 1
                ),
            }
        }
        assert!(GameGraph::read(&[0x11; 40]).is_err());
    }
}
