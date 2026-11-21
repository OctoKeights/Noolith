//! X-Ray's particle effects (particles.xr), and an exact simulation of them.
//! The port of `Converter/NoolithData/src/Particles.cpp`.
//!
//! particles.xr holds effects ("PE": a sprite texture and shader, plus a list
//! of Particle System API actions: sources, gravity, damping, colour and size
//! targets, vortices, ...) and groups ("PG": effects started and stopped on a
//! timeline, with child effects started per particle).
//!
//! This follows OpenXRay's xrParticles (particle_actions_collection.cpp,
//! particle_core.cpp, particle_manager.cpp, particle_effect.cpp and noise.cpp,
//! based on David McAllister's Particle System API) and
//! Layers/xrRender/ParticleEffect.cpp, ParticleEffectDef.cpp and
//! ParticleGroup.cpp (MIT, OpenXRay contributors) function by function,
//! including the game's quirks: 33 ms steps counted in whole milliseconds (at
//! most three per frame), colours kept as 8-bit ARGB (rounded down every step),
//! animation frames kept in 1/255ths, Perlin noise from the same seeded table,
//! swap-with-last removal (which child effects depend on), collision with the
//! level (through a ray-pick callback), Avoid and Bounce.
//!
//! The one deliberate difference is the random numbers. X-Ray draws them all
//! from one engine-wide sequence (`::Random`), so the exact numbers depend on
//! everything else the game did that frame. Here each particle gets its own
//! sequence, keyed by effect, step, action and particle, from the same
//! generator (MSVC's `rand`, 15 bits): the same distributions, and the same
//! numbers on the graphics card (Shaders/NoolithParticles.usf), which runs this
//! simulation in parallel.
//!
//! Everything is in X-Ray space (metres, y up, left-handed).
//!
//! Where the C++ keeps pointers into the library, this keeps the definitions
//! shared (`Arc`), so that an effect or a group needs no library to stay alive.
//! Where an effect of the C++ has callbacks for a group to set, a running
//! effect here tells a [`ParticleEvents`] it is handed.

use crate::chunks::{ByteReader, ReadError};
use crate::cpp::f32_to_i32;
use crate::text::lower;
use std::cmp::Ordering;
use std::ops::{Add, Div, Mul, Sub};
use std::sync::{Arc, OnceLock};

