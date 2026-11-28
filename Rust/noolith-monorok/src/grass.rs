//! The levels' grass (`level.details`) on Monorok: port of `NoolithGrass.cpp`
//! (on `unreal-last`) and `grass.rs` (on `bevy-last`), with the block
//! placement and surface queries in `noolith_game::grass`.
//!
//! To prevent `EngineAssetStore::register_mesh` / `insert_mesh` from bumping
//! `topology_generation` while keeping total mesh allocations tiny (`1` to `4`
//! meshes for the entire level), detail objects sharing a texture group share a
//! single partitioned `deformable: true` [`RuntimeMeshAsset`] pre-registered at
//! level load (`warm_up`) and updated via worker-thread `16 m` block streaming.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use monorok::core::Vec3;
use monorok::ecs::{Entity, Renderable, Transform};
use monorok::{EngineContext, RuntimeMaterialDesc, RuntimeMeshAsset};
use noolith_data::mesh::Mesh as Nmesh;
use noolith_game::grass::{self, BlockKey, Grass, GrassInstance, GrassSettings};
use noolith_game::surfaces::Surfaces;

use crate::anomalies::AnomalyWindSource;
use crate::shell::Shell;
use crate::space;

/// Maximum texture-group deformable pools per level (`level/build_details` uses 1).
const MAX_GRASS_GROUPS: usize = 2;

/// Total vertex budget across all detail-object slices in one texture-group pool.
const GROUP_VERTEX_BUDGET: usize = 18_000;

/// Maximum instance slots per individual detail-object slice.
const MAX_SLICE_INSTANCES: usize = 900;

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
}

type MadeBlockInstances = Vec<(BlockKey, Vec<Vec<GrassInstance>>)>;

struct ObjectSlice {
    object_idx: usize,
    max_instances: usize,
    local_vertices: Vec<[f32; 3]>,
}

struct GroupPool {
    mesh_id: u32,
    entity: Entity,
    total_verts: usize,
    slices: Vec<ObjectSlice>,
    dirty: bool,
    has_active: bool,
}

/// Live grass block streamer and renderer for the active level.
pub struct LevelGrass {
    work: Arc<Mutex<GrassWork>>,
    forget: bool,
    textures: Vec<Option<usize>>,
    materials: Vec<u32>,
    pools: Vec<GroupPool>,
    blocks: HashMap<BlockKey, Vec<Vec<GrassInstance>>>,
    making: Option<(Arc<Mutex<Option<MadeBlockInstances>>>, u32)>,
    pending: HashSet<BlockKey>,
    generation: u32,
    density: f32,
    sway_clock: f32,
    sway_accum: f32,
    next_sway_pool: usize,
}

