//! The physics of the level's loose objects: boxes, barrels, doors on their
//! hinges, lamps on their chains (X-Ray's `CPhysicObject` and
//! `CHangingLamp`). The plain part of NoolithPhysics.cpp and of the spawn
//! states in NoolithServerEntities.cpp, on the `unreal-last` branch.
//!
//! - [`PhysicsLibrary`] is a converted game's physics.json: every skeleton
//!   model's bones with their collision shape, the joint to their parent and
//!   their mass (the models' `OGF_S_IKDATA`).
//! - [`Shell::build`] is X-Ray's physics shell for a skeleton
//!   (`CPHShell::AddElementRecursive`, PHShellBuildJoint.h): a body for the
//!   root and for every bone with a shape and a joint; a bone with a rigid
//!   joint adds its shape to its parent's body; hinges, ball joints and
//!   three-axis joints with the bone's limits; fixed bones held still. Unreal
//!   made a physics asset of it; the front end makes its physics' bodies and
//!   joints of this.
//! - [`PhysicObjectState`] and [`HangingLampState`] are the server entities'
//!   states (`CSE_ALifeObjectPhysic`, `CSE_ALifeObjectHangingLamp`), read as
//!   their `STATE_Read` does.
//!
//! Everything is in the converter's space (cm), in the frames of the bones,
//! as physics.json and the skeleton have it.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::path::Path;

use noolith_data::chunks::{ByteReader, ReadError};
use noolith_data::game::combat::random_int;
use noolith_data::game::server_entities::{AlifeObjectState, read_alife_object_state};
use noolith_data::game_materials::{GameMaterial, GameMaterialLibrary};
use noolith_data::ini::{DiskFiles, Ini, IniFiles};
use noolith_data::json::{JsonValue, parse_json, read_text_file};
use noolith_data::text::atof;

use crate::animation::{Key, Skeleton};
use crate::environment::config_dir;

type V3 = [f32; 3];
type Quat = [f32; 4];

const IDENTITY: Quat = [0.0, 0.0, 0.0, 1.0];

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn unit(a: V3, fallback: V3) -> V3 {
    let size = dot(a, a).sqrt();
    if size > 1e-8 {
        scale(a, 1.0 / size)
    } else {
        fallback
    }
}

/// The rotation of doing `b`, then `a`.
fn mul(a: Quat, b: Quat) -> Quat {
    let (av, bv) = ([a[0], a[1], a[2]], [b[0], b[1], b[2]]);
    let v = add(add(scale(bv, a[3]), scale(av, b[3])), cross(av, bv));
    [v[0], v[1], v[2], a[3] * b[3] - dot(av, bv)]
}

fn conjugate(q: Quat) -> Quat {
    [-q[0], -q[1], -q[2], q[3]]
}

fn normalized(q: Quat) -> Quat {
    let size = q.iter().map(|c| c * c).sum::<f32>().sqrt();
    if size > 1e-8 {
        q.map(|c| c / size)
    } else {
        IDENTITY
    }
}

/// A vector turned by a rotation.
pub fn rotate(q: Quat, v: V3) -> V3 {
    let u = [q[0], q[1], q[2]];
    let t = scale(cross(u, v), 2.0);
    add(add(v, scale(t, q[3])), cross(u, t))
}

fn axis_angle(axis: V3, angle: f32) -> Quat {
    let half = angle * 0.5;
    let v = scale(axis, half.sin());
    [v[0], v[1], v[2], half.cos()]
}

/// The rotation that takes the axes x, y and z to these.
fn from_axes(x: V3, y: V3, z: V3) -> Quat {
    let trace = x[0] + y[1] + z[2];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [
            (y[2] - z[1]) / s,
            (z[0] - x[2]) / s,
            (x[1] - y[0]) / s,
            s / 4.0,
        ]
    } else if x[0] > y[1] && x[0] > z[2] {
        let s = (1.0 + x[0] - y[1] - z[2]).sqrt() * 2.0;
        [
            s / 4.0,
            (y[0] + x[1]) / s,
            (z[0] + x[2]) / s,
            (y[2] - z[1]) / s,
        ]
    } else if y[1] > z[2] {
        let s = (1.0 + y[1] - x[0] - z[2]).sqrt() * 2.0;
        [
            (y[0] + x[1]) / s,
            s / 4.0,
            (z[1] + y[2]) / s,
            (z[0] - x[2]) / s,
        ]
    } else {
        let s = (1.0 + z[2] - x[0] - y[1]).sqrt() * 2.0;
        [
            (z[0] + x[2]) / s,
            (z[1] + y[2]) / s,
            s / 4.0,
            (x[1] - y[0]) / s,
        ]
    };
    normalized(q)
}

/// `inner`, then `outer`: a transform in a frame, taken out of that frame.
pub fn compose(inner: &Key, outer: &Key) -> Key {
    Key {
        rotation: normalized(mul(outer.rotation, inner.rotation)),
        translation: add(rotate(outer.rotation, inner.translation), outer.translation),
    }
}

/// `key` as seen from `frame` (`FTransform::GetRelativeTransform`).
pub fn relative(key: &Key, frame: &Key) -> Key {
    let back = conjugate(frame.rotation);
    Key {
        rotation: normalized(mul(back, key.rotation)),
        translation: rotate(back, sub(key.translation, frame.translation)),
    }
}

/// Each bone's place in the model in its bind pose (the skeleton lists
/// parents before children).
pub fn bind_pose(skeleton: &Skeleton) -> Vec<Key> {
    posed(skeleton, &skeleton.rest)
}

/// Each bone's place in the model in a pose of each bone in its parent
/// (`Animator::pose`); bones the pose hasn't, in their rest.
pub fn posed(skeleton: &Skeleton, pose: &[Key]) -> Vec<Key> {
    let mut placed: Vec<Key> = Vec::with_capacity(skeleton.len());
    for (index, rest) in skeleton.rest.iter().enumerate() {
        let rest = pose.get(index).unwrap_or(rest);
        placed.push(match skeleton.parents[index] {
            Some(parent) => compose(rest, &placed[parent]),
            None => *rest,
        });
    }
    placed
}

/// The kinds of joint a bone has to its parent (X-Ray's `EJointType`).
pub mod joint {
    pub const RIGID: u32 = 0;
    pub const CLOTH: u32 = 1;
    pub const GENERIC: u32 = 2;
    pub const WHEEL: u32 = 3;
    pub const NONE: u32 = 4;
    pub const SLIDER: u32 = 5;
}

/// A bone's collision shape, in the bone's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoneShape {
    None,
    Box {
        rotation: Quat,
        centre: V3,
        half: V3,
    },
    Sphere {
        centre: V3,
        radius: f32,
    },
    Cylinder {
        centre: V3,
        direction: V3,
        height: f32,
        radius: f32,
    },
}

/// One bone's physics, as the game's model stores it.
#[derive(Clone, Debug, PartialEq)]
pub struct BonePhysics {
    /// Lower case, as the skeleton's.
    pub bone: String,
    pub parent: String,
    /// The game material ("materials\\wood").
    pub material: String,
    pub shape: BoneShape,
    /// `SBoneShape`'s flags: 1 no pickable, 2 removed after a break, 4 no
    /// physics.
    pub shape_flags: u16,
    /// One of [`joint`]'s.
    pub joint: u32,
    /// For each of X-Ray's bone axes (x, y, z): the least and greatest
    /// angle as the editor stores them (radians), the spring and the
    /// damping.
    pub limits: [[f32; 4]; 3],
    pub ik_flags: u32,
    /// N and N m; the joint breaks past them, if `ik_flags` has bit 0.
    pub break_force: f32,
    pub break_torque: f32,
    /// N m: the joint's own friction.
    pub friction: f32,
    /// kg.
    pub mass: f32,
    pub centre_of_mass: V3,
}

impl BonePhysics {
    /// X-Ray's `shape_is_physic`: a shape that takes part in the physics.
    pub fn has_physics_shape(&self) -> bool {
        self.shape != BoneShape::None && self.shape_flags & 4 == 0
    }
}

fn vector(json: Option<&JsonValue>) -> V3 {
    let values = json.map_or(&[][..], JsonValue::array);
    if values.len() < 3 {
        return [0.0; 3];
    }
    [0, 1, 2].map(|i| values[i].as_f64().unwrap_or(0.0) as f32)
}

fn number(json: &JsonValue, field: &str) -> f32 {
    json.number_or(field, 0.0) as f32
}

/// The key physics.json has a model under: "meshes\\dynamics\\box.ogf" and
/// "dynamics/box" are "meshes/dynamics/box"; a level's own models are under
/// "levels/".
pub fn physics_key(model: &str) -> String {
    let mut key = model.to_lowercase().replace('\\', "/").trim().to_owned();
    for extension in [".ogf", ".nmesh"] {
        if key.ends_with(extension) {
            key.truncate(key.len() - extension.len());
        }
    }
    if !key.starts_with("meshes/") && !key.starts_with("levels/") {
        key.insert_str(0, "meshes/");
    }
    key
}

/// physics.json of a converted game: every skeleton model's bone physics.
#[derive(Clone, Debug, Default)]
pub struct PhysicsLibrary {
    pub version: i32,
    models: HashMap<String, Vec<BonePhysics>>,
}

