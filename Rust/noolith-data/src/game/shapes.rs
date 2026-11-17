//! A space restrictor's shapes and its inside test. The port of
//! `Converter/NoolithData/include/NoolithData/Game/Shapes.h` (OpenXRay xrGame:
//! `CSpaceRestrictor::prepare` and `prepared_inside`).
//!
//! They are the spheres and boxes of its spawn data, placed by the object's
//! position and angles, and the test is whether a small sphere (a point with a
//! tolerance) touches any of them. Trigger zones, no-weapon zones, teleports
//! and the like are tested this way.

#[derive(Clone, Copy, Debug, Default)]
struct Sphere {
    center: [f32; 3],
    radius: f32,
}

/// `Fmatrix::transform_tiny`: v.x * i + v.y * j + v.z * k + c.
fn transform(m: &[[f32; 3]; 4], v: &[f32; 3]) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    for a in 0..3 {
        out[a] = v[0] * m[0][a] + v[1] * m[1][a] + v[2] * m[2][a] + m[3][a];
    }
    out
}

#[derive(Clone, Debug)]
pub struct RestrictorShapes {
    rows: [[f32; 3]; 4],
    spheres: Vec<Sphere>,
    /// A box's six planes, with their normals pointing out.
    boxes: Vec<[[f32; 4]; 6]>,
}

impl Default for RestrictorShapes {
    fn default() -> Self {
        RestrictorShapes {
            rows: [
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 0.0],
            ],
            spheres: Vec::new(),
            boxes: Vec::new(),
        }
    }
}

impl RestrictorShapes {
    /// Sets the object's transform: `XFORM().setXYZ(angles)` at `position`.
    pub fn set_transform(&mut self, position: &[f32; 3], angles: &[f32; 3]) {
        // `Fmatrix::setXYZ(x, y, z)` is `setHPB(y, x, z)`.
        let (h, p, b) = (angles[1], angles[0], angles[2]);
        let (sh, ch, sp, cp, sb, cb) = (h.sin(), h.cos(), p.sin(), p.cos(), b.sin(), b.cos());
        let (cc, cs, sc, ss) = (ch * cb, ch * sb, sh * cb, sh * sb);
        self.rows[0] = [cc - sp * ss, -cp * sb, sp * cs + sc];
        self.rows[1] = [sp * sc + cs, cp * cb, ss - sp * cc];
        self.rows[2] = [-cp * sh, sp, cp * ch];
        self.rows[3] = *position;
    }

    pub fn clear(&mut self) {
        self.spheres.clear();
        self.boxes.clear();
    }

    /// Adds a sphere of the spawn data, with its centre in the object's space.
    pub fn add_sphere(&mut self, center: &[f32; 3], radius: f32) {
        self.spheres.push(Sphere {
            center: transform(&self.rows, center),
            radius,
        });
    }

