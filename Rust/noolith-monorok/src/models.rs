//! Skinned animated models on Monorok: stalkers, monsters, animated props, and
//! first-person hands/weapons playing X-Ray's `.omf`/`.skls` motions. Port of
//! `NoolithSkeletal.cpp` (on `unreal-last`) and `models.rs` (on `bevy-last`),
//! with motion blending and root motion in `noolith_game::animation`.
//!
//! Each spawned section of an animated model owns a deformable
//! [`RuntimeMeshAsset`] in [`EngineAssetStore`]. At spawn time [`SkinnedPart`]
//! registers bind-pose vertices and joint weights with
//! [`EngineAssetStore::register_gpu_skin_stream`]; each frame [`AnimatedInstance`]
//! evaluates `Animator` bone poses and streams compact `4x4` bone palettes via
//! [`EngineAssetStore::update_gpu_skin_bones`], driving zero-readback GPU
//! compute skinning (`csSkinVerticesBatch`) and inline `BLAS` refits!

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use monorok::core::{Mat4, Vec3};
use monorok::ecs::{Entity, Renderable, Transform};
use monorok::{EngineAssetStore, EngineContext, RuntimeMeshAsset};
use noolith_game::animation::{Animator, Key, Skeleton};

use crate::materials::{self, DrawSettings};
use crate::scene::{self, Look, ModelScene, PlacedModel, Skin};
use crate::{log_debug, log_warn, space};

/// Converts a bone [`Key`] (in Unreal/converter space) into a Monorok local
/// [`Transform`].
#[must_use]
pub fn bone_transform(key: &Key) -> Transform {
    Transform {
        position: space::position(key.translation),
        rotation: space::rotation(key.rotation),
        scale: Vec3::ONE,
    }
}

/// Computes each bone's inverse bind-pose matrix (taking a model-space vertex
/// in the bind pose into that bone's local space).
#[must_use]
pub fn inverse_bindposes(skeleton: &Skeleton) -> Vec<Mat4> {
    let mut placed: Vec<Transform> = Vec::with_capacity(skeleton.len());
    for (index, rest) in skeleton.rest.iter().enumerate() {
        let local = bone_transform(rest);
        let model_tf = match skeleton.parents[index] {
            Some(parent) => placed[parent].mul_transform(&local),
            None => local,
        };
        placed.push(model_tf);
    }
    placed
        .iter()
        .map(|tf| space::invert_transform(tf).to_matrix())
        .collect()
}

/// Evaluates model-space bone transforms for `pose` along `skeleton.parents`,
/// holding root bones at identity when `hold_root` is set and zero-scaling any
/// bone in `hidden` (propagating zero scale to its descendants).
#[must_use]
pub fn evaluate_model_bones(
    skeleton: &Skeleton,
    pose: &[Key],
    hold_root: bool,
    hidden: &[usize],
) -> Vec<Transform> {
    let mut out: Vec<Transform> = Vec::with_capacity(skeleton.len());
    for (index, key) in pose.iter().enumerate() {
        let held = hold_root && skeleton.parents[index].is_none();
        let mut local = if held {
            Transform::IDENTITY
        } else {
            bone_transform(key)
        };
        if hidden.contains(&index) {
            local.scale = Vec3::ZERO;
        }
        let model_tf = match skeleton.parents[index] {
            Some(parent) => out[parent].mul_transform(&local),
            None => local,
        };
        out.push(model_tf);
    }
    out
}

/// Builds the skinning matrix palette `bone_in_model[i] * inverse_bindpose[i]`.
#[must_use]
pub fn build_skinning_palette(model_bones: &[Transform], inv_bindposes: &[Mat4]) -> Vec<Mat4> {
    model_bones
        .iter()
        .zip(inv_bindposes.iter())
        .map(|(bone_tf, inv_bp)| bone_tf.to_matrix() * *inv_bp)
        .collect()
}

/// Skins bind-pose `positions` and `normals` by up to 4 bone weights per
/// vertex using `palette`.
#[must_use]
pub fn skin_mesh_section(
    bind_positions: &[[f32; 3]],
    bind_normals: &[[f32; 3]],
    skin: &Skin,
    palette: &[Mat4],
) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let (bone_indices, bone_weights) = skin;
    let v_count = bind_positions.len();
    let mut out_pos = Vec::with_capacity(v_count);
    let mut out_nrm = Vec::with_capacity(v_count);

    for vi in 0..v_count {
        let bp = Vec3::new(
            bind_positions[vi][0],
            bind_positions[vi][1],
            bind_positions[vi][2],
        );
        let bn = Vec3::new(
            bind_normals[vi][0],
            bind_normals[vi][1],
            bind_normals[vi][2],
        );
        let joints = bone_indices.get(vi).copied().unwrap_or([0; 4]);
        let weights = bone_weights
            .get(vi)
            .copied()
            .unwrap_or([1.0, 0.0, 0.0, 0.0]);

        let mut p_acc = Vec3::ZERO;
        let mut n_acc = Vec3::ZERO;
        let mut total_w = 0.0f32;

        for lane in 0..4 {
            let w = weights[lane];
            if w <= 0.0 {
                continue;
            }
            total_w += w;
            let mat = palette
                .get(joints[lane] as usize)
                .copied()
                .unwrap_or(Mat4::IDENTITY);
            p_acc += mat.transform_point3(bp) * w;
            let c0 = Vec3::new(mat.cols[0][0], mat.cols[0][1], mat.cols[0][2]);
            let c1 = Vec3::new(mat.cols[1][0], mat.cols[1][1], mat.cols[1][2]);
            let c2 = Vec3::new(mat.cols[2][0], mat.cols[2][1], mat.cols[2][2]);
            n_acc += (c0 * bn.x + c1 * bn.y + c2 * bn.z) * w;
        }

        if total_w <= 1e-6 {
            out_pos.push([bp.x, bp.y, bp.z]);
            out_nrm.push([bn.x, bn.y, bn.z]);
        } else {
            let n = n_acc.normalize_or_zero();
            let resolved_n = if n == Vec3::ZERO {
                [0.0, 1.0, 0.0]
            } else {
                [n.x, n.y, n.z]
            };
            out_pos.push([p_acc.x, p_acc.y, p_acc.z]);
            out_nrm.push(resolved_n);
        }
    }

    (out_pos, out_nrm)
}

