//! A person or monster walking on its level. The port of
//! `Converter/NoolithData/src/Game/LevelWalker.cpp` (X-Ray's `CMovementManager`
//! with a level path and a detail path, much simplified).
//!
//! The way to a point is found on the level graph (level.ai) with A*, with its
//! corners cut wherever the straight line stays on linked cells. It is then
//! walked at a speed, with the ground's height from the cells' planes, turning
//! towards where it goes. X-Ray space.

use crate::ai_graph::{INVALID_VERTEX, LevelGraph};
use crate::cpp::{clamp_f32, f32_to_i32, max_f32};
use std::f32::consts::PI;

/// The metres of height between neighbouring samples of a straight line.
const MAX_STEP: f32 = 1.0;

fn linked(graph: &LevelGraph, a: u32, b: u32) -> bool {
    graph.vertices()[a as usize].links.contains(&b)
}

/// Returns whether two cells are neighbours, or one cell apart diagonally
/// through a neighbour linked to both.
fn adjacent(graph: &LevelGraph, a: u32, b: u32) -> bool {
    if a == b || linked(graph, a, b) {
        return true;
    }
    graph.vertices()[a as usize]
        .links
        .iter()
        .any(|&link| graph.valid_vertex_id(link) && linked(graph, link, b))
}

/// Returns the vertex under a point at about the height y (the floor below a
/// metre over it).
fn vertex_under(graph: &LevelGraph, x: f32, y: f32, z: f32) -> u32 {
    graph.vertex_id(&[x, y + 1.0, z])
}

fn angle_difference(from: f32, to: f32) -> f32 {
    let mut d = (to - from) % (2.0 * PI);
    if d > PI {
        d -= 2.0 * PI;
    }
    if d < -PI {
        d += 2.0 * PI;
    }
    d
}

/// Another living creature or the player on the level that a walker steers
/// round while staying on linked cells of the level graph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkerObstacle {
    pub id: u16,
    pub pos: [f32; 3],
    pub radius: f32,
    pub anchored: bool,
}

#[derive(Clone, Debug)]
pub struct LevelWalker {
    /// The corners, with the last one the target.
    points: Vec<[f32; 3]>,
    next: usize,
    position: [f32; 3],
    heading: f32,
    vertex: u32,
}

impl Default for LevelWalker {
    fn default() -> Self {
        LevelWalker {
            points: Vec::new(),
            next: 0,
            position: [0.0; 3],
            heading: 0.0,
            vertex: INVALID_VERTEX,
        }
    }
}

impl LevelWalker {
    /// Returns true when the straight line from a to b stays on cells linked to
    /// each other, without steps over a metre.
    pub fn straight(graph: &LevelGraph, from_vertex: u32, a: &[f32; 3], b: &[f32; 3]) -> bool {
        if !graph.valid_vertex_id(from_vertex) {
            return false;
        }
        let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
        let length = (dx * dx + dz * dz).sqrt();
        let step = graph.cell_size() * 0.4;
        let samples = f32_to_i32((length / step).ceil()).max(1);
        let mut current = from_vertex;
        let mut y = graph.plane_y(current, a[0], a[2]);
        for i in 1..=samples {
            let t = i as f32 / samples as f32;
            let (x, z) = (a[0] + dx * t, a[2] + dz * t);
            let v = vertex_under(graph, x, y, z);
            if !graph.valid_vertex_id(v) || !adjacent(graph, current, v) {
                return false;
            }
            let ny = graph.plane_y(v, x, z);
            if (ny - y).abs() > MAX_STEP {
                return false;
            }
            current = v;
            y = ny;
        }
        true
    }

    /// Sets where it stands (X-Ray space, put on the graph's ground) and which way
    /// it faces (X-Ray's heading, radians).
    pub fn place(&mut self, graph: &LevelGraph, p: &[f32; 3], heading: f32) {
        self.points.clear();
        self.next = 0;
        self.heading = heading;
        self.vertex = graph.vertex_near(p);
        self.position = *p;
        if graph.valid_vertex_id(self.vertex) {
            self.position[1] = graph.plane_y(self.vertex, p[0], p[2]);
        }
    }

