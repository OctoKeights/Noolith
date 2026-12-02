//! 6-DOF rigid-body physics on Monorok's clean-room Safe Rust [`JoltWorld`]:
//! static level `TriMesh` cells and blocking prop boxes (`gamemtl.xr` friction
//! and `BOUNCEABLE`-gated restitution), multi-body skeletal `Shell`s
//! (`CompoundCollider`, `Fixed`/`Spherical`/`Revolute`/`Prismatic` joints,
//! breakable joint thresholds), swinging `CHangingLamp` punctual/spot lights,
//! `O_BRKBL` breakable panes, `CPHDestroyable` crates, and `SGameMtlPair`
//! collision impact sounds/particles/wallmarks. Port of `NoolithPhysics.cpp`
//! (on `unreal-last`) and `physics.rs` (on `bevy-last`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use monorok::EngineContext;
use monorok::core::{JobPool, Mat4, Quat, Vec3};
use monorok::ecs::{Entity, Renderable, Transform};
use monorok::physics::{
    Aabb, BodyHandle, ColliderShape, CollisionEvent, CollisionLayers, CompoundSubShape,
    JointConstraint, JoltWorld, LockedAxes, RayHit, RigidBodyDesc, SpatialQueryFilter,
};
use noolith_data::game::combat::{Hit, HitType};
use noolith_data::game_materials::GameMaterialLibrary;
use noolith_data::level::LevelLight;
use noolith_game::animation::{AnimSet, Animator, Key, Skeleton};
use noolith_game::lamps::{Lamp, LampSettings};
use noolith_game::physics::{
    AxisMotion, BodyShape, DestroyableConfig, HangingLampState, PhysicsLibrary, Shell, ShellJoint,
    ShellSettings, bind_pose, breaking_effects, collision_impact, lamp as lamp_flags,
    material_physics, material_physics_at, posed, relative,
};
use noolith_game::spawn::BreakableSpawn;

use crate::lamps::LevelLamp;
use crate::materials::DrawSettings;
use crate::models::{self, RuntimeModel, RuntimeModels, SkinnedPart, bone_transform};
use crate::scene::{Look, PhysicModel, PlacedPhysic, Skin, StaticColliderShape};
use crate::scripts::Scripts;
use crate::space;

/// Collision layer bit for static world geometry and blocking prop boxes.
pub const LAYER_WORLD: u32 = 1 << 0;
/// Collision layer bit for standalone single-body dynamic props and items.
pub const LAYER_SINGLE_PROP: u32 = 1 << 1;

/// Tiny non-zero inverse mass keeping kinematic capsules, scripted doors, and
/// parked bodies inside `moving_broadphase` so updating them never dirties or
/// rebuilds the static `TriMesh` `non_moving_broadphase`.
pub const KINEMATIC_INV_MASS: f32 = 1e-6;
pub const ALL_LOCKED_AXES: LockedAxes =
    LockedAxes(LockedAxes::TRANSLATION_LOCKED.0 | LockedAxes::ROTATION_LOCKED.0);

/// Packs a [`BodyHandle`] (`GenerationId`) losslessly into a `u64`.
#[must_use]
pub const fn pack_body_handle(handle: BodyHandle) -> u64 {
    ((handle.generation as u64) << 32) | (handle.index as u64)
}

/// Unpacks a `u64` created by [`pack_body_handle`] back into a [`BodyHandle`].
#[must_use]
pub const fn unpack_body_handle(raw: u64) -> BodyHandle {
    BodyHandle {
        index: raw as u32,
        generation: (raw >> 32) as u32,
    }
}

/// Assigns a self-excluding collision layer group to a multi-body articulated
/// `Shell` so adjacent constrained bones never fight each other while still
/// colliding with the world, single props, and other articulated groups.
#[must_use]
pub const fn shell_collision_layers(shell_group: usize) -> CollisionLayers {
    let bit = 1u32 << (2 + (shell_group % 28));
    CollisionLayers::new(bit, !bit)
}

/// Shortest-arc unit quaternion rotating `from` onto `to`.
#[must_use]
pub fn quat_from_rotation_arc(from: Vec3, to: Vec3) -> Quat {
    let f = from.normalize_or_zero();
    let t = to.normalize_or_zero();
    if f == Vec3::ZERO || t == Vec3::ZERO {
        return Quat::IDENTITY;
    }
    let dot = f.dot(t);
    if dot >= 0.999_99 {
        return Quat::IDENTITY;
    }
    if dot <= -0.999_99 {
        let ortho = if f.x.abs() < 0.9 {
            Vec3::X.cross(f).normalize_or_zero()
        } else {
            Vec3::Y.cross(f).normalize_or_zero()
        };
        return Quat::new(ortho.x, ortho.y, ortho.z, 0.0).normalize();
    }
    let c = f.cross(t);
    let s = ((1.0 + dot) * 2.0).sqrt();
    Quat::new(c.x / s, c.y / s, c.z / s, 0.5 * s).normalize()
}

/// Weapon, explosion, or anomaly hit delivered to a physics body.
#[derive(Clone, Debug)]
pub struct PropHit {
    pub body: BodyHandle,
    pub point: Vec3,
    pub hit: Hit,
}

/// Sound event emitted by physics impacts or breaking props (`sound.rs`).
#[derive(Clone, Debug)]
pub struct PhysicsSoundEvent {
    pub sound: String,
    pub position: Vec3,
    pub volume: f32,
}

/// Particle event emitted by physics impacts or breaking props (`particles/`).
#[derive(Clone, Debug)]
pub struct PhysicsParticleEvent {
    pub name: String,
    pub transform: Transform,
}

/// Surface decal event emitted by high-speed impacts (`bullets.rs`).
#[derive(Clone, Debug)]
pub struct PhysicsWallmarkEvent {
    pub mark: String,
    pub point: Vec3,
    pub normal: Vec3,
    pub size: f32,
}

#[derive(Clone, Debug)]
struct AttachedLamp {
    light_entity: Entity,
    body_index: usize,
    local_in_body: Transform,
}

#[derive(Clone, Debug)]
struct RigidVisual {
    render_entity: Entity,
    body: BodyHandle,
    local_offset: Transform,
}

struct SkinnedShellVisual {
    bodies: Vec<BodyHandle>,
    last_poses: Vec<(Vec3, Quat)>,
    body_of_bone: Vec<Option<usize>>,
    bone_local_in_body: Vec<Transform>,
    stay_world: Vec<Transform>,
    removed_bones: Vec<bool>,
    inverse_bindposes: Arc<Vec<Mat4>>,
    parts: Vec<SkinnedPart>,
    attached_lamps: Vec<AttachedLamp>,
    force_dirty: bool,
}

#[derive(Clone, Copy, Debug)]
struct BreakableJointEntry {
    prop_index: usize,
    parent: BodyHandle,
    child: BodyHandle,
    child_body_index: usize,
    anchor_a: Vec3,
    anchor_b: Vec3,
    break_force: Option<f32>,
    break_torque: Option<f32>,
    remove_child: bool,
    snapped: bool,
}

struct DamageablePropEntry {
    health: f32,
    destroyed: bool,
    bodies: Vec<BodyHandle>,
    render_entities: Vec<Entity>,
    light_entities: Vec<Entity>,
    skinned_index: Option<usize>,
    breakable: Option<BreakableSpawn>,
    destroyable: Option<Arc<DestroyableConfig>>,
    lamp_damageable: bool,
}

struct DebrisEntry {
    remaining_s: f32,
    bodies: Vec<BodyHandle>,
    entities: Vec<Entity>,
}

/// Hinged or sliding leaf body of a scripted door (`ph_door`).
#[derive(Clone, Debug)]
struct DoorLeaf {
    body: BodyHandle,
    joint: ShellJoint,
    parent_bind: Key,
    child_bind: Key,
}

/// Animated skeleton + colliders of a scripted physics prop (`bind_door_labx8`, `ph_button`).
struct AnimatedPhysic {
    skeleton: Arc<Skeleton>,
    sets: Vec<Arc<AnimSet>>,
    animator: Animator,
    bodies: Vec<(usize, BodyHandle)>,
    child_bones: Vec<(usize, usize)>,
    stay_bones: Vec<usize>,
    last_cycle: String,
}

/// Links a spawned `PlacedPhysic` prop to its online `WorldObjectState` in `noolith-script`.
struct ScriptedPhysicEntry {
    xray_pos: [f32; 3],
    root_transform: Transform,
    root_body: Option<BodyHandle>,
    rigid_entities: Vec<(Entity, Transform)>,
    matched_id: Option<u16>,
    door_leaf: Option<DoorLeaf>,
    animated: Option<AnimatedPhysic>,
    skinned_index: Option<usize>,
    lamp_lights: Vec<Entity>,
    lamp_on: bool,
    breakable_shell: bool,
    broken: bool,
    break_blocked: bool,
    state_synced: bool,
}

struct PendingWorldDamage {
    prop_index: usize,
    damage: f32,
    direction: [f32; 3],
    who_id: u16,
    broken_now: bool,
}

/// Identifiers returned when spawning one [`PlacedPhysic`] prop or lying item.
#[derive(Clone, Debug, Default)]
pub struct SpawnedPhysicProp {
    pub bodies: Vec<BodyHandle>,
    pub render_entities: Vec<Entity>,
    pub light_entities: Vec<Entity>,
    pub prop_index: Option<usize>,
}

