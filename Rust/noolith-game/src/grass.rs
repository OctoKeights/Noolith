//! The level's grass and other detail objects (levels/<name>/level.details),
//! placed around the camera like X-Ray's detail manager: in blocks of 8 x 8
//! slots (16 m), made when the camera comes within the Grass distance and
//! dropped again when it leaves. Each slot is filled the way the game does it
//! (`DetailData::generate_slot`: the same random sequences, density maps and
//! scale range), on the level's collision surface ([`Surfaces`]). The port of
//! `UNoolithGrassComponent`'s placement on the CPU (NoolithGrass.cpp), on the
//! `unreal-last` branch; its GPU placement (NoolithGpuGrass.cpp,
//! NoolithGrass.usf) gives the same instances, and isn't ported yet. All in
//! the converter's space (cm, Z up).

use std::collections::HashMap;
use std::path::Path;

use noolith_data::details::{DetailData, DetailInstance, DetailObject};
use noolith_data::mesh::{Mesh, read_nmesh};

use crate::surfaces::{Skip, Surfaces};

/// Slots along a block's side.
pub const BLOCK_SLOTS: i32 = 8;
/// A slot's side, cm.
pub const SLOT_SIZE: f32 = 200.0;
/// A block's side, cm.
pub const BLOCK_SIZE: f32 = BLOCK_SLOTS as f32 * SLOT_SIZE;
/// How long blocks may take to make in a frame, seconds.
pub const BUILD_BUDGET: f64 = 0.004;

/// The farthest the grass casts shadows, m: as far as it's ever drawn.
pub const MAX_SHADOW_DISTANCE: f32 = 300.0;

/// The player's settings for the grass, and Unreal's console variables for
/// its shadows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrassSettings {
    /// How far grass is drawn, m (Grass distance; the game draws it to about
    /// 50 to 75 m).
    pub distance: f32,
    /// The spacing, m, as the game's r__detail_density (Grass spacing; 0.2
    /// dense to 0.6 sparse).
    pub density: f32,
    /// `noolith.GrassShadows`: the grass casts shadows (the game's
    /// r2_sun_details).
    pub shadows: bool,
    /// `noolith.GrassShadowDistance`, m: how far the grass casts shadows.
    /// The game drew grass into the sun's near cascade only, and Unreal to
    /// 25 m; here all of it does (Sam's call, 20 November 2026).
    pub shadow_distance: f32,
}

impl Default for GrassSettings {
    fn default() -> Self {
        GrassSettings {
            distance: 60.0,
            density: 0.3,
            shadows: true,
            shadow_distance: MAX_SHADOW_DISTANCE,
        }
    }
}

/// A block of slots, by its position in the grid of blocks.
pub type BlockKey = (i32, i32);

/// What changed round the camera.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GrassChanges {
    /// Blocks out of range, to drop.
    pub dropped: Vec<BlockKey>,
    /// Blocks in range not made yet, nearest first.
    pub wanted: Vec<BlockKey>,
    /// Blocks that start (true) or stop casting shadows.
    pub shadows: Vec<(BlockKey, bool)>,
}

/// A detail object placed: where (cm, on the ground), turned about Z
/// (radians) and scaled.
pub type GrassInstance = DetailInstance;

/// Fast precomputed `(sin, cos, scale)` variant of [`place`] avoiding per-vertex trig.
#[inline]
pub fn place_precomputed(
    sin: f32,
    cos: f32,
    scale: f32,
    position: [f32; 3],
    point: [f32; 3],
) -> [f32; 3] {
    let [x, y, z] = point.map(|k| k * scale);
    [
        x * cos - y * sin + position[0],
        x * sin + y * cos + position[1],
        z + position[2],
    ]
}

/// Where a point of a detail object goes for an instance, as Unreal's
/// FTransform of the yaw, the scale and the position.
pub fn place(instance: &GrassInstance, point: [f32; 3]) -> [f32; 3] {
    let (sin, cos) = instance.yaw.sin_cos();
    place_precomputed(sin, cos, instance.scale, instance.position, point)
}

/// A level's detail objects and the blocks of them made.
pub struct Grass {
    details: DetailData,
    min_block: BlockKey,
    max_block: BlockKey,
    /// The blocks made, and whether each casts shadows.
    blocks: HashMap<BlockKey, bool>,
}

impl Grass {
    /// The grass of a level's folder; `Ok(None)` if it has none.
    pub fn read(level_dir: &Path) -> Result<Option<Grass>, String> {
        let Ok(bytes) = std::fs::read(level_dir.join("level.details")) else {
            return Ok(None);
        };
        let mut details = DetailData::default();
        details
            .load(&bytes)
            .map_err(|error| format!("level.details: {error}"))?;
        Ok(Grass::new(details))
    }

