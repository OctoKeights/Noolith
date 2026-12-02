//! The levels' grass (`level.details`) on Monorok: port of `NoolithGrass.cpp`
//! (on `unreal-last`) and `grass.rs` (on `bevy-last`), with block placement
//! and surface queries in `noolith_game::grass`.
//!
//! Architecture:
//! - Pre-registers a fixed ring of per-block (`16×16 m`) deformable triangle-soup
//!   meshes (`PRIMARY_BLOCK_SLOTS = 64`, `TRIS_PER_BLOCK = 2,304` -> up to
//!   `147,456` grass triangles around the player with zero mid-play
//!   `topology_generation` bumps).
//! - Each `16×16 m` block occupies its own dedicated mesh slot and `Entity`
//!   with unused tail triangles collapsed to Vertex 0 of that block, keeping
//!   every grass BLAS AABB tightly bounded to `16 m × ~3 m × 16 m` for hardware
//!   ray tracing and SIMD frustum culling (zero `y = -2,000 m` world-spanning AABBs,
//!   zero distance re-sorting, and zero block pop-in/out).
//! - Outer-perimeter blades taper smoothly via radial `smoothstep` near the draw
//!   distance, while inner blocks (`<= 72%` of draw radius) stay untouched in VRAM
//!   with wind sway animated on the GPU (`evalFoliageWindUvOffset`, `0` per-frame
//!   CPU vertex rebuilds or BLAS refits).

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use monorok::core::Vec3;
use monorok::ecs::{Entity, Renderable, Transform};
use monorok::{EngineContext, RuntimeMaterialDesc, RuntimeMeshAsset};
use noolith_data::mesh::Mesh as Nmesh;
use noolith_game::grass::{self, BlockKey, Grass, GrassInstance, GrassSettings};
use noolith_game::surfaces::Surfaces;

use crate::anomalies::AnomalyWindSource;
use crate::shell::Shell;
use crate::space;

/// Maximum texture groups per level (`build_details` uses 1; modded levels at most 2).
const MAX_GRASS_GROUPS: usize = 2;

/// Dedicated `16×16 m` block mesh slots for the primary detail atlas (`8×8` grid = `128×128 m`).
const PRIMARY_BLOCK_SLOTS: usize = 64;

/// Dedicated `16×16 m` block mesh slots for an optional secondary detail atlas.
const SECONDARY_BLOCK_SLOTS: usize = 16;

/// Triangle capacity per `16×16 m` block mesh (`6,912` soup vertices per block).
const TRIS_PER_BLOCK: usize = 2_304;
const VERTS_PER_BLOCK: usize = TRIS_PER_BLOCK * 3;

/// Max radius (m) fully covered by `PRIMARY_BLOCK_SLOTS = 64` `16×16 m` blocks without slot eviction.
const RING_FULL_COVERAGE_RADIUS_M: f32 = 60.0;

/// Outer distance band fraction (`[0.72 * R .. R]`) over which grass blades smoothly taper to zero.
const FADE_START_FRACTION: f32 = 0.72;

/// Minimum camera movement (m) before refreshing outer-perimeter distance-tapered blocks.
const FADE_REFRESH_STEP_SQ_M: f32 = 3.5 * 3.5;

/// Maximum dirty block BLAS uploads per gameplay frame to keep frame pacing smooth.
const MAX_BLOCK_FLUSHES_PER_FRAME: usize = 3;

/// A level's grass as read on the loading thread: placement, ground surfaces,
/// and each detail object's mesh paired with its scene texture index.
pub struct GrassScene {
    pub grass: Grass,
    pub surfaces: Surfaces,
    pub objects: Vec<Option<(Nmesh, Option<usize>)>>,
}

type DetailTriangle = ([[f32; 3]; 3], [[f32; 2]; 3]);

#[derive(Clone)]
struct DetailSoupTemplate {
    group_idx: usize,
    tris: Vec<DetailTriangle>,
}

struct BlockSlot {
    mesh_id: u32,
    entity: Entity,
    assigned_key: Option<BlockKey>,
    dirty: bool,
    visible: bool,
    fully_grown: bool,
}

struct GroupRing {
    slots: Vec<BlockSlot>,
}

enum WorkerCmd {
    Build {
        generation: u32,
        density: f32,
        keys: Vec<BlockKey>,
    },
}

