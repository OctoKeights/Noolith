//! The levels' grass (`level.details`) on Monorok: port of `NoolithGrass.cpp`
//! (on `unreal-last`) and `grass.rs` (on `bevy-last`), with the block
//! placement and surface queries in `noolith_game::grass`.
//!
//! Detail objects sharing a texture inside a 16 m block are merged into one
//! [`RuntimeMeshAsset`] on a worker thread (`grass::BUILD_BUDGET` per slice)
//! and drawn with a masked (`alpha_cutoff = 0.5`) translucent-foliage
//! [`RuntimeMaterialDesc`].

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use monorok::core::Vec3;
use monorok::ecs::{Entity, Renderable, Transform};
use monorok::{EngineContext, RuntimeMaterialDesc, RuntimeMeshAsset};
use noolith_data::mesh::Mesh as Nmesh;
use noolith_game::grass::{self, BlockKey, Grass, GrassInstance, GrassSettings};
use noolith_game::surfaces::Surfaces;

use crate::shell::Shell;
use crate::space;

/// A level's grass as read on the loading thread: placement, ground surfaces,
/// and each detail object's mesh paired with its scene texture index.
pub struct GrassScene {
    pub grass: Grass,
    pub surfaces: Surfaces,
    pub objects: Vec<Option<(Nmesh, Option<usize>)>>,
}

struct GrassWork {
    grass: Grass,
    surfaces: Surfaces,
    objects: Vec<Option<(Nmesh, Option<usize>)>>,
    groups: Vec<Vec<usize>>,
}

type MadeBlocks = Vec<(BlockKey, Vec<(usize, RuntimeMeshAsset)>)>;

/// Live grass block streamer and renderer for the active level.
pub struct LevelGrass {
    work: Arc<Mutex<GrassWork>>,
    forget: bool,
    textures: Vec<Option<usize>>,
    materials: Vec<u32>,
    blocks: HashMap<BlockKey, Vec<Entity>>,
    making: Option<(Arc<Mutex<Option<MadeBlocks>>>, u32)>,
    pending: HashSet<BlockKey>,
    generation: u32,
    density: f32,
}

impl LevelGrass {
    #[must_use]
    pub fn new(scene: GrassScene, texture_ids: &[u32], ctx: &mut EngineContext) -> Self {
        let (textures, groups) = texture_groups(&scene.objects);
        let materials = textures
            .iter()
            .map(|tex_idx| {
                let albedo = tex_idx.and_then(|i| texture_ids.get(i).copied());
                ctx.assets.register_material(RuntimeMaterialDesc {
                    base_color: if albedo.is_some() {
                        [1.0, 1.0, 1.0, 1.0]
                    } else {
                        [0.35, 0.42, 0.25, 1.0]
                    },
                    metallic: 0.0,
                    roughness: 1.0,
                    alpha_cutoff: 0.5,
                    subsurface: 0.32,
                    albedo_texture: albedo,
                    ..RuntimeMaterialDesc::default()
                })
            })
            .collect();

        Self {
            textures,
            work: Arc::new(Mutex::new(GrassWork {
                grass: scene.grass,
                surfaces: scene.surfaces,
                objects: scene.objects,
                groups,
            })),
            forget: false,
            materials,
            blocks: HashMap::new(),
            making: None,
            pending: HashSet::new(),
            generation: 0,
            density: 0.0,
        }
    }

