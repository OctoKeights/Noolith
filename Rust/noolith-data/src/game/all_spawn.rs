//! The game's spawn (spawns\all.spawn): every object the A-Life simulator
//! starts a new game with, as the server entities' spawn and update packets,
//! grouped in a spawn graph (a group spawns one of its children), the patrol
//! paths, and Call of Pripyat's game graph. The port of
//! `Converter/NoolithData/src/Game/AllSpawn.cpp` (OpenXRay
//! xrGame/alife_spawn_registry.cpp and server_entity_wrapper.cpp).
//!
//! The simulator makes its server objects from these packets as X-Ray does
//! (`CSE_Abstract::Spawn_Read`, then `STATE_Read` and `UPDATE_Read` of the
//! object's class).

use crate::chunks::ByteReader;
use std::collections::{BTreeMap, BTreeSet};

/// `M_SPAWN`.
const SPAWN_MESSAGE: u16 = 1;
/// `M_UPDATE`.
const UPDATE_MESSAGE: u16 = 0;
/// `M_SPAWN_VERSION`.
const SPAWN_VERSION_FLAG: u16 = 1 << 5;

/// `CSE_Abstract::Spawn_Read`: a server entity's spawn packet, up to its own
/// state (positions in X-Ray space).
#[derive(Clone, Debug, PartialEq)]
pub struct SpawnEntity {
    /// `s_name`.
    pub section: String,
    /// `s_name_replace`.
    pub name: String,
    pub game_id: u8,
    pub rp: u8,
    pub position: [f32; 3],
    pub angles: [f32; 3],
    pub respawn_time: u16,
    pub id: u16,
    pub parent: u16,
    pub phantom: u16,
    pub flags: u16,
    pub version: u16,
    pub game_type: u16,
    pub script_version: u16,
    pub spawn_id: u16,
    pub client_data: Vec<u8>,
    /// What its class's `STATE_Read` reads.
    pub state: Vec<u8>,
    /// What its class's `UPDATE_Read` reads (after the `M_UPDATE` header).
    pub update: Vec<u8>,
}

impl Default for SpawnEntity {
    fn default() -> SpawnEntity {
        SpawnEntity {
            section: String::new(),
            name: String::new(),
            game_id: 0,
            rp: 0xFE,
            position: [0.0; 3],
            angles: [0.0; 3],
            respawn_time: 0,
            id: 0xFFFF,
            parent: 0xFFFF,
            phantom: 0xFFFF,
            flags: 0,
            version: 0,
            game_type: 0,
            script_version: 0,
            spawn_id: 0xFFFF,
            client_data: Vec::new(),
            state: Vec::new(),
            update: Vec::new(),
        }
    }
}

fn read_entity(data: &[u8]) -> Result<Option<SpawnEntity>, String> {
    let mut r = ByteReader::new(data);
    if r.u16()? != SPAWN_MESSAGE {
        return Ok(None);
    }
    let mut out = SpawnEntity {
        section: r.string_z(),
        name: r.string_z(),
        ..SpawnEntity::default()
    };
    out.game_id = r.u8()?;
    out.rp = r.u8()?;
    out.position = r.get()?;
    out.angles = r.get()?;
    out.respawn_time = r.u16()?;
    out.id = r.u16()?;
    out.parent = r.u16()?;
    out.phantom = r.u16()?;
    out.flags = r.u16()?;
    out.version = if out.flags & SPAWN_VERSION_FLAG != 0 {
        r.u16()?
    } else {
        0
    };
    if out.version == 0 {
        return Ok(None);
    }
    if out.version > 120 {
        out.game_type = r.u16()?;
    }
    if out.version > 69 {
        out.script_version = r.u16()?;
    }
    if out.version > 70 {
        let client_size = if out.version > 93 {
            usize::from(r.u16()?)
        } else {
            usize::from(r.u8()?)
        };
        out.client_data = r.array(client_size)?;
    }
    if out.version > 79 {
        out.spawn_id = r.u16()?;
    }
    if out.version < 112 {
        if out.version > 82 {
            r.f32()?; // spawn probability
        }
        if out.version > 83 {
            r.u32()?; // spawn flags
            r.string_z(); // spawn control
            r.u32()?; // max spawn count
            r.u32()?; // spawn count
            r.skip(8)?; // last spawn time
        }
        if out.version > 84 {
            r.skip(16)?; // min and max spawn interval
        }
    }
    let state_size = usize::from(r.u16()?); // counts itself
    let length = state_size.saturating_sub(2).min(r.remaining());
    out.state = r.array(length)?;
    Ok(Some(out))
}

