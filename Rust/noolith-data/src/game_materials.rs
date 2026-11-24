//! X-Ray's game materials (gamemtl.xr): the physical surface types that level
//! collision triangles, models and characters refer to, and the sounds and
//! particles played when two of them meet (footsteps, impacts, breaking). The
//! port of `Converter/NoolithData/src/GameMaterials.cpp` (OpenXRay
//! xrMaterialSystem/GameMtlLib.cpp).
//!
//! Level collision (level.cform) stores each triangle's material id
//! (`index_of_id` gives its index, as `CLevel::Load_GameSpecific_CFORM` does),
//! and material pairs refer to materials by id too.

use crate::chunks::{ByteReader, ReadError};
use crate::text::lower;

const GAMEMTLS_CHUNK_MTLS: u32 = 0x1002;
const GAMEMTLS_CHUNK_MTLS_PAIR: u32 = 0x1003;
const GAMEMTL_CHUNK_MAIN: u32 = 0x1000;
const GAMEMTL_CHUNK_FLAGS: u32 = 0x1001;
const GAMEMTL_CHUNK_PHYSICS: u32 = 0x1002;
const GAMEMTL_CHUNK_FACTORS: u32 = 0x1003;
const GAMEMTL_CHUNK_FLOTATION: u32 = 0x1004;
const GAMEMTL_CHUNK_INJURIOUS: u32 = 0x1006;
const GAMEMTL_CHUNK_DENSITY: u32 = 0x1007;
const GAMEMTLPAIR_CHUNK_PAIR: u32 = 0x1000;
const GAMEMTLPAIR_CHUNK_BREAKING: u32 = 0x1002;
const GAMEMTLPAIR_CHUNK_STEP: u32 = 0x1003;
const GAMEMTLPAIR_CHUNK_COLLIDE: u32 = 0x1005;

#[derive(Clone, Debug, PartialEq)]
pub struct GameMaterial {
    pub id: u32,
    /// Such as "materials\\earth".
    pub name: String,
    pub flags: u32,
    pub friction: f32,
    pub damping: f32,
    pub spring: f32,
    pub bounce_start_velocity: f32,
    pub bouncing: f32,
    /// 1 for no slow-down when walking through it.
    pub flotation: f32,
    pub sound_occlusion: f32,
    /// `fShootFactor`: the armour piercing a bullet needs to go through (0 for shot
    /// through freely).
    pub shoot_factor: f32,
    pub bounce_damage_factor: f32,
    /// How much sight passes through (bushes, grass).
    pub vis_transparency: f32,
    /// The health lost per second standing in it.
    pub injurious_speed: f32,
    /// The speed a bullet loses per metre inside it (Clear Sky on).
    pub density_factor: f32,
}

impl GameMaterial {
    pub const BREAKABLE: u32 = 1 << 0;
    pub const BOUNCEABLE: u32 = 1 << 2;
    pub const BLOODMARK: u32 = 1 << 4;
    pub const CLIMBABLE: u32 = 1 << 5;
    pub const PASSABLE: u32 = 1 << 7;
    pub const DYNAMIC: u32 = 1 << 8;
    pub const LIQUID: u32 = 1 << 9;
    pub const SUPPRESS_SHADOWS: u32 = 1 << 10;
    pub const SUPPRESS_WALLMARKS: u32 = 1 << 11;
    pub const ACTOR_OBSTACLE: u32 = 1 << 12;
    pub const NO_RICOCHET: u32 = 1 << 13;
    pub const INJURIOUS: u32 = 1 << 28;
    pub const SHOOTABLE: u32 = 1 << 29;
    pub const TRANSPARENT: u32 = 1 << 30;
    pub const SLOW_DOWN: u32 = 1 << 31;
}

