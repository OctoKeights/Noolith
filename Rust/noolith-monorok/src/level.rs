//! Spawning and running a loaded [`LevelScene`] on Monorok: uploads `.ntex`
//! textures, `.nmesh` sections, and [`RuntimeMaterialDesc`] looks into
//! [`EngineAssetStore`], spawns level pieces and lamps in [`World`], drives
//! [`LevelEnvironment`], [`LevelGrass`], and `level.hom` view-occlusion
//! culling (`HomRasterizer`), and rebuilds materials/lamps/props live when
//! settings change. Port of `level.rs` (on `bevy-last`).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use monorok::core::{Mat4, Vec3};
use monorok::ecs::{Entity, Renderable, Transform, World};
use monorok::{EngineContext, RuntimeMeshAsset};
use noolith_data::game_materials::GameMaterialLibrary;
use noolith_data::level::LevelLight;
use noolith_data::level_spawn::StaticParticle;
use noolith_data::occlusion::{HomRasterizer, HomTriangle};
use noolith_game::animation::Animator;
use noolith_game::lamps::LampSettings;
use noolith_game::materials::ShininessSettings;
use noolith_script::player::PlayerGame;

use crate::anomalies::AnomaliesState;
use crate::bullets::BulletsState;
use crate::environment::{self, LevelEnvironment, SUN_LUX};
use crate::grass::LevelGrass;
use crate::items::LevelItems;
use crate::lamps;
use crate::materials::{self, DrawSettings, DrawnLook};
use crate::models::{self, AnimatedInstance, Placing, RuntimeModels};
use crate::particles::{LevelParticles, ParticleCache};
use crate::people::PeopleState;
use crate::physics::{LevelPhysics, SpawnedPhysicProp};
use crate::player::LevelPlayer;
use crate::scene::{
    LevelScene, LoadedStaticModel, Look, ModelScene, PhysicModel, Piece, PlacedItem, PlacedModel,
    PlacedPhysic, Skin, StaticColliderShape,
};
use crate::shell::Shell;
use crate::sound::{LevelSound, SoundSystem};
use crate::torch::PlayerTorch;
use crate::{LevelChoice, log_debug, log_info, log_warn, space};