const P_MAXFLOAT: f32 = 1.0e16;
const EPS_S: f32 = 0.000_000_1;
const EPS: f32 = 0.000_010_0;
/// 1 / sqrt(2 pi).
const ONEOVERSQRT2PI: f32 = 0.398_942_3;
const DT_STEP_MS: u32 = 33;
const DT_STEP: f32 = DT_STEP_MS as f32 / 1000.0;
const PI: f32 = std::f32::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PVec {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl PVec {
    pub const fn new(x: f32, y: f32, z: f32) -> PVec {
        PVec { x, y, z }
    }
}

impl Add for PVec {
    type Output = PVec;
    fn add(self, b: PVec) -> PVec {
        PVec::new(self.x + b.x, self.y + b.y, self.z + b.z)
    }
}

impl Sub for PVec {
    type Output = PVec;
    fn sub(self, b: PVec) -> PVec {
        PVec::new(self.x - b.x, self.y - b.y, self.z - b.z)
    }
}

impl Mul<f32> for PVec {
    type Output = PVec;
    fn mul(self, s: f32) -> PVec {
        PVec::new(self.x * s, self.y * s, self.z * s)
    }
}

/// `pVector::operator/`: times the reciprocal.
impl Div<f32> for PVec {
    type Output = PVec;
    fn div(self, s: f32) -> PVec {
        let invs = 1.0 / s;
        PVec::new(self.x * invs, self.y * invs, self.z * invs)
    }
}

/// `Fvector::div`: true division.
fn div(a: PVec, s: f32) -> PVec {
    PVec::new(a.x / s, a.y / s, a.z / s)
}

/// `pVector * pVector`.
fn dot(a: PVec, b: PVec) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

/// `pVector ^ pVector`.
fn cross(a: PVec, b: PVec) -> PVec {
    PVec::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

fn length2(a: PVec) -> f32 {
    dot(a, a)
}

fn length(a: PVec) -> f32 {
    length2(a).sqrt()
}

/// `_vector3::normalize_safe`.
fn normalize_safe(a: PVec) -> PVec {
    let m = length2(a);
    if m > f32::MIN_POSITIVE {
        a * (1.0 / m).sqrt()
    } else {
        a
    }
}

fn normalize(a: PVec) -> PVec {
    a * (1.0 / length2(a)).sqrt()
}

/// `Fmatrix` (row vectors): p' = p.x * i + p.y * j + p.z * k + c.
fn transform_tiny(m: &[f32; 16], p: PVec) -> PVec {
    PVec::new(
        p.x * m[0] + p.y * m[4] + p.z * m[8] + m[12],
        p.x * m[1] + p.y * m[5] + p.z * m[9] + m[13],
        p.x * m[2] + p.y * m[6] + p.z * m[10] + m[14],
    )
}

fn transform_dir(m: &[f32; 16], p: PVec) -> PVec {
    PVec::new(
        p.x * m[0] + p.y * m[4] + p.z * m[8],
        p.x * m[1] + p.y * m[5] + p.z * m[9],
        p.x * m[2] + p.y * m[6] + p.z * m[10],
    )
}

// psystem.h's `PDomainType`.
pub const PD_POINT: u32 = 0;
pub const PD_LINE: u32 = 1;
pub const PD_TRIANGLE: u32 = 2;
pub const PD_PLANE: u32 = 3;
pub const PD_BOX: u32 = 4;
pub const PD_SPHERE: u32 = 5;
pub const PD_CYLINDER: u32 = 6;
pub const PD_CONE: u32 = 7;
pub const PD_BLOB: u32 = 8;
pub const PD_DISC: u32 = 9;
pub const PD_RECTANGLE: u32 = 10;

// psystem.h's `PActionType`.
pub const PA_AVOID: u32 = 0;
pub const PA_BOUNCE: u32 = 1;
pub const PA_CALL_ACTION_LIST: u32 = 2;
pub const PA_COPY_VERTEX_B: u32 = 3;
pub const PA_DAMPING: u32 = 4;
pub const PA_EXPLOSION: u32 = 5;
pub const PA_FOLLOW: u32 = 6;
pub const PA_GRAVITATE: u32 = 7;
pub const PA_GRAVITY: u32 = 8;
pub const PA_JET: u32 = 9;
pub const PA_KILL_OLD: u32 = 10;
pub const PA_MATCH_VELOCITY: u32 = 11;
pub const PA_MOVE: u32 = 12;
pub const PA_ORBIT_LINE: u32 = 13;
pub const PA_ORBIT_POINT: u32 = 14;
pub const PA_RANDOM_ACCEL: u32 = 15;
pub const PA_RANDOM_DISPLACE: u32 = 16;
pub const PA_RANDOM_VELOCITY: u32 = 17;
pub const PA_RESTORE: u32 = 18;
pub const PA_SINK: u32 = 19;
pub const PA_SINK_VELOCITY: u32 = 20;
pub const PA_SOURCE: u32 = 21;
pub const PA_SPEED_LIMIT: u32 = 22;
pub const PA_TARGET_COLOR: u32 = 23;
pub const PA_TARGET_SIZE: u32 = 24;
pub const PA_TARGET_ROTATE: u32 = 25;
pub const PA_TARGET_ROTATE_D: u32 = 26;
pub const PA_TARGET_VELOCITY: u32 = 27;
pub const PA_TARGET_VELOCITY_D: u32 = 28;
pub const PA_VORTEX: u32 = 29;
pub const PA_TURBULENCE: u32 = 30;
pub const PA_SCATTER: u32 = 31;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PDomain {
    /// `PDomainType`.
    pub kind: u32,
    pub p1: PVec,
    pub p2: PVec,
    pub u: PVec,
    pub v: PVec,
    pub radius1: f32,
    pub radius2: f32,
    pub radius1_sqr: f32,
    pub radius2_sqr: f32,
}

/// One action as stored, in the effect's local space. The field use per type is
/// listed in `read_actions`, and mirrored by the graphics card version.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PAction {
    pub kind: u32,
    pub flags: u32,
    /// For a source: position, velocity, rot, size and colour. Others use
    /// \[0\].
    pub domain: [PDomain; 5],
    pub vec: [PVec; 3],
    pub f: [f32; 8],
    pub u: u32,
}

impl PAction {
    /// `ParticleAction::ALLOW_ROTATE`: follows the emitter's rotation too.
    pub const ALLOW_ROTATE: u32 = 1 << 1;
    /// `PASource::flSingleSize`.
    pub const SINGLE_SIZE: u32 = 1 << 29;
    /// `PASource::flSilent` (at run time).
    pub const SILENT: u32 = 1 << 30;
    /// `PASource::flVertexB_tracks`.
    pub const VERTEX_B_TRACKS: u32 = 1 << 31;
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParticleEffectDef {
    /// Such as "zones\\zone_thermal_idle".
    pub name: String,
    pub flags: u32,
    pub max_particles: u32,
    /// Such as "particles\\add" or "particles\\blend".
    pub shader: String,
    /// Such as "pfx\\pfx_smoke_01".
    pub texture: String,
    /// `SFrame`: the UV size of one frame.
    pub frame_size: [f32; 2],
    pub frame_dim_x: i32,
    pub frame_count: i32,
    pub frame_speed: f32,
    pub time_limit: f32,
    pub collide_one_minus_friction: f32,
    pub collide_resilience: f32,
    pub collide_sqr_cutoff: f32,
    pub velocity_scale: [f32; 3],
    /// Align to path: the rotation when not moving (radians, x y z).
    pub ap_default_rotation: [f32; 3],
    pub actions: Vec<PAction>,
}

impl ParticleEffectDef {
    pub const SPRITE: u32 = 1 << 0;
    pub const FRAMED: u32 = 1 << 10;
    pub const ANIMATED: u32 = 1 << 11;
    pub const RANDOM_FRAME: u32 = 1 << 12;
    pub const RANDOM_PLAYBACK: u32 = 1 << 13;
    pub const TIME_LIMIT: u32 = 1 << 14;
    pub const ALIGN_TO_PATH: u32 = 1 << 15;
    pub const COLLISION: u32 = 1 << 16;
    pub const COLLISION_DEL: u32 = 1 << 17;
    pub const VELOCITY_SCALE: u32 = 1 << 18;
    pub const COLLISION_DYN: u32 = 1 << 19;
    pub const WORLD_ALIGN: u32 = 1 << 20;
    pub const FACE_ALIGN: u32 = 1 << 21;
    pub const CULLING: u32 = 1 << 22;
    pub const CULL_CCW: u32 = 1 << 23;
}

impl Default for ParticleEffectDef {
    fn default() -> ParticleEffectDef {
        ParticleEffectDef {
            name: String::new(),
            flags: 0,
            max_particles: 0,
            shader: String::new(),
            texture: String::new(),
            frame_size: [32.0 / 256.0, 64.0 / 128.0],
            frame_dim_x: 8,
            frame_count: 16,
            frame_speed: 24.0,
            time_limit: 0.0,
            collide_one_minus_friction: 1.0,
            collide_resilience: 0.0,
            collide_sqr_cutoff: 0.0,
            velocity_scale: [0.0; 3],
            ap_default_rotation: [0.0; 3],
            actions: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParticleGroupItem {
    pub effect: String,
    pub on_play_child: String,
    pub on_birth_child: String,
    pub on_dead_child: String,
    pub time0: f32,
    pub time1: f32,
    pub flags: u32,
}

impl ParticleGroupItem {
    pub const DEFERRED_STOP: u32 = 1 << 0;
    pub const ON_PLAY_CHILD: u32 = 1 << 1;
    pub const ENABLED: u32 = 1 << 2;
    pub const ON_PLAY_CHILD_REWIND: u32 = 1 << 4;
    pub const ON_BIRTH_CHILD: u32 = 1 << 5;
    pub const ON_DEAD_CHILD: u32 = 1 << 6;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParticleGroupDef {
    pub name: String,
    pub flags: u32,
    pub time_limit: f32,
    pub items: Vec<ParticleGroupItem>,
}

/// `pDomain::transform`.
fn transform_domain(input: &PDomain, m: &[f32; 16]) -> PDomain {
    let mut out = *input;
    match input.kind {
        PD_BOX => {
            // `Fbox::xform`: the transformed min corner, grown by the three transformed
            // edges.
            let edges = [
                PVec::new(m[0], m[1], m[2]) * (input.p2.x - input.p1.x),
                PVec::new(m[4], m[5], m[6]) * (input.p2.y - input.p1.y),
                PVec::new(m[8], m[9], m[10]) * (input.p2.z - input.p1.z),
            ];
            let mut mn = transform_tiny(m, input.p1);
            let mut mx = mn;
            for e in edges {
                *(if e.x.is_sign_negative() {
                    &mut mn.x
                } else {
                    &mut mx.x
                }) += e.x;
                *(if e.y.is_sign_negative() {
                    &mut mn.y
                } else {
                    &mut mx.y
                }) += e.y;
                *(if e.z.is_sign_negative() {
                    &mut mn.z
                } else {
                    &mut mx.z
                }) += e.z;
            }
            out.p1 = mn;
            out.p2 = mx;
        }
        PD_PLANE => {
            out.p1 = transform_tiny(m, input.p1);
            out.p2 = transform_dir(m, input.p2);
            out.radius1 = -dot(out.p1, out.p2);
        }
        PD_SPHERE | PD_BLOB | PD_POINT => out.p1 = transform_tiny(m, input.p1),
        PD_LINE => {
            out.p1 = transform_tiny(m, input.p1);
            out.p2 = transform_dir(m, input.p2);
        }
        PD_CYLINDER | PD_CONE | PD_RECTANGLE | PD_TRIANGLE | PD_DISC => {
            // The plane's d in radius1 and radius1Sqr isn't computed again, as in the game.
            out.p1 = transform_tiny(m, input.p1);
            out.p2 = transform_dir(m, input.p2);
            out.u = transform_dir(m, input.u);
            out.v = transform_dir(m, input.v);
        }
        _ => {}
    }
    out
}

fn transform_domain_dir(input: &PDomain, m: &[f32; 16]) -> PDomain {
    let mut rotation = *m;
    rotation[12] = 0.0;
    rotation[13] = 0.0;
    rotation[14] = 0.0;
    transform_domain(input, &rotation)
}

// ---- Random numbers ----

pub fn particle_hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// A sequence of X-Ray random numbers (`CRandom`: MSVC's `rand`, 15 bits) for
/// one particle in one action of one step. It is identical in
/// Shaders/NoolithParticles.usf.
#[derive(Clone, Copy, Debug)]
pub struct ParticleRandom {
    pub hold: u32,
}

impl ParticleRandom {
    pub fn new(seed: u32, step: u32, action: u32, index: u32) -> ParticleRandom {
        ParticleRandom {
            hold: particle_hash(
                seed ^ particle_hash(step ^ particle_hash(action ^ particle_hash(index))),
            ),
        }
    }

    pub fn i(&mut self) -> i32 {
        self.hold = self.hold.wrapping_mul(214_013).wrapping_add(2_531_011);
        ((self.hold >> 16) & 0x7fff) as i32
    }

    pub fn i_below(&mut self, max: i32) -> i32 {
        self.i() % max
    }

    /// `drand48()` = `::Random.randF()`.
    pub fn f(&mut self) -> f32 {
        self.i() as f32 / 32767.0
    }
}

/// Returns the seed of a child effect started by particle `index` of an effect
/// (`kind`: 0 on birth, 1 on play and 2 on death).
pub fn particle_child_seed(parent_seed: u32, step: u32, kind: u32, index: u32) -> u32 {
    particle_hash(
        parent_seed
            ^ particle_hash(
                0xC41D_0000u32.wrapping_add(kind)
                    ^ particle_hash(step ^ particle_hash(index.wrapping_add(0x51_ED27))),
            ),
    )
}

/// Returns the seed of a group item's effect.
pub fn particle_item_seed(seed: u32, item: u32) -> u32 {
    particle_hash(seed.wrapping_add(7919u32.wrapping_mul(item.wrapping_add(1))))
}

/// `PAPI::NRand`.
fn n_rand(sigma: f32, r: &mut ParticleRandom) -> f32 {
    if sigma == 0.0 {
        return 0.0;
    }
    let mut y;
    let mut guard = 0; // (not in the game; reaching it is about as likely as 0.25^64)
    loop {
        y = -r.f().ln();
        if r.f()
            .partial_cmp(&(-((y - 1.0) * (y - 1.0)) * 0.5).exp())
            .is_none_or(Ordering::is_le)
        {
            break;
        }
        guard += 1;
        if guard >= 64 {
            break;
        }
    }
    if r.i() & 0x1 != 0 {
        // `rand() & 1`.
        y * sigma * (1.0 / 0.7975)
    } else {
        -y * sigma * (1.0 / 0.7975)
    }
}

/// `pDomain::Generate`.
fn generate(d: &PDomain, r: &mut ParticleRandom) -> PVec {
    match d.kind {
        PD_POINT => d.p1,
        PD_LINE => d.p1 + d.p2 * r.f(),
        PD_BOX => {
            let x = d.p1.x + (d.p2.x - d.p1.x) * r.f();
            let y = d.p1.y + (d.p2.y - d.p1.y) * r.f();
            let z = d.p1.z + (d.p2.z - d.p1.z) * r.f();
            PVec::new(x, y, z)
        }
        PD_TRIANGLE => {
            let r1 = r.f();
            let r2 = r.f();
            if r1 + r2 < 1.0 {
                d.p1 + d.u * r1 + d.v * r2
            } else {
                d.p1 + d.u * (1.0 - r1) + d.v * (1.0 - r2)
            }
        }
        PD_RECTANGLE => {
            let a = r.f();
            let b = r.f();
            d.p1 + d.u * a + d.v * b
        }
        PD_PLANE => d.p1,
        PD_SPHERE => {
            // `RandVec()` = `pVector(drand48(), drand48(), drand48())`, whose arguments are
            // evaluated right to left.
            let c = r.f();
            let b = r.f();
            let a = r.f();
            let pos = normalize_safe(PVec::new(a - 0.5, b - 0.5, c - 0.5));
            if d.radius1 == d.radius2 {
                d.p1 + pos * d.radius1
            } else {
                d.p1 + pos * (d.radius2 + r.f() * (d.radius1 - d.radius2))
            }
        }
        PD_CYLINDER | PD_CONE => {
            let dist = r.f();
            let theta = r.f() * 2.0 * PI;
            let rad = d.radius2 + r.f() * (d.radius1 - d.radius2);
            let mut x = rad * theta.cos();
            let mut y = rad * theta.sin();
            if d.kind == PD_CONE {
                x *= dist;
                y *= dist;
            }
            d.p1 + d.p2 * dist + d.u * x + d.v * y
        }
        PD_BLOB => {
            let x = d.p1.x + n_rand(d.radius1, r);
            let y = d.p1.y + n_rand(d.radius1, r);
            let z = d.p1.z + n_rand(d.radius1, r);
            PVec::new(x, y, z)
        }
        PD_DISC => {
            let theta = r.f() * 2.0 * PI;
            let rad = d.radius2 + r.f() * (d.radius1 - d.radius2);
            let x = rad * theta.cos();
            let y = rad * theta.sin();
            d.p1 + d.u * x + d.v * y
        }
        _ => PVec::default(),
    }
}

/// `pDomain::Within`.
fn within(d: &PDomain, pos: PVec, r: &mut ParticleRandom) -> bool {
    match d.kind {
        PD_BOX => {
            !(pos.x < d.p1.x
                || pos.x > d.p2.x
                || pos.y < d.p1.y
                || pos.y > d.p2.y
                || pos.z < d.p1.z
                || pos.z > d.p2.z)
        }
        PD_PLANE => dot(pos, d.p2) >= -d.radius1,
        PD_SPHERE => {
            let r_sqr = length2(pos - d.p1);
            r_sqr <= d.radius1_sqr && r_sqr >= d.radius2_sqr
        }
        PD_CYLINDER | PD_CONE => {
            let x = pos - d.p1;
            let dist = dot(d.p2, x) * d.radius2_sqr;
            if !(dist.is_nan() || (0.0..=1.0).contains(&dist)) {
                return false;
            }
            let xrad = x - d.p2 * dist;
            let r_sqr = length2(xrad);
            if d.kind == PD_CONE {
                r_sqr <= (dist * d.radius1) * (dist * d.radius1)
                    && r_sqr >= (dist * d.radius2) * (dist * d.radius2)
            } else {
                r_sqr <= d.radius1_sqr && r_sqr >= d.radius2 * d.radius2
            }
        }
        PD_BLOB => {
            let x = pos - d.p1;
            let gx = (length2(x) * d.radius2_sqr).exp() * d.radius2;
            r.f() < gx
        }
        _ => false,
    }
}

fn read_vec(r: &mut ByteReader) -> Result<PVec, ReadError> {
    // All twelve bytes or none, as the C++ reads them.
    let mut bytes = r.sub(12)?;
    Ok(PVec::new(bytes.f32()?, bytes.f32()?, bytes.f32()?))
}

fn read_domain(r: &mut ByteReader) -> Result<PDomain, ReadError> {
    Ok(PDomain {
        kind: r.u32()?,
        p1: read_vec(r)?,
        p2: read_vec(r)?,
        u: read_vec(r)?,
        v: read_vec(r)?,
        radius1: r.f32()?,
        radius2: r.f32()?,
        radius1_sqr: r.f32()?,
        radius2_sqr: r.f32()?,
    })
}

/// One parameter of an action, as the file stores it: a domain, a vector, a
/// float or the action's whole number, each in its slot.
#[derive(Clone, Copy)]
enum Param {
    Domain(usize),
    Vec(usize),
    F(usize),
    U,
}

/// The parameters of an action of `kind`, in file order (after its kind,
/// flags and kind again), or `None` for a kind effects don't use. Shadow of
/// Chernobyl's target colour has no time range.
fn action_params(kind: u32, soc_target_color: bool) -> Option<&'static [Param]> {
    use Param::{Domain, F, U, Vec};
    Some(match kind {
        // Avoid: position; look_ahead, magnitude and epsilon. Bounce: position;
        // oneMinusFriction, resilience and cutoffSqr.
        PA_AVOID | PA_BOUNCE => &[Domain(0), F(0), F(1), F(2)],
        PA_COPY_VERTEX_B => &[U], // copy_pos
        // Damping: damping; vlowSqr and vhighSqr.
        PA_DAMPING => &[Vec(0), F(0), F(1)],
        // Explosion: center; velocity, magnitude, stdev, age and epsilon.
        PA_EXPLOSION => &[Vec(0), F(0), F(1), F(2), F(3), F(4)],
        // Magnitude, epsilon and max_radius.
        PA_FOLLOW | PA_GRAVITATE | PA_MATCH_VELOCITY => &[F(0), F(1), F(2)],
        PA_GRAVITY => &[Vec(0)], // direction
        // Jet: center; acc; magnitude, epsilon and max_radius.
        PA_JET => &[Vec(0), Domain(0), F(0), F(1), F(2)],
        // Kill old: age_limit; kill_less_than.
        PA_KILL_OLD => &[F(0), U],
        PA_MOVE => &[],
        // OrbitLine: p, axis; magnitude, epsilon and max_radius. Vortex: center, axis;
        // magnitude, epsilon and max_radius.
        PA_ORBIT_LINE | PA_VORTEX => &[Vec(0), Vec(1), F(0), F(1), F(2)],
        // Center; magnitude, epsilon and max_radius.
        PA_ORBIT_POINT | PA_SCATTER => &[Vec(0), F(0), F(1), F(2)],
        PA_RANDOM_ACCEL | PA_RANDOM_DISPLACE | PA_RANDOM_VELOCITY => &[Domain(0)],
        PA_RESTORE => &[F(0)], // time_left
        // Kill_inside; position or velocity.
        PA_SINK | PA_SINK_VELOCITY => &[U, Domain(0)],
        // Position, velocity, rot, size and colour; alpha, particle_rate, age and
        // age_sigma; parent_vel; parent_motion.
        PA_SOURCE => &[
            Domain(0),
            Domain(1),
            Domain(2),
            Domain(3),
            Domain(4),
            F(0),
            F(1),
            F(2),
            F(3),
            Vec(0),
            F(4),
        ],
        // Min_speed and max_speed.
        PA_SPEED_LIMIT => &[F(0), F(1)],
        // Target colour: color; alpha, scale, timeFrom and timeTo.
        PA_TARGET_COLOR if soc_target_color => &[Vec(0), F(0), F(1)],
        PA_TARGET_COLOR => &[Vec(0), F(0), F(1), F(2), F(3)],
        // Target size: size and scale.
        PA_TARGET_SIZE => &[Vec(0), Vec(1)],
        // Rot; scale, or velocity; scale.
        PA_TARGET_ROTATE | PA_TARGET_ROTATE_D | PA_TARGET_VELOCITY | PA_TARGET_VELOCITY_D => {
            &[Vec(0), F(0)]
        }
        // Turbulence: frequency, octaves, magnitude, epsilon and offset (age: f[3], at
        // run time).
        PA_TURBULENCE => &[F(0), U, F(1), F(2), Vec(0)],
        _ => return None,
    })
}

/// Reads one action: its kind, flags, kind again and parameters. Returns
/// `None` for a kind effects don't use.
fn read_action(r: &mut ByteReader, soc_target_color: bool) -> Result<Option<PAction>, ReadError> {
    let mut a = PAction {
        kind: r.u32()?,
        flags: r.u32()?,
        ..Default::default()
    };
    r.u32()?; // type again
    let Some(params) = action_params(a.kind, soc_target_color) else {
        return Ok(None);
    };
    if a.kind == PA_TARGET_COLOR {
        a.f[3] = 1.0; // timeTo, where the file has no time range
    }
    for &param in params {
        match param {
            Param::Domain(slot) => a.domain[slot] = read_domain(r)?,
            Param::Vec(slot) => a.vec[slot] = read_vec(r)?,
            Param::F(slot) => a.f[slot] = r.f32()?,
            Param::U => a.u = r.u32()?,
        }
    }
    Ok(Some(a))
}

/// Reads an effect's action list (particle_actions_collection_io.cpp): a
/// count, then the actions. `soc_target_color` is for Shadow of Chernobyl's
/// `PATargetColor`, which has no time range. Returns the actions if the list
/// reads to its end, or nothing if it does not, or holds more than 256 actions
/// or a kind effects don't use.
fn read_actions(
    mut r: ByteReader,
    soc_target_color: bool,
) -> Result<Option<Vec<PAction>>, ReadError> {
    let mut out = Vec::new();
    if r.size() == 0 {
        return Ok(Some(out));
    }
    let count = r.u32()?;
    if count > 256 {
        return Ok(None);
    }
    for _ in 0..count {
        let Some(a) = read_action(&mut r, soc_target_color)? else {
            return Ok(None);
        };
        out.push(a);
    }
    Ok(r.at_end().then_some(out))
}

/// Returns a name as the library keeps it: `\` for `/`, in lower case.
fn key(s: &str) -> String {
    lower(&s.replace('/', "\\"))
}

// ---- noise.cpp ----

const B: usize = 256;

struct NoiseTables {
    p: [i32; B + B + 2],
    g: [[f32; 3]; B + B + 2],
}

impl NoiseTables {
    fn new() -> NoiseTables {
        // `noise3Init`, with MSVC's `rand()` after `srand(1)`. The tables start as
        // zeros, as the game's statics do: the shuffle reads one entry past those it
        // has filled.
        let mut t = NoiseTables {
            p: [0; B + B + 2],
            g: [[0.0; 3]; B + B + 2],
        };
        let mut holdrand = 1u32;
        let mut rnd = || {
            holdrand = holdrand.wrapping_mul(214_013).wrapping_add(2_531_011);
            ((holdrand >> 16) & 0x7fff) as i32
        };
        for g in t.g.iter_mut().take(B) {
            let mut v = [0.0f32; 3];
            let mut s;
            loop {
                for value in &mut v {
                    *value = ((rnd() % (B + B) as i32) - B as i32) as f32 / B as f32;
                }
                s = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
                if s.is_nan() || s <= 1.0 {
                    break;
                }
            }
            let s = s.sqrt();
            *g = v.map(|x| x / s);
        }
        for (i, p) in t.p.iter_mut().enumerate().take(B) {
            *p = i as i32;
        }
        let mut i = B;
        while i > 0 {
            let r = rnd();
            let k = t.p[i];
            let j = (r % B as i32) as usize;
            t.p[i] = t.p[j];
            t.p[j] = k;
            i -= 2;
        }
        for i in 0..B + 2 {
            t.p[B + i] = t.p[i];
            t.g[B + i] = t.g[i];
        }
        t
    }
}

fn noise() -> &'static NoiseTables {
    static TABLES: OnceLock<NoiseTables> = OnceLock::new();
    TABLES.get_or_init(NoiseTables::new)
}

/// Returns the noise's permutation table (514 entries), for the graphics card.
pub fn particle_noise_permutation() -> &'static [i32] {
    &noise().p
}

/// Returns the noise's gradients (514 of three), for the graphics card.
pub fn particle_noise_gradients() -> &'static [[f32; 3]] {
    &noise().g
}

/// X-Ray's turbulence noise (noise.cpp: Perlin's noise3, with the table made by
/// `srand(1)` and `rand()`).
pub fn particle_noise3(vec_in: PVec) -> f32 {
    let t = noise();
    let vec = [vec_in.x, vec_in.y, vec_in.z];
    let setup = |n: usize| -> (usize, usize, f32, f32) {
        let t = vec[n] + 10000.0;
        let tt = f32_to_i32(t); // _mm_cvtt_ss2si: truncation
        let b0 = (tt & (B as i32 - 1)) as usize;
        let b1 = (b0 + 1) & (B - 1);
        let r0 = t - tt as f32;
        (b0, b1, r0, r0 - 1.0)
    };
    let (bx0, bx1, rx0, rx1) = setup(0);
    let (by0, by1, ry0, ry1) = setup(1);
    let (bz0, bz1, rz0, rz1) = setup(2);
    let i = t.p[bx0] as usize;
    let j = t.p[bx1] as usize;
    let b00 = t.p[i + by0] as usize;
    let b10 = t.p[j + by0] as usize;
    let b01 = t.p[i + by1] as usize;
    let b11 = t.p[j + by1] as usize;
    let curve = |x: f32| x * x * (3.0 - 2.0 * x);
    let lerp = |x: f32, lo: f32, hi: f32| lo + x * (hi - lo);
    let at = |q: &[f32; 3], rx: f32, ry: f32, rz: f32| rx * q[0] + ry * q[1] + rz * q[2];
    let sx = curve(rx0);
    let sy = curve(ry0);
    let sz = curve(rz0);
    let mut u = at(&t.g[b00 + bz0], rx0, ry0, rz0);
    let mut v = at(&t.g[b10 + bz0], rx1, ry0, rz0);
    let mut a = lerp(sx, u, v);
    u = at(&t.g[b01 + bz0], rx0, ry1, rz0);
    v = at(&t.g[b11 + bz0], rx1, ry1, rz0);
    let mut b = lerp(sx, u, v);
    let c = lerp(sy, a, b);
    u = at(&t.g[b00 + bz1], rx0, ry0, rz1);
    v = at(&t.g[b10 + bz1], rx1, ry0, rz1);
    a = lerp(sx, u, v);
    u = at(&t.g[b01 + bz1], rx0, ry1, rz1);
    v = at(&t.g[b11 + bz1], rx1, ry1, rz1);
    b = lerp(sx, u, v);
    let d = lerp(sy, a, b);
    1.5 * lerp(sz, c, d)
}

pub fn particle_fractal_sum3(v: PVec, mut freq: f32, octaves: i32) -> f32 {
    let mut sum = 0.0f32;
    let boost = freq;
    let mut scaled = v * freq;
    for _ in 0..octaves {
        sum += particle_noise3(scaled) / freq;
        freq *= 2.059;
        scaled = v * freq;
    }
    sum * boost
}

/// `color_argb_f`: each channel floor(x * 255), clamped to 0..255.
pub fn particle_color(a: f32, r: f32, g: f32, b: f32) -> u32 {
    let c = |x: f32| f32_to_i32((x * 255.0).floor()).clamp(0, 255) as u32;
    (c(a) << 24) | (c(r) << 16) | (c(g) << 8) | c(b)
}

// ---- Library ----

#[derive(Clone, Debug, Default)]
pub struct ParticleLibrary {
    effects: Vec<Arc<ParticleEffectDef>>,
    groups: Vec<Arc<ParticleGroupDef>>,
}

/// `CPEDef::Load`. Returns nothing for an effect of another version or one
/// whose action list does not decode, and an error for one cut short.
fn read_effect(c: &ByteReader) -> Result<Option<ParticleEffectDef>, ReadError> {
    let mut e = ParticleEffectDef::default();
    let Some(mut version) = c.chunk(1) else {
        return Ok(None);
    };
    if version.u16()? != 1 {
        return Ok(None);
    }
    e.name = key(&c.require_chunk(2, "effect name")?.string_z());
    e.max_particles = c.require_chunk(3, "effect data")?.u32()?;
    if let Some(mut f) = c.chunk(5) {
        e.flags = f.u32()?;
    }
    let actions = c.require_chunk(4, "action list")?;
    // The Call of Pripyat and Clear Sky layout first, then Shadow of Chernobyl's.
    let try_read = |soc: bool| {
        read_actions(ByteReader::new(actions.data()), soc)
            .ok()
            .flatten()
    };
    match try_read(false).or_else(|| try_read(true)) {
        Some(read) => e.actions = read,
        None => return Ok(None),
    }
    if e.flags & ParticleEffectDef::SPRITE != 0
        && let Some(mut s) = c.chunk(7)
    {
        e.shader = s.string_z();
        e.texture = s.string_z();
    }
    if e.flags & ParticleEffectDef::FRAMED != 0
        && let Some(mut f) = c.chunk(6)
    {
        e.frame_size[0] = f.f32()?;
        e.frame_size[1] = f.f32()?;
        f.skip(8)?; // reserved
        e.frame_dim_x = f.u32()? as i32;
        e.frame_count = f.u32()? as i32;
        e.frame_speed = f.f32()?;
        if e.frame_dim_x <= 0 || e.frame_count <= 0 {
            e.flags &= !(ParticleEffectDef::FRAMED
                | ParticleEffectDef::ANIMATED
                | ParticleEffectDef::RANDOM_FRAME);
        }
    }
    if e.flags & ParticleEffectDef::TIME_LIMIT != 0
        && let Some(mut t) = c.chunk(8)
    {
        e.time_limit = t.f32()?;
    }
    if e.flags & ParticleEffectDef::COLLISION != 0
        && let Some(mut t) = c.chunk(0x21)
    {
        e.collide_one_minus_friction = t.f32()?;
        e.collide_resilience = t.f32()?;
        e.collide_sqr_cutoff = t.f32()?;
    }
    if e.flags & ParticleEffectDef::VELOCITY_SCALE != 0
        && let Some(mut v) = c.chunk(0x22)
    {
        let scale = read_vec(&mut v)?;
        e.velocity_scale = [scale.x, scale.y, scale.z];
    }
    if e.flags & ParticleEffectDef::ALIGN_TO_PATH != 0
        && let Some(mut v) = c.chunk(0x25)
    {
        let rotation = read_vec(&mut v)?;
        e.ap_default_rotation = [rotation.x, rotation.y, rotation.z];
    }
    Ok(Some(e))
}

/// `CPGDef::Load`.
fn read_group(c: &ByteReader) -> Result<Option<ParticleGroupDef>, ReadError> {
    let Some(mut version) = c.chunk(1) else {
        return Ok(None);
    };
    if version.u16()? != 3 {
        return Ok(None);
    }
    let mut g = ParticleGroupDef {
        name: key(&c.require_chunk(2, "group name")?.string_z()),
        ..Default::default()
    };
    if let Some(mut f) = c.chunk(3).filter(|f| f.size() >= 4) {
        g.flags = f.u32()?;
    }
    let mut explicit_limit = false;
    if let Some(mut t) = c.chunk(5) {
        g.time_limit = t.f32()?;
        explicit_limit = g.time_limit > 0.0;
    }
    if let Some(mut e) = c.chunk(4) {
        let n = e.u32()?;
        for _ in 0..n.min(256) {
            let item = ParticleGroupItem {
                effect: key(&e.string_z()),
                on_play_child: key(&e.string_z()),
                on_birth_child: key(&e.string_z()),
                on_dead_child: key(&e.string_z()),
                time0: e.f32()?,
                time1: e.f32()?,
                flags: e.u32()?,
            };
            if !explicit_limit && g.time_limit < item.time1 {
                g.time_limit = item.time1;
            }
            g.items.push(item);
        }
    }
    Ok(Some(g))
}

impl ParticleLibrary {
    /// Parses particles.xr. Effects whose action lists don't decode are
    /// skipped.
    ///
    /// The effects and the groups are kept in the order of their names. Where a
    /// file has two of one name, they stay in the file's order, so the first is
    /// the
    /// one found. The C++ sorts with `std::sort`, which does not say which of
    /// two
    /// equal names comes first.
    pub fn load(&mut self, data: &[u8]) {
        self.effects.clear();
        self.groups.clear();
        let root = ByteReader::new(data);
        // `PS_CHUNK_SECONDGEN` (3): effects (`CPEDef::Load`).
        if let Some(effects) = root.chunk(3) {
            for c in effects.sub_chunks() {
                if let Ok(Some(e)) = read_effect(&c) {
                    self.effects.push(Arc::new(e));
                }
            }
        }
        // `PS_CHUNK_THIRDGEN` (4): groups (`CPGDef::Load`).
        if let Some(groups) = root.chunk(4) {
            for c in groups.sub_chunks() {
                if let Ok(Some(g)) = read_group(&c) {
                    self.groups.push(Arc::new(g));
                }
            }
        }
        self.effects.sort_by(|a, b| a.name.cmp(&b.name));
        self.groups.sort_by(|a, b| a.name.cmp(&b.name));
    }

    /// Returns where the effect of a name is in
    /// [`ParticleLibrary::effect_at`]'s
    /// order, for the graphics card's tables. In any case, with `\` or `/`.
    pub fn find_effect_index(&self, name: &str) -> Option<usize> {
        let k = key(name);
        let at = self.effects.partition_point(|e| e.name < k);
        (at < self.effects.len() && self.effects[at].name == k).then_some(at)
    }

    /// Returns the effect of a name. In any case, with `\` or `/`.
    pub fn find_effect(&self, name: &str) -> Option<&Arc<ParticleEffectDef>> {
        self.find_effect_index(name).map(|at| &self.effects[at])
    }

    pub fn find_group(&self, name: &str) -> Option<&Arc<ParticleGroupDef>> {
        let k = key(name);
        let at = self.groups.partition_point(|g| g.name < k);
        (at < self.groups.len() && self.groups[at].name == k).then(|| &self.groups[at])
    }

    pub fn effect_count(&self) -> usize {
        self.effects.len()
    }

    pub fn group_count(&self) -> usize {
        self.groups.len()
    }

    pub fn effect_at(&self, i: usize) -> &Arc<ParticleEffectDef> {
        &self.effects[i]
    }

    pub fn group_at(&self, i: usize) -> &Arc<ParticleGroupDef> {
        &self.groups[i]
    }

    /// Returns the index of one of this library's definitions in
    /// [`ParticleLibrary::effect_at`]'s order.
    pub fn index_of(&self, def: &ParticleEffectDef) -> Option<usize> {
        self.effects
            .iter()
            .position(|e| std::ptr::eq(Arc::as_ptr(e), def))
    }
}

// ---- Simulation ----

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Particle {
    pub rot: f32,
    pub pos: PVec,
    pub pos_b: PVec,
    pub vel: PVec,
    pub size: PVec,
    /// ARGB, 8 bits each.
    pub color: u32,
    pub age: f32,
    /// The frame * 255.
    pub frame: u16,
    pub flags: u16,
}

impl Particle {
    pub const ANIMATE_CCW: u16 = 1 << 0;

    // `Fcolor::set(u32)`.
    pub fn r(&self) -> f32 {
        (1.0 / 255.0) * ((self.color >> 16) & 0xFF) as f32
    }
    pub fn g(&self) -> f32 {
        (1.0 / 255.0) * ((self.color >> 8) & 0xFF) as f32
    }
    pub fn b(&self) -> f32 {
        (1.0 / 255.0) * (self.color & 0xFF) as f32
    }
    pub fn a(&self) -> f32 {
        (1.0 / 255.0) * (self.color >> 24) as f32
    }
}

/// The level's static geometry, for effects that collide
/// (`CObjectSpace::RayPick`, static only): the nearest front-facing triangle
/// along `dir` (normalised) within `range` of `start`. On a hit, it gives the
/// distance and the triangle's normal (`mknormal` of its corners).
pub type ParticleRayPick = Arc<dyn Fn(PVec, PVec, f32) -> Option<(f32, PVec)> + Send + Sync>;

/// The sprite of one particle as `CParticleEffect::ParticleRenderStream` draws
/// it: the corners are pos +/- the two half axes. `mode` is 0 for facing the
/// camera (T = camera up, R = camera right), 1 for along its path (T = dir, R =
/// normalize(T x camera direction)), and 2 for fixed axes T and R.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleSprite {
    pub mode: i32,
    pub pos: PVec,
    pub dir: PVec,
    pub t: PVec,
    pub r: PVec,
    pub rx: f32,
    pub ry: f32,
    pub sina: f32,
    pub cosa: f32,
    /// lt.x, lt.y, rb.x and rb.y.
    pub uv: [f32; 4],
}

impl Default for ParticleSprite {
    fn default() -> ParticleSprite {
        ParticleSprite {
            mode: 0,
            pos: PVec::default(),
            dir: PVec::default(),
            t: PVec::default(),
            r: PVec::default(),
            rx: 0.0,
            ry: 0.0,
            sina: 0.0,
            cosa: 1.0,
            uv: [0.0, 0.0, 1.0, 1.0],
        }
    }
}

/// What a running effect tells of its particles (a group listens, to start and
/// stop the child effects): each as it is born (before it joins the others, at
/// the index it will have) and as it is removed. `seed` and `step` are the
/// effect's.
pub trait ParticleEvents {
    fn birth(&mut self, seed: u32, step: u32, particle: &mut Particle, index: u32);
    fn dead(&mut self, seed: u32, step: u32, particle: &mut Particle, index: u32);
}

/// Nobody listening.
struct NoEvents;

impl ParticleEvents for NoEvents {
    fn birth(&mut self, _seed: u32, _step: u32, _particle: &mut Particle, _index: u32) {}
    fn dead(&mut self, _seed: u32, _step: u32, _particle: &mut Particle, _index: u32) {}
}

/// One running effect: `CParticleEffect`, with its `ParticleEffect` and action
/// list.
#[derive(Clone)]
pub struct ParticleEffect {
    def: Arc<ParticleEffectDef>,
    /// Transformed (world) copies, with per-action state in `f` as in the game.
    actions: Vec<PAction>,
    particles: Vec<Particle>,
    seed: u32,
    step: u32,
    mem_dt: u32,
    elapsed_limit: f32,
    playing: bool,
    deferred_stop: bool,
    pub ray_pick: Option<ParticleRayPick>,
}

/// `PA_Avoid`'s settings for one step.
#[derive(Clone, Copy)]
struct Avoid {
    position: PDomain,
    look_ahead: f32,
    epsilon: f32,
    /// The magnitude times the step.
    magdt: f32,
    dt: f32,
}

impl Avoid {
    fn new(a: &PAction, dt: f32) -> Avoid {
        let (look_ahead, magnitude, epsilon) = (a.f[0], a.f[1], a.f[2]);
        Avoid {
            position: a.domain[0],
            look_ahead,
            epsilon,
            magdt: magnitude * dt,
            dt,
        }
    }

    /// Steers particles away from a plane ahead of them.
    fn plane(self, particles: &mut [Particle]) {
        let Avoid {
            position,
            look_ahead,
            epsilon,
            magdt,
            ..
        } = self;
        for m in particles.iter_mut() {
            let dist = dot(m.pos, position.p2) + position.radius1;
            if look_ahead < P_MAXFLOAT && (dist.is_nan() || dist >= look_ahead) {
                continue;
            }
            let vm = length(m.vel);
            let vn = m.vel / vm;
            let tmp = (position.p2 * (magdt / (dist * dist + epsilon))) + vn;
            m.vel = tmp * (vm / length(tmp));
        }
    }

    /// Steers particles away from a rectangle or triangle ahead of them.
    fn flat(self, particles: &mut [Particle]) {
        let Avoid {
            position,
            look_ahead,
            epsilon,
            magdt,
            dt,
            ..
        } = self;
        let (u, v) = (position.u, position.v);
        let un = u / position.radius1_sqr;
        let vn = v / position.radius2_sqr;
        let fnorm = normalize_safe(v - u);
        let wx = u.y * v.z - u.z * v.y;
        let wy = u.z * v.x - u.x * v.z;
        let wz = u.x * v.y - u.y * v.x;
        let det = 1.0
            / (wz * u.x * v.y - wz * u.y * v.x - u.z * wx * v.y - u.x * v.z * wy
                + v.z * wx * u.y
                + u.z * v.x * wy);
        let s1 = PVec::new(
            v.y * wz - v.z * wy,
            v.z * wx - v.x * wz,
            v.x * wy - v.y * wx,
        ) * det;
        let s2 = PVec::new(
            u.y * wz - u.z * wy,
            u.z * wx - u.x * wz,
            u.x * wy - u.y * wx,
        ) * -det;
        for m in particles.iter_mut() {
            let pnext = m.pos + m.vel * dt * look_ahead;
            let distold = dot(m.pos, position.p2) + position.radius1;
            let distnew = dot(pnext, position.p2) + position.radius1;
            if distold * distnew >= 0.0 {
                continue;
            }
            let nv = dot(position.p2, m.vel);
            let t = -distold / nv;
            let phit = m.pos + m.vel * t;
            let offset = phit - position.p1;
            let upos = dot(offset, s1);
            let vpos = dot(offset, s2);
            let s;
            if position.kind == PD_RECTANGLE {
                if upos < 0.0 || vpos < 0.0 || upos > 1.0 || vpos > 1.0 {
                    continue;
                }
                let uofs = (un * dot(un, offset)) - offset;
                let udist_sqr = length2(uofs);
                let vofs = (vn * dot(vn, offset)) - offset;
                let vdist_sqr = length2(vofs);
                let foffset = (u + v) - offset;
                let fofs = (un * dot(un, foffset)) - foffset;
                let fdist_sqr = length2(fofs);
                // Sic: `un`, as in the game.
                let gofs = (un * dot(un, foffset)) - foffset;
                let gdist_sqr = length2(gofs);
                if udist_sqr <= vdist_sqr && udist_sqr <= fdist_sqr && udist_sqr <= gdist_sqr {
                    s = uofs;
                } else if vdist_sqr <= fdist_sqr && vdist_sqr <= gdist_sqr {
                    s = vofs;
                } else if fdist_sqr <= gdist_sqr {
                    s = fofs;
                } else {
                    s = gofs;
                }
            } else {
                if upos < 0.0 || vpos < 0.0 || (upos + vpos) > 1.0 {
                    continue;
                }
                let uofs = (un * dot(un, offset)) - offset;
                let udist_sqr = length2(uofs);
                let vofs = (vn * dot(vn, offset)) - offset;
                let vdist_sqr = length2(vofs);
                let foffset = offset - u;
                let fofs = (fnorm * dot(fnorm, foffset)) - foffset;
                let fdist_sqr = length2(fofs);
                if udist_sqr <= vdist_sqr && udist_sqr <= fdist_sqr {
                    s = uofs;
                } else if vdist_sqr <= fdist_sqr {
                    s = vofs;
                } else {
                    s = fofs;
                }
            }
            let s = normalize_safe(s);
            let vm = length(m.vel);
            let vnorm = m.vel / vm;
            let tmp = (s * (magdt / (t * t + epsilon))) + vnorm;
            m.vel = tmp * (vm / length(tmp));
        }
    }

    /// Steers particles away from a disc ahead of them.
    fn disc(self, particles: &mut [Particle]) {
        let Avoid {
            position,
            look_ahead,
            epsilon,
            magdt,
            dt,
            ..
        } = self;
        let r1_sqr = position.radius1 * position.radius1;
        let r2_sqr = position.radius2 * position.radius2;
        for m in particles.iter_mut() {
            let pnext = m.pos + m.vel * dt * look_ahead;
            let distold = dot(m.pos, position.p2) + position.radius1_sqr;
            let distnew = dot(pnext, position.p2) + position.radius1_sqr;
            if distold * distnew >= 0.0 {
                continue;
            }
            let nv = dot(position.p2, m.vel);
            let t = -distold / nv;
            let phit = m.pos + m.vel * t;
            let offset = phit - position.p1;
            let rad = length2(offset);
            if rad > r1_sqr || rad < r2_sqr {
                continue;
            }
            let s = normalize_safe(offset);
            let vm = length(m.vel);
            let vnorm = m.vel / vm;
            let tmp = (s * (magdt / (t * t + epsilon))) + vnorm;
            m.vel = tmp * (vm / length(tmp));
        }
    }

    /// Steers particles away from a sphere ahead of them.
    fn sphere(self, particles: &mut [Particle]) {
        let Avoid {
            position,
            look_ahead,
            epsilon,
            magdt,
            ..
        } = self;
        let r_sqr = position.radius1 * position.radius1;
        for m in particles.iter_mut() {
            let vm = length(m.vel);
            let vnorm = m.vel / vm;
            let l = position.p1 - m.pos;
            let v = dot(l, vnorm);
            let disc = r_sqr - dot(l, l) + v * v;
            if disc < 0.0 {
                continue;
            }
            let t = v - disc.sqrt();
            if t < 0.0 || t > (vm * look_ahead) {
                continue;
            }
            let c = normalize_safe(cross(vnorm, l));
            let s = cross(vnorm, c);
            let tmp = (s * (magdt / (t * t + epsilon))) + vnorm;
            m.vel = tmp * (vm / length(tmp));
        }
    }
}

/// `PA_Bounce`'s settings for one step.
#[derive(Clone, Copy)]
struct Bounce {
    position: PDomain,
    one_minus_friction: f32,
    resilience: f32,
    cutoff_sqr: f32,
    dt: f32,
}

impl Bounce {
    fn new(a: &PAction, dt: f32) -> Bounce {
        Bounce {
            position: a.domain[0],
            one_minus_friction: a.f[0],
            resilience: a.f[1],
            cutoff_sqr: a.f[2],
            dt,
        }
    }

    /// Bounces a particle whose velocity's part along the surface's normal is
    /// `vn`: back with the resilience, and along the surface with the friction
    /// unless it is slower than the cutoff.
    fn respond(self, m: &mut Particle, vn: PVec) {
        let vt = m.vel - vn;
        if length2(vt) <= self.cutoff_sqr {
            m.vel = vt - vn * self.resilience;
        } else {
            m.vel = vt * self.one_minus_friction - vn * self.resilience;
        }
    }

    /// Bounces particles off a rectangle or triangle they are about to cross.
    fn flat(self, particles: &mut [Particle]) {
        let Bounce { position, dt, .. } = self;
        let (u, v) = (position.u, position.v);
        let wx = u.y * v.z - u.z * v.y;
        let wy = u.z * v.x - u.x * v.z;
        let wz = u.x * v.y - u.y * v.x;
        let det = 1.0
            / (wz * u.x * v.y - wz * u.y * v.x - u.z * wx * v.y - u.x * v.z * wy
                + v.z * wx * u.y
                + u.z * v.x * wy);
        let s1 = PVec::new(
            v.y * wz - v.z * wy,
            v.z * wx - v.x * wz,
            v.x * wy - v.y * wx,
        ) * det;
        let s2 = PVec::new(
            u.y * wz - u.z * wy,
            u.z * wx - u.x * wz,
            u.x * wy - u.y * wx,
        ) * -det;
        for m in particles.iter_mut() {
            let pnext = m.pos + m.vel * dt;
            let distold = dot(m.pos, position.p2) + position.radius1;
            let distnew = dot(pnext, position.p2) + position.radius1;
            if distold * distnew >= 0.0 {
                continue;
            }
            let nv = dot(position.p2, m.vel);
            let t = -distold / nv;
            let phit = m.pos + m.vel * t;
            let offset = phit - position.p1;
            let upos = dot(offset, s1);
            let vpos = dot(offset, s2);
            let outside = if position.kind == PD_TRIANGLE {
                upos < 0.0 || vpos < 0.0 || (upos + vpos) > 1.0
            } else {
                !(upos.is_nan() || (0.0..=1.0).contains(&upos))
                    || !(vpos.is_nan() || (0.0..=1.0).contains(&vpos))
            };
            if outside {
                continue;
            }
            let nmag = if position.kind == PD_TRIANGLE {
                nv
            } else {
                dot(m.vel, position.p2)
            };
            self.respond(m, position.p2 * nmag);
        }
    }

    /// Bounces particles off a disc they are about to cross.
    fn disc(self, particles: &mut [Particle]) {
        let Bounce { position, dt, .. } = self;
        let r1_sqr = position.radius1 * position.radius1;
        let r2_sqr = position.radius2 * position.radius2;
        for m in particles.iter_mut() {
            let pnext = m.pos + m.vel * dt;
            let distold = dot(m.pos, position.p2) + position.radius1_sqr;
            let distnew = dot(pnext, position.p2) + position.radius1_sqr;
            if distold * distnew >= 0.0 {
                continue;
            }
            let nv = dot(position.p2, m.vel);
            let t = -distold / nv;
            let phit = m.pos + m.vel * t;
            let offset = phit - position.p1;
            let rad = length2(offset);
            if rad > r1_sqr || rad < r2_sqr {
                continue;
            }
            self.respond(m, position.p2 * nv);
        }
    }

    /// Bounces particles off a plane they are about to cross.
    fn plane(self, particles: &mut [Particle]) {
        let Bounce { position, dt, .. } = self;
        for m in particles.iter_mut() {
            let pnext = m.pos + m.vel * dt;
            let distold = dot(m.pos, position.p2) + position.radius1;
            let distnew = dot(pnext, position.p2) + position.radius1;
            if distold * distnew >= 0.0 {
                continue;
            }
            let nmag = dot(m.vel, position.p2);
            self.respond(m, position.p2 * nmag);
        }
    }

    /// Bounces particles off a sphere they are about to cross.
    fn sphere(self, particles: &mut [Particle], count: u32, rnd: impl Fn(u32) -> ParticleRandom) {
        let Bounce {
            position,
            one_minus_friction,
            resilience,
            cutoff_sqr,
            dt,
        } = self;
        for i in 0..count {
            let m = &mut particles[i as usize];
            // `Within()` of a sphere draws nothing. This is kept for symmetry.
            let mut r = rnd(i);
            let pnext = m.pos + m.vel * dt;
            if within(&position, pnext, &mut r) {
                let pinside = within(&position, m.pos, &mut r);
                let n = normalize_safe(m.pos - position.p1);
                let nmag = dot(m.vel, n);
                let vn = n * nmag;
                let vt = m.vel - vn;
                if pinside {
                    if nmag < 0.0 {
                        m.vel = vt - vn;
                    }
                } else if length2(vt) <= cutoff_sqr {
                    m.vel = vt - vn * resilience;
                } else {
                    m.vel = vt * one_minus_friction - vn * resilience;
                }
            }
        }
    }
}

impl ParticleEffect {
    pub fn new(def: &Arc<ParticleEffectDef>, seed: u32) -> ParticleEffect {
        ParticleEffect {
            def: def.clone(),
            actions: def.actions.clone(),
            particles: Vec::with_capacity(def.max_particles.min(1024) as usize),
            seed,
            step: 0,
            mem_dt: 0,
            // `CParticleEffect::Compile`.
            elapsed_limit: if def.flags & ParticleEffectDef::TIME_LIMIT != 0 {
                def.time_limit
            } else {
                0.0
            },
            playing: false,
            deferred_stop: false,
            ray_pick: None,
        }
    }

    pub fn def(&self) -> &Arc<ParticleEffectDef> {
        &self.def
    }

    pub fn seed(&self) -> u32 {
        self.seed
    }

    /// `CParticleManager::PlayEffect` + `CParticleEffect::Play`.
    pub fn play(&mut self) {
        self.deferred_stop = false;
        self.playing = true;
        for a in &mut self.actions {
            match a.kind {
                PA_SOURCE => a.flags &= !PAction::SILENT,
                PA_EXPLOSION => a.f[3] = 0.0,  // age
                PA_TURBULENCE => a.f[3] = 0.0, // age
                _ => {}
            }
        }
    }

    /// `CParticleManager::StopEffect` + `CParticleEffect::Stop`.
    pub fn stop(&mut self, deferred: bool) {
        for a in &mut self.actions {
            if a.kind == PA_SOURCE {
                a.flags |= PAction::SILENT;
            }
        }
        if !deferred {
            self.particles.clear();
        }
        if deferred {
            self.deferred_stop = true;
        } else {
            self.playing = false;
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// `CParticleEffect::UpdateParent` (`bXFORM = FALSE`): an X-Ray row-major
    /// 4x4
    /// (rows i, j, k, c) and velocity.
    ///
    /// In `CParticleManager::Transform`, actions with `ALLOW_ROTATE` take the
    /// full
    /// transform, and the rest only its translation. Each action's
    /// `Transform()`
    /// builds its world copy again from the stored (local) one.
    pub fn update_parent(&mut self, full: &[f32; 16], vel: PVec) {
        let translation = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, full[12], full[13],
            full[14], 1.0,
        ];
        for (a, l) in self.actions.iter_mut().zip(&self.def.actions) {
            let m = if a.flags & PAction::ALLOW_ROTATE != 0 {
                full
            } else {
                &translation
            };
            match a.kind {
                PA_AVOID | PA_BOUNCE | PA_SINK => a.domain[0] = transform_domain(&l.domain[0], m),
                PA_EXPLOSION | PA_ORBIT_POINT | PA_SCATTER => {
                    a.vec[0] = transform_tiny(m, l.vec[0])
                }
                PA_JET => {
                    a.vec[0] = transform_tiny(m, l.vec[0]);
                    a.domain[0] = transform_domain_dir(&l.domain[0], m);
                }
                PA_ORBIT_LINE | PA_VORTEX => {
                    a.vec[0] = transform_tiny(m, l.vec[0]);
                    a.vec[1] = transform_dir(m, l.vec[1]);
                }
                PA_RANDOM_ACCEL | PA_RANDOM_DISPLACE | PA_RANDOM_VELOCITY | PA_SINK_VELOCITY => {
                    a.domain[0] = transform_domain_dir(&l.domain[0], m)
                }
                PA_SOURCE => {
                    a.domain[0] = transform_domain(&l.domain[0], m);
                    a.domain[1] = transform_domain_dir(&l.domain[1], m);
                    a.vec[0] = vel * a.f[4]; // parent_vel = vel * parent_motion
                }
                PA_TARGET_VELOCITY | PA_TARGET_VELOCITY_D => a.vec[0] = transform_dir(m, l.vec[0]),
                _ => {}
            }
        }
    }

    /// `CParticleEffect::OnFrame`: the frame time in milliseconds.
    pub fn on_frame(&mut self, frame_dt: u32) {
        self.on_frame_with(frame_dt, &mut NoEvents);
    }

    /// The same, telling `events` of every particle born and removed on the
    /// way.
    pub fn on_frame_with(&mut self, frame_dt: u32, events: &mut dyn ParticleEvents) {
        if !self.playing {
            return;
        }
        self.mem_dt = self.mem_dt.wrapping_add(frame_dt);
        let mut step_count = 0;
        if self.mem_dt >= DT_STEP_MS {
            step_count = (self.mem_dt / DT_STEP_MS).min(3);
            self.mem_dt %= DT_STEP_MS;
        }
        let flags = self.def.flags;
        while step_count != 0 {
            if flags & ParticleEffectDef::TIME_LIMIT != 0 && !self.deferred_stop {
                self.elapsed_limit -= DT_STEP;
                if self.elapsed_limit < 0.0 {
                    self.elapsed_limit = self.def.time_limit;
                    self.stop(true);
                    break;
                }
            }
            self.update(DT_STEP, events);
            if flags & (ParticleEffectDef::FRAMED | ParticleEffectDef::ANIMATED) != 0 {
                self.animate(DT_STEP);
            }
            if flags & ParticleEffectDef::COLLISION != 0 {
                self.collide(DT_STEP, events);
            }
            self.step = self.step.wrapping_add(1);
            if self.deferred_stop && self.particles.is_empty() {
                self.playing = false;
                self.deferred_stop = false;
                break;
            }
            step_count -= 1;
        }
    }

    pub fn particles(&self) -> &[Particle] {
        &self.particles
    }

    /// Returns the steps run so far, which key the random numbers.
    pub fn step_count(&self) -> u32 {
        self.step
    }

    /// `CParticleManager::Update`.
    fn update(&mut self, dt: f32, events: &mut dyn ParticleEvents) {
        let mut kill_old_time = 1.0f32;
        for i in 0..self.actions.len() {
            self.execute(i as u32, dt, &mut kill_old_time, events);
        }
    }

    /// `ParticleEffect::Add`, with the birth callbacks:
    /// `OnEffectParticleBirth`,
    /// then the group's.
    /// The new particle comes with its frame and flags 0, which the effect then
    /// sets.
    fn add(
        &mut self,
        mut p: Particle,
        random: &mut ParticleRandom,
        events: &mut dyn ParticleEvents,
    ) {
        if self.particles.len() >= self.def.max_particles as usize {
            return;
        }
        let flags = self.def.flags;
        if flags & ParticleEffectDef::RANDOM_FRAME != 0 {
            p.frame =
                f32_to_i32((random.i_below(self.def.frame_count) as f32 * 255.0).floor()) as u16;
        }
        if flags & ParticleEffectDef::ANIMATED != 0
            && flags & ParticleEffectDef::RANDOM_PLAYBACK != 0
            && random.i_below(2) != 0
        {
            p.flags |= Particle::ANIMATE_CCW;
        }
        events.birth(self.seed, self.step, &mut p, self.particles.len() as u32);
        self.particles.push(p);
    }

    /// `ParticleEffect::Remove`: the last particle takes the removed one's
    /// place
    /// ("не менять правило удаления !!! (dependence ParticleGroup)").
    fn remove(&mut self, i: u32, events: &mut dyn ParticleEvents) {
        if self.particles.is_empty() {
            return;
        }
        events.dead(self.seed, self.step, &mut self.particles[i as usize], i);
        self.particles.swap_remove(i as usize);
    }

    /// `CPEDef::ExecuteAnimate`.
    fn animate(&mut self, dt: f32) {
        let frame_count = self.def.frame_count as f32;
        let speed_fac = self.def.frame_speed * dt;
        for m in &mut self.particles {
            let mut f = f32::from(m.frame) / 255.0
                + (if m.flags & Particle::ANIMATE_CCW != 0 {
                    -1.0
                } else {
                    1.0
                }) * speed_fac;
            if f > frame_count {
                f -= frame_count;
            }
            if f < 0.0 {
                f += frame_count;
            }
            m.frame = f32_to_i32((f * 255.0).floor()) as u16;
        }
    }

    /// `CPEDef::ExecuteCollision` (static geometry only).
    fn collide(&mut self, dt: f32, events: &mut dyn ParticleEvents) {
        let Some(ray_pick) = self.ray_pick.clone() else {
            return;
        };
        let def = self.def.clone();
        let mut i = self.particles.len() as i32 - 1;
        while i >= 0 {
            let at = i as usize;
            let mut pick_count = 0;
            loop {
                let mut pick_needed = false;
                let m = self.particles[at];
                let dir = m.pos - m.pos_b;
                let dist = length(dir);
                if dist >= EPS {
                    let dir = div(dir, dist);
                    if let Some((_, n)) = ray_pick(m.pos_b, dir, dist) {
                        pick_count += 1;
                        if def.flags & ParticleEffectDef::COLLISION_DEL != 0 {
                            self.remove(i as u32, events);
                        } else {
                            let m = &mut self.particles[at];
                            let nmag = dot(m.vel, n);
                            let vn = n * nmag;
                            let vt = m.vel - vn;
                            if length2(vt) <= def.collide_sqr_cutoff {
                                m.vel = vt - vn * def.collide_resilience;
                            } else {
                                m.vel = vt * def.collide_one_minus_friction
                                    - vn * def.collide_resilience;
                            }
                            m.pos = m.pos_b + m.vel * dt;
                            pick_needed = true;
                        }
                    }
                } else {
                    self.particles[at].pos = m.pos_b;
                }
                if !(pick_needed && pick_count < 2) {
                    break;
                }
            }
            i -= 1;
        }
    }

    /// `PA_Avoid`: steers particles away from a domain they are heading into.
    fn avoid(&mut self, a: &PAction, dt: f32) {
        let avoid = Avoid::new(a, dt);
        match avoid.position.kind {
            PD_PLANE => avoid.plane(&mut self.particles),
            PD_RECTANGLE | PD_TRIANGLE => avoid.flat(&mut self.particles),
            PD_DISC => avoid.disc(&mut self.particles),
            PD_SPHERE => avoid.sphere(&mut self.particles),
            _ => {}
        }
    }

    /// `PA_Bounce`: bounces particles off a domain.
    fn bounce(&mut self, a: &PAction, dt: f32, count: u32, rnd: impl Fn(u32) -> ParticleRandom) {
        let bounce = Bounce::new(a, dt);
        match bounce.position.kind {
            PD_TRIANGLE | PD_RECTANGLE => bounce.flat(&mut self.particles),
            PD_DISC => bounce.disc(&mut self.particles),
            PD_PLANE => bounce.plane(&mut self.particles),
            PD_SPHERE => bounce.sphere(&mut self.particles, count, rnd),
            _ => {}
        }
    }

    /// `PA_Restore`: brings particles back to their B positions and velocities
    /// over the time left.
    fn restore(&mut self, a: &mut PAction, dt: f32) {
        if a.f[0] <= 0.0 {
            for m in &mut self.particles {
                m.pos = m.pos_b;
                m.vel = PVec::default();
            }
        } else {
            let t = a.f[0];
            let dt_sqr = dt * dt;
            let t_sqr_inv_2dt = dt * 2.0 / (t * t);
            let t_cub_inv_3dt_sqr = dt_sqr * 3.0 / (t * t * t);
            for m in &mut self.particles {
                let mut b = (-2.0 * t * m.vel.x + 3.0 * m.pos_b.x - 3.0 * m.pos.x) * t_sqr_inv_2dt;
                let mut c =
                    (t * m.vel.x - m.pos_b.x - m.pos_b.x + m.pos.x + m.pos.x) * t_cub_inv_3dt_sqr;
                m.vel.x += c + b;
                b = (-2.0 * t * m.vel.y + 3.0 * m.pos_b.y - 3.0 * m.pos.y) * t_sqr_inv_2dt;
                c = (t * m.vel.y - m.pos_b.y - m.pos_b.y + m.pos.y + m.pos.y) * t_cub_inv_3dt_sqr;
                m.vel.y += c + b;
                b = (-2.0 * t * m.vel.z + 3.0 * m.pos_b.z - 3.0 * m.pos.z) * t_sqr_inv_2dt;
                c = (t * m.vel.z - m.pos_b.z - m.pos_b.z + m.pos.z + m.pos.z) * t_cub_inv_3dt_sqr;
                m.vel.z += c + b;
            }
        }
        a.f[0] -= dt;
    }

    /// `PA_Source`: adds particles in its domains, at its rate.
    fn source(
        &mut self,
        a: &PAction,
        dt: f32,
        count: u32,
        rnd: impl Fn(u32) -> ParticleRandom,
        events: &mut dyn ParticleEvents,
    ) {
        if a.flags & PAction::SILENT == 0 {
            let max_particles = self.def.max_particles;
            let mut rate = f32_to_i32((a.f[1] * dt).floor());
            let mut dither = rnd(0xFFFF_FFFF);
            if dither.f() < a.f[1] * dt - rate as f32 {
                rate = rate.wrapping_add(1);
            }
            if count.wrapping_add(rate as u32) > max_particles {
                rate = (max_particles as i32).wrapping_sub(count as i32);
            }
            for i in 0..rate {
                let mut r = rnd(i as u32);
                let pos = generate(&a.domain[0], &mut r);
                let mut siz = generate(&a.domain[3], &mut r);
                if a.flags & PAction::SINGLE_SIZE != 0 {
                    siz = PVec::new(siz.x, siz.x, siz.x);
                }
                let rt = generate(&a.domain[2], &mut r);
                let vel = generate(&a.domain[1], &mut r) + a.vec[0];
                let col = generate(&a.domain[4], &mut r);
                let ag = a.f[2] + n_rand(a.f[3], &mut r);
                // `posB` is an uninitialised local in the game when it doesn't track the
                // position.
                let pos_b = if a.flags & PAction::VERTEX_B_TRACKS != 0 {
                    pos
                } else {
                    PVec::default()
                };
                let particle = Particle {
                    pos,
                    pos_b,
                    size: siz,
                    rot: rt.x,
                    vel,
                    color: particle_color(a.f[0], col.x, col.y, col.z),
                    age: ag,
                    frame: 0,
                    flags: 0,
                };
                self.add(particle, &mut r, events);
            }
        }
    }

    /// `PA_CopyVertexB`: copies the particles' positions to their B positions,
    /// if it is to.
    fn copy_vertex_b(&mut self, a: &PAction) {
        if a.u != 0 {
            for m in &mut self.particles {
                m.pos_b = m.pos;
            }
        }
    }

    /// `PA_Damping`: slows the particles whose speed is in its range.
    fn damping(&mut self, a: &PAction, dt: f32) {
        let scale = PVec::new(
            1.0 - (1.0 - a.vec[0].x) * dt,
            1.0 - (1.0 - a.vec[0].y) * dt,
            1.0 - (1.0 - a.vec[0].z) * dt,
        );
        for m in &mut self.particles {
            let v_sqr = length2(m.vel);
            if v_sqr >= a.f[0] && v_sqr <= a.f[1] {
                m.vel.x *= scale.x;
                m.vel.y *= scale.y;
                m.vel.z *= scale.z;
            }
        }
    }

    /// `PA_Explosion`: pushes the particles away from a centre, with a wave
    /// that grows with its age.
    fn explosion(&mut self, a: &mut PAction, dt: f32) {
        let radius = a.f[0] * a.f[3]; // velocity * age
        let magdt = a.f[1] * dt;
        let one_over_sigma = 1.0 / a.f[2];
        let inexp = -0.5 * (one_over_sigma * one_over_sigma);
        let outexp = ONEOVERSQRT2PI * one_over_sigma;
        for m in &mut self.particles {
            let dir = m.pos - a.vec[0];
            let dist_sqr = length2(dir);
            let dist = dist_sqr.sqrt();
            let dist_from_wave_sqr = (radius - dist) * (radius - dist);
            let gd = (dist_from_wave_sqr * inexp).exp() * outexp;
            m.vel = m.vel + dir * (gd * magdt / ((dist + EPS) * (dist_sqr + a.f[4])));
        }
        a.f[3] += dt;
    }

    /// `PA_Follow`: accelerates each particle towards the next one.
    fn follow(&mut self, a: &PAction, dt: f32, count: u32) {
        let (magdt, epsilon, max_radius_sqr) = (a.f[0] * dt, a.f[1], a.f[2] * a.f[2]);
        // `p_count - 1` is unsigned in the game, so 0 particles would wrap.
        for i in 0..count.saturating_sub(1) as usize {
            let tohim = self.particles[i + 1].pos - self.particles[i].pos;
            let tohimlen_sqr = length2(tohim);
            if max_radius_sqr < P_MAXFLOAT
                && (tohimlen_sqr.is_nan() || tohimlen_sqr >= max_radius_sqr)
            {
                continue;
            }
            let m = &mut self.particles[i];
            m.vel = m.vel + tohim * (magdt / (tohimlen_sqr.sqrt() * (tohimlen_sqr + epsilon)));
        }
    }

    /// `PA_Gravitate` and `PA_MatchVelocity`: accelerates each pair of
    /// particles towards each other, or towards each other's velocity.
    fn gravitate(&mut self, a: &PAction, dt: f32, count: u32) {
        let (magdt, epsilon, max_radius_sqr) = (a.f[0] * dt, a.f[1], a.f[2] * a.f[2]);
        for i in 0..count as usize {
            for j in i + 1..count as usize {
                let tohim = self.particles[j].pos - self.particles[i].pos;
                let mut tohimlen_sqr = length2(tohim);
                if a.kind == PA_GRAVITATE {
                    tohimlen_sqr += EPS_S;
                }
                if max_radius_sqr < P_MAXFLOAT
                    && (tohimlen_sqr.is_nan() || tohimlen_sqr >= max_radius_sqr)
                {
                    continue;
                }
                let acc = if a.kind == PA_GRAVITATE {
                    tohim * (magdt / (tohimlen_sqr.sqrt() * (tohimlen_sqr + epsilon)))
                } else {
                    self.particles[j].vel * (magdt / (tohimlen_sqr + epsilon))
                };
                self.particles[i].vel = self.particles[i].vel + acc;
                self.particles[j].vel = self.particles[j].vel - acc;
            }
        }
    }

    /// `PA_Gravity`: accelerates the particles in a direction.
    fn gravity(&mut self, a: &PAction, dt: f32) {
        let ddir = a.vec[0] * dt;
        for m in &mut self.particles {
            m.vel = m.vel + ddir;
        }
    }

    /// `PA_Jet`: accelerates the particles near a centre by an acceleration
    /// from a domain.
    fn jet(&mut self, a: &PAction, dt: f32, count: u32, rnd: impl Fn(u32) -> ParticleRandom) {
        let (magdt, epsilon, max_radius_sqr) = (a.f[0] * dt, a.f[1], a.f[2] * a.f[2]);
        for i in 0..count {
            let m = &mut self.particles[i as usize];
            let dir = m.pos - a.vec[0];
            let r_sqr = length2(dir);
            if max_radius_sqr < P_MAXFLOAT && (r_sqr.is_nan() || r_sqr >= max_radius_sqr) {
                continue;
            }
            let mut r = rnd(i);
            let accel = generate(&a.domain[0], &mut r);
            m.vel = m.vel + accel * (magdt / (r_sqr + epsilon));
        }
    }

    /// `PA_KillOld`: kills the particles past (or short of) an age.
    fn kill_old(
        &mut self,
        a: &PAction,
        count: u32,
        tm_max: &mut f32,
        events: &mut dyn ParticleEvents,
    ) {
        *tm_max = a.f[0];
        let mut i = count as i32 - 1;
        while i >= 0 {
            if (self.particles[i as usize].age < a.f[0]) == (a.u != 0) {
                self.remove(i as u32, events);
            }
            i -= 1;
        }
    }

    /// `PA_Move`: ages the particles and moves them by their velocity.
    fn move_particles(&mut self, dt: f32) {
        for m in &mut self.particles {
            m.age += dt;
            m.pos_b = m.pos;
            m.pos = m.pos + m.vel * dt;
        }
    }

    /// `PA_OrbitLine`: accelerates the particles towards a line.
    fn orbit_line(&mut self, a: &PAction, dt: f32) {
        let (magdt, epsilon, max_radius_sqr) = (a.f[0] * dt, a.f[1], a.f[2] * a.f[2]);
        for m in &mut self.particles {
            let f = m.pos - a.vec[0];
            let w = a.vec[1] * dot(f, a.vec[1]);
            let into = w - f;
            let r_sqr = length2(into);
            if max_radius_sqr < P_MAXFLOAT && (r_sqr.is_nan() || r_sqr >= max_radius_sqr) {
                continue;
            }
            m.vel = m.vel + into * (magdt / (r_sqr.sqrt() + (r_sqr + epsilon)));
        }
    }

    /// `PA_OrbitPoint`: accelerates the particles towards a point.
    fn orbit_point(&mut self, a: &PAction, dt: f32) {
        let (magdt, epsilon, max_radius_sqr) = (a.f[0] * dt, a.f[1], a.f[2] * a.f[2]);
        for m in &mut self.particles {
            let dir = a.vec[0] - m.pos;
            let r_sqr = length2(dir);
            if max_radius_sqr < P_MAXFLOAT && (r_sqr.is_nan() || r_sqr >= max_radius_sqr) {
                continue;
            }
            m.vel = m.vel + dir * (magdt / (r_sqr.sqrt() + (r_sqr + epsilon)));
        }
    }

    /// `PA_Scatter`: accelerates the particles away from a point.
    fn scatter(&mut self, a: &PAction, dt: f32) {
        let (magdt, epsilon, max_radius_sqr) = (a.f[0] * dt, a.f[1], a.f[2] * a.f[2]);
        for m in &mut self.particles {
            let dir = m.pos - a.vec[0];
            let r_sqr = length2(dir);
            if max_radius_sqr < P_MAXFLOAT && (r_sqr.is_nan() || r_sqr >= max_radius_sqr) {
                continue;
            }
            let accel = dir / r_sqr.sqrt();
            m.vel = m.vel + accel * (magdt / (r_sqr + epsilon));
        }
    }

    /// `PA_RandomAccel`: accelerates the particles by an acceleration from a
    /// domain.
    fn random_accel(
        &mut self,
        a: &PAction,
        dt: f32,
        count: u32,
        rnd: impl Fn(u32) -> ParticleRandom,
    ) {
        for i in 0..count {
            let mut r = rnd(i);
            let m = &mut self.particles[i as usize];
            m.vel = m.vel + generate(&a.domain[0], &mut r) * dt;
        }
    }

    /// `PA_RandomDisplace`: moves the particles by an offset from a domain.
    fn random_displace(
        &mut self,
        a: &PAction,
        dt: f32,
        count: u32,
        rnd: impl Fn(u32) -> ParticleRandom,
    ) {
        for i in 0..count {
            let mut r = rnd(i);
            let m = &mut self.particles[i as usize];
            m.pos = m.pos + generate(&a.domain[0], &mut r) * dt;
        }
    }

    /// `PA_RandomVelocity`: gives the particles a velocity from a domain.
    fn random_velocity(&mut self, a: &PAction, count: u32, rnd: impl Fn(u32) -> ParticleRandom) {
        for i in 0..count {
            let mut r = rnd(i);
            self.particles[i as usize].vel = generate(&a.domain[0], &mut r);
        }
    }

    /// `PA_Sink` and `PA_SinkVelocity`: kills the particles whose position or
    /// velocity is inside (or outside) a domain.
    fn sink(
        &mut self,
        a: &PAction,
        count: u32,
        rnd: impl Fn(u32) -> ParticleRandom,
        events: &mut dyn ParticleEvents,
    ) {
        let mut i = count as i32 - 1;
        while i >= 0 {
            let mut r = rnd(i as u32);
            let m = &self.particles[i as usize];
            if within(
                &a.domain[0],
                if a.kind == PA_SINK { m.pos } else { m.vel },
                &mut r,
            ) == (a.u != 0)
            {
                self.remove(i as u32, events);
            }
            i -= 1;
        }
    }

    /// `PA_SpeedLimit`: keeps the particles' speeds between a minimum and a
    /// maximum.
    fn speed_limit(&mut self, a: &PAction) {
        let min_sqr = a.f[0] * a.f[0];
        let max_sqr = a.f[1] * a.f[1];
        for m in &mut self.particles {
            let s_sqr = length2(m.vel);
            if s_sqr < min_sqr && s_sqr != 0.0 {
                m.vel = m.vel * (a.f[0] / s_sqr.sqrt());
            } else if s_sqr > max_sqr {
                m.vel = m.vel * (a.f[1] / s_sqr.sqrt());
            }
        }
    }

    /// `PA_TargetColor`: moves the particles' colour towards a target, in a
    /// part of their lives.
    fn target_color(&mut self, a: &PAction, dt: f32, tm_max: f32) {
        let scale_fac = a.f[1] * dt;
        for m in &mut self.particles {
            if m.age < a.f[2] * tm_max || m.age > a.f[3] * tm_max {
                continue;
            }
            let (r, g, b, al) = (m.r(), m.g(), m.b(), m.a()); // Fcolor::set(u32)
            m.color = particle_color(
                al + (a.f[0] - al) * scale_fac,
                r + (a.vec[0].x - r) * scale_fac,
                g + (a.vec[0].y - g) * scale_fac,
                b + (a.vec[0].z - b) * scale_fac,
            );
        }
    }

    /// `PA_TargetSize`: moves the particles' size towards a target.
    fn target_size(&mut self, a: &PAction, dt: f32) {
        let (sx, sy, sz) = (a.vec[1].x * dt, a.vec[1].y * dt, a.vec[1].z * dt);
        for m in &mut self.particles {
            let mut dif = a.vec[0] - m.size;
            dif.x *= sx;
            dif.y *= sy;
            dif.z *= sz;
            m.size = m.size + dif;
        }
    }

    /// `PA_TargetRotate`: moves the particles' rotation towards a target.
    fn target_rotate(&mut self, a: &PAction, dt: f32) {
        let scale_fac = a.f[0] * dt;
        let r = a.vec[0].x.abs();
        for m in &mut self.particles {
            let sign = if m.rot >= 0.0 { scale_fac } else { -scale_fac };
            let dif = (r - m.rot.abs()) * sign;
            m.rot += dif;
        }
    }

    /// `PA_TargetVelocity`: moves the particles' velocity towards a target.
    fn target_velocity(&mut self, a: &PAction, dt: f32) {
        let scale_fac = a.f[0] * dt;
        for m in &mut self.particles {
            m.vel = m.vel + (a.vec[0] - m.vel) * scale_fac;
        }
    }

    /// `PA_Vortex`: turns the particles about an axis.
    fn vortex(&mut self, a: &PAction, dt: f32) {
        let (magdt, epsilon, max_radius_sqr) = (a.f[0] * dt, a.f[1], a.f[2] * a.f[2]);
        for m in &mut self.particles {
            let offset = m.pos - a.vec[0];
            let r_sqr = length2(offset);
            if max_radius_sqr < P_MAXFLOAT && r_sqr > max_radius_sqr {
                continue;
            }
            let r = r_sqr.sqrt();
            let offnorm = offset / r;
            let axis_proj = dot(offnorm, a.vec[1]);
            let w = a.vec[1] * axis_proj;
            let u = offnorm - w;
            let v = cross(a.vec[1], u);
            let theta = magdt / (r_sqr + epsilon);
            let s = theta.sin();
            let c = theta.cos();
            let offset = (u * c + v * s + w) * r;
            m.pos = offset + a.vec[0];
        }
    }

    /// `PA_Turbulence`: pushes the particles along a noise field.
    fn turbulence(&mut self, a: &mut PAction, dt: f32) {
        a.f[3] += dt; // age
        let (frequency, magnitude, epsilon) = (a.f[0], a.f[1], a.f[2]);
        let octaves = a.u as i32;
        for m in &mut self.particles {
            let pv = m.pos + a.vec[0] * a.f[3];
            let vx = PVec::new(pv.x + epsilon, pv.y, pv.z);
            let vy = PVec::new(pv.x, pv.y + epsilon, pv.z);
            let vz = PVec::new(pv.x, pv.y, pv.z + epsilon);
            let d = particle_fractal_sum3(pv, frequency, octaves);
            let dx = particle_fractal_sum3(vx, frequency, octaves);
            let dy = particle_fractal_sum3(vy, frequency, octaves);
            let dz = particle_fractal_sum3(vz, frequency, octaves);
            let dd = (PVec::new(dx, dy, dz) - PVec::new(d, d, d)) * magnitude;
            // The game's SSE sums the squares as (x + z) + y.
            let vmo = ((m.vel.x * m.vel.x + m.vel.z * m.vel.z) + m.vel.y * m.vel.y).sqrt();
            m.vel = m.vel + dd;
            let vmn = ((m.vel.x * m.vel.x + m.vel.z * m.vel.z) + m.vel.y * m.vel.y).sqrt();
            m.vel = m.vel * (vmo / vmn);
        }
    }

    fn execute(&mut self, index: u32, dt: f32, tm_max: &mut f32, events: &mut dyn ParticleEvents) {
        // The action is worked on as a copy and put back, as what it keeps between
        // steps is in it.
        let mut a = self.actions[index as usize];
        let count = self.particles.len() as u32;
        let (seed, step) = (self.seed, self.step);
        let rnd = |i: u32| ParticleRandom::new(seed, step, index, i);
        match a.kind {
            PA_AVOID => self.avoid(&a, dt),
            PA_BOUNCE => self.bounce(&a, dt, count, rnd),
            PA_COPY_VERTEX_B => self.copy_vertex_b(&a),
            PA_DAMPING => self.damping(&a, dt),
            PA_EXPLOSION => self.explosion(&mut a, dt),
            PA_FOLLOW => self.follow(&a, dt, count),
            PA_GRAVITATE | PA_MATCH_VELOCITY => self.gravitate(&a, dt, count),
            PA_GRAVITY => self.gravity(&a, dt),
            PA_JET => self.jet(&a, dt, count, rnd),
            PA_KILL_OLD => self.kill_old(&a, count, tm_max, events),
            PA_MOVE => self.move_particles(dt),
            PA_ORBIT_LINE => self.orbit_line(&a, dt),
            PA_ORBIT_POINT => self.orbit_point(&a, dt),
            PA_SCATTER => self.scatter(&a, dt),
            PA_RANDOM_ACCEL => self.random_accel(&a, dt, count, rnd),
            PA_RANDOM_DISPLACE => self.random_displace(&a, dt, count, rnd),
            PA_RANDOM_VELOCITY => self.random_velocity(&a, count, rnd),
            PA_RESTORE => self.restore(&mut a, dt),
            PA_SINK | PA_SINK_VELOCITY => self.sink(&a, count, rnd, events),
            PA_SOURCE => self.source(&a, dt, count, rnd, events),
            PA_SPEED_LIMIT => self.speed_limit(&a),
            PA_TARGET_COLOR => self.target_color(&a, dt, *tm_max),
            PA_TARGET_SIZE => self.target_size(&a, dt),
            PA_TARGET_ROTATE | PA_TARGET_ROTATE_D => self.target_rotate(&a, dt),
            PA_TARGET_VELOCITY | PA_TARGET_VELOCITY_D => self.target_velocity(&a, dt),
            PA_VORTEX => self.vortex(&a, dt),
            PA_TURBULENCE => self.turbulence(&mut a, dt),
            _ => {} // CallActionList: not used by effects
        }
        // Adding and removing particles leaves the actions alone, so the copy is still
        // the one.
        self.actions[index as usize] = a;
    }

    /// `SFrame::CalculateTC` for a particle's frame: (lt.x, lt.y, rb.x, rb.y).
    pub fn frame_uv(&self, p: &Particle) -> [f32; 4] {
        let def = &self.def;
        if def.flags & ParticleEffectDef::FRAMED == 0 {
            return [0.0, 0.0, 1.0, 1.0];
        }
        // `SFrame::CalculateTC(iFloor(frame / 255))`.
        let frame = f32_to_i32((f32::from(p.frame) / 255.0).floor());
        let left = (frame % def.frame_dim_x) as f32 * def.frame_size[0];
        let top = (frame / def.frame_dim_x) as f32 * def.frame_size[1];
        [left, top, left + def.frame_size[0], top + def.frame_size[1]]
    }

    /// `CParticleEffect::ParticleRenderStream`, without `bXFORM`, which Noolith
    /// doesn't use.
    pub fn sprite(&self, m: &Particle) -> ParticleSprite {
        let def = &self.def;
        let mut s = ParticleSprite {
            pos: m.pos,
            sina: m.rot.sin(),
            cosa: m.rot.cos(),
            uv: self.frame_uv(m),
            rx: m.size.x * 0.5,
            ry: m.size.y * 0.5,
            ..Default::default()
        };
        let mut speed = 0.0f32;
        let mut speed_calculated = false;
        let flags = def.flags;
        if flags & ParticleEffectDef::VELOCITY_SCALE != 0 {
            speed = length(m.vel);
            speed_calculated = true;
            s.rx += speed * def.velocity_scale[0];
            s.ry += speed * def.velocity_scale[1];
        }
        if flags & ParticleEffectDef::ALIGN_TO_PATH != 0 {
            if !speed_calculated {
                speed = length(m.vel);
            }
            let ap = def.ap_default_rotation;
            if speed < EPS_S && flags & ParticleEffectDef::WORLD_ALIGN != 0 {
                // `M.setXYZ(ap)` = `setHPB(ap.y, ap.x, ap.z)`, with T = M.k and R = M.i.
                let (h, p, b) = (ap[1], ap[0], ap[2]);
                let (sh, ch, sp, cp, sb, cb) =
                    (h.sin(), h.cos(), p.sin(), p.cos(), b.sin(), b.cos());
                let (cc, cs, sc, ss) = (ch * cb, ch * sb, sh * cb, sh * sb);
                s.mode = 2;
                s.r = PVec::new(cc - sp * ss, -cp * sb, sp * cs + sc);
                s.t = PVec::new(-cp * sh, sp, cp * ch);
            } else if speed >= EPS_S && flags & ParticleEffectDef::FACE_ALIGN != 0 {
                let k = div(m.vel, speed);
                let mut j = PVec::new(0.0, 1.0, 0.0);
                if dot(j, k).abs() > 0.99 {
                    j = PVec::new(0.0, 0.0, 1.0);
                }
                let i = normalize(cross(j, k));
                j = normalize(cross(k, i));
                s.mode = 2;
                s.t = j;
                s.r = i;
            } else {
                s.mode = 1;
                if speed >= EPS_S {
                    s.dir = div(m.vel, speed);
                } else {
                    // `setHP(-ap.y, -ap.x)`.
                    let (h, p) = (-ap[1], -ap[0]);
                    s.dir = PVec::new(-p.cos() * h.sin(), p.sin(), p.cos() * h.cos());
                }
                s.t = s.dir;
            }
        }
        s
    }
}

// ---- Group ----

/// One item of a running group: its effect and the child effects its
/// particles started.
#[derive(Clone, Default)]
pub struct ParticleGroupItemState {
    pub effect: Option<ParticleEffect>,
    /// On-play children, one per particle (in the same order).
    pub related: Vec<Option<ParticleEffect>>,
    /// On-birth and on-death children, and stopped related ones.
    pub free: Vec<ParticleEffect>,
    /// The item's child effects, looked up when the group is made.
    on_play_child: Option<Arc<ParticleEffectDef>>,
    on_birth_child: Option<Arc<ParticleEffectDef>>,
    on_dead_child: Option<Arc<ParticleEffectDef>>,
}

/// `SItem::StartFreeChild` and `StartRelatedChild`: `Play`, then `UpdateParent`
/// at the particle (moving with it).
fn make_child(
    def: &Option<Arc<ParticleEffectDef>>,
    ray_pick: &Option<ParticleRayPick>,
    parent_seed: u32,
    parent_step: u32,
    m: &Particle,
    kind: u32,
    index: u32,
) -> Option<ParticleEffect> {
    let def = def.as_ref()?;
    let mut c = ParticleEffect::new(
        def,
        particle_child_seed(parent_seed, parent_step, kind, index),
    );
    c.ray_pick = ray_pick.clone();
    let vel = div(m.pos - m.pos_b, DT_STEP);
    c.play();
    c.update_parent(&at(m.pos), vel);
    Some(c)
}

/// Returns the matrix that only moves to a point.
fn at(pos: PVec) -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, pos.x, pos.y, pos.z, 1.0,
    ]
}

