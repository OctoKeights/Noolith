//! The level's loose objects, moved by the physics: a box, a barrel, a door
//! on its hinges, a lamp swinging on its chain (X-Ray's `CPhysicObject` and
//! `CHangingLamp`). The Unreal part of NoolithPhysics.cpp, on the
//! `unreal-last` branch: `ANoolithPhysicObject`, and what Unreal's physics
//! asset was. X-Ray's shell (which bones are bodies, their shapes, joints and
//! limits) is the core's (`noolith_game::physics`).
//!
//! A skeleton model with a shell gets a rigid body for each of the shell's
//! bodies, with its shapes as one collider, and Avian's joints between them:
//! a hinge where the joint turns about one axis, a ball where it turns about
//! more, a slider, or a fixed joint. The model's bones are entities under
//! the bodies they move with, and its sections are skinned to them
//! (`models.rs` does the same under an animated model's bones). Other models,
//! and a skeleton without a shell, get X-Ray's box round the model.
//!
//! A hanging lamp's lights are on its light bones, so they swing with it: a
//! point or spot light under Bevy's own lighting, a glowing ball under Solari
//! (as the level's lamps, `lamps.rs`).
//!
//! Not yet: joints that break, the game materials' friction and bounce, and
//! a spot lamp's cone under Solari.

use std::collections::HashMap;
use std::sync::Arc;

use avian3d::prelude::{
    AngularVelocity, Collider, FixedJoint, JointCollisionDisabled, JointDamping, LinearVelocity,
    Mass, PrismaticJoint, RevoluteJoint, RigidBody, SleepBody, SphericalJoint,
};
use bevy::light::NotShadowCaster;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use bevy::solari::prelude::RaytracingMesh3d;
use noolith_data::level::LevelLight;
use noolith_game::animation::{AnimSet, Animator, Key, Skeleton};
use noolith_game::lamps::{Lamp, LampSettings};
use noolith_game::physics::{
    AxisMotion, BodyShape, HangingLampState, Shell, ShellJoint, bind_pose, lamp, posed, relative,
};

use crate::lamps;
use crate::level::{self, LevelPart, Rendering};
use crate::loading::LevelChoice;
use crate::materials::{DrawSettings, Drawn, Raster};
use crate::models::{self, ModelAssets, Placing, RuntimeModel, RuntimeModels};
use crate::scripts::{Scripts, ScriptsFrame};
use crate::sound::PlaySound;
use crate::{AppState, space};

/// An object that sleeps until it's touched (X-Ray's physic objects that
/// aren't spawned active). Avian can only put a body to sleep once it has been
/// through a step of the physics, so it is marked, and put to sleep after its
/// first.
#[derive(Component)]
struct StartsAsleep;

/// A loose object of a skeleton's bodies, on its first: what the anomalies
/// feel, push and lift (X-Ray's zones feel the physics shells with bones,
/// `CCustomZone::feel_touch_contact`).
#[derive(Component, Clone, Debug)]
pub struct Loose {
    pub bodies: Vec<Entity>,
}

/// Where a shell's first body is in its object, as it was made: what the object's
/// place is worked back from once the body has moved.
#[derive(Component, Clone, Copy, Debug)]
pub struct ShellOrigin(pub Transform);

pub struct PhysicObjectsPlugin;

impl Plugin for PhysicObjectsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveHelicopters>()
            .add_systems(FixedLast, put_to_sleep)
            .add_systems(
                Update,
                (sync_scripted_physics, sync_helicopters)
                    .after(ScriptsFrame)
                    .run_if(|s: Option<Res<State<AppState>>>| {
                        s.is_some_and(|state| *state.get() == AppState::Playing)
                    }),
            );
    }
}

/// Hinged or sliding leaf body of a scripted door (`ph_door`).
#[derive(Clone, Debug)]
struct DoorLeaf {
    body: Entity,
    joint: ShellJoint,
    parent_bind: Key,
    child_bind: Key,
}

/// Animated skeleton + colliders of a scripted physics prop (`bind_door_labx8`,
/// `ph_button`).
struct AnimatedPhysic {
    skeleton: Arc<Skeleton>,
    sets: Vec<Arc<AnimSet>>,
    animator: Animator,
    bodies: Vec<(usize, Entity)>,
    child_bones: Vec<(usize, usize, Entity)>,
    stay_bones: Vec<(usize, Entity)>,
    last_cycle: String,
}

/// Links a spawned `PlacedPhysic` entity to its online `WorldObjectState` in
/// `noolith-script`.
#[derive(Component)]
struct ScriptedPhysic {
    xray_pos: [f32; 3],
    root_transform: Transform,
    matched_id: Option<u16>,
    door_leaf: Option<DoorLeaf>,
    animated: Option<AnimatedPhysic>,
    lamp_lights: Vec<Entity>,
    lamp_on: bool,
}

struct SpawnedHelicopter {
    root: Entity,
    rotor_bones: Vec<(Entity, Transform, Vec3)>,
    searchlight: Option<Entity>,
    sound_started: bool,
}

#[derive(Resource, Default)]
struct ActiveHelicopters {
    online: HashMap<u16, SpawnedHelicopter>,
}

/// Puts the objects that start asleep to sleep, after their first step.
fn put_to_sleep(mut commands: Commands, asleep: Query<Entity, With<StartsAsleep>>) {
    for body in &asleep {
        // (A body Avian won't put to sleep just stays awake.)
        commands.queue_silenced(SleepBody(body));
        commands.entity(body).remove::<StartsAsleep>();
    }
}

/// A model the physics moves: a mesh and look for each section, and its
/// skeleton if its sections are skinned.
pub struct PhysicModel {
    pub parts: Vec<(usize, usize)>,
    pub skeleton: Option<Arc<Skeleton>>,
    pub sets: Vec<Arc<AnimSet>>,
    /// Its bounds in its own space (cm), for X-Ray's box.
    pub bounds: ([f32; 3], [f32; 3]),
}