    pub fn clear(&mut self, ctx: &mut EngineContext) {
        for entity in self.blocks.drain().flat_map(|(_, ents)| ents) {
            ctx.world.despawn(entity);
        }
        self.forget = true;
        self.pending.clear();
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn rebuild_materials(&mut self, texture_ids: &[u32], ctx: &mut EngineContext) {
        for (&slot, tex_idx) in self.materials.iter().zip(self.textures.iter()) {
            let albedo = tex_idx.and_then(|i| texture_ids.get(i).copied());
            ctx.assets.update_material(
                slot,
                RuntimeMaterialDesc {
                    base_color: if albedo.is_some() {
                        [1.0, 1.0, 1.0, 1.0]
                    } else {
                        [0.35, 0.42, 0.25, 1.0]
                    },
                    metallic: 0.0,
                    roughness: 1.0,
                    alpha_cutoff: 0.5,
                    subsurface: 0.32,
                    albedo_texture: albedo,
                    ..RuntimeMaterialDesc::default()
                },
            );
        }
    }

    pub fn step(&mut self, shell: &Shell, eye: Vec3, ctx: &mut EngineContext) {
        let Some(settings) = grass_settings(shell) else {
            if !self.blocks.is_empty() {
                self.clear(ctx);
            }
            return;
        };
        if (settings.density - self.density).abs() > 1e-6 {
            self.clear(ctx);
            self.density = settings.density;
        }
        if self.materials.is_empty() {
            return;
        }

        if let Some((slot, generation)) = self.making.as_ref() {
            let ready = slot.lock().ok().and_then(|mut g| g.take());
            if let Some(made) = ready {
                let stale = *generation != self.generation;
                self.making = None;
                self.forget |= stale;
                for (key, block) in made {
                    if stale || !self.pending.contains(&key) {
                        continue;
                    }
                    let entities = block
                        .into_iter()
                        .filter_map(|(group, mesh)| {
                            let &mat_slot = self.materials.get(group)?;
                            let mesh_id = ctx.assets.register_mesh(mesh);
                            let ent = ctx.world.spawn();
                            ctx.world.transforms.insert_tracked(
                                ent,
                                Transform::IDENTITY,
                                ctx.world.tick,
                            );
                            ctx.world.renderables.insert_tracked(
                                ent,
                                Renderable {
                                    meshlet_asset_id: mesh_id,
                                    material_slot: mat_slot,
                                    cast_shadows: false,
                                    visible: true,
                                    culled: false,
                                },
                                ctx.world.tick,
                            );
                            Some(ent)
                        })
                        .collect();
                    self.blocks.insert(key, entities);
                }
                self.pending.clear();
            }
        }

        let unreal_eye = space::unreal_position(eye);
        let Ok(mut work) = self.work.try_lock() else {
            return;
        };
        if self.forget {
            work.grass.clear();
            self.forget = false;
        }
        let changes = work.grass.update(unreal_eye, settings);
        drop(work);

        for key in &changes.dropped {
            self.pending.remove(key);
            for ent in self.blocks.remove(key).unwrap_or_default() {
                ctx.world.despawn(ent);
            }
        }
        for (key, shadows) in &changes.shadows {
            for &ent in self.blocks.get(key).into_iter().flatten() {
                if let Some(r) = ctx.world.renderables.get_mut_tracked(ent, ctx.world.tick) {
                    r.cast_shadows = *shadows;
                }
            }
        }

        let wanted = changes.wanted;
        if self.making.is_some() || wanted.is_empty() {
            return;
        }
        self.pending.extend(wanted.iter().copied());
        let work_arc = Arc::clone(&self.work);
        let density = settings.density;
        let out_slot: Arc<Mutex<Option<MadeBlocks>>> = Arc::new(Mutex::new(None));
        let worker_slot = Arc::clone(&out_slot);
        std::thread::spawn(move || {
            let start = Instant::now();
            let mut made = Vec::new();
            if let Ok(mut work) = work_arc.lock() {
                let GrassWork {
                    grass,
                    surfaces,
                    objects,
                    groups,
                } = &mut *work;
                for key in wanted {
                    let per_object = grass.build_block(key, density, surfaces);
                    let block = groups
                        .iter()
                        .enumerate()
                        .filter_map(|(group, members)| {
                            let parts: Vec<(&Nmesh, &[GrassInstance])> = members
                                .iter()
                                .filter_map(|&index| {
                                    let (object, _) = objects.get(index)?.as_ref()?;
                                    Some((object, per_object.get(index)?.as_slice()))
                                })
                                .collect();
                            Some((group, block_mesh(&parts)?))
                        })
                        .collect();
                    made.push((key, block));
                    if start.elapsed().as_secs_f64() > grass::BUILD_BUDGET {
                        break;
                    }
                }
            }
            if let Ok(mut guard) = worker_slot.lock() {
                *guard = Some(made);
            }
        });
        self.making = Some((out_slot, self.generation));
    }
}

fn grass_settings(shell: &Shell) -> Option<GrassSettings> {
    shell
        .settings
        .is_on("noolith.Grass")
        .then(|| GrassSettings {
            distance: shell.settings.get("noolith.GrassDistance"),
            density: shell.settings.get("noolith.GrassDensity"),
            ..GrassSettings::default()
        })
}

#[must_use]
pub fn texture_groups(
    objects: &[Option<(Nmesh, Option<usize>)>],
) -> (Vec<Option<usize>>, Vec<Vec<usize>>) {
    let mut textures = Vec::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        let Some((_, texture)) = object else {
            continue;
        };
        match textures.iter().position(|of| of == texture) {
            Some(group) => groups[group].push(index),
            None => {
                textures.push(*texture);
                groups.push(vec![index]);
            }
        }
    }
    (textures, groups)
}

