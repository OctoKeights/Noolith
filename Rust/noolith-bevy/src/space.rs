//! From the converted data's space to Bevy's.
//!
//! The converter writes Unreal space: centimetres, X forward, Y right and Z
//! up, left-handed as X-Ray is. Bevy's is metres, X right, Y up and -Z
//! forward, right-handed: X-Ray's axes with Z turned round. That is a mirror,
//! so triangles wind the other way round and tangents' signs turn over. The
//! core's game state, such as the weather, is in X-Ray's own space: x right,
//! y up, z forward, in metres.

use bevy::math::{EulerRot, Mat3, Mat4, Quat, Vec3};
use bevy::prelude::{GlobalTransform, Transform};
use noolith_data::anm::CameraPose;
use noolith_data::level_spawn::{xray_angles_to_unreal, xray_rotations_to_unreal};

/// A direction, from Unreal space to Bevy's.
pub fn direction(unreal: [f32; 3]) -> Vec3 {
    Vec3::new(unreal[1], unreal[2], -unreal[0])
}

/// A direction, from X-Ray's space to Bevy's.
pub fn xray_direction(xray: [f32; 3]) -> Vec3 {
    Vec3::new(xray[0], xray[1], -xray[2])
}

/// A direction in Bevy's space back in X-Ray's.
pub fn to_xray_direction(bevy: Vec3) -> [f32; 3] {
    [bevy.x, bevy.y, -bevy.z]
}

/// A position in X-Ray's space (metres) in Bevy's (metres).
pub fn from_xray_position(xray: [f32; 3]) -> Vec3 {
    Vec3::new(xray[0], xray[1], -xray[2])
}

/// A position in Bevy's space back in X-Ray's (both metres).
pub fn xray_position(bevy: Vec3) -> [f32; 3] {
    [bevy.x, bevy.y, -bevy.z]
}

/// X-Ray's position (metres) and heading, pitch and bank (degrees) in front
/// of a parent, as the transform from it (`HudOffset`).
pub fn xray_hud_offset(position: [f32; 3], orientation_deg: [f32; 3]) -> Transform {
    // Fmatrix::setXYZ(x, y, z) is setHPB(y, x, z): the angles go in as pitch,
    // heading, bank.
    let [heading, pitch, bank] = orientation_deg.map(f32::to_radians);
    instance(&xray_angles_to_unreal(&[pitch, heading, bank], &position))
}

/// X-Ray's aim offset (`aim_hud_offset_pos` in metres, `aim_hud_offset_rot`
/// in radians) as a Bevy transform.
pub fn xray_aim_offset(position: [f32; 3], rotation_rad: [f32; 3]) -> Transform {
    instance(&xray_rotations_to_unreal(&rotation_rad, &position))
}

/// A move in X-Ray's space along the axes of a view looking `view`'s way
/// (X-Ray's camera: i to the right, level; j up; k ahead), as Bevy's view
/// has them: x right, y up, ahead along -z.
pub fn xray_view_offset(view: [f32; 3], offset: [f32; 3]) -> Vec3 {
    let ahead = Vec3::from_array(view);
    let right = Vec3::Y.cross(ahead).try_normalize().unwrap_or(Vec3::X);
    let up = ahead.cross(right);
    let offset = Vec3::from_array(offset);
    Vec3::new(offset.dot(right), offset.dot(up), -offset.dot(ahead))
}

/// A view from a place in X-Ray's space (metres), turned `yaw` degrees to
/// the right of looking along its z and `pitch` degrees up.
pub fn xray_view(position: [f32; 3], yaw: f32, pitch: f32) -> Transform {
    let rotation = Quat::from_euler(EulerRot::YXZ, -yaw.to_radians(), pitch.to_radians(), 0.0);
    Transform::from_translation(from_xray_position(position)).with_rotation(rotation)
}

