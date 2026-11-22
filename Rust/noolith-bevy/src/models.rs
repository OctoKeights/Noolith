//! Skinned models, animated: a stalker, a monster, an animated prop, playing
//! X-Ray's motions. The Unreal part of NoolithSkeletal.cpp, on the
//! `unreal-last` branch: `FNoolithSkeletalMeshBuilder` and
//! `ANoolithAnimatedModel`. The motions, their blending and the pose are the
//! core's (`noolith_game::animation`).
//!
//! Unreal built a skeletal mesh asset with its skeleton. In Bevy a model is
//! an entity where the object stands, with an entity for each bone below it
//! (each in its parent bone) and a mesh for each of the model's sections,
//! skinned to the bones. Every frame the core's pose is given to the bones,
//! and a root mover's motion to the model itself.
//!
//! Solari can't trace skinned meshes (its acceleration structures are of
//! meshes that keep their shape), so an animated model is drawn and lit but
//! casts no shadow under it; under Bevy's own lighting it does.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use bevy::ecs::system::SystemParam;
use bevy::light::NotShadowCaster;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on};
use noolith_game::animation::{Animator, Key, Skeleton};

use crate::level::LevelPart;
use crate::materials::{DrawSettings, Drawn, MaterialAssets, Raster};
use crate::scene::{self, Look, ModelScene, PlacedModel};
use crate::{AppState, space};

/// An animated model: what it plays, its bones in the skeleton's order, and
/// where it stood when the root mover carrying it began.
#[derive(Component)]
pub struct AnimatedModel {
    pub animator: Animator,
    joints: Vec<Entity>,
    carried_from: Option<Transform>,
    /// Its root bones stay where the model is, whatever its motions say.
    hold_root: bool,
    /// The bones that aren't shown, with what hangs on them.
    hidden: Vec<usize>,
}

impl AnimatedModel {
    /// Sets the bones that aren't shown, by their places in the skeleton
    /// (X-Ray's `LL_SetBoneVisible`: a hidden bone is shrunk to nothing, and
    /// what's skinned to it and to the bones below it with it).
    pub fn set_hidden(&mut self, bones: Vec<usize>) {
        self.hidden = bones;
    }
}

impl AnimatedModel {
    /// The entity of a bone, by its name in any case, if the model has one.
    pub fn joint(&self, name: &str) -> Option<Entity> {
        let name = name.to_lowercase();
        let names = &self.animator.skeleton().names;
        let index = names.iter().position(|bone| *bone == name)?;
        self.joints.get(index).copied()
    }

    /// Its bones' names (lower case) and entities.
    pub fn bones(&self) -> impl Iterator<Item = (&str, Entity)> {
        let names = &self.animator.skeleton().names;
        names
            .iter()
            .map(String::as_str)
            .zip(self.joints.iter().copied())
    }
}

/// Marks an animated model placed for inspection (`--character` or
/// `noolith.SpawnCharacter`), so `noolith.PlayMotion` animates it.
#[derive(Component)]
pub struct SpawnedCharacter;

/// The models' frame: what starts a motion comes before it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Animates;

pub struct ModelsPlugin;

impl Plugin for ModelsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RuntimeModels>()
            .add_systems(
                Update,
                (finish_reading.before(Animates), animate.in_set(Animates))
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(
                OnExit(AppState::Playing),
                |mut models: ResMut<RuntimeModels>| models.clear(),
            );
    }
}

/// A skinned model read while the level is played (the hands and what's in
/// them, the people and monsters coming online), given to Bevy.
pub struct RuntimeModel {
    pub scene: ModelScene,
    pub meshes: Vec<Handle<Mesh>>,
    pub images: Vec<Handle<Image>>,
    pub looks: Vec<Look>,
    pub bindposes: Handle<SkinnedMeshInverseBindposes>,
}

/// The models read while the level is played, by the name the game gives
/// them; `None` for one that couldn't be read. They go with the level.
#[derive(Resource, Default)]
pub struct RuntimeModels {
    known: HashMap<String, Option<Arc<RuntimeModel>>>,
    /// The ones being read on a worker thread, with what each is (for the
    /// log) and when it was asked for.
    reading: HashMap<String, Reading>,
}

/// A model being read on a worker thread.
struct Reading {
    what: String,
    task: Task<Result<scene::LoadedModel, String>>,
    asked: std::time::Instant,
}