impl PhysicsLibrary {
    /// The library of physics.json's text; `None` if it isn't JSON.
    pub fn parse(text: &str) -> Option<PhysicsLibrary> {
        let json = parse_json(text)?;
        let mut library = PhysicsLibrary {
            version: number(&json, "version") as i32,
            models: HashMap::new(),
        };
        let Some(models) = json.find("models") else {
            return Some(library);
        };
        for (model, bones) in models.members() {
            let bones = bones
                .array()
                .iter()
                .filter(|bone| bone.is_object())
                .map(|o| {
                    let kind = number(o, "shape") as u16;
                    let shape = match (kind, o.find("box"), o.find("sphere"), o.find("cylinder")) {
                        (1, Some(shape), _, _) => {
                            let q = shape.find("rotation").map_or(&[][..], JsonValue::array);
                            let rotation = if q.len() == 4 {
                                normalized(
                                    [0, 1, 2, 3].map(|i| q[i].as_f64().unwrap_or(0.0) as f32),
                                )
                            } else {
                                IDENTITY
                            };
                            BoneShape::Box {
                                rotation,
                                centre: vector(shape.find("center")),
                                half: vector(shape.find("half")).map(f32::abs),
                            }
                        }
                        (2, _, Some(shape), _) => BoneShape::Sphere {
                            centre: vector(shape.find("center")),
                            radius: number(shape, "radius"),
                        },
                        (3, _, _, Some(shape)) => BoneShape::Cylinder {
                            centre: vector(shape.find("center")),
                            direction: vector(shape.find("direction")),
                            height: number(shape, "height"),
                            radius: number(shape, "radius"),
                        },
                        _ => BoneShape::None,
                    };
                    let mut limits = [[0.0; 4]; 3];
                    let axes = o.find("limits").map_or(&[][..], JsonValue::array);
                    for (axis, values) in axes.iter().take(3).enumerate() {
                        for (k, value) in values.array().iter().take(4).enumerate() {
                            limits[axis][k] = value.as_f64().unwrap_or(0.0) as f32;
                        }
                    }
                    BonePhysics {
                        bone: o.string_or("name", "").to_lowercase(),
                        parent: o.string_or("parent", "").to_lowercase(),
                        material: o.string_or("material", ""),
                        shape,
                        shape_flags: number(o, "shapeFlags") as u16,
                        joint: number(o, "joint") as u32,
                        limits,
                        ik_flags: number(o, "ikFlags") as u32,
                        break_force: number(o, "breakForce"),
                        break_torque: number(o, "breakTorque"),
                        friction: number(o, "friction"),
                        mass: number(o, "mass"),
                        centre_of_mass: vector(o.find("centerOfMass")),
                    }
                })
                .collect();
            library.models.insert(model.to_lowercase(), bones);
        }
        Some(library)
    }

    /// The library of a converted game; `None` if it has no physics.json
    /// (converted before it existed).
    pub fn read(game: &Path) -> Option<PhysicsLibrary> {
        let file = game.join("physics.json");
        file.is_file()
            .then(|| PhysicsLibrary::parse(&read_text_file(&file)))
            .flatten()
    }

    /// The physics of a model ("meshes/dynamics/box/box_wood_01").
    pub fn find(&self, model: &str) -> Option<&[BonePhysics]> {
        self.models.get(&physics_key(model)).map(Vec::as_slice)
    }
}

/// How a physic object's shell is built (X-Ray's `EPOType`, with the spawn's
/// fixed bones).
#[derive(Clone, Debug, PartialEq)]
pub struct ShellSettings {
    /// 0 box, 1 fixed chain, 2 free chain, 3 skeleton.
    pub kind: u32,
    /// kg: the box's mass, or a chain's total mass (0: the bones' own).
    pub mass: f32,
    /// Held still: a door's frame, the hook of a hanging lamp. Lower case.
    pub fixed_bones: Vec<String>,
}

impl Default for ShellSettings {
    fn default() -> ShellSettings {
        ShellSettings {
            kind: 3,
            mass: 0.0,
            fixed_bones: Vec::new(),
        }
    }
}

impl ShellSettings {
    /// The fixed bones of a spawn's comma-separated list.
    pub fn fixed_bones_of(list: &str) -> Vec<String> {
        list.split(',')
            .map(|name| name.trim().to_lowercase())
            .filter(|name| !name.is_empty())
            .collect()
    }
}

/// A shape of a body, in the body's frame (its bone's).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BodyShape {
    /// A box of these half sizes, placed by `at`.
    Box {
        at: Key,
        half: V3,
    },
    Sphere {
        centre: V3,
        radius: f32,
    },
    /// A true cylinder (X-Ray's dCylinder) along `direction`.
    Cylinder {
        centre: V3,
        direction: V3,
        half_height: f32,
        radius: f32,
    },
}

/// One body of a shell: the bone it moves (with every bone rigid to it), its
/// shapes, its game material name, and its mass.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellBody {
    pub bone: usize,
    pub shapes: Vec<BodyShape>,
    /// The game material name ("materials/metal", "objects/large_furniture"),
    /// or empty when the bone names none.
    pub material: String,
    /// kg.
    pub mass: f32,
    /// Held still.
    pub fixed: bool,
    /// `SBoneShape::sfRemoveAfterBreak` (`shape_flags & 2 != 0`): hidden and
    /// removed from collision when its joint snaps.
    pub remove_after_break: bool,
}

/// Fallback material for dynamic objects whose model names none.
pub const DEFAULT_OBJECT_MATERIAL: &str = "default_object";
/// Minimum approaching normal speed (m/s) for a collision sound.
pub const MIN_IMPACT_SPEED: f32 = 1.2;
/// Approaching normal speed (m/s) at which a collision sound reaches full volume.
pub const MAX_IMPACT_SPEED: f32 = 8.0;
/// Minimum approaching normal speed (m/s) for collision particles.
pub const PARTICLE_IMPACT_SPEED: f32 = 2.0;
/// Minimum approaching normal speed (m/s) for collision surface marks.
pub const MARK_IMPACT_SPEED: f32 = 3.5;

/// Resolved physical contact parameters of a [`GameMaterial`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialPhysics {
    pub material: Option<usize>,
    pub friction: f32,
    pub restitution: f32,
}

impl Default for MaterialPhysics {
    fn default() -> Self {
        MaterialPhysics {
            material: None,
            friction: 0.5,
            restitution: 0.0,
        }
    }
}

/// Maps a known [`GameMaterial`] index in `library` to dry friction and bounce.
pub fn material_physics_at(library: &GameMaterialLibrary, index: usize) -> MaterialPhysics {
    let Some(m) = library.materials().get(index) else {
        return MaterialPhysics::default();
    };
    let friction = (m.friction.max(0.0) * 0.6).clamp(0.0, 2.0);
    let restitution = if m.flags & GameMaterial::BOUNCEABLE != 0 {
        (if m.bouncing > 0.0 { m.bouncing } else { 0.35 }).clamp(0.0, 0.9)
    } else {
        0.0
    };
    MaterialPhysics {
        material: Some(index),
        friction,
        restitution,
    }
}

/// Resolves a body's game material name against `library` (falling back to
/// `default_object` or `default`) and computes its contact friction and bounce.
pub fn material_physics(library: Option<&GameMaterialLibrary>, name: &str) -> MaterialPhysics {
    let Some(library) = library else {
        return MaterialPhysics::default();
    };
    let index = (!name.is_empty())
        .then(|| library.index_of(name))
        .flatten()
        .or_else(|| library.index_of(DEFAULT_OBJECT_MATERIAL))
        .or_else(|| library.index_of("default"));
    match index {
        Some(index) => material_physics_at(library, index),
        None => MaterialPhysics::default(),
    }
}

/// Sound, particle, and wallmark effects triggered by a physics contact.
#[derive(Clone, Debug, PartialEq)]
pub struct ImpactEffect {
    pub sound: Option<String>,
    pub particles: Option<String>,
    pub mark: Option<String>,
    pub volume: f32,
}

fn pick_entry(list: &[String]) -> Option<String> {
    let count = i32::try_from(list.len()).ok().filter(|&n| n > 0)?;
    usize::try_from(random_int(count))
        .ok()
        .and_then(|idx| list.get(idx))
        .cloned()
}

/// Evaluates `SGameMtlPair` impact effects for two colliding materials meeting
/// at `normal_speed` (m/s). Returns `None` below [`MIN_IMPACT_SPEED`] or when
/// the pair defines no effects.
pub fn collision_impact(
    library: &GameMaterialLibrary,
    mtl_a: Option<usize>,
    mtl_b: Option<usize>,
    normal_speed: f32,
) -> Option<ImpactEffect> {
    if normal_speed < MIN_IMPACT_SPEED {
        return None;
    }
    let (a, b) = mtl_a.zip(mtl_b)?;
    let pair = library.pair(a, b)?;
    let volume = ((normal_speed - MIN_IMPACT_SPEED) / (MAX_IMPACT_SPEED - MIN_IMPACT_SPEED))
        .clamp(0.08, 1.0);
    let sound = pick_entry(&pair.collide_sounds);
    let particles = (normal_speed >= PARTICLE_IMPACT_SPEED)
        .then(|| pick_entry(&pair.collide_particles))
        .flatten();
    let suppress_wm = [a, b]
        .into_iter()
        .filter_map(|i| library.materials().get(i))
        .any(|m| m.flags & GameMaterial::SUPPRESS_WALLMARKS != 0);
    let mark = (normal_speed >= MARK_IMPACT_SPEED && !suppress_wm)
        .then(|| pick_entry(&pair.collide_marks))
        .flatten();
    if sound.is_none() && particles.is_none() && mark.is_none() {
        return None;
    }
    Some(ImpactEffect {
        sound,
        particles,
        mark,
        volume,
    })
}