/// Merges detail object instances inside one 16 m block into a single
/// counter-clockwise [`RuntimeMeshAsset`] in Monorok metres.
#[must_use]
pub fn block_mesh(parts: &[(&Nmesh, &[GrassInstance])]) -> Option<RuntimeMeshAsset> {
    let count: usize = parts
        .iter()
        .map(|(object, instances)| object.vertices.len() * instances.len())
        .sum();
    let index_count: usize = parts
        .iter()
        .map(|(object, instances)| object.indices.len() * instances.len())
        .sum();
    if index_count == 0 {
        return None;
    }
    let mut positions = Vec::with_capacity(count);
    let mut uvs = Vec::with_capacity(count);
    let mut indices = Vec::with_capacity(index_count);
    for (object, instances) in parts {
        let (triangles, _) = object.indices.as_chunks::<3>();
        for instance in *instances {
            let first = positions.len() as u32;
            for vertex in &object.vertices {
                let placed = grass::place(instance, vertex.position);
                let p = space::position(placed);
                positions.push([p.x, p.y, p.z]);
                uvs.push(vertex.uv0);
            }
            for &[a, b, c] in triangles {
                indices.extend([first + a, first + c, first + b]);
            }
        }
    }
    Some(RuntimeMeshAsset {
        normals: vec![[0.0, 1.0, 0.0]; count],
        positions,
        uvs,
        indices,
        deformable: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::mesh::NmeshVertex;

    #[test]
    fn a_blocks_instances_become_one_mesh() {
        let vertex = |x: f32, z: f32| NmeshVertex {
            position: [x, 0.0, z],
            uv0: [x, z],
            ..NmeshVertex::default()
        };
        let blade = Nmesh {
            vertices: vec![vertex(0.0, 0.0), vertex(10.0, 0.0), vertex(0.0, 40.0)],
            indices: vec![0, 1, 2],
            ..Nmesh::default()
        };
        let at = |x: f32| GrassInstance {
            object: 0,
            position: [x, 0.0, 0.0],
            yaw: 0.0,
            scale: 1.0,
            sun: 1.0,
            hemi: 1.0,
        };
        let two = [at(0.0), at(100.0)];
        let one = [at(200.0)];
        let parts: [(&Nmesh, &[GrassInstance]); 2] = [(&blade, &two), (&blade, &one)];
        let mesh = block_mesh(&parts).unwrap();
        assert_eq!(mesh.indices, [0, 2, 1, 3, 5, 4, 6, 8, 7]);
        assert_eq!(mesh.positions[3], [0.0, 0.0, -1.0]);
        assert_eq!(mesh.positions[5], [0.0, 0.4, -1.0]);
        assert!(block_mesh(&[]).is_none());
        let none: [(&Nmesh, &[GrassInstance]); 1] = [(&blade, &[])];
        assert!(block_mesh(&none).is_none());
    }

    #[test]
    fn detail_objects_of_a_texture_are_drawn_together() {
        let object = |texture: Option<usize>| Some((Nmesh::default(), texture));
        let objects = [object(Some(4)), None, object(None), object(Some(4))];
        let (textures, groups) = texture_groups(&objects);
        assert_eq!(textures, [Some(4), None]);
        assert_eq!(groups, [vec![0, 3], vec![2]]);
    }
}