/// The assets a model read while the level is played becomes.
#[derive(SystemParam)]
pub struct ModelAssets<'w> {
    pub meshes: ResMut<'w, Assets<Mesh>>,
    images: ResMut<'w, Assets<Image>>,
    bindposes: ResMut<'w, Assets<SkinnedMeshInverseBindposes>>,
    pub materials: MaterialAssets<'w>,
}

impl RuntimeModels {
    /// A converted game's model by the name the game gives it
    /// ("actors\\stalker_neutral\\stalker_neutral_1"), read the first time
    /// (`UNoolithSkeletalSubsystem::LoadSkeletalMesh` and `LoadAnimSets`). A
    /// model that can't be read is said once (as `what`).
    pub fn get(
        &mut self,
        game_dir: &Path,
        name: &str,
        what: &str,
        assets: &mut ModelAssets,
    ) -> Option<Arc<RuntimeModel>> {
        if let Some(known) = self.known.get(name) {
            return known.clone();
        }
        // Being read already: waited for.
        let started = std::time::Instant::now();
        let loaded = match self.reading.remove(name) {
            Some(reading) => block_on(reading.task),
            None => scene::load_model(game_dir, name),
        };
        let model = give(loaded, name, what, assets);
        debug!(
            "Noolith: {what} {name} read in {:.0} ms",
            started.elapsed().as_secs_f32() * 1000.0
        );
        self.known.insert(name.to_owned(), model.clone());
        model
    }

    /// Whether a model has been read (or found not to be there), for `get`
    /// to have it at once: if not, it is read on a worker thread, so that the
    /// frames go on meanwhile (the people coming online), and
    /// `finish_reading` gives it to Bevy once it is.
    pub fn ask(&mut self, game_dir: &Path, name: &str, what: &str) -> bool {
        if self.known.contains_key(name) {
            return true;
        }
        if !self.reading.contains_key(name) {
            let (game_dir, owned) = (game_dir.to_path_buf(), name.to_owned());
            let task = AsyncComputeTaskPool::get()
                .spawn(async move { scene::load_model(&game_dir, &owned) });
            self.reading.insert(
                name.to_owned(),
                Reading {
                    what: what.to_owned(),
                    task,
                    asked: std::time::Instant::now(),
                },
            );
        }
        false
    }

    /// Forgets the level's models, and what was being read for it.
    pub fn clear(&mut self) {
        self.known.clear();
        self.reading.clear();
    }
}

/// A model read, given to Bevy as its assets; its problems said.
fn give(
    loaded: Result<scene::LoadedModel, String>,
    name: &str,
    what: &str,
    assets: &mut ModelAssets,
) -> Option<Arc<RuntimeModel>> {
    let loaded = match loaded {
        Ok(loaded) => loaded,
        Err(problem) => {
            warn!("Noolith: {what} {name}: {problem}");
            return None;
        }
    };
    for problem in &loaded.problems {
        warn!("Noolith: {problem}");
    }
    let bindposes = inverse_bindposes(&loaded.model.skeleton);
    Some(Arc::new(RuntimeModel {
        meshes: loaded
            .meshes
            .into_iter()
            .map(|mesh| assets.meshes.add(mesh))
            .collect(),
        images: loaded
            .images
            .into_iter()
            .map(|image| assets.images.add(image))
            .collect(),
        looks: loaded.looks,
        bindposes: assets.bindposes.add(bindposes),
        scene: loaded.model,
    }))
}

/// The models read on worker threads that are there now, given to Bevy.
fn finish_reading(mut models: ResMut<RuntimeModels>, mut assets: ModelAssets) {
    let models = &mut *models;
    if models.reading.is_empty() {
        return;
    }
    let done: Vec<String> = models
        .reading
        .iter()
        .filter(|(_, reading)| reading.task.is_finished())
        .map(|(name, _)| name.clone())
        .collect();
    for name in done {
        let Some(reading) = models.reading.remove(&name) else {
            continue;
        };
        let model = give(block_on(reading.task), &name, &reading.what, &mut assets);
        debug!(
            "Noolith: {} {name} read in {:.0} ms, off the main thread",
            reading.what,
            reading.asked.elapsed().as_secs_f32() * 1000.0
        );
        models.known.insert(name, model);
    }
}