/// Reads a spawn packet (beginning with `M_SPAWN`). Returns nothing if it
/// doesn't decode.
pub fn read_spawn_entity(data: &[u8]) -> Option<SpawnEntity> {
    read_entity(data).ok().flatten()
}

/// `CPatrolPoint` (X-Ray space).
#[derive(Clone, Debug, PartialEq)]
pub struct PatrolPoint {
    pub name: String,
    pub position: [f32; 3],
    pub flags: u32,
    pub level_vertex: u32,
    pub game_vertex: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatrolLink {
    pub from: u32,
    pub to: u32,
    pub weight: f32,
}

/// `CPatrolPath`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PatrolPath {
    pub name: String,
    pub points: Vec<PatrolPoint>,
    pub links: Vec<PatrolLink>,
}

/// `CALifeSpawnHeader`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub version: u32,
    pub guid: [u8; 16],
    pub graph_guid: [u8; 16],
    pub spawn_count: u32,
    pub level_count: u32,
}

/// A vertex of the spawn graph: an object to spawn, or a group of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Spawn {
    /// `_SPAWN_ID`.
    pub id: u16,
    pub entity: SpawnEntity,
    /// Spawn id and weight.
    pub children: Vec<(u16, f32)>,
}

#[derive(Clone, Debug, Default)]
pub struct AllSpawn {
    header: Header,
    spawns: Vec<Spawn>,
    by_id: BTreeMap<u16, usize>,
    patrols: BTreeMap<String, PatrolPath>,
    game_graph: Vec<u8>,
    artefact_spawns: Vec<u8>,
}

/// Returns a packet kept in a chunk: a u16 size, then the packet.
fn packet_in<'a>(mut chunk: ByteReader<'a>) -> Result<ByteReader<'a>, String> {
    let count = usize::from(chunk.u16()?);
    Ok(chunk.sub(count.min(chunk.remaining()))?)
}

impl AllSpawn {
    /// Parses all.spawn. Returns false if it doesn't decode.
    pub fn read(&mut self, data: &[u8]) -> bool {
        self.spawns.clear();
        self.by_id.clear();
        self.patrols.clear();
        self.game_graph.clear();
        self.artefact_spawns.clear();
        self.read_chunks(data).unwrap_or(false)
    }

