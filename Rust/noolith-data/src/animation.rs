//! X-Ray skeletal animations (.omf files, or motions embedded in skinned .ogf
//! models) and the Noolith .nanim file. The port of
//! `Converter/NoolithData/src/Animation.cpp` (OpenXRay
//! xrCore/Animation/SkeletonMotions.cpp and
//! Layers/xrRender/AnimationKeyCalculate.h).
//!
//! The .nanim layout is little-endian. Please keep it in sync with the Unreal
//! loader, and bump `NANIM_VERSION` when it changes.
//!
//! ```text
//! u32 magic "NANM", u32 version, f32 framesPerSecond, u32 trackCount,
//! u32 motionCount
//! track names[trackCount]: str (bone names, lower case)
//! u32 partCount, parts[partCount]: str name, u32 count, u32 track[count]
//!   (version 2)
//! motions[motionCount]:
//!   str name, u32 frameCount, u32 flags, f32 speed, f32 power, f32 accrue,
//!   f32 falloff, u16 partOrBone (the partition a motion plays on, 0xFFFF =
//!   all; an FX motion: its bone), u16 reserved
//!   per track:
//!     u32 rotationKeys (1 = constant),
//!     f32 quat[4] * rotationKeys (x, y, z, w; Unreal space),
//!     u32 translationKeys (1 = constant),
//!     f32 pos[3] * translationKeys (cm; Unreal space)
//! strings: u16 byte length + bytes
//! ```
//!
//! Key values are bone-local (relative to the parent bone), like `MeshBone`
//! bind poses.

use crate::chunks::{ByteReader, ReadError};
use crate::mesh::{put_string, to_unreal};
use crate::ogf::xray_rotation_to_unreal_quat;
use crate::text::lower;
use std::collections::BTreeMap;
use std::fmt;

/// Why motions could not be read. The messages are the C++'s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MotionError {
    /// The data ends early, or a chunk it needs is missing.
    Read(ReadError),
    /// A motion parameter version past 4.
    UnsupportedVersion(u16),
    /// 0x3FFF motions or more.
    TooManyMotions,
}

impl fmt::Display for MotionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MotionError::Read(error) => error.fmt(f),
            MotionError::UnsupportedVersion(version) => {
                write!(f, "unsupported motion parameter version {version}")
            }
            MotionError::TooManyMotions => f.write_str("too many motions"),
        }
    }
}

impl std::error::Error for MotionError {}

impl From<ReadError> for MotionError {
    fn from(error: ReadError) -> MotionError {
        MotionError::Read(error)
    }
}

/// For the callers that still report errors as text.
impl From<MotionError> for String {
    fn from(error: MotionError) -> String {
        error.to_string()
    }
}

/// "NANM".
pub const NANIM_MAGIC: u32 = 0x4D4E_414E;
pub const NANIM_VERSION: u32 = 2;
pub const XRAY_ANIMATION_FPS: f32 = 30.0;