/// One object the physics moves, where it starts.
#[derive(Clone)]
pub struct PlacedPhysic {
    pub model: usize,
    pub transform: Transform,
    /// X-Ray's shell of the model's skeleton; without one, a box round it.
    pub shell: Option<Arc<Shell>>,
    /// The box's mass (kg).
    pub mass: f32,
    /// It starts moving at once (else it sleeps until touched).
    pub awake: bool,
    /// The physics moves it (else it only stands in the way).
    pub simulate: bool,
    pub lamp: Option<Box<HangingLampState>>,
    /// Where its bones are in the model to start with (a dead one's pose as
    /// it fell); else the bind pose.
    pub pose: Option<Vec<Key>>,
    /// How fast it starts off (m/s): an artefact thrown out of an anomaly.
    pub velocity: Vec3,
}

/// What a model is drawn with here.
pub struct Drawing<'a> {
    pub meshes: &'a [Handle<Mesh>],
    pub looks: &'a [Drawn],
    pub bindposes: Option<&'a Handle<SkinnedMeshInverseBindposes>>,
    /// Bevy's own lighting, not Solari's.
    pub raster: bool,
    /// The player's settings for the lamps (`None` when Level lamps is off).
    pub lamps: Option<LampSettings>,
}

/// A transform of the converter's space in Bevy's.
fn placed(key: &Key) -> Transform {
    Transform {
        translation: space::position(key.translation),
        rotation: space::rotation(key.rotation),
        scale: Vec3::ONE,
    }
}

/// A box's half sizes along the converter's axes, along Bevy's (m).
fn half_extents(half: [f32; 3]) -> Vec3 {
    space::position(half).abs()
}

/// A body's shapes as one collider, in the body's frame.
fn collider(shapes: &[BodyShape]) -> Collider {
    let parts: Vec<(Vec3, Quat, Collider)> = shapes
        .iter()
        .map(|shape| match *shape {
            BodyShape::Box { at, half } => {
                let size = half_extents(half) * 2.0;
                let at = placed(&at);
                (
                    at.translation,
                    at.rotation,
                    Collider::cuboid(size.x, size.y, size.z),
                )
            }
            BodyShape::Sphere { centre, radius } => (
                space::position(centre),
                Quat::IDENTITY,
                Collider::sphere(radius / 100.0),
            ),
            BodyShape::Cylinder {
                centre,
                direction,
                half_height,
                radius,
            } => (
                space::position(centre),
                // Avian's cylinder stands along y.
                Quat::from_rotation_arc(Vec3::Y, space::direction(direction).normalize()),
                Collider::cylinder(radius / 100.0, half_height / 50.0),
            ),
        })
        .collect();
    Collider::compound(parts)
}

/// The joint's frames' twist axis, in Bevy's space: the converter's x.
fn twist_axis() -> Vec3 {
    space::direction([1.0, 0.0, 0.0])
}

/// Spawns Avian's joint for one of the shell's, between its two bodies.
fn spawn_joint(commands: &mut Commands, joint: &ShellJoint, parent: Entity, child: Entity) {
    let anchor = space::position(joint.parent_frame.translation);
    let (basis1, basis2) = (
        space::rotation(joint.parent_frame.rotation),
        space::rotation(joint.frame),
    );
    let turning = joint
        .angular
        .iter()
        .filter(|motion| **motion != AxisMotion::Locked)
        .count();
    let limit = |motion: AxisMotion| match motion {
        AxisMotion::Locked => Some(0.01),
        AxisMotion::Limited(half) => Some(half),
        AxisMotion::Free => None,
    };
    let part = (
        JointCollisionDisabled,
        // X-Ray's joint friction holds the joint still with a torque; here
        // it damps the joint's turning.
        JointDamping {
            linear: 0.0,
            angular: joint.friction,
        },
        LevelPart,
        DespawnOnExit(AppState::Playing),
    );
    if let Some(half) = joint.slide {
        let slider = PrismaticJoint::new(parent, child)
            .with_slider_axis(twist_axis())
            .with_local_anchor1(anchor)
            .with_local_basis1(basis1)
            .with_local_basis2(basis2)
            .with_limits(-half / 100.0, half / 100.0);
        commands.spawn((slider, part));
    } else if turning == 0 {
        let fixed = FixedJoint::new(parent, child)
            .with_local_anchor1(anchor)
            .with_local_basis1(basis1)
            .with_local_basis2(basis2);
        commands.spawn((fixed, part));
    } else if turning == 1 && joint.angular[0] != AxisMotion::Locked {
        // A hinge about the frames' x.
        let mut hinge = RevoluteJoint::new(parent, child)
            .with_hinge_axis(twist_axis())
            .with_local_anchor1(anchor)
            .with_local_basis1(basis1)
            .with_local_basis2(basis2);
        if let Some(half) = limit(joint.angular[0]) {
            hinge = hinge.with_angle_limits(-half, half);
        }
        commands.spawn((hinge, part));
    } else {
        // A ball: the twist by its own limit, the two swings by the wider of
        // theirs (Avian's swing limit is a cone).
        let mut ball = SphericalJoint::new(parent, child)
            .with_twist_axis(twist_axis())
            .with_local_anchor1(anchor)
            .with_local_basis1(basis1)
            .with_local_basis2(basis2);
        if let Some(half) = limit(joint.angular[0]) {
            ball = ball.with_twist_limits(-half, half);
        }
        let swing = [limit(joint.angular[1]), limit(joint.angular[2])];
        if let [Some(a), Some(b)] = swing {
            ball = ball.with_swing_limits(-a.max(b), a.max(b));
        }
        commands.spawn((ball, part));
    }
}

/// A piece of a model, drawn with its look.
fn spawn_part<'a>(
    commands: &'a mut Commands,
    drawing: &Drawing,
    mesh: usize,
    look: usize,
) -> EntityCommands<'a> {
    let drawn = &drawing.looks[look];
    let mut part = commands.spawn((Mesh3d(drawing.meshes[mesh].clone()), Transform::IDENTITY));
    match &drawn.raster {
        Raster::Standard(material) => part.insert(MeshMaterial3d(material.clone())),
        Raster::Surface(material) => part.insert(MeshMaterial3d(material.clone())),
        Raster::Terrain(material) => part.insert(MeshMaterial3d(material.clone())),
        Raster::Water(material) => part.insert(MeshMaterial3d(material.clone())),
    };
    if !drawn.casts_shadows {
        part.insert(NotShadowCaster);
    }
    part
}