/// Evaluates breaking sound and particle effects for a material when a joint
/// snaps or a brittle object shatters. Ignores `creatures\*` pairs (where
/// X-Ray reuses `breaking_sounds` for running footsteps) and falls back to the
/// material's pair with `default`.
pub fn breaking_effects(
    library: &GameMaterialLibrary,
    mtl: Option<usize>,
) -> (Option<String>, Option<String>) {
    let Some(idx) = mtl else {
        return (None, None);
    };
    let is_creature = |name: &str| {
        let lower = name.to_ascii_lowercase();
        lower.starts_with("creatures\\") || lower.starts_with("creatures/")
    };
    let materials = library.materials();
    let Some(own) = materials.get(idx) else {
        return (None, None);
    };
    let mut sound = None;
    if !is_creature(&own.name) {
        if let Some(self_pair) = library.pair(idx, idx)
            && !self_pair.breaking_sounds.is_empty()
        {
            sound = pick_entry(&self_pair.breaking_sounds);
        }
        if sound.is_none() {
            for (other_idx, other) in materials.iter().enumerate() {
                if is_creature(&other.name) {
                    continue;
                }
                if let Some(pair) = library.pair(idx, other_idx)
                    && !pair.breaking_sounds.is_empty()
                {
                    sound = pick_entry(&pair.breaking_sounds);
                    break;
                }
            }
        }
    }
    let default_pair = library
        .index_of("default")
        .and_then(|def| library.pair(idx, def))
        .or_else(|| library.pair(idx, idx));
    if sound.is_none()
        && let Some(pair) = default_pair
    {
        sound = pick_entry(&pair.collide_sounds);
    }
    let particles = default_pair.and_then(|pair| pick_entry(&pair.collide_particles));
    (sound, particles)
}

/// How far a joint lets an axis move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AxisMotion {
    Locked,
    Free,
    /// This far either way from the middle (radians).
    Limited(f32),
}

/// A joint between two bodies (`BuildJoint`). Each body has a frame the
/// joint holds together: the child's at its bone's origin, with its x along
/// the joint's twist axis; the parent's the same in the bind pose, turned to
/// the middle of each limited range, as the limits here are the same either
/// way.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellJoint {
    /// Indices into the shell's bodies.
    pub body: usize,
    pub parent: usize,
    /// The child's frame, in the child body's.
    pub frame: Quat,
    /// The parent's frame, in the parent body's.
    pub parent_frame: Key,
    /// About the frame's x (the twist), y and z.
    pub angular: [AxisMotion; 3],
    /// Along the frame's x: how far either way (cm), if it slides.
    pub slide: Option<f32>,
    /// N and N m: the joint breaks past them.
    pub break_force: Option<f32>,
    pub break_torque: Option<f32>,
    /// N m: the most the joint holds still with.
    pub friction: f32,
}

/// X-Ray's physics shell for a model.
#[derive(Clone, Debug, PartialEq)]
pub struct Shell {
    pub bodies: Vec<ShellBody>,
    pub joints: Vec<ShellJoint>,
    /// The body each bone moves with, if any.
    pub body_of_bone: Vec<Option<usize>>,
}

/// An X-Ray bone axis (0 x, 1 y, 2 z) in the converter's bone frame:
/// (x, y, z) is (z, x, y) there.
fn xray_axis(axis: usize) -> V3 {
    match axis {
        0 => [0.0, 1.0, 0.0],
        1 => [0.0, 0.0, 1.0],
        _ => [1.0, 0.0, 0.0],
    }
}

/// A joint axis' limits, child relative to parent (the editor's values;
/// X-Ray's engine negates them for ODE).
#[derive(Clone, Copy, Debug, Default)]
struct Limit {
    low: f32,
    high: f32,
}

impl Limit {
    /// X-Ray's `fsimilar`.
    fn locked(self) -> bool {
        (self.low - self.high).abs() < 1e-4
    }

    /// X-Ray's `IsFreeRLimit`.
    fn free(self) -> bool {
        self.high - self.low >= 2.0 * PI
    }

    fn middle(self) -> f32 {
        0.5 * (self.low + self.high)
    }

    fn motion(self) -> AxisMotion {
        if self.free() {
            AxisMotion::Free
        } else if self.locked() {
            AxisMotion::Locked
        } else {
            let half = (0.5 * (self.high - self.low))
                .to_degrees()
                .clamp(0.5, 179.0);
            AxisMotion::Limited(half.to_radians())
        }
    }
}

struct Element<'a> {
    bone: usize,
    /// The element it hangs from; `None` for a root or a free one.
    parent: Option<usize>,
    joint: Option<&'a BonePhysics>,
    shapes: Vec<BodyShape>,
    material: String,
    mass: f32,
    fixed: bool,
    remove_after_break: bool,
}

fn placed_shape(bone: &BonePhysics, bone_in_body: &Key) -> Option<BodyShape> {
    Some(match bone.shape {
        BoneShape::None => return None,
        BoneShape::Box {
            rotation,
            centre,
            half,
        } => BodyShape::Box {
            at: compose(
                &Key {
                    rotation,
                    translation: centre,
                },
                bone_in_body,
            ),
            half: half.map(|side| side.max(0.25)),
        },
        BoneShape::Sphere { centre, radius } => BodyShape::Sphere {
            centre: compose(
                &Key {
                    rotation: IDENTITY,
                    translation: centre,
                },
                bone_in_body,
            )
            .translation,
            radius: radius.max(0.25),
        },
        BoneShape::Cylinder {
            centre,
            direction,
            height,
            radius,
        } => BodyShape::Cylinder {
            centre: add(
                rotate(bone_in_body.rotation, centre),
                bone_in_body.translation,
            ),
            direction: rotate(bone_in_body.rotation, unit(direction, [0.0, 0.0, 1.0])),
            half_height: (0.5 * height).max(0.25),
            radius: radius.max(0.25),
        },
    })
}

impl Shell {
    /// The shell of a skeleton with its bones' physics, built as the spawn
    /// says. `bounds` are the model's (in its own space), for X-Ray's box
    /// type. `None` if nothing in it has a shape.
    pub fn build(
        skeleton: &Skeleton,
        bones: &[BonePhysics],
        settings: &ShellSettings,
        bounds: (V3, V3),
    ) -> Option<Shell> {
        let count = skeleton.len();
        if count == 0 {
            return None;
        }
        let placed = bind_pose(skeleton);
        let by_name: HashMap<&str, &BonePhysics> = bones
            .iter()
            .map(|bone| (bone.bone.as_str(), bone))
            .collect();
        let mut elements: Vec<Element> = Vec::new();
        let mut element_of: Vec<Option<usize>> = vec![None; count];

        if settings.kind == 0 {
            // X-Ray's box shell (P_build_SimpleShell): one box round the
            // model, on the root bone.
            let (min, max) = bounds;
            let centre = Key {
                rotation: IDENTITY,
                translation: scale(add(min, max), 0.5),
            };
            elements.push(Element {
                bone: 0,
                parent: None,
                joint: None,
                shapes: vec![BodyShape::Box {
                    at: relative(&centre, &placed[0]),
                    half: scale(sub(max, min), 0.5),
                }],
                material: bones
                    .iter()
                    .find(|b| !b.material.is_empty())
                    .map(|b| b.material.clone())
                    .unwrap_or_default(),
                mass: if settings.mass > 0.0 {
                    settings.mass
                } else {
                    10.0
                },
                fixed: false,
                remove_after_break: false,
            });
            element_of.fill(Some(0));
        } else {
            // CPHShell::AddElementRecursive, bone by bone from the root.
            for bone in 0..count {
                let physics = by_name.get(skeleton.names[bone].as_str()).copied();
                let parent_element = skeleton.parents[bone].and_then(|parent| element_of[parent]);
                let shaped = physics.filter(|physics| physics.has_physics_shape());
                element_of[bone] = match (parent_element, shaped) {
                    (None, _) => {
                        elements.push(Element {
                            bone,
                            parent: None,
                            joint: None,
                            shapes: Vec::new(),
                            material: physics.map(|p| p.material.clone()).unwrap_or_default(),
                            mass: 0.0,
                            fixed: false,
                            remove_after_break: physics.is_some_and(|p| p.shape_flags & 2 != 0),
                        });
                        Some(elements.len() - 1)
                    }
                    // A new body; joined to the parent's unless the joint is
                    // "none" (a free part).
                    (Some(parent), Some(physics)) if physics.joint != joint::RIGID => {
                        elements.push(Element {
                            bone,
                            parent: (physics.joint != joint::NONE).then_some(parent),
                            joint: Some(physics),
                            shapes: Vec::new(),
                            material: physics.material.clone(),
                            mass: 0.0,
                            fixed: false,
                            remove_after_break: physics.shape_flags & 2 != 0,
                        });
                        Some(elements.len() - 1)
                    }
                    // Rigid with the parent (with its shape), or no shape.
                    (parent, _) => parent,
                };
                if let (Some(physics), Some(element)) = (shaped, element_of[bone]) {
                    let element = &mut elements[element];
                    let in_body = relative(&placed[bone], &placed[element.bone]);
                    if element.material.is_empty() && !physics.material.is_empty() {
                        element.material = physics.material.clone();
                    }
                    element.shapes.extend(placed_shape(physics, &in_body));
                    element.mass += physics.mass.max(0.0);
                }
            }
            // A chain's mass is the spawn's (CPhysicsShell::setMass1),
            // shared as the bones have it.
            if matches!(settings.kind, 1 | 2) && settings.mass > 0.0 {
                let total: f32 = elements.iter().map(|element| element.mass).sum();
                let even = settings.mass / elements.len() as f32;
                for element in &mut elements {
                    element.mass = if total > 0.0 {
                        element.mass * settings.mass / total
                    } else {
                        even
                    };
                }
            }
        }

        // Fixed bones hold their body still (a fixed chain: its root).
        for fixed in &settings.fixed_bones {
            let bone = skeleton.names.iter().position(|name| name == fixed);
            if let Some(element) = bone.and_then(|bone| element_of[bone]) {
                elements[element].fixed = true;
            }
        }
        if settings.kind == 1
            && let Some(root) = elements.first_mut()
        {
            root.fixed = true;
        }

        // Bodies. An element without a shape (a root bone with none) gets no
        // body and passes its joints on; a fixed one still holds what hangs
        // from it, as X-Ray makes the root's element anyway and fixes it to
        // the world: it gets a body of 1 cm for the joints to hold on to.
        let any_shape = elements.iter().any(|element| !element.shapes.is_empty());
        let mut body_of_element: Vec<Option<usize>> = vec![None; elements.len()];
        let mut bodies = Vec::new();
        for (index, element) in elements.iter_mut().enumerate() {
            if element.shapes.is_empty() {
                if !element.fixed || !any_shape {
                    continue;
                }
                element.shapes.push(BodyShape::Sphere {
                    centre: [0.0; 3],
                    radius: 0.5,
                });
            }
            body_of_element[index] = Some(bodies.len());
            bodies.push(ShellBody {
                bone: element.bone,
                shapes: element.shapes.clone(),
                material: element.material.clone(),
                mass: element.mass.max(0.1),
                fixed: element.fixed,
                remove_after_break: element.remove_after_break,
            });
        }
        if bodies.is_empty() {
            return None;
        }

        // Joints, between bodies.
        let mut joints = Vec::new();
        for (index, element) in elements.iter().enumerate() {
            let mut parent = element.parent;
            while let Some(above) = parent
                && body_of_element[above].is_none()
            {
                parent = elements[above].parent;
            }
            let (Some(body), Some(parent), Some(physics)) =
                (body_of_element[index], parent, element.joint)
            else {
                continue;
            };
            let parent_bone = elements[parent].bone;
            let child_in_parent = relative(&placed[element.bone], &placed[parent_bone]);
            joints.push(build_joint(
                physics,
                body,
                body_of_element[parent].unwrap_or(0),
                &child_in_parent,
            ));
        }
        Some(Shell {
            body_of_bone: element_of
                .iter()
                .map(|element| element.and_then(|element| body_of_element[element]))
                .collect(),
            bodies,
            joints,
        })
    }