    /// Finds the way to a point (with its level vertex, or `INVALID_VERTEX` to look
    /// it up). Returns false if there is none within `max_visited` cells (60,000 is
    /// the usual bound), and it stays where it is. A target where it stands already
    /// is reached.
    pub fn go_to(
        &mut self,
        graph: &LevelGraph,
        mut target_vertex: u32,
        target: &[f32; 3],
        max_visited: u32,
    ) -> bool {
        self.points.clear();
        self.next = 0;
        if !graph.valid_vertex_id(self.vertex) {
            return false;
        }
        if !graph.valid_vertex_id(target_vertex) {
            target_vertex = graph.vertex_near(target);
        }
        if !graph.valid_vertex_id(target_vertex) {
            return false;
        }
        let path = graph.find_path(self.vertex, target_vertex, max_visited);
        if path.is_empty() {
            return false;
        }

        // The cells' centres, with the last one the target itself. Then the corners
        // only: from each corner, as far along as a straight line goes.
        let mut centres: Vec<[f32; 3]> = Vec::with_capacity(path.len());
        let mut centre_vertices: Vec<u32> = Vec::with_capacity(path.len());
        for &id in path.iter().take(path.len() - 1).skip(1) {
            centres.push(graph.position(id));
            centre_vertices.push(id);
        }
        centres.push([
            target[0],
            graph.plane_y(target_vertex, target[0], target[2]),
            target[2],
        ]);
        centre_vertices.push(target_vertex);

        let mut from = self.position;
        let mut from_vertex = self.vertex;
        let mut i = 0;
        while i < centres.len() {
            let mut far = i;
            let rem = centres.len() - 1 - i;
            if rem > 0
                && LevelWalker::straight(graph, from_vertex, &from, &centres[centres.len() - 1])
            {
                far = centres.len() - 1;
            } else {
                let mut step_j = i + 4;
                while step_j < centres.len()
                    && LevelWalker::straight(graph, from_vertex, &from, &centres[step_j])
                {
                    far = step_j;
                    step_j += 4;
                }
                let fine_end = step_j.min(centres.len());
                for (j, centre) in centres.iter().enumerate().take(fine_end).skip(far + 1) {
                    if !LevelWalker::straight(graph, from_vertex, &from, centre) {
                        break;
                    }
                    far = j;
                }
            }
            self.points.push(centres[far]);
            from = centres[far];
            from_vertex = centre_vertices[far];
            i = far + 1;
        }
        true
    }

    pub fn stop(&mut self) {
        self.points.clear();
        self.next = 0;
    }

    /// Walks on for `seconds` at `speed` (m/s), turning at `turn_speed` (radians/s;
    /// 4 is the usual).
    pub fn update(&mut self, graph: &LevelGraph, seconds: f32, speed: f32, turn_speed: f32) {
        let mut distance = max_f32(0.0, seconds * speed);
        let prev_x = self.position[0];
        let prev_z = self.position[2];
        while distance > 0.0 && self.next < self.points.len() {
            let corner = self.points[self.next];
            let (dx, dz) = (corner[0] - self.position[0], corner[2] - self.position[2]);
            let left = (dx * dx + dz * dz).sqrt();
            // X-Ray's heading: the direction (-sin h, 0, cos h) is where it faces.
            if left > 1e-3 {
                let want = (-dx).atan2(dz);
                let turn = angle_difference(self.heading, want);
                let most = turn_speed * seconds;
                self.heading += clamp_f32(turn, -most, most);
            }
            if left <= distance {
                self.position[0] = corner[0];
                self.position[2] = corner[2];
                distance -= left;
                self.next += 1;
            } else {
                self.position[0] += dx / left * distance;
                self.position[2] += dz / left * distance;
                distance = 0.0;
            }
        }
        if self.next >= self.points.len() {
            self.stop();
        }
        // Skip 500k-vertex graph probe when stationary on an already-resolved vertex!
        let moved_xz =
            (self.position[0] - prev_x).abs() > 1e-6 || (self.position[2] - prev_z).abs() > 1e-6;
        if moved_xz || !graph.valid_vertex_id(self.vertex) {
            let v = vertex_under(graph, self.position[0], self.position[1], self.position[2]);
            if graph.valid_vertex_id(v) {
                self.vertex = v;
                self.position[1] = graph.plane_y(v, self.position[0], self.position[2]);
            }
        }
    }