/// Converts a Bevy camera transform and vertical FOV (degrees) into X-Ray's
/// [`CameraPose`] (`SCamEffectorInfo`).
pub fn to_xray_camera(view: &Transform, fov_deg: f32) -> CameraPose {
    CameraPose {
        position: xray_position(view.translation),
        right: to_xray_direction(*view.right()),
        up: to_xray_direction(*view.up()),
        forward: to_xray_direction(*view.forward()),
        fov: fov_deg,
    }
}

/// Converts an X-Ray [`CameraPose`] back into a Bevy camera transform and
/// vertical FOV (degrees), preserving pitch, yaw, and roll/bank.
pub fn from_xray_camera(pose: &CameraPose) -> (Transform, f32) {
    let back = (-xray_direction(pose.forward))
        .try_normalize()
        .unwrap_or(Vec3::Z);
    let raw_up = xray_direction(pose.up).try_normalize().unwrap_or(Vec3::Y);
    let right = raw_up
        .cross(back)
        .try_normalize()
        .or_else(|| xray_direction(pose.right).try_normalize())
        .unwrap_or(Vec3::X);
    let up = back.cross(right).try_normalize().unwrap_or(Vec3::Y);
    let rotation = Quat::from_mat3(&Mat3::from_cols(right, up, back)).normalize();
    (
        Transform::from_translation(from_xray_position(pose.position)).with_rotation(rotation),
        pose.fov,
    )
}

/// A rotation (x, y, z, w), from Unreal space to Bevy's: what turns a
/// direction in Bevy's space as the rotation turns it in Unreal's. The two
/// spaces are mirror images, so the rotation's axis is mirrored and turned
/// round.
pub fn rotation(unreal: [f32; 4]) -> Quat {
    let axis = direction([unreal[0], unreal[1], unreal[2]]);
    Quat::from_xyzw(-axis.x, -axis.y, -axis.z, unreal[3]).normalize()
}

/// A position, from Unreal space (cm) to Bevy's (m).
pub fn position(unreal: [f32; 3]) -> Vec3 {
    direction(unreal) / 100.0
}

/// A position in Bevy's space (m) back in Unreal's (cm).
pub fn unreal_position(bevy: Vec3) -> [f32; 3] {
    [-bevy.z * 100.0, bevy.x * 100.0, bevy.y * 100.0]
}

/// A tangent with its bitangent's sign in w.
pub fn tangent(unreal: [f32; 4]) -> [f32; 4] {
    let axis = direction([unreal[0], unreal[1], unreal[2]]);
    [axis.x, axis.y, axis.z, -unreal[3]]
}

/// Unreal's axes as Bevy's directions.
fn axes() -> Mat3 {
    Mat3::from_cols(
        direction([1.0, 0.0, 0.0]),
        direction([0.0, 1.0, 0.0]),
        direction([0.0, 0.0, 1.0]),
    )
}

/// A tree's transform, from level.json's 3x4 in Unreal space: the X, Y and Z
/// axes, then the translation.
pub fn instance(matrix: &[f32; 12]) -> Transform {
    let row = |i: usize| Vec3::new(matrix[i * 3], matrix[i * 3 + 1], matrix[i * 3 + 2]);
    let linear = axes() * Mat3::from_cols(row(0), row(1), row(2)) * axes().transpose();
    let translation = position([matrix[9], matrix[10], matrix[11]]);
    Transform::from_matrix(Mat4::from_cols(
        linear.x_axis.extend(0.0),
        linear.y_axis.extend(0.0),
        linear.z_axis.extend(0.0),
        translation.extend(1.0),
    ))
}