    fn read_chunks(&mut self, data: &[u8]) -> Result<bool, String> {
        let file = ByteReader::new(data);
        // Chunk 0: `CALifeSpawnHeader`.
        let Some(mut h) = file.chunk(0) else {
            return Ok(false);
        };
        self.header.version = h.u32()?;
        self.header.guid = h.get()?;
        self.header.graph_guid = h.get()?;
        self.header.spawn_count = h.u32()?;
        self.header.level_count = h.u32()?;
        // Chunk 1: the spawn graph (`CGraphAbstractSerialize`: 0 = count, 1 = vertices,
        // 2 = edges).
        let Some(graph) = file.chunk(1) else {
            return Ok(false);
        };
        if let Some(vertices) = graph.chunk(1) {
            for vertex in vertices.sub_chunks() {
                let (Some(mut id_chunk), Some(wrapper)) = (vertex.chunk(0), vertex.chunk(1)) else {
                    continue;
                };
                let id = id_chunk.u16()?;
                // `CServerEntityWrapper::load`: chunk 0 is the spawn packet, and chunk 1 the
                // update packet.
                let Some(spawn_chunk) = wrapper.chunk(0) else {
                    continue;
                };
                let Some(mut entity) = read_spawn_entity(packet_in(spawn_chunk)?.data()) else {
                    continue;
                };
                if let Some(update_chunk) = wrapper.chunk(1) {
                    let mut update = packet_in(update_chunk)?;
                    if update.remaining() >= 2 && update.u16()? == UPDATE_MESSAGE {
                        entity.update = update.rest().to_vec();
                    }
                }
                self.by_id.insert(id, self.spawns.len());
                self.spawns.push(Spawn {
                    id,
                    entity,
                    children: Vec::new(),
                });
            }
        }
        if let Some(mut e) = graph.chunk(2) {
            while e.remaining() >= 6 {
                let from = e.u16()?;
                let count = e.u32()? as usize;
                e.need_items(count, 6)?;
                let known = self.by_id.get(&from).copied();
                for _ in 0..count {
                    let to = e.u16()?;
                    let weight = e.f32()?;
                    if let Some(index) = known {
                        self.spawns[index].children.push((to, weight));
                    }
                }
            }
        }
        // Chunk 2: the artefact spawn positions.
        if let Some(artefacts) = file.chunk(2) {
            self.artefact_spawns = artefacts.data().to_vec();
        }
        // Chunk 3: the patrol paths (`CPatrolPathStorage`). Chunk 1 holds one chunk per
        // path, each with its name (chunk 0) and its graph of points (chunk 1: 1 =
        // vertices, 2 = links).
        if let Some(paths) = file.chunk(3).and_then(|storage| storage.chunk(1)) {
            for path in paths.sub_chunks() {
                let (Some(mut name_chunk), Some(points)) = (path.chunk(0), path.chunk(1)) else {
                    continue;
                };
                let mut p = PatrolPath {
                    name: name_chunk.string_z(),
                    ..PatrolPath::default()
                };
                let mut index_of: BTreeMap<u32, u32> = BTreeMap::new();
                if let Some(vertices) = points.chunk(1) {
                    for vertex in vertices.sub_chunks() {
                        let (Some(mut id_chunk), Some(mut point_chunk)) =
                            (vertex.chunk(0), vertex.chunk(1))
                        else {
                            continue;
                        };
                        let id = id_chunk.u32()?;
                        let point = PatrolPoint {
                            name: point_chunk.string_z(),
                            position: point_chunk.get()?,
                            flags: point_chunk.u32()?,
                            level_vertex: point_chunk.u32()?,
                            game_vertex: point_chunk.u16()?,
                        };
                        index_of.insert(id, p.points.len() as u32);
                        p.points.push(point);
                    }
                }
                if let Some(mut l) = points.chunk(2) {
                    while l.remaining() >= 8 {
                        let from = l.u32()?;
                        let count = l.u32()? as usize;
                        l.need_items(count, 8)?;
                        for _ in 0..count {
                            let to = l.u32()?;
                            let weight = l.f32()?;
                            let (Some(&from), Some(&to)) = (index_of.get(&from), index_of.get(&to))
                            else {
                                continue;
                            };
                            p.links.push(PatrolLink { from, to, weight });
                        }
                    }
                }
                self.patrols.insert(p.name.clone(), p);
            }
        }
        // Chunk 4: Call of Pripyat's game graph.
        if let Some(g) = file.chunk(4) {
            self.game_graph = g.data().to_vec();
        }
        Ok(!self.spawns.is_empty())
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    pub fn spawns(&self) -> &[Spawn] {
        &self.spawns
    }

    pub fn find(&self, id: u16) -> Option<&Spawn> {
        self.by_id.get(&id).map(|&index| &self.spawns[index])
    }

    /// `CALifeSpawnRegistry::build_root_spawns`: returns the vertices nothing leads
    /// to.
    pub fn roots(&self) -> Vec<u16> {
        let children: BTreeSet<u16> = self
            .spawns
            .iter()
            .flat_map(|s| s.children.iter().map(|c| c.0))
            .collect();
        self.spawns
            .iter()
            .filter(|s| !children.contains(&s.id))
            .map(|s| s.id)
            .collect()
    }

    /// `CALifeSpawnRegistry::fill_new_spawns` for a new game: returns the spawns
    /// that come in (a group gives one of its children, picked by weight with
    /// `random(weight sum)`). `random(n)` returns 0..n.
    pub fn new_game_spawns(&self, random: &mut dyn FnMut(f32) -> f32) -> Vec<u16> {
        let mut out = Vec::new();
        for root in self.roots() {
            self.fill(root, &mut out, random);
        }
        out
    }

    fn fill(&self, id: u16, out: &mut Vec<u16>, random: &mut dyn FnMut(f32) -> f32) {
        let Some(s) = self.find(id) else { return };
        if s.children.is_empty() {
            out.push(s.id);
            return;
        }
        // `flSpawnSingleItemOnly` (set for every spawn): one child, by weight.
        let mut sum = 0.0f32;
        for child in &s.children {
            sum += child.1;
        }
        let pick = random(sum);
        let mut accumulator = 0.0f32;
        for child in &s.children {
            accumulator += child.1;
            if accumulator > pick {
                self.fill(child.0, out, random);
                return;
            }
        }
    }

    pub fn patrols(&self) -> &BTreeMap<String, PatrolPath> {
        &self.patrols
    }

    /// Returns Call of Pripyat's game graph (chunk 4), or empty for the games that
    /// keep it in game.graph.
    pub fn game_graph(&self) -> &[u8] {
        &self.game_graph
    }

    /// Returns the artefact spawn positions (chunk 2), as they are.
    pub fn artefact_spawns(&self) -> &[u8] {
        &self.artefact_spawns
    }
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

    fn with_length(data: &[u8]) -> Vec<u8> {
        [&(data.len() as u16).to_le_bytes()[..], data].concat()
    }

    /// Makes a spawn packet of version 128.
    fn spawn_packet(section: &str, name: &str, state: &[u8]) -> Vec<u8> {
        let mut out = SPAWN_MESSAGE.to_le_bytes().to_vec();
        out.extend_from_slice(section.as_bytes());
        out.push(0);
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        out.extend_from_slice(&[0, 0xFE]);
        for value in [1.0f32, 2.0, 3.0, 0.0, 0.5, 0.0] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        // Respawn, id, parent, phantom, flags, version, game type and script version.
        for value in [
            0u16,
            0xFFFF,
            0xFFFF,
            0xFFFF,
            SPAWN_VERSION_FLAG | 1,
            128,
            1,
            12,
        ] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&with_length(b"cd")); // client data
        out.extend_from_slice(&77u16.to_le_bytes()); // spawn id
        out.extend_from_slice(&((state.len() + 2) as u16).to_le_bytes());
        out.extend_from_slice(state);
        out
    }