/// `OnGroupParticleBirth` and `OnGroupParticleDead` for one item, while its
/// effect runs.
struct ItemEvents<'a> {
    item: &'a ParticleGroupItem,
    related: &'a mut Vec<Option<ParticleEffect>>,
    free: &'a mut Vec<ParticleEffect>,
    on_play_child: &'a Option<Arc<ParticleEffectDef>>,
    on_birth_child: &'a Option<Arc<ParticleEffectDef>>,
    on_dead_child: &'a Option<Arc<ParticleEffectDef>>,
    ray_pick: &'a Option<ParticleRayPick>,
}

impl ParticleEvents for ItemEvents<'_> {
    fn birth(&mut self, seed: u32, step: u32, m: &mut Particle, index: u32) {
        let it = self.item;
        if it.flags & ParticleGroupItem::ON_BIRTH_CHILD != 0
            && !it.on_birth_child.is_empty()
            && let Some(c) = make_child(self.on_birth_child, self.ray_pick, seed, step, m, 0, index)
        {
            self.free.push(c);
        }
        if it.flags & ParticleGroupItem::ON_PLAY_CHILD != 0 {
            let child = if it.on_play_child.is_empty() {
                None
            } else {
                make_child(self.on_play_child, self.ray_pick, seed, step, m, 1, index)
            };
            self.related.push(child);
        }
    }

    fn dead(&mut self, seed: u32, step: u32, m: &mut Particle, index: u32) {
        let it = self.item;
        if it.flags & ParticleGroupItem::ON_PLAY_CHILD != 0 && (index as usize) < self.related.len()
        {
            // `StopRelatedChild`: stops it and moves it to the free list, and the last
            // takes its place.
            if let Some(mut c) = self.related.swap_remove(index as usize) {
                c.stop(true);
                self.free.push(c);
            }
        }
        if it.flags & ParticleGroupItem::ON_DEAD_CHILD != 0
            && !it.on_dead_child.is_empty()
            && let Some(c) = make_child(self.on_dead_child, self.ray_pick, seed, step, m, 2, index)
        {
            self.free.push(c);
        }
    }
}