    /// The grass of level.details read; `None` if it has no slots.
    pub fn new(details: DetailData) -> Option<Grass> {
        let (min_x, min_y, max_x, max_y) = details.slot_range()?;
        let block = |slot: i32| slot.div_euclid(BLOCK_SLOTS);
        Some(Grass {
            details,
            min_block: (block(min_x), block(min_y)),
            max_block: (block(max_x), block(max_y)),
            blocks: HashMap::new(),
        })
    }

    pub fn objects(&self) -> &[DetailObject] {
        self.details.objects()
    }

    #[must_use]
    pub fn details_clone(&self) -> DetailData {
        self.details.clone()
    }

    /// A detail object's texture: the level's own if it has it
    /// (levels/<name>/build_details), else the game's.
    pub fn texture_key(
        object: &DetailObject,
        level: &str,
        exists: impl Fn(&str) -> bool,
    ) -> String {
        let texture = object.texture.to_lowercase().replace('\\', "/");
        let in_level = format!("levels/{level}/{texture}");
        if exists(&in_level) {
            in_level
        } else {
            format!("textures/{texture}")
        }
    }

    /// A detail object as a mesh with its texture (`object_nmesh`); `None`
    /// if it has no triangles.
    pub fn object_mesh(&self, index: usize, texture_key: &str) -> Option<Mesh> {
        let mesh = read_nmesh(&self.details.object_nmesh(index, texture_key)).ok()?;
        (!mesh.indices.is_empty()).then_some(mesh)
    }