impl Default for GameMaterial {
    fn default() -> GameMaterial {
        GameMaterial {
            id: 0,
            name: String::new(),
            flags: 0,
            friction: 1.0,
            damping: 1.0,
            spring: 1.0,
            bounce_start_velocity: 0.0,
            bouncing: 0.0,
            flotation: 1.0,
            sound_occlusion: 0.0,
            shoot_factor: 0.0,
            bounce_damage_factor: 1.0,
            vis_transparency: 0.0,
            injurious_speed: 0.0,
            density_factor: 0.0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameMaterialPair {
    /// Material ids.
    pub mtl0: u32,
    pub mtl1: u32,
    /// Such as "material\\actor\\step\\n_earth_1".
    pub step_sounds: Vec<String>,
    /// X-Ray also uses these for running steps.
    pub breaking_sounds: Vec<String>,
    pub collide_sounds: Vec<String>,
    pub collide_particles: Vec<String>,
    pub collide_marks: Vec<String>,
}

/// Splits a comma-separated list as X-Ray's `_GetItem` does, with the spaces
/// around items trimmed.
fn split_list(text: &str) -> Vec<String> {
    text.split(',')
        .map(|item| item.trim_matches([' ', '\t']))
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

#[derive(Clone, Debug, Default)]
pub struct GameMaterialLibrary {
    materials: Vec<GameMaterial>,
    pairs: Vec<GameMaterialPair>,
    /// index0 * count + index1 to the pair index.
    pair_table: Vec<Option<usize>>,
}

/// Reads a material: its id and name, and the flags, physics, factors,
/// flotation, injurious speed and density that it has chunks for.
fn read_material(c: ByteReader) -> Result<GameMaterial, ReadError> {
    let mut m = GameMaterial::default();
    let mut main = c.require_chunk(GAMEMTL_CHUNK_MAIN, "game material main")?;
    m.id = main.u32()?;
    m.name = main.string_z();
    if let Some(mut f) = c.chunk(GAMEMTL_CHUNK_FLAGS) {
        m.flags = f.u32()?;
    }
    if let Some(mut p) = c.chunk(GAMEMTL_CHUNK_PHYSICS).filter(|p| p.size() >= 8) {
        m.friction = p.f32()?;
        m.damping = p.f32()?;
        if p.remaining() >= 12 {
            m.spring = p.f32()?;
            m.bounce_start_velocity = p.f32()?;
            m.bouncing = p.f32()?;
        }
    }
    if let Some(mut f) = c.chunk(GAMEMTL_CHUNK_FACTORS).filter(|f| f.size() >= 16) {
        m.shoot_factor = f.f32()?;
        m.bounce_damage_factor = f.f32()?;
        m.vis_transparency = f.f32()?;
        m.sound_occlusion = f.f32()?;
    }
    if let Some(mut f) = c.chunk(GAMEMTL_CHUNK_FLOTATION).filter(|f| f.size() >= 4) {
        m.flotation = f.f32()?;
    }
    if let Some(mut f) = c.chunk(GAMEMTL_CHUNK_INJURIOUS).filter(|f| f.size() >= 4) {
        m.injurious_speed = f.f32()?;
    }
    if let Some(mut f) = c.chunk(GAMEMTL_CHUNK_DENSITY).filter(|f| f.size() >= 4) {
        m.density_factor = f.f32()?;
    }
    Ok(m)
}

/// Reads a material pair: its two materials and its sound, particle and mark
/// lists. The pair id, parent id and own-property mask follow the materials;
/// the game uses the stored lists as they are.
fn read_pair(c: ByteReader) -> Result<GameMaterialPair, ReadError> {
    let mut p = GameMaterialPair::default();
    let mut head = c.require_chunk(GAMEMTLPAIR_CHUNK_PAIR, "material pair")?;
    p.mtl0 = head.u32()?;
    p.mtl1 = head.u32()?;
    if let Some(mut b) = c.chunk(GAMEMTLPAIR_CHUNK_BREAKING) {
        p.breaking_sounds = split_list(&b.string_z());
    }
    if let Some(mut s) = c.chunk(GAMEMTLPAIR_CHUNK_STEP) {
        p.step_sounds = split_list(&s.string_z());
    }
    if let Some(mut collide) = c.chunk(GAMEMTLPAIR_CHUNK_COLLIDE) {
        p.collide_sounds = split_list(&collide.string_z());
        p.collide_particles = split_list(&collide.string_z());
        p.collide_marks = split_list(&collide.string_z());
    }
    Ok(p)
}

impl GameMaterialLibrary {
    /// Parses gamemtl.xr. Returns an error on malformed data.
    pub fn load(&mut self, data: &[u8]) -> Result<(), ReadError> {
        self.materials.clear();
        self.pairs.clear();
        let root = ByteReader::new(data);
        if let Some(materials) = root.chunk(GAMEMTLS_CHUNK_MTLS) {
            self.materials = materials
                .sub_chunks()
                .map(read_material)
                .collect::<Result<_, _>>()?;
        }
        if let Some(pairs) = root.chunk(GAMEMTLS_CHUNK_MTLS_PAIR) {
            self.pairs = pairs
                .sub_chunks()
                .map(read_pair)
                .collect::<Result<_, _>>()?;
        }
        let count = self.materials.len();
        let mut table = vec![None; count * count];
        for (i, pair) in self.pairs.iter().enumerate() {
            if let (Some(a), Some(b)) = (self.index_of_id(pair.mtl0), self.index_of_id(pair.mtl1)) {
                table[a * count + b] = Some(i);
                table[b * count + a] = Some(i);
            }
        }
        self.pair_table = table;
        Ok(())
    }

    pub fn materials(&self) -> &[GameMaterial] {
        &self.materials
    }

    pub fn pairs(&self) -> &[GameMaterialPair] {
        &self.pairs
    }

    /// Returns the index (file order) of the material with this name, in any case
    /// and with `/` or `\` separators.
    pub fn index_of(&self, name: &str) -> Option<usize> {
        let key = lower(name).replace('/', "\\");
        self.materials
            .iter()
            .position(|material| lower(&material.name).replace('/', "\\") == key)
    }

    /// Returns the index of the material with this id.
    pub fn index_of_id(&self, id: u32) -> Option<usize> {
        self.materials.iter().position(|material| material.id == id)
    }

    /// Returns the pair for two materials given by index.
    pub fn pair(&self, index0: usize, index1: usize) -> Option<&GameMaterialPair> {
        let count = self.materials.len();
        if index0 >= count || index1 >= count {
            return None;
        }
        self.pair_table[index0 * count + index1].map(|pair| &self.pairs[pair])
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

    fn material(id: u32, name: &str, flags: u32, shoot: f32) -> Vec<u8> {
        let main = [&id.to_le_bytes()[..], name.as_bytes(), &[0]].concat();
        let factors: Vec<u8> = [shoot, 0.5, 0.25, 0.75]
            .iter()
            .flat_map(|f| f.to_le_bytes())
            .collect();
        let physics: Vec<u8> = [0.8f32, 0.1].iter().flat_map(|f| f.to_le_bytes()).collect();
        [
            chunk(GAMEMTL_CHUNK_MAIN, &main),
            chunk(GAMEMTL_CHUNK_FLAGS, &flags.to_le_bytes()),
            chunk(GAMEMTL_CHUNK_PHYSICS, &physics),
            chunk(GAMEMTL_CHUNK_FACTORS, &factors),
            chunk(GAMEMTL_CHUNK_FLOTATION, &0.4f32.to_le_bytes()),
        ]
        .concat()
    }

    #[test]
    fn materials_and_their_pairs() {
        let materials = [
            chunk(
                0,
                &material(7, "materials\\Earth", GameMaterial::BLOODMARK, 0.9),
            ),
            chunk(
                1,
                &material(
                    3,
                    "default_object",
                    GameMaterial::DYNAMIC | GameMaterial::SHOOTABLE,
                    0.0,
                ),
            ),
        ]
        .concat();
        let head: Vec<u8> = [3u32, 7, 0, 0xFFFF_FFFF, 0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let pair = [
            chunk(GAMEMTLPAIR_CHUNK_PAIR, &head),
            chunk(GAMEMTLPAIR_CHUNK_STEP, b"step\\a , step\\b,\0"),
            chunk(GAMEMTLPAIR_CHUNK_BREAKING, b"\0"),
            chunk(GAMEMTLPAIR_CHUNK_COLLIDE, b"hit\\1\0dust, sparks\0\0"),
        ]
        .concat();
        let file = [
            chunk(0x1000, &1u16.to_le_bytes()),
            chunk(GAMEMTLS_CHUNK_MTLS, &materials),
            chunk(GAMEMTLS_CHUNK_MTLS_PAIR, &chunk(0, &pair)),
        ]
        .concat();

        let mut library = GameMaterialLibrary::default();
        library.load(&file).unwrap();
        assert_eq!(library.materials().len(), 2);
        let earth = &library.materials()[0];
        assert!(
            earth.id == 7
                && earth.name == "materials\\Earth"
                && earth.flags == GameMaterial::BLOODMARK
        );
        assert_eq!(
            (
                earth.friction,
                earth.damping,
                earth.shoot_factor,
                earth.bounce_damage_factor,
                earth.vis_transparency,
                earth.sound_occlusion,
                earth.flotation
            ),
            (0.8, 0.1, 0.9, 0.5, 0.25, 0.75, 0.4)
        );
        // Chunks the file doesn't have.
        assert_eq!((earth.injurious_speed, earth.density_factor), (0.0, 0.0));
        assert_eq!(
            (
                library.index_of("MATERIALS\\earth"),
                library.index_of("none"),
                library.index_of_id(3),
                library.index_of_id(9)
            ),
            (Some(0), None, Some(1), None)
        );

        // The pair is found from either side, by index.
        let pair = library.pair(0, 1).unwrap();
        assert!(
            library.pair(1, 0) == Some(pair)
                && library.pair(0, 0).is_none()
                && library.pair(0, 2).is_none()
        );
        assert_eq!(pair.step_sounds, ["step\\a", "step\\b"]);
        assert!(
            pair.breaking_sounds.is_empty()
                && pair.collide_sounds == ["hit\\1"]
                && pair.collide_particles == ["dust", "sparks"]
                && pair.collide_marks.is_empty()
        );

        // A material without its main chunk is an error.
        let broken = chunk(
            GAMEMTLS_CHUNK_MTLS,
            &chunk(0, &chunk(GAMEMTL_CHUNK_FLAGS, &0u32.to_le_bytes())),
        );
        assert_eq!(
            library.load(&broken),
            Err(ReadError::MissingChunk("game material main".to_string()))
        );
        library.load(b"").unwrap();
        assert!(library.materials().is_empty() && library.pairs().is_empty());

        // Full 20-byte GAMEMTL_CHUNK_PHYSICS carries spring, bounce start speed, and bouncing.
        let main = [&11u32.to_le_bytes()[..], b"materials\\metal\0"].concat();
        let phys20: Vec<u8> = [1.0f32, 1.0, 0.9, 2.5, 0.35]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let full = chunk(
            GAMEMTLS_CHUNK_MTLS,
            &chunk(
                0,
                &[
                    chunk(GAMEMTL_CHUNK_MAIN, &main),
                    chunk(GAMEMTL_CHUNK_FLAGS, &GameMaterial::BOUNCEABLE.to_le_bytes()),
                    chunk(GAMEMTL_CHUNK_PHYSICS, &phys20),
                ]
                .concat(),
            ),
        );
        library.load(&full).unwrap();
        let metal = &library.materials()[0];
        assert_eq!(
            (metal.spring, metal.bounce_start_velocity, metal.bouncing),
            (0.9, 2.5, 0.35)
        );
    }
}