    #[test]
    fn a_spawn_packet() {
        let packet = spawn_packet("stalker", "esc_wolf", b"state bytes");
        let entity = read_spawn_entity(&packet).unwrap();
        assert!(
            entity.section == "stalker"
                && entity.name == "esc_wolf"
                && entity.version == 128
                && entity.spawn_id == 77
                && entity.script_version == 12
        );
        assert!(
            entity.position == [1.0, 2.0, 3.0]
                && entity.angles == [0.0, 0.5, 0.0]
                && entity.client_data == b"cd"
                && entity.state == b"state bytes"
        );
        // A packet that ends early doesn't read, and nor does another message.
        assert!(
            read_spawn_entity(&packet[..20]).is_none()
                && read_spawn_entity(&[0, 0, 1, 2, 3]).is_none()
        );
        // A state said to be longer than the packet is what is left.
        let mut long = spawn_packet("a", "b", b"xy");
        let at = long.len() - 4;
        long[at..at + 2].copy_from_slice(&500u16.to_le_bytes());
        assert_eq!(read_spawn_entity(&long).unwrap().state, b"xy");
    }

    fn file() -> Vec<u8> {
        let mut header = 10u32.to_le_bytes().to_vec();
        header.extend_from_slice(&[7u8; 16]);
        header.extend_from_slice(&[9u8; 16]);
        header.extend_from_slice(&4u32.to_le_bytes());
        header.extend_from_slice(&1u32.to_le_bytes());
        let vertex = |id: u16, name: &str, update: &[u8]| {
            let wrapper = [
                chunk(0, &with_length(&spawn_packet("stalker", name, b"s"))),
                chunk(1, &with_length(update)),
            ]
            .concat();
            [chunk(0, &id.to_le_bytes()), chunk(1, &wrapper)].concat()
        };
        // 0 is a group of 1 (weight 1) and 2 (weight 3); 3 stands alone.
        let vertices = [
            chunk(0, &vertex(0, "group", b"\0\0")),
            chunk(1, &vertex(1, "one", b"\0\0upd")),
            chunk(2, &vertex(2, "two", b"\x05\0no")),
            chunk(3, &vertex(3, "alone", b"")),
        ]
        .concat();
        let mut edges = 0u16.to_le_bytes().to_vec();
        edges.extend_from_slice(&2u32.to_le_bytes());
        for (to, weight) in [(1u16, 1.0f32), (2, 3.0)] {
            edges.extend_from_slice(&to.to_le_bytes());
            edges.extend_from_slice(&weight.to_le_bytes());
        }
        let graph = [
            chunk(0, &4u32.to_le_bytes()),
            chunk(1, &vertices),
            chunk(2, &edges),
        ]
        .concat();

        let point = |name: &str, x: f32| {
            let mut out = name.as_bytes().to_vec();
            out.push(0);
            for value in [x, 0.0, 0.0] {
                out.extend_from_slice(&value.to_le_bytes());
            }
            out.extend_from_slice(&1u32.to_le_bytes());
            out.extend_from_slice(&1234u32.to_le_bytes());
            out.extend_from_slice(&56u16.to_le_bytes());
            out
        };
        let points: Vec<u8> = [
            (10u32, point("wp00", 0.0)),
            (20, point("wp01|a=idle", 10.0)),
        ]
        .iter()
        .enumerate()
        .flat_map(|(i, (id, data))| {
            chunk(
                i as u32,
                &[chunk(0, &id.to_le_bytes()), chunk(1, data)].concat(),
            )
        })
        .collect();
        let mut links = Vec::new();
        for (from, to, weight) in [(10u32, 20u32, 1.0f32), (20, 10, 0.5), (20, 99, 1.0)] {
            links.extend_from_slice(&from.to_le_bytes());
            links.extend_from_slice(&1u32.to_le_bytes());
            links.extend_from_slice(&to.to_le_bytes());
            links.extend_from_slice(&weight.to_le_bytes());
        }
        let path = [
            chunk(0, b"esc_patrol\0"),
            chunk(1, &[chunk(1, &points), chunk(2, &links)].concat()),
        ]
        .concat();
        let patrols = [chunk(0, &1u32.to_le_bytes()), chunk(1, &chunk(0, &path))].concat();
        [
            chunk(0, &header),
            chunk(1, &graph),
            chunk(2, b"artefacts"),
            chunk(3, &patrols),
            chunk(4, b"graph"),
        ]
        .concat()
    }

