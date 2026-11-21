//! A level's spawn data (levels\<name>\level.spawn) and static particles
//! (level.ps_static). The port of `Converter/NoolithData/src/LevelSpawn.cpp`.
//!
//! level.spawn holds one server-entity packet per chunk
//! (`CSE_Abstract::Spawn_Write` in OpenXRay
//! xrServerEntities/xrServer_Object_Base.cpp): section, name, position, angles
//! and then the entity's own state. Only the common header is decoded here. The
//! state differs per entity class and game version, so instead of decoding it,
//! its strings are collected (an entity's model is one of them, such as
//! "dynamics\\box\\box_1a") and the caller picks the one that names a converted
//! model.
//!
//! Positions and transforms are in Unreal space (cm), like the rest of the
//! converted data.

use crate::chunks::{ByteReader, ReadError};
use crate::mesh::to_unreal;
use crate::text::from_game_bytes;

const M_SPAWN: u16 = 1;
const M_SPAWN_VERSION: u16 = 1 << 5;

#[derive(Clone, Debug, PartialEq)]
pub struct SpawnObject {
    /// Such as "physic_object", "actor" or "medkit".
    pub section: String,
    /// Such as "zat_physic_object_0015".
    pub name: String,
    /// In Unreal space, cm.
    pub position: [f32; 3],
    /// X-Ray's `o_Angle` (radians: pitch, yaw, roll).
    pub angles: [f32; 3],
    /// Rows: the X, Y and Z axes, then the translation (like level.json's tree
    /// instances).
    pub transform: [f32; 12],
    /// The spawn packet version.
    pub version: u16,
    pub id: u16,
    /// Set for items inside an inventory, which are not placed in the world.
    pub parent: u16,
    /// Zero-terminated strings in the entity state, in order.
    pub strings: Vec<String>,
    /// The entity's own data (`CSE_Abstract::STATE_Read`), for its class to read.
    pub state: Vec<u8>,
}