/// One deformable mesh section belonging to a spawned animated or ragdoll
/// instance.
#[derive(Clone, Debug)]
pub struct SkinnedPart {
    pub render_entity: Entity,
    pub instance_mesh_id: u32,
    pub template_index: usize,
    pub valid_mesh: bool,
    pub gpu_skinned: bool,
    pub bind_positions: Arc<Vec<[f32; 3]>>,
    pub bind_normals: Arc<Vec<[f32; 3]>>,
    pub skin: Option<Arc<Skin>>,
    pub prev_cols: Vec<[[f32; 4]; 4]>,
    pub curr_cols: Vec<[[f32; 4]; 4]>,
}

/// Hard ceiling on `EngineAssetStore` meshes leaving generous headroom above
/// static world chunks + placed physics props for HUD weapons and online NPCs.
pub const MAX_STORE_MESHES: usize = 4_096;

/// Mesh slots reserved at the top of [`MAX_STORE_MESHES`] exclusively for the
/// player's first-person `[actor_hud]` hands, active weapon, and detector.
pub const RESERVED_HUD_MESHES: usize = 64;

/// Global per-frame ceiling on inline GPU skeletal skinning + deformable `BLAS`
/// refits across NPCs, idle hands, particles, and physics shells.
const MAX_BLAS_REFITS_PER_FRAME: usize = 96;
static FRAME_SKIN_PARTS_USED: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Resets the per-frame deformable `BLAS` refit budget across all subsystems.
pub fn reset_frame_skin_budget() {
    FRAME_SKIN_PARTS_USED.store(0, std::sync::atomic::Ordering::Relaxed);
}

/// Claims `parts` deformable `BLAS` refit slots for the current frame if the
/// global per-frame budget has not yet been exhausted.
pub fn try_take_blas_refit_budget(parts: usize) -> bool {
    let cost = parts.max(1);
    let prev = FRAME_SKIN_PARTS_USED.load(std::sync::atomic::Ordering::Relaxed);
    if prev >= MAX_BLAS_REFITS_PER_FRAME {
        return false;
    }
    FRAME_SKIN_PARTS_USED.fetch_add(cost, std::sync::atomic::Ordering::Relaxed);
    true
}

fn poses_nearly_equal(a: &[Key], b: &[Key]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b.iter()).all(|(ka, kb)| {
            let dx = ka.translation[0] - kb.translation[0];
            let dy = ka.translation[1] - kb.translation[1];
            let dz = ka.translation[2] - kb.translation[2];
            let pos_same = dx * dx + dy * dy + dz * dz < 0.08 * 0.08;
            let dot = ka.rotation[0] * kb.rotation[0]
                + ka.rotation[1] * kb.rotation[1]
                + ka.rotation[2] * kb.rotation[2]
                + ka.rotation[3] * kb.rotation[3];
            pos_same && dot.abs() > 0.999_96
        })
}