// `CMotionDef` flags (`esm*`).
pub const MOTION_FX: u32 = 1 << 0;
pub const MOTION_STOP_AT_END: u32 = 1 << 1;
pub const MOTION_NO_MIX: u32 = 1 << 2;
pub const MOTION_SYNC_PART: u32 = 1 << 3;
pub const MOTION_USE_FOOT_STEPS: u32 = 1 << 4;
pub const MOTION_ROOT_MOVER: u32 = 1 << 5;
pub const MOTION_IDLE: u32 = 1 << 6;
pub const MOTION_USE_WEAPON_BONE: u32 = 1 << 7;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnimationTrack {
    /// Unreal-space quaternions (x, y, z, w).
    pub rotations: Vec<[f32; 4]>,
    /// Unreal space, cm.
    pub translations: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnimationMotion {
    pub name: String,
    pub frames: u32,
    pub flags: u32,
    pub speed: f32,
    pub power: f32,
    pub accrue: f32,
    pub falloff: f32,
    pub part_or_bone: u16,
    /// One per `AnimationSet::tracks` entry.
    pub tracks: Vec<AnimationTrack>,
}

impl Default for AnimationMotion {
    fn default() -> AnimationMotion {
        AnimationMotion {
            name: String::new(),
            frames: 0,
            flags: 0,
            speed: 1.0,
            power: 1.0,
            accrue: 2.0,
            falloff: 2.0,
            part_or_bone: 0,
            tracks: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnimationPart {
    pub name: String,
    pub bones: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnimationSet {
    /// The bone name for each track.
    pub tracks: Vec<String>,
    /// Bone partitions (such as torso and legs), used for blending.
    pub parts: Vec<AnimationPart>,
    pub motions: Vec<AnimationMotion>,
}

const OGF_S_MOTIONS: u32 = 14;
const OGF_S_SMPARAMS: u32 = 15;
const FL_T_KEY_PRESENT: u8 = 1 << 0;
const FL_R_KEY_ABSENT: u8 = 1 << 1;
const FL_T_KEY_16_IS_BIT: u8 = 1 << 2;
const KEY_QUANT_I: f32 = 1.0 / 32767.0;

/// Turns an X-Ray quaternion (x, y, z, w) into an Unreal-space quaternion.
pub fn xray_quat_to_unreal(q: &[f32; 4]) -> [f32; 4] {
    // `Fmatrix::rotation(Fquaternion)`, then the shared X-Ray to Unreal rotation
    // conversion.
    let length = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    let s = if length > 1e-12 { 1.0 / length } else { 1.0 };
    let (x, y, z, w) = (q[0] * s, q[1] * s, q[2] * s, q[3] * s);
    let (xx, yy, zz, xy, xz, yz, wx, wy, wz) = (
        x * x,
        y * y,
        z * z,
        x * y,
        x * z,
        y * z,
        w * x,
        w * y,
        w * z,
    );
    let rows = [
        [1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz), 2.0 * (xz + wy)],
        [2.0 * (xy + wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx)],
        [2.0 * (xz - wy), 2.0 * (yz + wx), 1.0 - 2.0 * (xx + yy)],
    ];
    xray_rotation_to_unreal_quat(&rows)
}

#[derive(Clone, Copy)]
struct Def {
    flags: u32,
    part_or_bone: u16,
    speed: f32,
    power: f32,
    accrue: f32,
    falloff: f32,
}

impl Def {
    /// Gives a motion the speed, blending and flags of its definition.
    fn apply(&self, motion: &mut AnimationMotion) {
        motion.flags = self.flags;
        motion.part_or_bone = self.part_or_bone;
        motion.speed = self.speed;
        motion.power = self.power;
        motion.accrue = self.accrue;
        motion.falloff = self.falloff;
    }
}

/// Reads the partitions (bone names with their track index in the motion
/// data) into `set`: its parts, and its tracks' bone names by index.
fn read_parts(params: &mut ByteReader, set: &mut AnimationSet) -> Result<(), ReadError> {
    let part_count = params.u16()?;
    let mut track_names: BTreeMap<u32, String> = BTreeMap::new();
    for _ in 0..part_count {
        let mut part = AnimationPart {
            name: lower(&params.string_z()),
            bones: Vec::new(),
        };
        let bone_count = params.u16()?;
        for _ in 0..bone_count {
            let bone = lower(&params.string_z());
            let track = params.u32()? as u16; // u16(MP->r_u32()) in motions_value::load
            track_names.insert(u32::from(track), bone.clone());
            part.bones.push(bone);
        }
        set.parts.push(part);
    }
    let track_count = track_names
        .keys()
        .next_back()
        .map_or(0, |&last| last as usize + 1);
    set.tracks = vec![String::new(); track_count];
    for (index, name) in track_names {
        set.tracks[index as usize] = name;
    }
    Ok(())
}

/// Reads the motion definitions (speed, blending, flags), by motion name.
fn read_defs(params: &mut ByteReader, version: u16) -> Result<BTreeMap<String, Def>, ReadError> {
    let mut defs: BTreeMap<String, Def> = BTreeMap::new();
    let def_count = params.u16()?;
    for _ in 0..def_count {
        let name = lower(&params.string_z());
        let flags = params.u32()?;
        let part_or_bone = params.u16()?;
        params.u16()?; // motion index
        let def = Def {
            flags,
            part_or_bone,
            speed: params.f32()?,
            power: params.f32()?,
            accrue: params.f32()?,
            falloff: params.f32()?,
        };
        if version >= 4 {
            let marks = params.u32()?;
            for _ in 0..marks {
                params.line_string(); // mark name (CR/LF terminated)
                let intervals = params.u32()? as usize;
                params.skip(intervals.saturating_mul(8))?;
            }
        }
        defs.insert(name, def);
    }
    Ok(defs)
}

/// Reads one bone's keys in a motion of `frames` frames: its rotations
/// (`CKeyQR`, one if they are absent) and its translations (`CKeyQT16` or
/// `CKeyQT8`, scaled and offset, or one if they are absent).
fn read_track(r: &mut ByteReader, frames: usize) -> Result<AnimationTrack, ReadError> {
    let mut track = AnimationTrack::default();
    let flags = r.u8()?;
    let rotation_keys = if flags & FL_R_KEY_ABSENT != 0 {
        1
    } else {
        r.u32()?; // crc
        frames
    };
    r.need_items(rotation_keys, 8)?;
    track.rotations.reserve(rotation_keys);
    for _ in 0..rotation_keys {
        let q = [
            f32::from(r.i16()?) * KEY_QUANT_I,
            f32::from(r.i16()?) * KEY_QUANT_I,
            f32::from(r.i16()?) * KEY_QUANT_I,
            f32::from(r.i16()?) * KEY_QUANT_I,
        ];
        track.rotations.push(xray_quat_to_unreal(&q));
    }
    if flags & FL_T_KEY_PRESENT == 0 {
        let init: [f32; 3] = r.get()?;
        let v = to_unreal(init[0], init[1], init[2]);
        track.translations.push([v.x, v.y, v.z]);
        return Ok(track);
    }
    r.u32()?; // crc
    let wide = flags & FL_T_KEY_16_IS_BIT != 0;
    r.need_items(frames, if wide { 6 } else { 3 })?;
    let mut raw: Vec<[f32; 3]> = Vec::with_capacity(frames);
    for _ in 0..frames {
        if wide {
            raw.push([
                f32::from(r.i16()?),
                f32::from(r.i16()?),
                f32::from(r.i16()?),
            ]);
        } else {
            raw.push([
                f32::from(r.u8()? as i8),
                f32::from(r.u8()? as i8),
                f32::from(r.u8()? as i8),
            ]);
        }
    }
    let size: [f32; 3] = r.get()?;
    let init: [f32; 3] = r.get()?;
    track.translations = raw
        .iter()
        .map(|t| {
            let v = to_unreal(
                t[0] * size[0] + init[0],
                t[1] * size[1] + init[1],
                t[2] * size[2] + init[2],
            );
            [v.x, v.y, v.z]
        })
        .collect();
    Ok(track)
}

/// Reads motions from an .omf file or a skinned .ogf (`OGF_S_SMPARAMS` +
/// `OGF_S_MOTIONS`). Returns an empty set if the data has none, and an error on
/// corrupt data.
pub fn read_motions(file: &[u8]) -> Result<AnimationSet, MotionError> {
    let mut set = AnimationSet::default();
    let root = ByteReader::new(file);
    let (Some(mut params), Some(motions)) = (root.chunk(OGF_S_SMPARAMS), root.chunk(OGF_S_MOTIONS))
    else {
        return Ok(set);
    };
    let version = params.u16()?;
    if version > 4 {
        return Err(MotionError::UnsupportedVersion(version));
    }
    read_parts(&mut params, &mut set)?;
    let defs = read_defs(&mut params, version)?;

    // Motions: chunk 0 is the count, and chunks 1..count the motions.
    let motion_count = motions.require_chunk(0, "motion count")?.u32()?;
    if motion_count >= 0x3FFF {
        return Err(MotionError::TooManyMotions);
    }
    for m in 0..motion_count {
        let mut r = motions.require_chunk(m + 1, "motion")?;
        let mut motion = AnimationMotion {
            name: lower(&r.string_z()),
            frames: r.u32()?,
            ..AnimationMotion::default()
        };
        if let Some(def) = defs.get(&motion.name) {
            def.apply(&mut motion);
        }
        let frames = motion.frames as usize;
        motion.tracks = (0..set.tracks.len())
            .map(|_| read_track(&mut r, frames))
            .collect::<Result<_, _>>()?;
        set.motions.push(motion);
    }
    Ok(set)
}

pub fn write_nanim(set: &AnimationSet) -> Vec<u8> {
    let mut out = Vec::new();
    let put_u32 = |out: &mut Vec<u8>, value: u32| out.extend_from_slice(&value.to_le_bytes());
    let put_f32 = |out: &mut Vec<u8>, value: f32| out.extend_from_slice(&value.to_le_bytes());
    put_u32(&mut out, NANIM_MAGIC);
    put_u32(&mut out, NANIM_VERSION);
    put_f32(&mut out, XRAY_ANIMATION_FPS);
    put_u32(&mut out, set.tracks.len() as u32);
    put_u32(&mut out, set.motions.len() as u32);
    for track in &set.tracks {
        put_string(&mut out, track);
    }
    // Partitions (version 2): name and the tracks of their bones.
    put_u32(&mut out, set.parts.len() as u32);
    for part in &set.parts {
        put_string(&mut out, &part.name);
        let tracks: Vec<u32> = part
            .bones
            .iter()
            .filter_map(|bone| set.tracks.iter().position(|track| track == bone))
            .map(|t| t as u32)
            .collect();
        put_u32(&mut out, tracks.len() as u32);
        for track in tracks {
            put_u32(&mut out, track);
        }
    }
    for m in &set.motions {
        put_string(&mut out, &m.name);
        put_u32(&mut out, m.frames);
        put_u32(&mut out, m.flags);
        for value in [m.speed, m.power, m.accrue, m.falloff] {
            put_f32(&mut out, value);
        }
        out.extend_from_slice(&m.part_or_bone.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        for t in &m.tracks {
            put_u32(&mut out, t.rotations.len() as u32);
            for value in t.rotations.iter().flatten() {
                put_f32(&mut out, *value);
            }
            put_u32(&mut out, t.translations.len() as u32);
            for value in t.translations.iter().flatten() {
                put_f32(&mut out, *value);
            }
        }
    }
    out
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

    fn floats(values: &[f32]) -> Vec<u8> {
        values.iter().flat_map(|f| f.to_le_bytes()).collect()
    }

    fn shorts(values: &[i16]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    /// Makes two bones in one partition, and one motion of two frames: the root
    /// still, and the arm turning and moving (8-bit keys).
    fn omf() -> Vec<u8> {
        let mut params = [&4u16.to_le_bytes()[..], &1u16.to_le_bytes()[..]].concat();
        params.extend_from_slice(b"Body\0");
        params.extend_from_slice(&2u16.to_le_bytes());
        params.extend_from_slice(b"Root\0");
        params.extend_from_slice(&0u32.to_le_bytes());
        params.extend_from_slice(b"Arm\0");
        params.extend_from_slice(&1u32.to_le_bytes());
        params.extend_from_slice(&1u16.to_le_bytes()); // one definition
        params.extend_from_slice(b"Idle_0\0");
        params.extend_from_slice(&(MOTION_IDLE | MOTION_STOP_AT_END).to_le_bytes());
        params.extend_from_slice(&[0, 0, 0, 0]); // partition, motion index
        params.extend_from_slice(&floats(&[1.5, 1.0, 3.0, 4.0]));
        params.extend_from_slice(&1u32.to_le_bytes()); // one mark
        params.extend_from_slice(b"step\r\n");
        params.extend_from_slice(&1u32.to_le_bytes());
        params.extend_from_slice(&floats(&[0.1, 0.2]));

        let mut motion = b"idle_0\0".to_vec();
        motion.extend_from_slice(&2u32.to_le_bytes());
        // Root: no rotation keys (one constant), and no translation keys.
        motion.push(FL_R_KEY_ABSENT);
        motion.extend_from_slice(&shorts(&[0, 0, 0, 32767]));
        motion.extend_from_slice(&floats(&[0.0, 1.0, 0.0]));
        // Arm: two rotation keys, and two 8-bit translation keys.
        motion.push(FL_T_KEY_PRESENT);
        motion.extend_from_slice(&0u32.to_le_bytes());
        motion.extend_from_slice(&shorts(&[0, 0, 0, 32767, 0, -23170, 0, 23170]));
        motion.extend_from_slice(&0u32.to_le_bytes());
        motion.extend_from_slice(&[0, 0, 0, 10, 0, 0xF6]);
        motion.extend_from_slice(&floats(&[0.01, 0.01, 0.01, 0.5, 0.0, 0.0]));
        let motions = [chunk(0, &1u32.to_le_bytes()), chunk(1, &motion)].concat();
        [
            chunk(OGF_S_SMPARAMS, &params),
            chunk(OGF_S_MOTIONS, &motions),
        ]
        .concat()
    }

    #[test]
    fn motions() {
        let set = read_motions(&omf()).unwrap();
        assert_eq!(set.tracks, ["root", "arm"]);
        assert_eq!(
            set.parts,
            [AnimationPart {
                name: "body".into(),
                bones: vec!["root".into(), "arm".into()]
            }]
        );
        let idle = &set.motions[0];
        assert!(
            idle.name == "idle_0"
                && idle.frames == 2
                && idle.flags == MOTION_IDLE | MOTION_STOP_AT_END
        );
        assert_eq!(
            (
                idle.speed,
                idle.power,
                idle.accrue,
                idle.falloff,
                idle.part_or_bone
            ),
            (1.5, 1.0, 3.0, 4.0, 0)
        );
        // The root: one rotation and one position (X-Ray's y 1 m is Unreal's Z 100 cm).
        assert!(
            idle.tracks[0].rotations.len() == 1
                && idle.tracks[0].translations == [[0.0, 0.0, 100.0]]
        );
        // The arm: a key per frame. The second is X-Ray's -90 degrees about Y.
        let arm = &idle.tracks[1];
        assert!(arm.rotations.len() == 2 && arm.translations.len() == 2);
        assert!(
            (arm.rotations[1][2].abs() - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4
                && (arm.rotations[1][3].abs() - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4
        );
        assert!(
            (arm.translations[0][1] - 50.0).abs() < 1e-4
                && (arm.translations[1][1] - 60.0).abs() < 1e-3
                && (arm.translations[1][0] + 10.0).abs() < 1e-3
        );

        assert!(
            read_motions(b"").unwrap().motions.is_empty()
                && read_motions(&omf()[..40]).unwrap().tracks.is_empty()
        );
        let mut newer = omf();
        newer[8] = 5;
        assert_eq!(
            read_motions(&newer).err().map(|error| error.to_string()),
            Some("unsupported motion parameter version 5".to_string())
        );
    }

    #[test]
    fn nanim() {
        let set = read_motions(&omf()).unwrap();
        let data = write_nanim(&set);
        assert_eq!(&data[..4], b"NANM");
        assert_eq!(u32::from_le_bytes(data[4..8].try_into().unwrap()), 2);
        assert_eq!(f32::from_le_bytes(data[8..12].try_into().unwrap()), 30.0);
        // Header 20, tracks 6 + 5, parts 4 + (6 + 4 + 8), motion 8 + 4 + 4 + 16 + 4,
        // root track 4 + 16 + 4 + 12 and arm track 4 + 32 + 4 + 24.
        assert_eq!(data.len(), 20 + 11 + 22 + 36 + 36 + 64);
        assert_eq!(write_nanim(&AnimationSet::default()).len(), 24);
    }

    #[test]
    fn quaternions() {
        // The same rotation as an X-Ray quaternion: about +Y by 90 degrees, in X-Ray's
        // convention.
        let q = xray_quat_to_unreal(&[0.0, -0.707_106_77, 0.0, 0.707_106_77]);
        assert!(
            (q[2].abs() - 0.707_106_77).abs() < 1e-4 && (q[3].abs() - 0.707_106_77).abs() < 1e-4
        );
        // A zero quaternion is not divided by its length.
        assert!(xray_quat_to_unreal(&[0.0; 4]).iter().all(|c| c.is_finite()));
    }
}
