//! X-Ray's server entities. The port of
//! `Converter/NoolithData/src/Game/ServerEntities.cpp` (OpenXRay
//! xrServerEntities: the `CSE_*` classes), read from the state data of a spawn
//! packet ([`crate::game::all_spawn::SpawnEntity::state`]) as their
//! `STATE_Read` does for the spawn's packet version. The simulation and the
//! front end share them. Classes are added as the game logic needs them.

use crate::chunks::{ByteReader, ReadError};
use std::fmt;

/// `CSE_ALifeObject`: what every A-Life object has.
#[derive(Clone, Debug, PartialEq)]
pub struct AlifeObjectState {
    pub graph_id: u16,
    pub distance: f32,
    pub direct_control: bool,
    /// The level vertex.
    pub node_id: u32,
    pub flags: u32,
    /// The object's own ini text ("[logic]" ...).
    pub custom_data: String,
    pub story_id: u32,
    pub spawn_story_id: u32,
}

impl Default for AlifeObjectState {
    fn default() -> Self {
        AlifeObjectState {
            graph_id: 0xFFFF,
            distance: 0.0,
            direct_control: true,
            node_id: 0xFFFF_FFFF,
            flags: 0,
            custom_data: String::new(),
            story_id: 0xFFFF_FFFF,
            spawn_story_id: 0xFFFF_FFFF,
        }
    }
}

/// `CSE_ALifeObject::STATE_Read` (xrServer_Objects_ALife.cpp). Returns an error
/// on data that ends too early, with what was read before it kept.
pub fn read_alife_object_state(
    r: &mut ByteReader,
    version: u16,
    out: &mut AlifeObjectState,
) -> Result<(), ReadError> {
    if version >= 1 {
        if version > 24 {
            if version < 83 {
                r.f32()?; // spawn probability
            }
        } else {
            r.u8()?;
        }
        if version < 83 {
            r.u32()?;
        }
        if version < 4 {
            r.u16()?;
        }
        out.graph_id = r.u16()?;
        out.distance = r.f32()?;
    }
    if version >= 4 {
        out.direct_control = r.u32()? != 0;
    }
    if version >= 8 {
        out.node_id = r.u32()?;
    }
    if version > 22 && version <= 79 {
        r.u16()?; // spawn id
    }
    if version > 23 && version < 84 {
        r.string_z(); // spawn control
    }
    if version > 49 {
        out.flags = r.u32()?;
    }
    if version > 57 {
        out.custom_data = r.string_z();
    }
    if version > 61 {
        out.story_id = r.u32()?;
    }
    if version > 111 {
        out.spawn_story_id = r.u32()?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpawnShapeType {
    #[default]
    Sphere = 0,
    Box = 1,
}

/// One shape of an object's collision form (`CSE_Shape`: a sphere or a box), in
/// the object's own space (X-Ray, metres).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpawnShape {
    pub kind: SpawnShapeType,
    /// The centre and radius.
    pub sphere: [f32; 4],
    /// Rows i, j and k (the box's full axes), and c (its centre).
    pub box_matrix: [f32; 12],
}

impl Default for SpawnShape {
    fn default() -> Self {
        SpawnShape {
            kind: SpawnShapeType::Sphere,
            sphere: [0.0, 0.0, 0.0, 1.0],
            box_matrix: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
        }
    }
}

/// Why an object's shapes didn't read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShapeError {
    Read(ReadError),
    /// A shape that is neither a sphere nor a box: its type.
    UnknownKind(u8),
}

impl fmt::Display for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShapeError::Read(error) => error.fmt(f),
            ShapeError::UnknownKind(_) => f.write_str("unknown shape type"),
        }
    }
}

impl std::error::Error for ShapeError {}

impl From<ReadError> for ShapeError {
    fn from(error: ReadError) -> Self {
        ShapeError::Read(error)
    }
}

