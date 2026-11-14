//! Meshes in Noolith's own representation (the port of
//! `Converter/NoolithData/include/NoolithData/Mesh.h`; so far its coordinate helpers).
//!
//! All geometry here is already in Unreal space: centimetres, X forward, Y right, Z up
//! (left-handed, like X-Ray, so triangle winding is unchanged). Use `to_unreal` on X-Ray data.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// X-Ray (metres, X right, Y up, Z forward) -> Unreal (centimetres, X forward, Y right, Z up).
pub fn to_unreal(x: f32, y: f32, z: f32) -> Vec3 {
    to_unreal_scaled(x, y, z, 100.0)
}

pub fn to_unreal_scaled(x: f32, y: f32, z: f32, scale: f32) -> Vec3 {
    Vec3 { x: z * scale, y: x * scale, z: y * scale }
}

pub fn to_unreal_dir(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x: z, y: x, z: y }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_xray_to_unreal() {
        // X-Ray (x right, y up, z forward, metres) -> Unreal (X forward, Y right, Z up, cm)
        assert_eq!(to_unreal(1.0, 2.0, 3.0), Vec3 { x: 300.0, y: 100.0, z: 200.0 });
        assert_eq!(to_unreal_dir(1.0, 2.0, 3.0), Vec3 { x: 3.0, y: 1.0, z: 2.0 });
    }
}