struct BuiltBlockMsg {
    generation: u32,
    key: BlockKey,
    blades: Vec<GrassInstance>,
}

/// Live grass block streamer and renderer for the active level.
pub struct LevelGrass {
    grass: Grass,
    surfaces: Arc<Mutex<Surfaces>>,
    templates: Vec<Option<DetailSoupTemplate>>,
    textures: Vec<Option<usize>>,
    materials: Vec<u32>,
    groups: Vec<GroupRing>,
    blocks: HashMap<BlockKey, [Vec<GrassInstance>; MAX_GRASS_GROUPS]>,
    worker_tx: Option<Sender<WorkerCmd>>,
    worker_rx: Option<Receiver<BuiltBlockMsg>>,
    pending: HashSet<BlockKey>,
    generation: u32,
    density: f32,
    fade_end_m: f32,
    last_fade_eye: Vec3,
    normals_template: Vec<[f32; 3]>,
}

impl LevelGrass {
    #[must_use]
    pub fn new(scene: GrassScene, texture_ids: &[u32], ctx: &mut EngineContext) -> Self {
        let (textures, group_members) = texture_groups(&scene.objects);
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
                    roughness: 0.92,
                    alpha_cutoff: 0.45,
                    subsurface: 0.28,
                    albedo_texture: albedo,
                    ..RuntimeMaterialDesc::default()
                })
            })
            .collect();

        let mut templates: Vec<Option<DetailSoupTemplate>> = vec![None; scene.objects.len()];
        for (group_idx, members) in group_members.iter().enumerate().take(MAX_GRASS_GROUPS) {
            for &obj_idx in members {
                let Some((nmesh, _)) = scene.objects.get(obj_idx).and_then(Option::as_ref) else {
                    continue;
                };
                if nmesh.vertices.len() < 3 || nmesh.indices.len() < 3 {
                    continue;
                }
                let (raw_tris, _) = nmesh.indices.as_chunks::<3>();
                let mut tris = Vec::with_capacity(raw_tris.len());
                for &[a, b, c] in raw_tris {
                    let (Some(va), Some(vb), Some(vc)) = (
                        nmesh.vertices.get(a as usize),
                        nmesh.vertices.get(b as usize),
                        nmesh.vertices.get(c as usize),
                    ) else {
                        continue;
                    };
                    // Counter-clockwise winding in Monorok right-handed space (`[a, c, b]`).
                    tris.push((
                        [va.position, vc.position, vb.position],
                        [va.uv0, vc.uv0, vb.uv0],
                    ));
                }
                if !tris.is_empty() {
                    templates[obj_idx] = Some(DetailSoupTemplate { group_idx, tris });
                }
            }
        }

        let soup_indices: Vec<u32> = (0..VERTS_PER_BLOCK as u32).collect();
        let zero_pos = vec![[0.0, -500.0, 0.0]; VERTS_PER_BLOCK];
        let up_normals = vec![[0.0, 1.0, 0.0]; VERTS_PER_BLOCK];
        let zero_uvs = vec![[0.0, 0.0]; VERTS_PER_BLOCK];

        let mut groups = Vec::new();
        for (group_idx, _) in group_members.iter().enumerate().take(MAX_GRASS_GROUPS) {
            let Some(&mat_slot) = materials.get(group_idx) else {
                continue;
            };
            let has_any = templates.iter().flatten().any(|t| t.group_idx == group_idx);
            if !has_any {
                groups.push(GroupRing { slots: Vec::new() });
                continue;
            }
            let want_slots = if group_idx == 0 {
                PRIMARY_BLOCK_SLOTS
            } else {
                SECONDARY_BLOCK_SLOTS
            };
            let mut slots = Vec::with_capacity(want_slots);
            for _ in 0..want_slots {
                if ctx.assets.mesh_count()
                    >= crate::models::MAX_STORE_MESHES
                        .saturating_sub(crate::models::RESERVED_HUD_MESHES + 64)
                {
                    break;
                }
                let mesh_id = ctx.assets.register_mesh(RuntimeMeshAsset {
                    positions: zero_pos.clone(),
                    normals: up_normals.clone(),
                    uvs: zero_uvs.clone(),
                    indices: soup_indices.clone(),
                    deformable: true,
                });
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
                slots.push(BlockSlot {
                    mesh_id,
                    entity,
                    assigned_key: None,
                    dirty: false,
                    visible: false,
                    fully_grown: false,
                });
            }
            groups.push(GroupRing { slots });
        }

        let surfaces = Arc::new(Mutex::new(scene.surfaces));
        let worker_surfaces = Arc::clone(&surfaces);
        let worker_details = scene.grass.details_clone();
        let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCmd>();
        let (res_tx, res_rx) = mpsc::channel::<BuiltBlockMsg>();
        std::thread::Builder::new()
            .name("noolith-grass".into())
            .spawn(move || {
                let Some(mut worker_grass) = Grass::new(worker_details) else {
                    return;
                };
                while let Ok(cmd) = cmd_rx.recv() {
                    let WorkerCmd::Build {
                        generation,
                        density,
                        keys,
                    } = cmd;
                    for key in keys {
                        let per_object = if let Ok(mut surf) = worker_surfaces.lock() {
                            worker_grass.build_block(key, density, &mut surf)
                        } else {
                            continue;
                        };
                        let blades = interleave_block_instances(per_object);
                        if res_tx
                            .send(BuiltBlockMsg {
                                generation,
                                key,
                                blades,
                            })
                            .is_err()
                        {
                            return;
                        }
                    }
                }
            })
            .ok();

        Self {
            grass: scene.grass,
            surfaces,
            templates,
            textures,
            materials,
            groups,
            blocks: HashMap::new(),
            worker_tx: Some(cmd_tx),
            worker_rx: Some(res_rx),
            pending: HashSet::new(),
            generation: 0,
            density: 0.0,
            fade_end_m: RING_FULL_COVERAGE_RADIUS_M,
            last_fade_eye: Vec3::splat(f32::INFINITY),
            normals_template: up_normals,
        }
    }

    /// Returns the shared, thread-safe level [`Surfaces`] cache so footsteps,
    /// wading, bullets, and particles reuse loaded `collision_*.nmesh` cells.
    #[must_use]
    pub fn shared_surfaces(&self) -> Arc<Mutex<Surfaces>> {
        Arc::clone(&self.surfaces)
    }

    /// Populates all grass blocks around `eye` synchronously during level load
    /// so Frame 0 already contains full horizon-to-foreground detail foliage.
    pub fn warm_up(&mut self, shell: &Shell, eye: Vec3, ctx: &mut EngineContext) {
        let Some(raw_settings) = grass_settings(shell) else {
            return;
        };
        if self.groups.iter().all(|g| g.slots.is_empty()) {
            return;
        }
        let settings = clamp_ring_settings(raw_settings);
        self.density = settings.density;
        self.fade_end_m = settings.distance;
        self.last_fade_eye = eye;
        let unreal_eye = space::unreal_position(eye);
        let changes = self.grass.update(unreal_eye, settings);
        let mut built_blocks = Vec::with_capacity(changes.wanted.len());
        if let Ok(mut surf) = self.surfaces.lock() {
            surf.warm_around(unreal_eye, settings.distance * 100.0);
            for key in changes.wanted {
                let per_object = self.grass.build_block(key, settings.density, &mut surf);
                built_blocks.push((key, interleave_block_instances(per_object)));
            }
        }
        for (key, blades) in built_blocks {
            self.insert_built_block(key, blades, ctx);
        }
        self.flush_dirty_slots(usize::MAX, eye, ctx);
    }

    pub fn clear(&mut self, ctx: &mut EngineContext) {
        self.blocks.clear();
        self.grass.clear();
        let tick = ctx.world.tick;
        for group in &mut self.groups {
            for slot in &mut group.slots {
                slot.assigned_key = None;
                slot.dirty = false;
                slot.fully_grown = false;
                if slot.visible {
                    slot.visible = false;
                    if let Some(r) = ctx.world.renderables.get_mut_tracked(slot.entity, tick) {
                        r.visible = false;
                    }
                }
            }
        }
        self.pending.clear();
        self.generation = self.generation.wrapping_add(1);
        self.last_fade_eye = Vec3::splat(f32::INFINITY);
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
                    roughness: 0.92,
                    alpha_cutoff: 0.45,
                    subsurface: 0.28,
                    albedo_texture: albedo,
                    ..RuntimeMaterialDesc::default()
                },
            );
        }
    }

    pub fn step(
        &mut self,
        _dt: f32,
        _paused: bool,
        shell: &Shell,
        eye: Vec3,
        _anomalies: &[AnomalyWindSource],
        ctx: &mut EngineContext,
    ) {
        let Some(raw_settings) = grass_settings(shell) else {
            if !self.blocks.is_empty() {
                self.clear(ctx);
            }
            return;
        };
        let settings = clamp_ring_settings(raw_settings);
        if (settings.density - self.density).abs() > 1e-6 {
            self.clear(ctx);
            self.density = settings.density;
        }
        if self.groups.iter().all(|g| g.slots.is_empty()) {
            return;
        }
        let dist_changed = (settings.distance - self.fade_end_m).abs() > 0.5;
        self.fade_end_m = settings.distance;

        if let Some(ref rx) = self.worker_rx {
            let mut received = Vec::new();
            while let Ok(msg) = rx.try_recv() {
                received.push(msg);
            }
            for msg in received {
                if msg.generation != self.generation || !self.pending.remove(&msg.key) {
                    continue;
                }
                self.insert_built_block(msg.key, msg.blades, ctx);
            }
        }

        let unreal_eye = space::unreal_position(eye);
        let changes = self.grass.update(unreal_eye, settings);
        let tick = ctx.world.tick;
        for key in &changes.dropped {
            self.pending.remove(key);
            if self.blocks.remove(key).is_some() {
                for group in &mut self.groups {
                    for slot in &mut group.slots {
                        if slot.assigned_key == Some(*key) {
                            slot.assigned_key = None;
                            slot.dirty = false;
                            slot.fully_grown = false;
                            if slot.visible {
                                slot.visible = false;
                                if let Some(r) =
                                    ctx.world.renderables.get_mut_tracked(slot.entity, tick)
                                {
                                    r.visible = false;
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut new_keys = Vec::new();
        for key in changes.wanted {
            if !self.blocks.contains_key(&key) && self.pending.insert(key) {
                new_keys.push(key);
            }
        }
        if !new_keys.is_empty()
            && let Some(ref tx) = self.worker_tx
        {
            let _ = tx.send(WorkerCmd::Build {
                generation: self.generation,
                density: settings.density,
                keys: new_keys,
            });
        }

        // Refresh outer-band blocks smoothly when the player walks >= 3.5 m or changes GrassDistance;
        // inner blocks (`fully_grown == true` inside `fade_start_m`) stay untouched in VRAM!
        let moved_xz_sq = {
            let d = eye - self.last_fade_eye;
            d.x * d.x + d.z * d.z
        };
        if dist_changed || moved_xz_sq >= FADE_REFRESH_STEP_SQ_M {
            self.last_fade_eye = eye;
            let fade_start_m = self.fade_end_m * FADE_START_FRACTION;
            for group in &mut self.groups {
                for slot in &mut group.slots {
                    let Some(key) = slot.assigned_key else {
                        continue;
                    };
                    let max_d_m = block_farthest_corner_dist_m(key, unreal_eye);
                    if max_d_m > fade_start_m || !slot.fully_grown {
                        slot.dirty = true;
                    }
                }
            }
        }

        self.AssignUnboundBlocks(unreal_eye, ctx);
        self.flush_dirty_slots(MAX_BLOCK_FLUSHES_PER_FRAME, eye, ctx);
    }

    fn insert_built_block(
        &mut self,
        key: BlockKey,
        blades: Vec<GrassInstance>,
        ctx: &mut EngineContext,
    ) {
        let mut by_group: [Vec<GrassInstance>; MAX_GRASS_GROUPS] =
            std::array::from_fn(|_| Vec::new());
        for inst in blades {
            if let Some(Some(tpl)) = self.templates.get(usize::from(inst.object))
                && tpl.group_idx < MAX_GRASS_GROUPS
            {
                by_group[tpl.group_idx].push(inst);
            }
        }
        for (g_idx, group) in self.groups.iter_mut().enumerate() {
            if by_group[g_idx].is_empty() || group.slots.is_empty() {
                continue;
            }
            if let Some(slot) = group.slots.iter_mut().find(|s| s.assigned_key.is_none()) {
                slot.assigned_key = Some(key);
                slot.dirty = true;
                slot.fully_grown = false;
            }
        }
        let _ = ctx;
        self.blocks.insert(key, by_group);
    }

    #[allow(non_snake_case)]
    fn AssignUnboundBlocks(&mut self, unreal_eye: [f32; 3], ctx: &mut EngineContext) {
        let tick = ctx.world.tick;
        for (g_idx, group) in self.groups.iter_mut().enumerate() {
            if group.slots.is_empty() {
                continue;
            }
            // Collect blocks that have blades in this group and aren't yet assigned a slot.
            for (&key, per_group) in &self.blocks {
                if per_group[g_idx].is_empty() {
                    continue;
                }
                if group.slots.iter().any(|s| s.assigned_key == Some(key)) {
                    continue;
                }
                if let Some(free_slot) = group.slots.iter_mut().find(|s| s.assigned_key.is_none()) {
                    free_slot.assigned_key = Some(key);
                    free_slot.dirty = true;
                    free_slot.fully_grown = false;
                    continue;
                }
                // Evict the farthest occupied slot only if `key` is at least 4 m closer (hysteresis).
                let cand_d2 = block_center_dist_sq_cm(key, unreal_eye);
                if let Some((worst_idx, worst_d2)) = group
                    .slots
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, s)| {
                        s.assigned_key
                            .map(|k| (idx, block_center_dist_sq_cm(k, unreal_eye)))
                    })
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    && cand_d2 + 400.0 * 400.0 < worst_d2
                {
                    let slot = &mut group.slots[worst_idx];
                    slot.assigned_key = Some(key);
                    slot.dirty = true;
                    slot.fully_grown = false;
                    if slot.visible {
                        slot.visible = false;
                        if let Some(r) = ctx.world.renderables.get_mut_tracked(slot.entity, tick) {
                            r.visible = false;
                        }
                    }
                }
            }
        }
    }

    fn flush_dirty_slots(&mut self, max_flushes: usize, eye: Vec3, ctx: &mut EngineContext) {
        let unreal_eye = space::unreal_position(eye);
        let fade_end_m = self.fade_end_m.max(20.0);
        let fade_start_m = fade_end_m * FADE_START_FRACTION;
        let inv_fade_span = 1.0 / (fade_end_m - fade_start_m).max(1.0);
        let tick = ctx.world.tick;
        let mut flushed = 0usize;

        for (g_idx, group) in self.groups.iter_mut().enumerate() {
            for slot in &mut group.slots {
                if !slot.dirty {
                    continue;
                }
                if flushed >= max_flushes {
                    return;
                }
                let Some(key) = slot.assigned_key else {
                    slot.dirty = false;
                    continue;
                };
                let Some(blades) = self.blocks.get(&key).map(|bg| &bg[g_idx]) else {
                    slot.assigned_key = None;
                    slot.dirty = false;
                    continue;
                };
                if max_flushes < usize::MAX && !crate::models::try_take_blas_refit_budget(1) {
                    return;
                }
                slot.dirty = false;

                let block_max_d_m = block_farthest_corner_dist_m(key, unreal_eye);
                let mut all_full = block_max_d_m <= fade_start_m;
                let mut positions: Vec<[f32; 3]> = Vec::with_capacity(VERTS_PER_BLOCK);
                let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(VERTS_PER_BLOCK);

                for inst in blades {
                    let Some(Some(tpl)) = self.templates.get(usize::from(inst.object)) else {
                        continue;
                    };
                    if positions.len() + tpl.tris.len() * 3 > VERTS_PER_BLOCK {
                        break;
                    }
                    let taper = if all_full {
                        1.0
                    } else {
                        let base_p = space::position(inst.position);
                        let dx = base_p.x - eye.x;
                        let dz = base_p.z - eye.z;
                        let d_m = (dx * dx + dz * dz).sqrt();
                        if d_m >= fade_end_m {
                            all_full = false;
                            continue;
                        }
                        if d_m > fade_start_m {
                            all_full = false;
                            let u = ((fade_end_m - d_m) * inv_fade_span).clamp(0.0, 1.0);
                            u * u * (3.0 - 2.0 * u)
                        } else {
                            1.0
                        }
                    };
                    let eff_scale = inst.scale * taper;
                    if eff_scale < 0.04 {
                        continue;
                    }
                    let (sin, cos) = inst.yaw.sin_cos();
                    for &(tri_pos, tri_uv) in &tpl.tris {
                        for k in 0..3 {
                            let placed = grass::place_precomputed(
                                sin,
                                cos,
                                eff_scale,
                                inst.position,
                                tri_pos[k],
                            );
                            let p = space::position(placed);
                            positions.push([p.x, p.y, p.z]);
                            uvs.push(tri_uv[k]);
                        }
                    }
                }

                if positions.is_empty() {
                    slot.fully_grown = false;
                    if slot.visible {
                        slot.visible = false;
                        if let Some(r) = ctx.world.renderables.get_mut_tracked(slot.entity, tick) {
                            r.visible = false;
                        }
                    }
                    continue;
                }

                // Collapse all unused tail triangles to Vertex 0 of THIS 16m block (`0` AABB inflation!).
                let anchor = positions[0];
                positions.resize(VERTS_PER_BLOCK, anchor);
                uvs.resize(VERTS_PER_BLOCK, [0.0, 0.0]);
                ctx.assets.update_deformable_mesh_with_uvs_and_colors(
                    slot.mesh_id,
                    positions,
                    self.normals_template.clone(),
                    uvs,
                    Vec::new(),
                );
                slot.fully_grown = all_full;
                if !slot.visible {
                    slot.visible = true;
                    if let Some(r) = ctx.world.renderables.get_mut_tracked(slot.entity, tick) {
                        r.visible = true;
                    }
                }
                flushed += 1;
            }
        }
    }
}

fn clamp_ring_settings(mut settings: GrassSettings) -> GrassSettings {
    settings.distance = settings.distance.clamp(20.0, RING_FULL_COVERAGE_RADIUS_M);
    settings
}

fn block_center_dist_sq_cm(key: BlockKey, unreal_eye: [f32; 3]) -> f32 {
    let cx = (key.0 as f32 + 0.5) * grass::BLOCK_SIZE;
    let cy = (key.1 as f32 + 0.5) * grass::BLOCK_SIZE;
    let dx = cx - unreal_eye[0];
    let dy = cy - unreal_eye[1];
    dx * dx + dy * dy
}

fn block_farthest_corner_dist_m(key: BlockKey, unreal_eye: [f32; 3]) -> f32 {
    let min_x = key.0 as f32 * grass::BLOCK_SIZE;
    let min_y = key.1 as f32 * grass::BLOCK_SIZE;
    let max_x = min_x + grass::BLOCK_SIZE;
    let max_y = min_y + grass::BLOCK_SIZE;
    let fx = (unreal_eye[0] - min_x)
        .abs()
        .max((unreal_eye[0] - max_x).abs());
    let fy = (unreal_eye[1] - min_y)
        .abs()
        .max((unreal_eye[1] - max_y).abs());
    (fx * fx + fy * fy).sqrt() * 0.01
}

/// Deterministically interleaves a block's instances across its 64 slots so any
/// ultra-dense block cap distributes uniformly across the 16×16 m square.
fn interleave_block_instances(per_object: Vec<Vec<GrassInstance>>) -> Vec<GrassInstance> {
    let total: usize = per_object.iter().map(Vec::len).sum();
    let mut flat = Vec::with_capacity(total);
    for list in per_object {
        flat.extend(list);
    }
    flat.sort_unstable_by_key(|inst| {
        let hx = (inst.position[0].to_bits()).wrapping_mul(0x9E37_79B9);
        let hy = (inst.position[1].to_bits()).wrapping_mul(0x85EB_CA6B);
        let h = hx ^ hy.rotate_left(13);
        h ^ (h >> 16)
    });
    flat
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
            let (sin, cos) = instance.yaw.sin_cos();
            for vertex in &object.vertices {
                let placed = grass::place_precomputed(
                    sin,
                    cos,
                    instance.scale,
                    instance.position,
                    vertex.position,
                );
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

    #[test]
    fn interleaved_block_instances_preserve_count_and_determinism() {
        let inst = |x: f32, y: f32| GrassInstance {
            object: 0,
            position: [x, y, 0.0],
            yaw: 0.25,
            scale: 1.0,
            sun: 1.0,
            hemi: 1.0,
        };
        let a = interleave_block_instances(vec![vec![inst(0.0, 0.0), inst(200.0, 400.0)]]);
        let b = interleave_block_instances(vec![vec![inst(0.0, 0.0), inst(200.0, 400.0)]]);
        assert_eq!(a, b);
        assert_eq!(a.len(), 2);
    }
}