/// How a model read while the level is played is put on: where, whether it
/// casts shadows, whether its root bone is held there, and the bones of it
/// that aren't shown (see [`Drawing`]).
pub struct Placing<'a> {
    pub place: Transform,
    pub shadows: bool,
    pub hold_root: bool,
    pub hidden: &'a [usize],
}

/// Spawns a model read while the level is played, with its animator, its
/// looks drawn as the level's are now. Returns it and its bones.
pub fn spawn_runtime(
    commands: &mut Commands,
    model: &RuntimeModel,
    animator: Animator,
    placing: Placing,
    settings: &DrawSettings,
    materials: &mut MaterialAssets,
) -> (Entity, Vec<Entity>) {
    let looks: Vec<Drawn> = model
        .looks
        .iter()
        .map(|look| crate::materials::draw(look, &model.images, settings, materials))
        .collect();
    let entity = commands.spawn((placing.place, Visibility::default())).id();
    let drawing = Drawing {
        meshes: &model.meshes,
        looks: &looks,
        bindposes: &model.bindposes,
        shadows: placing.shadows,
        hold_root: placing.hold_root,
        hidden: placing.hidden,
    };
    let joints = build(commands, entity, &model.scene, animator, &drawing);
    (entity, joints)
}

/// A bone's transform in its parent, in Bevy's space.
fn bone(key: &Key) -> Transform {
    Transform {
        translation: space::position(key.translation),
        rotation: space::rotation(key.rotation),
        scale: Vec3::ONE,
    }
}

/// What takes a vertex of the bind pose into each bone's own space: the
/// inverse of the bone's place in the model when it stands in its bind pose.
pub fn inverse_bindposes(skeleton: &Skeleton) -> SkinnedMeshInverseBindposes {
    let mut placed: Vec<Mat4> = Vec::with_capacity(skeleton.len());
    for (index, rest) in skeleton.rest.iter().enumerate() {
        let local = bone(rest).to_matrix();
        placed.push(match skeleton.parents[index] {
            Some(parent) => placed[parent] * local,
            None => local,
        });
    }
    placed
        .iter()
        .map(Mat4::inverse)
        .collect::<Vec<Mat4>>()
        .into()
}

/// Spawns a model where it's placed, standing in its motion (or its idle):
/// its bones, and its sections skinned to them.
pub fn spawn(
    commands: &mut Commands,
    scene: &ModelScene,
    placed: &PlacedModel,
    meshes: &[Handle<Mesh>],
    looks: &[Drawn],
    bindposes: &Handle<SkinnedMeshInverseBindposes>,
) -> Entity {
    let mut animator = Animator::new(scene.skeleton.clone(), scene.sets.clone());
    if !animator.play_or_idle(&placed.motion) && !placed.motion.is_empty() {
        // X-Ray plays nothing then, and the games' own data asks for some.
        debug!("Noolith: {} has no motion {}", scene.key, placed.motion);
    }
    let mut spawned = commands.spawn((
        placed.transform,
        Visibility::default(),
        LevelPart,
        DespawnOnExit(AppState::Playing),
    ));
    if !placed.prop {
        spawned.insert(SpawnedCharacter);
    }
    let model = spawned.id();
    let drawing = Drawing {
        meshes,
        looks,
        bindposes,
        shadows: true,
        hold_root: false,
        hidden: &[],
    };
    build(commands, model, scene, animator, &drawing);
    model
}

/// What a model's sections are drawn with.
pub struct Drawing<'a> {
    pub meshes: &'a [Handle<Mesh>],
    pub looks: &'a [Drawn],
    pub bindposes: &'a Handle<SkinnedMeshInverseBindposes>,
    /// Whether it casts shadows, where its looks do.
    pub shadows: bool,
    /// Its root bones stay where the model is, whatever its motions say: an
    /// item in the hands is where the hand's anchor bone holds it
    /// (`attachable_hud_item::play_anim` overwrites its root bone).
    pub hold_root: bool,
    /// The bones that aren't shown (see [`AnimatedModel::set_hidden`]).
    pub hidden: &'a [usize],
}