/// A group: `CParticleGroup`, with its items and their child effects.
#[derive(Clone)]
pub struct ParticleGroup {
    def: Arc<ParticleGroupDef>,
    items: Vec<ParticleGroupItemState>,
    ray_pick: Option<ParticleRayPick>,
    time: f32,
    playing: bool,
    deferred_stop: bool,
}

impl ParticleGroup {
    /// `CParticleGroup::Compile`.
    pub fn new(library: &ParticleLibrary, def: &Arc<ParticleGroupDef>, seed: u32) -> ParticleGroup {
        let items = def
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| match library.find_effect(&item.effect) {
                None => ParticleGroupItemState::default(),
                Some(e) => ParticleGroupItemState {
                    effect: Some(ParticleEffect::new(e, particle_item_seed(seed, i as u32))),
                    related: Vec::new(),
                    free: Vec::new(),
                    on_play_child: library.find_effect(&item.on_play_child).cloned(),
                    on_birth_child: library.find_effect(&item.on_birth_child).cloned(),
                    on_dead_child: library.find_effect(&item.on_dead_child).cloned(),
                },
            })
            .collect();
        ParticleGroup {
            def: def.clone(),
            items,
            ray_pick: None,
            time: 0.0,
            playing: false,
            deferred_stop: false,
        }
    }

    pub fn def(&self) -> &Arc<ParticleGroupDef> {
        &self.def
    }

    pub fn play(&mut self) {
        self.time = 0.0;
        self.deferred_stop = false;
        self.playing = true;
    }

    pub fn stop(&mut self, deferred: bool) {
        if deferred {
            self.deferred_stop = true;
        } else {
            self.playing = false;
        }
        for item in &mut self.items {
            item_stop(item, deferred);
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn update_parent(&mut self, m: &[f32; 16], velocity: PVec) {
        for s in &mut self.items {
            if let Some(effect) = &mut s.effect {
                effect.update_parent(m, velocity);
            }
        }
    }

    pub fn set_ray_pick(&mut self, pick: Option<ParticleRayPick>) {
        for s in &mut self.items {
            for effect in s
                .effect
                .iter_mut()
                .chain(s.related.iter_mut().flatten())
                .chain(s.free.iter_mut())
            {
                effect.ray_pick = pick.clone();
            }
        }
        self.ray_pick = pick;
    }

    pub fn items(&self) -> &[ParticleGroupItemState] {
        &self.items
    }

    /// `CParticleGroup::SItem::OnFrame`.
    fn item_on_frame(&mut self, i: usize, ms: u32, playing: &mut bool) {
        let def = &self.def.items[i];
        let ParticleGroupItemState {
            effect,
            related,
            free,
            on_play_child,
            on_birth_child,
            on_dead_child,
        } = &mut self.items[i];
        if let Some(effect) = effect {
            effect.on_frame_with(
                ms,
                &mut ItemEvents {
                    item: def,
                    related,
                    free,
                    on_play_child,
                    on_birth_child,
                    on_dead_child,
                    ray_pick: &self.ray_pick,
                },
            );
            if effect.is_playing() {
                *playing = true;
                if def.flags & ParticleGroupItem::ON_PLAY_CHILD != 0
                    && !def.on_play_child.is_empty()
                {
                    for (m, child) in effect.particles().iter().zip(related.iter_mut()) {
                        if let Some(child) = child {
                            child.update_parent(&at(m.pos), div(m.pos - m.pos_b, DT_STEP));
                        }
                    }
                }
            }
        }
        for c in related.iter_mut().flatten() {
            c.on_frame(ms);
            if c.is_playing() {
                *playing = true;
            } else if def.flags & ParticleGroupItem::ON_PLAY_CHILD_REWIND != 0 {
                c.play();
            }
        }
        free.retain_mut(|c| {
            c.on_frame(ms);
            if c.is_playing() {
                *playing = true;
            }
            c.is_playing()
        });
    }

    /// `CParticleGroup::OnFrame`.
    pub fn on_frame(&mut self, ms: u32) {
        if !self.playing {
            return;
        }
        let ct = self.time;
        let f_dt = ms as f32 / 1000.0;
        for i in 0..self.items.len() {
            let item = &self.def.items[i];
            if item.flags & ParticleGroupItem::ENABLED == 0 {
                continue;
            }
            let s = &mut self.items[i];
            if s.effect.as_ref().is_some_and(|effect| effect.is_playing()) {
                if ct <= item.time1 && ct + f_dt >= item.time1 {
                    item_stop(s, item.flags & ParticleGroupItem::DEFERRED_STOP != 0);
                }
            } else if !self.deferred_stop
                && ct <= item.time0
                && ct + f_dt >= item.time0
                && let Some(effect) = &mut s.effect
            {
                effect.play();
            }
        }
        self.time += f_dt;
        if self.time > self.def.time_limit && self.def.time_limit > 0.0 && !self.deferred_stop {
            self.stop(true);
        }

        let mut playing = false;
        for i in 0..self.items.len() {
            self.item_on_frame(i, ms, &mut playing);
        }
        if self.deferred_stop && !playing {
            self.playing = false;
            self.deferred_stop = false;
        }
    }
}

fn item_stop(s: &mut ParticleGroupItemState, deferred: bool) {
    for effect in s
        .effect
        .iter_mut()
        .chain(s.related.iter_mut().flatten())
        .chain(s.free.iter_mut())
    {
        effect.stop(deferred);
    }
    if !deferred {
        s.related.clear();
        s.free.clear();
    }
}

// ---- Player ----

/// An effect or a group by name, as `CParticlesObject` plays them.
#[derive(Clone, Default)]
pub struct ParticlePlayer {
    effect: Option<ParticleEffect>,
    group: Option<ParticleGroup>,
}

impl ParticlePlayer {
    pub fn new() -> ParticlePlayer {
        ParticlePlayer::default()
    }

    /// Returns false if the library has no effect or group of that name.
    pub fn create(&mut self, library: &ParticleLibrary, name: &str, seed: u32) -> bool {
        self.effect = None;
        self.group = None;
        if let Some(g) = library.find_group(name) {
            self.group = Some(ParticleGroup::new(library, g, seed));
        } else if let Some(e) = library.find_effect(name) {
            self.effect = Some(ParticleEffect::new(e, seed));
        } else {
            return false;
        }
        true
    }

    pub fn update_parent(&mut self, m: &[f32; 16], velocity: PVec) {
        if let Some(group) = &mut self.group {
            group.update_parent(m, velocity);
        } else if let Some(effect) = &mut self.effect {
            effect.update_parent(m, velocity);
        }
    }

    /// `CParticlesObject::Play`: starts, and runs the first 33 ms at once.
    pub fn play(&mut self) {
        if let Some(group) = &mut self.group {
            group.play();
        } else if let Some(effect) = &mut self.effect {
            effect.play();
        }
        self.on_frame(33); // dwLastTime = now - 33; PerformAllTheWork
    }

    pub fn stop(&mut self, deferred: bool) {
        if let Some(group) = &mut self.group {
            group.stop(deferred);
        } else if let Some(effect) = &mut self.effect {
            effect.stop(deferred);
        }
    }

    pub fn on_frame(&mut self, ms: u32) {
        if let Some(group) = &mut self.group {
            group.on_frame(ms);
        } else if let Some(effect) = &mut self.effect {
            effect.on_frame(ms);
        }
    }

    pub fn is_playing(&self) -> bool {
        match (&self.group, &self.effect) {
            (Some(group), _) => group.is_playing(),
            (None, Some(effect)) => effect.is_playing(),
            (None, None) => false,
        }
    }

    pub fn set_ray_pick(&mut self, pick: Option<ParticleRayPick>) {
        if let Some(group) = &mut self.group {
            group.set_ray_pick(pick);
        } else if let Some(effect) = &mut self.effect {
            effect.ray_pick = pick;
        }
    }

    pub fn effect(&self) -> Option<&ParticleEffect> {
        self.effect.as_ref()
    }

    pub fn group(&self) -> Option<&ParticleGroup> {
        self.group.as_ref()
    }

    /// Gives every effect (items and their children) to `f`, with the group
    /// item it
    /// belongs to (0 for an effect).
    pub fn for_each_effect(&self, f: &mut dyn FnMut(&ParticleEffect, usize)) {
        if let Some(effect) = &self.effect {
            f(effect, 0);
        }
        if let Some(group) = &self.group {
            for (i, s) in group.items().iter().enumerate() {
                for effect in s
                    .effect
                    .iter()
                    .chain(s.related.iter().flatten())
                    .chain(s.free.iter())
                {
                    f(effect, i);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32(b: &mut Vec<u8>, v: u32) {
        b.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(b: &mut Vec<u8>, v: f32) {
        b.extend_from_slice(&v.to_le_bytes());
    }
    fn chunk(to: &mut Vec<u8>, id: u32, data: &[u8]) {
        u32(to, id);
        u32(to, data.len() as u32);
        to.extend_from_slice(data);
    }
    /// Writes a point domain at `p`.
    fn point(b: &mut Vec<u8>, p: [f32; 3]) {
        u32(b, PD_POINT);
        for v in p.into_iter().chain([0.0; 13]) {
            f32(b, v);
        }
    }

    /// Makes an effect: 90 particles a second from a point, rising a metre a
    /// second, and dead after half a second.
    fn effect(name: &str, max: u32) -> Vec<u8> {
        let mut list = Vec::new();
        u32(&mut list, 3);
        for kind in [PA_SOURCE, PA_MOVE, PA_KILL_OLD] {
            u32(&mut list, kind);
            u32(&mut list, 0);
            u32(&mut list, kind);
            match kind {
                PA_SOURCE => {
                    point(&mut list, [0.0, 0.0, 0.0]); // position
                    point(&mut list, [0.0, 1.0, 0.0]); // velocity
                    point(&mut list, [0.0, 0.0, 0.0]); // rotation
                    point(&mut list, [0.5, 0.5, 0.5]); // size
                    point(&mut list, [1.0, 0.5, 0.25]); // colour
                    for v in [1.0, 90.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] {
                        f32(&mut list, v); // alpha, rate, age, age_sigma; parent_vel; parent_motion
                    }
                }
                PA_KILL_OLD => {
                    f32(&mut list, 0.5);
                    u32(&mut list, 0);
                }
                _ => {}
            }
        }
        let mut body = Vec::new();
        chunk(&mut body, 1, &1u16.to_le_bytes());
        chunk(&mut body, 2, format!("{name}\0").as_bytes());
        chunk(&mut body, 3, &max.to_le_bytes());
        chunk(&mut body, 4, &list);
        chunk(&mut body, 5, &ParticleEffectDef::SPRITE.to_le_bytes());
        chunk(&mut body, 7, b"particles\\add\0pfx\\pfx_smoke\0");
        body
    }

    fn library() -> ParticleLibrary {
        let mut effects = Vec::new();
        chunk(&mut effects, 0, &effect("Zones/Steam", 40));
        chunk(&mut effects, 1, &effect("fx\\spark", 8));
        // A group: steam from the start, with each of its particles starting a spark as
        // it dies.
        let mut items = Vec::new();
        u32(&mut items, 1);
        items.extend_from_slice(b"zones\\steam\0\0\0fx\\spark\0");
        f32(&mut items, 0.0);
        f32(&mut items, 10.0);
        u32(
            &mut items,
            ParticleGroupItem::ENABLED | ParticleGroupItem::ON_DEAD_CHILD,
        );
        let mut group = Vec::new();
        chunk(&mut group, 1, &3u16.to_le_bytes());
        chunk(&mut group, 2, b"zones\\steam_group\0");
        chunk(&mut group, 4, &items);
        let mut groups = Vec::new();
        chunk(&mut groups, 0, &group);
        let mut file = Vec::new();
        chunk(&mut file, 3, &effects);
        chunk(&mut file, 4, &groups);
        let mut lib = ParticleLibrary::default();
        lib.load(&file);
        lib
    }

    #[test]
    fn numbers() {
        // MSVC's `rand()` after `srand(1)`.
        let mut random = ParticleRandom { hold: 1 };
        assert_eq!([random.i(), random.i(), random.i()], [41, 18467, 6334]);
        assert_eq!(particle_color(1.0, 0.5, -1.0, 2.0), 0xFF7F_00FF);
        assert_eq!(particle_color(f32::NAN, 0.0, 0.0, 1e30), 0);
        // The noise: its tables wrap round, and it is 0 on the lattice. The game's
        // shuffle starts one entry past the 256 it filled, so the table is not quite a
        // permutation.
        let (p, g) = (particle_noise_permutation(), particle_noise_gradients());
        assert_eq!((p.len(), g.len()), (514, 514));
        assert!(
            p[256..].iter().zip(p).all(|(a, b)| a == b)
                && g[256..].iter().zip(g).all(|(a, b)| a == b)
        );
        assert!(p.iter().all(|v| (0..256).contains(v)));
        assert!(
            g[..256]
                .iter()
                .all(|v| ((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() - 1.0).abs() < 1e-5)
        );
        assert_eq!(particle_noise3(PVec::new(3.0, -7.0, 12.0)), 0.0);
        assert!(particle_noise3(PVec::new(0.3, 0.6, 0.9)).abs() < 1.5);
    }

    #[test]
    fn library_and_effect() {
        let lib = library();
        assert_eq!((lib.effect_count(), lib.group_count()), (2, 1));
        // Sorted by name, and found whatever the case or the slash.
        assert_eq!(lib.effect_at(0).name, "fx\\spark");
        let steam = lib.find_effect("ZONES\\steam").unwrap();
        assert_eq!(
            (
                steam.max_particles,
                steam.actions.len(),
                steam.shader.as_str()
            ),
            (40, 3, "particles\\add")
        );
        assert_eq!(
            (lib.find_effect_index("zones/steam"), lib.index_of(steam)),
            (Some(1), Some(1))
        );
        assert!(
            lib.find_effect("zones\\smoke").is_none()
                && lib.find_group("zones/steam_group").is_some()
        );

        // 33 ms steps: two or three particles the first step (90 a second is 2.97 a
        // step, the fraction a matter of chance), and at most three steps a frame.
        let mut effect = ParticleEffect::new(steam, 7);
        effect.on_frame(100);
        assert!(effect.particles().is_empty()); // not playing yet
        effect.play();
        effect.on_frame(33);
        assert!((2..=3).contains(&effect.particles().len()) && effect.step_count() == 1);
        let p = effect.particles()[0];
        assert!(
            (p.pos.y - DT_STEP).abs() < 1e-6
                && p.color == 0xFFFF_7F3F
                && p.size == PVec::new(0.5, 0.5, 0.5)
        );
        effect.on_frame(1000);
        assert_eq!(effect.step_count(), 4);
        // No more than its 40, with the oldest gone after half a second.
        for _ in 0..30 {
            effect.on_frame(33);
        }
        assert!(
            effect.particles().len() <= 40
                && effect.particles().iter().all(|p| p.age < 0.5 + DT_STEP)
        );
        // A deferred stop lets the particles there are die, and then the effect has
        // stopped.
        effect.stop(true);
        for _ in 0..20 {
            effect.on_frame(33);
        }
        assert!(!effect.is_playing() && effect.particles().is_empty());
        // The same seed, the same particles.
        let run = |seed| {
            let mut effect = ParticleEffect::new(steam, seed);
            effect.play();
            effect.on_frame(99);
            effect.particles().to_vec()
        };
        assert_eq!(run(3), run(3));
    }

    #[test]
    fn group_children() {
        let lib = library();
        let mut player = ParticlePlayer::new();
        assert!(!player.create(&lib, "no such", 1) && player.create(&lib, "Zones/Steam_Group", 1));
        player.play();
        for _ in 0..12 {
            player.on_frame(33);
        }
        // Half a second has not passed, so no particle has died, and no spark has
        // started.
        let item = &player.group().unwrap().items()[0];
        assert!(
            item.effect
                .as_ref()
                .is_some_and(|effect| !effect.particles().is_empty())
                && item.free.is_empty()
        );
        for _ in 0..12 {
            player.on_frame(33);
        }
        let item = &player.group().unwrap().items()[0];
        assert!(
            !item.free.is_empty()
                && item
                    .free
                    .iter()
                    .all(|spark| spark.def().name == "fx\\spark")
        );
        let mut effects = 0;
        player.for_each_effect(&mut |_, item| {
            assert_eq!(item, 0);
            effects += 1;
        });
        assert_eq!(effects, 1 + item.free.len());
        // Stopped at once, so nothing is left.
        player.stop(false);
        assert!(!player.is_playing() && player.group().unwrap().items()[0].free.is_empty());
    }
}