/// `CSE_Shape::cform_read`. Returns an error on short data, or a shape that is
/// neither.
pub fn read_shapes(r: &mut ByteReader) -> Result<Vec<SpawnShape>, ShapeError> {
    let mut shapes = Vec::new();
    for _ in 0..r.u8()? {
        let mut s = SpawnShape::default();
        match r.u8()? {
            0 => {
                s.kind = SpawnShapeType::Sphere;
                s.sphere = r.get()?;
            }
            1 => {
                s.kind = SpawnShapeType::Box;
                s.box_matrix = r.get()?; // r_matrix: i, j, k, c
            }
            kind => return Err(ShapeError::UnknownKind(kind)),
        }
        shapes.push(s);
    }
    Ok(shapes)
}

/// Which server class an anomaly's section spawns as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneEntity {
    /// `CSE_ALifeCustomZone` ("zone").
    Custom,
    /// `CSE_ALifeAnomalousZone` (most anomalies).
    Anomalous,
    /// `CSE_ALifeZoneVisual` (burning fuzz, rusty hair, ameba: a model with
    /// animations).
    Visual,
    /// `CSE_ALifeTorridZone` (moving along a motion).
    Torrid,
}

/// `CSE_ALifeCustomZone`, and the anomaly classes above it.
#[derive(Clone, Debug, PartialEq)]
pub struct ZoneSpawnState {
    pub object: AlifeObjectState,
    pub shapes: Vec<SpawnShape>,
    /// `CSE_ALifeSpaceRestrictor` (`RestrictionSpace::ERestrictorTypes`).
    pub restrictor_type: u8,
    /// The zone's power, unless its section has `max_start_power`.
    pub max_power: f32,
    pub owner_id: u32,
    /// In seconds. It is switched on and off in turn when both are set.
    pub enabled_time: u32,
    /// In seconds.
    pub disabled_time: u32,
    /// In seconds.
    pub start_time_shift: u32,
    /// `CSE_ALifeAnomalousZone`.
    pub offline_radius: f32,
    pub artefact_spawn_count: u16,
    pub artefact_position_offset: u32,
    /// `CSE_ALifeZoneVisual`: the model.
    pub visual: String,
    pub visual_flags: u8,
    /// Its idle cycle.
    pub startup_animation: String,
    /// Its blowout cycle.
    pub attack_animation: String,
    /// `CSE_ALifeTorridZone`: the object animation it moves along.
    pub motion: String,
}

impl Default for ZoneSpawnState {
    fn default() -> Self {
        ZoneSpawnState {
            object: AlifeObjectState::default(),
            shapes: Vec::new(),
            restrictor_type: 0,
            max_power: 0.0,
            owner_id: 0xFFFF_FFFF,
            enabled_time: 0,
            disabled_time: 0,
            start_time_shift: 0,
            offline_radius: 0.0,
            artefact_spawn_count: 0,
            artefact_position_offset: 0,
            visual: String::new(),
            visual_flags: 0,
            startup_animation: String::new(),
            attack_animation: String::new(),
            motion: String::new(),
        }
    }
}

/// `CSE_Shape::cform_read` as `NET_Packet` reads it: `0` is a sphere and any
/// non-zero kind is a 12-float box matrix.
pub fn read_shapes_packet(r: &mut ByteReader) -> Result<Vec<SpawnShape>, ReadError> {
    let mut shapes = Vec::new();
    for _ in 0..r.u8()? {
        let mut s = SpawnShape::default();
        if r.u8()? == 0 {
            s.kind = SpawnShapeType::Sphere;
            s.sphere = r.get()?;
        } else {
            s.kind = SpawnShapeType::Box;
            s.box_matrix = r.get()?;
        }
        shapes.push(s);
    }
    Ok(shapes)
}