    /// Adds a box of the spawn data: the matrix (rows i, j, k, c) that places the
    /// unit cube in the object's space.
    pub fn add_box(&mut self, matrix: &[f32; 12]) {
        let box_rows = [
            [matrix[0], matrix[1], matrix[2]],
            [matrix[3], matrix[4], matrix[5]],
            [matrix[6], matrix[7], matrix[8]],
            [matrix[9], matrix[10], matrix[11]],
        ];
        const CORNERS: [[f32; 3]; 8] = [
            [-0.5, -0.5, -0.5],
            [-0.5, -0.5, 0.5],
            [-0.5, 0.5, 0.5],
            [-0.5, 0.5, -0.5],
            [0.5, 0.5, 0.5],
            [0.5, 0.5, -0.5],
            [0.5, -0.5, 0.5],
            [0.5, -0.5, -0.5],
        ];
        let b = CORNERS.map(|corner| transform(&self.rows, &transform(&box_rows, &corner)));
        // The six faces, with their normals pointing out (the corners each plane is
        // built from, as X-Ray's are).
        const FACES: [[usize; 3]; 6] = [
            [0, 3, 5],
            [1, 2, 3],
            [6, 5, 4],
            [4, 2, 1],
            [3, 2, 4],
            [1, 0, 6],
        ];
        let mut made = [[0.0f32; 4]; 6];
        for (f, face) in FACES.iter().enumerate() {
            let (v1, v2, v3) = (b[face[0]], b[face[1]], b[face[2]]);
            let t1 = [v1[0] - v2[0], v1[1] - v2[1], v1[2] - v2[2]];
            let t2 = [v1[0] - v3[0], v1[1] - v3[1], v1[2] - v3[2]];
            let mut n = [
                t1[1] * t2[2] - t1[2] * t2[1],
                t1[2] * t2[0] - t1[0] * t2[2],
                t1[0] * t2[1] - t1[1] * t2[0],
            ];
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if length > 0.0 {
                for c in &mut n {
                    *c /= length;
                }
            }
            made[f] = [
                n[0],
                n[1],
                n[2],
                -(n[0] * v1[0] + n[1] * v1[1] + n[2] * v1[2]),
            ];
        }
        self.boxes.push(made);
    }

    /// `prepared_inside`: returns whether the sphere at `point` touches one of the
    /// shapes. The usual `radius` is 0.001.
    pub fn inside(&self, point: &[f32; 3], radius: f32) -> bool {
        for s in &self.spheres {
            let (dx, dy, dz) = (
                point[0] - s.center[0],
                point[1] - s.center[1],
                point[2] - s.center[2],
            );
            let reach = s.radius + radius;
            if dx * dx + dy * dy + dz * dz <= reach * reach {
                return true;
            }
        }
        // Not "at most the radius": a distance that is not a number is inside.
        self.boxes.iter().any(|planes| {
            !planes.iter().any(|plane| {
                plane[0] * point[0] + plane[1] * point[1] + plane[2] * point[2] + plane[3] > radius
            })
        })
    }

    pub fn is_empty(&self) -> bool {
        self.spheres.is_empty() && self.boxes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The C++ tests' `TestRestrictorShapes`.
    #[test]
    fn restrictor_shapes() {
        let mut shapes = RestrictorShapes::default();
        assert!(shapes.is_empty() && !shapes.inside(&[0.0; 3], 0.001));
        // A quarter turn about the vertical.
        shapes.set_transform(
            &[100.0, 0.0, 50.0],
            &[0.0, std::f32::consts::FRAC_PI_2, 0.0],
        );
        shapes.add_sphere(&[0.0, 10.0, 0.0], 2.0);
        // A box 10 long (its own x), 2 high and 4 deep, 20 along the object's x from
        // it.
        shapes.add_box(&[10.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 4.0, 20.0, 0.0, 0.0]);
        // A point is inside a sphere within its radius, and a tolerance reaches a shape
        // from outside.
        let (in_sphere, out_sphere) = ([101.0f32, 10.5, 50.0], [103.0f32, 10.0, 50.0]);
        assert!(shapes.inside(&in_sphere, 0.001) && !shapes.inside(&out_sphere, 0.001));
        assert!(shapes.inside(&out_sphere, 1.1));
        // The quarter turn carries the object's x onto the world's z or -z, so the box
        // is 20 away along z, and long along z. It turns with its object: long where it
        // points, and narrow across.
        let positive = shapes.inside(&[100.0, 0.0, 70.0], 0.001);
        let sign = if positive { 1.0 } else { -1.0 };
        let along = [100.0f32, 0.5, 50.0 + sign * 24.5];
        let across = [104.5f32, 0.5, 50.0 + sign * 20.0];
        assert!(shapes.inside(&along, 0.001) && !shapes.inside(&across, 0.001));
        // A point above a box is outside it.
        assert!(!shapes.inside(&[along[0], 1.5, along[2]], 0.001));
        shapes.clear();
        assert!(shapes.is_empty());
    }
}