impl LevelGrass {
    #[must_use]
    pub fn new(scene: GrassScene, texture_ids: &[u32], ctx: &mut EngineContext) -> Self {
        let (textures, groups) = texture_groups(&scene.objects);
        let materials: Vec<u32> = textures
            .iter()
            .map(|tex_idx| {
                let albedo = tex_idx
                    .and_then(|i| texture_ids.get(i).copied())
                    .filter(|&id| id != u32::MAX);
                ctx.assets.register_material(RuntimeMaterialDesc {
                    base_color: if albedo.is_some() {
                        [1.0, 1.0, 1.0, 1.0]
                    } else {
                        [0.35, 0.42, 0.25, 1.0]
                    },
                    metallic: 0.0,
                    roughness: 1.0,
                    alpha_cutoff: 0.5,
                    subsurface: 0.22,
                    albedo_texture: albedo,
                    ..RuntimeMaterialDesc::default()
                })
            })
            .collect();

        let mut pools = Vec::new();
        for (group_idx, members) in groups.iter().enumerate().take(MAX_GRASS_GROUPS) {
            if ctx.assets.mesh_count()
                >= crate::models::MAX_STORE_MESHES
                    .saturating_sub(crate::models::RESERVED_HUD_MESHES + 32)
            {
                break;
            }
            let Some(&mat_slot) = materials.get(group_idx) else {
                continue;
            };
            let valid_members: Vec<(usize, &Nmesh)> = members
                .iter()
                .filter_map(|&idx| {
                    let (nmesh, _) = scene.objects.get(idx)?.as_ref()?;
                    (nmesh.vertices.len() >= 3
                        && nmesh.indices.len() >= 3
                        && nmesh.indices.len().is_multiple_of(3))
                    .then_some((idx, nmesh))
                })
                .collect();
            if valid_members.is_empty() {
                continue;
            }
            let budget_per_member = (GROUP_VERTEX_BUDGET / valid_members.len()).max(256);
            let mut uvs = Vec::new();
            let mut indices = Vec::new();
            let mut slices = Vec::with_capacity(valid_members.len());
            for (obj_idx, nmesh) in valid_members {
                let v_len = nmesh.vertices.len();
                let max_instances = (budget_per_member / v_len).clamp(24, MAX_SLICE_INSTANCES);
                let (tris, _) = nmesh.indices.as_chunks::<3>();
                for _ in 0..max_instances {
                    let base = uvs.len() as u32;
                    for v in &nmesh.vertices {
                        uvs.push(v.uv0);
                    }
                    for &[a, b, c] in tris {
                        indices.extend([base + a, base + c, base + b]);
                    }
                }
                slices.push(ObjectSlice {
                    object_idx: obj_idx,
                    max_instances,
                    local_vertices: nmesh.vertices.iter().map(|v| v.position).collect(),
                });
            }
            let total_verts = uvs.len();
            if total_verts < 3 || indices.is_empty() {
                continue;
            }
            let template = RuntimeMeshAsset {
                positions: vec![[0.0, -500.0, 0.0]; total_verts],
                normals: vec![[0.0, 1.0, 0.0]; total_verts],
                uvs,
                indices,
                deformable: true,
            };
            let mesh_id = ctx.assets.register_mesh(template);
            let entity = ctx.world.spawn();
            ctx.world
                .transforms
                .insert_tracked(entity, Transform::IDENTITY, ctx.world.tick);
            ctx.world.renderables.insert_tracked(
                entity,
                Renderable {
                    meshlet_asset_id: mesh_id,
                    material_slot: mat_slot,
                    cast_shadows: false,
                    visible: false,
                    culled: false,
                },
                ctx.world.tick,
            );
            pools.push(GroupPool {
                mesh_id,
                entity,
                total_verts,
                slices,
                dirty: false,
                has_active: false,
            });
        }

        Self {
            textures,
            work: Arc::new(Mutex::new(GrassWork {
                grass: scene.grass,
                surfaces: scene.surfaces,
            })),
            forget: false,
            materials,
            pools,
            blocks: HashMap::new(),
            making: None,
            pending: HashSet::new(),
            generation: 0,
            density: 0.0,
            sway_clock: 0.0,
            sway_accum: 0.0,
            next_sway_pool: 0,
        }
    }

    /// Populates all grass blocks around `eye` synchronously during level load
    /// so Frame 0 already contains full detail foliage without post-load stalls.
    pub fn warm_up(&mut self, shell: &Shell, eye: Vec3, ctx: &mut EngineContext) {
        let Some(settings) = grass_settings(shell) else {
            return;
        };
        if self.pools.is_empty() {
            return;
        };
        self.density = settings.density;
        let unreal_eye = space::unreal_position(eye);
        if let Ok(mut work) = self.work.lock() {
            let changes = work.grass.update(unreal_eye, settings);
            let GrassWork { grass, surfaces } = &mut *work;
            for key in changes.wanted {
                let per_object = grass.build_block(key, settings.density, surfaces);
                self.blocks.insert(key, per_object);
            }
        }
        for pool in &mut self.pools {
            pool.dirty = true;
        }
        self.flush_dirty_pools(usize::MAX, false, unreal_eye, &[], ctx);
    }