/// `CSE_ALifeSpaceRestrictor::STATE_Read` tail (shapes and restrictor type,
/// after `CSE_ALifeDynamicObject`).
pub fn read_restrictor_state(
    r: &mut ByteReader,
    version: u16,
    lenient_shapes: bool,
    shapes: &mut Vec<SpawnShape>,
    restrictor_type: &mut u8,
) -> Result<(), ShapeError> {
    *shapes = if lenient_shapes {
        read_shapes_packet(r)?
    } else {
        read_shapes(r)?
    };
    if version > 74 {
        *restrictor_type = r.u8()?;
    }
    Ok(())
}

/// `CSE_ALifeCustomZone::STATE_Read` tail (after `CSE_ALifeSpaceRestrictor`).
pub fn read_custom_zone_state(
    r: &mut ByteReader,
    version: u16,
    out: &mut ZoneSpawnState,
) -> Result<(), ReadError> {
    out.max_power = r.f32()?;
    if version < 113 {
        r.f32()?;
        r.u32()?;
    }
    if version > 66 && version < 118 {
        r.u32()?;
    }
    if version > 102 {
        out.owner_id = r.u32()?;
    }
    if version > 105 {
        out.enabled_time = r.u32()?;
        out.disabled_time = r.u32()?;
    }
    if version > 106 {
        out.start_time_shift = r.u32()?;
    }
    Ok(())
}

/// `CSE_ALifeAnomalousZone::STATE_Read` tail (after `CSE_ALifeCustomZone`).
pub fn read_anomalous_zone_state(
    r: &mut ByteReader,
    version: u16,
    out: &mut ZoneSpawnState,
) -> Result<(), ReadError> {
    if version > 21 {
        out.offline_radius = r.f32()?;
        if version < 113 {
            r.f32()?;
            for _ in 0..r.u16()? {
                r.string_z();
                if version > 26 {
                    r.f32()?;
                } else {
                    r.u32()?;
                }
            }
        }
    }
    if version > 25 {
        out.artefact_spawn_count = r.u16()?;
        out.artefact_position_offset = r.u32()?;
    }
    if version < 67 && version > 27 {
        r.u32()?;
    }
    if version > 38 && version < 113 {
        r.f32()?;
    }
    if version > 78 && version < 113 {
        r.f32()?;
        r.f32()?;
        r.f32()?;
    }
    if version == 102 {
        r.u32()?;
    }
    Ok(())
}

/// `CSE_ALifeZoneVisual::STATE_Read` tail (after `CSE_ALifeAnomalousZone`).
pub fn read_zone_visual_state(
    r: &mut ByteReader,
    version: u16,
    out: &mut ZoneSpawnState,
) -> Result<(), ReadError> {
    out.visual = r.string_z();
    if version > 103 {
        out.visual_flags = r.u8()?;
    }
    out.startup_animation = r.string_z();
    out.attack_animation = r.string_z();
    Ok(())
}

/// `CSE_ALifeTorridZone::STATE_Read` tail (after `CSE_ALifeCustomZone`).
pub fn read_torrid_zone_state(r: &mut ByteReader, out: &mut ZoneSpawnState) {
    out.motion = r.string_z();
}

/// Reads the state of a zone of the given server class. Returns false if it
/// doesn't decode, with what was read before the data ended kept.
pub fn read_zone_spawn_state(
    data: &[u8],
    version: u16,
    entity: ZoneEntity,
    out: &mut ZoneSpawnState,
) -> bool {
    let mut read = || -> Result<(), ShapeError> {
        let mut r = ByteReader::new(data);
        read_alife_object_state(&mut r, version, &mut out.object)?;
        read_restrictor_state(
            &mut r,
            version,
            false,
            &mut out.shapes,
            &mut out.restrictor_type,
        )?;
        read_custom_zone_state(&mut r, version, out)?;
        match entity {
            ZoneEntity::Custom => {}
            ZoneEntity::Torrid => read_torrid_zone_state(&mut r, out),
            ZoneEntity::Anomalous => read_anomalous_zone_state(&mut r, version, out)?,
            ZoneEntity::Visual => {
                read_anomalous_zone_state(&mut r, version, out)?;
                read_zone_visual_state(&mut r, version, out)?;
            }
        }
        Ok(())
    };
    read().is_ok()
}