/// World-space AABB tested against [`LevelHom`] each frame.
#[derive(Clone, Copy, Debug)]
pub struct HomBounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// Active `level.hom` triangles (in Monorok world space) and software `1/w`
/// rasterizer.
pub struct LevelHom {
    pub triangles: Vec<HomTriangle>,
    pub rasterizer: HomRasterizer,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SpawnSettings {
    draw: DrawSettings,
    lamps: Option<LampSettings>,
    props: bool,
}

#[must_use]
pub fn draw_settings(shell: &Shell) -> DrawSettings {
    let settings = &shell.settings;
    let defaults = ShininessSettings::default();
    DrawSettings {
        shininess: if defaults.matte {
            defaults
        } else {
            ShininessSettings {
                shininess: settings.get("noolith.Shininess"),
                ..defaults
            }
        },
        terrain_detail_scale: settings.get("noolith.TerrainDetailScale"),
    }
}

impl SpawnSettings {
    fn of(shell: &Shell) -> Self {
        let settings = &shell.settings;
        Self {
            draw: draw_settings(shell),
            lamps: settings.is_on("noolith.LevelLights").then(|| LampSettings {
                intensity: settings.get("noolith.LampIntensity"),
                shadows: settings.is_on("noolith.LampShadows"),
                fade: noolith_game::lamps::DEFAULT_FADE,
            }),
            props: settings.is_on("noolith.LevelProps"),
        }
    }
}

/// Computes a world-space [`HomBounds`] AABB for `[min, max]` transformed by
/// `transform`.
#[must_use]
pub fn transform_aabb(min: Vec3, max: Vec3, transform: Transform) -> HomBounds {
    if transform == Transform::IDENTITY {
        return HomBounds {
            min: [min.x, min.y, min.z],
            max: [max.x, max.y, max.z],
        };
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for mask in 0..8u8 {
        let corner = Vec3::new(
            if mask & 1 == 0 { min.x } else { max.x },
            if mask & 2 == 0 { min.y } else { max.y },
            if mask & 4 == 0 { min.z } else { max.z },
        );
        let world = space::transform_point(&transform, corner);
        lo = lo.min(world);
        hi = hi.max(world);
    }
    HomBounds {
        min: [lo.x, lo.y, lo.z],
        max: [hi.x, hi.y, hi.z],
    }
}

/// Maximum static world-space chunks produced per level so every unique level
/// material keeps its own `Look` without cross-material merging while staying
/// well inside Vulkan's `4,096` `maxMemoryAllocationCount` ceiling.
const MAX_STATIC_CHUNKS: usize = 480;

/// Starting XZ sector width (metres) for static piece chunking; doubled
/// automatically on large maps until chunk count fits [`MAX_STATIC_CHUNKS`].
const MIN_CHUNK_SECTOR_M: f32 = 128.0;

/// Camera-relative cull distance (metres), slightly beyond Monorok's `300 m`
/// `primaryRay.TMax` in `aaaa_pbr_gi_post.slang`.
const CULL_DISTANCE_M: f32 = 315.0;

/// Distance ceiling for small dynamic rigid-body props, lying items, and
/// un-chunked point-placed entities so sub-pixel clutter across a `1 km` map
/// does not bloat `gSceneTlas`.
const PROP_CULL_DISTANCE_M: f32 = 90.0;

#[must_use]
fn aabb_distance_sq(bounds: &HomBounds, p: Vec3) -> f32 {
    let cx = p.x.clamp(bounds.min[0], bounds.max[0]);
    let cy = p.y.clamp(bounds.min[1], bounds.max[1]);
    let cz = p.z.clamp(bounds.min[2], bounds.max[2]);
    Vec3::new(p.x - cx, p.y - cy, p.z - cz).length_sq()
}

#[must_use]
fn flatten_mat4(m: &Mat4) -> [f32; 16] {
    [
        m.cols[0][0],
        m.cols[0][1],
        m.cols[0][2],
        m.cols[0][3],
        m.cols[1][0],
        m.cols[1][1],
        m.cols[1][2],
        m.cols[1][3],
        m.cols[2][0],
        m.cols[2][1],
        m.cols[2][2],
        m.cols[2][3],
        m.cols[3][0],
        m.cols[3][1],
        m.cols[3][2],
        m.cols[3][3],
    ]
}

/// Rasterizes `hom` against `view_proj` and marks occluded [`Renderable`]s
/// with `culled = true`.
pub fn update_hom_occlusion(world: &mut World, hom: &mut LevelHom, view_proj: &Mat4) {
    let vp_flat = flatten_mat4(view_proj);
    hom.rasterizer.prepare(&hom.triangles, &vp_flat);
    let Some(bounds_col) = world.custom_column::<HomBounds>() else {
        return;
    };
    let pairs: Vec<(Entity, HomBounds)> = bounds_col.iter().map(|(e, &b)| (e, b)).collect();
    let tick = world.tick;
    if !hom.rasterizer.is_active() {
        for (ent, _) in pairs {
            if world.renderables.get(ent).is_some_and(|r| r.culled)
                && let Some(r) = world.renderables.get_mut_tracked(ent, tick)
            {
                r.culled = false;
            }
        }
        return;
    }
    for (ent, bounds) in pairs {
        let want_culled = !hom
            .rasterizer
            .is_aabb_visible(&vp_flat, bounds.min, bounds.max);
        if world
            .renderables
            .get(ent)
            .is_some_and(|r| r.culled != want_culled)
            && let Some(r) = world.renderables.get_mut_tracked(ent, tick)
        {
            r.culled = want_culled;
        }
    }
}

/// Overrides Monorok's origin-centric `RenderCullAndSortSystem` (`150 m` from
/// `(0, 0, 0)`) with camera-relative `315 m` distance culling and optional
/// `level.hom` view-occlusion culling.
pub fn update_camera_culling(world: &mut World, eye: Vec3, hom: Option<(&mut LevelHom, &Mat4)>) {
    let mut render_ents = Vec::new();
    let mut pairs = Vec::new();
    update_camera_culling_scratch(world, eye, hom, &mut render_ents, &mut pairs);
}

fn update_camera_culling_scratch(
    world: &mut World,
    eye: Vec3,
    hom: Option<(&mut LevelHom, &Mat4)>,
    render_ents: &mut Vec<Entity>,
    pairs: &mut Vec<(Entity, HomBounds)>,
) {
    let max_dist_sq = CULL_DISTANCE_M * CULL_DISTANCE_M;
    let prop_dist_sq = PROP_CULL_DISTANCE_M * PROP_CULL_DISTANCE_M;
    let tick = world.tick;

    render_ents.clear();
    {
        let hom_col = world.custom_column::<HomBounds>();
        render_ents.extend(world.renderables.iter().filter_map(|(ent, _)| {
            if hom_col.is_some_and(|col| col.get(ent).is_some()) {
                None
            } else {
                Some(ent)
            }
        }));
    }
    for &ent in render_ents.iter() {
        let want_culled = world.transforms.get(ent).is_some_and(|tr| {
            *tr != Transform::IDENTITY && (tr.position - eye).length_sq() > prop_dist_sq
        });
        if world
            .renderables
            .get(ent)
            .is_some_and(|r| r.culled != want_culled)
            && let Some(r) = world.renderables.get_mut_tracked(ent, tick)
        {
            r.culled = want_culled;
        }
    }

    pairs.clear();
    if let Some(col) = world.custom_column::<HomBounds>() {
        pairs.extend(col.iter().map(|(e, &b)| (e, b)));
    }
    if pairs.is_empty() {
        return;
    }

    let far_for_bounds = |bounds: &HomBounds| {
        let dx = bounds.max[0] - bounds.min[0];
        let dy = bounds.max[1] - bounds.min[1];
        let dz = bounds.max[2] - bounds.min[2];
        let diag_sq = dx * dx + dy * dy + dz * dz;
        let limit_sq = if diag_sq < 1.8 * 1.8 {
            52.0 * 52.0
        } else if diag_sq < 16.0 * 16.0 {
            prop_dist_sq
        } else if diag_sq < 80.0 * 80.0 {
            255.0 * 255.0
        } else {
            max_dist_sq
        };
        aabb_distance_sq(bounds, eye) > limit_sq
    };

    if let Some((hom, view_proj)) = hom {
        let vp_flat = flatten_mat4(view_proj);
        hom.rasterizer
            .prepare_with_eye(&hom.triangles, &vp_flat, Some([eye.x, eye.y, eye.z]));
        let hom_active = hom.rasterizer.is_active();
        for &(ent, ref bounds) in pairs.iter() {
            let dist_sq = aabb_distance_sq(bounds, eye);
            let far = {
                let dx = bounds.max[0] - bounds.min[0];
                let dy = bounds.max[1] - bounds.min[1];
                let dz = bounds.max[2] - bounds.min[2];
                let diag_sq = dx * dx + dy * dy + dz * dz;
                let limit_sq = if diag_sq < 1.8 * 1.8 {
                    52.0 * 52.0
                } else if diag_sq < 16.0 * 16.0 {
                    prop_dist_sq
                } else if diag_sq < 80.0 * 80.0 {
                    255.0 * 255.0
                } else {
                    max_dist_sq
                };
                dist_sq > limit_sq
            };
            let Some(cur_r) = world.renderables.get(ent) else {
                continue;
            };
            let near_for_rt_occlusion = dist_sq <= 60.0 * 60.0;
            // Keep nearby shadow-casting roofs, ship hulls, ceilings, and exterior walls in
            // `gSceneTlas` even when above/behind the camera frustum or behind an inner HOM
            // partition so outdoor sun & sky rays never leak into enclosed buildings!
            let occluded = hom_active
                && !far
                && !(cur_r.cast_shadows && near_for_rt_occlusion)
                && !hom
                    .rasterizer
                    .is_aabb_visible(&vp_flat, bounds.min, bounds.max);
            let want_culled = far || occluded;
            if cur_r.culled != want_culled
                && let Some(r) = world.renderables.get_mut_tracked(ent, tick)
            {
                r.culled = want_culled;
            }
        }
    } else {
        for &(ent, ref bounds) in pairs.iter() {
            let want_culled = far_for_bounds(bounds);
            if world
                .renderables
                .get(ent)
                .is_some_and(|r| r.culled != want_culled)
                && let Some(r) = world.renderables.get_mut_tracked(ent, tick)
            {
                r.culled = want_culled;
            }
        }
    }
}

/// World-space merged static mesh chunk sharing one `(look, prop, sector)` key.
pub struct MergedStaticChunk {
    pub look: usize,
    pub prop: bool,
    pub mesh: RuntimeMeshAsset,
    pub bounds: HomBounds,
}

#[derive(Default)]
struct ChunkAccumulator {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
    min: Vec3,
    max: Vec3,
}

impl ChunkAccumulator {
    fn new() -> Self {
        Self {
            positions: Vec::new(),
            normals: Vec::new(),
            uvs: Vec::new(),
            indices: Vec::new(),
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
        }
    }
}

/// Merges static `pieces` into world-space [`MergedStaticChunk`]s, keeping
/// localized materials in tight single-AABB chunks and splitting widespread
/// map-spanning materials (terrain, foliage, roads, walls) into `2x2` or `3x3`
/// spatial sub-sectors up to [`MAX_STATIC_CHUNKS`] so hardware RT `TLAS`
/// traversal never tests 260 overlapping `1 km x 1 km` world-wide BLASes.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn merge_static_pieces(
    pieces: &[Piece],
    template_meshes: &[RuntimeMeshAsset],
    mesh_bounds: &[Option<(Vec3, Vec3)>],
    looks: &[Look],
) -> Vec<MergedStaticChunk> {
    let _ = MIN_CHUNK_SECTOR_M;
    if pieces.is_empty() {
        return Vec::new();
    }

    let mut exact_pairs: HashSet<(usize, bool)> = HashSet::new();
    for piece in pieces {
        if let Some(src) = template_meshes.get(piece.mesh)
            && src.indices.len() >= 3
            && src.positions.len() >= 3
        {
            exact_pairs.insert((piece.look, piece.prop));
        }
    }
    if exact_pairs.is_empty() {
        return Vec::new();
    }
    let fold_prop = exact_pairs.len() > MAX_STATIC_CHUNKS;

    struct BaseGroup {
        look: usize,
        prop: bool,
        members: Vec<(usize, Vec3)>,
        min_x: f32,
        max_x: f32,
        min_z: f32,
        max_z: f32,
        tris: usize,
        grid_n: usize,
    }

    let mut group_map: HashMap<(usize, bool), usize> = HashMap::with_capacity(exact_pairs.len());
    let mut groups: Vec<BaseGroup> = Vec::with_capacity(exact_pairs.len());
    for (p_idx, piece) in pieces.iter().enumerate() {
        let Some(src) = template_meshes.get(piece.mesh) else {
            continue;
        };
        if src.indices.len() < 3 || src.positions.len() < 3 {
            continue;
        }
        let center = if let Some(&(lo, hi)) = mesh_bounds.get(piece.mesh).and_then(Option::as_ref) {
            space::transform_point(&piece.transform, (lo + hi) * 0.5)
        } else {
            piece.transform.position
        };
        let prop_key = !fold_prop && piece.prop;
        let g_idx = match group_map.get(&(piece.look, prop_key)) {
            Some(&i) => i,
            None => {
                let i = groups.len();
                group_map.insert((piece.look, prop_key), i);
                groups.push(BaseGroup {
                    look: piece.look,
                    prop: prop_key,
                    members: Vec::new(),
                    min_x: f32::INFINITY,
                    max_x: f32::NEG_INFINITY,
                    min_z: f32::INFINITY,
                    max_z: f32::NEG_INFINITY,
                    tris: 0,
                    grid_n: 1,
                });
                i
            }
        };
        let g = &mut groups[g_idx];
        g.min_x = g.min_x.min(center.x);
        g.max_x = g.max_x.max(center.x);
        g.min_z = g.min_z.min(center.z);
        g.max_z = g.max_z.max(center.z);
        g.tris += src.indices.len() / 3;
        g.members.push((p_idx, center));
    }

    let cell_index = |center: Vec3, g: &BaseGroup, n: usize| -> (i32, i32) {
        if n <= 1 {
            return (0, 0);
        }
        let span_x = (g.max_x - g.min_x).max(1.0);
        let span_z = (g.max_z - g.min_z).max(1.0);
        let nf = n as f32;
        let max_c = (n - 1) as i32;
        let qx = (((center.x - g.min_x) / span_x) * nf).floor() as i32;
        let qz = (((center.z - g.min_z) / span_z) * nf).floor() as i32;
        (qx.clamp(0, max_c), qz.clamp(0, max_c))
    };

    let count_occupied = |g: &BaseGroup, n: usize| -> usize {
        let mut mask = 0u16;
        for &(_, c) in &g.members {
            let (qx, qz) = cell_index(c, g, n);
            let bit = (qx as usize) * n + (qz as usize);
            mask |= 1u16 << bit;
        }
        mask.count_ones() as usize
    };

    let mut used_chunks = groups.len();
    if used_chunks < MAX_STATIC_CHUNKS {
        let mut ranked: Vec<(f32, usize)> = groups
            .iter()
            .enumerate()
            .filter_map(|(gi, g)| {
                let span = (g.max_x - g.min_x).max(g.max_z - g.min_z);
                (span > 130.0 && g.members.len() >= 4)
                    .then_some((span * (g.tris.max(1) as f32).sqrt(), gi))
            })
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, gi) in ranked {
            if used_chunks >= MAX_STATIC_CHUNKS {
                break;
            }
            let g = &groups[gi];
            let span = (g.max_x - g.min_x).max(g.max_z - g.min_z);
            let mut chosen_n = 1usize;
            let mut chosen_occ = 1usize;
            if span > 300.0 && g.members.len() >= 12 {
                let occ3 = count_occupied(g, 3);
                if occ3 > 1 && used_chunks + (occ3 - 1) <= MAX_STATIC_CHUNKS {
                    chosen_n = 3;
                    chosen_occ = occ3;
                }
            }
            if chosen_n == 1 && span > 130.0 && g.members.len() >= 4 {
                let occ2 = count_occupied(g, 2);
                if occ2 > 1 && used_chunks + (occ2 - 1) <= MAX_STATIC_CHUNKS {
                    chosen_n = 2;
                    chosen_occ = occ2;
                }
            }
            if chosen_n > 1 {
                groups[gi].grid_n = chosen_n;
                used_chunks += chosen_occ - 1;
            }
        }
    }