    #[test]
    fn the_spawn_graph() {
        let mut spawn = AllSpawn::default();
        assert!(spawn.read(&file()));
        assert_eq!(
            *spawn.header(),
            Header {
                version: 10,
                guid: [7; 16],
                graph_guid: [9; 16],
                spawn_count: 4,
                level_count: 1
            }
        );
        assert_eq!(spawn.spawns().len(), 4);
        assert!(spawn.find(1).unwrap().entity.name == "one" && spawn.find(9).is_none());
        // The update packet without its `M_UPDATE` header. One that isn't an update is
        // left out.
        assert!(
            spawn.find(1).unwrap().entity.update == b"upd"
                && spawn.find(2).unwrap().entity.update.is_empty()
                && spawn.find(0).unwrap().entity.update.is_empty()
        );
        assert_eq!(spawn.find(0).unwrap().children, [(1, 1.0), (2, 3.0)]);
        assert_eq!(spawn.roots(), [0, 3]);
        // A new game: the group gives one child by weight (`random(4)` under 1: the
        // first), and what stands alone comes in.
        assert_eq!(spawn.new_game_spawns(&mut |sum| sum * 0.2), [1, 3]);
        assert_eq!(spawn.new_game_spawns(&mut |sum| sum * 0.5), [2, 3]);
        assert!(spawn.game_graph() == b"graph" && spawn.artefact_spawns() == b"artefacts");

        let path = &spawn.patrols()["esc_patrol"];
        assert!(
            path.points.len() == 2
                && path.points[1].name == "wp01|a=idle"
                && path.points[1].position == [10.0, 0.0, 0.0]
        );
        assert!(
            path.points[0].flags == 1
                && path.points[0].level_vertex == 1234
                && path.points[0].game_vertex == 56
        );
        // Links are between points, not the file's ids, and one to an id that isn't
        // there is dropped.
        assert_eq!(
            path.links,
            [
                PatrolLink {
                    from: 0,
                    to: 1,
                    weight: 1.0
                },
                PatrolLink {
                    from: 1,
                    to: 0,
                    weight: 0.5
                }
            ]
        );

        // Not a spawn file, and one without objects.
        assert!(!spawn.read(b"junk") && spawn.spawns().is_empty());
        let whole = file();
        assert!(!spawn.read(&whole[..8 + 44]));
    }
}