/// Where a level changer takes the player: the level and its spot
/// (`CSE_ALifeLevelChanger`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelChangerState {
    pub next_graph_id: u16,
    pub next_node_id: u32,
    /// X-Ray space (metres).
    pub next_position: [f32; 3],
    /// X-Ray's angles (radians: pitch, yaw, roll).
    pub next_angles: [f32; 3],
    /// The level it leads to, such as "jupiter_underground".
    pub level: String,
    /// The named point on it (`level_point_to_change`), if any.
    pub point: String,
    pub silent_mode: bool,
}

/// `CSE_ALifeLevelChanger::STATE_Read` tail (after `CSE_ALifeSpaceRestrictor`).
pub fn read_level_changer_tail(
    r: &mut ByteReader,
    version: u16,
    out: &mut LevelChangerState,
) -> Result<(), ReadError> {
    if version < 34 {
        r.u32()?;
        r.u32()?;
    } else {
        out.next_graph_id = r.u16()?;
        out.next_node_id = r.u32()?;
        out.next_position = [r.f32()?, r.f32()?, r.f32()?];
        out.next_angles = if version <= 53 {
            [0.0, r.f32()?, 0.0]
        } else {
            [r.f32()?, r.f32()?, r.f32()?]
        };
    }
    out.level = r.string_z();
    out.point = r.string_z();
    if version > 116 {
        out.silent_mode = r.u8()? != 0;
    }
    Ok(())
}