/// Makes an entity an animated model: its bones below it, standing as the
/// animator has them, and its sections skinned to them. Returns the bones'
/// entities, in the skeleton's order.
pub fn build(
    commands: &mut Commands,
    model: Entity,
    scene: &ModelScene,
    animator: Animator,
    drawing: &Drawing,
) -> Vec<Entity> {
    let pose = animator.pose();
    let held = |index: usize| drawing.hold_root && scene.skeleton.parents[index].is_none();
    let joints: Vec<Entity> = pose
        .iter()
        .enumerate()
        .map(|(index, key)| {
            let mut place = if held(index) {
                Transform::IDENTITY
            } else {
                bone(key)
            };
            if drawing.hidden.contains(&index) {
                place.scale = Vec3::ZERO;
            }
            commands.spawn((place, Visibility::default())).id()
        })
        .collect();
    for (index, &joint) in joints.iter().enumerate() {
        let parent = scene.skeleton.parents[index].map_or(model, |parent| joints[parent]);
        commands.entity(parent).add_child(joint);
    }
    for &(mesh, look) in &scene.parts {
        let drawn = &drawing.looks[look];
        let mut part = commands.spawn((
            Mesh3d(drawing.meshes[mesh].clone()),
            SkinnedMesh {
                inverse_bindposes: drawing.bindposes.clone(),
                joints: joints.clone(),
            },
            Transform::IDENTITY,
        ));
        match &drawn.raster {
            Raster::Standard(material) => part.insert(MeshMaterial3d(material.clone())),
            Raster::Surface(material) => part.insert(MeshMaterial3d(material.clone())),
            Raster::Terrain(material) => part.insert(MeshMaterial3d(material.clone())),
            Raster::Water(material) => part.insert(MeshMaterial3d(material.clone())),
        };
        if !(drawing.shadows && drawn.casts_shadows) {
            part.insert(NotShadowCaster);
        }
        let part = part.id();
        commands.entity(model).add_child(part);
    }
    commands.entity(model).insert(AnimatedModel {
        animator,
        joints: joints.clone(),
        carried_from: None,
        hold_root: drawing.hold_root,
        hidden: drawing.hidden.to_vec(),
    });
    joints
}

/// A frame of every model's motions: the blends move on, the bones take the
/// pose, and a root mover carries the model from where it stood
/// (`animation_movement_controller::OnFrame`: the object is where it
/// started, moved as the root bone is).
fn animate(
    time: Res<Time>,
    mut models: Query<(&mut AnimatedModel, &mut Transform)>,
    mut bones: Query<&mut Transform, Without<AnimatedModel>>,
) {
    let dt = time.delta_secs();
    for (mut model, mut place) in &mut models {
        let model = &mut *model;
        model.animator.update(dt);
        if model.animator.take_root_started() {
            model.carried_from = Some(*place);
        }
        match (model.animator.root_key(), model.carried_from) {
            (Some(root), Some(from)) => *place = from * bone(&root),
            (None, _) => model.carried_from = None,
            _ => {}
        }
        let pose = model.animator.pose();
        let parents = &model.animator.skeleton().parents;
        for (index, (key, &joint)) in pose.iter().zip(&model.joints).enumerate() {
            let held = model.hold_root && parents[index].is_none();
            if let Ok(mut transform) = bones.get_mut(joint) {
                let mut posed = if held { Transform::IDENTITY } else { bone(key) };
                if model.hidden.contains(&index) {
                    posed.scale = Vec3::ZERO;
                }
                if *transform != posed {
                    *transform = posed;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::mesh::MeshBone;

    /// A root 1 m up, turned a quarter about the converter's up, and a bone
    /// 50 cm along its forward (x).
    fn skeleton() -> Skeleton {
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
        let skeleton = skeleton();
        let inverse = inverse_bindposes(&skeleton);
        assert_eq!(inverse.len(), 2);
        // The root's own place is its origin.
        let root_at = space::position([0.0, 0.0, 100.0]);
        assert!(inverse[0].transform_point3(root_at).length() < 1e-5);
        // The arm is 50 cm along the root's forward, which the quarter turn
        // (x to y, in the converter's space) points along its y.
        let arm_at = space::position([0.0, 50.0, 100.0]);
        assert!(inverse[1].transform_point3(arm_at).length() < 1e-4);
        // A vertex 10 cm along the arm's own forward is that in its space.
        let vertex = space::position([0.0, 60.0, 100.0]);
        let local = inverse[1].transform_point3(vertex);
        assert!((local - space::position([10.0, 0.0, 0.0])).length() < 1e-4);
    }
}