/// The kind of body an object's part is.
fn body_kind(object: &PlacedPhysic, fixed: bool) -> RigidBody {
    if fixed || !object.simulate {
        RigidBody::Static
    } else {
        RigidBody::Dynamic
    }
}

/// What a model read while the level is played is drawn with, as a loose
/// object.
pub struct RuntimeDrawing<'a, 'w> {
    pub settings: &'a DrawSettings,
    pub shell: &'a crate::shell::Shell,
    pub assets: &'a mut ModelAssets<'w>,
}

/// A model read while the level is played (`models::RuntimeModels`) as a
/// loose object, awake: on its bones' physics by X-Ray's `shell`, else in its
/// box of `mass` (kg). Its bones start in `pose` (each in the model), else in
/// the bind pose, and it starts off at `velocity`. Returns its entities,
/// its first body first.
#[allow(clippy::too_many_arguments)]
pub fn spawn_runtime(
    commands: &mut Commands,
    model: &RuntimeModel,
    shell: Option<Shell>,
    mass: f32,
    place: Transform,
    pose: Option<Vec<Key>>,
    velocity: Vec3,
    making: &mut RuntimeDrawing,
) -> Vec<Entity> {
    let looks: Vec<Drawn> = model
        .looks
        .iter()
        .map(|look| {
            crate::materials::draw(
                look,
                &model.images,
                making.settings,
                &mut making.assets.materials,
            )
        })
        .collect();
    let drawing = Drawing {
        meshes: &model.meshes,
        looks: &looks,
        bindposes: Some(&model.bindposes),
        raster: making.settings.raster,
        lamps: making
            .shell
            .settings
            .is_on("noolith.LevelLights")
            .then(|| LampSettings {
                intensity: making.shell.settings.get("noolith.LampIntensity"),
                shadows: making.shell.settings.is_on("noolith.LampShadows"),
                fade: noolith_game::lamps::DEFAULT_FADE,
            }),
    };
    let object = PlacedPhysic {
        model: 0,
        transform: place,
        shell: shell.map(Arc::new),
        mass,
        awake: true,
        simulate: true,
        lamp: None,
        pose,
        velocity,
    };
    let physic_model = PhysicModel {
        parts: model.scene.parts.clone(),
        skeleton: Some(model.scene.skeleton.clone()),
        sets: model.scene.sets.clone(),
        bounds: model.scene.bounds,
    };
    let mut light_assets = LightAssets {
        ball: None,
        materials: &mut making.assets.materials.standard,
    };
    spawn(
        commands,
        &physic_model,
        &object,
        &drawing,
        &mut light_assets,
    )
}

/// Spawns an object with its physics (`ANoolithPhysicObject::Setup`).
/// Returns the entities it is made of that stand on their own, its first
/// body first: what goes when the object does.
pub fn spawn(
    commands: &mut Commands,
    model: &PhysicModel,
    object: &PlacedPhysic,
    drawing: &Drawing,
    light_assets: &mut LightAssets,
) -> Vec<Entity> {
    match (&object.shell, &model.skeleton, drawing.bindposes) {
        (Some(shell), Some(skeleton), Some(bindposes)) => spawn_shell(
            commands,
            model,
            object,
            shell,
            skeleton,
            bindposes,
            drawing,
            light_assets,
        ),
        _ => spawn_box(commands, model, object, drawing, light_assets),
    }
}

/// The shared ball mesh and materials a lamp's glow uses under Solari.
pub struct LightAssets<'a> {
    pub ball: Option<&'a Handle<Mesh>>,
    pub materials: &'a mut Assets<StandardMaterial>,
}