    pub fn moving(&self) -> bool {
        self.next < self.points.len()
    }

    pub fn position(&self) -> &[f32; 3] {
        &self.position
    }

    pub fn heading(&self) -> f32 {
        self.heading
    }

    /// Returns its level vertex (`INVALID_VERTEX` off the graph).
    pub fn vertex(&self) -> u32 {
        self.vertex
    }

    /// Returns the corners of the way still to walk.
    pub fn corners_left(&self) -> usize {
        self.points.len() - self.next
    }

    /// Walks along the path while steering locally round nearby creatures and
    /// the player, clamped strictly to linked cells of `graph`.
    #[allow(clippy::too_many_arguments)]
    pub fn update_steered(
        &mut self,
        graph: &LevelGraph,
        seconds: f32,
        speed: f32,
        turn_speed: f32,
        self_id: u16,
        self_radius: f32,
        anchored: bool,
        obstacles: &[WalkerObstacle],
    ) {
        if anchored || seconds <= 0.0 {
            return;
        }
        let prev = self.position;
        let was_moving = self.moving();
        let goal = self.points.last().copied();
        self.update(graph, seconds, speed, turn_speed);
        let (sx, sz) = (self.position[0] - prev[0], self.position[2] - prev[2]);
        let step_len = (sx * sx + sz * sz).sqrt();
        let mut steer = [0.0f32; 2];
        for o in obstacles {
            if o.id == self_id || (o.pos[1] - prev[1]).abs() > 1.8 {
                continue;
            }
            let (dx, dz) = (self.position[0] - o.pos[0], self.position[2] - o.pos[2]);
            let min_sep = self_radius + o.radius + 0.12;
            let max_reach = min_sep + 0.85;
            let dist_sq = dx * dx + dz * dz;
            if dist_sq >= max_reach * max_reach {
                continue;
            }
            let dist = dist_sq.sqrt();
            if dist < min_sep {
                let (nx, nz) = if dist > 1e-4 {
                    (dx / dist, dz / dist)
                } else {
                    let a = f32::from(self_id) * 1.618;
                    (a.cos(), a.sin())
                };
                let push = (min_sep - dist).min(2.4 * seconds);
                steer[0] += nx * push;
                steer[1] += nz * push;
            }
            if was_moving && step_len > 1e-4 && dist > 1e-4 && dist < min_sep + 0.85 {
                let (fx, fz) = (sx / step_len, sz / step_len);
                let (tx, tz) = (-dx / dist, -dz / dist);
                let closing = fx * tx + fz * tz;
                if closing > 0.2 {
                    let (rx, rz) = (tz, -tx);
                    let side = if fx * rx + fz * rz < -0.25 { -1.0 } else { 1.0 };
                    let prox = 1.0 - ((dist - min_sep).max(0.0) / 0.85);
                    let lat = closing * prox * speed * seconds * 0.85;
                    steer[0] += rx * side * lat;
                    steer[1] += rz * side * lat;
                }
            }
            if o.anchored
                && dist < min_sep + 0.25
                && let Some(g) = goal
                && (g[0] - self.position[0]).hypot(g[2] - self.position[2]) <= 1.05
            {
                self.stop();
            }
        }
        if steer[0].abs() > 1e-5 || steer[1].abs() > 1e-5 {
            self.apply_steer_on_graph(graph, prev, was_moving, seconds, turn_speed, steer);
        }
    }