/// `CSE_ALifeLevelChanger::STATE_Read` (xrServer_Objects_ALife.cpp), from a
/// spawn object's own data. `None` for data that ends too early, or a changer
/// older than version 34, which keeps no spot.
pub fn read_level_changer_state(data: &[u8], version: u16) -> Option<LevelChangerState> {
    if version < 34 {
        return None;
    }
    let read = || -> Result<LevelChangerState, ShapeError> {
        let mut r = ByteReader::new(data);
        read_alife_object_state(&mut r, version, &mut AlifeObjectState::default())?;
        let mut shapes = Vec::new();
        let mut restrictor_type = 0;
        read_restrictor_state(&mut r, version, false, &mut shapes, &mut restrictor_type)?;
        let mut out = LevelChangerState::default();
        read_level_changer_tail(&mut r, version, &mut out)?;
        Ok(out)
    };
    read().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_changer() {
        // Version 128: the object (as the zone's below, no custom data), no shapes,
        // a restrictor type; then the next vertices, the spot and its angles, and
        // the level and point.
        let mut data = Vec::new();
        data.extend_from_slice(&7u16.to_le_bytes());
        data.extend_from_slice(&1.5f32.to_le_bytes());
        data.extend_from_slice(&1u32.to_le_bytes());
        data.extend_from_slice(&1234u32.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.push(0);
        data.extend_from_slice(&u32::MAX.to_le_bytes());
        data.extend_from_slice(&u32::MAX.to_le_bytes());
        data.push(0);
        data.push(3);
        data.extend_from_slice(&5u16.to_le_bytes());
        data.extend_from_slice(&77u32.to_le_bytes());
        for f in [10.0f32, -2.0, 30.5, 0.0, 1.25, 0.0] {
            data.extend_from_slice(&f.to_le_bytes());
        }
        data.extend_from_slice(b"jupiter_underground\0start\0\x01");
        let changer = read_level_changer_state(&data, 128).expect("a level changer");
        assert_eq!(changer.next_position, [10.0, -2.0, 30.5]);
        assert_eq!(changer.next_angles, [0.0, 1.25, 0.0]);
        assert_eq!(changer.level, "jupiter_underground");
        assert_eq!(changer.point, "start");
        assert!(read_level_changer_state(&data[..20], 128).is_none());
        assert!(read_level_changer_state(&data, 33).is_none());
    }

    #[test]
    fn a_call_of_pripyat_zone() {
        // Version 128: graph vertex, distance, direct control, level vertex, flags,
        // custom data and story ids; one sphere and one box; restrictor type; power,
        // owner and times; the anomalous zone's radius and artefacts; and a visual with
        // its animations.
        let mut data = Vec::new();
        data.extend_from_slice(&7u16.to_le_bytes());
        data.extend_from_slice(&1.5f32.to_le_bytes());
        data.extend_from_slice(&1u32.to_le_bytes());
        data.extend_from_slice(&1234u32.to_le_bytes());
        data.extend_from_slice(&0x20u32.to_le_bytes());
        data.extend_from_slice(b"[logic]\0");
        data.extend_from_slice(&55u32.to_le_bytes());
        data.extend_from_slice(&66u32.to_le_bytes());
        data.extend_from_slice(&[2, 0]);
        for f in [1.0f32, 2.0, 3.0, 4.5] {
            data.extend_from_slice(&f.to_le_bytes());
        }
        data.push(1);
        for f in 0..12 {
            data.extend_from_slice(&(f as f32).to_le_bytes());
        }
        data.push(3);
        data.extend_from_slice(&0.75f32.to_le_bytes());
        for v in [9u32, 10, 20, 5] {
            data.extend_from_slice(&v.to_le_bytes());
        }
        let custom_end = data.len();
        data.extend_from_slice(&30.0f32.to_le_bytes());
        data.extend_from_slice(&2u16.to_le_bytes());
        data.extend_from_slice(&77u32.to_le_bytes());
        data.extend_from_slice(b"dynamics\\fuzz\0\x01idle\0blowout\0");

        let mut zone = ZoneSpawnState::default();
        assert!(read_zone_spawn_state(
            &data,
            128,
            ZoneEntity::Visual,
            &mut zone
        ));
        assert!(
            zone.object.graph_id == 7
                && zone.object.distance == 1.5
                && zone.object.node_id == 1234
                && zone.object.flags == 0x20
        );
        assert!(
            zone.object.custom_data == "[logic]"
                && zone.object.story_id == 55
                && zone.object.spawn_story_id == 66
        );
        assert!(
            zone.shapes.len() == 2
                && zone.shapes[0].kind == SpawnShapeType::Sphere
                && zone.shapes[0].sphere == [1.0, 2.0, 3.0, 4.5]
        );
        assert!(
            zone.shapes[1].kind == SpawnShapeType::Box
                && zone.shapes[1].box_matrix[11] == 11.0
                && zone.restrictor_type == 3
        );
        assert!(
            zone.max_power == 0.75
                && (
                    zone.owner_id,
                    zone.enabled_time,
                    zone.disabled_time,
                    zone.start_time_shift
                ) == (9, 10, 20, 5)
        );
        assert!(
            zone.offline_radius == 30.0
                && zone.artefact_spawn_count == 2
                && zone.artefact_position_offset == 77
        );
        assert!(
            zone.visual == "dynamics\\fuzz"
                && zone.startup_animation == "idle"
                && zone.attack_animation == "blowout"
        );

        // The same data as the plain zone it begins with. Cut short, it doesn't decode.
        let mut custom = ZoneSpawnState::default();
        assert!(
            read_zone_spawn_state(&data[..custom_end], 128, ZoneEntity::Custom, &mut custom)
                && custom.start_time_shift == 5
                && custom.visual.is_empty()
        );
        let mut cut = ZoneSpawnState::default();
        assert!(
            !read_zone_spawn_state(&data[..custom_end - 2], 128, ZoneEntity::Custom, &mut cut)
                && cut.disabled_time == 20
                && cut.start_time_shift == 0
        );
        // A shape that is neither a sphere nor a box.
        assert_eq!(
            read_shapes(&mut ByteReader::new(&[1, 2])).err(),
            Some(ShapeError::UnknownKind(2))
        );
        assert!(read_shapes(&mut ByteReader::new(&[0])).unwrap().is_empty());
    }
}