/// A skeleton model with X-Ray's shell.
#[allow(clippy::too_many_arguments)]
fn spawn_shell(
    commands: &mut Commands,
    model: &PhysicModel,
    object: &PlacedPhysic,
    shell: &Shell,
    skeleton: &Skeleton,
    bindposes: &Handle<SkinnedMeshInverseBindposes>,
    drawing: &Drawing,
    light_assets: &mut LightAssets,
) -> Vec<Entity> {
    let bind = object.pose.clone().unwrap_or_else(|| bind_pose(skeleton));
    let part = || (LevelPart, DespawnOnExit(AppState::Playing));
    // The bodies, each where its bone is in the bind pose.
    let bodies: Vec<Entity> = shell
        .bodies
        .iter()
        .map(|body| {
            let mut entity = commands.spawn((
                body_kind(object, body.fixed),
                collider(&body.shapes),
                Mass(body.mass),
                object.transform * placed(&bind[body.bone]),
                Visibility::default(),
                part(),
            ));
            if !object.awake && body_kind(object, body.fixed) == RigidBody::Dynamic {
                entity.insert(StartsAsleep);
            }
            if object.velocity != Vec3::ZERO {
                entity.insert(LinearVelocity(object.velocity));
            }
            entity.id()
        })
        .collect();
    if object.simulate
        && let Some(&first) = bodies.first()
    {
        commands.entity(first).insert((
            Loose {
                bodies: bodies.clone(),
            },
            ShellOrigin(placed(&bind[shell.bodies[0].bone])),
        ));
    }
    for joint in &shell.joints {
        // Between two bodies that stand still a joint does nothing, and Avian
        // can't have it: it keeps only moving bodies in its islands, and
        // panics at a joint with neither in one (an object that only stands
        // in the way, Jupiter has some, or two fixed bones).
        let moves = |body: usize| body_kind(object, shell.bodies[body].fixed) == RigidBody::Dynamic;
        if !moves(joint.parent) && !moves(joint.body) {
            continue;
        }
        spawn_joint(commands, joint, bodies[joint.parent], bodies[joint.body]);
    }
    // The bones: each under the body it moves with, where it is in that
    // body's bone; one that moves with none stays where the object stood.
    let stays = commands
        .spawn((object.transform, Visibility::default(), part()))
        .id();
    let joints: Vec<Entity> = (0..skeleton.len())
        .map(|bone| {
            let (parent, local) = match shell.body_of_bone[bone] {
                Some(body) => (
                    bodies[body],
                    relative(&bind[bone], &bind[shell.bodies[body].bone]),
                ),
                None => (stays, bind[bone]),
            };
            let entity = commands.spawn((placed(&local), Visibility::default())).id();
            commands.entity(parent).add_child(entity);
            entity
        })
        .collect();
    // The sections, skinned to the bones. A skinned mesh is drawn where its
    // bones are; it is put under the first body, where the model was, so that
    // what's in view is judged from where it has got to.
    let under = placed(&bind[shell.bodies[0].bone])
        .compute_affine()
        .inverse();
    for &(mesh, look) in &model.parts {
        let section = spawn_part(commands, drawing, mesh, look)
            .insert((
                Transform::from_matrix(Mat4::from(under)),
                SkinnedMesh {
                    inverse_bindposes: bindposes.clone(),
                    joints: joints.clone(),
                },
            ))
            .id();
        commands.entity(bodies[0]).add_child(section);
    }
    let mut lamp_lights = Vec::new();
    if let Some(lamp) = &object.lamp {
        let on_bone = |name: &str| {
            let name = name.to_lowercase();
            skeleton
                .names
                .iter()
                .position(|bone| *bone == name)
                .map_or(bodies[0], |bone| joints[bone])
        };
        lamp_lights = spawn_lamp_lights(commands, lamp, &on_bone, drawing, light_assets);
    }
    let door_leaf = shell
        .joints
        .iter()
        .find(|j| shell.bodies[j.parent].fixed && !shell.bodies[j.body].fixed)
        .map(|j| DoorLeaf {
            body: bodies[j.body],
            joint: j.clone(),
            parent_bind: bind[shell.bodies[j.parent].bone],
            child_bind: bind[shell.bodies[j.body].bone],
        });
    let animated = (!model.sets.is_empty()).then(|| {
        let animator = Animator::new(Arc::new(skeleton.clone()), model.sets.clone());
        let body_pairs: Vec<(usize, Entity)> = shell
            .bodies
            .iter()
            .enumerate()
            .map(|(idx, b)| (b.bone, bodies[idx]))
            .collect();
        let mut child_bones = Vec::new();
        let mut stay_bones = Vec::new();
        for (bone, &ent) in joints.iter().enumerate() {
            match shell.body_of_bone[bone] {
                Some(b_idx) => {
                    let body_bone = shell.bodies[b_idx].bone;
                    if bone != body_bone {
                        child_bones.push((bone, body_bone, ent));
                    }
                }
                None => stay_bones.push((bone, ent)),
            }
        }
        AnimatedPhysic {
            skeleton: Arc::new(skeleton.clone()),
            sets: model.sets.clone(),
            animator,
            bodies: body_pairs,
            child_bones,
            stay_bones,
            last_cycle: String::new(),
        }
    });
    if let Some(&first) = bodies.first() {
        commands.entity(first).insert(ScriptedPhysic {
            xray_pos: space::xray_position(object.transform.translation),
            root_transform: object.transform,
            matched_id: None,
            door_leaf,
            animated,
            lamp_lights,
            lamp_on: true,
        });
    }
    let mut made = bodies;
    made.push(stays);
    made
}

/// X-Ray's box shell: the model's bounding box, for a model without a
/// skeleton or without bone shapes (`SetupStatic`).
fn spawn_box(
    commands: &mut Commands,
    model: &PhysicModel,
    object: &PlacedPhysic,
    drawing: &Drawing,
    light_assets: &mut LightAssets,
) -> Vec<Entity> {
    let (min, max) = model.bounds;
    let centre = space::position([0, 1, 2].map(|i| (min[i] + max[i]) / 2.0));
    let size =
        (half_extents([0, 1, 2].map(|i| (max[i] - min[i]) / 2.0)) * 2.0).max(Vec3::splat(0.01));
    let mut body = commands.spawn((
        body_kind(object, false),
        Collider::compound(vec![(
            centre,
            Quat::IDENTITY,
            Collider::cuboid(size.x, size.y, size.z),
        )]),
        Mass(if object.mass > 0.0 { object.mass } else { 10.0 }),
        object.transform,
        Visibility::default(),
        LevelPart,
        DespawnOnExit(AppState::Playing),
    ));
    if !object.awake && object.simulate {
        body.insert(StartsAsleep);
    }
    if object.velocity != Vec3::ZERO {
        body.insert(LinearVelocity(object.velocity));
    }
    let body = body.id();
    for &(mesh, look) in &model.parts {
        let drawn = &drawing.looks[look];
        let traced = !drawing.raster && drawn.traces_itself();
        let handle = drawing.meshes[mesh].clone();
        let mut section = spawn_part(commands, drawing, mesh, look);
        // Solari traces a piece that keeps its shape, wherever it moves to.
        if traced {
            section.insert(RaytracingMesh3d(handle));
        }
        let section = section.id();
        commands.entity(body).add_child(section);
    }
    let mut lamp_lights = Vec::new();
    if let Some(lamp) = &object.lamp {
        lamp_lights = spawn_lamp_lights(commands, lamp, &|_| body, drawing, light_assets);
    }
    commands.entity(body).insert(ScriptedPhysic {
        xray_pos: space::xray_position(object.transform.translation),
        root_transform: object.transform,
        matched_id: None,
        door_leaf: None,
        animated: None,
        lamp_lights,
        lamp_on: true,
    });
    vec![body]
}