/// Complete Jolt 6-DOF simulation world and visual synchronization state for an
/// active level.
pub struct LevelPhysics {
    pub jolt: JoltWorld,
    pub material_library: Option<Arc<GameMaterialLibrary>>,
    body_materials: HashMap<BodyHandle, Option<usize>>,
    impact_cooldown: HashMap<BodyHandle, f64>,
    prop_of_body: HashMap<BodyHandle, usize>,
    item_of_body: HashMap<BodyHandle, u16>,
    rigid_visuals: Vec<RigidVisual>,
    skinned_shells: Vec<SkinnedShellVisual>,
    breakable_joints: Vec<BreakableJointEntry>,
    damageables: Vec<DamageablePropEntry>,
    scripted: Vec<ScriptedPhysicEntry>,
    scripted_of_prop: HashMap<usize, usize>,
    pending_world_damage: Vec<PendingWorldDamage>,
    debris: Vec<DebrisEntry>,
    expired_entities: Vec<Entity>,
    debris_library: Option<Option<Arc<PhysicsLibrary>>>,
    next_shell_group: usize,
    script_sync_accum_s: f32,
    has_active_script_motion: bool,
    events_scratch: Vec<CollisionEvent>,
    pub sound_events: Vec<PhysicsSoundEvent>,
    pub particle_events: Vec<PhysicsParticleEvent>,
    pub wallmark_events: Vec<PhysicsWallmarkEvent>,
}

impl Default for LevelPhysics {
    fn default() -> Self {
        Self::new(None)
    }
}

impl LevelPhysics {
    #[must_use]
    pub fn new(material_library: Option<Arc<GameMaterialLibrary>>) -> Self {
        let mut jolt = JoltWorld::new();
        jolt.solver_iterations = 8;
        jolt.position_iterations = 3;
        jolt.compute_state_hash = false;
        Self {
            jolt,
            material_library,
            body_materials: HashMap::new(),
            impact_cooldown: HashMap::new(),
            prop_of_body: HashMap::new(),
            item_of_body: HashMap::new(),
            rigid_visuals: Vec::new(),
            skinned_shells: Vec::new(),
            breakable_joints: Vec::new(),
            damageables: Vec::new(),
            scripted: Vec::new(),
            scripted_of_prop: HashMap::new(),
            pending_world_damage: Vec::new(),
            debris: Vec::new(),
            expired_entities: Vec::new(),
            debris_library: None,
            next_shell_group: 0,
            script_sync_accum_s: 0.0,
            has_active_script_motion: true,
            events_scratch: Vec::new(),
            sound_events: Vec::new(),
            particle_events: Vec::new(),
            wallmark_events: Vec::new(),
        }
    }

    /// Tags every body in `bodies` with an online inventory `item_id` for
    /// raycast item pickup (`items.rs`).
    pub fn mark_lying_item(&mut self, bodies: &[BodyHandle], item_id: u16) {
        for &b in bodies {
            self.item_of_body.insert(b, item_id);
        }
    }

    #[must_use]
    pub fn item_id_of_body(&self, body: BodyHandle) -> Option<u16> {
        self.item_of_body.get(&body).copied()
    }

    #[must_use]
    pub fn material_of_body(&self, body: BodyHandle) -> Option<usize> {
        self.body_materials.get(&body).copied().flatten()
    }

    /// Registers a standalone physics body for material lookup and blast-radius
    /// queries (`items.rs`, `bullets.rs`).
    pub fn register_body(&mut self, body: BodyHandle, material: Option<usize>) {
        self.body_materials.entry(body).or_insert(material);
    }

    /// Returns `(handle, world_position, is_dynamic)` for all active bodies in
    /// `self` whose center lies within `radius` metres of `center`.
    #[must_use]
    pub fn bodies_within_radius(&self, center: Vec3, radius: f32) -> Vec<(BodyHandle, Vec3, bool)> {
        let r_sq = radius * radius;
        let query = Aabb {
            min: center - Vec3::splat(radius),
            max: center + Vec3::splat(radius),
        };
        let mut out = Vec::new();
        self.jolt
            .visit_aabb_intersections(query, SpatialQueryFilter::DEFAULT, |h| {
                if !self.body_materials.contains_key(&h) {
                    return;
                }
                let Some(b) = self.jolt.body(h) else {
                    return;
                };
                if b.layers.memberships == 0 {
                    return;
                }
                if (b.position - center).length_sq() <= r_sq {
                    out.push((h, b.position, b.inv_mass > KINEMATIC_INV_MASS * 2.0));
                }
            });
        out
    }

    /// Hides and disables collision on all bodies & visuals belonging to a
    /// picked-up lying item (`items.rs`).
    pub fn remove_bodies_and_entities(
        &mut self,
        bodies: &[BodyHandle],
        entities: &[Entity],
        ctx: &mut EngineContext,
    ) {
        for &b in bodies {
            self.disable_body(b);
            self.item_of_body.remove(&b);
        }
        for &e in entities {
            ctx.world.despawn(e);
        }
        self.rigid_visuals
            .retain(|rv| !bodies.contains(&rv.body) && !entities.contains(&rv.render_entity));
    }

    fn disable_body(&mut self, handle: BodyHandle) {
        let was_moving = self.jolt.body(handle).is_some_and(|b| b.inv_mass > 0.0);
        if let Some(b) = self.jolt.body_mut(handle) {
            b.layers = CollisionLayers::new(0, 0);
            b.inv_mass = if was_moving { KINEMATIC_INV_MASS } else { 0.0 };
            b.gravity_scale = 0.0;
            b.locked_axes = ALL_LOCKED_AXES;
            b.velocity = Vec3::ZERO;
            b.angular_velocity = Vec3::ZERO;
            b.sleeping = true;
            b.position = Vec3::new(0.0, -10_000.0, 0.0);
        }
    }

    /// Registers a static level cell `TriMesh` or blocking prop `Cuboid` in
    /// `self.jolt`.
    pub fn add_static_collider(
        &mut self,
        transform: Transform,
        shape: StaticColliderShape,
        material: Option<usize>,
    ) -> BodyHandle {
        let props = match (self.material_library.as_deref(), material) {
            (Some(lib), Some(idx)) => material_physics_at(lib, idx),
            (Some(lib), None) => material_physics(Some(lib), "default"),
            _ => Default::default(),
        };
        let jolt_shape = match shape {
            StaticColliderShape::TriMesh { vertices, indices } => {
                let flat: Vec<u32> = indices.into_iter().flatten().collect();
                self.jolt.register_trimesh(vertices, &flat)
            }
            StaticColliderShape::Cuboid { half_extents } => ColliderShape::Box {
                half_extents: half_extents.max(Vec3::splat(0.01)),
            },
        };
        let handle = self.jolt.add_shaped_body(
            RigidBodyDesc {
                position: transform.position,
                velocity: Vec3::ZERO,
                half_extents: jolt_shape.half_extents(),
                inv_mass: 0.0,
                restitution: props.restitution,
                friction: props.friction,
            },
            jolt_shape,
        );
        if let Some(b) = self.jolt.body_mut(handle) {
            b.orientation = transform.rotation;
            b.prev_orientation = transform.rotation;
            b.layers = CollisionLayers::new(LAYER_WORLD, u32::MAX);
            b.sleeping = true;
        }
        self.body_materials.insert(handle, props.material);
        handle
    }

    /// Casts a filtered ray against `self.jolt`, returning `(RayHit, material_index, item_id)`.
    #[must_use]
    pub fn cast_ray_material(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        filter: SpatialQueryFilter,
    ) -> Option<(RayHit, Option<usize>, Option<u16>)> {
        let hit = self
            .jolt
            .cast_ray_filtered(origin, direction, max_distance, filter)?;
        let mtl = self.material_of_body(hit.body);
        let item = self.item_id_of_body(hit.body);
        Some((hit, mtl, item))
    }

    fn build_shell_body_collider(&mut self, shapes: &[BodyShape]) -> ColliderShape {
        let clamp_pos = |v: Vec3| -> Vec3 {
            Vec3::new(
                if v.x.is_finite() {
                    v.x.clamp(-3.0, 3.0)
                } else {
                    0.0
                },
                if v.y.is_finite() {
                    v.y.clamp(-3.0, 3.0)
                } else {
                    0.0
                },
                if v.z.is_finite() {
                    v.z.clamp(-3.0, 3.0)
                } else {
                    0.0
                },
            )
        };
        let clamp_ext = |v: Vec3| -> Vec3 {
            Vec3::new(
                if v.x.is_finite() {
                    v.x.abs().clamp(0.02, 2.5)
                } else {
                    0.1
                },
                if v.y.is_finite() {
                    v.y.abs().clamp(0.02, 2.5)
                } else {
                    0.1
                },
                if v.z.is_finite() {
                    v.z.abs().clamp(0.02, 2.5)
                } else {
                    0.1
                },
            )
        };
        let clamp_dim = |cm: f32| -> f32 {
            let m = cm / 100.0;
            if m.is_finite() {
                m.clamp(0.02, 2.5)
            } else {
                0.1
            }
        };

        if shapes.len() == 1 {
            match shapes[0] {
                BodyShape::Sphere { centre, radius }
                    if clamp_pos(space::position(centre)).length_sq() < 1e-6 =>
                {
                    return ColliderShape::Sphere {
                        radius: clamp_dim(radius),
                    };
                }
                BodyShape::Box { at, half } => {
                    let tf = bone_transform(&at);
                    if clamp_pos(tf.position).length_sq() < 1e-6 && (tf.rotation.w.abs() > 0.9999) {
                        return ColliderShape::Box {
                            half_extents: clamp_ext(space::position(half)),
                        };
                    }
                }
                _ => {}
            }
        }
        let children: Vec<CompoundSubShape> = shapes
            .iter()
            .map(|shape| match *shape {
                BodyShape::Box { at, half } => {
                    let tf = bone_transform(&at);
                    CompoundSubShape {
                        local_position: clamp_pos(tf.position),
                        local_rotation: tf.rotation,
                        shape: ColliderShape::Box {
                            half_extents: clamp_ext(space::position(half)),
                        },
                    }
                }
                BodyShape::Sphere { centre, radius } => CompoundSubShape {
                    local_position: clamp_pos(space::position(centre)),
                    local_rotation: Quat::IDENTITY,
                    shape: ColliderShape::Sphere {
                        radius: clamp_dim(radius),
                    },
                },
                BodyShape::Cylinder {
                    centre,
                    direction,
                    half_height,
                    radius,
                } => CompoundSubShape {
                    local_position: clamp_pos(space::position(centre)),
                    local_rotation: quat_from_rotation_arc(
                        Vec3::Y,
                        space::direction(direction).normalize_or_zero(),
                    ),
                    shape: ColliderShape::Cylinder {
                        half_height: clamp_dim(half_height),
                        radius: clamp_dim(radius),
                    },
                },
            })
            .collect();
        self.jolt.register_compound(children)
    }