impl Default for SpawnObject {
    fn default() -> SpawnObject {
        SpawnObject {
            section: String::new(),
            name: String::new(),
            position: [0.0; 3],
            angles: [0.0; 3],
            transform: [0.0; 12],
            version: 0,
            id: 0xFFFF,
            parent: 0xFFFF,
            strings: Vec::new(),
            state: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StaticParticle {
    /// Such as "zones\\zone_thermal_idle".
    pub effect: String,
    /// Rows: the X, Y and Z axes, then the translation (Unreal space).
    pub transform: [f32; 12],
}

/// Returns the printable zero-terminated strings of at least 3 characters.
fn strings(bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0usize;
    for (i, &c) in bytes.iter().enumerate() {
        if c == 0 {
            if i - start >= 3 {
                out.push(from_game_bytes(&bytes[start..i]));
            }
            start = i + 1;
        } else if !(0x20..=0x7E).contains(&c) {
            start = i + 1;
        }
    }
    out
}

/// Turns an X-Ray row-major 4x4 matrix (rows i, j, k, c) into the 12-float
/// Unreal transform above.
pub fn xray_matrix_to_unreal(m: &[f32; 16]) -> [f32; 12] {
    // X-Ray's rows i (0-2), j (4-6), k (8-10) and c (12-14). Unreal's rows are X =
    // perm(k), Y = perm(i) and Z = perm(j).
    let perm = |o: usize, s: f32| [m[o + 2] * s, m[o] * s, m[o + 1] * s];
    let (x, y, z, t) = (perm(8, 1.0), perm(0, 1.0), perm(4, 1.0), perm(12, 100.0));
    [
        x[0], x[1], x[2], y[0], y[1], y[2], z[0], z[1], z[2], t[0], t[1], t[2],
    ]
}

/// Turns turns about X-Ray's x, then y, then z axes (`Fmatrix::rotateX`,
/// `rotateY` and `rotateZ`, each applied after the last, in radians) with a
/// translation (X-Ray metres) into a 12-float Unreal transform: how
/// `CWeapon::UpdateHudAdditonal` builds the hands' move to aim.
pub fn xray_rotations_to_unreal(rotation: &[f32; 3], position: &[f32; 3]) -> [f32; 12] {
    let [(sx, cx), (sy, cy), (sz, cz)] = rotation.map(f32::sin_cos);
    // The rows are the axes' images (i, j, k), as X-Ray's matrices have them.
    let x = [[1.0, 0.0, 0.0], [0.0, cx, sx], [0.0, -sx, cx]];
    let y = [[cy, 0.0, -sy], [0.0, 1.0, 0.0], [sy, 0.0, cy]];
    let z = [[cz, sz, 0.0], [-sz, cz, 0.0], [0.0, 0.0, 1.0]];
    let mul = |a: [[f32; 3]; 3], b: [[f32; 3]; 3]| {
        let mut out = [[0.0f32; 3]; 3];
        for (row, out_row) in out.iter_mut().enumerate() {
            for (column, value) in out_row.iter_mut().enumerate() {
                *value = (0..3).map(|k| a[row][k] * b[k][column]).sum();
            }
        }
        out
    };
    // A vector is turned by x first: v * (x * y * z).
    let r = mul(mul(x, y), z);
    #[rustfmt::skip]
    let m = [
        r[0][0], r[0][1], r[0][2], 0.0,
        r[1][0], r[1][1], r[1][2], 0.0,
        r[2][0], r[2][1], r[2][2], 0.0,
        position[0], position[1], position[2], 1.0,
    ];
    xray_matrix_to_unreal(&m)
}

/// Turns X-Ray's `Fmatrix::setXYZ(angles)` with a translation (X-Ray metres)
/// into a 12-float Unreal transform.
pub fn xray_angles_to_unreal(angles: &[f32; 3], position: &[f32; 3]) -> [f32; 12] {
    // `Fmatrix::setXYZ(x, y, z)` = `setHPB(y, x, z)` (utils/xrMiscMath/matrix.cpp).
    let (h, p, b) = (angles[1], angles[0], angles[2]);
    let (sh, ch, sp, cp, sb, cb) = (h.sin(), h.cos(), p.sin(), p.cos(), b.sin(), b.cos());
    let (cc, cs, sc, ss) = (ch * cb, ch * sb, sh * cb, sh * sb);
    #[rustfmt::skip]
    let m = [
        cc - sp * ss, -cp * sb, sp * cs + sc, 0.0,
        sp * sc + cs, cp * cb, ss - sp * cc, 0.0,
        -cp * sh, sp, cp * ch, 0.0,
        position[0], position[1], position[2], 1.0,
    ];
    xray_matrix_to_unreal(&m)
}

/// `CSE_Abstract::Spawn_Read` past the header: game type, script version,
/// client data and spawn id, then the entity's state with its size (which
/// counts the size itself).
fn read_state(r: &mut ByteReader, version: u16) -> Result<Vec<u8>, ReadError> {
    if version > 120 {
        r.u16()?;
    }
    if version > 69 {
        r.u16()?;
    }
    if version > 70 {
        let client_data = if version > 93 {
            usize::from(r.u16()?)
        } else {
            usize::from(r.u8()?)
        };
        r.skip(client_data)?;
    }
    if version > 79 {
        r.u16()?;
    }
    if version < 112 {
        if version > 82 {
            r.skip(4)?; // spawn probability
        }
        if version > 83 {
            r.skip(4)?; // spawn flags
            r.string_z(); // spawn control
            r.skip(4 + 16)?; // max spawn count, min and max spawn interval
        }
    }
    let size = usize::from(r.u16()?);
    if size >= 2 && size - 2 <= r.remaining() {
        return Ok(r.rest()[..size - 2].to_vec());
    }
    Ok(Vec::new())
}

fn read_object(mut r: ByteReader) -> Result<Option<SpawnObject>, ReadError> {
    if r.u16()? != M_SPAWN {
        return Ok(None);
    }
    let mut o = SpawnObject {
        section: r.string_z(),
        name: r.string_z(),
        ..SpawnObject::default()
    };
    r.u8()?; // game id
    r.u8()?; // RP
    let position: [f32; 3] = r.get()?;
    o.angles = r.get()?;
    r.u16()?; // respawn time
    o.id = r.u16()?;
    o.parent = r.u16()?;
    r.u16()?; // phantom id
    let flags = r.u16()?;
    if flags & M_SPAWN_VERSION != 0 {
        o.version = r.u16()?;
    }
    if o.version == 0 {
        return Ok(None);
    }
    let unreal = to_unreal(position[0], position[1], position[2]);
    o.position = [unreal.x, unreal.y, unreal.z];
    o.transform = xray_angles_to_unreal(&o.angles, &position);
    // The strings in the rest are enough to find the model.
    if !o.name.is_empty() {
        o.strings.push(o.name.clone());
    }
    o.strings.extend(strings(r.rest()));
    // An older layout fails here, but the strings still place it.
    o.state = read_state(&mut r, o.version).unwrap_or_default();
    Ok(Some(o))
}

/// Parses level.spawn. Packets that don't decode are skipped.
pub fn read_level_spawn(data: &[u8]) -> Vec<SpawnObject> {
    // A truncated packet is an error, and skipped.
    ByteReader::new(data)
        .chunks_with_ids()
        .filter_map(|(_, chunk)| read_object(chunk).ok().flatten())
        .collect()
}

/// Reads one static particle: [u16 game types if version > 0], stringZ effect
/// and Fmatrix (4x4 floats, row-major).
fn read_static_particle(mut r: ByteReader, version: u32) -> Result<StaticParticle, ReadError> {
    if version > 0 {
        r.u16()?;
    }
    let effect = r.string_z();
    let mut m: [f32; 16] = r.get()?;
    m[13] += 0.01; // as the game does
    Ok(StaticParticle {
        effect,
        transform: xray_matrix_to_unreal(&m),
    })
}

/// Parses level.ps_static (Level_load.cpp): an optional chunk 0 holding a u32
/// version, then a particle per chunk. Particles that don't decode are skipped.
pub fn read_static_particles(data: &[u8]) -> Vec<StaticParticle> {
    let mut out = Vec::new();
    let mut version = 0u32;
    for (id, mut r) in ByteReader::new(data).chunks_with_ids() {
        if id == 0 && r.size() == 4 {
            version = r.u32().unwrap_or(0);
            continue;
        }
        if let Ok(particle) = read_static_particle(r, version) {
            out.push(particle);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_about_x_rays_axes() {
        let quarter = std::f32::consts::FRAC_PI_2;
        let near = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
        // No turn: Unreal's axes as they are, and the place in centimetres
        // (X-Ray's z is Unreal's x).
        let still = xray_rotations_to_unreal(&[0.0; 3], &[1.0, 2.0, 3.0]);
        assert!(near(
            &still,
            &[
                1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 300.0, 100.0, 200.0
            ]
        ));
        // `rotateX` takes y to z: Unreal's up (X-Ray's y) to its forward.
        let about_x = xray_rotations_to_unreal(&[quarter, 0.0, 0.0], &[0.0; 3]);
        assert!(near(&about_x[6..9], &[1.0, 0.0, 0.0]), "{about_x:?}");
        // `rotateY` takes z to x: Unreal's forward to its right.
        let about_y = xray_rotations_to_unreal(&[0.0, quarter, 0.0], &[0.0; 3]);
        assert!(near(&about_y[0..3], &[0.0, 1.0, 0.0]), "{about_y:?}");
        // `rotateZ` takes x to y: Unreal's right to its up.
        let about_z = xray_rotations_to_unreal(&[0.0, 0.0, quarter], &[0.0; 3]);
        assert!(near(&about_z[3..6], &[0.0, 0.0, 1.0]), "{about_z:?}");
        // x first, then y: y goes to z by the first, then z to x by the second.
        let both = xray_rotations_to_unreal(&[quarter, quarter, 0.0], &[0.0; 3]);
        assert!(near(&both[6..9], &[0.0, 1.0, 0.0]), "{both:?}");
    }

    fn chunk(id: u32, data: &[u8]) -> Vec<u8> {
        let mut out = id.to_le_bytes().to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    /// Makes a spawn packet of version 128 (Call of Pripyat's), with an entity
    /// state.
    fn packet(
        section: &str,
        name: &str,
        position: [f32; 3],
        angles: [f32; 3],
        state: &[u8],
    ) -> Vec<u8> {
        let mut out = M_SPAWN.to_le_bytes().to_vec();
        out.extend_from_slice(section.as_bytes());
        out.push(0);
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        out.extend_from_slice(&[0, 0xFE]);
        for value in position.iter().chain(&angles) {
            out.extend_from_slice(&value.to_le_bytes());
        }
        for value in [0u16, 7, 0xFFFF, 0, M_SPAWN_VERSION, 128, 1, 12, 0, 3] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&((state.len() + 2) as u16).to_le_bytes());
        out.extend_from_slice(state);
        out
    }

    #[test]
    fn transforms() {
        // The identity rotation at X-Ray's (1, 2, 3) m.
        let t = xray_angles_to_unreal(&[0.0; 3], &[1.0, 2.0, 3.0]);
        assert_eq!(
            t,
            [
                1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 300.0, 100.0, 200.0
            ]
        );
        // A yaw of 90 degrees: X-Ray's x axis (Unreal Y) turns to +z (Unreal X,
        // forward).
        let t = xray_angles_to_unreal(&[0.0, std::f32::consts::FRAC_PI_2, 0.0], &[0.0; 3]);
        assert!(
            (t[3] - 1.0).abs() < 1e-6
                && t[4].abs() < 1e-6
                && (t[1] + 1.0).abs() < 1e-6
                && (t[8] - 1.0).abs() < 1e-6
        );
    }

    #[test]
    fn level_spawn_packets() {
        let state = b"\x05\0dynamics\\box\\box_1a\0\x01\x02ab\0sound\\x\0";
        let file = [
            chunk(
                0,
                &packet(
                    "physic_object",
                    "zat_box_01",
                    [1.0, 2.0, 3.0],
                    [0.0; 3],
                    state,
                ),
            ),
            chunk(1, &[9, 9, 9]), // not a spawn packet
            chunk(2, &packet("medkit", "", [0.0; 3], [0.0; 3], b"")[..20]), // cut short
            chunk(0x8000_0003, &packet("x", "y", [0.0; 3], [0.0; 3], b"")), // flagged compressed
            chunk(
                4,
                &packet("medkit", "", [4.0, 5.0, 6.0], [0.1, 0.2, 0.3], b"\x01"),
            ),
        ]
        .concat();
        let objects = read_level_spawn(&file);
        assert_eq!(objects.len(), 2);
        let box_ = &objects[0];
        assert!(
            box_.section == "physic_object"
                && box_.name == "zat_box_01"
                && box_.version == 128
                && box_.id == 7
                && box_.parent == 0xFFFF
        );
        assert_eq!(box_.position, [300.0, 100.0, 200.0]);
        assert_eq!(
            box_.strings,
            ["zat_box_01", "dynamics\\box\\box_1a", "sound\\x"]
        );
        assert_eq!(box_.state, state);
        assert!(
            objects[1].section == "medkit"
                && objects[1].strings.is_empty()
                && objects[1].state == [1]
                && objects[1].angles == [0.1, 0.2, 0.3]
        );
        assert!(read_level_spawn(b"junk").is_empty());
    }

    #[test]
    fn static_particles() {
        let mut matrix = [0.0f32; 16];
        (matrix[0], matrix[5], matrix[10], matrix[15]) = (1.0, 1.0, 1.0, 1.0);
        (matrix[12], matrix[13], matrix[14]) = (1.0, 2.0, 3.0);
        let bytes: Vec<u8> = matrix.iter().flat_map(|f| f.to_le_bytes()).collect();
        let old = [b"zones\\zone_thermal_idle\0".to_vec(), bytes.clone()].concat();
        let new = [vec![3u8, 0], old.clone()].concat();
        // The old layout (no version chunk), and the new one with game types before
        // each effect.
        let particles = read_static_particles(&[chunk(0, &old), chunk(1, &old[..30])].concat());
        assert_eq!(particles.len(), 1);
        assert_eq!(particles[0].effect, "zones\\zone_thermal_idle");
        assert_eq!(
            particles[0].transform[9..],
            [300.0, 100.0, (2.0f32 + 0.01) * 100.0]
        );
        let particles = read_static_particles(
            &[
                chunk(0, &1u32.to_le_bytes()),
                chunk(1, &new),
                chunk(2, &new),
            ]
            .concat(),
        );
        assert!(
            particles.len() == 2
                && particles[1].effect == "zones\\zone_thermal_idle"
                && particles[1].transform[..3] == [1.0, 0.0, 0.0]
        );
    }
}