/// A hanging lamp's lights, on its light bones (`AddLamp`): its main light,
/// a point or a spot, and its ambient point light if it has one. A broken
/// lamp has none.
fn spawn_lamp_lights(
    commands: &mut Commands,
    state: &HangingLampState,
    on_bone: &dyn Fn(&str) -> Entity,
    drawing: &Drawing,
    light_assets: &mut LightAssets,
) -> Vec<Entity> {
    let Some(lamp_settings) = drawing.lamps else {
        return Vec::new();
    };
    if state.health <= 0.0 {
        return Vec::new();
    }
    let mut spawned = Vec::new();
    let colour = state.light_colour();
    let mut light = |spot: bool, bone: &str, colour: [f32; 3], range: f32, shadows: bool| {
        if range <= 0.0 {
            return;
        }
        let level_light = LevelLight {
            color: colour,
            range: range * 100.0,
            ..LevelLight::default()
        };
        let lamp = Lamp::new(
            0,
            &level_light,
            LampSettings {
                shadows: shadows && lamp_settings.shadows,
                ..lamp_settings
            },
            1.0,
            true,
        );
        if !lamp.visible {
            return;
        }
        let hue = Color::linear_rgb(lamp.colour[0], lamp.colour[1], lamp.colour[2]);
        let lumens = lamps::lumens(&lamp);
        let entity = match (drawing.raster, light_assets.ball) {
            (false, Some(ball)) => commands
                .spawn(lamps::glow_bundle(
                    ball.clone(),
                    light_assets.materials,
                    lamp,
                    Transform::IDENTITY,
                ))
                .id(),
            _ if spot => {
                // X-Ray's cone is the whole angle, from 1 to 120 degrees; the
                // light shines along the bone's z, the converter's x, which is
                // the way Bevy's spot light looks.
                let cone = state.spot_cone_angle.to_degrees().clamp(1.0, 120.0);
                commands
                    .spawn((
                        SpotLight {
                            color: hue,
                            intensity: lumens,
                            range,
                            radius: 0.0,
                            outer_angle: (cone * 0.5).to_radians(),
                            inner_angle: 0.0,
                            // fade_lamps gives the nearest few their shadows.
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::IDENTITY,
                        lamps::LevelLamp(lamp),
                    ))
                    .id()
            }
            _ => commands
                .spawn((
                    PointLight {
                        color: hue,
                        intensity: lumens,
                        range,
                        radius: 0.0,
                        // fade_lamps gives the nearest few their shadows.
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::IDENTITY,
                    lamps::LevelLamp(lamp),
                ))
                .id(),
        };
        commands.entity(on_bone(bone)).add_child(entity);
        spawned.push(entity);
    };
    light(
        state.flags & lamp::TYPE_SPOT != 0,
        &state.light_main_bone,
        colour,
        state.range,
        state.flags & lamp::CAST_SHADOW != 0,
    );
    if state.flags & lamp::POINT_AMBIENT != 0
        && state.ambient_radius > 0.0
        && state.ambient_power > 0.0
    {
        light(
            false,
            &state.light_ambient_bone,
            colour.map(|channel| channel * state.ambient_power),
            state.ambient_radius,
            false,
        );
    }
    spawned
}

/// Synchronizes scripted doors (`ph_door`), Lab X8 animated doors
/// (`bind_door_labx8`), buttons (`ph_button`), hanging lamps (`hanging_lamp`),
/// and rising signal flares (`set_const_force`) with `WorldObjectState`.
#[allow(clippy::type_complexity)]
fn sync_scripted_physics(
    mut commands: Commands,
    time: Res<Time>,
    scripts: Option<NonSend<Scripts>>,
    mut scripted: Query<(Entity, &mut ScriptedPhysic)>,
    mut transforms: Query<(
        &mut Transform,
        Option<&RigidBody>,
        Option<&mut LinearVelocity>,
        Option<&mut AngularVelocity>,
    )>,
) {
    let Some(scripts) = scripts else { return };
    let syncs = scripts.engine.core().world_prop_syncs();
    if syncs.is_empty() {
        return;
    }
    let by_id: HashMap<u16, usize> = syncs
        .iter()
        .enumerate()
        .map(|(idx, s)| (s.id, idx))
        .collect();
    let dt = time.delta_secs();

    for (root_entity, mut sp) in &mut scripted {
        let matched = match sp.matched_id {
            Some(0xFFFF) => None,
            Some(id) => by_id.get(&id).map(|&idx| &syncs[idx]),
            None => {
                let mut best: Option<(u16, f32, usize)> = None;
                for (idx, s) in syncs.iter().enumerate() {
                    let d2 = (s.position[0] - sp.xray_pos[0]).powi(2)
                        + (s.position[1] - sp.xray_pos[1]).powi(2)
                        + (s.position[2] - sp.xray_pos[2]).powi(2);
                    if d2 <= 0.64 && best.is_none_or(|(_, b, _)| d2 < b) {
                        best = Some((s.id, d2, idx));
                    }
                }
                if let Some((id, _, idx)) = best {
                    sp.matched_id = Some(id);
                    Some(&syncs[idx])
                } else {
                    sp.matched_id = Some(0xFFFF);
                    None
                }
            }
        };
        let Some(sync) = matched else { continue };

        if sp.lamp_on != sync.lamp_on {
            sp.lamp_on = sync.lamp_on;
            for &light_ent in &sp.lamp_lights {
                if sync.lamp_on {
                    commands
                        .entity(light_ent)
                        .remove::<lamps::LampSwitchedOff>();
                } else {
                    commands.entity(light_ent).insert(lamps::LampSwitchedOff);
                }
            }
        }

        if sync.moved
            && let Ok((mut tf, rb, lin_v, ang_v)) = transforms.get_mut(root_entity)
        {
            if rb.is_some_and(|r| *r != RigidBody::Kinematic) {
                commands.entity(root_entity).insert(RigidBody::Kinematic);
            }
            if let Some(mut lv) = lin_v {
                lv.0 = Vec3::ZERO;
            }
            if let Some(mut av) = ang_v {
                av.0 = Vec3::ZERO;
            }
            tf.translation = space::from_xray_position(sync.position);
        }

        if sync.door_controlled
            && let Some(leaf) = &sp.door_leaf
        {
            let parent_tf = sp.root_transform * placed(&leaf.parent_bind);
            let bind_child_tf = sp.root_transform * placed(&leaf.child_bind);
            let basis1 = space::rotation(leaf.joint.parent_frame.rotation);
            let axis_world = (parent_tf.rotation * basis1 * twist_axis()).normalize_or_zero();
            let target_tf = if axis_world == Vec3::ZERO {
                bind_child_tf
            } else if leaf.joint.slide.is_some() {
                Transform {
                    translation: bind_child_tf.translation + axis_world * sync.door_angle,
                    rotation: bind_child_tf.rotation,
                    scale: Vec3::ONE,
                }
            } else {
                let anchor = space::position(leaf.joint.parent_frame.translation);
                let pivot_world = parent_tf.transform_point(anchor);
                let rot = Quat::from_axis_angle(axis_world, sync.door_angle);
                Transform {
                    translation: pivot_world + rot * (bind_child_tf.translation - pivot_world),
                    rotation: rot * bind_child_tf.rotation,
                    scale: Vec3::ONE,
                }
            };
            if let Ok((mut tf, rb, lin_v, ang_v)) = transforms.get_mut(leaf.body) {
                if rb.is_some_and(|r| *r != RigidBody::Kinematic) {
                    commands.entity(leaf.body).insert(RigidBody::Kinematic);
                }
                if let Some(mut lv) = lin_v {
                    lv.0 = Vec3::ZERO;
                }
                if let Some(mut av) = ang_v {
                    av.0 = Vec3::ZERO;
                }
                if *tf != target_tf {
                    *tf = target_tf;
                }
            }
        }

        let root_tf = sp.root_transform;
        if (sync.anim_active || !sync.cycle_anim.is_empty())
            && let Some(anim) = &mut sp.animated
        {
            let local_keys: Option<Vec<Key>> = if !sync.cycle_anim.is_empty() {
                if anim.last_cycle != sync.cycle_anim {
                    anim.last_cycle = sync.cycle_anim.clone();
                    if !anim.animator.play(&sync.cycle_anim) {
                        let _ = anim.animator.play("idle");
                    }
                }
                anim.animator.update(dt);
                Some(anim.animator.pose())
            } else if let Some(set) = anim.sets.first().filter(|s| !s.motions.is_empty()) {
                let motion_len = (set.motions[0].frames as f32 / set.fps.max(1.0)).max(0.05);
                let frac = (sync.anim_time / sync.anim_duration.max(0.1)).clamp(0.0, 1.0);
                let t = frac * motion_len;
                let mut keys = anim.skeleton.rest.clone();
                for (track, track_name) in set.tracks.iter().enumerate() {
                    if let Some(bone_idx) = anim.skeleton.names.iter().position(|n| n == track_name)
                    {
                        keys[bone_idx] = set.sample(0, track, t);
                    }
                }
                Some(keys)
            } else {
                None
            };

            if let Some(local) = local_keys {
                let world_pose = posed(&anim.skeleton, &local);
                for &(bone_idx, body_ent) in &anim.bodies {
                    let target_tf = root_tf * placed(&world_pose[bone_idx]);
                    if let Ok((mut tf, rb, lin_v, ang_v)) = transforms.get_mut(body_ent) {
                        if rb.is_some_and(|r| *r != RigidBody::Kinematic) {
                            commands.entity(body_ent).insert(RigidBody::Kinematic);
                        }
                        if let Some(mut lv) = lin_v {
                            lv.0 = Vec3::ZERO;
                        }
                        if let Some(mut av) = ang_v {
                            av.0 = Vec3::ZERO;
                        }
                        *tf = target_tf;
                    }
                }
                for &(bone_idx, body_bone, bone_ent) in &anim.child_bones {
                    let rel = relative(&world_pose[bone_idx], &world_pose[body_bone]);
                    if let Ok((mut tf, _, _, _)) = transforms.get_mut(bone_ent) {
                        *tf = placed(&rel);
                    }
                }
                for &(bone_idx, bone_ent) in &anim.stay_bones {
                    if let Ok((mut tf, _, _, _)) = transforms.get_mut(bone_ent) {
                        *tf = placed(&local[bone_idx]);
                    }
                }
            }
        }
    }
}

/// Spawns and updates online `CHelicopter` models, spinning rotor bones,
/// searchlights, and looped rotor audio.
#[allow(clippy::too_many_arguments)]
fn sync_helicopters(
    mut commands: Commands,
    time: Res<Time>,
    scripts: Option<NonSend<Scripts>>,
    choice: Option<Res<LevelChoice>>,
    shell: Option<Res<crate::shell::Shell>>,
    rendering: Option<Res<Rendering>>,
    mut helis: ResMut<ActiveHelicopters>,
    mut library: ResMut<RuntimeModels>,
    mut assets: ModelAssets,
    mut transforms: Query<&mut Transform>,
    mut visibilities: Query<&mut Visibility>,
    mut sounds: MessageWriter<PlaySound>,
) {
    let (Some(scripts), Some(choice), Some(shell), Some(rendering)) =
        (scripts, choice, shell, rendering)
    else {
        for (_, spawned) in helis.online.drain() {
            commands.entity(spawned.root).try_despawn();
        }
        return;
    };
    let online = scripts.engine.core().online_helicopters();
    let seen_ids: std::collections::HashSet<u16> = online.iter().map(|h| h.id).collect();
    helis.online.retain(|id, spawned| {
        if seen_ids.contains(id) {
            true
        } else {
            commands.entity(spawned.root).try_despawn();
            false
        }
    });
    if online.is_empty() {
        return;
    }

    let settings = level::draw_settings(&shell, *rendering);
    let dt = time.delta_secs();
    for h in online {
        let world_pos = space::from_xray_position(h.position);
        let fwd = space::xray_direction(h.direction);
        let fwd_flat = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
        let look = if fwd_flat == Vec3::ZERO {
            Vec3::NEG_Z
        } else {
            fwd_flat
        };
        let speed_xz = h.velocity[0].hypot(h.velocity[2]);
        let pitch_nose_down = -(speed_xz / 35.0).clamp(0.0, 0.25);
        let base_tf = Transform::from_translation(world_pos).looking_to(look, Vec3::Y);
        let target_tf = base_tf * Transform::from_rotation(Quat::from_rotation_x(pitch_nose_down));

        if let std::collections::hash_map::Entry::Vacant(e) = helis.online.entry(h.id) {
            let visual = if h.visual.is_empty() {
                "dynamics\\vehicles\\mi24\\veh_mi24_u_01"
            } else {
                h.visual.as_str()
            };
            if !library.ask(&choice.game_dir, visual, "helicopter") {
                continue;
            }
            let Some(model) = library.get(&choice.game_dir, visual, "helicopter", &mut assets)
            else {
                continue;
            };
            let mut animator =
                Animator::new(model.scene.skeleton.clone(), model.scene.sets.clone());
            animator.play_or_idle("");
            let (root, joints) = models::spawn_runtime(
                &mut commands,
                &model,
                animator,
                Placing {
                    place: target_tf,
                    shadows: true,
                    hold_root: true,
                    hidden: &[],
                },
                &settings,
                &mut assets.materials,
            );
            commands
                .entity(root)
                .insert((LevelPart, DespawnOnExit(AppState::Playing)));
            let mut rotor_bones = Vec::new();
            for (idx, name) in model.scene.skeleton.names.iter().enumerate() {
                if name.contains("rotor") || name.contains("lopast") || name.contains("vint") {
                    let rest = placed(&model.scene.skeleton.rest[idx]);
                    let axis = if name.contains("tail") || name.contains("hvost") {
                        Vec3::X
                    } else {
                        Vec3::Y
                    };
                    if let Some(&ent) = joints.get(idx) {
                        rotor_bones.push((ent, rest, axis));
                    }
                }
            }
            let searchlight = commands
                .spawn((
                    SpotLight {
                        color: Color::srgb(1.0, 0.96, 0.85),
                        intensity: 120_000.0,
                        range: 95.0,
                        outer_angle: 0.42,
                        inner_angle: 0.15,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_xyz(0.0, -0.8, -3.5)
                        .looking_to(Vec3::new(0.0, -0.55, -1.0).normalize(), Vec3::Y),
                    if h.lighting {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    },
                ))
                .id();
            commands.entity(root).add_child(searchlight);
            e.insert(SpawnedHelicopter {
                root,
                rotor_bones,
                searchlight: Some(searchlight),
                sound_started: false,
            });
        }

        if let Some(spawned) = helis.online.get_mut(&h.id) {
            if let Ok(mut tf) = transforms.get_mut(spawned.root) {
                *tf = target_tf;
            }
            if h.engine_sound && !spawned.sound_started {
                spawned.sound_started = true;
                sounds.write(PlaySound {
                    sound: "vehicles\\helicopter\\helicopter".to_owned(),
                    at: Some(world_pos),
                    volume: 1.0,
                    pitch: 1.0,
                    looped: true,
                    parent: Some(spawned.root),
                    distances: Some((20.0, 400.0)),
                });
            }
            if !h.dead && h.engine_sound {
                let spin = (time.elapsed_secs() * 28.0).rem_euclid(std::f32::consts::TAU);
                for &(bone_ent, rest_tf, axis) in &spawned.rotor_bones {
                    if let Ok(mut btf) = transforms.get_mut(bone_ent) {
                        *btf =
                            rest_tf * Transform::from_rotation(Quat::from_axis_angle(axis, spin));
                    }
                }
                let _ = dt;
            }
            if let Some(light_ent) = spawned.searchlight
                && let Ok(mut vis) = visibilities.get_mut(light_ent)
            {
                vis.set_if_neq(if h.lighting {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use avian3d::prelude::SimpleCollider;

    #[test]
    fn shapes_are_where_the_bone_has_them() {
        // A box 20 cm forward (the converter's x), 40 across and 60 high,
        // 1 m up from the body: Bevy's -z is forward, y up.
        let shape = BodyShape::Box {
            at: Key {
                rotation: [0.0, 0.0, 0.0, 1.0],
                translation: [0.0, 0.0, 100.0],
            },
            half: [10.0, 20.0, 30.0],
        };
        let aabb = collider(&[shape]).aabb(Vec3::ZERO, Quat::IDENTITY, 0.0);
        assert!(
            (aabb.min - Vec3::new(-0.2, 0.7, -0.1)).length() < 1e-4,
            "{:?}",
            aabb.min
        );
        assert!((aabb.max - Vec3::new(0.2, 1.3, 0.1)).length() < 1e-4);
        // A cylinder lying along the converter's y (Bevy's x), 1 m long.
        let pipe = BodyShape::Cylinder {
            centre: [0.0; 3],
            direction: [0.0, 1.0, 0.0],
            half_height: 50.0,
            radius: 10.0,
        };
        let aabb = collider(&[pipe]).aabb(Vec3::ZERO, Quat::IDENTITY, 0.0);
        assert!(
            (aabb.max - Vec3::new(0.5, 0.1, 0.1)).length() < 1e-3,
            "{:?}",
            aabb.max
        );
        let ball = BodyShape::Sphere {
            centre: [100.0, 0.0, 0.0],
            radius: 25.0,
        };
        let aabb = collider(&[ball]).aabb(Vec3::ZERO, Quat::IDENTITY, 0.0);
        assert!((aabb.min - Vec3::new(-0.25, -0.25, -1.25)).length() < 1e-4);
    }
}

/// Objects run by Avian without a window: a floor, and what's spawned above
/// it.
#[cfg(test)]
mod moving {
    use super::*;
    use avian3d::prelude::PhysicsPlugins;
    use bevy::time::TimeUpdateStrategy;
    use noolith_data::mesh::MeshBone;
    use noolith_game::physics::ShellBody;
    use std::time::Duration;

    fn world() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            PhysicsPlugins::default(),
            PhysicObjectsPlugin,
        ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            1.0 / 60.0,
        )));
        // The floor, its top at 0.
        app.world_mut().spawn((
            RigidBody::Static,
            Collider::cuboid(40.0, 1.0, 40.0),
            Transform::from_xyz(0.0, -0.5, 0.0),
        ));
        app.finish();
        app.cleanup();
        app
    }

    fn put(app: &mut App, model: &PhysicModel, object: &PlacedPhysic) {
        let bindposes = Handle::<SkinnedMeshInverseBindposes>::default();
        let drawing = Drawing {
            meshes: &[],
            looks: &[],
            bindposes: Some(&bindposes),
            raster: true,
            lamps: Some(LampSettings::default()),
        };
        let mut materials = Assets::default();
        let mut light_assets = LightAssets {
            ball: None,
            materials: &mut materials,
        };
        let mut commands = app.world_mut().commands();
        spawn(&mut commands, model, object, &drawing, &mut light_assets);
        app.world_mut().flush();
    }

    fn run(app: &mut App, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            app.update();
        }
    }

    /// Where the moving bodies are, lowest first.
    fn moving(app: &mut App) -> Vec<Vec3> {
        let mut query = app.world_mut().query::<(&RigidBody, &Transform)>();
        let mut at: Vec<Vec3> = query
            .iter(app.world())
            .filter(|(body, _)| **body == RigidBody::Dynamic)
            .map(|(_, transform)| transform.translation)
            .collect();
        at.sort_by(|a, b| a.y.total_cmp(&b.y));
        at
    }

    /// A crate of 40 cm, without a skeleton.
    fn crate_model() -> PhysicModel {
        PhysicModel {
            parts: Vec::new(),
            skeleton: None,
            sets: Vec::new(),
            bounds: ([-20.0; 3], [20.0; 3]),
        }
    }

    fn object(at: Vec3, shell: Option<Shell>, awake: bool) -> PlacedPhysic {
        PlacedPhysic {
            model: 0,
            transform: Transform::from_translation(at),
            shell: shell.map(Arc::new),
            mass: 0.0,
            awake,
            simulate: true,
            lamp: None,
            pose: None,
            velocity: Vec3::ZERO,
        }
    }

    #[test]
    fn a_box_falls_and_comes_to_rest() {
        let mut app = world();
        put(
            &mut app,
            &crate_model(),
            &object(Vec3::new(0.0, 2.0, 0.0), None, true),
        );
        run(&mut app, 0.3);
        let falling = moving(&mut app)[0];
        assert!(falling.y < 1.9 && falling.y > 1.0, "{falling}");
        run(&mut app, 3.0);
        let resting = moving(&mut app)[0];
        assert!((resting.y - 0.2).abs() < 0.03, "{resting}");
        assert!(resting.x.abs() < 0.05 && resting.z.abs() < 0.05);
    }

    #[test]
    fn a_sleeping_box_stays_until_its_touched() {
        let mut app = world();
        put(
            &mut app,
            &crate_model(),
            &object(Vec3::new(0.0, 2.0, 0.0), None, false),
        );
        run(&mut app, 1.0);
        // But for its first step, before it could be put to sleep.
        assert!((moving(&mut app)[0].y - 2.0).abs() < 0.01);
        // Another dropped onto it wakes it, and both come down.
        put(
            &mut app,
            &crate_model(),
            &object(Vec3::new(0.0, 3.0, 0.0), None, true),
        );
        run(&mut app, 4.0);
        let at = moving(&mut app);
        assert!(at[0].y < 0.5 && at[1].y < 1.0, "{at:?}");
    }

    /// A door: a frame (fixed, with no shape of its own) and a leaf 1 m wide
    /// hinged to it about the upright (the converter's z) at its edge,
    /// swinging 1 radian either way.
    fn door() -> (PhysicModel, Shell) {
        let bone = |name: &str, parent: i32| MeshBone {
            name: name.to_owned(),
            parent,
            ..MeshBone::default()
        };
        let skeleton = Skeleton::of(&[bone("frame", -1), bone("leaf", 0)]);
        // The joint's frame: its x (the twist) along the converter's z.
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let upright = [0.0, -half, 0.0, half];
        let shell = Shell {
            bodies: vec![
                ShellBody {
                    bone: 0,
                    shapes: vec![BodyShape::Sphere {
                        centre: [0.0; 3],
                        radius: 0.5,
                    }],
                    mass: 0.1,
                    fixed: true,
                },
                ShellBody {
                    bone: 1,
                    shapes: vec![BodyShape::Box {
                        at: Key {
                            rotation: [0.0, 0.0, 0.0, 1.0],
                            translation: [0.0, 50.0, 0.0],
                        },
                        half: [2.0, 50.0, 100.0],
                    }],
                    mass: 30.0,
                    fixed: false,
                },
            ],
            joints: vec![ShellJoint {
                body: 1,
                parent: 0,
                frame: upright,
                parent_frame: Key {
                    rotation: upright,
                    translation: [0.0; 3],
                },
                angular: [
                    AxisMotion::Limited(1.0),
                    AxisMotion::Locked,
                    AxisMotion::Locked,
                ],
                slide: None,
                break_force: None,
                break_torque: None,
                friction: 0.0,
            }],
            body_of_bone: vec![Some(0), Some(1)],
        };
        let model = PhysicModel {
            parts: Vec::new(),
            skeleton: Some(Arc::new(skeleton)),
            sets: Vec::new(),
            bounds: ([-2.0, 0.0, -100.0], [2.0, 100.0, 100.0]),
        };
        (model, shell)
    }

    #[test]
    fn a_doors_leaf_hangs_on_its_hinge() {
        let mut app = world();
        let (model, shell) = door();
        // Its hinge 1.5 m up: the leaf's foot is half a metre off the floor.
        let hinge = Vec3::new(0.0, 1.5, 0.0);
        put(&mut app, &model, &object(hinge, Some(shell), true));
        run(&mut app, 2.0);
        // Its hinge holds it up, where it was hung.
        let leaf = moving(&mut app);
        assert_eq!(leaf.len(), 1);
        assert!((leaf[0] - hinge).length() < 0.03, "{}", leaf[0]);
        // The bones ride on the bodies: the frame's and the leaf's.
        let mut bones = app.world_mut().query::<(&ChildOf, &Transform)>();
        assert_eq!(bones.iter(app.world()).count(), 2);
    }
}