    let mut chunk_order: Vec<(usize, bool, i32, i32)> = Vec::with_capacity(used_chunks.max(16));
    let mut chunk_map: HashMap<(usize, i32, i32), usize> =
        HashMap::with_capacity(used_chunks.max(16));
    let mut accumulators: Vec<ChunkAccumulator> = Vec::with_capacity(used_chunks.max(16));

    for (gi, g) in groups.iter().enumerate() {
        let is_wallmark = looks.get(g.look).is_some_and(|l| {
            matches!(l.kind, crate::scene::LookKind::Wallmark)
                || (matches!(l.kind, crate::scene::LookKind::Surface { .. })
                    && matches!(
                        l.blend,
                        crate::scene::Blend::Multiply | crate::scene::Blend::Alpha
                    ))
        });
        for &(p_idx, center) in &g.members {
            let piece = &pieces[p_idx];
            let Some(src) = template_meshes.get(piece.mesh) else {
                continue;
            };
            let (sx, sz) = cell_index(center, g, g.grid_n);
            let map_key = (gi, sx, sz);
            let acc_idx = match chunk_map.get(&map_key) {
                Some(&idx) => idx,
                None => {
                    let idx = accumulators.len();
                    chunk_map.insert(map_key, idx);
                    chunk_order.push((g.look, g.prop, sx, sz));
                    accumulators.push(ChunkAccumulator::new());
                    idx
                }
            };
            let acc = &mut accumulators[acc_idx];
            let Ok(base) = u32::try_from(acc.positions.len()) else {
                continue;
            };
            let Ok(vtx_count) = u32::try_from(src.positions.len()) else {
                continue;
            };
            if base.checked_add(vtx_count).is_none() {
                continue;
            }

            let tf = &piece.transform;
            let is_identity = *tf == Transform::IDENTITY;
            let s = tf.scale;
            let flip_winding = (s.x * s.y * s.z) < 0.0;
            let inv_scale = Vec3::new(
                if s.x.abs() > 1e-6 { 1.0 / s.x } else { 1.0 },
                if s.y.abs() > 1e-6 { 1.0 / s.y } else { 1.0 },
                if s.z.abs() > 1e-6 { 1.0 / s.z } else { 1.0 },
            );

            acc.positions.reserve(src.positions.len());
            acc.normals.reserve(src.positions.len());
            acc.uvs.reserve(src.positions.len());
            for (vi, &raw_p) in src.positions.iter().enumerate() {
                let raw_n = src.normals.get(vi).copied().unwrap_or([0.0, 1.0, 0.0]);
                let wn = if is_identity {
                    let v = Vec3::new(raw_n[0], raw_n[1], raw_n[2]).normalize_or_zero();
                    if v == Vec3::ZERO { Vec3::Y } else { v }
                } else {
                    let n = Vec3::new(raw_n[0], raw_n[1], raw_n[2]);
                    let v = (tf.rotation * n.component_mul(inv_scale)).normalize_or_zero();
                    if v == Vec3::ZERO { Vec3::Y } else { v }
                };

                let p = Vec3::new(raw_p[0], raw_p[1], raw_p[2]);
                let mut wp = if is_identity {
                    p
                } else {
                    space::transform_point(tf, p)
                };
                if is_wallmark {
                    // Offset static coplanar wallmarks 2.5 mm along their surface normal so
                    // hardware ray queries (`rqPrimary`) never Z-fight against floor/wall tiles.
                    wp += wn * 0.0025;
                }
                acc.min = acc.min.min(wp);
                acc.max = acc.max.max(wp);
                acc.positions.push([wp.x, wp.y, wp.z]);
                if is_identity {
                    acc.normals.push(raw_n);
                } else {
                    acc.normals.push([wn.x, wn.y, wn.z]);
                }

                acc.uvs.push(src.uvs.get(vi).copied().unwrap_or([0.0, 0.0]));
            }

            let (tris, _) = src.indices.as_chunks::<3>();
            acc.indices.reserve(tris.len() * 3);
            if flip_winding {
                for &[a, b, c] in tris {
                    acc.indices.extend([base + a, base + c, base + b]);
                }
            } else {
                for &[a, b, c] in tris {
                    acc.indices.extend([base + a, base + b, base + c]);
                }
            }
        }
    }