impl SkinnedPart {
    /// Allocates an independent deformable [`RuntimeMeshAsset`] for one spawned
    /// section and creates its [`Renderable`] entity in `ctx.world`.
    pub fn spawn(
        template: &RuntimeMeshAsset,
        skin: Option<Arc<Skin>>,
        material_slot: u32,
        cast_shadows: bool,
        visible: bool,
        place: Transform,
        ctx: &mut EngineContext,
    ) -> Self {
        Self::spawn_pooled(
            template,
            0,
            None,
            skin,
            material_slot,
            cast_shadows,
            visible,
            place,
            ctx,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_pooled(
        template: &RuntimeMeshAsset,
        template_index: usize,
        recycled: Option<(u32, bool)>,
        skin: Option<Arc<Skin>>,
        material_slot: u32,
        cast_shadows: bool,
        visible: bool,
        place: Transform,
        ctx: &mut EngineContext,
    ) -> Self {
        let bind_positions = Arc::new(template.positions.clone());
        let bind_normals = Arc::new(template.normals.clone());
        let valid_geom = template.positions.len() >= 3
            && template.indices.len() >= 3
            && template.indices.len().is_multiple_of(3);
        let (instance_mesh_id, gpu_skinned, valid_mesh, kept_skin, kept_vis) =
            if let Some((recycled_id, recycled_gpu)) = recycled.filter(|_| valid_geom) {
                (recycled_id, recycled_gpu, true, skin, visible)
            } else if valid_geom && ctx.assets.mesh_count() < MAX_STORE_MESHES {
                let mut mesh_copy = template.clone();
                mesh_copy.deformable = skin.is_some();
                let id = ctx.assets.register_mesh(mesh_copy);
                let stream_ok = if let Some(ref skin_arc) = skin {
                    let v_len = template.positions.len();
                    let uvs = if template.uvs.len() == v_len {
                        template.uvs.clone()
                    } else {
                        vec![[0.0, 0.0]; v_len]
                    };
                    let joints_u32: Vec<[u32; 4]> =
                        skin_arc.0.iter().map(|j| j.map(u32::from)).collect();
                    ctx.assets.register_gpu_skin_stream(
                        id,
                        template.positions.clone(),
                        template.normals.clone(),
                        uvs,
                        joints_u32,
                        skin_arc.1.clone(),
                    )
                } else {
                    false
                };
                (id, stream_ok, true, skin, visible)
            } else {
                (0, false, false, None, false)
            };
        let render_entity = ctx.world.spawn();
        ctx.world
            .transforms
            .insert_tracked(render_entity, place, ctx.world.tick);
        ctx.world.renderables.insert_tracked(
            render_entity,
            Renderable {
                meshlet_asset_id: instance_mesh_id,
                material_slot,
                cast_shadows,
                visible: kept_vis,
                culled: false,
            },
            ctx.world.tick,
        );
        Self {
            render_entity,
            instance_mesh_id,
            template_index,
            valid_mesh,
            gpu_skinned,
            bind_positions,
            bind_normals,
            skin: kept_skin,
            prev_cols: Vec::new(),
            curr_cols: Vec::new(),
        }
    }

    /// Returns `true` when every weighted influence of this section belongs to
    /// `hidden` bones (e.g. an unequipped weapon scope, silencer, or launcher),
    /// allowing the section to be hidden via `Renderable.visible = false` with
    /// zero GPU `BLAS` refit cost.
    #[must_use]
    pub fn is_exclusively_hidden(&self, hidden: &[usize]) -> bool {
        if hidden.is_empty() {
            return false;
        }
        let Some((joints, weights)) = self.skin.as_deref() else {
            return false;
        };
        if joints.is_empty() {
            return false;
        }
        joints
            .iter()
            .zip(weights.iter())
            .all(|(j, w)| (0..4).all(|k| w[k] <= 1e-5 || hidden.contains(&usize::from(j[k]))))
    }

    /// Streams `palette` to GPU compute skinning (`csSkinVerticesBatch`) when
    /// available, falling back to CPU `skin_mesh_section` otherwise.
    pub fn apply_palette(&mut self, palette: &[Mat4], assets: &mut EngineAssetStore) {
        let Some(ref skin) = self.skin else {
            return;
        };
        if self.gpu_skinned && !palette.is_empty() {
            self.curr_cols.clear();
            self.curr_cols.extend(palette.iter().map(|m| m.cols));
            if self.prev_cols.len() != self.curr_cols.len() {
                self.prev_cols.clone_from(&self.curr_cols);
            }
            if assets.update_gpu_skin_bones(self.instance_mesh_id, &self.curr_cols, &self.prev_cols)
            {
                self.prev_cols.clone_from(&self.curr_cols);
                return;
            }
        }
        let (pos, nrm) = skin_mesh_section(&self.bind_positions, &self.bind_normals, skin, palette);
        assets.update_deformable_mesh(self.instance_mesh_id, pos, nrm);
    }
}

type RecycledMeshBuckets = Arc<Mutex<Vec<Vec<(u32, bool)>>>>;

/// Live animated skeletal instance (`ANoolithAnimatedModel`).
pub struct AnimatedInstance {
    pub root_entity: Entity,
    pub animator: Animator,
    pub inverse_bindposes: Arc<Vec<Mat4>>,
    pub model_bones: Vec<Transform>,
    pub parts: Vec<SkinnedPart>,
    pub carried_from: Option<Transform>,
    pub hold_root: bool,
    pub hidden: Vec<usize>,
    pub prop: bool,
    pub spawned_character: bool,
    pub skinned_once: bool,
    pub skin_accum_s: f32,
    pose_buf: Vec<Key>,
    palette_buf: Vec<Mat4>,
    last_skinned_pose: Vec<Key>,
    last_skinned_prefix: Mat4,
    last_skinned_hidden: Vec<usize>,
    recycle_pool: Option<RecycledMeshBuckets>,
}

impl AnimatedInstance {
    pub fn set_hidden(&mut self, bones: Vec<usize>) {
        self.hidden = bones;
    }

    pub fn set_visible(&self, visible: bool, ctx: &mut EngineContext) {
        let tick = ctx.world.tick;
        for part in &self.parts {
            if let Some(r) = ctx
                .world
                .renderables
                .get_mut_tracked(part.render_entity, tick)
            {
                r.visible = visible && part.valid_mesh;
            }
        }
    }

    /// Returns the current model-space [`Transform`] of `bone_name`
    /// (case-insensitive), if present.
    #[must_use]
    pub fn bone_model_transform(&self, bone_name: &str) -> Option<Transform> {
        let lower = bone_name.to_ascii_lowercase();
        let idx = self
            .animator
            .skeleton()
            .names
            .iter()
            .position(|n| *n == lower)?;
        self.model_bones.get(idx).copied()
    }

    /// Returns the world-space [`Transform`] of `bone_name` given `root_tf`.
    #[must_use]
    pub fn bone_world_transform(&self, root_tf: &Transform, bone_name: &str) -> Option<Transform> {
        let local = self.bone_model_transform(bone_name)?;
        Some(root_tf.mul_transform(&local))
    }

    /// Advances motion blending by `dt`, applies root-mover motion to
    /// `root_entity`, updates all section transforms, and skins deformable
    /// meshes for `BLAS` refitting.
    pub fn step(&mut self, dt: f32, ctx: &mut EngineContext) {
        let mut root_tf = ctx
            .world
            .transforms
            .get(self.root_entity)
            .copied()
            .unwrap_or(Transform::IDENTITY);

        let eye = ctx.environment.camera_eye;
        let cam_fwd = (ctx.environment.camera_target - eye).normalize_or_zero();
        let to_ent = root_tf.position - eye;
        let dist_sq = to_ent.length_sq();
        let in_front = dist_sq <= 64.0 || cam_fwd == Vec3::ZERO || to_ent.dot(cam_fwd) > -2.0;

        // Throttle spline keyframe decompression on off-screen / > 55 m skeletons to 8 Hz
        // once initially skinned so dozens of distant stalkers don't burn main-thread CPU.
        if self.skinned_once && self.carried_from.is_none() && (!in_front || dist_sq > 55.0 * 55.0)
        {
            self.skin_accum_s += dt;
            if self.skin_accum_s >= 0.125 {
                self.animator.update(self.skin_accum_s);
                self.skin_accum_s = 0.0;
            }
            self.sync_transforms_only(&root_tf, ctx);
            return;
        }

        self.animator.update(dt);
        if self.animator.take_root_started() {
            self.carried_from = Some(root_tf);
        }
        match (self.animator.root_key(), self.carried_from) {
            (Some(rk), Some(from)) => {
                root_tf = from.mul_transform(&bone_transform(&rk));
                ctx.world
                    .transforms
                    .insert_tracked(self.root_entity, root_tf, ctx.world.tick);
            }
            (None, _) => self.carried_from = None,
            _ => {}
        }

        // Keep entity transforms exact every frame, while throttling synchronous
        // GPU `refit_deformable_blas` submissions by camera distance & view cone.
        self.skin_accum_s += dt;
        let interval = if !in_front || dist_sq > 55.0 * 55.0 {
            f32::INFINITY
        } else if dist_sq > 20.0 * 20.0 {
            0.030
        } else {
            0.0
        };
        if !self.skinned_once
            || (self.skin_accum_s >= interval && try_take_blas_refit_budget(self.parts.len()))
        {
            self.skin_accum_s = 0.0;
            self.refresh_pose_at(&root_tf, ctx);
        } else {
            self.sync_transforms_only(&root_tf, ctx);
        }
    }

    /// Updates `Transform` on all rendered sections without re-running CPU
    /// skinning or GPU `refit_deformable_blas`.
    pub fn sync_transforms_only(&self, entity_tf: &Transform, ctx: &mut EngineContext) {
        let tick = ctx.world.tick;
        for part in &self.parts {
            ctx.world
                .transforms
                .insert_tracked(part.render_entity, *entity_tf, tick);
        }
    }

    /// Locks first-person `[actor_hud]` section transforms to `entity_tf` on BOTH
    /// `transforms` and `previous_transforms` (with `culled = false`) so sub-tick
    /// `alpha` interpolation never lags the weapon behind `camera_eye` or flickers!
    pub fn lock_hud_transforms(&self, entity_tf: &Transform, ctx: &mut EngineContext) {
        let tick = ctx.world.tick;
        for part in &self.parts {
            ctx.world
                .transforms
                .insert_tracked(part.render_entity, *entity_tf, tick);
            ctx.world.previous_transforms.insert(
                part.render_entity,
                monorok::ecs::PreviousTransform(*entity_tf),
            );
            if let Some(r) = ctx
                .world
                .renderables
                .get_mut_tracked(part.render_entity, tick)
            {
                r.culled = false;
            }
        }
    }

    /// Evaluates the current `animator.pose()` without advancing time and
    /// syncs section transforms + deformable vertices to `root_tf`.
    pub fn refresh_pose_at(&mut self, root_tf: &Transform, ctx: &mut EngineContext) {
        self.refresh_pose_with_prefix(root_tf, &Mat4::IDENTITY, ctx);
    }

    /// Evaluates the current `animator.pose()`, pre-multiplies `local_prefix`
    /// (such as camera-space HUD FOV projection) into the skinning palette, and
    /// syncs section transforms to `entity_tf`.
    pub fn refresh_pose_with_prefix(
        &mut self,
        entity_tf: &Transform,
        local_prefix: &Mat4,
        ctx: &mut EngineContext,
    ) {
        self.animator.pose_into(&mut self.pose_buf);
        if self.skinned_once
            && self.last_skinned_prefix == *local_prefix
            && self.last_skinned_hidden == self.hidden
            && poses_nearly_equal(&self.last_skinned_pose, &self.pose_buf)
        {
            if *local_prefix != Mat4::IDENTITY {
                self.lock_hud_transforms(entity_tf, ctx);
            } else {
                self.sync_transforms_only(entity_tf, ctx);
            }
            return;
        }
        self.model_bones.clear();
        for (index, key) in self.pose_buf.iter().enumerate() {
            let held = self.hold_root && self.animator.skeleton().parents[index].is_none();
            let mut local = if held {
                Transform::IDENTITY
            } else {
                bone_transform(key)
            };
            if self.hidden.contains(&index) {
                local.scale = Vec3::ZERO;
            }
            let model_tf = match self.animator.skeleton().parents[index] {
                Some(parent) => self.model_bones[parent].mul_transform(&local),
                None => local,
            };
            self.model_bones.push(model_tf);
        }
        let is_hud_prefixed = *local_prefix != Mat4::IDENTITY;
        self.palette_buf.clear();
        for (bone_tf, inv_bp) in self.model_bones.iter().zip(self.inverse_bindposes.iter()) {
            let m = bone_tf.to_matrix() * *inv_bp;
            self.palette_buf.push(if is_hud_prefixed {
                *local_prefix * m
            } else {
                m
            });
        }
        let tick = ctx.world.tick;
        for part in &mut self.parts {
            if !part.valid_mesh {
                continue;
            }
            ctx.world
                .transforms
                .insert_tracked(part.render_entity, *entity_tf, tick);
            if is_hud_prefixed {
                ctx.world.previous_transforms.insert(
                    part.render_entity,
                    monorok::ecs::PreviousTransform(*entity_tf),
                );
                if let Some(r) = ctx
                    .world
                    .renderables
                    .get_mut_tracked(part.render_entity, tick)
                {
                    r.culled = false;
                }
            }
            if part.is_exclusively_hidden(&self.hidden) {
                if let Some(r) = ctx
                    .world
                    .renderables
                    .get_mut_tracked(part.render_entity, tick)
                {
                    r.visible = false;
                }
                continue;
            }
            if !self.hidden.is_empty()
                && let Some(r) = ctx
                    .world
                    .renderables
                    .get_mut_tracked(part.render_entity, tick)
            {
                r.visible = true;
            }
            part.apply_palette(&self.palette_buf, &mut ctx.assets);
        }
        self.last_skinned_pose.clone_from(&self.pose_buf);
        self.last_skinned_prefix = *local_prefix;
        self.last_skinned_hidden.clone_from(&self.hidden);
        self.skinned_once = true;
    }

    pub fn despawn(self, ctx: &mut EngineContext) {
        let mut pool_guard = self.recycle_pool.as_ref().and_then(|p| p.lock().ok());
        for part in self.parts {
            if part.valid_mesh
                && let Some(ref mut buckets) = pool_guard
                && let Some(bucket) = buckets.get_mut(part.template_index)
            {
                bucket.push((part.instance_mesh_id, part.gpu_skinned));
            }
            ctx.world.despawn(part.render_entity);
        }
        drop(pool_guard);
        ctx.world.despawn(self.root_entity);
    }
}

/// Spawns a placed level animated prop or `--character` model.
#[allow(clippy::too_many_arguments)]
pub fn spawn_scene_animated(
    model_scene: &ModelScene,
    placed: &PlacedModel,
    template_meshes: &[RuntimeMeshAsset],
    mesh_skins: &[Option<Arc<Skin>>],
    material_slots: &[u32],
    looks: &[Look],
    visible: bool,
    ctx: &mut EngineContext,
) -> AnimatedInstance {
    let mut animator = Animator::new(model_scene.skeleton.clone(), model_scene.sets.clone());
    if !animator.play_or_idle(&placed.motion) && !placed.motion.is_empty() {
        log_debug!(
            "Noolith: {} has no motion {}",
            model_scene.key,
            placed.motion
        );
    }
    let inv_bp = Arc::new(inverse_bindposes(&model_scene.skeleton));
    let root_entity = ctx.world.spawn();
    ctx.world
        .transforms
        .insert_tracked(root_entity, placed.transform, ctx.world.tick);

    let mut parts = Vec::with_capacity(model_scene.parts.len());
    for &(mesh_idx, look_idx) in &model_scene.parts {
        let Some(template) = template_meshes.get(mesh_idx) else {
            continue;
        };
        let Some(&mat_slot) = material_slots.get(look_idx) else {
            continue;
        };
        let cast_shadows = looks.get(look_idx).is_none_or(Look::traced);
        let skin = mesh_skins.get(mesh_idx).cloned().flatten();
        parts.push(SkinnedPart::spawn(
            template,
            skin,
            mat_slot,
            cast_shadows,
            visible,
            placed.transform,
            ctx,
        ));
    }

    let mut inst = AnimatedInstance {
        root_entity,
        animator,
        inverse_bindposes: inv_bp,
        model_bones: Vec::new(),
        parts,
        carried_from: None,
        hold_root: false,
        hidden: Vec::new(),
        prop: placed.prop,
        spawned_character: !placed.prop,
        skinned_once: false,
        skin_accum_s: (root_entity.index % 7) as f32 * 0.014,
        pose_buf: Vec::new(),
        palette_buf: Vec::new(),
        last_skinned_pose: Vec::new(),
        last_skinned_prefix: Mat4::IDENTITY,
        last_skinned_hidden: Vec::new(),
        recycle_pool: None,
    };
    inst.refresh_pose_at(&placed.transform, ctx);
    inst
}

/// Placement options when spawning a [`RuntimeModel`] at runtime (hands,
/// weapons, stalkers, monsters).
#[derive(Clone, Debug)]
pub struct Placing<'a> {
    pub place: Transform,
    pub shadows: bool,
    pub hold_root: bool,
    pub hidden: &'a [usize],
}

type CachedModelMaterials = Option<(DrawSettings, Vec<(u32, bool)>)>;

/// Cached runtime skinned model template uploaded once per game/level.
pub struct RuntimeModel {
    pub scene: ModelScene,
    pub template_meshes: Vec<RuntimeMeshAsset>,
    pub mesh_skins: Vec<Option<Arc<Skin>>>,
    pub texture_ids: Vec<u32>,
    pub looks: Vec<Look>,
    pub inverse_bindposes: Arc<Vec<Mat4>>,
    cached_materials: Mutex<CachedModelMaterials>,
    cached_static_meshes: Mutex<Option<Vec<u32>>>,
    recycled_meshes: RecycledMeshBuckets,
}

impl RuntimeModel {
    /// Returns `(material_slot, cast_shadows)` for each [`Look`], registering
    /// them in `ctx.assets` only once per unique `(RuntimeModel, DrawSettings)`.
    pub fn materials_for(
        &self,
        settings: &DrawSettings,
        ctx: &mut EngineContext,
    ) -> Vec<(u32, bool)> {
        if let Ok(guard) = self.cached_materials.lock()
            && let Some((ref prev_settings, ref slots)) = *guard
            && prev_settings == settings
        {
            return slots.clone();
        }
        let slots: Vec<(u32, bool)> = self
            .looks
            .iter()
            .map(|look| {
                let dl = materials::build_material(look, &self.texture_ids, settings);
                (ctx.assets.register_material(dl.material), dl.cast_shadows)
            })
            .collect();
        if let Ok(mut guard) = self.cached_materials.lock() {
            *guard = Some((*settings, slots.clone()));
        }
        slots
    }

