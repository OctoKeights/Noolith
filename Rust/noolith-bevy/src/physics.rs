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
//! Not yet: a spot lamp's cone under Solari.

use std::collections::HashMap;
use std::sync::Arc;

use avian3d::prelude::{
    AngularVelocity, CoefficientCombine, Collider, ColliderOf, CollisionEventsEnabled,
    CollisionStart, Collisions, FixedJoint, Friction, JointCollisionDisabled, JointDamping,
    JointForces, LinearVelocity, Mass, PrismaticJoint, Restitution, RevoluteJoint, RigidBody,
    SleepBody, SphericalJoint, WakeBody,
};
use bevy::light::NotShadowCaster;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use bevy::solari::prelude::RaytracingMesh3d;
use noolith_data::game::combat::{Hit, HitType};
use noolith_data::game_materials::GameMaterialLibrary;
use noolith_data::level::LevelLight;
use noolith_game::animation::{AnimSet, Animator, Key, Skeleton};
use noolith_game::bullets::Wallmark;
use noolith_game::lamps::{Lamp, LampSettings};
use noolith_game::physics::{
    AxisMotion, BodyShape, DestroyableConfig, HangingLampState, PhysicsLibrary, Shell, ShellJoint,
    ShellSettings, bind_pose, breaking_effects, collision_impact, lamp, material_physics,
    material_physics_at, posed, relative,
};
use noolith_game::spawn::BreakableSpawn;

use crate::bullets::SpawnWallmark;
use crate::lamps;
use crate::level::{self, LevelPart, Rendering};
use crate::loading::LevelChoice;
use crate::materials::{DrawSettings, Drawn, Raster};
use crate::models::{self, ModelAssets, Placing, RuntimeModel, RuntimeModels};
use crate::particles::PlayParticles;
use crate::scripts::{Scripts, ScriptsFrame};
use crate::sound::{LevelSurfaces, PlaySound};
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

/// Shared `gamemtl.xr` library for the active level's physics bodies and contacts.
#[derive(Resource, Clone, Default)]
pub struct PhysicsMaterials(pub Option<Arc<GameMaterialLibrary>>);

/// Resolved `gamemtl.xr` material index on a static or dynamic collider/body.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BodyMaterial(pub Option<usize>);

/// Material name awaiting resolution against [`PhysicsMaterials`] (for runtime
/// bodies spawned without direct library access).
#[derive(Component, Clone, Debug)]
struct UnresolvedMaterial(String);

/// Per-body impact sound/effect cooldown (`Time::elapsed_secs_f64()`).
#[derive(Component, Clone, Copy, Debug, Default)]
struct ImpactBody {
    next_time: f64,
    settle_grace: bool,
}

/// Weapon, explosion, or high-energy collision hit on a world physics prop.
#[derive(Message, Clone, Debug)]
pub struct PropHit {
    pub body: Entity,
    pub point: Vec3,
    pub hit: Hit,
}

/// Marks the root body of a breakable pane, destroyable crate, or damageable lamp.
#[derive(Component, Clone, Copy, Debug)]
pub struct DamageableTarget;

/// Routes hits on any child body of a multi-body shell back to its root entity.
#[derive(Component, Clone, Copy, Debug)]
struct PropRoot(Entity);

/// Skinned bone entities moved by a child body that carries `remove_after_break`.
#[derive(Component, Clone, Debug)]
struct RemovableBodyBones(Vec<Entity>);

/// Constraint force/torque thresholds monitored each step (`CPHJoint::Breakable`).
#[derive(Component, Clone, Copy, Debug)]
struct BreakableJoint {
    root: Entity,
    parent: Entity,
    child: Entity,
    break_force: Option<f32>,
    break_torque: Option<f32>,
    remove_child: bool,
}

/// Health and destruction behaviour of an `O_BRKBL` pane, `CPHDestroyable` crate,
/// or breakable `CHangingLamp`.
#[derive(Component)]
struct DamageableProp {
    health: f32,
    destroyed: bool,
    bodies: Vec<Entity>,
    all_entities: Vec<Entity>,
    breakable: Option<BreakableSpawn>,
    destroyable: Option<Arc<DestroyableConfig>>,
    lamp_damageable: bool,
}

/// Despawns shattered shards or crate debris once their autoremove timer expires.
#[derive(Component)]
struct DebrisTimer {
    remaining_s: f32,
    entities: Vec<Entity>,
}

/// Cached `physics.json` for debris parts spawned at runtime when crates break.
#[derive(Resource, Default)]
struct DebrisPhysics(Option<Option<Arc<PhysicsLibrary>>>);

pub struct PhysicObjectsPlugin;

impl Plugin for PhysicObjectsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveHelicopters>()
            .init_resource::<PhysicsMaterials>()
            .init_resource::<DebrisPhysics>()
            .add_message::<PlaySound>()
            .add_message::<PlayParticles>()
            .add_message::<SpawnWallmark>()
            .add_message::<PropHit>()
            .add_systems(FixedFirst, resolve_body_materials)
            .add_systems(FixedLast, put_to_sleep)
            .add_systems(
                Update,
                (
                    physics_impacts,
                    break_joints,
                    handle_prop_hits,
                    despawn_debris,
                )
                    .chain()
                    .run_if(|s: Option<Res<State<AppState>>>| {
                        s.is_none_or(|state| *state.get() == AppState::Playing)
                    }),
            )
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
    breakable_shell: bool,
    broken: bool,
    break_blocked: bool,
    state_synced: bool,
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
    /// Fallback game material name from its bone physics, if any.
    pub default_material: String,
    /// `CPHDestroyable` debris and immunities from the model's `userData`, if any.
    pub destroyable: Option<Arc<DestroyableConfig>>,
}