    fn apply_steer_on_graph(
        &mut self,
        graph: &LevelGraph,
        prev: [f32; 3],
        was_moving: bool,
        seconds: f32,
        turn_speed: f32,
        steer: [f32; 2],
    ) {
        if !graph.valid_vertex_id(self.vertex) {
            return;
        }
        let (bx, bz) = (self.position[0], self.position[2]);
        for (tx, tz) in [
            (bx + steer[0], bz + steer[1]),
            (bx + steer[0], bz),
            (bx, bz + steer[1]),
        ] {
            let v = vertex_under(graph, tx, self.position[1], tz);
            if graph.valid_vertex_id(v) && adjacent(graph, self.vertex, v) {
                let ny = graph.plane_y(v, tx, tz);
                if (ny - self.position[1]).abs() <= MAX_STEP {
                    self.vertex = v;
                    self.position = [tx, ny, tz];
                    break;
                }
            }
        }
        let (mx, mz) = (self.position[0] - prev[0], self.position[2] - prev[2]);
        if was_moving && mx * mx + mz * mz > 1e-5 {
            let want = (-mx).atan2(mz);
            let turn = angle_difference(self.heading, want);
            let most = turn_speed * seconds;
            self.heading += clamp_f32(turn, -most, most);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The walker's part of the C++ tests' `TestAiGraphs`: 3 x 3 cells of a metre,
    /// with the middle one a hole. Straight lines only over linked cells, round the
    /// hole, to the point.
    #[test]
    fn walking() {
        let level = LevelGraph::read(&crate::ai_graph::tests::level_file()).unwrap();
        let (a, b, from, to) = (
            [0.0f32, 0.0, 0.0],
            [0.0f32, 0.0, 2.0],
            [1.0f32, 0.0, 0.0],
            [1.0f32, 0.0, 2.0],
        );
        assert!(LevelWalker::straight(&level, 0, &a, &b));
        assert!(
            !LevelWalker::straight(&level, 3, &from, &to)
                && !LevelWalker::straight(&level, INVALID_VERTEX, &a, &b)
        );
        // A way round the hole, with corners.
        let mut walker = LevelWalker::default();
        walker.place(&level, &from, 0.0);
        assert!(
            walker.vertex() == 3
                && walker.go_to(&level, INVALID_VERTEX, &to, 60000)
                && walker.moving()
                && walker.corners_left() >= 2
        );
        // It gets there, facing the way it last went.
        for _ in 0..100 {
            if !walker.moving() {
                break;
            }
            walker.update(&level, 0.1, 1.0, 4.0);
        }
        let at = walker.position();
        assert!(
            !walker.moving()
                && (at[0] - 1.0).abs() < 1e-3
                && (at[2] - 2.0).abs() < 1e-3
                && walker.vertex() == 5
        );
        assert!((walker.heading().abs() - std::f32::consts::FRAC_PI_2).abs() < 0.05);
        // A target where it stands.
        assert!(walker.go_to(&level, 5, &[1.0, 0.0, 2.0], 60000) && walker.corners_left() == 1);
        walker.stop();
        assert!(!walker.moving() && walker.corners_left() == 0);
    }

    #[test]
    fn walkers_steer_round_each_other_and_stay_on_the_graph() {
        let level = LevelGraph::read(&crate::ai_graph::tests::level_file()).unwrap();
        let mut a = LevelWalker::default();
        let mut b = LevelWalker::default();
        a.place(&level, &[0.0, 0.0, 0.0], 0.0);
        b.place(&level, &[0.0, 0.0, 2.0], std::f32::consts::PI);
        assert!(a.go_to(&level, INVALID_VERTEX, &[0.0, 0.0, 2.0], 60000));
        assert!(b.go_to(&level, INVALID_VERTEX, &[0.0, 0.0, 0.0], 60000));
        for _ in 0..50 {
            let obs = [
                WalkerObstacle {
                    id: 1,
                    pos: *a.position(),
                    radius: 0.3,
                    anchored: false,
                },
                WalkerObstacle {
                    id: 2,
                    pos: *b.position(),
                    radius: 0.3,
                    anchored: false,
                },
            ];
            a.update_steered(&level, 0.05, 1.2, 4.0, 1, 0.3, false, &obs);
            b.update_steered(&level, 0.05, 1.2, 4.0, 2, 0.3, false, &obs);
            assert!(level.valid_vertex_id(a.vertex()) && level.valid_vertex_id(b.vertex()));
        }
        assert!((a.position()[2] - 2.0).abs() < 0.35);
        assert!((b.position()[2] - 0.0).abs() < 0.35);
    }
}