/// A Bevy world transform back as X-Ray's row-major 4x4 `Fmatrix` (rows `i`,
/// `j`, `k` and `c`, in metres), preserving scale as well as rotation
/// (`ANoolithParticles::XrayTransform`).
pub fn to_xray_matrix(transform: &GlobalTransform) -> [f32; 16] {
    let affine = transform.affine();
    let i = to_xray_direction(affine.matrix3.x_axis.into());
    let j = to_xray_direction(affine.matrix3.y_axis.into());
    let k = to_xray_direction((-affine.matrix3.z_axis).into());
    let c = xray_position(affine.translation.into());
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
    fn unreal_axes_in_bevy() {
        // Unreal's forward is Bevy's -Z, its right Bevy's X, and its up Bevy's Y.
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
    fn xray_axes_in_bevy() {
        // X-Ray's (x, y, z) is Unreal's (z, x, y): the same way in Bevy.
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
        assert_eq!(ahead.translation, Vec3::new(1.0, 2.0, -3.0));
        assert!(near(*ahead.forward(), xray_direction([0.0, 0.0, 1.0])));
        let right = xray_view([0.0; 3], 90.0, 0.0);
        assert!(near(*right.forward(), xray_direction([1.0, 0.0, 0.0])));
        let up = xray_view([0.0; 3], 0.0, 90.0);
        assert!(near(*up.forward(), Vec3::Y));
    }

    #[test]
    fn view_offsets_follow_the_camera_axes() {
        // Looking along X-Ray's +Z (Bevy's -Z): right is +X, up is +Y, ahead is -Z.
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
            let unreal = Quat::from_xyzw(turn[0], turn[1], turn[2], turn[3]);
            for vector in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.3, -0.8, 0.5]] {
                let turned = (unreal * Vec3::from(vector)).to_array();
                assert!(near(rotation(turn) * direction(vector), direction(turned)));
            }
        }
    }

    #[test]
    fn a_tree_stands_where_unreal_puts_it() {
        // A turn of 90 degrees about Unreal's up, a scale of 2 and a move.
        let matrix = [
            0.0, 2.0, 0.0, -2.0, 0.0, 0.0, 0.0, 0.0, 2.0, 1000.0, -500.0, 250.0,
        ];
        let transform = instance(&matrix);
        for point in [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [30.0, -40.0, 50.0]] {
            // Unreal's row vectors: the point times the axes, plus the translation.
            let moved = [0, 1, 2].map(|j| {
                point[0] * matrix[j]
                    + point[1] * matrix[3 + j]
                    + point[2] * matrix[6 + j]
                    + matrix[9 + j]
            });
            assert!(near(
                transform.transform_point(position(point)),
                position(moved)
            ));
        }
    }

    #[test]
    fn bitangents_point_the_same_way() {
        // Bevy's bitangent is cross(normal, tangent) * w, as Unreal's is.
        let (normal, axis, sign) = ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], 1.0f32);
        let unreal = Vec3::from(normal).cross(Vec3::from(axis)) * sign;
        let bevy = tangent([axis[0], axis[1], axis[2], sign]);
        let bitangent = direction(normal).cross(Vec3::new(bevy[0], bevy[1], bevy[2])) * bevy[3];
        assert!(near(bitangent, direction(unreal.to_array())));
    }

    #[test]
    fn xray_matrix_round_trips_through_bevy_transform() {
        let xray =
            noolith_data::level_spawn::xray_angles_to_unreal(&[0.3, -0.7, 0.2], &[4.0, 5.0, -6.0]);
        let bevy = GlobalTransform::from(instance(&xray));
        let back = noolith_data::level_spawn::xray_matrix_to_unreal(&to_xray_matrix(&bevy));
        for (a, b) in xray.iter().zip(back.iter()) {
            assert!((a - b).abs() < 1e-3, "{xray:?} != {back:?}");
        }
    }

    #[test]
    fn camera_pose_round_trips_with_pitch_yaw_and_roll() {
        let original = Transform::from_xyz(3.0, 1.7, -8.5).with_rotation(Quat::from_euler(
            EulerRot::YXZ,
            -0.6,
            0.25,
            0.35,
        ));
        let pose = to_xray_camera(&original, 55.0);
        let (round, fov) = from_xray_camera(&pose);
        assert!(near(round.translation, original.translation));
        assert!(near(*round.forward(), *original.forward()));
        assert!(near(*round.up(), *original.up()));
        assert!(near(*round.right(), *original.right()));
        assert_eq!(fov, 55.0);
    }
}