/// Attaches `gamemtl.xr` friction, restitution, and [`BodyMaterial`] to a
/// static level or prop collider.
pub fn insert_static_material(
    entity: &mut EntityCommands,
    library: Option<&GameMaterialLibrary>,
    material: Option<usize>,
) {
    let props = match (library, material) {
        (Some(lib), Some(idx)) => material_physics_at(lib, idx),
        (Some(lib), None) => material_physics(Some(lib), "default"),
        _ => return,
    };
    entity.insert((
        BodyMaterial(props.material),
        Friction::new(props.friction).with_combine_rule(CoefficientCombine::GeometricMean),
        Restitution::new(props.restitution),
    ));
}

fn insert_body_material(
    entity: &mut EntityCommands,
    library: Option<&GameMaterialLibrary>,
    name: &str,
    dynamic: bool,
    awake: bool,
) {
    match library {
        Some(lib) => {
            let props = material_physics(Some(lib), name);
            entity.insert((
                BodyMaterial(props.material),
                Friction::new(props.friction).with_combine_rule(CoefficientCombine::GeometricMean),
                Restitution::new(props.restitution),
            ));
        }
        None => {
            entity.insert((BodyMaterial(None), UnresolvedMaterial(name.to_owned())));
        }
    }
    if dynamic {
        entity.insert((
            CollisionEventsEnabled,
            ImpactBody {
                next_time: 0.0,
                settle_grace: !awake,
            },
        ));
    }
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
    pub breakable: Option<BreakableSpawn>,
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
    /// The active level's `gamemtl.xr`, if loaded.
    pub materials: Option<&'a GameMaterialLibrary>,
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
fn spawn_joint(
    commands: &mut Commands,
    joint: &ShellJoint,
    root: Entity,
    parent: Entity,
    child: Entity,
    remove_child: bool,
) {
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
    let ent = if let Some(half) = joint.slide {
        let slider = PrismaticJoint::new(parent, child)
            .with_slider_axis(twist_axis())
            .with_local_anchor1(anchor)
            .with_local_basis1(basis1)
            .with_local_basis2(basis2)
            .with_limits(-half / 100.0, half / 100.0);
        commands.spawn((slider, part)).id()
    } else if turning == 0 {
        let fixed = FixedJoint::new(parent, child)
            .with_local_anchor1(anchor)
            .with_local_basis1(basis1)
            .with_local_basis2(basis2);
        commands.spawn((fixed, part)).id()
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
        commands.spawn((hinge, part)).id()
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
        commands.spawn((ball, part)).id()
    };
    if joint.break_force.is_some() || joint.break_torque.is_some() {
        commands.entity(ent).insert((
            JointForces::new(),
            BreakableJoint {
                root,
                parent,
                child,
                break_force: joint.break_force,
                break_torque: joint.break_torque,
                remove_child,
            },
        ));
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
        materials: None,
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
        breakable: None,
        pose,
        velocity,
    };
    let default_material = object
        .shell
        .as_deref()
        .and_then(|s| {
            s.bodies
                .iter()
                .find(|b| !b.material.is_empty())
                .map(|b| b.material.clone())
        })
        .unwrap_or_default();
    let physic_model = PhysicModel {
        parts: model.scene.parts.clone(),
        skeleton: Some(model.scene.skeleton.clone()),
        sets: model.scene.sets.clone(),
        bounds: model.scene.bounds,
        default_material,
        destroyable: None,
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
            let kind = body_kind(object, body.fixed);
            let mat_name = if body.material.is_empty() {
                model.default_material.as_str()
            } else {
                body.material.as_str()
            };
            let mut entity = commands.spawn((
                kind,
                Mass(body.mass),
                object.transform * placed(&bind[body.bone]),
                Visibility::default(),
                part(),
            ));
            insert_body_material(
                &mut entity,
                drawing.materials,
                mat_name,
                kind == RigidBody::Dynamic || object.breakable.is_some(),
                object.awake || object.velocity != Vec3::ZERO,
            );
            entity.insert(collider(&body.shapes));
            if !object.awake && kind == RigidBody::Dynamic {
                entity.insert(StartsAsleep);
            }
            if object.velocity != Vec3::ZERO {
                entity.insert(LinearVelocity(object.velocity));
            }
            entity.id()
        })
        .collect();
    if let Some(&first) = bodies.first() {
        for &body_ent in &bodies {
            commands.entity(body_ent).insert(PropRoot(first));
        }
        if object.simulate {
            commands.entity(first).insert((
                Loose {
                    bodies: bodies.clone(),
                },
                ShellOrigin(placed(&bind[shell.bodies[0].bone])),
            ));
        }
    }
    if let Some(&first) = bodies.first() {
        for joint in &shell.joints {
            // Between two bodies that stand still a joint does nothing, and Avian
            // can't have it: it keeps only moving bodies in its islands, and
            // panics at a joint with neither in one (an object that only stands
            // in the way, Jupiter has some, or two fixed bones).
            let moves =
                |body: usize| body_kind(object, shell.bodies[body].fixed) == RigidBody::Dynamic;
            if !moves(joint.parent) && !moves(joint.body) {
                continue;
            }
            spawn_joint(
                commands,
                joint,
                first,
                bodies[joint.parent],
                bodies[joint.body],
                shell.bodies[joint.body].remove_after_break,
            );
        }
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
    for (body_idx, body_def) in shell.bodies.iter().enumerate() {
        if body_def.remove_after_break {
            let removable: Vec<Entity> = shell
                .body_of_bone
                .iter()
                .enumerate()
                .filter_map(|(bone_idx, &of)| (of == Some(body_idx)).then_some(joints[bone_idx]))
                .collect();
            if !removable.is_empty() {
                commands
                    .entity(bodies[body_idx])
                    .insert(RemovableBodyBones(removable));
            }
        }
    }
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
    let mut made = bodies.clone();
    made.push(stays);
    if let Some(&first) = bodies.first() {
        commands.entity(first).insert(ScriptedPhysic {
            xray_pos: space::xray_position(object.transform.translation),
            root_transform: object.transform,
            matched_id: None,
            door_leaf,
            animated,
            lamp_lights,
            lamp_on: true,
            breakable_shell: shell.is_breakable(),
            broken: false,
            break_blocked: false,
            state_synced: false,
        });
        insert_damageable_prop(commands, first, model, object, bodies, made.clone());
    }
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
    let kind = body_kind(object, false);
    let mut body = commands.spawn((
        kind,
        Mass(if object.mass > 0.0 { object.mass } else { 10.0 }),
        object.transform,
        Visibility::default(),
        LevelPart,
        DespawnOnExit(AppState::Playing),
    ));
    insert_body_material(
        &mut body,
        drawing.materials,
        &model.default_material,
        kind == RigidBody::Dynamic || object.breakable.is_some(),
        object.awake || object.velocity != Vec3::ZERO,
    );
    body.insert(Collider::compound(vec![(
        centre,
        Quat::IDENTITY,
        Collider::cuboid(size.x, size.y, size.z),
    )]));
    if !object.awake && object.simulate {
        body.insert(StartsAsleep);
    }
    if object.velocity != Vec3::ZERO {
        body.insert(LinearVelocity(object.velocity));
    }
    let body = body.id();
    commands.entity(body).insert(PropRoot(body));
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
        breakable_shell: false,
        broken: false,
        break_blocked: false,
        state_synced: false,
    });
    let made = vec![body];
    insert_damageable_prop(commands, body, model, object, vec![body], made.clone());
    made
}

