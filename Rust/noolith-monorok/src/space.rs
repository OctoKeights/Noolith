//! From the converted data's space and X-Ray's space to Monorok's.
//!
//! The converter writes Unreal space: centimetres, X forward, Y right and Z
//! up, left-handed as X-Ray is. Monorok's is metres, X right, Y up and -Z
//! forward, right-handed (`monorok-core` `MATH-002`): X-Ray's axes with Z
//! turned round. That is a mirror, so triangles wind the other way round and
//! tangents' signs turn over. The core's game state, such as the weather, is
//! in X-Ray's own space: x right, y up, z forward, in metres.
//!
//! All conversions between Unreal/X-Ray space and Monorok space live here
//! alone (`CLAUDE.md`).

use monorok::core::{Mat4, Quat, Vec3};
use monorok::ecs::Transform;
use monorok::physics::Mat3;
use noolith_data::anm::CameraPose;
use noolith_data::level_spawn::{xray_angles_to_unreal, xray_rotations_to_unreal};

/// Intrinsic `Y -> X -> Z` Euler rotation (`yaw` around `+Y`, `pitch` around `+X`, `roll` around `+Z`).
#[must_use]
pub fn quat_from_euler_yxz(yaw: f32, pitch: f32, roll: f32) -> Quat {
    let qy = Quat::from_axis_angle(Vec3::Y, yaw);
    let qx = Quat::from_axis_angle(Vec3::X, pitch);
    let qz = Quat::from_axis_angle(Vec3::Z, roll);
    (qy * qx * qz).normalize()
}