    /// The blocks made.
    pub fn blocks(&self) -> impl Iterator<Item = BlockKey> + '_ {
        self.blocks.keys().copied()
    }

    /// Forgets every block (the settings changed: they're made again).
    pub fn clear(&mut self) {
        self.blocks.clear();
    }

    /// What changes with the camera where it is (cm): the blocks to drop and
    /// to make, and their shadows. The blocks dropped are forgotten here.
    pub fn update(&mut self, camera: [f32; 3], settings: GrassSettings) -> GrassChanges {
        let mut changes = GrassChanges::default();
        let radius = settings.distance.clamp(10.0, 300.0) * 100.0;
        let centre = |key: BlockKey| {
            [
                (key.0 as f32 + 0.5) * BLOCK_SIZE,
                (key.1 as f32 + 0.5) * BLOCK_SIZE,
            ]
        };
        let distance = |point: [f32; 2]| (point[0] - camera[0]).hypot(point[1] - camera[1]);

        // Shadows within their distance. A block switches on inside it and
        // off a quarter of a block beyond it, so it doesn't flip back and
        // forth at the edge.
        let near = settings.shadow_distance.clamp(0.0, MAX_SHADOW_DISTANCE) * 100.0;
        for (key, shadows) in &mut self.blocks {
            let min = [key.0 as f32 * BLOCK_SIZE, key.1 as f32 * BLOCK_SIZE];
            let closest = [
                camera[0].clamp(min[0], min[0] + BLOCK_SIZE),
                camera[1].clamp(min[1], min[1] + BLOCK_SIZE),
            ];
            let reach = if *shadows {
                near + BLOCK_SIZE * 0.25
            } else {
                near
            };
            let want = settings.shadows && distance(closest) <= reach;
            if want != *shadows {
                *shadows = want;
                changes.shadows.push((*key, want));
            }
        }

        // Out of range, with some slack so they don't flicker at the edge.
        changes.dropped = self
            .blocks
            .keys()
            .copied()
            .filter(|&key| distance(centre(key)) > radius + BLOCK_SIZE * 1.5)
            .collect();
        changes.dropped.sort_unstable();
        for key in &changes.dropped {
            self.blocks.remove(key);
        }

        // The missing blocks in range, nearest first.
        let cx = (camera[0] / BLOCK_SIZE).floor() as i32;
        let cy = (camera[1] / BLOCK_SIZE).floor() as i32;
        let reach = (radius / BLOCK_SIZE).ceil() as i32 + 1;
        let mut wanted = Vec::new();
        for y in (cy - reach).max(self.min_block.1)..=(cy + reach).min(self.max_block.1) {
            for x in (cx - reach).max(self.min_block.0)..=(cx + reach).min(self.max_block.0) {
                if self.blocks.contains_key(&(x, y)) {
                    continue;
                }
                let d = distance(centre((x, y)));
                if d <= radius + BLOCK_SIZE * 0.75 {
                    wanted.push((d, (x, y)));
                }
            }
        }
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
        changes.wanted = wanted.into_iter().map(|(_, key)| key).collect();
        changes
    }

    /// Makes a block: its instances of each detail object, placed on the
    /// highest static surface in each slot that isn't walked through or
    /// water, as X-Ray drops them. It starts without shadows; `update` turns
    /// them on near the camera.
    pub fn build_block(
        &mut self,
        key: BlockKey,
        density: f32,
        surfaces: &mut Surfaces,
    ) -> Vec<Vec<GrassInstance>> {
        let mut per_object = vec![Vec::new(); self.details.objects().len()];
        let density = density.clamp(0.1, 2.0);
        let mut ground = |x: f32, y: f32, top: f32, bottom: f32| {
            surfaces
                .find_ground_height([x, y, top], 0.0, top - bottom, Skip::Passable)
                .filter(|&(_, liquid)| !liquid)
                .map(|(ground_z, _)| ground_z)
        };
        let mut instances = Vec::new();
        for sy in 0..BLOCK_SLOTS {
            for sx in 0..BLOCK_SLOTS {
                let (x, y) = (key.0 * BLOCK_SLOTS + sx, key.1 * BLOCK_SLOTS + sy);
                if self.details.slot_empty(x, y) {
                    continue;
                }
                instances.clear();
                self.details
                    .generate_slot(x, y, density, 1.0, &mut ground, &mut instances);
                for instance in &instances {
                    if let Some(list) = per_object.get_mut(usize::from(instance.object)) {
                        list.push(*instance);
                    }
                }
            }
        }
        self.blocks.insert(key, false);
        per_object
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grass(min: BlockKey, max: BlockKey) -> Grass {
        Grass {
            details: DetailData::default(),
            min_block: min,
            max_block: max,
            blocks: HashMap::new(),
        }
    }

    #[test]
    fn blocks_come_and_go_round_the_camera() {
        let mut grass = grass((-10, -10), (10, 10));
        let settings = GrassSettings {
            distance: 20.0,
            ..GrassSettings::default()
        };
        let changes = grass.update([800.0, 800.0, 0.0], settings);
        // The camera's own block first.
        assert_eq!(changes.wanted[0], (0, 0));
        assert!(changes.wanted.len() > 9);
        assert!(
            changes
                .wanted
                .iter()
                .all(|&(x, y)| x.abs() <= 3 && y.abs() <= 3)
        );
        for &key in &changes.wanted {
            grass.blocks.insert(key, false);
        }
        // All of it casts shadows.
        let wanted = changes.wanted.len();
        let changes = grass.update([800.0, 800.0, 0.0], settings);
        assert!(changes.wanted.is_empty());
        assert_eq!(changes.shadows.len(), wanted);
        assert!(changes.shadows.iter().all(|&(_, on)| on));
        // Or near the camera only.
        for shadows in grass.blocks.values_mut() {
            *shadows = false;
        }
        let changes = grass.update(
            [800.0, 800.0, 0.0],
            GrassSettings {
                shadow_distance: 1.0,
                ..settings
            },
        );
        assert!(changes.shadows.contains(&((0, 0), true)));
        assert!(changes.shadows.len() < wanted);
        assert!(changes.dropped.is_empty());
        // Far away: everything dropped, and new blocks wanted there.
        let changes = grass.update([12000.0, 12000.0, 0.0], settings);
        assert!(!changes.dropped.is_empty());
        assert!(grass.blocks.keys().all(|&(x, _)| x > 3));
        assert_eq!(changes.wanted[0], (7, 7));
    }

    #[test]
    fn no_blocks_outside_the_slots() {
        let mut grass = grass((0, 0), (1, 1));
        let changes = grass.update([0.0, 0.0, 0.0], GrassSettings::default());
        assert_eq!(changes.wanted.len(), 4);
    }

    #[test]
    fn instances_turn_and_scale_about_their_base() {
        let instance = GrassInstance {
            object: 0,
            position: [100.0, 200.0, 50.0],
            yaw: std::f32::consts::FRAC_PI_2,
            scale: 2.0,
            sun: 1.0,
            hemi: 1.0,
        };
        let [x, y, z] = place(&instance, [10.0, 0.0, 5.0]);
        assert!((x - 100.0).abs() < 1e-4 && (y - 220.0).abs() < 1e-4 && z == 60.0);
    }

    #[test]
    fn the_levels_own_texture_first() {
        let object = DetailObject {
            texture: "Build_Details".to_owned(),
            ..DetailObject::default()
        };
        assert_eq!(
            Grass::texture_key(&object, "zaton", |_| true),
            "levels/zaton/build_details"
        );
        assert_eq!(
            Grass::texture_key(&object, "zaton", |_| false),
            "textures/build_details"
        );
    }
}