    fn add_shell_joint(
        &mut self,
        joint: &ShellJoint,
        prop_index: usize,
        parent: BodyHandle,
        child: BodyHandle,
        child_body_index: usize,
        remove_child: bool,
    ) {
        let anchor_a = space::position(joint.parent_frame.translation);
        let anchor_b = Vec3::ZERO;
        let basis_a = space::rotation(joint.parent_frame.rotation);
        let basis_b = space::rotation(joint.frame);
        let twist_local = basis_a * space::direction([1.0, 0.0, 0.0]);
        let limit = |m: AxisMotion| match m {
            AxisMotion::Locked => Some(0.01),
            AxisMotion::Limited(half) => Some(half),
            AxisMotion::Free => None,
        };
        let turning = joint
            .angular
            .iter()
            .filter(|m| **m != AxisMotion::Locked)
            .count();

        let constraint = if let Some(slide_cm) = joint.slide {
            let half_m = slide_cm / 100.0;
            JointConstraint::Prismatic {
                body_a: parent,
                body_b: child,
                slider_axis: twist_local.normalize_or_zero(),
                min_distance: -half_m,
                max_distance: half_m,
            }
        } else if turning == 0 {
            JointConstraint::Fixed {
                body_a: parent,
                body_b: child,
                local_offset: anchor_a,
                target_rot_offset: (basis_a * basis_b.conjugate()).normalize(),
            }
        } else if turning == 1 && joint.angular[0] != AxisMotion::Locked {
            let (lo, hi) = match limit(joint.angular[0]) {
                Some(half) => (-half, half),
                None => (-std::f32::consts::PI, std::f32::consts::PI),
            };
            JointConstraint::Revolute {
                body_a: parent,
                body_b: child,
                anchor_a,
                anchor_b,
                hinge_axis: twist_local.normalize_or_zero(),
                min_angle: lo,
                max_angle: hi,
                motor_target_vel: 0.0,
                motor_strength: 0.0,
            }
        } else {
            let max_twist = limit(joint.angular[0]).unwrap_or(std::f32::consts::PI);
            let swing_y = limit(joint.angular[1]).unwrap_or(std::f32::consts::PI * 0.75);
            let swing_z = limit(joint.angular[2]).unwrap_or(std::f32::consts::PI * 0.75);
            JointConstraint::SwingTwist {
                body_a: parent,
                body_b: child,
                anchor_a,
                anchor_b,
                twist_axis: twist_local.normalize_or_zero(),
                max_swing_rad: swing_y.max(swing_z),
                min_twist_rad: -max_twist,
                max_twist_rad: max_twist,
            }
        };
        self.jolt.add_joint_constraint(constraint);

        if joint.break_force.is_some() || joint.break_torque.is_some() {
            self.breakable_joints.push(BreakableJointEntry {
                prop_index,
                parent,
                child,
                child_body_index,
                anchor_a,
                anchor_b,
                break_force: joint.break_force,
                break_torque: joint.break_torque,
                remove_child,
                snapped: false,
            });
        }
    }