    /// Returns shared non-deformable `mesh_id`s for rigid single-body instances
    /// (`items.rs`, `physics.rs`), registering them once per unique [`RuntimeModel`].
    pub fn static_meshes_for(&self, ctx: &mut EngineContext) -> Vec<u32> {
        if let Ok(guard) = self.cached_static_meshes.lock()
            && let Some(ref ids) = *guard
        {
            return ids.clone();
        }
        let ids: Vec<u32> = self
            .template_meshes
            .iter()
            .map(|m| {
                if ctx.assets.mesh_count() < MAX_STORE_MESHES
                    && m.positions.len() >= 3
                    && m.indices.len() >= 3
                    && m.indices.len().is_multiple_of(3)
                {
                    let mut rigid = m.clone();
                    rigid.deformable = false;
                    ctx.assets.register_mesh(rigid)
                } else {
                    u32::MAX
                }
            })
            .collect();
        if let Ok(mut guard) = self.cached_static_meshes.lock() {
            *guard = Some(ids.clone());
        }
        ids
    }
}

type PendingModelSlot = Arc<Mutex<Option<Result<scene::LoadedModel, String>>>>;

struct Reading {
    what: String,
    slot: PendingModelSlot,
    asked: Instant,
}

/// Async & on-demand cache of skinned models read while playing (`hands.rs`,
/// `people.rs`, `physics.rs`, `noolith.SpawnCharacter`).
#[derive(Default)]
pub struct RuntimeModels {
    known: HashMap<String, Option<Arc<RuntimeModel>>>,
    reading: HashMap<String, Reading>,
    uploaded_textures: HashMap<String, u32>,
    shared_indices: Option<(std::path::PathBuf, Arc<scene::SharedModelIndices>)>,
}

impl RuntimeModels {
    pub fn clear(&mut self) {
        self.known.clear();
        self.reading.clear();
        self.uploaded_textures.clear();
        self.shared_indices = None;
    }

