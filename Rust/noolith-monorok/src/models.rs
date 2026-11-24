//! Skinned animated models on Monorok: stalkers, monsters, animated props, and
//! first-person hands/weapons playing X-Ray's `.omf`/`.skls` motions. Port of
//! `NoolithSkeletal.cpp` (on `unreal-last`) and `models.rs` (on `bevy-last`),
//! with motion blending and root motion in `noolith_game::animation`.
//!
//! Each spawned section of an animated model owns a deformable
//! [`RuntimeMeshAsset`] in [`EngineAssetStore`]. Every frame [`AnimatedInstance`]
//! evaluates `Animator` bone poses, multiplies by [`inverse_bindposes`], skins
//! bind-pose positions and normals on the CPU, and calls
//! [`EngineAssetStore::update_deformable_mesh`], triggering fast GPU
//! `VK_BUILD_ACCELERATION_STRUCTURE_MODE_UPDATE_KHR` `BLAS` refits so animated
//! characters and props cast live ray-traced shadows!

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
    pub bind_positions: Arc<Vec<[f32; 3]>>,
    pub bind_normals: Arc<Vec<[f32; 3]>>,
    pub skin: Option<Arc<Skin>>,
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
        let bind_positions = Arc::new(template.positions.clone());
        let bind_normals = Arc::new(template.normals.clone());
        let mut mesh_copy = template.clone();
        mesh_copy.deformable = skin.is_some();
        let instance_mesh_id = ctx.assets.register_mesh(mesh_copy);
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
                visible,
                culled: false,
            },
            ctx.world.tick,
        );
        Self {
            render_entity,
            instance_mesh_id,
            bind_positions,
            bind_normals,
            skin,
        }
    }

    /// Evaluates CPU skinning for `palette` and updates this section's
    /// deformable GPU `BLAS` in `assets`.
    pub fn apply_palette(&self, palette: &[Mat4], assets: &mut EngineAssetStore) {
        let Some(ref skin) = self.skin else {
            return;
        };
        let (pos, nrm) = skin_mesh_section(&self.bind_positions, &self.bind_normals, skin, palette);
        assets.update_deformable_mesh(self.instance_mesh_id, pos, nrm);
    }
}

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
                r.visible = visible;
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
        self.animator.update(dt);
        let mut root_tf = ctx
            .world
            .transforms
            .get(self.root_entity)
            .copied()
            .unwrap_or(Transform::IDENTITY);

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

        self.refresh_pose_at(&root_tf, ctx);
    }

    /// Evaluates the current `animator.pose()` without advancing time and
    /// syncs section transforms + deformable vertices to `root_tf`.
    pub fn refresh_pose_at(&mut self, root_tf: &Transform, ctx: &mut EngineContext) {
        let pose = self.animator.pose();
        self.model_bones = evaluate_model_bones(
            self.animator.skeleton(),
            &pose,
            self.hold_root,
            &self.hidden,
        );
        let palette = build_skinning_palette(&self.model_bones, &self.inverse_bindposes);
        let tick = ctx.world.tick;
        for part in &self.parts {
            ctx.world
                .transforms
                .insert_tracked(part.render_entity, *root_tf, tick);
            part.apply_palette(&palette, &mut ctx.assets);
        }
    }

    pub fn despawn(self, ctx: &mut EngineContext) {
        for part in self.parts {
            ctx.world.despawn(part.render_entity);
        }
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

/// Cached runtime skinned model template uploaded once per game/level.
pub struct RuntimeModel {
    pub scene: ModelScene,
    pub template_meshes: Vec<RuntimeMeshAsset>,
    pub mesh_skins: Vec<Option<Arc<Skin>>>,
    pub texture_ids: Vec<u32>,
    pub looks: Vec<Look>,
    pub inverse_bindposes: Arc<Vec<Mat4>>,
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
}

impl RuntimeModels {
    pub fn clear(&mut self) {
        self.known.clear();
        self.reading.clear();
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
            let slot: PendingModelSlot = Arc::new(Mutex::new(None));
            let out = Arc::clone(&slot);
            std::thread::spawn(move || {
                let res = scene::load_model(&dir, &owned);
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

    /// Uploads any finished worker-thread model loads into `ctx.assets`.
    pub fn finish_reading(&mut self, ctx: &mut EngineContext) {
        if self.reading.is_empty() {
            return;
        }
        let ready_keys: Vec<String> = self
            .reading
            .iter()
            .filter_map(|(k, r)| {
                let done = r.slot.lock().ok().is_some_and(|g| g.is_some());
                done.then(|| k.clone())
            })
            .collect();
        for key in ready_keys {
            let Some(reading) = self.reading.remove(&key) else {
                continue;
            };
            let Some(loaded) = reading.slot.lock().ok().and_then(|mut g| g.take()) else {
                continue;
            };
            let model = upload_loaded_model(loaded, &key, &reading.what, ctx);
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
            scene::load_model(game_dir, name)
        };
        let model = upload_loaded_model(loaded, name, what, ctx);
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
    let texture_ids: Vec<u32> = loaded
        .images
        .into_iter()
        .map(|t| {
            ctx.assets
                .register_rgba8_texture(t.width, t.height, t.rgba8)
        })
        .collect();
    let mesh_skins: Vec<Option<Arc<Skin>>> = loaded
        .mesh_skins
        .into_iter()
        .map(|s| s.map(Arc::new))
        .collect();
    let inv_bp = Arc::new(inverse_bindposes(&loaded.model.skeleton));
    Some(Arc::new(RuntimeModel {
        scene: loaded.model,
        template_meshes: loaded.meshes,
        mesh_skins,
        texture_ids,
        looks: loaded.looks,
        inverse_bindposes: inv_bp,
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
    let mat_slots: Vec<(u32, bool)> = model
        .looks
        .iter()
        .map(|look| {
            let dl = materials::build_material(look, &model.texture_ids, settings);
            (ctx.assets.register_material(dl.material), dl.cast_shadows)
        })
        .collect();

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
        let skin = model.mesh_skins.get(m_idx).cloned().flatten();
        parts.push(SkinnedPart::spawn(
            template,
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
}