    /// The shell of a model, or X-Ray's box round it when none of its bones
    /// has a shape (or it has no bone physics at all and is a box anyway):
    /// `UNoolithPhysicsSubsystem::GetPhysicsAsset`.
    pub fn of_model(
        skeleton: &Skeleton,
        bones: Option<&[BonePhysics]>,
        settings: &ShellSettings,
        bounds: (V3, V3),
    ) -> Option<Shell> {
        if bones.is_none() && settings.kind != 0 {
            return None;
        }
        let bones = bones.unwrap_or(&[]);
        Shell::build(skeleton, bones, settings, bounds).or_else(|| {
            let boxed = ShellSettings {
                kind: 0,
                ..settings.clone()
            };
            (settings.kind != 0)
                .then(|| Shell::build(skeleton, &[], &boxed, bounds))
                .flatten()
        })
    }

    /// True if any joint in the shell has a finite `break_force` or `break_torque`.
    pub fn is_breakable(&self) -> bool {
        self.joints
            .iter()
            .any(|j| j.break_force.is_some() || j.break_torque.is_some())
    }
}

/// PHShellBuildJoint.h's `BuildJoint`, for a bone's joint to the body above.
fn build_joint(
    physics: &BonePhysics,
    body: usize,
    parent: usize,
    child_in_parent: &Key,
) -> ShellJoint {
    let limit = |axis: usize| Limit {
        low: physics.limits[axis][0],
        high: physics.limits[axis][1],
    };
    let free = Limit { low: -PI, high: PI };
    // The joint frame's x, y and z as X-Ray's bone axes; each one's limits,
    // if the joint lets it turn at all.
    let mut axes = [0, 1, 2];
    let mut limits: [Option<Limit>; 3] = [None; 3];
    let mut slide: Option<Limit> = None;
    match physics.joint {
        // A ball: every axis free.
        joint::CLOTH => limits = [Some(free); 3],
        joint::GENERIC => {
            let locked = [0, 1, 2].map(|axis| limit(axis).locked());
            let hinge = match locked {
                [true, true, _] => Some(2),
                [true, _, true] => Some(1),
                [_, true, true] => Some(0),
                _ => None,
            };
            match hinge {
                // The other two stay locked.
                Some(hinge) => {
                    axes = [hinge, (hinge + 1) % 3, (hinge + 2) % 3];
                    limits[0] = Some(limit(hinge));
                }
                // X-Ray's full control joint: each axis limited by its own
                // range.
                None => limits = [0, 1, 2].map(|axis| Some(limit(axis))),
            }
        }
        // A hinge2: turns freely about the bone's z, steers about x within
        // its first limit.
        joint::WHEEL => {
            axes = [2, 0, 1];
            limits[0] = Some(free);
            limits[1] = Some(limit(0));
        }
        // Slides along the bone's x within the first limit (metres), turns
        // about it within the second.
        joint::SLIDER => {
            slide = Some(Limit {
                low: -physics.limits[0][1] * 100.0,
                high: -physics.limits[0][0] * 100.0,
            });
            limits[0] = Some(limit(1));
        }
        _ => {}
    }
    let (twist, swing) = (xray_axis(axes[0]), xray_axis(axes[1]));
    // `FRotationMatrix::MakeFromXY`.
    let z = cross(twist, swing);
    let frame = from_axes(twist, cross(z, twist), z);
    let mut middle = IDENTITY;
    for (k, limit) in limits.iter().enumerate() {
        if let Some(limit) = limit.filter(|limit| !limit.free() && !limit.locked()) {
            middle = mul(middle, axis_angle(xray_axis(axes[k]), limit.middle()));
        }
    }
    let slid = slide.map_or([0.0; 3], |slide| scale(twist, slide.middle()));
    let parent_frame = compose(
        &Key {
            rotation: normalized(mul(middle, frame)),
            translation: slid,
        },
        child_in_parent,
    );
    let breakable = physics.ik_flags & 1 != 0;
    ShellJoint {
        body,
        parent,
        frame,
        parent_frame,
        angular: limits.map(|limit| limit.map_or(AxisMotion::Locked, Limit::motion)),
        slide: slide.map(|slide| {
            if slide.locked() {
                0.0
            } else {
                (0.5 * (slide.high - slide.low)).max(0.1)
            }
        }),
        break_force: (breakable && physics.break_force > 0.0).then_some(physics.break_force),
        break_torque: (breakable && physics.break_torque > 0.0).then_some(physics.break_torque),
        friction: physics.friction.max(0.0),
    }
}

/// `CSE_PHSkeleton`'s flags.
pub const SKELETON_ACTIVE: u8 = 1 << 0;
const SKELETON_SAVED_DATA: u8 = 1 << 2;

/// `CSE_Visual::visual_read`.
fn read_visual(r: &mut ByteReader, version: u16) -> Result<String, ReadError> {
    let visual = r.string_z();
    if version > 103 {
        r.u8()?; // flags
    }
    Ok(visual)
}

/// `CSE_PHSkeleton::STATE_Read`: the startup animation and the flags.
/// `None` if it holds saved bone positions (not read yet).
fn read_skeleton(r: &mut ByteReader) -> Result<Option<(String, u8)>, ReadError> {
    let animation = r.string_z();
    let flags = r.u8()?;
    r.u16()?; // source id
    Ok((flags & SKELETON_SAVED_DATA == 0).then_some((animation, flags)))
}

/// `CSE_ALifeObjectPhysic` (physic_object, doors,
/// physic_destroyable_object).
#[derive(Clone, Debug, PartialEq)]
pub struct PhysicObjectState {
    pub object: AlifeObjectState,
    pub visual: String,
    pub startup_animation: String,
    pub skeleton_flags: u8,
    /// X-Ray's `EPOType`: 0 box, 1 fixed chain, 2 free chain, 3 skeleton.
    pub kind: u32,
    /// kg.
    pub mass: f32,
    /// Comma-separated bone names fixed to the world (a door's frame, a
    /// lamp's hook).
    pub fixed_bones: String,
}

impl Default for PhysicObjectState {
    fn default() -> PhysicObjectState {
        PhysicObjectState {
            object: AlifeObjectState::default(),
            visual: String::new(),
            startup_animation: String::new(),
            skeleton_flags: 0,
            kind: 3,
            mass: 10.0,
            fixed_bones: String::new(),
        }
    }
}