    #[must_use]
    pub fn has_pending_reads(&self) -> bool {
        !self.reading.is_empty()
    }

    fn indices_for(&mut self, game_dir: &Path) -> Arc<scene::SharedModelIndices> {
        if let Some((ref dir, ref arc)) = self.shared_indices
            && dir == game_dir
        {
            return Arc::clone(arc);
        }
        let built = Arc::new(scene::SharedModelIndices::read(game_dir));
        self.shared_indices = Some((game_dir.to_path_buf(), Arc::clone(&built)));
        built
    }

    /// Starts reading `name` on a worker thread if not yet cached; returns
    /// `true` once `get` can return immediately without blocking.
    pub fn ask(&mut self, game_dir: &Path, name: &str, what: &str) -> bool {
        if self.known.contains_key(name) {
            return true;
        }
        if !self.reading.contains_key(name) {
            let dir = game_dir.to_path_buf();
            let owned = name.to_owned();
            let indices = self.indices_for(game_dir);
            let slot: PendingModelSlot = Arc::new(Mutex::new(None));
            let out = Arc::clone(&slot);
            std::thread::spawn(move || {
                let res = scene::load_model_with_indices(&dir, &owned, &indices);
                if let Ok(mut g) = out.lock() {
                    *g = Some(res);
                }
            });
            self.reading.insert(
                name.to_owned(),
                Reading {
                    what: what.to_owned(),
                    slot,
                    asked: Instant::now(),
                },
            );
        }
        false
    }