    let mut out: Vec<MergedStaticChunk> = chunk_order
        .into_iter()
        .zip(accumulators)
        .filter_map(|((look, prop, _, _), acc)| {
            if acc.indices.is_empty() {
                return None;
            }
            Some(MergedStaticChunk {
                look,
                prop,
                mesh: RuntimeMeshAsset {
                    positions: acc.positions,
                    normals: acc.normals,
                    uvs: acc.uvs,
                    indices: acc.indices,
                    deformable: false,
                },
                bounds: HomBounds {
                    min: [acc.min.x, acc.min.y, acc.min.z],
                    max: [acc.max.x, acc.max.y, acc.max.z],
                },
            })
        })
        .collect();
    if out.len() > MAX_STATIC_CHUNKS {
        // Coalesce spatial sub-sectors that share the exact same `(look, prop)` first so
        // alpha-masked foliage/trees, glass, water, and distinct wall materials NEVER
        // inherit a foreign material!
        let mut merged_same_look: Vec<MergedStaticChunk> = Vec::with_capacity(out.len());
        let mut by_look: HashMap<(usize, bool), usize> = HashMap::new();
        for chunk in out {
            if let Some(&dst_idx) = by_look.get(&(chunk.look, chunk.prop)) {
                let dst = &mut merged_same_look[dst_idx];
                if let Ok(base) = u32::try_from(dst.mesh.positions.len())
                    && u32::try_from(chunk.mesh.positions.len())
                        .ok()
                        .and_then(|n| base.checked_add(n))
                        .is_some()
                {
                    dst.mesh.positions.extend(chunk.mesh.positions);
                    dst.mesh.normals.extend(chunk.mesh.normals);
                    dst.mesh.uvs.extend(chunk.mesh.uvs);
                    for idx in chunk.mesh.indices {
                        dst.mesh.indices.push(base + idx);
                    }
                    for k in 0..3 {
                        dst.bounds.min[k] = dst.bounds.min[k].min(chunk.bounds.min[k]);
                        dst.bounds.max[k] = dst.bounds.max[k].max(chunk.bounds.max[k]);
                    }
                    continue;
                }
            } else {
                by_look.insert((chunk.look, chunk.prop), merged_same_look.len());
            }
            merged_same_look.push(chunk);
        }
        out = merged_same_look;
        if out.len() > MAX_STATIC_CHUNKS {
            out.sort_by_key(|c| std::cmp::Reverse(c.mesh.indices.len()));
            out.truncate(MAX_STATIC_CHUNKS);
        }
    }
    out
}

/// Spawned lying inventory item awaiting registration with `items.rs`.
#[derive(Clone, Debug)]
pub struct SpawnedLyingItem {
    pub section: String,
    pub spawn_key: String,
    pub position: Vec3,
    pub prop: SpawnedPhysicProp,
}

/// Live uploaded state of an active level in `AppState::Playing`.
pub struct ActiveLevel {
    pub name: String,
    pub cell_or_piece_count: usize,
    pub texture_ids: Vec<u32>,
    pub template_meshes: Vec<RuntimeMeshAsset>,
    pub mesh_ids: Vec<u32>,
    pub mesh_skins: Vec<Option<Arc<Skin>>>,
    pub mesh_bounds: Vec<Option<(Vec3, Vec3)>>,
    pub looks: Vec<Look>,
    pub material_slots: Vec<u32>,
    pub pieces: Vec<Piece>,
    pub piece_entities: Vec<(Entity, bool)>,
    pub lamp_entities: Vec<Entity>,
    pub extra_entities: Vec<Entity>,
    pub lights: Vec<LevelLight>,
    pub sun: Vec3,
    pub min: Vec3,
    pub max: Vec3,
    pub player_start: Option<(Vec3, f32)>,
    pub colliders: Vec<(Transform, StaticColliderShape, Option<usize>)>,
    pub material_library: Option<Arc<GameMaterialLibrary>>,
    pub models: Vec<ModelScene>,
    pub animated: Vec<PlacedModel>,
    pub animated_instances: Vec<AnimatedInstance>,
    pub physic_models: Vec<PhysicModel>,
    pub physic: Vec<PlacedPhysic>,
    pub items: Vec<PlacedItem>,
    pub spawned_items: Vec<SpawnedLyingItem>,
    pub physics: LevelPhysics,
    pub runtime_models: RuntimeModels,
    pub player: LevelPlayer,
    pub torch: PlayerTorch,
    pub level_sound: LevelSound,
    pub level_items: LevelItems,
    pub people: PeopleState,
    pub bullets: BulletsState,
    pub anomalies: AnomaliesState,
    pub particles: LevelParticles,
    pub zones: Vec<noolith_game::spawn::SpawnZone>,
    pub static_particles: Vec<StaticParticle>,
    pub grass: Option<LevelGrass>,
    pub hom: Option<LevelHom>,
    pub environment: Option<LevelEnvironment>,
    pub overlay_label: String,
    spawned_settings: SpawnSettings,
    last_cull_pose: Option<(Vec3, Vec3, u8)>,
    lamp_fade_cache: lamps::LampFadeCache,
    cull_render_ents: Vec<Entity>,
    cull_hom_pairs: Vec<(Entity, HomBounds)>,
}

