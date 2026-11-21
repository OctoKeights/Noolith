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

use bevy::light::NotShadowCaster;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use noolith_game::animation::{Animator, Key, Skeleton};

use crate::level::LevelPart;
use crate::materials::{Drawn, Raster};
use crate::scene::{ModelScene, PlacedModel};
use crate::{AppState, space};

/// An animated model: what it plays, its bones in the skeleton's order, and
/// where it stood when the root mover carrying it began.
#[derive(Component)]
pub struct AnimatedModel {
    pub animator: Animator,
    joints: Vec<Entity>,
    carried_from: Option<Transform>,
}

pub struct ModelsPlugin;

impl Plugin for ModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, animate.run_if(in_state(AppState::Playing)));
    }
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
    let model = commands
        .spawn((
            placed.transform,
            Visibility::default(),
            LevelPart,
            DespawnOnExit(AppState::Playing),
        ))
        .id();
    let pose = animator.pose();
    let joints: Vec<Entity> = pose
        .iter()
        .map(|key| commands.spawn((bone(key), Visibility::default())).id())
        .collect();
    for (index, &joint) in joints.iter().enumerate() {
        let parent = scene.skeleton.parents[index].map_or(model, |parent| joints[parent]);
        commands.entity(parent).add_child(joint);
    }
    for &(mesh, look) in &scene.parts {
        let drawn = &looks[look];
        let mut part = commands.spawn((
            Mesh3d(meshes[mesh].clone()),
            SkinnedMesh {
                inverse_bindposes: bindposes.clone(),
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
        if !drawn.casts_shadows {
            part.insert(NotShadowCaster);
        }
        let part = part.id();
        commands.entity(model).add_child(part);
    }
    commands.entity(model).insert(AnimatedModel {
        animator,
        joints,
        carried_from: None,
    });
    model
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
        for (key, &joint) in model.animator.pose().iter().zip(&model.joints) {
            if let Ok(mut transform) = bones.get_mut(joint) {
                let posed = bone(key);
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