fn insert_damageable_prop(
    commands: &mut Commands,
    root: Entity,
    model: &PhysicModel,
    object: &PlacedPhysic,
    bodies: Vec<Entity>,
    all_entities: Vec<Entity>,
) {
    let lamp_health = object.lamp.as_ref().map(|l| l.health).filter(|&h| h > 0.0);
    if object.breakable.is_none() && model.destroyable.is_none() && lamp_health.is_none() {
        return;
    }
    let health = if let Some(brk) = object.breakable {
        brk.health.max(0.05)
    } else {
        lamp_health.unwrap_or(1.0)
    };
    commands.entity(root).insert((
        DamageableTarget,
        DamageableProp {
            health,
            destroyed: false,
            bodies,
            all_entities,
            breakable: object.breakable,
            destroyable: model.destroyable.clone(),
            lamp_damageable: lamp_health.is_some(),
        },
    ));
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

/// Resolves `gamemtl.xr` friction, restitution, and [`BodyMaterial`] for
/// runtime-spawned physics bodies on their first physics step.
fn resolve_body_materials(
    mut commands: Commands,
    materials: Res<PhysicsMaterials>,
    unresolved: Query<(Entity, &UnresolvedMaterial)>,
) {
    let Some(lib) = materials.0.as_deref() else {
        return;
    };
    for (entity, name) in &unresolved {
        let props = material_physics(Some(lib), &name.0);
        commands
            .entity(entity)
            .insert((
                BodyMaterial(props.material),
                Friction::new(props.friction).with_combine_rule(CoefficientCombine::GeometricMean),
                Restitution::new(props.restitution),
            ))
            .remove::<UnresolvedMaterial>();
    }
}

/// Emits `SGameMtlPair` impact sounds, particles, and surface marks when
/// dynamic physics bodies collide past threshold speed.
#[allow(clippy::too_many_arguments)]
fn physics_impacts(
    time: Res<Time>,
    materials: Res<PhysicsMaterials>,
    mut level_surfaces: Option<ResMut<LevelSurfaces>>,
    mut started: MessageReader<CollisionStart>,
    collisions: Collisions,
    colliders: Query<&ColliderOf>,
    kinds: Query<&RigidBody>,
    body_materials: Query<&BodyMaterial>,
    masses: Query<&Mass>,
    mut impact_bodies: Query<&mut ImpactBody>,
    mut sounds: MessageWriter<PlaySound>,
    mut particles: MessageWriter<PlayParticles>,
    mut wallmarks: MessageWriter<SpawnWallmark>,
    (prop_roots, damageables, mut prop_hits): (
        Query<&PropRoot>,
        Query<&DamageableProp>,
        MessageWriter<PropHit>,
    ),
) {
    let Some(lib) = materials.0.as_deref() else {
        started.clear();
        return;
    };
    let now = time.elapsed_secs_f64();
    for event in started.read() {
        let b1 = event
            .body1
            .or_else(|| colliders.get(event.collider1).ok().map(|of| of.body))
            .unwrap_or(event.collider1);
        let b2 = event
            .body2
            .or_else(|| colliders.get(event.collider2).ok().map(|of| of.body))
            .unwrap_or(event.collider2);
        // Process each dynamic-dynamic pair once, from the lower entity id.
        let dyn1 = kinds.get(b1) == Ok(&RigidBody::Dynamic);
        let dyn2 = kinds.get(b2) == Ok(&RigidBody::Dynamic);
        if !dyn1 && !dyn2 {
            continue;
        }
        if dyn1 && dyn2 && b1 > b2 {
            continue;
        }
        let primary = if dyn1 { b1 } else { b2 };
        if let Ok(mut impact) = impact_bodies.get_mut(primary) {
            if impact.settle_grace {
                impact.settle_grace = false;
                if now < 0.2 {
                    impact.next_time = now + 0.15;
                    continue;
                }
            }
            if now < impact.next_time {
                continue;
            }
        }
        let Some(pair) = collisions.get(event.collider1, event.collider2) else {
            continue;
        };
        let mut normal_speed = 0.0f32;
        let mut contact_pt: Option<Vec3> = None;
        let mut contact_normal = Vec3::Y;
        for manifold in &pair.manifolds {
            for pt in &manifold.points {
                let approach = (-pt.normal_speed).max(0.0);
                if approach >= normal_speed {
                    normal_speed = approach;
                    contact_pt = Some(pt.point);
                    contact_normal = manifold.normal;
                }
            }
        }
        // Fallback when pre-solve normal_speed was 0 (e.g. step-spawned overlap):
        // derive effective delta-v from normal impulse and reduced mass.
        let inv_m1 = if dyn1 {
            masses.get(b1).map_or(0.1, |m| 1.0 / m.0.max(0.05))
        } else {
            0.0
        };
        let inv_m2 = if dyn2 {
            masses.get(b2).map_or(0.1, |m| 1.0 / m.0.max(0.05))
        } else {
            0.0
        };
        let impulse_speed = pair.total_normal_impulse_magnitude() * (inv_m1 + inv_m2);
        normal_speed = normal_speed.max(impulse_speed);
        let Some(point) = contact_pt.or_else(|| pair.find_deepest_contact().map(|c| c.point))
        else {
            continue;
        };
        let mut resolve_mtl = |collider: Entity, body: Entity, is_dyn: bool| -> Option<usize> {
            if let Ok(bm) = body_materials
                .get(collider)
                .or_else(|_| body_materials.get(body))
                && bm.0.is_some()
            {
                return bm.0;
            }
            if !is_dyn
                && let Some(surfaces) = level_surfaces.as_deref_mut()
                && let Some(hit) = surfaces
                    .surfaces()
                    .find_material_at(space::unreal_position(point), 12.0)
                && hit.material.is_some()
            {
                return hit.material;
            }
            lib.index_of(if is_dyn { "default_object" } else { "default" })
        };
        let mtl1 = resolve_mtl(event.collider1, b1, dyn1);
        let mtl2 = resolve_mtl(event.collider2, b2, dyn2);
        let Some(effect) = collision_impact(lib, mtl1, mtl2, normal_speed) else {
            continue;
        };
        if let Ok(mut impact) = impact_bodies.get_mut(primary) {
            impact.next_time = now + 0.12;
        }
        let outward = if !dyn1 {
            contact_normal
        } else if !dyn2 {
            -contact_normal
        } else {
            contact_normal
        }
        .normalize_or_zero();
        if normal_speed >= 3.0 {
            let impulse_ns = pair.total_normal_impulse_magnitude();
            let m1 = masses.get(b1).map_or(10.0, |m| m.0);
            let m2 = masses.get(b2).map_or(10.0, |m| m.0);
            for (target_b, other_m, other_dyn) in [(b1, m2, dyn2), (b2, m1, dyn1)] {
                let Ok(PropRoot(root)) = prop_roots.get(target_b) else {
                    continue;
                };
                let Ok(dmg_prop) = damageables.get(*root) else {
                    continue;
                };
                if dmg_prop.destroyed {
                    continue;
                }
                if let Some(brk) = dmg_prop.breakable {
                    if other_dyn && impulse_ns * 100.0 >= brk.config.collision_break_threshold {
                        prop_hits.write(PropHit {
                            body: *root,
                            point,
                            hit: Hit {
                                kind: HitType::Strike,
                                power: 10.0,
                                impulse: impulse_ns * 100.0,
                                direction: space::to_xray_direction(-outward),
                                ..Hit::default()
                            },
                        });
                    }
                } else if let Some(dest) = &dmg_prop.destroyable
                    && dest.collision_damage_factor > 0.0
                {
                    let eff_mass = if other_dyn {
                        other_m
                    } else {
                        masses.get(target_b).map_or(10.0, |m| m.0)
                    };
                    let raw = (normal_speed - 3.0) * eff_mass * dest.collision_damage_factor;
                    if raw >= 0.05 {
                        prop_hits.write(PropHit {
                            body: *root,
                            point,
                            hit: Hit {
                                kind: HitType::Strike,
                                power: raw / dest.strike_immunity.max(0.1),
                                impulse: impulse_ns * 100.0,
                                direction: space::to_xray_direction(-outward),
                                ..Hit::default()
                            },
                        });
                    }
                }
            }
        }
        if let Some(sound) = effect.sound {
            sounds.write(PlaySound {
                sound,
                at: Some(point),
                volume: effect.volume,
                pitch: 1.0,
                looped: false,
                parent: None,
                distances: None,
            });
        }
        if let Some(fx) = effect.particles {
            let where_at = if outward == Vec3::ZERO {
                Transform::from_translation(point)
            } else {
                let up = if outward.y.abs() > 0.999 {
                    Vec3::Z
                } else {
                    Vec3::Y
                };
                Transform::from_translation(point).looking_to(outward, up)
            };
            particles.write(PlayParticles::at(&fx, where_at));
        }
        if let Some(mark) = effect.mark
            && (!dyn1 || !dyn2)
            && outward != Vec3::ZERO
        {
            wallmarks.write(SpawnWallmark(Wallmark {
                texture: mark,
                point: space::xray_position(point),
                normal: space::to_xray_direction(outward),
                size: 0.18,
            }));
        }
        trace!("Noolith: physics impact at {point} ({normal_speed:.2} m/s)");
    }
}

/// Snaps breakable joints whose constraint reaction force or torque exceeds the
/// model's `break_force` / `break_torque` (`CPHJoint::Breakable`).
#[allow(clippy::too_many_arguments)]
fn break_joints(
    mut commands: Commands,
    materials: Res<PhysicsMaterials>,
    scripts: Option<NonSend<Scripts>>,
    joints: Query<(Entity, &BreakableJoint, &JointForces)>,
    mut scripted: Query<&mut ScriptedPhysic>,
    body_materials: Query<&BodyMaterial>,
    places: Query<&GlobalTransform>,
    removable_bones: Query<&RemovableBodyBones>,
    mut transforms: Query<&mut Transform>,
    mut sounds: MessageWriter<PlaySound>,
    mut particles: MessageWriter<PlayParticles>,
) {
    for (joint_entity, bj, forces) in &joints {
        if scripted.get(bj.root).is_ok_and(|sp| sp.break_blocked) {
            continue;
        }
        let over_force = bj
            .break_force
            .is_some_and(|limit| forces.force().length() > limit);
        let over_torque = bj
            .break_torque
            .is_some_and(|limit| forces.torque().length() > limit);
        if !over_force && !over_torque {
            continue;
        }
        commands.entity(joint_entity).despawn();
        commands.queue_silenced(WakeBody(bj.parent));
        commands.queue_silenced(WakeBody(bj.child));
        if bj.remove_child {
            commands.entity(bj.child).remove::<Collider>().insert((
                RigidBody::Static,
                LinearVelocity::ZERO,
                AngularVelocity::ZERO,
            ));
            if let Ok(bones) = removable_bones.get(bj.child) {
                for &bone_ent in &bones.0 {
                    if let Ok(mut tf) = transforms.get_mut(bone_ent) {
                        tf.scale = Vec3::splat(1e-5);
                    }
                }
            }
        }
        if let Ok(mut sp) = scripted.get_mut(bj.root) {
            sp.broken = true;
            if let Some(id) = sp.matched_id.filter(|&id| id != 0xFFFF)
                && let Some(scripts) = scripts.as_deref()
            {
                scripts
                    .engine
                    .core()
                    .set_world_physics_break_state(id, sp.breakable_shell, true);
            }
            for &light_ent in &sp.lamp_lights {
                commands.entity(light_ent).insert(lamps::LampSwitchedOff);
            }
        }
        if let Some(lib) = materials.0.as_deref()
            && let Ok(place) = places.get(bj.child)
        {
            let at = place.translation();
            let mtl = body_materials.get(bj.child).ok().and_then(|bm| bm.0);
            let (snd, pfx) = breaking_effects(lib, mtl);
            if let Some(sound) = snd {
                sounds.write(PlaySound::at(&sound, at));
            }
            if let Some(fx) = pfx {
                particles.write(PlayParticles::at(&fx, Transform::from_translation(at)));
            }
        }
        debug!("Noolith: broke physics joint {joint_entity}");
    }
}

/// Applies weapon, blast, and collision hits to `O_BRKBL` breakable panes,
/// `CPHDestroyable` crates, and damageable `CHangingLamp` fixtures.
#[allow(clippy::too_many_arguments)]
fn handle_prop_hits(
    mut commands: Commands,
    mut hits: MessageReader<PropHit>,
    materials: Res<PhysicsMaterials>,
    mut debris_physics: ResMut<DebrisPhysics>,
    scripts: Option<NonSend<Scripts>>,
    choice: Option<Res<LevelChoice>>,
    shell: Option<Res<crate::shell::Shell>>,
    rendering: Option<Res<Rendering>>,
    mut runtime_models: Option<ResMut<RuntimeModels>>,
    mut model_assets: Option<ModelAssets>,
    prop_roots: Query<&PropRoot>,
    mut damageables: Query<&mut DamageableProp>,
    mut scripted: Query<&mut ScriptedPhysic>,
    body_materials: Query<&BodyMaterial>,
    places: Query<&GlobalTransform>,
    (mut sounds, mut particles): (MessageWriter<PlaySound>, MessageWriter<PlayParticles>),
) {
    for event in hits.read() {
        let root = prop_roots.get(event.body).map_or(event.body, |r| r.0);
        let Ok(mut prop) = damageables.get_mut(root) else {
            continue;
        };
        if prop.destroyed {
            continue;
        }
        let damage = if let Some(brk) = prop.breakable {
            if event.hit.kind == HitType::Explosion || event.hit.kind == HitType::Strike {
                prop.health.max(1.0)
            } else if event.hit.power >= brk.config.hit_break_threshold {
                event.hit.power * brk.config.immunity_factor.max(0.1)
            } else {
                0.0
            }
        } else if let Some(dest) = &prop.destroyable {
            let mult = match event.hit.kind {
                HitType::FireWound => dest.fire_wound_immunity,
                HitType::Explosion => dest.explosion_immunity,
                HitType::Strike | HitType::Wound => dest.strike_immunity,
                _ => 0.1,
            };
            event.hit.power * mult
        } else if prop.lamp_damageable {
            event.hit.power
        } else {
            0.0
        };
        if damage <= 0.0 {
            continue;
        }
        prop.health -= damage;
        let broken_now = prop.health <= 0.0;
        let who_u16 = u16::try_from(event.hit.who).unwrap_or(0xFFFF);
        if let Ok(mut sp) = scripted.get_mut(root) {
            if let Some(id) = sp.matched_id.filter(|&id| id != 0xFFFF)
                && let Some(scripts) = scripts.as_deref()
            {
                scripts.engine.core().damage_world_object(
                    id,
                    damage,
                    event.hit.direction,
                    who_u16,
                    broken_now,
                );
            }
            if broken_now && prop.lamp_damageable {
                sp.lamp_on = false;
                for &light_ent in &sp.lamp_lights {
                    commands.entity(light_ent).insert(lamps::LampSwitchedOff);
                }
            }
        }
        if !broken_now {
            continue;
        }
        prop.destroyed = true;
        let push_dir = space::xray_direction(event.hit.direction).normalize_or_zero();

        if let Some(brk) = prop.breakable {
            let mtl = prop
                .bodies
                .first()
                .and_then(|&b| body_materials.get(b).ok())
                .and_then(|bm| bm.0);
            if let Some(lib) = materials.0.as_deref() {
                let (snd, pfx) = breaking_effects(lib, mtl);
                if let Some(sound) = snd {
                    sounds.write(PlaySound::at(&sound, event.point));
                }
                if let Some(fx) = pfx {
                    particles.write(PlayParticles::at(
                        &fx,
                        Transform::from_translation(event.point),
                    ));
                }
            }
            for (idx, &body_ent) in prop.bodies.iter().enumerate() {
                let shard_pos = places
                    .get(body_ent)
                    .map_or(event.point, GlobalTransform::translation);
                let radial = (shard_pos - event.point).try_normalize().unwrap_or(Vec3::Y);
                let spin_sign = if idx % 2 == 0 { 1.0 } else { -1.0 };
                let vel = push_dir * 2.2 + radial * 1.4 + Vec3::Y * 0.4;
                commands.entity(body_ent).remove::<StartsAsleep>().insert((
                    RigidBody::Dynamic,
                    LinearVelocity(vel),
                    AngularVelocity(Vec3::new(1.8 * spin_sign, 0.9, -1.5 * spin_sign)),
                ));
                commands.queue_silenced(WakeBody(body_ent));
            }
            commands
                .entity(root)
                .remove::<DamageableTarget>()
                .insert(DebrisTimer {
                    remaining_s: brk.config.remove_time,
                    entities: prop.all_entities.clone(),
                });
            debug!("Noolith: shattered breakable object {root}");
        } else if let Some(dest) = prop.destroyable.clone() {
            let origin = places
                .get(root)
                .map_or(event.point, GlobalTransform::translation);
            let root_rot = places
                .get(root)
                .map_or(Quat::IDENTITY, |gt| gt.to_scale_rotation_translation().1);
            let mtl = body_materials.get(root).ok().and_then(|bm| bm.0);
            let fallback = materials.0.as_deref().map(|lib| breaking_effects(lib, mtl));
            if let Some(sound) = dest
                .break_sound
                .clone()
                .or_else(|| fallback.as_ref().and_then(|(s, _)| s.clone()))
            {
                sounds.write(PlaySound::at(&sound, origin));
            }
            if let Some(fx) = dest
                .destroy_particles
                .clone()
                .or_else(|| fallback.and_then(|(_, p)| p))
            {
                particles.write(PlayParticles::at(&fx, Transform::from_translation(origin)));
            }
            for &ent in &prop.all_entities {
                commands.entity(ent).try_despawn();
            }
            if !dest.parts.is_empty()
                && let (Some(choice), Some(shell_res), Some(rendering_res), Some(lib), Some(assets)) = (
                    choice.as_deref(),
                    shell.as_deref(),
                    rendering.as_deref(),
                    runtime_models.as_deref_mut(),
                    model_assets.as_mut(),
                )
            {
                let phys_lib = debris_physics
                    .0
                    .get_or_insert_with(|| PhysicsLibrary::read(&choice.game_dir).map(Arc::new))
                    .clone();
                let draw_cfg = level::draw_settings(shell_res, *rendering_res);
                let mut spawned_debris = Vec::new();
                for (idx, part_visual) in dest.parts.iter().enumerate() {
                    let Some(rm) = lib.get(&choice.game_dir, part_visual, "debris part", assets)
                    else {
                        continue;
                    };
                    let part_shell = phys_lib
                        .as_deref()
                        .and_then(|pl| pl.find(part_visual))
                        .and_then(|bones| {
                            Shell::of_model(
                                &rm.scene.skeleton,
                                Some(bones),
                                &ShellSettings::default(),
                                rm.scene.bounds,
                            )
                        });
                    let angle =
                        (idx as f32 / dest.parts.len().max(1) as f32) * std::f32::consts::TAU;
                    let spread = Vec3::new(angle.cos() * 1.6, 1.8, angle.sin() * 1.6);
                    let vel = spread + push_dir * 1.5;
                    let mut runtime_drawing = RuntimeDrawing {
                        settings: &draw_cfg,
                        shell: shell_res,
                        assets,
                    };
                    let ents = spawn_runtime(
                        &mut commands,
                        &rm,
                        part_shell,
                        1.5,
                        Transform {
                            translation: origin + Vec3::Y * 0.08,
                            rotation: root_rot,
                            scale: Vec3::ONE,
                        },
                        None,
                        vel,
                        &mut runtime_drawing,
                    );
                    spawned_debris.extend(ents);
                }
                if let Some(&first_debris) = spawned_debris.first() {
                    commands.entity(first_debris).insert(DebrisTimer {
                        remaining_s: dest.autoremove_time,
                        entities: spawned_debris,
                    });
                }
            }
            debug!(
                "Noolith: destroyed prop {root} into {} parts",
                dest.parts.len()
            );
        } else if prop.lamp_damageable {
            let mtl = body_materials.get(root).ok().and_then(|bm| bm.0);
            if let Some(lib) = materials.0.as_deref() {
                let (snd, pfx) = breaking_effects(lib, mtl);
                if let Some(sound) = snd {
                    sounds.write(PlaySound::at(&sound, event.point));
                }
                if let Some(fx) = pfx {
                    particles.write(PlayParticles::at(
                        &fx,
                        Transform::from_translation(event.point),
                    ));
                }
            }
            commands.entity(root).remove::<DamageableTarget>();
            debug!("Noolith: extinguished damaged lamp {root}");
        }
    }
}

fn despawn_debris(
    mut commands: Commands,
    time: Res<Time>,
    mut timers: Query<(Entity, &mut DebrisTimer)>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    for (holder, mut timer) in &mut timers {
        timer.remaining_s -= dt;
        if timer.remaining_s <= 0.0 {
            for &ent in &timer.entities {
                commands.entity(ent).try_despawn();
            }
            commands.entity(holder).try_despawn();
        }
    }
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

        sp.break_blocked = sync.break_blocked;
        if !sp.state_synced {
            scripts.engine.core().set_world_physics_break_state(
                sync.id,
                sp.breakable_shell,
                sp.broken,
            );
            sp.state_synced = true;
        }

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
        let lib = app
            .world()
            .get_resource::<PhysicsMaterials>()
            .and_then(|res| res.0.clone());
        let drawing = Drawing {
            meshes: &[],
            looks: &[],
            bindposes: Some(&bindposes),
            materials: lib.as_deref(),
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
            default_material: String::new(),
            destroyable: None,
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
            breakable: None,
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
                    material: String::new(),
                    mass: 0.1,
                    fixed: true,
                    remove_after_break: false,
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
                    material: String::new(),
                    mass: 30.0,
                    fixed: false,
                    remove_after_break: false,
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
            default_material: String::new(),
            destroyable: None,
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

    fn test_material_library() -> Arc<GameMaterialLibrary> {
        use noolith_data::game_materials::GameMaterial;
        let chunk = |id: u32, data: &[u8]| {
            let mut out = id.to_le_bytes().to_vec();
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(data);
            out
        };
        let mtl = |idx: u32, id: u32, name: &str, flags: u32, fric: f32, bounce: f32| {
            let main = [&id.to_le_bytes()[..], name.as_bytes(), &[0]].concat();
            let phys: Vec<u8> = [fric, 1.0, 1.0, 0.0, bounce]
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect();
            chunk(
                idx,
                &[
                    chunk(0x1000, &main),
                    chunk(0x1001, &flags.to_le_bytes()),
                    chunk(0x1002, &phys),
                ]
                .concat(),
            )
        };
        let mtls = [
            mtl(0, 1, "default", 0, 1.0, 0.0),
            mtl(1, 2, "materials\\ice", 0, 0.02, 0.0),
            mtl(
                2,
                3,
                "materials\\rubber",
                GameMaterial::BOUNCEABLE,
                2.0,
                0.85,
            ),
            mtl(3, 4, "objects\\dead_body", 0, 1.5, 0.0),
        ]
        .concat();
        let pair_head = |a: u32, b: u32| -> Vec<u8> {
            [a, b, 0, u32::MAX, 0]
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect()
        };
        let pair = chunk(
            0,
            &[
                chunk(0x1000, &pair_head(3, 1)),
                chunk(0x1005, b"material\\rubber\\bounce_1\0\0\0"),
            ]
            .concat(),
        );
        let bytes = [chunk(0x1002, &mtls), chunk(0x1003, &pair)].concat();
        let mut lib = GameMaterialLibrary::default();
        lib.load(&bytes).unwrap();
        Arc::new(lib)
    }

    #[test]
    fn bounceable_materials_rebound_and_emit_impact_sounds() {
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
        let lib = test_material_library();
        app.insert_resource(PhysicsMaterials(Some(lib.clone())));
        {
            let mut commands = app.world_mut().commands();
            let mut floor = commands.spawn((
                RigidBody::Static,
                Collider::cuboid(40.0, 1.0, 40.0),
                Transform::from_xyz(0.0, -0.5, 0.0),
            ));
            insert_static_material(&mut floor, Some(&lib), lib.index_of("default"));
        }
        app.world_mut().flush();
        app.finish();
        app.cleanup();

        let mut bouncy = crate_model();
        bouncy.default_material = "materials/rubber".to_owned();
        let mut dull = crate_model();
        dull.default_material = "objects/dead_body".to_owned();
        put(
            &mut app,
            &bouncy,
            &object(Vec3::new(-2.0, 3.0, 0.0), None, true),
        );
        put(
            &mut app,
            &dull,
            &object(Vec3::new(2.0, 3.0, 0.0), None, true),
        );

        let mut peak_after_hit_bouncy = 0.0f32;
        let mut peak_after_hit_dull = 0.0f32;
        let mut hit_bouncy = false;
        let mut hit_dull = false;
        let mut sound_count = 0usize;
        for _ in 0..90 {
            app.update();
            let mut q = app.world_mut().query::<(&RigidBody, &Transform)>();
            for (rb, tf) in q.iter(app.world()) {
                if *rb != RigidBody::Dynamic {
                    continue;
                }
                if tf.translation.x < 0.0 {
                    if tf.translation.y < 0.35 {
                        hit_bouncy = true;
                    } else if hit_bouncy {
                        peak_after_hit_bouncy = peak_after_hit_bouncy.max(tf.translation.y);
                    }
                } else if tf.translation.y < 0.35 {
                    hit_dull = true;
                } else if hit_dull {
                    peak_after_hit_dull = peak_after_hit_dull.max(tf.translation.y);
                }
            }
            if let Some(mut msgs) = app.world_mut().get_resource_mut::<Messages<PlaySound>>() {
                for msg in msgs.drain() {
                    if msg.sound == "material\\rubber\\bounce_1" {
                        sound_count += 1;
                    }
                }
            }
        }
        assert!(
            peak_after_hit_bouncy > peak_after_hit_dull + 0.35,
            "bouncy peak {peak_after_hit_bouncy} vs dull peak {peak_after_hit_dull}"
        );
        assert!(sound_count >= 1, "expected impact sound, got {sound_count}");
    }

    #[test]
    fn low_friction_materials_slide_farther_than_high_friction() {
        let slide_distance = |material: &str| -> f32 {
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
            let lib = test_material_library();
            app.insert_resource(PhysicsMaterials(Some(lib.clone())));
            {
                let mut commands = app.world_mut().commands();
                let mut floor = commands.spawn((
                    RigidBody::Static,
                    Collider::cuboid(100.0, 1.0, 40.0),
                    Transform::from_xyz(0.0, -0.5, 0.0),
                ));
                insert_static_material(&mut floor, Some(&lib), lib.index_of(material));
            }
            app.world_mut().flush();
            app.finish();
            app.cleanup();

            let mut box_model = crate_model();
            box_model.default_material = material.to_owned();
            let mut placed = object(Vec3::new(0.0, 0.21, 0.0), None, true);
            placed.velocity = Vec3::new(6.0, 0.0, 0.0);
            put(&mut app, &box_model, &placed);
            run(&mut app, 1.5);
            moving(&mut app)[0].x
        };
        let ice_x = slide_distance("materials/ice");
        let rubber_x = slide_distance("materials/rubber");
        assert!(
            ice_x > rubber_x + 2.0,
            "ice slid {ice_x} m vs rubber {rubber_x} m"
        );
    }

    #[test]
    fn breakable_joints_snap_under_load_unless_blocked() {
        let run_case = |blocked: bool| -> f32 {
            let mut app = world();
            let (model, mut shell) = door();
            // 30 kg leaf (~294 N under gravity) exceeds a 40 N hinge threshold.
            shell.joints[0].break_force = Some(40.0);
            let hinge = Vec3::new(0.0, 2.2, 0.0);
            put(&mut app, &model, &object(hinge, Some(shell), true));
            if blocked {
                let mut q = app.world_mut().query::<&mut ScriptedPhysic>();
                for mut sp in q.iter_mut(app.world_mut()) {
                    sp.break_blocked = true;
                }
            }
            run(&mut app, 1.5);
            moving(&mut app)[0].y
        };
        let blocked_y = run_case(true);
        let snapped_y = run_case(false);
        assert!(
            (blocked_y - 2.2).abs() < 0.05,
            "blocked joint should hold at ~2.2 m, got {blocked_y}"
        );
        assert!(
            snapped_y < 1.3,
            "snapped leaf should fall to floor, got {snapped_y}"
        );
    }

    #[test]
    fn breakable_pane_shatters_into_dynamic_shards_and_despawns() {
        use noolith_game::physics::BreakableConfig;

        let mut app = world();
        let bone = |name: &str, parent: i32, z: f32| MeshBone {
            name: name.to_owned(),
            parent,
            position: [0.0, 0.0, z],
            rotation: [0.0, 0.0, 0.0, 1.0],
        };
        let skeleton = Skeleton::of(&[bone("root", -1, 0.0), bone("shard", 0, 30.0)]);
        let shard_shape = vec![BodyShape::Box {
            at: Key::IDENTITY,
            half: [2.0, 15.0, 15.0],
        }];
        let shell = Shell {
            bodies: vec![
                ShellBody {
                    bone: 0,
                    shapes: shard_shape.clone(),
                    material: "objects/glass".to_owned(),
                    mass: 1.0,
                    fixed: false,
                    remove_after_break: false,
                },
                ShellBody {
                    bone: 1,
                    shapes: shard_shape,
                    material: "objects/glass".to_owned(),
                    mass: 1.0,
                    fixed: false,
                    remove_after_break: false,
                },
            ],
            joints: Vec::new(),
            body_of_bone: vec![Some(0), Some(1)],
        };
        let model = PhysicModel {
            parts: Vec::new(),
            skeleton: Some(Arc::new(skeleton)),
            sets: Vec::new(),
            bounds: ([-2.0, -15.0, -15.0], [2.0, 15.0, 45.0]),
            default_material: "objects/glass".to_owned(),
            destroyable: None,
        };
        let mut placed = object(Vec3::new(0.0, 2.0, 0.0), Some(shell), false);
        placed.simulate = false;
        placed.breakable = Some(BreakableSpawn {
            health: 1.0,
            config: BreakableConfig {
                remove_time: 1.0,
                ..BreakableConfig::default()
            },
        });
        put(&mut app, &model, &placed);
        run(&mut app, 0.2);
        // Intact: shards remain static in the window frame.
        assert!(moving(&mut app).is_empty());

        let target = app
            .world_mut()
            .query_filtered::<Entity, With<DamageableTarget>>()
            .single(app.world())
            .expect("breakable target");
        app.world_mut().write_message(PropHit {
            body: target,
            point: Vec3::new(0.0, 2.0, 0.0),
            hit: Hit {
                kind: HitType::FireWound,
                power: 1.0,
                impulse: 50.0,
                direction: [0.0, 0.0, 1.0],
                ..Hit::default()
            },
        });
        run(&mut app, 0.5);
        let shards = moving(&mut app);
        assert_eq!(shards.len(), 2, "both shards should become dynamic");
        assert!(shards[0].y < 1.8, "shards should fall: {shards:?}");

        // After `remove_time` (1.0 s total), shattered shards despawn.
        run(&mut app, 0.8);
        assert!(
            moving(&mut app).is_empty(),
            "shards should despawn after remove_time"
        );
    }
}