/// Converts a right-handed orthonormal basis `(right, up, back)` into a unit [`Quat`].
#[must_use]
pub fn quat_from_basis(right: Vec3, up: Vec3, back: Vec3) -> Quat {
    let m00 = right.x;
    let m01 = up.x;
    let m02 = back.x;
    let m10 = right.y;
    let m11 = up.y;
    let m12 = back.y;
    let m20 = right.z;
    let m21 = up.z;
    let m22 = back.z;

    let trace = m00 + m11 + m22;
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        Quat::new((m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s)
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        Quat::new(0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s)
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        Quat::new((m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s)
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        Quat::new((m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s)
    };
    q.normalize()
}

/// Transforms a local `point` by `transform` (`position + rotation * (scale * point)`).
#[must_use]
pub fn transform_point(transform: &Transform, point: Vec3) -> Vec3 {
    transform.position + transform.rotation * transform.scale.component_mul(point)
}

/// Builds a [`Transform`] at `position` whose `-Z` forward axis points along `forward`.
#[must_use]
pub fn transform_looking_to(position: Vec3, forward: Vec3, up_hint: Vec3) -> Transform {
    let fwd = forward.normalize_or_zero();
    if fwd == Vec3::ZERO {
        return Transform::from_position(position);
    }
    let back = -fwd;
    let mut right = up_hint.cross(back).normalize_or_zero();
    if right == Vec3::ZERO {
        let fallback = if back.y.abs() < 0.99 {
            Vec3::Y
        } else {
            Vec3::X
        };
        right = fallback.cross(back).normalize_or_zero();
    }
    let up = back.cross(right).normalize_or_zero();
    Transform {
        position,
        rotation: quat_from_basis(right, up, back),
        scale: Vec3::ONE,
    }
}

/// Builds a [`Transform`] at `eye` looking toward `target`.
#[must_use]
pub fn transform_looking_at(eye: Vec3, target: Vec3, up_hint: Vec3) -> Transform {
    transform_looking_to(eye, target - eye, up_hint)
}

/// A direction, from Unreal space to Monorok's.
#[must_use]
pub fn direction(unreal: [f32; 3]) -> Vec3 {
    Vec3::new(unreal[1], unreal[2], -unreal[0])
}

/// A direction, from X-Ray's space to Monorok's.
#[must_use]
pub fn xray_direction(xray: [f32; 3]) -> Vec3 {
    Vec3::new(xray[0], xray[1], -xray[2])
}

/// A direction in Monorok's space back in X-Ray's.
#[must_use]
pub fn to_xray_direction(monorok: Vec3) -> [f32; 3] {
    [monorok.x, monorok.y, -monorok.z]
}

/// A position in X-Ray's space (metres) in Monorok's (metres).
#[must_use]
pub fn from_xray_position(xray: [f32; 3]) -> Vec3 {
    Vec3::new(xray[0], xray[1], -xray[2])
}

/// A position in Monorok's space back in X-Ray's (both metres).
#[must_use]
pub fn xray_position(monorok: Vec3) -> [f32; 3] {
    [monorok.x, monorok.y, -monorok.z]
}

/// X-Ray's position (metres) and heading, pitch and bank (degrees) in front
/// of a parent, as the transform from it (`HudOffset`).
#[must_use]
pub fn xray_hud_offset(position: [f32; 3], orientation_deg: [f32; 3]) -> Transform {
    // Fmatrix::setXYZ(x, y, z) is setHPB(y, x, z): the angles go in as pitch,
    // heading, bank.
    let [heading, pitch, bank] = orientation_deg.map(f32::to_radians);
    instance(&xray_angles_to_unreal(&[pitch, heading, bank], &position))
}

/// X-Ray's aim offset (`aim_hud_offset_pos` in metres, `aim_hud_offset_rot`
/// in radians) as a Monorok transform.
#[must_use]
pub fn xray_aim_offset(position: [f32; 3], rotation_rad: [f32; 3]) -> Transform {
    instance(&xray_rotations_to_unreal(&rotation_rad, &position))
}

/// A move in X-Ray's space along the axes of a view looking `view`'s way
/// (X-Ray's camera: i to the right, level; j up; k ahead), as Monorok's view
/// has them: x right, y up, ahead along -z.
#[must_use]
pub fn xray_view_offset(view: [f32; 3], offset: [f32; 3]) -> Vec3 {
    let ahead = Vec3::new(view[0], view[1], view[2]);
    let mut right = Vec3::Y.cross(ahead).normalize_or_zero();
    if right == Vec3::ZERO {
        right = Vec3::X;
    }
    let up = ahead.cross(right);
    let offset = Vec3::new(offset[0], offset[1], offset[2]);
    Vec3::new(offset.dot(right), offset.dot(up), -offset.dot(ahead))
}

/// A view from a place in X-Ray's space (metres), turned `yaw` degrees to
/// the right of looking along its z and `pitch` degrees up.
#[must_use]
pub fn xray_view(position: [f32; 3], yaw: f32, pitch: f32) -> Transform {
    Transform {
        position: from_xray_position(position),
        rotation: quat_from_euler_yxz(-yaw.to_radians(), pitch.to_radians(), 0.0),
        scale: Vec3::ONE,
    }
}

/// Converts a Monorok camera transform and vertical FOV (degrees) into X-Ray's
/// [`CameraPose`] (`SCamEffectorInfo`).
#[must_use]
pub fn to_xray_camera(view: &Transform, fov_deg: f32) -> CameraPose {
    CameraPose {
        position: xray_position(view.position),
        right: to_xray_direction(view.right()),
        up: to_xray_direction(view.up()),
        forward: to_xray_direction(view.forward()),
        fov: fov_deg,
    }
}

/// Converts an X-Ray [`CameraPose`] back into a Monorok camera transform and
/// vertical FOV (degrees), preserving pitch, yaw, and roll/bank.
#[must_use]
pub fn from_xray_camera(pose: &CameraPose) -> (Transform, f32) {
    let mut back = (-xray_direction(pose.forward)).normalize_or_zero();
    if back == Vec3::ZERO {
        back = Vec3::Z;
    }
    let mut raw_up = xray_direction(pose.up).normalize_or_zero();
    if raw_up == Vec3::ZERO {
        raw_up = Vec3::Y;
    }
    let mut right = raw_up.cross(back).normalize_or_zero();
    if right == Vec3::ZERO {
        right = xray_direction(pose.right).normalize_or_zero();
    }
    if right == Vec3::ZERO {
        right = Vec3::X;
    }
    let mut up = back.cross(right).normalize_or_zero();
    if up == Vec3::ZERO {
        up = Vec3::Y;
    }
    (
        Transform {
            position: from_xray_position(pose.position),
            rotation: quat_from_basis(right, up, back),
            scale: Vec3::ONE,
        },
        pose.fov,
    )
}

/// A rotation `(x, y, z, w)`, from Unreal space to Monorok's: what turns a
/// direction in Monorok's space as the rotation turns it in Unreal's. The two
/// spaces are mirror images, so the rotation's axis is mirrored and turned
/// round.
#[must_use]
pub fn rotation(unreal: [f32; 4]) -> Quat {
    let axis = direction([unreal[0], unreal[1], unreal[2]]);
    Quat::new(-axis.x, -axis.y, -axis.z, unreal[3]).normalize()
}

/// A position, from Unreal space (cm) to Monorok's (m).
#[must_use]
pub fn position(unreal: [f32; 3]) -> Vec3 {
    direction(unreal) / 100.0
}

/// A position in Monorok's space (m) back in Unreal's (cm).
#[must_use]
pub fn unreal_position(monorok: Vec3) -> [f32; 3] {
    [-monorok.z * 100.0, monorok.x * 100.0, monorok.y * 100.0]
}

/// A tangent with its bitangent's sign in `w`.
#[must_use]
pub fn tangent(unreal: [f32; 4]) -> [f32; 4] {
    let axis = direction([unreal[0], unreal[1], unreal[2]]);
    [axis.x, axis.y, axis.z, -unreal[3]]
}

/// Unreal's axes as Monorok's directions.
fn axes() -> Mat3 {
    Mat3 {
        cols: [
            direction([1.0, 0.0, 0.0]),
            direction([0.0, 1.0, 0.0]),
            direction([0.0, 0.0, 1.0]),
        ],
    }
}

fn mat3_det(m: &Mat3) -> f32 {
    m.cols[0].dot(m.cols[1].cross(m.cols[2]))
}

/// Decomposes a 3x3 linear matrix and translation into a [`Transform`].
#[must_use]
pub fn transform_from_linear_translation(linear: Mat3, position: Vec3) -> Transform {
    let mut sx = linear.cols[0].length();
    let sy = linear.cols[1].length();
    let sz = linear.cols[2].length();
    if mat3_det(&linear) < 0.0 {
        sx = -sx;
    }
    let rx = if sx.abs() > 1e-6 {
        linear.cols[0] / sx
    } else {
        Vec3::X
    };
    let ry = if sy > 1e-6 {
        linear.cols[1] / sy
    } else {
        Vec3::Y
    };
    let rz = if sz > 1e-6 {
        linear.cols[2] / sz
    } else {
        Vec3::Z
    };
    Transform {
        position,
        rotation: quat_from_basis(rx, ry, rz),
        scale: Vec3::new(sx, sy, sz),
    }
}

/// A tree's or prop's transform, from `level.json`'s 3x4 in Unreal space: the
/// X, Y and Z axes, then the translation.
#[must_use]
pub fn instance(matrix: &[f32; 12]) -> Transform {
    let row = |i: usize| Vec3::new(matrix[i * 3], matrix[i * 3 + 1], matrix[i * 3 + 2]);
    let u = Mat3 {
        cols: [row(0), row(1), row(2)],
    };
    let a = axes();
    let linear = a.mul_mat3(u).mul_mat3(a.transpose());
    let translation = position([matrix[9], matrix[10], matrix[11]]);
    transform_from_linear_translation(linear, translation)
}

/// Inverts a rigid or uniformly/non-uniformly scaled [`Transform`].
#[must_use]
pub fn invert_transform(transform: &Transform) -> Transform {
    let inv_scale = Vec3::new(
        if transform.scale.x.abs() > 1e-6 {
            1.0 / transform.scale.x
        } else {
            1.0
        },
        if transform.scale.y.abs() > 1e-6 {
            1.0 / transform.scale.y
        } else {
            1.0
        },
        if transform.scale.z.abs() > 1e-6 {
            1.0 / transform.scale.z
        } else {
            1.0
        },
    );
    let inv_rot = transform.rotation.conjugate().normalize();
    let unrotated = inv_rot * (-transform.position);
    Transform {
        position: unrotated.component_mul(inv_scale),
        rotation: inv_rot,
        scale: inv_scale,
    }
}

/// A Monorok world transform back as X-Ray's row-major 4x4 `Fmatrix` (rows `i`,
/// `j`, `k` and `c`, in metres), preserving scale as well as rotation
/// (`ANoolithParticles::XrayTransform`).
#[must_use]
pub fn to_xray_matrix(transform: &Transform) -> [f32; 16] {
    let m: Mat4 = transform.to_matrix();
    let x_axis = Vec3::new(m.cols[0][0], m.cols[0][1], m.cols[0][2]);
    let y_axis = Vec3::new(m.cols[1][0], m.cols[1][1], m.cols[1][2]);
    let z_axis = Vec3::new(m.cols[2][0], m.cols[2][1], m.cols[2][2]);
    let trans = Vec3::new(m.cols[3][0], m.cols[3][1], m.cols[3][2]);
    let i = to_xray_direction(x_axis);
    let j = to_xray_direction(y_axis);
    let k = to_xray_direction(-z_axis);
    let c = xray_position(trans);
    [
        i[0], i[1], i[2], 0.0, //
        j[0], j[1], j[2], 0.0, //
        k[0], k[1], k[2], 0.0, //
        c[0], c[1], c[2], 1.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn unreal_axes_in_monorok() {
        assert_eq!(direction([1.0, 0.0, 0.0]), Vec3::NEG_Z);
        assert_eq!(direction([0.0, 1.0, 0.0]), Vec3::X);
        assert_eq!(direction([0.0, 0.0, 1.0]), Vec3::Y);
        assert_eq!(position([100.0, 200.0, 300.0]), Vec3::new(2.0, 3.0, -1.0));
        assert_eq!(
            unreal_position(Vec3::new(2.0, 3.0, -1.0)),
            [100.0, 200.0, 300.0]
        );
    }

    #[test]
    fn xray_axes_in_monorok() {
        for xray in [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.3, -0.8, 0.5],
        ] {
            let unreal = [xray[2], xray[0], xray[1]];
            assert_eq!(xray_direction(xray), direction(unreal));
            assert_eq!(
                from_xray_position(xray),
                position(unreal.map(|v| v * 100.0))
            );
            assert_eq!(to_xray_direction(xray_direction(xray)), xray);
            assert_eq!(xray_position(from_xray_position(xray)), xray);
        }
        assert_eq!(xray_direction([0.0, 0.0, 1.0]), Vec3::NEG_Z);
    }

    #[test]
    fn a_view_looks_where_its_turned() {
        let ahead = xray_view([1.0, 2.0, 3.0], 0.0, 0.0);
        assert_eq!(ahead.position, Vec3::new(1.0, 2.0, -3.0));
        assert!(near(ahead.forward(), xray_direction([0.0, 0.0, 1.0])));
        let right = xray_view([0.0; 3], 90.0, 0.0);
        assert!(near(right.forward(), xray_direction([1.0, 0.0, 0.0])));
        let up = xray_view([0.0; 3], 0.0, 90.0);
        assert!(near(up.forward(), Vec3::Y));
    }

    #[test]
    fn view_offsets_follow_the_camera_axes() {
        assert!(near(
            xray_view_offset([0.0, 0.0, 1.0], [1.0, 2.0, 3.0]),
            Vec3::new(1.0, 2.0, -3.0)
        ));
    }

    #[test]
    fn rotations_turn_the_same_things_the_same_way() {
        let turns = [
            [0.0, 0.0, 0.70710677, 0.70710677],
            [0.5, 0.5, 0.5, 0.5],
            [0.1825742, 0.3651484, 0.5477226, 0.7302967],
            [0.0, 0.0, 0.0, 1.0],
        ];
        for turn in turns {
            let unreal = Quat::new(turn[0], turn[1], turn[2], turn[3]).normalize();
            for vector in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.3, -0.8, 0.5]] {
                let v = Vec3::new(vector[0], vector[1], vector[2]);
                let turned_v = unreal * v;
                let turned = [turned_v.x, turned_v.y, turned_v.z];
                assert!(near(rotation(turn) * direction(vector), direction(turned)));
            }
        }
    }

    #[test]
    fn a_tree_stands_where_unreal_puts_it() {
        let matrix = [
            0.0, 2.0, 0.0, -2.0, 0.0, 0.0, 0.0, 0.0, 2.0, 1000.0, -500.0, 250.0,
        ];
        let transform = instance(&matrix);
        for point in [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [30.0, -40.0, 50.0]] {
            let moved = [0, 1, 2].map(|j| {
                point[0] * matrix[j]
                    + point[1] * matrix[3 + j]
                    + point[2] * matrix[6 + j]
                    + matrix[9 + j]
            });
            assert!(near(
                transform_point(&transform, position(point)),
                position(moved)
            ));
        }
    }

    #[test]
    fn bitangents_point_the_same_way() {
        let (normal, axis, sign) = ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], 1.0f32);
        let unreal = Vec3::new(normal[0], normal[1], normal[2])
            .cross(Vec3::new(axis[0], axis[1], axis[2]))
            * sign;
        let mono = tangent([axis[0], axis[1], axis[2], sign]);
        let bitangent = direction(normal).cross(Vec3::new(mono[0], mono[1], mono[2])) * mono[3];
        assert!(near(bitangent, direction([unreal.x, unreal.y, unreal.z])));
    }

    #[test]
    fn xray_matrix_round_trips_through_monorok_transform() {
        let xray =
            noolith_data::level_spawn::xray_angles_to_unreal(&[0.3, -0.7, 0.2], &[4.0, 5.0, -6.0]);
        let mono = instance(&xray);
        let back = noolith_data::level_spawn::xray_matrix_to_unreal(&to_xray_matrix(&mono));
        for (a, b) in xray.iter().zip(back.iter()) {
            assert!((a - b).abs() < 1e-3, "{xray:?} != {back:?}");
        }
    }

    #[test]
    fn camera_pose_round_trips_with_pitch_yaw_and_roll() {
        let original = Transform {
            position: Vec3::new(3.0, 1.7, -8.5),
            rotation: quat_from_euler_yxz(-0.6, 0.25, 0.35),
            scale: Vec3::ONE,
        };
        let pose = to_xray_camera(&original, 55.0);
        let (round, fov) = from_xray_camera(&pose);
        assert!(near(round.position, original.position));
        assert!(near(round.forward(), original.forward()));
        assert!(near(round.up(), original.up()));
        assert!(near(round.right(), original.right()));
        assert_eq!(fov, 55.0);
    }
}