    /// Spawns one [`PlacedPhysic`] prop, hanging lamp, breakable pane, or lying
    /// item into `self.jolt` and `ctx`.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn spawn_physic_object(
        &mut self,
        model: &PhysicModel,
        object: &PlacedPhysic,
        static_mesh_ids: &[u32],
        template_meshes: &[monorok::RuntimeMeshAsset],
        mesh_skins: &[Option<Arc<Skin>>],
        material_slots: &[u32],
        looks: &[Look],
        lamp_settings: Option<LampSettings>,
        visible: bool,
        ctx: &mut EngineContext,
    ) -> SpawnedPhysicProp {
        if let (Some(shell), Some(skeleton)) = (&object.shell, &model.skeleton) {
            self.spawn_shell_prop(
                model,
                object,
                shell,
                skeleton,
                static_mesh_ids,
                template_meshes,
                mesh_skins,
                material_slots,
                looks,
                lamp_settings,
                visible,
                ctx,
            )
        } else {
            self.spawn_box_prop(
                model,
                object,
                static_mesh_ids,
                material_slots,
                looks,
                lamp_settings,
                visible,
                ctx,
            )
        }
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn spawn_shell_prop(
        &mut self,
        model: &PhysicModel,
        object: &PlacedPhysic,
        shell: &Shell,
        skeleton: &Skeleton,
        static_mesh_ids: &[u32],
        template_meshes: &[monorok::RuntimeMeshAsset],
        mesh_skins: &[Option<Arc<Skin>>],
        material_slots: &[u32],
        looks: &[Look],
        lamp_settings: Option<LampSettings>,
        visible: bool,
        ctx: &mut EngineContext,
    ) -> SpawnedPhysicProp {
        let bind = object.pose.clone().unwrap_or_else(|| bind_pose(skeleton));
        let layers = if shell.bodies.len() > 1 {
            let group = self.next_shell_group;
            self.next_shell_group = self.next_shell_group.wrapping_add(1);
            shell_collision_layers(group)
        } else {
            CollisionLayers::new(LAYER_SINGLE_PROP, u32::MAX)
        };

        let prop_index = self.damageables.len();
        let mut bodies = Vec::with_capacity(shell.bodies.len());
        for body_def in &shell.bodies {
            let is_dynamic = !body_def.fixed && object.simulate;
            let mat_name = if body_def.material.is_empty() {
                model.default_material.as_str()
            } else {
                body_def.material.as_str()
            };
            let props = material_physics(self.material_library.as_deref(), mat_name);
            let shape = self.build_shell_body_collider(&body_def.shapes);
            let world_tf = object
                .transform
                .mul_transform(&bone_transform(&bind[body_def.bone]));
            let inv_mass = if is_dynamic {
                1.0 / body_def.mass.max(1.5)
            } else {
                0.0
            };
            let handle = self.jolt.add_shaped_body(
                RigidBodyDesc {
                    position: world_tf.position,
                    velocity: if is_dynamic {
                        object.velocity
                    } else {
                        Vec3::ZERO
                    },
                    half_extents: shape.half_extents(),
                    inv_mass,
                    restitution: props.restitution,
                    friction: props.friction,
                },
                shape,
            );
            if let Some(b) = self.jolt.body_mut(handle) {
                b.orientation = world_tf.rotation;
                b.prev_orientation = world_tf.rotation;
                b.layers = layers;
                if !is_dynamic || (!object.awake && object.velocity == Vec3::ZERO) {
                    b.sleeping = true;
                }
            }
            self.body_materials.insert(handle, props.material);
            self.prop_of_body.insert(handle, prop_index);
            bodies.push(handle);
        }

        for joint in &shell.joints {
            let parent_dyn = !shell.bodies[joint.parent].fixed && object.simulate;
            let child_dyn = !shell.bodies[joint.body].fixed && object.simulate;
            if !parent_dyn && !child_dyn {
                continue;
            }
            self.add_shell_joint(
                joint,
                prop_index,
                bodies[joint.parent],
                bodies[joint.body],
                joint.body,
                shell.bodies[joint.body].remove_after_break,
            );
        }

        let mut bone_local_in_body = Vec::with_capacity(skeleton.len());
        let mut stay_world = Vec::with_capacity(skeleton.len());
        for bone_idx in 0..skeleton.len() {
            match shell.body_of_bone[bone_idx] {
                Some(b_idx) => {
                    let rel = relative(&bind[bone_idx], &bind[shell.bodies[b_idx].bone]);
                    bone_local_in_body.push(bone_transform(&rel));
                    stay_world.push(Transform::IDENTITY);
                }
                None => {
                    bone_local_in_body.push(Transform::IDENTITY);
                    stay_world.push(
                        object
                            .transform
                            .mul_transform(&bone_transform(&bind[bone_idx])),
                    );
                }
            }
        }

        let inv_bp = Arc::new(models::inverse_bindposes(skeleton));
        let first_tf =
            bodies
                .first()
                .and_then(|&h| self.jolt.body(h))
                .map_or(object.transform, |b| Transform {
                    position: b.position,
                    rotation: b.orientation,
                    scale: Vec3::ONE,
                });
        let rigid_single_body = shell.bodies.len() == 1
            && object.pose.is_none()
            && shell.joints.is_empty()
            && model.sets.is_empty();
        let mut rigid_entities_for_script = Vec::new();
        let mut parts = Vec::with_capacity(if rigid_single_body {
            0
        } else {
            model.parts.len()
        });
        let mut render_entities = Vec::with_capacity(model.parts.len());
        if rigid_single_body {
            let local_offset =
                space::invert_transform(&bone_transform(&bind[shell.bodies[0].bone]));
            let world_render_tf = first_tf.mul_transform(&local_offset);
            let is_dyn = !shell.bodies[0].fixed && object.simulate;
            for &(m_idx, l_idx) in &model.parts {
                let Some(&mesh_id) = static_mesh_ids.get(m_idx).filter(|&&id| id != u32::MAX)
                else {
                    continue;
                };
                let Some(&mat_slot) = material_slots.get(l_idx) else {
                    continue;
                };
                let cast_shadows =
                    object.lamp.is_none() && looks.get(l_idx).is_none_or(Look::traced);
                let ent = ctx.world.spawn();
                ctx.world
                    .transforms
                    .insert_tracked(ent, world_render_tf, ctx.world.tick);
                ctx.world.renderables.insert_tracked(
                    ent,
                    Renderable {
                        meshlet_asset_id: mesh_id,
                        material_slot: mat_slot,
                        cast_shadows,
                        visible,
                        culled: false,
                    },
                    ctx.world.tick,
                );
                if is_dyn {
                    self.rigid_visuals.push(RigidVisual {
                        render_entity: ent,
                        body: bodies[0],
                        local_offset,
                    });
                } else {
                    let (bmin, bmax) = model.bounds;
                    let lo = space::position(bmin).min(space::position(bmax));
                    let hi = space::position(bmin).max(space::position(bmax));
                    if (hi - lo).length_sq() > 1e-4 {
                        ctx.world.insert_custom(
                            ent,
                            crate::level::transform_aabb(lo, hi, world_render_tf),
                        );
                    }
                }
                rigid_entities_for_script.push((ent, local_offset));
                render_entities.push(ent);
            }
        } else {
            for &(m_idx, l_idx) in &model.parts {
                let Some(template) = template_meshes.get(m_idx) else {
                    continue;
                };
                let Some(&mat_slot) = material_slots.get(l_idx) else {
                    continue;
                };
                let cast_shadows =
                    object.lamp.is_none() && looks.get(l_idx).is_none_or(Look::traced);
                let skin = mesh_skins.get(m_idx).cloned().flatten();
                let sp = SkinnedPart::spawn(
                    template,
                    skin,
                    mat_slot,
                    cast_shadows,
                    visible,
                    first_tf,
                    ctx,
                );
                render_entities.push(sp.render_entity);
                parts.push(sp);
            }
        }

        let mut attached_lamps = Vec::new();
        let mut light_entities = Vec::new();
        if let (Some(lamp_state), Some(ls)) = (object.lamp.as_deref(), lamp_settings) {
            for (is_ambient, built_lamp, bone_name) in [
                (
                    false,
                    build_hanging_lamp(lamp_state, false, ls),
                    &lamp_state.light_main_bone,
                ),
                (
                    true,
                    build_hanging_lamp(lamp_state, true, ls),
                    &lamp_state.light_ambient_bone,
                ),
            ] {
                let Some(built) = built_lamp else {
                    continue;
                };
                if !built.visible {
                    continue;
                }
                let bone_idx = (!bone_name.is_empty())
                    .then(|| {
                        let low = bone_name.to_ascii_lowercase();
                        skeleton.names.iter().position(|n| *n == low)
                    })
                    .flatten()
                    .unwrap_or(0);
                let body_idx = shell
                    .body_of_bone
                    .get(bone_idx)
                    .copied()
                    .flatten()
                    .unwrap_or(0);
                let local_in_body = bone_local_in_body
                    .get(bone_idx)
                    .copied()
                    .unwrap_or(Transform::IDENTITY);
                let body_tf = bodies
                    .get(body_idx)
                    .and_then(|&h| self.jolt.body(h))
                    .map_or(first_tf, |b| Transform {
                        position: b.position,
                        rotation: b.orientation,
                        scale: Vec3::ONE,
                    });
                let world_light_tf = body_tf.mul_transform(&local_in_body);
                let l_ent = spawn_hanging_light_entity(
                    &mut ctx.world,
                    &built,
                    (lamp_state.flags & lamp_flags::TYPE_SPOT != 0) && !is_ambient,
                    lamp_state.spot_cone_angle,
                    world_light_tf,
                );
                light_entities.push(l_ent);
                attached_lamps.push(AttachedLamp {
                    light_entity: l_ent,
                    body_index: body_idx,
                    local_in_body,
                });
            }
        }

        let skinned_index = if !parts.is_empty() || !attached_lamps.is_empty() {
            let idx = self.skinned_shells.len();
            self.skinned_shells.push(SkinnedShellVisual {
                last_poses: vec![(Vec3::ZERO, Quat::IDENTITY); bodies.len()],
                bodies: bodies.clone(),
                body_of_bone: shell.body_of_bone.clone(),
                bone_local_in_body,
                stay_world,
                removed_bones: vec![false; skeleton.len()],
                inverse_bindposes: inv_bp,
                parts,
                attached_lamps,
                force_dirty: true,
            });
            Some(idx)
        } else {
            None
        };

        let lamp_damageable = object.lamp.as_deref().is_some_and(|l| l.health > 0.0);
        let init_health = object
            .breakable
            .map(|b| b.health)
            .or_else(|| {
                object
                    .lamp
                    .as_deref()
                    .filter(|l| l.health > 0.0)
                    .map(|l| l.health)
            })
            .unwrap_or(100.0);
        self.damageables.push(DamageablePropEntry {
            health: init_health,
            destroyed: false,
            bodies: bodies.clone(),
            render_entities: render_entities.clone(),
            light_entities: light_entities.clone(),
            skinned_index,
            breakable: object.breakable,
            destroyable: model.destroyable.clone(),
            lamp_damageable,
        });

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
            let sk_arc = Arc::new(skeleton.clone());
            let animator = Animator::new(sk_arc.clone(), model.sets.clone());
            let body_pairs: Vec<(usize, BodyHandle)> = shell
                .bodies
                .iter()
                .enumerate()
                .map(|(idx, b)| (b.bone, bodies[idx]))
                .collect();
            let mut child_bones = Vec::new();
            let mut stay_bones = Vec::new();
            for bone in 0..skeleton.len() {
                match shell.body_of_bone[bone] {
                    Some(b_idx) => {
                        let body_bone = shell.bodies[b_idx].bone;
                        if bone != body_bone {
                            child_bones.push((bone, body_bone));
                        }
                    }
                    None => stay_bones.push(bone),
                }
            }
            AnimatedPhysic {
                skeleton: sk_arc,
                sets: model.sets.clone(),
                animator,
                bodies: body_pairs,
                child_bones,
                stay_bones,
                last_cycle: String::new(),
            }
        });
        let scripted_idx = self.scripted.len();
        self.scripted.push(ScriptedPhysicEntry {
            xray_pos: space::xray_position(object.transform.position),
            root_transform: object.transform,
            root_body: bodies.first().copied(),
            rigid_entities: rigid_entities_for_script,
            matched_id: None,
            door_leaf,
            animated,
            skinned_index,
            lamp_lights: light_entities.clone(),
            lamp_on: true,
            breakable_shell: shell.is_breakable(),
            broken: false,
            break_blocked: false,
            state_synced: false,
        });
        self.scripted_of_prop.insert(prop_index, scripted_idx);

        SpawnedPhysicProp {
            bodies,
            render_entities,
            light_entities,
            prop_index: Some(prop_index),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_box_prop(
        &mut self,
        model: &PhysicModel,
        object: &PlacedPhysic,
        static_mesh_ids: &[u32],
        material_slots: &[u32],
        looks: &[Look],
        lamp_settings: Option<LampSettings>,
        visible: bool,
        ctx: &mut EngineContext,
    ) -> SpawnedPhysicProp {
        let (bmin, bmax) = model.bounds;
        let local_centre = space::position([0, 1, 2].map(|i| (bmin[i] + bmax[i]) * 0.5));
        let half_extents = (space::position(bmax) - space::position(bmin))
            .abs()
            .max(Vec3::splat(0.04))
            * 0.5;
        let is_dynamic = object.simulate;
        let props = material_physics(
            self.material_library.as_deref(),
            model.default_material.as_str(),
        );
        let world_body_tf = object
            .transform
            .mul_transform(&Transform::from_position(local_centre));
        let mass = if object.mass > 0.0 { object.mass } else { 10.0 };
        let handle = self.jolt.add_shaped_body(
            RigidBodyDesc {
                position: world_body_tf.position,
                velocity: if is_dynamic {
                    object.velocity
                } else {
                    Vec3::ZERO
                },
                half_extents,
                inv_mass: if is_dynamic { 1.0 / mass } else { 0.0 },
                restitution: props.restitution,
                friction: props.friction,
            },
            ColliderShape::Box { half_extents },
        );
        if let Some(b) = self.jolt.body_mut(handle) {
            b.orientation = world_body_tf.rotation;
            b.prev_orientation = world_body_tf.rotation;
            b.layers = CollisionLayers::new(
                if is_dynamic {
                    LAYER_SINGLE_PROP
                } else {
                    LAYER_WORLD
                },
                u32::MAX,
            );
            if !is_dynamic || (!object.awake && object.velocity == Vec3::ZERO) {
                b.sleeping = true;
            }
        }
        let prop_index = self.damageables.len();
        self.body_materials.insert(handle, props.material);
        self.prop_of_body.insert(handle, prop_index);

        let local_mesh_offset = Transform::from_position(-local_centre);
        let mut render_entities = Vec::with_capacity(model.parts.len());
        for &(m_idx, l_idx) in &model.parts {
            let Some(&mesh_id) = static_mesh_ids.get(m_idx).filter(|&&id| id != u32::MAX) else {
                continue;
            };
            let Some(&mat_slot) = material_slots.get(l_idx) else {
                continue;
            };
            let cast_shadows = looks.get(l_idx).is_none_or(Look::traced);
            let ent = ctx.world.spawn();
            ctx.world
                .transforms
                .insert_tracked(ent, object.transform, ctx.world.tick);
            ctx.world.renderables.insert_tracked(
                ent,
                Renderable {
                    meshlet_asset_id: mesh_id,
                    material_slot: mat_slot,
                    cast_shadows,
                    visible,
                    culled: false,
                },
                ctx.world.tick,
            );
            if is_dynamic {
                self.rigid_visuals.push(RigidVisual {
                    render_entity: ent,
                    body: handle,
                    local_offset: local_mesh_offset,
                });
            } else {
                let lo = space::position(bmin).min(space::position(bmax));
                let hi = space::position(bmin).max(space::position(bmax));
                if (hi - lo).length_sq() > 1e-4 {
                    ctx.world
                        .insert_custom(ent, crate::level::transform_aabb(lo, hi, object.transform));
                }
            }
            render_entities.push(ent);
        }

        let mut light_entities = Vec::new();
        if let (Some(lamp_state), Some(ls)) = (object.lamp.as_deref(), lamp_settings) {
            let skel_bind = model.skeleton.as_ref().map(|sk| (sk, bind_pose(sk)));
            for (is_ambient, built_lamp, bone_name) in [
                (
                    false,
                    build_hanging_lamp(lamp_state, false, ls),
                    lamp_state.light_main_bone.as_str(),
                ),
                (
                    true,
                    build_hanging_lamp(lamp_state, true, ls),
                    lamp_state.light_ambient_bone.as_str(),
                ),
            ] {
                let Some(built) = built_lamp.filter(|l| l.visible) else {
                    continue;
                };
                let bone_tf = skel_bind
                    .as_ref()
                    .and_then(|(sk, bind)| {
                        let lower = bone_name.to_ascii_lowercase();
                        (!lower.is_empty())
                            .then(|| sk.names.iter().position(|n| *n == lower))
                            .flatten()
                            .and_then(|idx| bind.get(idx))
                            .map(bone_transform)
                    })
                    .unwrap_or(Transform::IDENTITY);
                let world_light_tf = object.transform.mul_transform(&bone_tf);
                let l_ent = spawn_hanging_light_entity(
                    &mut ctx.world,
                    &built,
                    (lamp_state.flags & lamp_flags::TYPE_SPOT != 0) && !is_ambient,
                    lamp_state.spot_cone_angle,
                    world_light_tf,
                );
                light_entities.push(l_ent);
            }
        }

        let lamp_damageable = object.lamp.as_deref().is_some_and(|l| l.health > 0.0);
        let init_health = object
            .breakable
            .map(|b| b.health)
            .or_else(|| {
                object
                    .lamp
                    .as_deref()
                    .filter(|l| l.health > 0.0)
                    .map(|l| l.health)
            })
            .unwrap_or(100.0);
        self.damageables.push(DamageablePropEntry {
            health: init_health,
            destroyed: false,
            bodies: vec![handle],
            render_entities: render_entities.clone(),
            light_entities: light_entities.clone(),
            skinned_index: None,
            breakable: object.breakable,
            destroyable: model.destroyable.clone(),
            lamp_damageable,
        });

        let rigid_entities = render_entities
            .iter()
            .map(|&e| (e, local_mesh_offset))
            .collect();
        let scripted_idx = self.scripted.len();
        self.scripted.push(ScriptedPhysicEntry {
            xray_pos: space::xray_position(object.transform.position),
            root_transform: object.transform,
            root_body: Some(handle),
            rigid_entities,
            matched_id: None,
            door_leaf: None,
            animated: None,
            skinned_index: None,
            lamp_lights: light_entities.clone(),
            lamp_on: true,
            breakable_shell: false,
            broken: false,
            break_blocked: false,
            state_synced: false,
        });
        self.scripted_of_prop.insert(prop_index, scripted_idx);

        SpawnedPhysicProp {
            bodies: vec![handle],
            render_entities,
            light_entities,
            prop_index: Some(prop_index),
        }
    }

    /// Spawns a runtime ragdoll or loose physics object from a cached
    /// [`RuntimeModel`] (`people.rs`, `items.rs`, `anomalies.rs`).
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_runtime_loose(
        &mut self,
        model: &RuntimeModel,
        shell: Option<Shell>,
        mass: f32,
        place: Transform,
        pose: Option<Vec<Key>>,
        velocity: Vec3,
        draw_settings: &DrawSettings,
        ctx: &mut EngineContext,
    ) -> SpawnedPhysicProp {
        let mat_slots: Vec<u32> = model
            .materials_for(draw_settings, ctx)
            .into_iter()
            .map(|(s, _)| s)
            .collect();
        let default_material = shell
            .as_ref()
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
        let use_rigid_meshes = shell
            .as_ref()
            .is_none_or(|s| s.bodies.len() == 1 && pose.is_none() && s.joints.is_empty());
        let static_ids: Vec<u32> = if use_rigid_meshes {
            model.static_meshes_for(ctx)
        } else {
            Vec::new()
        };
        let placed = PlacedPhysic {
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
        self.spawn_physic_object(
            &physic_model,
            &placed,
            &static_ids,
            &model.template_meshes,
            &model.mesh_skins,
            &mat_slots,
            &model.looks,
            None,
            true,
            ctx,
        )
    }

    /// Applies a bullet, explosion, or melee [`PropHit`] (`impulse`, breakable
    /// panes, destroyable crates, damageable lamps).
    pub fn apply_hit(
        &mut self,
        hit: PropHit,
        game_dir: &Path,
        draw_settings: &DrawSettings,
        runtime_models: &mut RuntimeModels,
        ctx: &mut EngineContext,
    ) {
        let impulse_vec =
            space::xray_direction(hit.hit.direction).normalize_or_zero() * hit.hit.impulse.max(0.0);
        if impulse_vec != Vec3::ZERO {
            self.jolt
                .apply_impulse_at_point(hit.body, impulse_vec, hit.point);
        }

        let mtl = self.material_of_body(hit.body);
        let Some(&prop_idx) = self.prop_of_body.get(&hit.body) else {
            return;
        };
        let Some(entry) = self.damageables.get_mut(prop_idx) else {
            return;
        };
        if entry.destroyed {
            return;
        }
        let has_damage_rules =
            entry.breakable.is_some() || entry.destroyable.is_some() || entry.lamp_damageable;
        if !has_damage_rules {
            return;
        }

        let mut damage = hit.hit.power.max(0.0);
        if let Some(ref dest) = entry.destroyable {
            let scale = match hit.hit.kind {
                HitType::FireWound => dest.fire_wound_immunity,
                HitType::Explosion => dest.explosion_immunity,
                HitType::Strike | HitType::Wound | HitType::Wound2 | HitType::PhysicStrike => {
                    dest.strike_immunity
                }
                _ => 0.1,
            };
            damage *= scale;
        } else if let Some(brk) = entry.breakable {
            if matches!(hit.hit.kind, HitType::Explosion | HitType::Strike) {
                damage = entry.health.max(1.0);
            } else if hit.hit.power >= brk.config.hit_break_threshold {
                damage = hit.hit.power * brk.config.immunity_factor.max(0.1);
            } else {
                return;
            }
        }
        if damage <= 0.0 {
            return;
        }
        entry.health -= damage;
        let broken_now = entry.health <= 0.0;
        let who_id = u16::try_from(hit.hit.who).unwrap_or(0xFFFF);
        self.pending_world_damage.push(PendingWorldDamage {
            prop_index: prop_idx,
            damage,
            direction: hit.hit.direction,
            who_id,
            broken_now,
        });
        if broken_now
            && entry.lamp_damageable
            && let Some(&sp_idx) = self.scripted_of_prop.get(&prop_idx)
            && let Some(sp) = self.scripted.get_mut(sp_idx)
        {
            sp.lamp_on = false;
        }
        if !broken_now {
            return;
        }
        entry.destroyed = true;

        if let Some(ref lib) = self.material_library {
            let (snd, part) = breaking_effects(lib, mtl);
            if let Some(s) = snd {
                self.sound_events.push(PhysicsSoundEvent {
                    sound: s,
                    position: hit.point,
                    volume: 1.0,
                });
            }
            if let Some(p) = part {
                self.particle_events.push(PhysicsParticleEvent {
                    name: p,
                    transform: Transform::from_position(hit.point),
                });
            }
        }

        if entry.lamp_damageable && entry.destroyable.is_none() && entry.breakable.is_none() {
            for &l_ent in &entry.light_entities {
                if let Some(ll) = ctx.world.get_custom_mut::<LevelLamp>(l_ent) {
                    ll.switched_off = true;
                }
            }
            return;
        }

        let bodies_to_clear = entry.bodies.clone();
        let ents_to_clear = entry.render_entities.clone();
        let lights_to_clear = entry.light_entities.clone();
        let breakable_opt = entry.breakable;
        let destroyable = entry.destroyable.clone();

        if let Some(brk) = breakable_opt
            && bodies_to_clear.len() > 1
        {
            // Multi-shard `O_BRKBL` window pane: release shards dynamically so glass
            // fragments scatter and fall before despawning after `remove_time`!
            let push_dir = space::xray_direction(hit.hit.direction).normalize_or_zero();
            for (idx, &b_handle) in bodies_to_clear.iter().enumerate() {
                if let Some(b) = self.jolt.body_mut(b_handle) {
                    let radial = (b.position - hit.point).normalize_or_zero();
                    let spin_sign = if idx % 2 == 0 { 1.0 } else { -1.0 };
                    b.inv_mass = 1.0 / 1.2;
                    b.sleeping = false;
                    b.velocity = push_dir * 2.2 + radial * 1.4 + Vec3::Y * 0.4;
                    b.angular_velocity = Vec3::new(1.8 * spin_sign, 0.9, -1.5 * spin_sign);
                }
            }
            for e in lights_to_clear {
                ctx.world.despawn(e);
            }
            self.debris.push(DebrisEntry {
                remaining_s: brk.config.remove_time.max(1.5),
                bodies: bodies_to_clear,
                entities: ents_to_clear,
            });
            self.jolt.rebuild_broadphase();
            return;
        }

        let root_tf = bodies_to_clear
            .first()
            .and_then(|&h| self.jolt.body(h))
            .map_or(Transform::from_position(hit.point), |b| Transform {
                position: b.position,
                rotation: b.orientation,
                scale: Vec3::ONE,
            });

        for b in bodies_to_clear {
            self.disable_body(b);
        }
        for e in ents_to_clear.into_iter().chain(lights_to_clear) {
            ctx.world.despawn(e);
        }

        if let Some(dest) = destroyable {
            if let Some(ref snd) = dest.break_sound {
                self.sound_events.push(PhysicsSoundEvent {
                    sound: snd.clone(),
                    position: root_tf.position,
                    volume: 1.0,
                });
            }
            if let Some(ref part) = dest.destroy_particles {
                self.particle_events.push(PhysicsParticleEvent {
                    name: part.clone(),
                    transform: root_tf,
                });
            }
            let lib = self
                .debris_library
                .get_or_insert_with(|| PhysicsLibrary::read(game_dir).map(Arc::new))
                .clone();
            let mut debris_bodies = Vec::new();
            let mut debris_ents = Vec::new();
            for part_model in &dest.parts {
                if let Some(rm) = runtime_models.get(game_dir, part_model, "debris", ctx) {
                    let bones = lib.as_deref().and_then(|l| l.find(part_model));
                    let part_shell = Shell::of_model(
                        &rm.scene.skeleton,
                        bones,
                        &ShellSettings::default(),
                        rm.scene.bounds,
                    );
                    let spawned = self.spawn_runtime_loose(
                        &rm,
                        part_shell,
                        3.0,
                        root_tf,
                        None,
                        impulse_vec * 0.15 + Vec3::new(0.0, 1.5, 0.0),
                        draw_settings,
                        ctx,
                    );
                    debris_bodies.extend(spawned.bodies);
                    debris_ents.extend(spawned.render_entities);
                }
            }
            if !debris_bodies.is_empty() || !debris_ents.is_empty() {
                self.debris.push(DebrisEntry {
                    remaining_s: dest.autoremove_time.max(5.0),
                    bodies: debris_bodies,
                    entities: debris_ents,
                });
            }
        }
    }

    /// Steps Jolt 6-DOF simulation by `fixed_dt` across `job_pool`, evaluates
    /// `gamemtl.xr` impact effects on newly started contacts, checks breakable
    /// joint thresholds, and expires temporary debris.
    pub fn step_fixed(&mut self, job_pool: &JobPool, fixed_dt: f32, elapsed_s: f64) {
        let _telemetry = self.jolt.step_deterministic_parallel(job_pool, fixed_dt);

        // 1. Contact impact sounds / particles / wallmarks.
        if let Some(ref lib) = self.material_library {
            self.events_scratch.clear();
            self.events_scratch
                .extend_from_slice(self.jolt.collision_events());
            for idx in 0..self.events_scratch.len() {
                let CollisionEvent::Started(ha, hb) = self.events_scratch[idx] else {
                    continue;
                };
                let (Some(ba), Some(bb)) = (self.jolt.body(ha), self.jolt.body(hb)) else {
                    continue;
                };
                let dyn_a = ba.inv_mass > KINEMATIC_INV_MASS * 2.0;
                let dyn_b = bb.inv_mass > KINEMATIC_INV_MASS * 2.0;
                if !dyn_a && !dyn_b {
                    continue;
                }
                let dyn_handle = if dyn_a { ha } else { hb };
                if self
                    .impact_cooldown
                    .get(&dyn_handle)
                    .is_some_and(|&next| elapsed_s < next)
                {
                    continue;
                }
                let rel_speed = (bb.velocity - ba.velocity).length();
                let mtl_a = self.material_of_body(ha);
                let mtl_b = self.material_of_body(hb);
                if let Some(impact) = collision_impact(lib, mtl_a, mtl_b, rel_speed) {
                    self.impact_cooldown.insert(dyn_handle, elapsed_s + 0.14);
                    let pt = if dyn_a && dyn_b {
                        (ba.position + bb.position) * 0.5
                    } else if dyn_a {
                        ba.position
                    } else {
                        bb.position
                    };
                    if let Some(snd) = impact.sound {
                        self.sound_events.push(PhysicsSoundEvent {
                            sound: snd,
                            position: pt,
                            volume: impact.volume,
                        });
                    }
                    if let Some(part) = impact.particles {
                        self.particle_events.push(PhysicsParticleEvent {
                            name: part,
                            transform: Transform::from_position(pt),
                        });
                    }
                    if let Some(mark) = impact.mark {
                        let normal = (ba.position - bb.position).normalize_or_zero();
                        self.wallmark_events.push(PhysicsWallmarkEvent {
                            mark,
                            point: pt,
                            normal: if normal == Vec3::ZERO {
                                Vec3::Y
                            } else {
                                normal
                            },
                            size: 0.18,
                        });
                    }
                }
            }
        }

        // 2. Breakable joint separation / torque checks.
        let mut snapped_children = Vec::new();
        let mut newly_broken_props = Vec::new();
        for j in &mut self.breakable_joints {
            if j.snapped {
                continue;
            }
            if self
                .scripted_of_prop
                .get(&j.prop_index)
                .and_then(|&si| self.scripted.get(si))
                .is_some_and(|sp| sp.break_blocked)
            {
                continue;
            }
            let (Some(pa), Some(cb)) = (self.jolt.body(j.parent), self.jolt.body(j.child)) else {
                continue;
            };
            let world_a = pa.position + pa.orientation * j.anchor_a;
            let world_b = cb.position + cb.orientation * j.anchor_b;
            let stretch = (world_b - world_a).length();
            let est_force = stretch * 12_000.0;
            let est_torque = (cb.angular_velocity - pa.angular_velocity).length() * 60.0;
            let over_force = j.break_force.is_some_and(|lim| est_force > lim);
            let over_torque = j.break_torque.is_some_and(|lim| est_torque > lim);
            if over_force || over_torque {
                j.snapped = true;
                newly_broken_props.push(j.prop_index);
                if j.remove_child {
                    snapped_children.push((j.child, j.prop_index, j.child_body_index));
                }
            }
        }
        for prop_idx in newly_broken_props {
            if let Some(&si) = self.scripted_of_prop.get(&prop_idx)
                && let Some(sp) = self.scripted.get_mut(si)
            {
                sp.broken = true;
                sp.state_synced = false;
            }
        }
        for (child_handle, prop_idx, child_b_idx) in snapped_children {
            self.disable_body(child_handle);
            if let Some(sk_idx) = self.damageables.get(prop_idx).and_then(|d| d.skinned_index)
                && let Some(sk) = self.skinned_shells.get_mut(sk_idx)
            {
                for (bone_idx, &owner) in sk.body_of_bone.iter().enumerate() {
                    if owner == Some(child_b_idx) {
                        sk.removed_bones[bone_idx] = true;
                    }
                }
                sk.force_dirty = true;
            }
        }

        // 3. Expire temporary shatter/crate debris.
        if !self.debris.is_empty() {
            let mut expired = Vec::new();
            self.debris.retain_mut(|d| {
                d.remaining_s -= fixed_dt;
                if d.remaining_s <= 0.0 {
                    expired.push((
                        std::mem::take(&mut d.bodies),
                        std::mem::take(&mut d.entities),
                    ));
                    false
                } else {
                    true
                }
            });
            for (bodies, ents) in expired {
                for b in bodies {
                    self.disable_body(b);
                }
                self.expired_entities.extend(ents);
            }
        }
    }

    /// Synchronizes scripted doors (`ph_door`), Lab X8 animated doors
    /// (`bind_door_labx8`), buttons (`ph_button`), hanging lamps (`hanging_lamp`),
    /// breakable joint locks, and prop damage events with `WorldObjectState`.
    #[allow(clippy::too_many_lines)]
    pub fn sync_scripted(&mut self, dt: f32, scripts: &Scripts, ctx: &mut EngineContext) {
        self.script_sync_accum_s += dt;
        if self.pending_world_damage.is_empty()
            && !self.has_active_script_motion
            && self.script_sync_accum_s < 0.05
        {
            return;
        }
        self.script_sync_accum_s = 0.0;

        let core = scripts.engine.core();
        let syncs = core.world_prop_syncs();
        if syncs.is_empty() && self.pending_world_damage.is_empty() {
            self.has_active_script_motion = false;
            return;
        }
        let by_id: HashMap<u16, usize> = syncs
            .iter()
            .enumerate()
            .map(|(idx, s)| (s.id, idx))
            .collect();

        for sp in &mut self.scripted {
            if sp.matched_id.is_none() {
                let mut best: Option<(u16, f32)> = None;
                for s in &syncs {
                    let d2 = (s.position[0] - sp.xray_pos[0]).powi(2)
                        + (s.position[1] - sp.xray_pos[1]).powi(2)
                        + (s.position[2] - sp.xray_pos[2]).powi(2);
                    if d2 <= 0.64 && best.is_none_or(|(_, b)| d2 < b) {
                        best = Some((s.id, d2));
                    }
                }
                sp.matched_id = Some(best.map_or(0xFFFF, |(id, _)| id));
            }
        }

        for dmg in self.pending_world_damage.drain(..) {
            if let Some(&si) = self.scripted_of_prop.get(&dmg.prop_index)
                && let Some(id) = self
                    .scripted
                    .get(si)
                    .and_then(|sp| sp.matched_id)
                    .filter(|&id| id != 0xFFFF)
            {
                core.damage_world_object(id, dmg.damage, dmg.direction, dmg.who_id, dmg.broken_now);
            }
        }

        if syncs.is_empty() {
            self.has_active_script_motion = false;
            return;
        }

        let twist_axis = space::direction([1.0, 0.0, 0.0]);
        let tick = ctx.world.tick;
        let mut moved_kinematic = false;
        let mut any_active_anim = false;

        for sp in &mut self.scripted {
            let Some(id) = sp.matched_id.filter(|&id| id != 0xFFFF) else {
                continue;
            };
            let Some(&sync_idx) = by_id.get(&id) else {
                continue;
            };
            let sync = &syncs[sync_idx];

            sp.break_blocked = sync.break_blocked;
            if !sp.state_synced {
                core.set_world_physics_break_state(sync.id, sp.breakable_shell, sp.broken);
                sp.state_synced = true;
            }

            if sp.lamp_on != sync.lamp_on {
                sp.lamp_on = sync.lamp_on;
                for &l_ent in &sp.lamp_lights {
                    if let Some(ll) = ctx.world.get_custom_mut::<LevelLamp>(l_ent) {
                        ll.switched_off = !sync.lamp_on;
                    }
                }
            }

            if sync.moved
                && let Some(rb_handle) = sp.root_body
            {
                let next_pos = space::from_xray_position(sync.position);
                let mut changed = false;
                if let Some(b) = self.jolt.body_mut(rb_handle)
                    && ((b.position - next_pos).length_sq() > 1e-6
                        || b.inv_mass > KINEMATIC_INV_MASS * 2.0)
                {
                    b.inv_mass = KINEMATIC_INV_MASS;
                    b.gravity_scale = 0.0;
                    b.locked_axes = ALL_LOCKED_AXES;
                    b.velocity = Vec3::ZERO;
                    b.angular_velocity = Vec3::ZERO;
                    b.sleeping = true;
                    b.position = next_pos;
                    changed = true;
                }
                if changed {
                    sp.root_transform.position = next_pos;
                    moved_kinematic = true;
                    let body_rot = self
                        .jolt
                        .body(rb_handle)
                        .map_or(sp.root_transform.rotation, |b| b.orientation);
                    let body_tf = Transform {
                        position: next_pos,
                        rotation: body_rot,
                        scale: Vec3::ONE,
                    };
                    for &(ent, ref local_off) in &sp.rigid_entities {
                        ctx.world.transforms.insert_tracked(
                            ent,
                            body_tf.mul_transform(local_off),
                            tick,
                        );
                    }
                    if let Some(sk_idx) = sp.skinned_index
                        && let Some(sk) = self.skinned_shells.get_mut(sk_idx)
                    {
                        sk.force_dirty = true;
                    }
                }
            }

            if sync.door_controlled
                && let Some(ref leaf) = sp.door_leaf
            {
                let parent_tf = sp
                    .root_transform
                    .mul_transform(&bone_transform(&leaf.parent_bind));
                let bind_child_tf = sp
                    .root_transform
                    .mul_transform(&bone_transform(&leaf.child_bind));
                let basis1 = space::rotation(leaf.joint.parent_frame.rotation);
                let axis_world = (parent_tf.rotation * (basis1 * twist_axis)).normalize_or_zero();
                let target_tf = if axis_world == Vec3::ZERO {
                    bind_child_tf
                } else if leaf.joint.slide.is_some() {
                    Transform {
                        position: bind_child_tf.position + axis_world * sync.door_angle,
                        rotation: bind_child_tf.rotation,
                        scale: Vec3::ONE,
                    }
                } else {
                    let anchor = space::position(leaf.joint.parent_frame.translation);
                    let pivot_world = space::transform_point(&parent_tf, anchor);
                    let rot = Quat::from_axis_angle(axis_world, sync.door_angle);
                    Transform {
                        position: pivot_world + rot * (bind_child_tf.position - pivot_world),
                        rotation: (rot * bind_child_tf.rotation).normalize(),
                        scale: Vec3::ONE,
                    }
                };
                if let Some(b) = self.jolt.body_mut(leaf.body)
                    && ((b.position - target_tf.position).length_sq() > 1e-6
                        || b.orientation.dot(target_tf.rotation).abs() < 0.999_99
                        || b.inv_mass > KINEMATIC_INV_MASS * 2.0)
                {
                    b.inv_mass = KINEMATIC_INV_MASS;
                    b.gravity_scale = 0.0;
                    b.locked_axes = ALL_LOCKED_AXES;
                    b.velocity = Vec3::ZERO;
                    b.angular_velocity = Vec3::ZERO;
                    b.sleeping = true;
                    b.position = target_tf.position;
                    b.orientation = target_tf.rotation;
                    b.prev_orientation = target_tf.rotation;
                    moved_kinematic = true;
                    if let Some(sk_idx) = sp.skinned_index
                        && let Some(sk) = self.skinned_shells.get_mut(sk_idx)
                    {
                        sk.force_dirty = true;
                    }
                }
            }

            let root_tf = sp.root_transform;
            if (sync.anim_active || !sync.cycle_anim.is_empty())
                && let Some(ref mut anim) = sp.animated
            {
                any_active_anim = true;
                let local_keys: Option<Vec<Key>> = if !sync.cycle_anim.is_empty() {
                    if anim.last_cycle != sync.cycle_anim {
                        anim.last_cycle.clone_from(&sync.cycle_anim);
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
                        if let Some(bone_idx) =
                            anim.skeleton.names.iter().position(|n| n == track_name)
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
                    for &(bone_idx, body_h) in &anim.bodies {
                        let target_tf =
                            root_tf.mul_transform(&bone_transform(&world_pose[bone_idx]));
                        if let Some(b) = self.jolt.body_mut(body_h) {
                            b.inv_mass = KINEMATIC_INV_MASS;
                            b.gravity_scale = 0.0;
                            b.locked_axes = ALL_LOCKED_AXES;
                            b.velocity = Vec3::ZERO;
                            b.angular_velocity = Vec3::ZERO;
                            b.sleeping = true;
                            b.position = target_tf.position;
                            b.orientation = target_tf.rotation;
                            b.prev_orientation = target_tf.rotation;
                            moved_kinematic = true;
                        }
                    }
                    if let Some(sk_idx) = sp.skinned_index
                        && let Some(sk) = self.skinned_shells.get_mut(sk_idx)
                    {
                        for &(bone_idx, body_bone) in &anim.child_bones {
                            let rel = relative(&world_pose[bone_idx], &world_pose[body_bone]);
                            sk.bone_local_in_body[bone_idx] = bone_transform(&rel);
                        }
                        for &bone_idx in &anim.stay_bones {
                            sk.stay_world[bone_idx] =
                                root_tf.mul_transform(&bone_transform(&world_pose[bone_idx]));
                        }
                        sk.force_dirty = true;
                    }
                }
            }
        }

        self.has_active_script_motion = moved_kinematic || any_active_anim;
        if moved_kinematic {
            self.jolt.rebuild_broadphase();
        }
    }

    /// Synchronizes dynamic rigid-body `Transform`s, swinging lamp lights, and
    /// awake multi-body skeletal `Shell` deformable meshes into `ctx`.
    pub fn sync_visuals(&mut self, props_visible: bool, ctx: &mut EngineContext) {
        for e in self.expired_entities.drain(..) {
            ctx.world.despawn(e);
        }
        let tick = ctx.world.tick;

        for rv in &self.rigid_visuals {
            let Some(b) = self.jolt.body(rv.body) else {
                continue;
            };
            if b.sleeping {
                continue;
            }
            let body_tf = Transform {
                position: b.position,
                rotation: b.orientation,
                scale: Vec3::ONE,
            };
            let world_tf = body_tf.mul_transform(&rv.local_offset);
            ctx.world
                .transforms
                .insert_tracked(rv.render_entity, world_tf, tick);
        }

        let eye = ctx.environment.camera_eye;
        let cam_fwd = (ctx.environment.camera_target - eye).normalize_or_zero();

        for sk in &mut self.skinned_shells {
            let forced = sk.force_dirty;
            let any_moved = forced
                || sk.bodies.iter().enumerate().any(|(idx, &h)| {
                    self.jolt.body(h).is_some_and(|b| {
                        !b.sleeping && {
                            let (lp, lr) = sk.last_poses[idx];
                            (b.position - lp).length_sq() > 1e-5
                                || b.orientation.dot(lr).abs() < 0.99995
                        }
                    })
                });
            if !any_moved {
                continue;
            }
            sk.force_dirty = false;

            let Some(&first_handle) = sk.bodies.first() else {
                continue;
            };
            let Some(first_body) = self.jolt.body(first_handle) else {
                continue;
            };
            let first_tf = Transform {
                position: first_body.position,
                rotation: first_body.orientation,
                scale: Vec3::ONE,
            };
            let inv_first = space::invert_transform(&first_tf);

            let to_shell = first_tf.position - eye;
            let dist_sq = to_shell.length_sq();
            let in_view =
                dist_sq <= 35.0 * 35.0 && (dist_sq <= 16.0 || to_shell.dot(cam_fwd) > -1.5);
            let do_refit =
                forced || (in_view && crate::models::try_take_blas_refit_budget(sk.parts.len()));

            let palette = if do_refit && !sk.parts.is_empty() {
                for (idx, &h) in sk.bodies.iter().enumerate() {
                    if let Some(b) = self.jolt.body(h) {
                        sk.last_poses[idx] = (b.position, b.orientation);
                    }
                }
                let mut model_bones = Vec::with_capacity(sk.body_of_bone.len());
                for bone_idx in 0..sk.body_of_bone.len() {
                    if sk.removed_bones[bone_idx] {
                        model_bones.push(Transform {
                            position: Vec3::ZERO,
                            rotation: Quat::IDENTITY,
                            scale: Vec3::ZERO,
                        });
                        continue;
                    }
                    let world_bone = match sk.body_of_bone[bone_idx] {
                        Some(b_idx) => {
                            let b_tf = sk
                                .bodies
                                .get(b_idx)
                                .and_then(|&h| self.jolt.body(h))
                                .map_or(first_tf, |b| Transform {
                                    position: b.position,
                                    rotation: b.orientation,
                                    scale: Vec3::ONE,
                                });
                            b_tf.mul_transform(&sk.bone_local_in_body[bone_idx])
                        }
                        None => sk.stay_world[bone_idx],
                    };
                    model_bones.push(inv_first.mul_transform(&world_bone));
                }
                Some(models::build_skinning_palette(
                    &model_bones,
                    &sk.inverse_bindposes,
                ))
            } else {
                None
            };

            for part in &mut sk.parts {
                ctx.world
                    .transforms
                    .insert_tracked(part.render_entity, first_tf, tick);
                if ctx
                    .world
                    .renderables
                    .get(part.render_entity)
                    .is_some_and(|r| r.visible != props_visible)
                    && let Some(r) = ctx
                        .world
                        .renderables
                        .get_mut_tracked(part.render_entity, tick)
                {
                    r.visible = props_visible;
                }
                if let Some(ref pal) = palette {
                    part.apply_palette(pal, &mut ctx.assets);
                }
            }

            for lamp in &sk.attached_lamps {
                if let Some(b) = sk
                    .bodies
                    .get(lamp.body_index)
                    .and_then(|&h| self.jolt.body(h))
                {
                    let b_tf = Transform {
                        position: b.position,
                        rotation: b.orientation,
                        scale: Vec3::ONE,
                    };
                    let l_tf = b_tf.mul_transform(&lamp.local_in_body);
                    ctx.world
                        .transforms
                        .insert_tracked(lamp.light_entity, l_tf, tick);
                }
            }
        }
    }

    pub fn set_props_visible(&self, visible: bool, ctx: &mut EngineContext) {
        let tick = ctx.world.tick;
        for d in &self.damageables {
            for &e in &d.render_entities {
                if let Some(r) = ctx.world.renderables.get_mut_tracked(e, tick) {
                    r.visible = visible;
                }
            }
        }
    }

    pub fn despawn_all(self, ctx: &mut EngineContext) {
        for d in self.damageables {
            for e in d.render_entities.into_iter().chain(d.light_entities) {
                ctx.world.despawn(e);
            }
        }
        for deb in self.debris {
            for e in deb.entities {
                ctx.world.despawn(e);
            }
        }
        for e in self.expired_entities {
            ctx.world.despawn(e);
        }
    }
}

fn build_hanging_lamp(
    state: &HangingLampState,
    ambient: bool,
    settings: LampSettings,
) -> Option<Lamp> {
    if state.health <= 0.0 {
        return None;
    }
    if ambient {
        if state.flags & lamp_flags::POINT_AMBIENT == 0
            || state.ambient_radius <= 0.0
            || state.ambient_power <= 0.0
        {
            return None;
        }
        let light = LevelLight {
            light_type: 1,
            color: state.light_colour().map(|c| c * state.ambient_power),
            range: state.ambient_radius * 100.0,
            ..LevelLight::default()
        };
        Some(Lamp::new(
            0,
            &light,
            LampSettings {
                shadows: false,
                ..settings
            },
            1.0,
            true,
        ))
    } else {
        if state.range <= 0.0 {
            return None;
        }
        let is_spot = state.flags & lamp_flags::TYPE_SPOT != 0;
        // Monorok a98aaa8's TLAS shadow ray does not yet mask out `Renderable::cast_shadows = false`,
        // so keeping `shadows = false` on `.ogf` hanging fixtures prevents bulb/cage self-occlusion
        // while static `level.light`s (`lamps.rs`) cast full ray-traced room shadows.
        let _ = settings.shadows;
        let shadows = false;
        let light = LevelLight {
            light_type: if is_spot { 2 } else { 1 },
            color: state.light_colour(),
            range: state.range * 100.0,
            theta: state.spot_cone_angle * 0.5,
            ..LevelLight::default()
        };
        Some(Lamp::new(
            0,
            &light,
            LampSettings {
                shadows,
                ..settings
            },
            1.0,
            true,
        ))
    }
}

fn spawn_hanging_light_entity(
    world: &mut monorok::ecs::World,
    lamp: &Lamp,
    is_spot: bool,
    cone_angle_rad: f32,
    place: Transform,
) -> Entity {
    let ent = world.spawn();
    world.transforms.insert_tracked(ent, place, world.tick);
    let outer = (cone_angle_rad.to_degrees().clamp(1.0, 120.0) * 0.5).to_radians();
    world.insert_custom(
        ent,
        LevelLamp {
            lamp: lamp.clone(),
            is_spot,
            outer_cone_rad: outer,
            switched_off: false,
        },
    );
    ent
}

/// Pure helper kept for compatibility with callers passing `&LevelLight`.
#[must_use]
pub fn is_directional_sun(light: &LevelLight) -> bool {
    light.light_type == 3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_collision_layers_prevent_self_collision_but_hit_world_and_props() {
        let world_layer = CollisionLayers::new(LAYER_WORLD, u32::MAX);
        let prop_layer = CollisionLayers::new(LAYER_SINGLE_PROP, u32::MAX);
        let shell_0 = shell_collision_layers(0);
        let shell_1 = shell_collision_layers(1);

        // Two bones in the same articulated shell never fight each other.
        assert!(!shell_0.interacts_with(shell_0));
        // Both still collide with the world, single props, and other shells!
        assert!(shell_0.interacts_with(world_layer));
        assert!(shell_0.interacts_with(prop_layer));
        assert!(shell_0.interacts_with(shell_1));
    }

    #[test]
    fn cylinder_rotation_arc_aligns_y_axis_to_target_direction() {
        for target in [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::Z,
            Vec3::new(0.4, -0.7, 0.5).normalize_or_zero(),
        ] {
            let q = quat_from_rotation_arc(Vec3::Y, target);
            let aligned = q * Vec3::Y;
            assert!(
                (aligned - target).length() < 1e-4,
                "expected {target:?}, got {aligned:?}"
            );
        }
    }

    #[test]
    fn static_trimesh_catches_falling_box_prop_and_preserves_material() {
        let mut lp = LevelPhysics::new(None);
        let floor = lp.add_static_collider(
            Transform::IDENTITY,
            StaticColliderShape::TriMesh {
                vertices: vec![
                    Vec3::new(-5.0, 0.0, -5.0),
                    Vec3::new(5.0, 0.0, 5.0),
                    Vec3::new(5.0, 0.0, -5.0),
                    Vec3::new(-5.0, 0.0, 5.0),
                ],
                indices: vec![[0, 1, 2], [0, 3, 1]],
            },
            None,
        );

        let crate_body = lp.jolt.add_shaped_body(
            RigidBodyDesc {
                position: Vec3::new(0.0, 1.0, 0.0),
                velocity: Vec3::ZERO,
                half_extents: Vec3::splat(0.25),
                inv_mass: 1.0 / 5.0,
                restitution: 0.0,
                friction: 0.6,
            },
            ColliderShape::Box {
                half_extents: Vec3::splat(0.25),
            },
        );
        for _ in 0..90 {
            lp.jolt.step_deterministic(1.0 / 60.0);
        }
        let y = lp.jolt.body(crate_body).unwrap().position.y;
        assert!(
            y > 0.20 && y < 0.50,
            "falling crate should rest on static TriMesh floor (y = {y})"
        );

        let (hit, _, _) = lp
            .cast_ray_material(
                Vec3::new(2.0, 2.0, 0.0),
                Vec3::NEG_Y,
                10.0,
                SpatialQueryFilter::DEFAULT,
            )
            .unwrap();
        assert_eq!(hit.body, floor);
        assert!((hit.distance - 2.0).abs() < 1e-3);
    }

    #[test]
    fn breakable_multi_shard_window_pane_shatters_dynamically_when_shot() {
        use noolith_data::mesh::MeshBone;
        use noolith_game::physics::BreakableConfig;

        let mut lp = LevelPhysics::new(None);
        let mut ctx = EngineContext::default();
        let skeleton = Skeleton::of(&[
            MeshBone {
                name: "root".to_owned(),
                parent: -1,
                position: [0.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
            },
            MeshBone {
                name: "shard".to_owned(),
                parent: 0,
                position: [0.0, 0.0, 30.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
            },
        ]);
        let box_shape = vec![BodyShape::Box {
            at: Key::IDENTITY,
            half: [2.0, 15.0, 15.0],
        }];
        let shell = Shell {
            bodies: vec![
                noolith_game::physics::ShellBody {
                    bone: 0,
                    shapes: box_shape.clone(),
                    material: "objects/glass".to_owned(),
                    mass: 1.0,
                    fixed: false,
                    remove_after_break: false,
                },
                noolith_game::physics::ShellBody {
                    bone: 1,
                    shapes: box_shape,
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
        let placed = PlacedPhysic {
            model: 0,
            transform: Transform::from_position(Vec3::new(0.0, 2.0, 0.0)),
            shell: Some(Arc::new(shell)),
            mass: 2.0,
            awake: false,
            simulate: false,
            lamp: None,
            breakable: Some(BreakableSpawn {
                health: 0.5,
                config: BreakableConfig {
                    remove_time: 1.5,
                    hit_break_threshold: 0.2,
                    ..BreakableConfig::default()
                },
            }),
            pose: None,
            velocity: Vec3::ZERO,
        };
        let spawned = lp.spawn_physic_object(
            &model,
            &placed,
            &[],
            &[],
            &[],
            &[],
            &[],
            None,
            true,
            &mut ctx,
        );
        assert_eq!(spawned.bodies.len(), 2);
        // Intact: window shards have inv_mass == 0.0 and remain in frame.
        assert_eq!(lp.jolt.body(spawned.bodies[0]).unwrap().inv_mass, 0.0);

        let mut models = RuntimeModels::default();
        lp.apply_hit(
            PropHit {
                body: spawned.bodies[0],
                point: Vec3::new(0.0, 2.0, 0.0),
                hit: Hit {
                    kind: HitType::FireWound,
                    power: 1.0,
                    impulse: 25.0,
                    direction: [0.0, 0.0, 1.0],
                    ..Hit::default()
                },
            },
            Path::new("."),
            &DrawSettings::default(),
            &mut models,
            &mut ctx,
        );

        // Shattered: shards wake dynamically and fall!
        assert!(lp.jolt.body(spawned.bodies[0]).unwrap().inv_mass > 0.0);
        assert!(lp.jolt.body(spawned.bodies[1]).unwrap().inv_mass > 0.0);
    }
}