    pub fn clear(&mut self, ctx: &mut EngineContext) {
        self.blocks.clear();
        let tick = ctx.world.tick;
        for pool in &mut self.pools {
            pool.dirty = false;
            pool.has_active = false;
            if let Some(r) = ctx.world.renderables.get_mut_tracked(pool.entity, tick) {
                r.visible = false;
            }
        }
        self.forget = true;
        self.making = None;
        self.pending.clear();
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn rebuild_materials(&mut self, texture_ids: &[u32], ctx: &mut EngineContext) {
        for (&slot, tex_idx) in self.materials.iter().zip(self.textures.iter()) {
            let albedo = tex_idx
                .and_then(|i| texture_ids.get(i).copied())
                .filter(|&id| id != u32::MAX);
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
                    subsurface: 0.22,
                    albedo_texture: albedo,
                    ..RuntimeMaterialDesc::default()
                },
            );
        }
    }

    pub fn step(
        &mut self,
        dt: f32,
        paused: bool,
        shell: &Shell,
        eye: Vec3,
        anomalies: &[AnomalyWindSource],
        ctx: &mut EngineContext,
    ) {
        let Some(settings) = grass_settings(shell) else {
            if !self.blocks.is_empty() || self.pools.iter().any(|p| p.has_active) {
                self.clear(ctx);
            }
            return;
        };
        if (settings.density - self.density).abs() > 1e-6 {
            self.clear(ctx);
            self.density = settings.density;
        }
        if self.pools.is_empty() {
            return;
        }

        let unreal_eye = space::unreal_position(eye);

        if let Some((slot, generation)) = self.making.as_ref() {
            let ready = slot.lock().ok().and_then(|mut g| g.take());
            if let Some(made) = ready {
                let stale = *generation != self.generation;
                self.making = None;
                self.forget |= stale;
                for (key, per_object) in made {
                    if stale || !self.pending.remove(&key) {
                        continue;
                    }
                    for pool in &mut self.pools {
                        if pool
                            .slices
                            .iter()
                            .any(|sl| per_object.get(sl.object_idx).is_some_and(|v| !v.is_empty()))
                        {
                            pool.dirty = true;
                        }
                    }
                    self.blocks.insert(key, per_object);
                }
                self.pending.clear();
            }
        }

        if let Ok(mut work) = self.work.try_lock() {
            if self.forget {
                work.grass.clear();
                self.forget = false;
            }
            let changes = work.grass.update(unreal_eye, settings);
            drop(work);

            for key in &changes.dropped {
                self.pending.remove(key);
                if let Some(removed) = self.blocks.remove(key) {
                    for pool in &mut self.pools {
                        if pool
                            .slices
                            .iter()
                            .any(|sl| removed.get(sl.object_idx).is_some_and(|v| !v.is_empty()))
                        {
                            pool.dirty = true;
                        }
                    }
                }
            }

            let wanted = changes.wanted;
            if self.making.is_none() && !wanted.is_empty() {
                self.pending.extend(wanted.iter().copied());
                let work_arc = Arc::clone(&self.work);
                let density = settings.density;
                let out_slot: Arc<Mutex<Option<MadeBlockInstances>>> = Arc::new(Mutex::new(None));
                let worker_slot = Arc::clone(&out_slot);
                std::thread::spawn(move || {
                    let start = Instant::now();
                    let mut made = Vec::new();
                    if let Ok(mut work) = work_arc.lock() {
                        let GrassWork { grass, surfaces } = &mut *work;
                        for key in wanted {
                            let per_object = grass.build_block(key, density, surfaces);
                            made.push((key, per_object));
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

        if !paused && dt > 0.0 {
            self.sway_clock += dt;
            self.sway_accum += dt;
            if self.sway_accum >= 0.033 && !self.pools.is_empty() {
                self.sway_accum = 0.0;
                let idx = self.next_sway_pool % self.pools.len();
                self.next_sway_pool = (idx + 1) % self.pools.len();
                if self.pools[idx].has_active {
                    self.pools[idx].dirty = true;
                }
            }
        }

        self.flush_dirty_pools(1, true, unreal_eye, anomalies, ctx);
    }

    fn flush_dirty_pools(
        &mut self,
        max_flushes: usize,
        respect_frame_budget: bool,
        unreal_eye: [f32; 3],
        anomalies: &[AnomalyWindSource],
        ctx: &mut EngineContext,
    ) {
        if !self.pools.iter().any(|p| p.dirty) {
            return;
        }
        let mut sorted_keys: Vec<(f32, BlockKey)> = self
            .blocks
            .keys()
            .map(|&key| {
                let cx = (key.0 as f32 + 0.5) * grass::BLOCK_SIZE;
                let cy = (key.1 as f32 + 0.5) * grass::BLOCK_SIZE;
                let dx = cx - unreal_eye[0];
                let dy = cy - unreal_eye[1];
                (dx * dx + dy * dy, key)
            })
            .collect();
        sorted_keys.sort_by(|a, b| a.0.total_cmp(&b.0));

        let tick = ctx.world.tick;
        let mut flushed = 0usize;
        for pool in &mut self.pools {
            if !pool.dirty {
                continue;
            }
            if flushed >= max_flushes {
                break;
            }

            let any_active = pool.slices.iter().any(|sl| {
                sorted_keys.iter().any(|&(_, key)| {
                    self.blocks
                        .get(&key)
                        .and_then(|b| b.get(sl.object_idx))
                        .is_some_and(|v| !v.is_empty())
                })
            });
            if !any_active {
                pool.dirty = false;
                pool.has_active = false;
                if let Some(r) = ctx.world.renderables.get_mut_tracked(pool.entity, tick) {
                    r.visible = false;
                }
                continue;
            }
            if respect_frame_budget && !crate::models::try_take_blas_refit_budget(1) {
                break;
            }
            pool.dirty = false;

            let wind_v = ctx.environment.wind_velocity;
            let wind_mag = (wind_v[0] * wind_v[0] + wind_v[1] * wind_v[1])
                .sqrt()
                .clamp(0.25, 4.5);
            let t_s = self.sway_clock;
            let mut positions = Vec::with_capacity(pool.total_verts);
            let mut hidden_slot = 0usize;

            for sl in &pool.slices {
                let slice_verts = sl.max_instances * sl.local_vertices.len();
                let slice_end = positions.len() + slice_verts;
                let mut placed = 0usize;
                'slice_loop: for &(_, key) in &sorted_keys {
                    let Some(list) = self.blocks.get(&key).and_then(|b| b.get(sl.object_idx))
                    else {
                        continue;
                    };
                    for inst in list {
                        if placed >= sl.max_instances {
                            break 'slice_loop;
                        }
                        for &lv in &sl.local_vertices {
                            let mut p = space::position(grass::place(inst, lv));
                            let h_m = (lv[2] * 0.01).max(0.0);
                            if h_m > 0.015 {
                                let tip_w = (h_m / 0.55).min(1.35).powi(2);
                                let phase = t_s * 2.35 + p.x * 0.65 + p.z * 0.52 + inst.yaw * 1.7;
                                let gust = 0.65 + 0.35 * (phase * 0.43).sin();
                                let mut bx =
                                    wind_v[0] * 0.055 * gust + phase.sin() * 0.028 * wind_mag;
                                let mut bz = wind_v[1] * 0.055 * gust
                                    + (phase * 1.17 + 1.1).cos() * 0.028 * wind_mag;
                                for src in anomalies {
                                    let dx = p.x - src.position.x;
                                    let dz = p.z - src.position.z;
                                    let d2 = dx * dx + dz * dz;
                                    let r = src.radius;
                                    if d2 > 1e-4 && d2 < r * r {
                                        let d = d2.sqrt();
                                        let falloff = (1.0 - d / r).powi(2);
                                        let inv_d = 1.0 / d;
                                        let rx = dx * inv_d;
                                        let rz = dz * inv_d;
                                        let pulse = 0.75 + 0.25 * (t_s * 4.5 + d * 1.8).sin();
                                        bx += (rx * src.radial_push - rz * src.swirl)
                                            * falloff
                                            * pulse;
                                        bz += (rz * src.radial_push + rx * src.swirl)
                                            * falloff
                                            * pulse;
                                    }
                                }
                                let droop = (bx * bx + bz * bz).sqrt().min(0.22) * 0.28;
                                p.x += bx * tip_w;
                                p.z += bz * tip_w;
                                p.y -= droop * tip_w;
                            }
                            positions.push([p.x, p.y, p.z]);
                        }
                        placed += 1;
                    }
                }
                let v_per_inst = sl.local_vertices.len().max(1);
                while positions.len() < slice_end {
                    let gx = ((hidden_slot & 63) as f32) * 4.0;
                    let gz = (((hidden_slot >> 6) & 63) as f32) * 4.0;
                    let parked = [gx, -2_000.0, gz];
                    let take = v_per_inst.min(slice_end - positions.len());
                    positions.extend(std::iter::repeat_n(parked, take));
                    hidden_slot += 1;
                }
            }
            let normals = vec![[0.0, 1.0, 0.0]; pool.total_verts];
            ctx.assets
                .update_deformable_mesh(pool.mesh_id, positions, normals);
            pool.has_active = true;
            if let Some(r) = ctx.world.renderables.get_mut_tracked(pool.entity, tick) {
                r.visible = true;
            }
            flushed += 1;
        }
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