    /// Uploads any finished worker-thread model loads into `ctx.assets` without
    /// head-of-line blocking behind slower reads still in flight.
    pub fn finish_reading(&mut self, ctx: &mut EngineContext) {
        if self.reading.is_empty() {
            return;
        }
        let mut ready_keys: Vec<String> = self
            .reading
            .iter()
            .filter(|(_, r)| r.slot.lock().ok().is_some_and(|g| g.is_some()))
            .map(|(k, _)| k.clone())
            .collect();
        if ready_keys.is_empty() {
            return;
        }
        ready_keys.sort();
        for key in ready_keys {
            let Some(reading) = self.reading.remove(&key) else {
                continue;
            };
            let Some(loaded) = reading.slot.lock().ok().and_then(|mut g| g.take()) else {
                continue;
            };
            let model = upload_loaded_model(
                loaded,
                &key,
                &reading.what,
                &mut self.uploaded_textures,
                ctx,
            );
            log_debug!(
                "Noolith: {} {key} read in {:.0} ms, off the main thread",
                reading.what,
                reading.asked.elapsed().as_secs_f32() * 1000.0
            );
            self.known.insert(key, model);
        }
    }

    /// Retrieves `name` from the cache or loads it synchronously if needed.
    pub fn get(
        &mut self,
        game_dir: &Path,
        name: &str,
        what: &str,
        ctx: &mut EngineContext,
    ) -> Option<Arc<RuntimeModel>> {
        if let Some(known) = self.known.get(name) {
            return known.clone();
        }
        let started = Instant::now();
        let loaded = if let Some(reading) = self.reading.remove(name) {
            loop {
                if let Some(res) = reading.slot.lock().ok().and_then(|mut g| g.take()) {
                    break res;
                }
                std::thread::yield_now();
            }
        } else {
            let indices = self.indices_for(game_dir);
            scene::load_model_with_indices(game_dir, name, &indices)
        };
        let model = upload_loaded_model(loaded, name, what, &mut self.uploaded_textures, ctx);
        log_debug!(
            "Noolith: {what} {name} read in {:.0} ms",
            started.elapsed().as_secs_f32() * 1000.0
        );
        self.known.insert(name.to_owned(), model.clone());
        model
    }
}

fn upload_loaded_model(
    loaded: Result<scene::LoadedModel, String>,
    name: &str,
    what: &str,
    uploaded_textures: &mut HashMap<String, u32>,
    ctx: &mut EngineContext,
) -> Option<Arc<RuntimeModel>> {
    let loaded = match loaded {
        Ok(l) => l,
        Err(problem) => {
            log_warn!("Noolith: {what} {name}: {problem}");
            return None;
        }
    };
    for problem in &loaded.problems {
        log_warn!("Noolith: {problem}");
    }
    let img_count = loaded.images.len();
    let mut is_needed = vec![false; img_count];
    for look in &loaded.looks {
        if let Some(b) = look.base
            && let Some(slot) = is_needed.get_mut(b)
        {
            *slot = true;
        }
        if let scene::LookKind::Surface {
            bump_normal: Some(bn),
            ..
        } = look.kind
            && let Some(slot) = is_needed.get_mut(bn)
        {
            *slot = true;
        }
    }
    let texture_ids: Vec<u32> = loaded
        .images
        .into_iter()
        .zip(loaded.image_keys)
        .enumerate()
        .map(|(idx, (t, tex_key))| {
            if !is_needed[idx] {
                return u32::MAX;
            }
            if let Some(&existing) = uploaded_textures.get(&tex_key) {
                existing
            } else {
                let maybe_id =
                    crate::textures::register_bindless_or_fallback(&mut ctx.assets, t, 996);
                if let Some(id) = maybe_id {
                    uploaded_textures.insert(tex_key, id);
                    id
                } else {
                    u32::MAX
                }
            }
        })
        .collect();
    let mesh_skins: Vec<Option<Arc<Skin>>> = loaded
        .mesh_skins
        .into_iter()
        .map(|s| s.map(Arc::new))
        .collect();
    let inv_bp = Arc::new(inverse_bindposes(&loaded.model.skeleton));
    let mesh_len = loaded.meshes.len();
    Some(Arc::new(RuntimeModel {
        scene: loaded.model,
        template_meshes: loaded.meshes,
        mesh_skins,
        texture_ids,
        looks: loaded.looks,
        inverse_bindposes: inv_bp,
        cached_materials: Mutex::new(None),
        cached_static_meshes: Mutex::new(None),
        recycled_meshes: Arc::new(Mutex::new(vec![Vec::new(); mesh_len])),
    }))
}

/// Spawns an [`AnimatedInstance`] from a cached [`RuntimeModel`].
pub fn spawn_runtime(
    model: &RuntimeModel,
    animator: Animator,
    placing: Placing<'_>,
    settings: &DrawSettings,
    ctx: &mut EngineContext,
) -> AnimatedInstance {
    let mat_slots = model.materials_for(settings, ctx);

    let root_entity = ctx.world.spawn();
    ctx.world
        .transforms
        .insert_tracked(root_entity, placing.place, ctx.world.tick);

    let mut parts = Vec::with_capacity(model.scene.parts.len());
    for &(m_idx, l_idx) in &model.scene.parts {
        let Some(template) = model.template_meshes.get(m_idx) else {
            continue;
        };
        let Some(&(mat_slot, look_shadows)) = mat_slots.get(l_idx) else {
            continue;
        };
        let recycled = model
            .recycled_meshes
            .lock()
            .ok()
            .and_then(|mut buckets| buckets.get_mut(m_idx)?.pop());
        let skin = model.mesh_skins.get(m_idx).cloned().flatten();
        parts.push(SkinnedPart::spawn_pooled(
            template,
            m_idx,
            recycled,
            skin,
            mat_slot,
            placing.shadows && look_shadows,
            true,
            placing.place,
            ctx,
        ));
    }

    let mut inst = AnimatedInstance {
        root_entity,
        animator,
        inverse_bindposes: Arc::clone(&model.inverse_bindposes),
        model_bones: Vec::new(),
        parts,
        carried_from: None,
        hold_root: placing.hold_root,
        hidden: placing.hidden.to_vec(),
        prop: false,
        spawned_character: false,
        skinned_once: false,
        skin_accum_s: (root_entity.index % 7) as f32 * 0.014,
        pose_buf: Vec::new(),
        palette_buf: Vec::new(),
        last_skinned_pose: Vec::new(),
        last_skinned_prefix: Mat4::IDENTITY,
        last_skinned_hidden: Vec::new(),
        recycle_pool: Some(Arc::clone(&model.recycled_meshes)),
    };
    inst.refresh_pose_at(&placing.place, ctx);
    inst
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::mesh::MeshBone;

    fn test_skeleton() -> Skeleton {
        let quarter = std::f32::consts::FRAC_PI_4;
        Skeleton::of(&[
            MeshBone {
                name: "root".into(),
                parent: -1,
                position: [0.0, 0.0, 100.0],
                rotation: [0.0, 0.0, quarter.sin(), quarter.cos()],
            },
            MeshBone {
                name: "arm".into(),
                parent: 0,
                position: [50.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
            },
        ])
    }

    #[test]
    fn bind_poses_take_vertices_into_their_bones() {
        let skeleton = test_skeleton();
        let inverse = inverse_bindposes(&skeleton);
        assert_eq!(inverse.len(), 2);

        let root_at = space::position([0.0, 0.0, 100.0]);
        assert!(inverse[0].transform_point3(root_at).length() < 1e-5);

        let arm_at = space::position([0.0, 50.0, 100.0]);
        assert!(inverse[1].transform_point3(arm_at).length() < 1e-4);

        let vertex = space::position([0.0, 60.0, 100.0]);
        let local = inverse[1].transform_point3(vertex);
        assert!((local - space::position([10.0, 0.0, 0.0])).length() < 1e-4);
    }

    #[test]
    fn skin_mesh_section_deforms_vertices_and_normals_with_bone_rotation() {
        let rot_y_90 = Transform::default()
            .with_rotation_y(std::f32::consts::FRAC_PI_2)
            .to_matrix();
        let skin: Skin = (vec![[0, 0, 0, 0]], vec![[1.0, 0.0, 0.0, 0.0]]);
        let (pos, nrm) =
            skin_mesh_section(&[[1.0, 0.0, 0.0]], &[[1.0, 0.0, 0.0]], &skin, &[rot_y_90]);
        // +X rotated +90 deg around +Y in right-handed space becomes -Z ([0, 0, -1]).
        assert!((pos[0][0]).abs() < 1e-5);
        assert!((pos[0][2] + 1.0).abs() < 1e-5);
        assert!((nrm[0][2] + 1.0).abs() < 1e-5);
    }

    #[test]
    fn skinned_part_streams_gpu_bone_palettes_without_cpu_vertex_upload() {
        let mut ctx = EngineContext::default();
        let template = RuntimeMeshAsset {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            indices: vec![0, 1, 2],
            deformable: true,
        };
        let skin: Skin = (vec![[0, 0, 0, 0]; 3], vec![[1.0, 0.0, 0.0, 0.0]; 3]);
        let mut part = SkinnedPart::spawn(
            &template,
            Some(Arc::new(skin)),
            0,
            true,
            true,
            Transform::IDENTITY,
            &mut ctx,
        );
        assert!(part.gpu_skinned);
        let _ = ctx.assets.take_dirty_deformable_meshes();

        let rot = Transform::default().with_rotation_y(0.5).to_matrix();
        part.apply_palette(&[rot], &mut ctx.assets);
        assert_eq!(
            ctx.assets.take_dirty_deformable_meshes(),
            vec![part.instance_mesh_id]
        );
    }
}