impl ActiveLevel {
    /// Uploads all textures, meshes, materials, lamps, grass, HOM, animated
    /// models, Jolt physics props, player, torch, audio, and weather of `scene`
    /// into `ctx`.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn spawn_from_scene(
        scene: LevelScene,
        choice: &LevelChoice,
        shell: &Shell,
        start_camera: Option<Transform>,
        saved_pose: Option<(Vec3, f32, f32)>,
        start_torch: bool,
        particle_cache: &mut ParticleCache,
        ctx: &mut EngineContext,
    ) -> Self {
        for problem in &scene.problems {
            log_warn!("Noolith: {problem}");
        }

        // Rank referenced terrain splats, grass, diffuse albedos, and reconstructed
        // normal maps within an `860`-slot level budget (leaving `148+` slots in
        // `MAX_ATLAS_TEXTURES = 1,008` for UI, `.ogm` videos, HUD weapons, and NPCs).
        let img_count = scene.images.len();
        let mut img_uses = vec![0usize; img_count];
        for piece in &scene.pieces {
            if let Some(look) = scene.looks.get(piece.look) {
                if let Some(b) = look.base
                    && let Some(slot) = img_uses.get_mut(b)
                {
                    *slot += 10;
                }
                match &look.kind {
                    crate::scene::LookKind::Terrain(t) => {
                        for idx in [look.base, t.mask].into_iter().chain(t.details).flatten() {
                            if let Some(slot) = img_uses.get_mut(idx) {
                                *slot += 600;
                            }
                        }
                    }
                    crate::scene::LookKind::Surface {
                        bump_normal: Some(bn),
                        ..
                    } => {
                        if let Some(slot) = img_uses.get_mut(*bn) {
                            *slot += 2;
                        }
                    }
                    _ => {}
                }
            }
        }
        for look in &scene.looks {
            if let Some(b) = look.base
                && let Some(slot) = img_uses.get_mut(b)
            {
                *slot = (*slot).max(4);
            }
            match &look.kind {
                crate::scene::LookKind::Terrain(t) => {
                    for idx in [look.base, t.mask].into_iter().chain(t.details).flatten() {
                        if let Some(slot) = img_uses.get_mut(idx) {
                            *slot = (*slot).max(600);
                        }
                    }
                }
                crate::scene::LookKind::Surface {
                    bump_normal: Some(bn),
                    ..
                } => {
                    if let Some(slot) = img_uses.get_mut(*bn) {
                        *slot = (*slot).max(1);
                    }
                }
                _ => {}
            }
        }
        if let Some(ref g) = scene.grass {
            for (_, tex_idx) in g.objects.iter().flatten() {
                if let Some(ti) = *tex_idx
                    && let Some(slot) = img_uses.get_mut(ti)
                {
                    *slot += 400;
                }
            }
        }
        let max_tex_side = (shell.settings.get("noolith.MaxTextureSize").round() as u32)
            .clamp(512, crate::textures::MAX_BINDLESS_TEXTURE_SIDE);
        let mut ranked_imgs: Vec<usize> = (0..img_count).filter(|&i| img_uses[i] > 0).collect();
        ranked_imgs.sort_by_key(|&i| std::cmp::Reverse(img_uses[i]));
        let mut staged_images: Vec<Option<monorok::CompressedTextureAsset>> =
            scene.images.into_iter().map(Some).collect();
        let mut texture_ids = vec![u32::MAX; img_count];
        for idx in ranked_imgs {
            if let Some(mut tex) = staged_images[idx].take() {
                while tex.mips.len() > 1
                    && (tex.mips[0].width > max_tex_side || tex.mips[0].height > max_tex_side)
                {
                    tex.mips.remove(0);
                    tex.width = tex.mips[0].width;
                    tex.height = tex.mips[0].height;
                }
                texture_ids[idx] =
                    crate::textures::register_bindless_or_fallback(&mut ctx.assets, tex, 740)
                        .unwrap_or(u32::MAX);
            }
        }

        let premerged_chunks = scene.premerged_chunks;
        let template_meshes = scene.meshes;
        let mut physic_mesh_use_counts = vec![0usize; template_meshes.len()];
        for placed in &scene.physic {
            if let Some(pm) = scene.physic_models.get(placed.model) {
                for &(m_idx, _) in &pm.parts {
                    if let Some(c) = physic_mesh_use_counts.get_mut(m_idx) {
                        *c += 1;
                    }
                }
            }
        }
        for item in &scene.items {
            if let Some(pm) = scene.physic_models.get(item.physic.model) {
                for &(m_idx, _) in &pm.parts {
                    if let Some(c) = physic_mesh_use_counts.get_mut(m_idx) {
                        *c += 1;
                    }
                }
            }
        }
        let mut ranked_physic: Vec<usize> = (0..template_meshes.len())
            .filter(|&i| physic_mesh_use_counts[i] > 0)
            .collect();
        ranked_physic.sort_by_key(|&i| std::cmp::Reverse(physic_mesh_use_counts[i]));
        let mut used_by_physic = vec![false; template_meshes.len()];
        for idx in ranked_physic {
            used_by_physic[idx] = true;
        }
        let mesh_ids: Vec<u32> = template_meshes
            .iter()
            .enumerate()
            .map(|(idx, mesh)| {
                if used_by_physic[idx]
                    && mesh.positions.len() >= 3
                    && mesh.indices.len() >= 3
                    && mesh.indices.len().is_multiple_of(3)
                {
                    let mut static_copy = mesh.clone();
                    static_copy.deformable = false;
                    ctx.assets.register_mesh(static_copy)
                } else {
                    u32::MAX
                }
            })
            .collect();
        let mesh_skins: Vec<Option<Arc<Skin>>> = scene
            .mesh_skins
            .into_iter()
            .map(|s| s.map(Arc::new))
            .collect();

        let settings = SpawnSettings::of(shell);
        let drawn_looks: Vec<DrawnLook> = scene
            .looks
            .iter()
            .map(|look| materials::build_material(look, &texture_ids, &settings.draw))
            .collect();
        let material_slots: Vec<u32> = drawn_looks
            .iter()
            .map(|dl| ctx.assets.register_material(dl.material))
            .collect();

        let raw_piece_count = scene.pieces.len();
        let merged_chunks = premerged_chunks.unwrap_or_else(|| {
            let mut canonical_look: Vec<usize> = Vec::with_capacity(drawn_looks.len());
            for (i, dl) in drawn_looks.iter().enumerate() {
                let first = drawn_looks[..i]
                    .iter()
                    .position(|prev| prev == dl)
                    .unwrap_or(i);
                canonical_look.push(first);
            }
            let dedup_pieces: Vec<Piece> = scene
                .pieces
                .iter()
                .map(|p| Piece {
                    mesh: p.mesh,
                    look: canonical_look.get(p.look).copied().unwrap_or(p.look),
                    transform: p.transform,
                    prop: p.prop,
                })
                .collect();
            merge_static_pieces(
                &dedup_pieces,
                &template_meshes,
                &scene.mesh_bounds,
                &scene.looks,
            )
        });
        let mut piece_entities = Vec::with_capacity(merged_chunks.len());
        for chunk in merged_chunks {
            let Some(&mat_slot) = material_slots.get(chunk.look) else {
                continue;
            };
            let cast_shadows = drawn_looks.get(chunk.look).is_none_or(|dl| dl.cast_shadows);
            let mesh_id = ctx.assets.register_mesh(chunk.mesh);
            let ent = ctx.world.spawn();
            ctx.world
                .transforms
                .insert_tracked(ent, Transform::IDENTITY, ctx.world.tick);
            ctx.world.renderables.insert_tracked(
                ent,
                Renderable {
                    meshlet_asset_id: mesh_id,
                    material_slot: mat_slot,
                    cast_shadows,
                    visible: settings.props || !chunk.prop,
                    culled: false,
                },
                ctx.world.tick,
            );
            ctx.world.insert_custom(ent, chunk.bounds);
            piece_entities.push((ent, chunk.prop));
        }

        let mut animated_instances = Vec::with_capacity(scene.animated.len());
        for placed in &scene.animated {
            let Some(model_scene) = scene.models.get(placed.model) else {
                continue;
            };
            let inst = models::spawn_scene_animated(
                model_scene,
                placed,
                &template_meshes,
                &mesh_skins,
                &material_slots,
                &scene.looks,
                settings.props || !placed.prop,
                ctx,
            );
            let (bmin, bmax) = model_scene.bounds;
            let lo = space::position(bmin).min(space::position(bmax));
            let hi = space::position(bmin).max(space::position(bmax));
            if (hi - lo).length_sq() > 1e-4 {
                let hb = transform_aabb(lo, hi, placed.transform);
                for part in &inst.parts {
                    ctx.world.insert_custom(part.render_entity, hb);
                }
            }
            animated_instances.push(inst);
        }

        let mut physics = LevelPhysics::new(scene.material_library.clone());
        for (tf, shape, mtl) in &scene.colliders {
            physics.add_static_collider(*tf, shape.clone(), *mtl);
        }
        for obj in &scene.physic {
            if let Some(p_model) = scene.physic_models.get(obj.model) {
                physics.spawn_physic_object(
                    p_model,
                    obj,
                    &mesh_ids,
                    &template_meshes,
                    &mesh_skins,
                    &material_slots,
                    &scene.looks,
                    settings.lamps,
                    settings.props,
                    ctx,
                );
            }
        }
        let mut spawned_items = Vec::with_capacity(scene.items.len());
        for item in &scene.items {
            if let Some(p_model) = scene.physic_models.get(item.physic.model) {
                let prop = physics.spawn_physic_object(
                    p_model,
                    &item.physic,
                    &mesh_ids,
                    &template_meshes,
                    &mesh_skins,
                    &material_slots,
                    &scene.looks,
                    settings.lamps,
                    true,
                    ctx,
                );
                spawned_items.push(SpawnedLyingItem {
                    section: item.section.clone(),
                    spawn_key: item.spawn_key.clone(),
                    position: item.physic.transform.position,
                    prop,
                });
            }
        }

        physics.jolt.rebuild_broadphase();

        let lamp_entities = if let Some(lamp_settings) = settings.lamps {
            lamps::spawn_lamps(
                &mut ctx.world,
                &noolith_game::lamps::lamps(&scene.lights, lamp_settings),
            )
        } else {
            Vec::new()
        };

        let mut grass = scene.grass.map(|g| LevelGrass::new(g, &texture_ids, ctx));

        let hom = scene.hom.map(|h| {
            let triangles = h.transformed(
                |p| {
                    let v = space::from_xray_position(p);
                    [v.x, v.y, v.z]
                },
                true,
            );
            log_debug!("Noolith: level.hom, {} triangles", triangles.len());
            LevelHom {
                triangles,
                rasterizer: HomRasterizer::default(),
            }
        });

        let mut environment = LevelEnvironment::load(&choice.game_dir, shell, None);
        ctx.environment.sun_direction = scene.sun;
        ctx.environment.sun_color = Vec3::ONE;
        ctx.environment.sun_illuminance_lux = SUN_LUX;
        environment::apply_post_settings(shell, &mut ctx.environment);
        if let Some(ref mut env) = environment {
            env.step(0.0, true, shell, &mut ctx.environment);
            env.sync_sky_assets(&mut ctx.assets);
        }

        let mut player = LevelPlayer::new(
            scene.player_start,
            scene.min,
            scene.max,
            start_camera,
            saved_pose,
        );
        player.place_initial(&physics.jolt);
        let torch = PlayerTorch::load(
            &choice.game_dir,
            start_torch,
            player.rules.yaw,
            player.rules.pitch,
        );
        let level_sound = LevelSound::load_with_surfaces(
            &choice.game_dir,
            &choice.level,
            scene.material_library.clone(),
            grass.as_ref().map(LevelGrass::shared_surfaces),
            Some(player.eye()),
        );
        let particle_lib = particle_cache.get(&choice.game_dir);
        let mut particles = LevelParticles::default();
        particles.spawn_static_particles(&scene.static_particles);
        particles.warm_up(
            &choice.game_dir,
            particle_lib.as_deref(),
            &scene.static_particles,
            ctx,
        );
        let mut bullets = BulletsState::default();
        bullets.warm_up(&choice.game_dir, ctx);

        let _ = player.sync_camera(0.0, shell, ctx.window_size(), (0.0, 0.0), |_| None, ctx);
        if let Some(ref mut g) = grass {
            g.warm_up(shell, player.eye(), ctx);
        }

        log_info!(
            "Noolith: spawned {} ({} pieces in {} chunks, {} animated, {} physics props, {} lamps, {} colliders)",
            choice.level,
            raw_piece_count,
            piece_entities.len(),
            animated_instances.len(),
            scene.physic.len() + spawned_items.len(),
            lamp_entities.len(),
            scene.colliders.len()
        );

        Self {
            name: scene.name,
            cell_or_piece_count: raw_piece_count,
            texture_ids,
            template_meshes,
            mesh_ids,
            mesh_skins,
            mesh_bounds: scene.mesh_bounds,
            looks: scene.looks,
            material_slots,
            pieces: scene.pieces,
            piece_entities,
            lamp_entities,
            extra_entities: Vec::new(),
            lights: scene.lights,
            sun: scene.sun,
            min: scene.min,
            max: scene.max,
            player_start: scene.player_start,
            colliders: scene.colliders,
            material_library: scene.material_library,
            models: scene.models,
            animated: scene.animated,
            animated_instances,
            physic_models: scene.physic_models,
            physic: scene.physic,
            items: scene.items,
            spawned_items,
            physics,
            runtime_models: RuntimeModels::default(),
            player,
            torch,
            level_sound,
            level_items: LevelItems::default(),
            people: PeopleState::default(),
            bullets,
            anomalies: AnomaliesState::default(),
            particles,
            zones: scene.zones,
            static_particles: scene.static_particles,
            grass,
            hom,
            environment,
            overlay_label: format!(
                "{} / {} ({} pieces)",
                choice.game, choice.level, raw_piece_count
            ),
            spawned_settings: settings,
            last_cull_pose: None,
            lamp_fade_cache: lamps::LampFadeCache::default(),
            cull_render_ents: Vec::new(),
            cull_hom_pairs: Vec::new(),
        }
    }

    /// Links `level.spawn` items into `player_game.world()`, despawning any
    /// already taken in a loaded save.
    pub fn register_initial_items(&mut self, player_game: &PlayerGame, ctx: &mut EngineContext) {
        let initial = std::mem::take(&mut self.spawned_items);
        self.level_items.register_initial(
            player_game,
            initial,
            &self.physic_models,
            &self.items,
            &mut self.physics,
            ctx,
        );
    }

    /// Spawns a standalone static `.nmesh` model (`noolith.SpawnModel`) at `at`.
    pub fn spawn_static_model(
        &mut self,
        loaded: LoadedStaticModel,
        at: Transform,
        shell: &Shell,
        ctx: &mut EngineContext,
    ) {
        for problem in &loaded.problems {
            log_warn!("Noolith: {problem}");
        }
        let tex_ids: Vec<u32> = loaded
            .images
            .into_iter()
            .map(|t| {
                crate::textures::register_bindless_or_fallback(&mut ctx.assets, t, 990)
                    .unwrap_or(u32::MAX)
            })
            .collect();
        let m_ids: Vec<u32> = loaded
            .meshes
            .into_iter()
            .map(|m| ctx.assets.register_mesh(m))
            .collect();
        let ds = draw_settings(shell);
        let mat_slots: Vec<(u32, bool)> = loaded
            .looks
            .iter()
            .map(|l| {
                let dl = materials::build_material(l, &tex_ids, &ds);
                (ctx.assets.register_material(dl.material), dl.cast_shadows)
            })
            .collect();
        for (m_idx, l_idx) in loaded.parts {
            let Some(&mesh_id) = m_ids.get(m_idx) else {
                continue;
            };
            let Some(&(mat_slot, cast_shadows)) = mat_slots.get(l_idx) else {
                continue;
            };
            let ent = ctx.world.spawn();
            ctx.world.transforms.insert_tracked(ent, at, ctx.world.tick);
            ctx.world.renderables.insert_tracked(
                ent,
                Renderable {
                    meshlet_asset_id: mesh_id,
                    material_slot: mat_slot,
                    cast_shadows,
                    visible: true,
                    culled: false,
                },
                ctx.world.tick,
            );
            self.extra_entities.push(ent);
        }
    }

    /// Spawns a runtime skinned character (`noolith.SpawnCharacter`) at `at`.
    pub fn spawn_character(
        &mut self,
        game_dir: &Path,
        model_name: &str,
        motion: &str,
        at: Transform,
        shell: &Shell,
        ctx: &mut EngineContext,
    ) -> Result<String, String> {
        let rm = self
            .runtime_models
            .get(game_dir, model_name, "character", ctx)
            .ok_or_else(|| format!("could not load skinned model '{model_name}'"))?;
        let mut animator = Animator::new(rm.scene.skeleton.clone(), rm.scene.sets.clone());
        animator.play_or_idle(motion);
        let ds = draw_settings(shell);
        let mut inst = models::spawn_runtime(
            &rm,
            animator,
            Placing {
                place: at,
                shadows: true,
                hold_root: false,
                hidden: &[],
            },
            &ds,
            ctx,
        );
        inst.spawned_character = true;
        let key = rm.scene.key.clone();
        self.animated_instances.push(inst);
        Ok(key)
    }

    /// Plays `motion` on all characters placed via `--character` or
    /// `noolith.SpawnCharacter`, returning how many accepted the motion.
    pub fn play_motion_on_spawned(&mut self, motion: &str) -> usize {
        let mut count = 0usize;
        for inst in &mut self.animated_instances {
            if inst.spawned_character && inst.animator.play(motion) {
                count += 1;
            }
        }
        count
    }

    fn apply_changed_settings(&mut self, next: SpawnSettings, ctx: &mut EngineContext) {
        if next.draw != self.spawned_settings.draw {
            for (look, &slot) in self.looks.iter().zip(self.material_slots.iter()) {
                let dl = materials::build_material(look, &self.texture_ids, &next.draw);
                ctx.assets.update_material(slot, dl.material);
            }
            if let Some(ref mut g) = self.grass {
                g.rebuild_materials(&self.texture_ids, ctx);
            }
        }
        if next.props != self.spawned_settings.props {
            let tick = ctx.world.tick;
            for &(ent, is_prop) in &self.piece_entities {
                if is_prop && let Some(r) = ctx.world.renderables.get_mut_tracked(ent, tick) {
                    r.visible = next.props;
                }
            }
            for inst in &self.animated_instances {
                if inst.prop {
                    inst.set_visible(next.props, ctx);
                }
            }
            self.physics.set_props_visible(next.props, ctx);
        }
        if next.lamps != self.spawned_settings.lamps {
            for ent in self.lamp_entities.drain(..) {
                ctx.world.despawn(ent);
            }
            if let Some(lamp_settings) = next.lamps {
                self.lamp_entities = lamps::spawn_lamps(
                    &mut ctx.world,
                    &noolith_game::lamps::lamps(&self.lights, lamp_settings),
                );
            }
            self.lamp_fade_cache.invalidate();
        }
        self.spawned_settings = next;
    }

    /// Steps deterministic 60 Hz Jolt physics when `!paused`.
    pub fn step_fixed(
        &mut self,
        job_pool: &monorok::core::JobPool,
        fixed_dt: f32,
        elapsed_s: f64,
        paused: bool,
    ) {
        // Monorok's `RenderCullAndSortSystem` runs on every `fixed_update` tick and
        // overwrites `Renderable::culled` with `150 m` origin-centric culling, so force
        // `ActiveLevel::step` to restore camera-centric culling on this frame.
        self.last_cull_pose = None;
        if !paused {
            self.physics.step_fixed(job_pool, fixed_dt, elapsed_s);
        }
    }

    /// Per-frame level update: settings sync, weather/sun/fog, skeletal
    /// animation + deformable `BLAS` skinning, physics visual sync, lamp fading,
    /// async grass block streaming, and `level.hom` view occlusion.
    pub fn step(
        &mut self,
        dt: f32,
        paused: bool,
        shell: &Shell,
        viewport: (u32, u32),
        ctx: &mut EngineContext,
    ) {
        self.runtime_models.finish_reading(ctx);

        if !paused {
            let wanted = SpawnSettings::of(shell);
            if wanted != self.spawned_settings {
                self.apply_changed_settings(wanted, ctx);
            }
            for inst in &mut self.animated_instances {
                if self.spawned_settings.props || !inst.prop {
                    inst.step(dt, ctx);
                }
            }
            self.physics.sync_visuals(self.spawned_settings.props, ctx);
        }

        if let Some(ref mut env) = self.environment {
            env.step(dt, paused, shell, &mut ctx.environment);
            env.sync_sky_assets(&mut ctx.assets);
        } else {
            ctx.environment.sun_direction = self.sun;
            ctx.environment.sun_illuminance_lux = SUN_LUX;
            ctx.environment.wind_velocity = [0.40, -0.25];
            ctx.environment.volumetric_fog_density = 0.0;
            ctx.environment.fog_color = None;
            if shell.settings.get("noolith.FogScale") > 0.0 {
                ctx.environment.fog_start_m = 25.0;
                ctx.environment.fog_end_m = 320.0;
            } else {
                ctx.environment.fog_start_m = 0.0;
                ctx.environment.fog_end_m = 0.0;
            }
            environment::apply_post_settings(shell, &mut ctx.environment);
        }

        let eye = ctx.environment.camera_eye;
        lamps::fade_lamps_cached(&mut ctx.world, eye, &mut self.lamp_fade_cache);

        if let Some(ref mut grass) = self.grass {
            grass.step(dt, paused, shell, eye, &[], ctx);
        }

        let target = if (ctx.environment.camera_target - eye).length_sq() > 1e-6 {
            ctx.environment.camera_target
        } else {
            eye + Vec3::NEG_Z
        };
        let fwd = (target - eye).normalize_or_zero();
        let reuse_cull = self.last_cull_pose.is_some_and(|(p_eye, p_fwd, age)| {
            age < 2 && (eye - p_eye).length_sq() < 0.04 && fwd.dot(p_fwd) > 0.9994
        });
        if reuse_cull {
            if let Some((_, _, ref mut age)) = self.last_cull_pose {
                *age += 1;
            }
        } else {
            let aspect = (viewport.0.max(1) as f32) / (viewport.1.max(1) as f32);
            let fov_y_rad = ctx.environment.fov_y_degrees.to_radians().clamp(0.20, 2.60);
            let proj = Mat4::perspective_infinite_reverse_z_rh(fov_y_rad, aspect, 0.05);
            let view_proj = proj * Mat4::look_at_rh(eye, target, Vec3::Y);
            let hom_arg = self.hom.as_mut().map(|h| (h, &view_proj));
            update_camera_culling_scratch(
                &mut ctx.world,
                eye,
                hom_arg,
                &mut self.cull_render_ents,
                &mut self.cull_hom_pairs,
            );
            self.last_cull_pose = Some((eye, fwd, 0));
        }
    }

    /// Despawns all entities belonging to this level when returning to the menu
    /// or switching levels.
    pub fn despawn_all(mut self, sound_sys: &mut SoundSystem, ctx: &mut EngineContext) {
        ctx.assets.clear_sky_cubemaps();
        ctx.assets.clear_sky_clouds();
        ctx.assets.clear_compressed_textures();
        self.torch.despawn(ctx);
        self.anomalies.clear(sound_sys, ctx);
        self.particles.clear(ctx);
        self.bullets.clear(&mut self.physics, ctx);
        self.people.clear(&mut self.physics, ctx);
        self.level_items.clear();
        sound_sys.stop_all_loops(ctx);
        if let Some(mut grass) = self.grass.take() {
            grass.clear(ctx);
        }
        for inst in self.animated_instances {
            inst.despawn(ctx);
        }
        self.physics.despawn_all(ctx);
        self.runtime_models.clear();
        for (ent, _) in self.piece_entities {
            ctx.world.despawn(ent);
        }
        for ent in self.lamp_entities {
            ctx.world.despawn(ent);
        }
        for ent in self.extra_entities {
            ctx.world.despawn(ent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hom_occlusion_marks_occluded_renderables_culled_and_restores_them() {
        let mut world = World::new();
        let mut hom = LevelHom {
            triangles: vec![
                HomTriangle {
                    v: [[-6.0, -6.0, -5.0], [6.0, -6.0, -5.0], [6.0, 6.0, -5.0]],
                    two_sided: true,
                },
                HomTriangle {
                    v: [[-6.0, -6.0, -5.0], [6.0, 6.0, -5.0], [-6.0, 6.0, -5.0]],
                    two_sided: true,
                },
            ],
            rasterizer: HomRasterizer::default(),
        };

        let rear = world.spawn();
        world.renderables.insert(
            rear,
            Renderable {
                meshlet_asset_id: 0,
                material_slot: 0,
                cast_shadows: true,
                visible: true,
                culled: false,
            },
        );
        world.insert_custom(
            rear,
            transform_aabb(
                Vec3::splat(-0.5),
                Vec3::splat(0.5),
                Transform::from_xyz(0.0, 0.0, -12.0),
            ),
        );

        let front = world.spawn();
        world.renderables.insert(
            front,
            Renderable {
                meshlet_asset_id: 0,
                material_slot: 0,
                cast_shadows: true,
                visible: true,
                culled: false,
            },
        );
        world.insert_custom(
            front,
            transform_aabb(
                Vec3::splat(-0.5),
                Vec3::splat(0.5),
                Transform::from_xyz(0.0, 0.0, -2.5),
            ),
        );

        let proj =
            Mat4::perspective_infinite_reverse_z_rh(std::f32::consts::FRAC_PI_2, 16.0 / 9.0, 0.05);
        let vp_origin = proj * Mat4::look_at_rh(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y);
        update_hom_occlusion(&mut world, &mut hom, &vp_origin);

        assert!(world.renderables.get(rear).unwrap().culled);
        assert!(!world.renderables.get(front).unwrap().culled);

        // Moving the camera past the HOM wall restores the rear renderable.
        let vp_past = proj
            * Mat4::look_at_rh(
                Vec3::new(0.0, 0.0, -7.0),
                Vec3::new(0.0, 0.0, -8.0),
                Vec3::Y,
            );
        update_hom_occlusion(&mut world, &mut hom, &vp_past);
        assert!(!world.renderables.get(rear).unwrap().culled);
    }

    #[test]
    fn merge_static_pieces_combines_same_look_and_flips_mirrored_winding() {
        let tri = RuntimeMeshAsset {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[1.0, 0.0, 0.0]; 3],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            indices: vec![0, 1, 2],
            deformable: false,
        };
        let pieces = vec![
            Piece {
                mesh: 0,
                look: 2,
                transform: Transform::from_xyz(10.0, 0.0, -5.0),
                prop: false,
            },
            Piece {
                mesh: 0,
                look: 2,
                transform: Transform {
                    position: Vec3::new(12.0, 0.0, -5.0),
                    rotation: monorok::core::Quat::IDENTITY,
                    scale: Vec3::new(-1.0, 1.0, 1.0),
                },
                prop: false,
            },
        ];
        let bounds = vec![Some((Vec3::ZERO, Vec3::new(1.0, 1.0, 0.0)))];
        let chunks = merge_static_pieces(&pieces, &[tri], &bounds, &[]);
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].look, 2);
        assert!(!chunks[0].prop);
        assert_eq!(chunks[0].mesh.positions.len(), 6);
        // First triangle keeps [0, 1, 2]; mirrored second triangle flips to [3, 5, 4].
        assert_eq!(chunks[0].mesh.indices, vec![0, 1, 2, 3, 5, 4]);
        // Mirrored +X normal flips to -X.
        assert_eq!(chunks[0].mesh.normals[0], [1.0, 0.0, 0.0]);
        assert_eq!(chunks[0].mesh.normals[3], [-1.0, 0.0, 0.0]);
        assert_eq!(chunks[0].bounds.min, [10.0, 0.0, -5.0]);
        assert_eq!(chunks[0].bounds.max, [12.0, 1.0, -5.0]);
    }

    #[test]
    fn camera_culling_rescues_entities_far_from_origin_near_camera() {
        let mut world = World::new();
        let eye = Vec3::new(280.0, 14.0, -340.0);

        // First-person weapon >400m from (0,0,0), previously culled by origin check.
        let hands = world.spawn();
        world.transforms.insert(
            hands,
            Transform::from_position(eye + Vec3::new(0.0, -0.1, -0.3)),
        );
        world.renderables.insert(
            hands,
            Renderable {
                meshlet_asset_id: 0,
                material_slot: 0,
                cast_shadows: false,
                visible: true,
                culled: true,
            },
        );

        // Distant NPC 500m away from camera eye -> should be culled.
        let far_npc = world.spawn();
        world.transforms.insert(
            far_npc,
            Transform::from_position(eye + Vec3::new(500.0, 0.0, 0.0)),
        );
        world.renderables.insert(
            far_npc,
            Renderable {
                meshlet_asset_id: 0,
                material_slot: 0,
                cast_shadows: true,
                visible: true,
                culled: false,
            },
        );

        update_camera_culling(&mut world, eye, None);
        assert!(!world.renderables.get(hands).unwrap().culled);
        assert!(world.renderables.get(far_npc).unwrap().culled);
    }
}