impl PhysicObjectState {
    /// `CSE_ALifeObjectPhysic::STATE_Read`. `None` if the state can't be
    /// read: an unknown layout, or saved physics data it can't skip.
    pub fn read(state: &[u8], version: u16) -> Option<PhysicObjectState> {
        let mut out = PhysicObjectState::default();
        let mut r = ByteReader::new(state);
        let mut read = || -> Result<bool, ReadError> {
            if version >= 14 {
                // The object's data and the visual, once in every version.
                read_alife_object_state(&mut r, version, &mut out.object)?;
                out.visual = read_visual(&mut r, version)?;
            }
            if version >= 64 {
                let Some((animation, flags)) = read_skeleton(&mut r)? else {
                    return Ok(false);
                };
                out.startup_animation = animation;
                out.skeleton_flags = flags;
            }
            out.kind = r.u32()?;
            out.mass = r.f32()?;
            if version > 9 {
                out.fixed_bones = r.string_z();
            }
            if version < 65 && version > 28 {
                out.startup_animation = r.string_z();
            }
            if version < 64 {
                if version > 39 {
                    out.skeleton_flags = r.u8()?;
                }
                if version > 56 {
                    r.u16()?; // source id
                }
            }
            Ok(out.kind <= 3)
        };
        read().ok()?.then_some(out)
    }

    /// How its shell is built.
    pub fn shell_settings(&self) -> ShellSettings {
        ShellSettings {
            kind: self.kind,
            mass: self.mass,
            fixed_bones: ShellSettings::fixed_bones_of(&self.fixed_bones),
        }
    }

    /// Whether it starts moving at once (else it sleeps until touched).
    pub fn awake(&self) -> bool {
        self.skeleton_flags & SKELETON_ACTIVE != 0
    }
}

/// `CSE_ALifeObjectHangingLamp`'s flags.
pub mod lamp {
    pub const PHYSIC: u16 = 1 << 0;
    pub const CAST_SHADOW: u16 = 1 << 1;
    pub const TYPE_SPOT: u16 = 1 << 4;
    pub const POINT_AMBIENT: u16 = 1 << 5;
}

/// `CSE_ALifeObjectHangingLamp`: a lamp with a light on one of its bones,
/// often on a chain or cable.
#[derive(Clone, Debug, PartialEq)]
pub struct HangingLampState {
    pub object: AlifeObjectState,
    pub visual: String,
    pub startup_animation: String,
    pub skeleton_flags: u8,
    /// A D3DCOLOR (ARGB).
    pub colour: u32,
    pub brightness: f32,
    /// A light animation from lanims.xr.
    pub colour_animator: String,
    /// m.
    pub range: f32,
    /// [`lamp`]'s.
    pub flags: u16,
    pub fixed_bones: String,
    pub health: f32,
    pub virtual_size: f32,
    pub ambient_radius: f32,
    pub ambient_power: f32,
    pub ambient_texture: String,
    pub light_texture: String,
    pub light_main_bone: String,
    pub light_ambient_bone: String,
    /// Radians, the whole cone.
    pub spot_cone_angle: f32,
    pub glow_texture: String,
    pub glow_radius: f32,
    pub volumetric: [f32; 3],
}

impl Default for HangingLampState {
    fn default() -> HangingLampState {
        HangingLampState {
            object: AlifeObjectState::default(),
            visual: String::new(),
            startup_animation: String::new(),
            skeleton_flags: 0,
            colour: 0xFFFF_FFFF,
            brightness: 1.0,
            colour_animator: String::new(),
            range: 10.0,
            flags: 0,
            fixed_bones: String::new(),
            health: 1.0,
            virtual_size: 0.0,
            ambient_radius: 0.0,
            ambient_power: 0.0,
            ambient_texture: String::new(),
            light_texture: String::new(),
            light_main_bone: String::new(),
            light_ambient_bone: String::new(),
            spot_cone_angle: 0.0,
            glow_texture: String::new(),
            glow_radius: 0.0,
            volumetric: [1.0; 3],
        }
    }
}

impl HangingLampState {
    /// `CSE_ALifeObjectHangingLamp::STATE_Read`. `None` if the state can't
    /// be read (the earliest builds' layout isn't needed for the released
    /// games).
    pub fn read(state: &[u8], version: u16) -> Option<HangingLampState> {
        let mut out = HangingLampState::default();
        let mut r = ByteReader::new(state);
        let mut read = || -> Result<bool, ReadError> {
            if version > 20 {
                read_alife_object_state(&mut r, version, &mut out.object)?;
                if version > 31 {
                    out.visual = read_visual(&mut r, version)?;
                }
            }
            if version >= 69 {
                let Some((animation, flags)) = read_skeleton(&mut r)? else {
                    return Ok(false);
                };
                out.startup_animation = animation;
                out.skeleton_flags = flags;
            }
            if version < 32 {
                out.visual = read_visual(&mut r, version)?;
            }
            if version < 49 {
                return Ok(false);
            }
            out.colour = r.u32()?;
            out.brightness = r.f32()?;
            out.colour_animator = r.string_z();
            out.range = r.f32()?;
            out.flags = r.u16()?;
            let lamp_animation = r.string_z();
            if !lamp_animation.is_empty() {
                out.startup_animation = lamp_animation;
            }
            out.fixed_bones = r.string_z();
            out.health = r.f32()?;
            if version > 55 {
                out.virtual_size = r.f32()?;
                out.ambient_radius = r.f32()?;
                out.ambient_power = r.f32()?;
                out.ambient_texture = r.string_z();
                out.light_texture = r.string_z();
                out.light_main_bone = r.string_z();
                out.spot_cone_angle = r.f32()?;
                out.glow_texture = r.string_z();
                out.glow_radius = r.f32()?;
            }
            out.light_ambient_bone = if version > 96 {
                r.string_z()
            } else {
                out.light_main_bone.clone()
            };
            if version > 118 {
                out.volumetric = [r.f32()?, r.f32()?, r.f32()?];
            }
            Ok(true)
        };
        read().ok()?.then_some(out)
    }

    /// The light's colour times its brightness, linear.
    pub fn light_colour(&self) -> [f32; 3] {
        let channel = |shift: u32| {
            let srgb = ((self.colour >> shift) & 0xFF) as f32 / 255.0;
            let linear = if srgb <= 0.04045 {
                srgb / 12.92
            } else {
                ((srgb + 0.055) / 1.055).powf(2.4)
            };
            linear * self.brightness
        };
        [channel(16), channel(8), channel(0)]
    }

    /// A hanging lamp's shell is a skeleton's, with its hook fixed.
    pub fn shell_settings(&self) -> ShellSettings {
        ShellSettings {
            kind: 3,
            mass: 0.0,
            fixed_bones: ShellSettings::fixed_bones_of(&self.fixed_bones),
        }
    }

    /// Whether the physics moves it (else it hangs still).
    pub fn simulated(&self) -> bool {
        self.flags & lamp::PHYSIC != 0
    }
}

/// `CSE_ALifeObjectBreakable` (`O_BRKBL` / `[breakable_object]`): level-embedded
/// glass panes and brittle wooden boards that stand static until shattered.
#[derive(Clone, Debug, PartialEq)]
pub struct BreakableObjectState {
    pub object: AlifeObjectState,
    pub visual: String,
    pub health: f32,
}

impl Default for BreakableObjectState {
    fn default() -> Self {
        BreakableObjectState {
            object: AlifeObjectState::default(),
            visual: String::new(),
            health: 1.0,
        }
    }
}

impl BreakableObjectState {
    /// `CSE_ALifeObjectBreakable::STATE_Read`.
    pub fn read(state: &[u8], version: u16) -> Option<BreakableObjectState> {
        let mut out = BreakableObjectState::default();
        let mut r = ByteReader::new(state);
        let mut read = || -> Result<bool, ReadError> {
            read_alife_object_state(&mut r, version, &mut out.object)?;
            if version > 31 {
                out.visual = read_visual(&mut r, version)?;
            }
            out.health = r.f32()?;
            if version <= 31 {
                out.visual = read_visual(&mut r, version)?;
            }
            Ok(true)
        };
        read().ok()?.then_some(out)
    }
}

/// Thresholds and shard lifetime for `CBreakableObject` (`[breakable_object]`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreakableConfig {
    pub remove_time: f32,
    pub hit_break_threshold: f32,
    pub collision_break_threshold: f32,
    pub immunity_factor: f32,
}

impl Default for BreakableConfig {
    fn default() -> Self {
        BreakableConfig {
            remove_time: 10.0,
            hit_break_threshold: 0.0,
            collision_break_threshold: 2000.0,
            immunity_factor: 1.3,
        }
    }
}

impl BreakableConfig {
    pub fn from_ini(ini: &Ini, section: &str) -> BreakableConfig {
        let def = BreakableConfig::default();
        let float = |key: &str, alt: &str, fallback: f32| {
            ini.read_string(section, key)
                .or_else(|| ini.read_string(section, alt))
                .map_or(fallback, |s| atof(s) as f32)
        };
        BreakableConfig {
            remove_time: float("remove_time", "remove_time", def.remove_time).max(0.5),
            hit_break_threshold: float(
                "hit_break_threthhold",
                "hit_break_threshold",
                def.hit_break_threshold,
            ),
            collision_break_threshold: float(
                "collision_break_threthhold",
                "collision_break_threshold",
                def.collision_break_threshold,
            ),
            immunity_factor: float("immunity_factor", "immunity_factor", def.immunity_factor),
        }
    }
}

/// `CPHDestroyable` configuration embedded in a model's `OGF_S_USERDATA`
/// (e.g. `#include "models\objects\box_wood_01.ltx"`).
#[derive(Clone, Debug, PartialEq)]
pub struct DestroyableConfig {
    /// Debris part models listed in `[destroyed]`.
    pub parts: Vec<String>,
    /// Seconds before spawned debris parts despawn (`[autoremove_parts] time`).
    pub autoremove_time: f32,
    /// `[particles] destroy_particles`.
    pub destroy_particles: Option<String>,
    /// `[sound] break_sound`.
    pub break_sound: Option<String>,
    /// Peak bone factor in `[collision_damage]`.
    pub collision_damage_factor: f32,
    pub fire_wound_immunity: f32,
    pub explosion_immunity: f32,
    pub strike_immunity: f32,
}

impl DestroyableConfig {
    /// Parses a model's `userData` against `folder` and `files`. Returns `None`
    /// unless the ini defines `[destroyed]` (matching `CPHDestroyable::Init`).
    pub fn parse_with(
        user_data: &str,
        folder: &str,
        files: &dyn IniFiles,
    ) -> Option<DestroyableConfig> {
        let trimmed = user_data.trim();
        if trimmed.is_empty() {
            return None;
        }
        let ini = Ini::parse(trimmed, folder, files);
        let destroyed = ini.find_section("destroyed")?;
        let parts: Vec<String> = destroyed
            .data
            .iter()
            .map(|item| item.name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect();
        let autoremove_time = ini
            .read_string("autoremove_parts", "time")
            .map_or(30.0, |s| atof(s) as f32)
            .max(1.0);
        let non_empty = |sec: &str, key: &str| {
            ini.read_string(sec, key)
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
                .map(str::to_owned)
        };
        let collision_damage_factor = ini.find_section("collision_damage").map_or(0.0, |sec| {
            sec.data
                .iter()
                .filter(|item| item.has_value)
                .map(|item| (atof(&item.value) as f32).max(0.0))
                .fold(0.0f32, f32::max)
        });
        let immunity = |key: &str, fallback: f32| {
            ini.read_string("immunities", key)
                .map_or(fallback, |s| (atof(s) as f32).max(0.0))
        };
        Some(DestroyableConfig {
            parts,
            autoremove_time,
            destroy_particles: non_empty("particles", "destroy_particles"),
            break_sound: non_empty("sound", "break_sound"),
            collision_damage_factor,
            fire_wound_immunity: immunity("fire_wound_immunity", 0.5),
            explosion_immunity: immunity("explosion_immunity", 1.0),
            strike_immunity: immunity("strike_immunity", 0.5),
        })
    }

    /// Parses a model's `userData` resolving `#include`s under `<game_dir>/configs`.
    pub fn parse(user_data: &str, game_dir: &Path) -> Option<DestroyableConfig> {
        DestroyableConfig::parse_with(
            user_data,
            &config_dir(game_dir).to_string_lossy(),
            &DiskFiles,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::mesh::MeshBone;

    fn near(a: V3, b: V3) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-3)
    }

    /// A door: a frame (the root, with no shape), a leaf hinged to it 50 cm
    /// along x, and a handle rigid to the leaf.
    fn door() -> Skeleton {
        let bone = |name: &str, parent: i32, position: V3| MeshBone {
            name: name.to_owned(),
            parent,
            position,
            rotation: IDENTITY,
        };
        Skeleton::of(&[
            bone("Frame", -1, [0.0, 0.0, 10.0]),
            bone("Leaf", 0, [50.0, 0.0, 0.0]),
            bone("Handle", 1, [0.0, 40.0, 100.0]),
        ])
    }

    const LIBRARY: &str = r#"{"version": 2, "models": {"meshes/dynamics/door": [
        {"name": "Frame", "parent": "", "material": "materials\\metal", "shape": 0, "joint": 0, "mass": 0},
        {"name": "Leaf", "parent": "frame", "shape": 1, "shapeFlags": 0,
         "box": {"rotation": [0, 0, 0, 1], "center": [0, 40, 100], "half": [2, -40, 100]},
         "joint": 2, "limits": [[0, 0, 0, 0], [0, 0, 0, 0], [-1.5, 0.5, 0, 0]],
         "ikFlags": 1, "breakForce": 500, "breakTorque": 0, "friction": 3, "mass": 30,
         "centerOfMass": [0, 40, 100]},
        {"name": "Handle", "parent": "leaf", "shape": 2, "sphere": {"center": [5, 0, 0], "radius": 4},
         "joint": 0, "mass": 1},
        "junk"]}}"#;

    #[test]
    fn the_library_is_read() {
        let library = PhysicsLibrary::parse(LIBRARY).unwrap();
        assert_eq!(library.version, 2);
        let door = library.find("Dynamics\\Door.ogf").unwrap();
        assert_eq!(door.len(), 3);
        assert_eq!(
            (door[0].bone.as_str(), door[0].has_physics_shape()),
            ("frame", false)
        );
        assert_eq!(door[0].material, "materials\\metal");
        let leaf = &door[1];
        assert_eq!(
            leaf.shape,
            BoneShape::Box {
                rotation: IDENTITY,
                centre: [0.0, 40.0, 100.0],
                half: [2.0, 40.0, 100.0],
            }
        );
        assert_eq!(
            (leaf.joint, leaf.limits[2]),
            (joint::GENERIC, [-1.5, 0.5, 0.0, 0.0])
        );
        assert_eq!(
            (leaf.break_force, leaf.friction, leaf.mass),
            (500.0, 3.0, 30.0)
        );
        assert!(matches!(door[2].shape, BoneShape::Sphere { radius, .. } if radius == 4.0));
        assert!(library.find("dynamics\\box").is_none());
        assert_eq!(
            physics_key("levels/zaton/meshes/brkbl#0"),
            "levels/zaton/meshes/brkbl#0"
        );
        assert!(PhysicsLibrary::parse("junk").is_none());
    }

    #[test]
    fn frames_are_composed_and_taken_apart() {
        let quarter = axis_angle([0.0, 0.0, 1.0], PI / 2.0);
        // A quarter turn about z takes x to y.
        assert!(near(rotate(quarter, [1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]));
        let outer = Key {
            rotation: quarter,
            translation: [10.0, 0.0, 0.0],
        };
        let inner = Key {
            rotation: IDENTITY,
            translation: [5.0, 0.0, 0.0],
        };
        let both = compose(&inner, &outer);
        assert!(near(both.translation, [10.0, 5.0, 0.0]));
        assert!(near(relative(&both, &outer).translation, inner.translation));
        // The axes a rotation takes x, y and z to give it back.
        let turned = from_axes(
            rotate(quarter, [1.0, 0.0, 0.0]),
            rotate(quarter, [0.0, 1.0, 0.0]),
            rotate(quarter, [0.0, 0.0, 1.0]),
        );
        assert!((0..4).all(|i| (turned[i] - quarter[i]).abs() < 1e-5));
        assert!(near(bind_pose(&door())[2].translation, [50.0, 40.0, 110.0]));
    }

    #[test]
    fn a_door_is_a_leaf_hinged_to_its_fixed_frame() {
        let library = PhysicsLibrary::parse(LIBRARY).unwrap();
        let bones = library.find("dynamics\\door").unwrap();
        let settings = ShellSettings {
            fixed_bones: ShellSettings::fixed_bones_of(" Frame ,"),
            ..ShellSettings::default()
        };
        let shell = Shell::build(&door(), bones, &settings, ([0.0; 3], [1.0; 3])).unwrap();
        // The frame has no shape, but is fixed: a body of 1 cm to hang from.
        assert_eq!(shell.bodies.len(), 2);
        let frame = &shell.bodies[0];
        assert!(frame.fixed && frame.bone == 0 && frame.mass == 0.1);
        assert_eq!(
            frame.shapes,
            [BodyShape::Sphere {
                centre: [0.0; 3],
                radius: 0.5
            }]
        );
        // The leaf with the handle, which is rigid to it: its shape in the
        // leaf's frame, and both masses.
        let leaf = &shell.bodies[1];
        assert!(!leaf.fixed && leaf.bone == 1 && leaf.mass == 31.0);
        assert_eq!(leaf.shapes.len(), 2);
        assert!(
            matches!(leaf.shapes[1], BodyShape::Sphere { centre, radius }
            if near(centre, [5.0, 40.0, 100.0]) && radius == 4.0)
        );
        assert_eq!(shell.body_of_bone, [Some(0), Some(1), Some(1)]);

        // A hinge about X-Ray's z, which is the converter's x: from -1.5 to
        // 0.5 radians is 1 either way of -0.5.
        assert_eq!(shell.joints.len(), 1);
        let hinge = &shell.joints[0];
        assert_eq!((hinge.body, hinge.parent), (1, 0));
        assert!(near(rotate(hinge.frame, [1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]));
        assert!(matches!(hinge.angular[0], AxisMotion::Limited(half) if (half - 1.0).abs() < 1e-4));
        assert_eq!(hinge.angular[1..], [AxisMotion::Locked; 2]);
        assert_eq!(hinge.slide, None);
        // The parent's frame is where the leaf is in the frame's, turned to
        // the middle of the range about the hinge.
        assert!(near(hinge.parent_frame.translation, [50.0, 0.0, 0.0]));
        let y = rotate(hinge.parent_frame.rotation, [0.0, 1.0, 0.0]);
        let middle = rotate(
            axis_angle([1.0, 0.0, 0.0], -0.5),
            rotate(hinge.frame, [0.0, 1.0, 0.0]),
        );
        assert!(near(y, middle), "{y:?} {middle:?}");
        assert_eq!(
            (hinge.break_force, hinge.break_torque, hinge.friction),
            (Some(500.0), None, 3.0)
        );

        // Not fixed, the frame has no body, and the leaf nothing to hang
        // from.
        let free = Shell::build(
            &door(),
            bones,
            &ShellSettings::default(),
            ([0.0; 3], [1.0; 3]),
        )
        .unwrap();
        assert_eq!((free.bodies.len(), free.joints.len()), (1, 0));
        assert_eq!(free.body_of_bone, [None, Some(0), Some(0)]);
    }

    #[test]
    fn joints_are_built_by_their_kind() {
        let bone = |kind: u32, limits: [[f32; 4]; 3]| BonePhysics {
            bone: "b".into(),
            parent: "a".into(),
            material: String::new(),
            shape: BoneShape::None,
            shape_flags: 0,
            joint: kind,
            limits,
            ik_flags: 0,
            break_force: 9.0,
            break_torque: 9.0,
            friction: 0.0,
            mass: 1.0,
            centre_of_mass: [0.0; 3],
        };
        let at = Key::IDENTITY;
        let range = |low: f32, high: f32| [low, high, 0.0, 0.0];
        // A ball.
        let ball = build_joint(&bone(joint::CLOTH, [[0.0; 4]; 3]), 1, 0, &at);
        assert_eq!(ball.angular, [AxisMotion::Free; 3]);
        // Not breakable without the flag.
        assert_eq!((ball.break_force, ball.break_torque), (None, None));
        // All three axes with ranges: each limited by its own; a full turn
        // is free.
        let full = build_joint(
            &bone(
                joint::GENERIC,
                [range(-0.2, 0.2), range(-PI, PI), range(0.0, 1.0)],
            ),
            1,
            0,
            &at,
        );
        assert!(matches!(full.angular[0], AxisMotion::Limited(half) if (half - 0.2).abs() < 1e-4));
        assert_eq!(full.angular[1], AxisMotion::Free);
        assert!(matches!(full.angular[2], AxisMotion::Limited(half) if (half - 0.5).abs() < 1e-4));
        // A hinge about X-Ray's y, which is the converter's z.
        let hinge = build_joint(
            &bone(
                joint::GENERIC,
                [range(0.0, 0.0), range(-1.0, 1.0), range(0.3, 0.3)],
            ),
            1,
            0,
            &at,
        );
        assert!(near(rotate(hinge.frame, [1.0, 0.0, 0.0]), [0.0, 0.0, 1.0]));
        assert_eq!(hinge.angular[1..], [AxisMotion::Locked; 2]);
        // A wheel spins freely about X-Ray's z and steers about x.
        let wheel = build_joint(
            &bone(joint::WHEEL, [range(-0.4, 0.4), [0.0; 4], [0.0; 4]]),
            1,
            0,
            &at,
        );
        assert_eq!(wheel.angular[0], AxisMotion::Free);
        assert!(matches!(wheel.angular[1], AxisMotion::Limited(_)));
        assert!(near(rotate(wheel.frame, [1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]));
        // A slider: 0.1 to 0.5 m along X-Ray's x (the converter's y), 20 cm
        // either way of its middle, which the parent's frame is moved to.
        let slider = build_joint(
            &bone(joint::SLIDER, [range(-0.5, -0.1), [0.0; 4], [0.0; 4]]),
            1,
            0,
            &at,
        );
        assert!((slider.slide.unwrap() - 20.0).abs() < 1e-3);
        assert!(near(slider.parent_frame.translation, [0.0, 30.0, 0.0]));
        assert_eq!(slider.angular, [AxisMotion::Locked; 3]);
        // Rigid and unknown kinds hold everything.
        assert_eq!(
            build_joint(&bone(9, [[0.0; 4]; 3]), 1, 0, &at).angular,
            [AxisMotion::Locked; 3]
        );
    }

    #[test]
    fn boxes_and_chains() {
        let library = PhysicsLibrary::parse(LIBRARY).unwrap();
        let bones = library.find("dynamics\\door");
        let bounds = ([-10.0, -20.0, 0.0], [10.0, 20.0, 60.0]);
        // X-Ray's box type: a box round the model on its root, of the
        // spawn's mass (or 10 kg).
        let boxed = ShellSettings {
            kind: 0,
            mass: 0.0,
            fixed_bones: Vec::new(),
        };
        let shell = Shell::of_model(&door(), bones, &boxed, bounds).unwrap();
        assert_eq!((shell.bodies.len(), shell.joints.len()), (1, 0));
        assert_eq!(shell.bodies[0].mass, 10.0);
        assert!(
            matches!(shell.bodies[0].shapes[0], BodyShape::Box { at, half }
            if near(at.translation, [0.0, 0.0, 20.0]) && near(half, [10.0, 20.0, 30.0]))
        );
        assert_eq!(shell.body_of_bone, [Some(0); 3]);
        // A model whose bones have no shapes is a box too; one with no bone
        // physics at all has no shell unless it is a box.
        assert!(Shell::of_model(&door(), Some(&[]), &ShellSettings::default(), bounds).is_some());
        assert!(Shell::of_model(&door(), None, &ShellSettings::default(), bounds).is_none());
        assert!(Shell::of_model(&door(), None, &boxed, bounds).is_some());
        // A fixed chain: its root held, and the spawn's mass shared out as
        // the bones have theirs.
        let chain = ShellSettings {
            kind: 1,
            mass: 62.0,
            fixed_bones: Vec::new(),
        };
        let shell = Shell::of_model(&door(), bones, &chain, bounds).unwrap();
        assert!(shell.bodies[0].fixed && !shell.bodies[1].fixed);
        assert_eq!(shell.bodies[1].mass, 62.0);
    }

    fn zeros(out: &mut Vec<u8>, text: &str) {
        out.extend(text.as_bytes());
        out.push(0);
    }

    /// `CSE_ALifeObject` and the visual, as version 128 has them.
    fn object(visual: &str) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(7u16.to_le_bytes()); // graph id
        out.extend(1.5f32.to_le_bytes()); // distance
        out.extend(0u32.to_le_bytes()); // direct control
        out.extend(9u32.to_le_bytes()); // node id
        out.extend(0u32.to_le_bytes()); // flags
        zeros(&mut out, "[logic]");
        out.extend(u32::MAX.to_le_bytes()); // story id
        out.extend(u32::MAX.to_le_bytes()); // spawn story id
        zeros(&mut out, visual);
        out.push(0); // visual flags
        out
    }

    #[test]
    fn a_physic_objects_state_is_read() {
        let mut state = object("dynamics\\door\\door_01");
        zeros(&mut state, "");
        state.push(SKELETON_ACTIVE);
        state.extend(0xFFFFu16.to_le_bytes());
        state.extend(3u32.to_le_bytes());
        state.extend(25.0f32.to_le_bytes());
        zeros(&mut state, "link, Frame");
        let read = PhysicObjectState::read(&state, 128).unwrap();
        assert_eq!(read.visual, "dynamics\\door\\door_01");
        assert_eq!(read.object.custom_data, "[logic]");
        assert_eq!((read.kind, read.mass, read.awake()), (3, 25.0, true));
        let settings = read.shell_settings();
        assert_eq!(settings.fixed_bones, ["link", "frame"]);
        // Cut short, a kind X-Ray doesn't have, or saved bone positions.
        assert!(PhysicObjectState::read(&state[..state.len() - 14], 128).is_none());
        let kind = state.len() - 20;
        state[kind] = 7;
        assert!(PhysicObjectState::read(&state, 128).is_none());
        let mut saved = object("x");
        zeros(&mut saved, "");
        saved.push(SKELETON_SAVED_DATA);
        saved.extend([0; 64]);
        assert!(PhysicObjectState::read(&saved, 128).is_none());
    }

    #[test]
    fn a_hanging_lamps_state_is_read() {
        let mut state = object("dynamics\\light\\lamp_01");
        zeros(&mut state, "");
        state.push(0);
        state.extend(0xFFFFu16.to_le_bytes());
        state.extend(0xFFFF_8000u32.to_le_bytes()); // orange
        state.extend(2.0f32.to_le_bytes());
        zeros(&mut state, "light\\flicker");
        state.extend(12.0f32.to_le_bytes());
        state.extend((lamp::PHYSIC | lamp::TYPE_SPOT | lamp::POINT_AMBIENT).to_le_bytes());
        zeros(&mut state, "idle");
        zeros(&mut state, "Hook");
        state.extend(1.0f32.to_le_bytes()); // health
        for value in [0.1f32, 3.0, 0.5] {
            state.extend(value.to_le_bytes());
        }
        zeros(&mut state, "");
        zeros(&mut state, "lights\\lamp");
        zeros(&mut state, "bone_light");
        state.extend(1.2f32.to_le_bytes());
        zeros(&mut state, "glow\\glow_white");
        state.extend(0.7f32.to_le_bytes());
        zeros(&mut state, "bone_omni");
        for value in [1.0f32, 0.5, 0.25] {
            state.extend(value.to_le_bytes());
        }
        let read = HangingLampState::read(&state, 128).unwrap();
        assert_eq!(read.visual, "dynamics\\light\\lamp_01");
        assert_eq!(
            (read.range, read.colour_animator.as_str()),
            (12.0, "light\\flicker")
        );
        assert!(read.simulated() && read.flags & lamp::TYPE_SPOT != 0);
        assert_eq!((read.ambient_radius, read.ambient_power), (3.0, 0.5));
        assert_eq!(read.light_main_bone, "bone_light");
        assert_eq!(read.light_ambient_bone, "bone_omni");
        assert_eq!((read.spot_cone_angle, read.glow_radius), (1.2, 0.7));
        assert_eq!(read.volumetric, [1.0, 0.5, 0.25]);
        assert_eq!(read.shell_settings().fixed_bones, ["hook"]);
        // Red full, green half (0.216 linear), no blue, twice as bright.
        let colour = read.light_colour();
        assert!((colour[0] - 2.0).abs() < 1e-4 && (colour[1] - 0.4317).abs() < 1e-3);
        assert_eq!(colour[2], 0.0);
        assert!(HangingLampState::read(&state[..40], 128).is_none());

        // An empty lamp animation leaves the skeleton's startup animation intact.
        let mut skel_state = object("dynamics\\light\\lamp_01");
        zeros(&mut skel_state, "swing");
        skel_state.push(0);
        skel_state.extend(0xFFFFu16.to_le_bytes());
        skel_state.extend(0xFFFF_FFFFu32.to_le_bytes());
        skel_state.extend(1.0f32.to_le_bytes());
        zeros(&mut skel_state, "");
        skel_state.extend(8.0f32.to_le_bytes());
        skel_state.extend(lamp::PHYSIC.to_le_bytes());
        zeros(&mut skel_state, ""); // empty lamp animation
        zeros(&mut skel_state, "hook");
        skel_state.extend(1.0f32.to_le_bytes());
        for value in [0.1f32, 0.0, 0.0] {
            skel_state.extend(value.to_le_bytes());
        }
        zeros(&mut skel_state, "");
        zeros(&mut skel_state, "");
        zeros(&mut skel_state, "");
        skel_state.extend(1.0f32.to_le_bytes());
        zeros(&mut skel_state, "");
        skel_state.extend(0.0f32.to_le_bytes());
        zeros(&mut skel_state, "");
        for value in [0.0f32, 0.0, 0.0] {
            skel_state.extend(value.to_le_bytes());
        }
        let skel_read = HangingLampState::read(&skel_state, 128).unwrap();
        assert_eq!(skel_read.startup_animation, "swing");
    }

    #[test]
    fn game_materials_drive_friction_bounce_and_impacts() {
        fn chunk(id: u32, data: &[u8]) -> Vec<u8> {
            let mut out = id.to_le_bytes().to_vec();
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(data);
            out
        }
        let make_mtl = |idx: u32, id: u32, name: &str, flags: u32, fric: f32, bounce: f32| {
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
            make_mtl(0, 1, "default", 0, 1.0, 1.0),
            make_mtl(1, 2, "objects\\bottle", GameMaterial::BOUNCEABLE, 0.5, 0.0),
            make_mtl(2, 3, "materials\\metal", GameMaterial::BOUNCEABLE, 1.0, 0.2),
        ]
        .concat();
        let pair_head: Vec<u8> = [2u32, 3, 0, u32::MAX, 0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let pair = [
            chunk(0x1000, &pair_head),
            chunk(
                0x1005,
                b"material\\bottle\\collide_1\0pfx\\sparks\0wm\\scuff\0",
            ),
        ]
        .concat();
        let bytes = [chunk(0x1002, &mtls), chunk(0x1003, &chunk(0, &pair))].concat();
        let mut lib = GameMaterialLibrary::default();
        lib.load(&bytes).unwrap();

        // Forward-slash keys from physics.json match backslash names in gamemtl.xr.
        let bottle = material_physics(Some(&lib), "objects/bottle");
        assert_eq!(bottle.material, Some(1));
        assert!((bottle.friction - 0.3).abs() < 1e-5);
        assert!((bottle.restitution - 0.35).abs() < 1e-5);

        // Non-BOUNCEABLE `default` does not bounce even when fPHBouncing is 1.0.
        let def = material_physics(Some(&lib), "");
        assert_eq!(def.material, Some(0));
        assert_eq!(def.restitution, 0.0);

        // Metal uses its explicit fPHBouncing (0.2).
        let metal = material_physics(Some(&lib), "materials/metal");
        assert!((metal.restitution - 0.2).abs() < 1e-5);

        // Gentle contacts stay silent; strong contacts trigger sound, particles, and marks.
        assert!(collision_impact(&lib, Some(1), Some(2), 0.5).is_none());
        let moderate = collision_impact(&lib, Some(1), Some(2), 1.5).unwrap();
        assert_eq!(
            moderate.sound.as_deref(),
            Some("material\\bottle\\collide_1")
        );
        assert!(moderate.particles.is_none() && moderate.mark.is_none());
        let hard = collision_impact(&lib, Some(1), Some(2), 5.0).unwrap();
        assert_eq!(hard.particles.as_deref(), Some("pfx\\sparks"));
        assert_eq!(hard.mark.as_deref(), Some("wm\\scuff"));
        assert!(hard.volume > moderate.volume);
    }

    #[test]
    fn breakable_states_destroyable_configs_and_breaking_sounds_work() {
        use noolith_data::ini::NoFiles;

        let mut brk_bytes = object("meshes\\brkbl#0.ogf");
        brk_bytes.extend(0.75f32.to_le_bytes());
        let brk = BreakableObjectState::read(&brk_bytes, 128).unwrap();
        assert_eq!(brk.visual, "meshes\\brkbl#0.ogf");
        assert!((brk.health - 0.75).abs() < 1e-5);

        let sys = Ini::parse(
            "[breakable_object]\nremove_time = 12\nhit_break_threthhold = 0.1\n\
             collision_break_threthhold = 1500\nimmunity_factor = 1.5\n",
            "",
            &NoFiles,
        );
        let cfg = BreakableConfig::from_ini(&sys, "breakable_object");
        assert_eq!(cfg.remove_time, 12.0);
        assert!((cfg.hit_break_threshold - 0.1).abs() < 1e-5);
        assert_eq!(cfg.collision_break_threshold, 1500.0);
        assert_eq!(cfg.immunity_factor, 1.5);

        let ud = "[destroyed]\ndynamics\\box\\part_1\ndynamics\\box\\part_2\n\
                  [autoremove_parts]\ntime = 25\n\
                  [particles]\ndestroy_particles = destroy_fx\\destroy_wood_00\n\
                  [sound]\nbreak_sound = material\\wood\\wood_big_hard_1\n\
                  [collision_damage]\nlink = 0.004\n\
                  [immunities]\nfire_wound_immunity = 0.6\nexplosion_immunity = 1.2\n";
        let d = DestroyableConfig::parse_with(ud, "", &NoFiles).unwrap();
        assert_eq!(d.parts, ["dynamics\\box\\part_1", "dynamics\\box\\part_2"]);
        assert_eq!(d.autoremove_time, 25.0);
        assert_eq!(
            d.destroy_particles.as_deref(),
            Some("destroy_fx\\destroy_wood_00")
        );
        assert_eq!(
            d.break_sound.as_deref(),
            Some("material\\wood\\wood_big_hard_1")
        );
        assert!((d.collision_damage_factor - 0.004).abs() < 1e-6);
        assert!((d.fire_wound_immunity - 0.6).abs() < 1e-6);
        assert!((d.explosion_immunity - 1.2).abs() < 1e-6);
        assert!(DestroyableConfig::parse_with("[vis_effects]\nx = 1\n", "", &NoFiles).is_none());

        // Creature running-step `breaking_sounds` are ignored; non-creature breaking
        // sounds and `(mtl, default)` fallbacks are selected.
        let chunk = |id: u32, data: &[u8]| {
            let mut out = id.to_le_bytes().to_vec();
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(data);
            out
        };
        let mtl = |idx: u32, id: u32, name: &str| {
            let main = [&id.to_le_bytes()[..], name.as_bytes(), &[0]].concat();
            chunk(idx, &chunk(0x1000, &main))
        };
        let mtls = [
            mtl(0, 1, "default"),
            mtl(1, 2, "creatures\\actor"),
            mtl(2, 3, "objects\\glass"),
            mtl(3, 4, "objects\\bottle"),
        ]
        .concat();
        let pair_head = |a: u32, b: u32| -> Vec<u8> {
            [a, b, 0, u32::MAX, 0]
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect()
        };
        let pairs = [
            chunk(
                0,
                &[
                    chunk(0x1000, &pair_head(2, 3)),
                    chunk(0x1002, b"material\\actor\\step\\run_glass\0"),
                ]
                .concat(),
            ),
            chunk(
                1,
                &[
                    chunk(0x1000, &pair_head(3, 1)),
                    chunk(
                        0x1005,
                        b"material\\glass\\glass_fall01hl\0pfx\\glass_brk\0\0",
                    ),
                ]
                .concat(),
            ),
            chunk(
                2,
                &[
                    chunk(0x1000, &pair_head(4, 4)),
                    chunk(0x1002, b"material\\bottle\\bottle_break_1\0"),
                ]
                .concat(),
            ),
        ]
        .concat();
        let mut lib = GameMaterialLibrary::default();
        lib.load(&[chunk(0x1002, &mtls), chunk(0x1003, &pairs)].concat())
            .unwrap();
        assert_eq!(
            breaking_effects(&lib, lib.index_of("objects/glass")),
            (
                Some("material\\glass\\glass_fall01hl".to_owned()),
                Some("pfx\\glass_brk".to_owned()),
            )
        );
        assert_eq!(
            breaking_effects(&lib, lib.index_of("objects/bottle")).0,
            Some("material\\bottle\\bottle_break_1".to_owned())
        );
    }
}
