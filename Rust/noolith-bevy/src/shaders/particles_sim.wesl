// X-Ray particle effects on the GPU: the `EffectCS` compute kernel of
// `Shaders/NoolithParticles.usf` (`NoolithGpuParticles.cpp`, on the
// `unreal-last` branch). See `particles/gpu.rs` and `particles_prep.wesl`.
//
// One 64-thread workgroup simulates one running emitter in X-Ray space
// (metres, Y up), keeping order-sensitive particle removals, births and child
// pool spawns on thread 0 with `ParticleRandom` keyed sequences matching the
// CPU simulator. At the end of the step it writes 6 `rgba32float` texels per
// slot into `render_data` in Bevy world space (metres, X right, Y up, -Z
// forward) for `shaders/particle.wesl` (`FLAG_GPU`).

const THREADS: u32 = 64u;
const MAX_ACTIONS: u32 = 16u;
const ACTION_VECS: u32 = 31u;
const DEF_DWORDS: u32 = 32u;
const EMITTER_DWORDS: u32 = 32u;
const ITEM_DWORDS: u32 = 16u;
const POOL_DWORDS: u32 = 8u;
const PARTICLE_VECS: u32 = 5u;
const RENDER_TEXELS: u32 = 6u;
const RENDER_WIDTH: u32 = 4096u;
const KILL_WORDS: u32 = 512u;
const NO_INDEX: u32 = 0xFFFFFFFFu;

const EF_PLAYING: u32 = 1u;
const EF_DEFERRED: u32 = 2u;
const EF_INUSE: u32 = 4u;
const EF_RELATED: u32 = 8u;
const EF_REWIND: u32 = 16u;
const EF_CLEARED: u32 = 32u;
const EF_DIRTY: u32 = 64u;
const EF_CHILD: u32 = 128u;

const DF_FRAMED: u32 = 1u << 10u;
const DF_ANIMATED: u32 = 1u << 11u;
const DF_RANDOM_FRAME: u32 = 1u << 12u;
const DF_RANDOM_PLAYBACK: u32 = 1u << 13u;
const DF_TIME_LIMIT: u32 = 1u << 14u;
const DF_ALIGN_TO_PATH: u32 = 1u << 15u;
const DF_COLLISION: u32 = 1u << 16u;
const DF_COLLISION_DEL: u32 = 1u << 17u;
const DF_VELOCITY_SCALE: u32 = 1u << 18u;
const DF_WORLD_ALIGN: u32 = 1u << 20u;
const DF_FACE_ALIGN: u32 = 1u << 21u;

const IF_ON_PLAY_CHILD: u32 = 1u << 1u;
const IF_ON_PLAY_REWIND: u32 = 1u << 4u;
const IF_ON_BIRTH_CHILD: u32 = 1u << 5u;
const IF_ON_DEAD_CHILD: u32 = 1u << 6u;

const AF_ALLOW_ROTATE: u32 = 1u << 1u;
const AF_SINGLE_SIZE: u32 = 1u << 29u;
const AF_VERTEXB_TRACKS: u32 = 1u << 31u;

const PD_POINT: u32 = 0u;
const PD_LINE: u32 = 1u;
const PD_TRIANGLE: u32 = 2u;
const PD_PLANE: u32 = 3u;
const PD_BOX: u32 = 4u;
const PD_SPHERE: u32 = 5u;
const PD_CYLINDER: u32 = 6u;
const PD_CONE: u32 = 7u;
const PD_BLOB: u32 = 8u;
const PD_DISC: u32 = 9u;
const PD_RECTANGLE: u32 = 10u;

const PA_AVOID: u32 = 0u;
const PA_BOUNCE: u32 = 1u;
const PA_COPY_VERTEXB: u32 = 3u;
const PA_DAMPING: u32 = 4u;
const PA_EXPLOSION: u32 = 5u;
const PA_FOLLOW: u32 = 6u;
const PA_GRAVITATE: u32 = 7u;
const PA_GRAVITY: u32 = 8u;
const PA_JET: u32 = 9u;
const PA_KILL_OLD: u32 = 10u;
const PA_MATCH_VELOCITY: u32 = 11u;
const PA_MOVE: u32 = 12u;
const PA_ORBIT_LINE: u32 = 13u;
const PA_ORBIT_POINT: u32 = 14u;
const PA_RANDOM_ACCEL: u32 = 15u;
const PA_RANDOM_DISPLACE: u32 = 16u;
const PA_RANDOM_VELOCITY: u32 = 17u;
const PA_RESTORE: u32 = 18u;
const PA_SINK: u32 = 19u;
const PA_SINK_VELOCITY: u32 = 20u;
const PA_SOURCE: u32 = 21u;
const PA_SPEED_LIMIT: u32 = 22u;
const PA_TARGET_COLOR: u32 = 23u;
const PA_TARGET_SIZE: u32 = 24u;
const PA_TARGET_ROTATE: u32 = 25u;
const PA_TARGET_ROTATE_D: u32 = 26u;
const PA_TARGET_VELOCITY: u32 = 27u;
const PA_TARGET_VELOCITY_D: u32 = 28u;
const PA_VORTEX: u32 = 29u;
const PA_TURBULENCE: u32 = 30u;
const PA_SCATTER: u32 = 31u;

const P_MAXFLOAT: f32 = 1.0e16;
const P_EPS_S: f32 = 0.0000001;
const P_EPS: f32 = 0.0000100;
const ONE_OVER_SQRT_2PI: f32 = 0.398942280401;
const FDT_STEP: f32 = 0.033;
const UDT_STEP: u32 = 33u;
const FLT_MIN_NORMAL: f32 = 1.175494351e-38;

const E_DEF: u32 = 0u;
const E_FLAGS: u32 = 1u;
const E_COUNT: u32 = 2u;
const E_MEMDT: u32 = 3u;
const E_ELAPSED: u32 = 4u;
const E_SEED: u32 = 5u;
const E_STEP: u32 = 6u;
const E_SLOT: u32 = 7u;
const E_ACTIONSTATE: u32 = 8u;
const E_FRAMEMS: u32 = 9u;
const E_ITEM: u32 = 11u;
const E_M: u32 = 12u;
const E_VEL: u32 = 28u;
const E_REGION: u32 = 31u;

const I_FLAGS: u32 = 1u;
const I_POOLPLAY: u32 = 4u;
const I_POOLBIRTH: u32 = 5u;
const I_POOLDEAD: u32 = 6u;

const PO_FIRST: u32 = 0u;
const PO_COUNT: u32 = 1u;

const D_FLAGS: u32 = 0u;
const D_MAX: u32 = 1u;
const D_ACTIONFIRST: u32 = 2u;
const D_ACTIONCOUNT: u32 = 3u;
const D_FRAMESIZE: u32 = 4u;
const D_FRAMEDIMX: u32 = 6u;
const D_FRAMECOUNT: u32 = 7u;
const D_FRAMESPEED: u32 = 8u;
const D_TIMELIMIT: u32 = 9u;
const D_FRICTION: u32 = 10u;
const D_RESILIENCE: u32 = 11u;
const D_CUTOFF: u32 = 12u;
const D_VELSCALE: u32 = 13u;
const D_APROT: u32 = 16u;

struct SimUniform {
    actions_offset: u32,
    noise_perm_offset: u32,
    noise_grad_offset: u32,
    cells_offset: u32,
    cell_tris_offset: u32,
    tris_offset: u32,
    effects_offset: u32,
    effect_count: u32,
    children_offset: u32,
    child_count: u32,
    force_render: u32,
    _pad0: u32,
}

@group(0) @binding(0) var<storage, read> static_tables: array<u32>;
@group(0) @binding(1) var<storage, read> collision_tables: array<u32>;
@group(0) @binding(2) var<storage, read> frame_inputs: array<u32>;
@group(0) @binding(3) var<storage, read_write> emitters: array<u32>;
@group(0) @binding(4) var<storage, read_write> action_states: array<u32>;
@group(0) @binding(5) var<storage, read_write> particles: array<vec4<u32>>;
@group(0) @binding(6) var<storage, read> items: array<u32>;
@group(0) @binding(7) var<storage, read> pools: array<u32>;
@group(0) @binding(8) var render_data: texture_storage_2d<rgba32float, write>;
@group(0) @binding(9) var<uniform> uniforms: SimUniform;

// ---- Workgroup state for the running emitter --------------------------------

var<workgroup> g_action: array<vec4<u32>, 496>; // MAX_ACTIONS * ACTION_VECS
var<workgroup> g_emitter: u32;
var<workgroup> g_def: u32;
var<workgroup> g_flags: u32;
var<workgroup> g_count: u32;
var<workgroup> g_mem_dt: u32;
var<workgroup> g_elapsed: f32;
var<workgroup> g_seed: u32;
var<workgroup> g_step: u32;
var<workgroup> g_slot: u32;
var<workgroup> g_action_state: u32;
var<workgroup> g_action_count: u32;
var<workgroup> g_item: u32;
var<workgroup> g_region: u32;
var<workgroup> g_frame_ms: u32;
var<workgroup> g_max: u32;
var<workgroup> g_run_state: u32; // 0 = skip, 1 = clear unused pool slot, 2 = simulate
var<workgroup> g_steps: u32;
var<workgroup> g_break: u32;
var<workgroup> g_rate: u32;
var<workgroup> g_tm_max: f32;
var<workgroup> g_state: array<f32, 16>;
var<workgroup> g_silent: array<u32, 16>;
var<workgroup> g_kill: array<atomic<u32>, 512>;

// ---- Small math and random helpers ------------------------------------------

fn div_v(a: vec3<f32>, s: f32) -> vec3<f32> {
    return vec3<f32>(a.x / s, a.y / s, a.z / s);
}

fn div_r(a: vec3<f32>, s: f32) -> vec3<f32> {
    let invs = 1.0 / s;
    return vec3<f32>(a.x * invs, a.y * invs, a.z * invs);
}

fn length2(a: vec3<f32>) -> f32 {
    return a.x * a.x + a.y * a.y + a.z * a.z;
}

fn len_v(a: vec3<f32>) -> f32 {
    return sqrt(length2(a));
}

fn normalize_safe(a: vec3<f32>) -> vec3<f32> {
    let m = length2(a);
    if m > FLT_MIN_NORMAL {
        let s = sqrt(1.0 / m);
        return vec3<f32>(a.x * s, a.y * s, a.z * s);
    }
    return a;
}

fn cross3(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    );
}

fn dot3(a: vec3<f32>, b: vec3<f32>) -> f32 {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}

fn particle_hash(v: u32) -> u32 {
    var x = v;
    x ^= x >> 16u;
    x *= 0x7feb352du;
    x ^= x >> 15u;
    x *= 0x846ca68bu;
    x ^= x >> 16u;
    return x;
}

struct FRandom {
    hold: u32,
}

fn make_random(seed: u32, step: u32, action: u32, index: u32) -> FRandom {
    return FRandom(particle_hash(
        seed ^ particle_hash(step ^ particle_hash(action ^ particle_hash(index))),
    ));
}

fn rand_i(r: ptr<function, FRandom>) -> i32 {
    (*r).hold = (*r).hold * 214013u + 2531011u;
    return i32(((*r).hold >> 16u) & 0x7fffu);
}

fn rand_f(r: ptr<function, FRandom>) -> f32 {
    return f32(rand_i(r)) / 32767.0;
}

fn child_seed(parent_seed: u32, step: u32, kind: u32, index: u32) -> u32 {
    return particle_hash(
        parent_seed
            ^ particle_hash((0xC41D0000u + kind) ^ particle_hash(step ^ particle_hash(index + 0x51ED27u))),
    );
}

fn particle_color(a: f32, r: f32, g: f32, b: f32) -> u32 {
    let ca = u32(clamp(i32(floor(a * 255.0)), 0, 255));
    let cr = u32(clamp(i32(floor(r * 255.0)), 0, 255));
    let cg = u32(clamp(i32(floor(g * 255.0)), 0, 255));
    let cb = u32(clamp(i32(floor(b * 255.0)), 0, 255));
    return (ca << 24u) | (cr << 16u) | (cg << 8u) | cb;
}

// ---- Particles & table accessors --------------------------------------------

struct FParticle {
    rot: f32,
    pos: vec3<f32>,
    pos_b: vec3<f32>,
    vel: vec3<f32>,
    size: vec3<f32>,
    color: u32,
    age: f32,
    frame: u32,
    flags: u32,
    child: u32,
}

fn load_particle(slot: u32) -> FParticle {
    let a = particles[slot * PARTICLE_VECS + 0u];
    let b = particles[slot * PARTICLE_VECS + 1u];
    let c = particles[slot * PARTICLE_VECS + 2u];
    let d = particles[slot * PARTICLE_VECS + 3u];
    let e = particles[slot * PARTICLE_VECS + 4u];
    var p: FParticle;
    p.pos = vec3<f32>(bitcast<f32>(a.x), bitcast<f32>(a.y), bitcast<f32>(a.z));
    p.rot = bitcast<f32>(a.w);
    p.pos_b = vec3<f32>(bitcast<f32>(b.x), bitcast<f32>(b.y), bitcast<f32>(b.z));
    p.age = bitcast<f32>(b.w);
    p.vel = vec3<f32>(bitcast<f32>(c.x), bitcast<f32>(c.y), bitcast<f32>(c.z));
    p.color = c.w;
    p.size = vec3<f32>(bitcast<f32>(d.x), bitcast<f32>(d.y), bitcast<f32>(d.z));
    p.frame = d.w & 0xFFFFu;
    p.flags = d.w >> 16u;
    p.child = e.x;
    return p;
}

fn store_particle(slot: u32, p: FParticle) {
    particles[slot * PARTICLE_VECS + 0u] = vec4<u32>(
        bitcast<u32>(p.pos.x),
        bitcast<u32>(p.pos.y),
        bitcast<u32>(p.pos.z),
        bitcast<u32>(p.rot),
    );
    particles[slot * PARTICLE_VECS + 1u] = vec4<u32>(
        bitcast<u32>(p.pos_b.x),
        bitcast<u32>(p.pos_b.y),
        bitcast<u32>(p.pos_b.z),
        bitcast<u32>(p.age),
    );
    particles[slot * PARTICLE_VECS + 2u] = vec4<u32>(
        bitcast<u32>(p.vel.x),
        bitcast<u32>(p.vel.y),
        bitcast<u32>(p.vel.z),
        p.color,
    );
    particles[slot * PARTICLE_VECS + 3u] = vec4<u32>(
        bitcast<u32>(p.size.x),
        bitcast<u32>(p.size.y),
        bitcast<u32>(p.size.z),
        (p.frame & 0xFFFFu) | (p.flags << 16u),
    );
    particles[slot * PARTICLE_VECS + 4u] = vec4<u32>(p.child, 0u, 0u, 0u);
}

fn copy_particle(dst_slot: u32, src_slot: u32) {
    for (var k = 0u; k < PARTICLE_VECS; k += 1u) {
        particles[dst_slot * PARTICLE_VECS + k] = particles[src_slot * PARTICLE_VECS + k];
    }
}

fn emitter_f(e: u32, field: u32) -> f32 {
    return bitcast<f32>(emitters[e * EMITTER_DWORDS + field]);
}

fn emitter_u(e: u32, field: u32) -> u32 {
    return emitters[e * EMITTER_DWORDS + field];
}

fn set_emitter_u(e: u32, field: u32, v: u32) {
    emitters[e * EMITTER_DWORDS + field] = v;
}

fn set_emitter_f(e: u32, field: u32, v: f32) {
    emitters[e * EMITTER_DWORDS + field] = bitcast<u32>(v);
}

fn def_f(d: u32, field: u32) -> f32 {
    return bitcast<f32>(static_tables[d * DEF_DWORDS + field]);
}

fn def_u(d: u32, field: u32) -> u32 {
    return static_tables[d * DEF_DWORDS + field];
}

fn def_flags() -> u32 {
    return def_u(g_def, D_FLAGS);
}

fn load_table_action_vec(vec_idx: u32) -> vec4<u32> {
    let base = uniforms.actions_offset + vec_idx * 4u;
    return vec4<u32>(
        static_tables[base + 0u],
        static_tables[base + 1u],
        static_tables[base + 2u],
        static_tables[base + 3u],
    );
}

// ---- Domains ----------------------------------------------------------------

struct FDomain {
    kind: u32,
    p1: vec3<f32>,
    p2: vec3<f32>,
    u: vec3<f32>,
    v: vec3<f32>,
    r1: f32,
    r2: f32,
    r1_sqr: f32,
    r2_sqr: f32,
}

fn load_domain(a: u32, k: u32) -> FDomain {
    let b = a * ACTION_VECS + 6u + k * 5u;
    let v0 = g_action[b + 0u];
    let v1 = g_action[b + 1u];
    let v2 = g_action[b + 2u];
    let v3 = g_action[b + 3u];
    let v4 = g_action[b + 4u];
    var d: FDomain;
    d.kind = v0.w;
    d.p1 = vec3<f32>(bitcast<f32>(v0.x), bitcast<f32>(v0.y), bitcast<f32>(v0.z));
    d.p2 = vec3<f32>(bitcast<f32>(v1.x), bitcast<f32>(v1.y), bitcast<f32>(v1.z));
    d.r1 = bitcast<f32>(v1.w);
    d.u = vec3<f32>(bitcast<f32>(v2.x), bitcast<f32>(v2.y), bitcast<f32>(v2.z));
    d.r2 = bitcast<f32>(v2.w);
    d.v = vec3<f32>(bitcast<f32>(v3.x), bitcast<f32>(v3.y), bitcast<f32>(v3.z));
    d.r1_sqr = bitcast<f32>(v3.w);
    d.r2_sqr = bitcast<f32>(v4.x);
    return d;
}

fn store_domain(a: u32, k: u32, d: FDomain) {
    let b = a * ACTION_VECS + 6u + k * 5u;
    g_action[b + 0u] = vec4<u32>(bitcast<u32>(d.p1.x), bitcast<u32>(d.p1.y), bitcast<u32>(d.p1.z), d.kind);
    g_action[b + 1u] = vec4<u32>(bitcast<u32>(d.p2.x), bitcast<u32>(d.p2.y), bitcast<u32>(d.p2.z), bitcast<u32>(d.r1));
    g_action[b + 2u] = vec4<u32>(bitcast<u32>(d.u.x), bitcast<u32>(d.u.y), bitcast<u32>(d.u.z), bitcast<u32>(d.r2));
    g_action[b + 3u] = vec4<u32>(bitcast<u32>(d.v.x), bitcast<u32>(d.v.y), bitcast<u32>(d.v.z), bitcast<u32>(d.r1_sqr));
    g_action[b + 4u] = vec4<u32>(bitcast<u32>(d.r2_sqr), 0u, 0u, 0u);
}

fn action_kind(a: u32) -> u32 {
    return g_action[a * ACTION_VECS].x;
}

fn action_flags(a: u32) -> u32 {
    return g_action[a * ACTION_VECS].y;
}

fn action_u(a: u32) -> u32 {
    return g_action[a * ACTION_VECS].z;
}

fn action_f(a: u32, idx: u32) -> f32 {
    let v = g_action[a * ACTION_VECS + 1u + idx / 4u];
    let lane = idx % 4u;
    if lane == 0u {
        return bitcast<f32>(v.x);
    }
    if lane == 1u {
        return bitcast<f32>(v.y);
    }
    if lane == 2u {
        return bitcast<f32>(v.z);
    }
    return bitcast<f32>(v.w);
}

fn action_vec(a: u32, idx: u32) -> vec3<f32> {
    let v = g_action[a * ACTION_VECS + 3u + idx];
    return vec3<f32>(bitcast<f32>(v.x), bitcast<f32>(v.y), bitcast<f32>(v.z));
}

fn set_action_vec(a: u32, idx: u32, v: vec3<f32>) {
    g_action[a * ACTION_VECS + 3u + idx] = vec4<u32>(bitcast<u32>(v.x), bitcast<u32>(v.y), bitcast<u32>(v.z), 0u);
}

struct FMatrix {
    i: vec3<f32>,
    j: vec3<f32>,
    k: vec3<f32>,
    c: vec3<f32>,
}

fn transform_tiny(m: FMatrix, p: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        p.x * m.i.x + p.y * m.j.x + p.z * m.k.x + m.c.x,
        p.x * m.i.y + p.y * m.j.y + p.z * m.k.y + m.c.y,
        p.x * m.i.z + p.y * m.j.z + p.z * m.k.z + m.c.z,
    );
}

fn transform_dir(m: FMatrix, p: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        p.x * m.i.x + p.y * m.j.x + p.z * m.k.x,
        p.x * m.i.y + p.y * m.j.y + p.z * m.k.y,
        p.x * m.i.z + p.y * m.j.z + p.z * m.k.z,
    );
}

fn transform_domain(in_d: FDomain, m: FMatrix) -> FDomain {
    var out_d = in_d;
    if in_d.kind == PD_BOX {
        let e0 = m.i * (in_d.p2.x - in_d.p1.x);
        let e1 = m.j * (in_d.p2.y - in_d.p1.y);
        let e2 = m.k * (in_d.p2.z - in_d.p1.z);
        var mn = transform_tiny(m, in_d.p1);
        var mx = mn;
        if (bitcast<u32>(e0.x) >> 31u) != 0u { mn.x += e0.x; } else { mx.x += e0.x; }
        if (bitcast<u32>(e0.y) >> 31u) != 0u { mn.y += e0.y; } else { mx.y += e0.y; }
        if (bitcast<u32>(e0.z) >> 31u) != 0u { mn.z += e0.z; } else { mx.z += e0.z; }
        if (bitcast<u32>(e1.x) >> 31u) != 0u { mn.x += e1.x; } else { mx.x += e1.x; }
        if (bitcast<u32>(e1.y) >> 31u) != 0u { mn.y += e1.y; } else { mx.y += e1.y; }
        if (bitcast<u32>(e1.z) >> 31u) != 0u { mn.z += e1.z; } else { mx.z += e1.z; }
        if (bitcast<u32>(e2.x) >> 31u) != 0u { mn.x += e2.x; } else { mx.x += e2.x; }
        if (bitcast<u32>(e2.y) >> 31u) != 0u { mn.y += e2.y; } else { mx.y += e2.y; }
        if (bitcast<u32>(e2.z) >> 31u) != 0u { mn.z += e2.z; } else { mx.z += e2.z; }
        out_d.p1 = mn;
        out_d.p2 = mx;
    } else if in_d.kind == PD_PLANE {
        out_d.p1 = transform_tiny(m, in_d.p1);
        out_d.p2 = transform_dir(m, in_d.p2);
        out_d.r1 = -dot3(out_d.p1, out_d.p2);
    } else if in_d.kind == PD_SPHERE || in_d.kind == PD_BLOB || in_d.kind == PD_POINT {
        out_d.p1 = transform_tiny(m, in_d.p1);
    } else if in_d.kind == PD_LINE {
        out_d.p1 = transform_tiny(m, in_d.p1);
        out_d.p2 = transform_dir(m, in_d.p2);
    } else if in_d.kind == PD_CYLINDER || in_d.kind == PD_CONE || in_d.kind == PD_RECTANGLE
        || in_d.kind == PD_TRIANGLE || in_d.kind == PD_DISC
    {
        out_d.p1 = transform_tiny(m, in_d.p1);
        out_d.p2 = transform_dir(m, in_d.p2);
        out_d.u = transform_dir(m, in_d.u);
        out_d.v = transform_dir(m, in_d.v);
    }
    return out_d;
}

fn transform_domain_dir(in_d: FDomain, m: FMatrix) -> FDomain {
    var rot = m;
    rot.c = vec3<f32>(0.0, 0.0, 0.0);
    return transform_domain(in_d, rot);
}

fn n_rand(sigma: f32, r: ptr<function, FRandom>) -> f32 {
    if sigma == 0.0 {
        return 0.0;
    }
    var y = 0.0;
    var guard = 0;
    loop {
        y = -log(rand_f(r));
        if rand_f(r) <= exp(-((y - 1.0) * (y - 1.0)) * 0.5) {
            break;
        }
        guard += 1;
        if guard >= 64 {
            break;
        }
    }
    if (rand_i(r) & 1) != 0 {
        return y * sigma * (1.0 / 0.7975);
    }
    return -y * sigma * (1.0 / 0.7975);
}

fn generate_domain(d: FDomain, r: ptr<function, FRandom>) -> vec3<f32> {
    var pos = vec3<f32>(0.0, 0.0, 0.0);
    if d.kind == PD_POINT || d.kind == PD_PLANE {
        pos = d.p1;
    } else if d.kind == PD_LINE {
        let u = rand_f(r);
        pos = d.p1 + d.p2 * u;
    } else if d.kind == PD_BOX {
        let rx = rand_f(r);
        let ry = rand_f(r);
        let rz = rand_f(r);
        pos.x = d.p1.x + (d.p2.x - d.p1.x) * rx;
        pos.y = d.p1.y + (d.p2.y - d.p1.y) * ry;
        pos.z = d.p1.z + (d.p2.z - d.p1.z) * rz;
    } else if d.kind == PD_TRIANGLE {
        let r1 = rand_f(r);
        let r2 = rand_f(r);
        if r1 + r2 < 1.0 {
            pos = d.p1 + d.u * r1 + d.v * r2;
        } else {
            pos = d.p1 + d.u * (1.0 - r1) + d.v * (1.0 - r2);
        }
    } else if d.kind == PD_RECTANGLE {
        let a = rand_f(r);
        let b = rand_f(r);
        pos = d.p1 + d.u * a + d.v * b;
    } else if d.kind == PD_SPHERE {
        let c = rand_f(r);
        let b = rand_f(r);
        let a = rand_f(r);
        pos = normalize_safe(vec3<f32>(a - 0.5, b - 0.5, c - 0.5));
        if d.r1 == d.r2 {
            pos = d.p1 + pos * d.r1;
        } else {
            let u = rand_f(r);
            pos = d.p1 + pos * (d.r2 + u * (d.r1 - d.r2));
        }
    } else if d.kind == PD_CYLINDER || d.kind == PD_CONE {
        let dist = rand_f(r);
        let theta = rand_f(r) * 2.0 * 3.14159265358979323846;
        let rad = d.r2 + rand_f(r) * (d.r1 - d.r2);
        var x = rad * cos(theta);
        var y = rad * sin(theta);
        if d.kind == PD_CONE {
            x *= dist;
            y *= dist;
        }
        pos = d.p1 + d.p2 * dist + d.u * x + d.v * y;
    } else if d.kind == PD_BLOB {
        let nx = n_rand(d.r1, r);
        let ny = n_rand(d.r1, r);
        let nz = n_rand(d.r1, r);
        pos = vec3<f32>(d.p1.x + nx, d.p1.y + ny, d.p1.z + nz);
    } else if d.kind == PD_DISC {
        let theta = rand_f(r) * 2.0 * 3.14159265358979323846;
        let rad = d.r2 + rand_f(r) * (d.r1 - d.r2);
        let x = rad * cos(theta);
        let y = rad * sin(theta);
        pos = d.p1 + d.u * x + d.v * y;
    }
    return pos;
}

fn within_domain(d: FDomain, pos: vec3<f32>, r: ptr<function, FRandom>) -> bool {
    if d.kind == PD_BOX {
        return !(pos.x < d.p1.x || pos.x > d.p2.x || pos.y < d.p1.y || pos.y > d.p2.y
            || pos.z < d.p1.z || pos.z > d.p2.z);
    }
    if d.kind == PD_PLANE {
        return dot3(pos, d.p2) >= -d.r1;
    }
    if d.kind == PD_SPHERE {
        let r_sqr = length2(pos - d.p1);
        return r_sqr <= d.r1_sqr && r_sqr >= d.r2_sqr;
    }
    if d.kind == PD_CYLINDER || d.kind == PD_CONE {
        let x = pos - d.p1;
        let dist = dot3(d.p2, x) * d.r2_sqr;
        if dist < 0.0 || dist > 1.0 {
            return false;
        }
        let x_rad = x - d.p2 * dist;
        let r_sqr = length2(x_rad);
        if d.kind == PD_CONE {
            return r_sqr <= (dist * d.r1) * (dist * d.r1) && r_sqr >= (dist * d.r2) * (dist * d.r2);
        }
        return r_sqr <= d.r1_sqr && r_sqr >= d.r2 * d.r2;
    }
    if d.kind == PD_BLOB {
        let x = pos - d.p1;
        let gx = exp(length2(x) * d.r2_sqr) * d.r2;
        return rand_f(r) < gx;
    }
    return false;
}

// ---- Perlin noise (noise.cpp) -----------------------------------------------

fn noise_perm(idx: i32) -> i32 {
    return i32(static_tables[uniforms.noise_perm_offset + u32(idx)]);
}

fn noise_grad(idx: i32) -> vec3<f32> {
    let base = uniforms.noise_grad_offset + u32(idx) * 4u;
    return vec3<f32>(
        bitcast<f32>(static_tables[base + 0u]),
        bitcast<f32>(static_tables[base + 1u]),
        bitcast<f32>(static_tables[base + 2u]),
    );
}

fn noise3(vec_in: vec3<f32>) -> f32 {
    let tx = vec_in.x + 10000.0;
    let ttx = i32(tx);
    let bx0 = ttx & 255;
    let bx1 = (bx0 + 1) & 255;
    let rx0 = tx - f32(ttx);
    let rx1 = rx0 - 1.0;

    let ty = vec_in.y + 10000.0;
    let tty = i32(ty);
    let by0 = tty & 255;
    let by1 = (by0 + 1) & 255;
    let ry0 = ty - f32(tty);
    let ry1 = ry0 - 1.0;

    let tz = vec_in.z + 10000.0;
    let ttz = i32(tz);
    let bz0 = ttz & 255;
    let bz1 = (bz0 + 1) & 255;
    let rz0 = tz - f32(ttz);
    let rz1 = rz0 - 1.0;

    let i = noise_perm(bx0);
    let j = noise_perm(bx1);
    let b00 = noise_perm(i + by0);
    let b10 = noise_perm(j + by0);
    let b01 = noise_perm(i + by1);
    let b11 = noise_perm(j + by1);

    let sx = rx0 * rx0 * (3.0 - 2.0 * rx0);
    let sy = ry0 * ry0 * (3.0 - 2.0 * ry0);
    let sz = rz0 * rz0 * (3.0 - 2.0 * rz0);

    var q = noise_grad(b00 + bz0);
    var u = rx0 * q.x + ry0 * q.y + rz0 * q.z;
    q = noise_grad(b10 + bz0);
    var v = rx1 * q.x + ry0 * q.y + rz0 * q.z;
    var a = u + sx * (v - u);

    q = noise_grad(b01 + bz0);
    u = rx0 * q.x + ry1 * q.y + rz0 * q.z;
    q = noise_grad(b11 + bz0);
    v = rx1 * q.x + ry1 * q.y + rz0 * q.z;
    var b = u + sx * (v - u);
    let c = a + sy * (b - a);

    q = noise_grad(b00 + bz1);
    u = rx0 * q.x + ry0 * q.y + rz1 * q.z;
    q = noise_grad(b10 + bz1);
    v = rx1 * q.x + ry0 * q.y + rz1 * q.z;
    a = u + sx * (v - u);

    q = noise_grad(b01 + bz1);
    u = rx0 * q.x + ry1 * q.y + rz1 * q.z;
    q = noise_grad(b11 + bz1);
    v = rx1 * q.x + ry1 * q.y + rz1 * q.z;
    b = u + sx * (v - u);
    let d = a + sy * (b - a);

    return 1.5 * (c + sz * (d - c));
}

fn fractal_sum3(v: vec3<f32>, freq_in: f32, octaves: i32) -> f32 {
    var sum = 0.0;
    let boost = freq_in;
    var freq = freq_in;
    var w = v * freq;
    for (var i = 0; i < octaves; i += 1) {
        sum += noise3(w) / freq;
        freq *= 2.059;
        w = v * freq;
    }
    return sum * boost;
}

// ---- Child effects & particle removal ---------------------------------------

fn stop_emitter(e: u32, deferred: bool) {
    let d = emitter_u(e, E_DEF);
    let first = def_u(d, D_ACTIONFIRST);
    let n = def_u(d, D_ACTIONCOUNT);
    let astate = emitter_u(e, E_ACTIONSTATE);
    for (var a = 0u; a < n; a += 1u) {
        if load_table_action_vec((first + a) * ACTION_VECS).x == PA_SOURCE {
            action_states[astate + a * 2u + 1u] = 1u;
        }
    }
    var flags = emitter_u(e, E_FLAGS) | EF_DIRTY;
    if !deferred {
        set_emitter_u(e, E_COUNT, 0u);
        flags = flags & ~EF_PLAYING;
    } else {
        flags = flags | EF_DEFERRED;
    }
    set_emitter_u(e, E_FLAGS, flags);
}

fn play_emitter(e: u32) {
    let d = emitter_u(e, E_DEF);
    let first = def_u(d, D_ACTIONFIRST);
    let n = def_u(d, D_ACTIONCOUNT);
    let astate = emitter_u(e, E_ACTIONSTATE);
    for (var a = 0u; a < n; a += 1u) {
        let kind = load_table_action_vec((first + a) * ACTION_VECS).x;
        if kind == PA_SOURCE {
            action_states[astate + a * 2u + 1u] = 0u;
        }
        if kind == PA_EXPLOSION || kind == PA_TURBULENCE {
            action_states[astate + a * 2u] = bitcast<u32>(0.0);
        }
    }
    set_emitter_u(e, E_FLAGS, (emitter_u(e, E_FLAGS) & ~EF_DEFERRED) | EF_PLAYING | EF_DIRTY);
}

fn start_child(
    pool: u32,
    m: FParticle,
    kind: u32,
    index: u32,
    related: bool,
    rewind: bool,
) -> u32 {
    if pool == NO_INDEX {
        return NO_INDEX;
    }
    let first = pools[pool * POOL_DWORDS + PO_FIRST];
    let n = pools[pool * POOL_DWORDS + PO_COUNT];
    var e = NO_INDEX;
    for (var c = 0u; c < n; c += 1u) {
        if (emitter_u(first + c, E_FLAGS) & EF_INUSE) == 0u {
            e = first + c;
            break;
        }
    }
    if e == NO_INDEX {
        return NO_INDEX;
    }
    let d = emitter_u(e, E_DEF);
    let a_first = def_u(d, D_ACTIONFIRST);
    let a_n = def_u(d, D_ACTIONCOUNT);
    let astate = emitter_u(e, E_ACTIONSTATE);
    for (var a = 0u; a < a_n; a += 1u) {
        let h = load_table_action_vec((a_first + a) * ACTION_VECS);
        let f0 = load_table_action_vec((a_first + a) * ACTION_VECS + 1u);
        let t = h.x;
        var init_state = 0u;
        if t == PA_RESTORE {
            init_state = f0.x;
        } else if t == PA_EXPLOSION {
            init_state = f0.w;
        }
        action_states[astate + a * 2u] = init_state;
        action_states[astate + a * 2u + 1u] = (h.y >> 30u) & 1u;
    }
    set_emitter_u(e, E_COUNT, 0u);
    set_emitter_u(e, E_MEMDT, 0u);
    let init_elapsed = select(0.0, def_f(d, D_TIMELIMIT), (def_u(d, D_FLAGS) & DF_TIME_LIMIT) != 0u);
    set_emitter_f(e, E_ELAPSED, init_elapsed);
    set_emitter_u(e, E_SEED, child_seed(g_seed, g_step, kind, index));
    set_emitter_u(e, E_STEP, 0u);
    let cflags = EF_CHILD
        | EF_INUSE
        | select(0u, EF_RELATED, related)
        | select(0u, EF_REWIND, rewind);
    set_emitter_u(e, E_FLAGS, cflags);
    set_emitter_u(e, E_REGION, g_region);
    play_emitter(e);
    let vel = div_v(m.pos - m.pos_b, FDT_STEP);
    set_emitter_f(e, E_M + 0u, 1.0);
    set_emitter_f(e, E_M + 1u, 0.0);
    set_emitter_f(e, E_M + 2u, 0.0);
    set_emitter_f(e, E_M + 4u, 0.0);
    set_emitter_f(e, E_M + 5u, 1.0);
    set_emitter_f(e, E_M + 6u, 0.0);
    set_emitter_f(e, E_M + 8u, 0.0);
    set_emitter_f(e, E_M + 9u, 0.0);
    set_emitter_f(e, E_M + 10u, 1.0);
    set_emitter_f(e, E_M + 12u, m.pos.x);
    set_emitter_f(e, E_M + 13u, m.pos.y);
    set_emitter_f(e, E_M + 14u, m.pos.z);
    set_emitter_f(e, E_VEL + 0u, vel.x);
    set_emitter_f(e, E_VEL + 1u, vel.y);
    set_emitter_f(e, E_VEL + 2u, vel.z);
    return e;
}

fn on_birth(index: u32) {
    if g_item == NO_INDEX {
        return;
    }
    let iflags = items[g_item * ITEM_DWORDS + I_FLAGS];
    var m = load_particle(g_slot + index);
    if (iflags & IF_ON_BIRTH_CHILD) != 0u {
        let _unused = start_child(
            items[g_item * ITEM_DWORDS + I_POOLBIRTH],
            m,
            0u,
            index,
            false,
            false,
        );
    }
    if (iflags & IF_ON_PLAY_CHILD) != 0u {
        m.child = start_child(
            items[g_item * ITEM_DWORDS + I_POOLPLAY],
            m,
            1u,
            index,
            true,
            (iflags & IF_ON_PLAY_REWIND) != 0u,
        );
        store_particle(g_slot + index, m);
    }
}

fn on_dead(index: u32) {
    if g_item == NO_INDEX {
        return;
    }
    let iflags = items[g_item * ITEM_DWORDS + I_FLAGS];
    let m = load_particle(g_slot + index);
    if (iflags & IF_ON_PLAY_CHILD) != 0u && m.child != NO_INDEX {
        set_emitter_u(
            m.child,
            E_FLAGS,
            emitter_u(m.child, E_FLAGS) & ~(EF_RELATED | EF_REWIND),
        );
        stop_emitter(m.child, true);
    }
    if (iflags & IF_ON_DEAD_CHILD) != 0u {
        let _unused = start_child(
            items[g_item * ITEM_DWORDS + I_POOLDEAD],
            m,
            2u,
            index,
            false,
            false,
        );
    }
}

fn remove_particle(index: u32) {
    if g_count == 0u {
        return;
    }
    on_dead(index);
    g_count -= 1u;
    if index != g_count {
        copy_particle(g_slot + index, g_slot + g_count);
    }
}

fn mark_kill(i: u32) {
    atomicOr(&g_kill[i >> 5u], 1u << (i & 31u));
}

// ---- Level triangle collision -----------------------------------------------

struct RayHit {
    found: bool,
    range: f32,
    normal: vec3<f32>,
}

fn ray_pick(region: u32, start: vec3<f32>, dir: vec3<f32>, range: f32) -> RayHit {
    var out: RayHit;
    out.found = false;
    out.range = range;
    out.normal = vec3<f32>(0.0, 1.0, 0.0);
    if region == NO_INDEX {
        return out;
    }
    let reg_base = region * 8u;
    let min_x = bitcast<f32>(collision_tables[reg_base + 0u]);
    let min_z = bitcast<f32>(collision_tables[reg_base + 1u]);
    let cell_size = bitcast<f32>(collision_tables[reg_base + 2u]);
    let dim_x = i32(collision_tables[reg_base + 3u]);
    let dim_z = i32(collision_tables[reg_base + 4u]);
    let cell_first = collision_tables[reg_base + 5u];
    let end = start + dir * range;
    let x0 = max(0, i32(floor((min(start.x, end.x) - min_x) / cell_size)));
    let x1 = min(dim_x - 1, i32(floor((max(start.x, end.x) - min_x) / cell_size)));
    let z0 = max(0, i32(floor((min(start.z, end.z) - min_z) / cell_size)));
    let z1 = min(dim_z - 1, i32(floor((max(start.z, end.z) - min_z) / cell_size)));
    var h0 = vec3<f32>(0.0);
    var h1 = vec3<f32>(0.0);
    var h2 = vec3<f32>(0.0);
    for (var z = z0; z <= z1; z += 1) {
        for (var x = x0; x <= x1; x += 1) {
            let cell_idx = uniforms.cells_offset + (cell_first + u32(z * dim_x + x)) * 2u;
            let tri_start = collision_tables[cell_idx + 0u];
            let tri_count = collision_tables[cell_idx + 1u];
            for (var k = 0u; k < tri_count; k += 1u) {
                let tri = collision_tables[uniforms.cell_tris_offset + tri_start + k];
                let v_base = uniforms.tris_offset + tri * 12u;
                let p0 = vec3<f32>(
                    bitcast<f32>(collision_tables[v_base + 0u]),
                    bitcast<f32>(collision_tables[v_base + 1u]),
                    bitcast<f32>(collision_tables[v_base + 2u]),
                );
                let p1 = vec3<f32>(
                    bitcast<f32>(collision_tables[v_base + 4u]),
                    bitcast<f32>(collision_tables[v_base + 5u]),
                    bitcast<f32>(collision_tables[v_base + 6u]),
                );
                let p2 = vec3<f32>(
                    bitcast<f32>(collision_tables[v_base + 8u]),
                    bitcast<f32>(collision_tables[v_base + 9u]),
                    bitcast<f32>(collision_tables[v_base + 10u]),
                );
                let edge1 = p1 - p0;
                let edge2 = p2 - p0;
                let pvec = cross3(dir, edge2);
                let det = dot3(edge1, pvec);
                if det < P_EPS {
                    continue;
                }
                let tvec = start - p0;
                let u = dot3(tvec, pvec);
                if u < 0.0 || u > det {
                    continue;
                }
                let qvec = cross3(tvec, edge1);
                let v = dot3(dir, qvec);
                if v < 0.0 || u + v > det {
                    continue;
                }
                let r = dot3(edge2, qvec) * (1.0 / det);
                if r <= 0.0 || r > out.range || (out.found && !(r < out.range)) {
                    continue;
                }
                out.range = r;
                h0 = p0;
                h1 = p1;
                h2 = p2;
                out.found = true;
            }
        }
    }
    if out.found {
        out.normal = normalize_safe(cross3(h1 - h0, h2 - h1));
    }
    return out;
}

fn collide_particles(t: u32, dt: f32) {
    let df = def_flags();
    let does_collide = (df & DF_COLLISION) != 0u;
    let friction = def_f(g_def, D_FRICTION);
    let resilience = def_f(g_def, D_RESILIENCE);
    let cutoff = def_f(g_def, D_CUTOFF);
    let delete_on_hit = (df & DF_COLLISION_DEL) != 0u;
    let count = g_count;
    for (var w = t; w < KILL_WORDS; w += THREADS) {
        atomicStore(&g_kill[w], 0u);
    }
    workgroupBarrier();
    if does_collide {
        for (var i = t; i < count; i += THREADS) {
            var m = load_particle(g_slot + i);
            var pick_count = 0;
            var kill = false;
            loop {
                var pick_needed = false;
                var dir = m.pos - m.pos_b;
                let dist = len_v(dir);
                if dist >= P_EPS {
                    dir = div_v(dir, dist);
                    let hit = ray_pick(g_region, m.pos_b, dir, dist);
                    if hit.found {
                        pick_count += 1;
                        if delete_on_hit {
                            kill = true;
                        } else {
                            let n_mag = dot3(m.vel, hit.normal);
                            let vn = hit.normal * n_mag;
                            let vt = m.vel - vn;
                            if length2(vt) <= cutoff {
                                m.vel = vt - vn * resilience;
                            } else {
                                m.vel = vt * friction - vn * resilience;
                            }
                            m.pos = m.pos_b + m.vel * dt;
                            pick_needed = true;
                        }
                    }
                } else {
                    m.pos = m.pos_b;
                }
                if !(pick_needed && pick_count < 2) {
                    break;
                }
            }
            if kill {
                mark_kill(i);
            } else {
                store_particle(g_slot + i, m);
            }
        }
    }
    workgroupBarrier();
    if t == 0u && does_collide && delete_on_hit {
        var i = i32(count) - 1;
        loop {
            if i < 0 {
                break;
            }
            let ui = u32(i);
            if ((atomicLoad(&g_kill[ui >> 5u]) >> (ui & 31u)) & 1u) != 0u {
                remove_particle(ui);
            }
            i -= 1;
        }
    }
    workgroupBarrier();
}

// ---- Actions ----------------------------------------------------------------

fn avoid_action(a: u32, dt: f32, m: FParticle) -> FParticle {
    let position = load_domain(a, 0u);
    let look_ahead = action_f(a, 0u);
    let magnitude = action_f(a, 1u);
    let epsilon = action_f(a, 2u);
    let mag_dt = magnitude * dt;
    var out = m;
    if position.kind == PD_PLANE {
        let dist = dot3(m.pos, position.p2) + position.r1;
        if look_ahead < P_MAXFLOAT && !(dist < look_ahead) {
            return out;
        }
        let vm = len_v(m.vel);
        let vn = div_r(m.vel, vm);
        let tmp = position.p2 * (mag_dt / (dist * dist + epsilon)) + vn;
        out.vel = tmp * (vm / len_v(tmp));
    } else if position.kind == PD_RECTANGLE || position.kind == PD_TRIANGLE {
        let u = position.u;
        let v = position.v;
        let un = div_r(u, position.r1_sqr);
        let vn = div_r(v, position.r2_sqr);
        let fn_v = normalize_safe(v - u);
        let wx = u.y * v.z - u.z * v.y;
        let wy = u.z * v.x - u.x * v.z;
        let wz = u.x * v.y - u.y * v.x;
        let det = 1.0
            / (wz * u.x * v.y - wz * u.y * v.x - u.z * wx * v.y - u.x * v.z * wy
                + v.z * wx * u.y + u.z * v.x * wy);
        let s1 = vec3<f32>(v.y * wz - v.z * wy, v.z * wx - v.x * wz, v.x * wy - v.y * wx) * det;
        let s2 = vec3<f32>(u.y * wz - u.z * wy, u.z * wx - u.x * wz, u.x * wy - u.y * wx) * -det;
        let pnext = m.pos + m.vel * dt * look_ahead;
        let distold = dot3(m.pos, position.p2) + position.r1;
        let distnew = dot3(pnext, position.p2) + position.r1;
        if distold * distnew >= 0.0 {
            return out;
        }
        let nv = dot3(position.p2, m.vel);
        let hit_t = -distold / nv;
        let phit = m.pos + m.vel * hit_t;
        let offset = phit - position.p1;
        let upos = dot3(offset, s1);
        let vpos = dot3(offset, s2);
        var s = vec3<f32>(0.0);
        if position.kind == PD_RECTANGLE {
            if upos < 0.0 || vpos < 0.0 || upos > 1.0 || vpos > 1.0 {
                return out;
            }
            let uofs = un * dot3(un, offset) - offset;
            let udist_sqr = length2(uofs);
            let vofs = vn * dot3(vn, offset) - offset;
            let vdist_sqr = length2(vofs);
            let foffset = (u + v) - offset;
            let fofs = un * dot3(un, foffset) - foffset;
            let fdist_sqr = length2(fofs);
            let gofs = un * dot3(un, foffset) - foffset;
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
                return out;
            }
            let uofs = un * dot3(un, offset) - offset;
            let udist_sqr = length2(uofs);
            let vofs = vn * dot3(vn, offset) - offset;
            let vdist_sqr = length2(vofs);
            let foffset = offset - u;
            let fofs = fn_v * dot3(fn_v, foffset) - foffset;
            let fdist_sqr = length2(fofs);
            if udist_sqr <= vdist_sqr && udist_sqr <= fdist_sqr {
                s = uofs;
            } else if vdist_sqr <= fdist_sqr {
                s = vofs;
            } else {
                s = fofs;
            }
        }
        s = normalize_safe(s);
        let vm = len_v(m.vel);
        let vn_vel = div_r(m.vel, vm);
        let tmp = s * (mag_dt / (hit_t * hit_t + epsilon)) + vn_vel;
        out.vel = tmp * (vm / len_v(tmp));
    } else if position.kind == PD_DISC {
        let r1_sqr = position.r1 * position.r1;
        let r2_sqr = position.r2 * position.r2;
        let pnext = m.pos + m.vel * dt * look_ahead;
        let distold = dot3(m.pos, position.p2) + position.r1_sqr;
        let distnew = dot3(pnext, position.p2) + position.r1_sqr;
        if distold * distnew >= 0.0 {
            return out;
        }
        let nv = dot3(position.p2, m.vel);
        let hit_t = -distold / nv;
        let phit = m.pos + m.vel * hit_t;
        let offset = phit - position.p1;
        let rad = length2(offset);
        if rad > r1_sqr || rad < r2_sqr {
            return out;
        }
        let s = normalize_safe(offset);
        let vm = len_v(m.vel);
        let vn = div_r(m.vel, vm);
        let tmp = s * (mag_dt / (hit_t * hit_t + epsilon)) + vn;
        out.vel = tmp * (vm / len_v(tmp));
    } else if position.kind == PD_SPHERE {
        let r_sqr = position.r1 * position.r1;
        let vm = len_v(m.vel);
        let vn = div_r(m.vel, vm);
        let l = position.p1 - m.pos;
        let v = dot3(l, vn);
        let disc = r_sqr - dot3(l, l) + v * v;
        if disc < 0.0 {
            return out;
        }
        let hit_t = v - sqrt(disc);
        if hit_t < 0.0 || hit_t > vm * look_ahead {
            return out;
        }
        let c = normalize_safe(cross3(vn, l));
        let s = cross3(vn, c);
        let tmp = s * (mag_dt / (hit_t * hit_t + epsilon)) + vn;
        out.vel = tmp * (vm / len_v(tmp));
    }
    return out;
}

fn bounce_respond(
    vel: vec3<f32>,
    vn: vec3<f32>,
    one_minus_friction: f32,
    resilience: f32,
    cutoff_sqr: f32,
) -> vec3<f32> {
    let vt = vel - vn;
    if length2(vt) <= cutoff_sqr {
        return vt - vn * resilience;
    }
    return vt * one_minus_friction - vn * resilience;
}

fn bounce_action(a: u32, dt: f32, m_in: FParticle, idx: u32) -> FParticle {
    var m = m_in;
    let position = load_domain(a, 0u);
    let one_minus_friction = action_f(a, 0u);
    let resilience = action_f(a, 1u);
    let cutoff_sqr = action_f(a, 2u);
    if position.kind == PD_TRIANGLE || position.kind == PD_RECTANGLE {
        let u = position.u;
        let v = position.v;
        let wx = u.y * v.z - u.z * v.y;
        let wy = u.z * v.x - u.x * v.z;
        let wz = u.x * v.y - u.y * v.x;
        let det = 1.0
            / (wz * u.x * v.y - wz * u.y * v.x - u.z * wx * v.y - u.x * v.z * wy
                + v.z * wx * u.y + u.z * v.x * wy);
        let s1 = vec3<f32>(v.y * wz - v.z * wy, v.z * wx - v.x * wz, v.x * wy - v.y * wx) * det;
        let s2 = vec3<f32>(u.y * wz - u.z * wy, u.z * wx - u.x * wz, u.x * wy - u.y * wx) * -det;
        let pnext = m.pos + m.vel * dt;
        let distold = dot3(m.pos, position.p2) + position.r1;
        let distnew = dot3(pnext, position.p2) + position.r1;
        if distold * distnew >= 0.0 {
            return m;
        }
        let nv = dot3(position.p2, m.vel);
        let hit_t = -distold / nv;
        let phit = m.pos + m.vel * hit_t;
        let offset = phit - position.p1;
        let upos = dot3(offset, s1);
        let vpos = dot3(offset, s2);
        let outside = select(
            upos < 0.0 || upos > 1.0 || vpos < 0.0 || vpos > 1.0,
            upos < 0.0 || vpos < 0.0 || (upos + vpos) > 1.0,
            position.kind == PD_TRIANGLE,
        );
        if outside {
            return m;
        }
        let n_mag = select(dot3(m.vel, position.p2), nv, position.kind == PD_TRIANGLE);
        m.vel = bounce_respond(m.vel, position.p2 * n_mag, one_minus_friction, resilience, cutoff_sqr);
    } else if position.kind == PD_DISC {
        let r1_sqr = position.r1 * position.r1;
        let r2_sqr = position.r2 * position.r2;
        let pnext = m.pos + m.vel * dt;
        let distold = dot3(m.pos, position.p2) + position.r1_sqr;
        let distnew = dot3(pnext, position.p2) + position.r1_sqr;
        if distold * distnew >= 0.0 {
            return m;
        }
        let nv = dot3(position.p2, m.vel);
        let hit_t = -distold / nv;
        let phit = m.pos + m.vel * hit_t;
        let offset = phit - position.p1;
        let rad = length2(offset);
        if rad > r1_sqr || rad < r2_sqr {
            return m;
        }
        m.vel = bounce_respond(m.vel, position.p2 * nv, one_minus_friction, resilience, cutoff_sqr);
    } else if position.kind == PD_PLANE {
        let pnext = m.pos + m.vel * dt;
        let distold = dot3(m.pos, position.p2) + position.r1;
        let distnew = dot3(pnext, position.p2) + position.r1;
        if distold * distnew >= 0.0 {
            return m;
        }
        let n_mag = dot3(m.vel, position.p2);
        m.vel = bounce_respond(m.vel, position.p2 * n_mag, one_minus_friction, resilience, cutoff_sqr);
    } else if position.kind == PD_SPHERE {
        var r = make_random(g_seed, g_step, a, idx);
        let pnext = m.pos + m.vel * dt;
        if within_domain(position, pnext, &r) {
            let p_inside = within_domain(position, m.pos, &r);
            let n = normalize_safe(m.pos - position.p1);
            let n_mag = dot3(m.vel, n);
            let vn = n * n_mag;
            let vt = m.vel - vn;
            if p_inside {
                if n_mag < 0.0 {
                    m.vel = vt - vn;
                }
            } else if length2(vt) <= cutoff_sqr {
                m.vel = vt - vn * resilience;
            } else {
                m.vel = vt * one_minus_friction - vn * resilience;
            }
        }
    }
    return m;
}

struct StepResult {
    p: FParticle,
    kill: bool,
}

fn execute_particle(a: u32, kind: u32, dt: f32, idx: u32, m_in: FParticle) -> StepResult {
    var m = m_in;
    var kill = false;
    let mag_dt = action_f(a, 0u) * dt;
    let epsilon = action_f(a, 1u);
    let max_radius_sqr = action_f(a, 2u) * action_f(a, 2u);
    if kind == PA_AVOID {
        m = avoid_action(a, dt, m);
    } else if kind == PA_BOUNCE {
        m = bounce_action(a, dt, m, idx);
    } else if kind == PA_COPY_VERTEXB {
        if action_u(a) != 0u {
            m.pos_b = m.pos;
        }
    } else if kind == PA_DAMPING {
        let damp = action_vec(a, 0u);
        let scale = vec3<f32>(
            1.0 - (1.0 - damp.x) * dt,
            1.0 - (1.0 - damp.y) * dt,
            1.0 - (1.0 - damp.z) * dt,
        );
        let v_sqr = length2(m.vel);
        if v_sqr >= action_f(a, 0u) && v_sqr <= action_f(a, 1u) {
            m.vel *= scale;
        }
    } else if kind == PA_EXPLOSION {
        let radius = action_f(a, 0u) * g_state[a];
        let magnitude_dt = action_f(a, 1u) * dt;
        let one_over_sigma = 1.0 / action_f(a, 2u);
        let in_exp = -0.5 * (one_over_sigma * one_over_sigma);
        let out_exp = ONE_OVER_SQRT_2PI * one_over_sigma;
        let dir = m.pos - action_vec(a, 0u);
        let dist_sqr = length2(dir);
        let dist = sqrt(dist_sqr);
        let dist_wave_sqr = (radius - dist) * (radius - dist);
        let gd = exp(dist_wave_sqr * in_exp) * out_exp;
        m.vel += dir * (gd * magnitude_dt / ((dist + P_EPS) * (dist_sqr + action_f(a, 4u))));
    } else if kind == PA_FOLLOW {
        if idx + 1u < g_count {
            let next_p = load_particle(g_slot + idx + 1u);
            let to_him = next_p.pos - m.pos;
            let l = length2(to_him);
            if !(max_radius_sqr < P_MAXFLOAT && !(l < max_radius_sqr)) {
                m.vel += to_him * (mag_dt / (sqrt(l) * (l + epsilon)));
            }
        }
    } else if kind == PA_GRAVITY {
        m.vel += action_vec(a, 0u) * dt;
    } else if kind == PA_JET {
        let dir = m.pos - action_vec(a, 0u);
        let r_sqr = length2(dir);
        if !(max_radius_sqr < P_MAXFLOAT && !(r_sqr < max_radius_sqr)) {
            var r = make_random(g_seed, g_step, a, idx);
            let accel = generate_domain(load_domain(a, 0u), &r);
            m.vel += accel * (mag_dt / (r_sqr + epsilon));
        }
    } else if kind == PA_KILL_OLD {
        kill = !((m.age < action_f(a, 0u)) != (action_u(a) != 0u));
    } else if kind == PA_MOVE {
        m.age += dt;
        m.pos_b = m.pos;
        m.pos += m.vel * dt;
    } else if kind == PA_ORBIT_LINE {
        let axis = action_vec(a, 1u);
        let f = m.pos - action_vec(a, 0u);
        let w = axis * dot3(f, axis);
        let into = w - f;
        let r_sqr = length2(into);
        if !(max_radius_sqr < P_MAXFLOAT && !(r_sqr < max_radius_sqr)) {
            m.vel += into * (mag_dt / (sqrt(r_sqr) + (r_sqr + epsilon)));
        }
    } else if kind == PA_ORBIT_POINT {
        let dir = action_vec(a, 0u) - m.pos;
        let r_sqr = length2(dir);
        if !(max_radius_sqr < P_MAXFLOAT && !(r_sqr < max_radius_sqr)) {
            m.vel += dir * (mag_dt / (sqrt(r_sqr) + (r_sqr + epsilon)));
        }
    } else if kind == PA_SCATTER {
        let dir = m.pos - action_vec(a, 0u);
        let r_sqr = length2(dir);
        if !(max_radius_sqr < P_MAXFLOAT && !(r_sqr < max_radius_sqr)) {
            let accel = div_r(dir, sqrt(r_sqr));
            m.vel += accel * (mag_dt / (r_sqr + epsilon));
        }
    } else if kind == PA_RANDOM_ACCEL {
        var r = make_random(g_seed, g_step, a, idx);
        m.vel += generate_domain(load_domain(a, 0u), &r) * dt;
    } else if kind == PA_RANDOM_DISPLACE {
        var r = make_random(g_seed, g_step, a, idx);
        m.pos += generate_domain(load_domain(a, 0u), &r) * dt;
    } else if kind == PA_RANDOM_VELOCITY {
        var r = make_random(g_seed, g_step, a, idx);
        m.vel = generate_domain(load_domain(a, 0u), &r);
    } else if kind == PA_RESTORE {
        let time_left = g_state[a];
        if time_left <= 0.0 {
            m.pos = m.pos_b;
            m.vel = vec3<f32>(0.0, 0.0, 0.0);
        } else {
            let t = time_left;
            let dt_sqr = dt * dt;
            let t_sqr_inv_2dt = dt * 2.0 / (t * t);
            let t_cub_inv_3dt_sqr = dt_sqr * 3.0 / (t * t * t);
            var b = (-2.0 * t * m.vel.x + 3.0 * m.pos_b.x - 3.0 * m.pos.x) * t_sqr_inv_2dt;
            var c = (t * m.vel.x - m.pos_b.x - m.pos_b.x + m.pos.x + m.pos.x) * t_cub_inv_3dt_sqr;
            m.vel.x += c + b;
            b = (-2.0 * t * m.vel.y + 3.0 * m.pos_b.y - 3.0 * m.pos.y) * t_sqr_inv_2dt;
            c = (t * m.vel.y - m.pos_b.y - m.pos_b.y + m.pos.y + m.pos.y) * t_cub_inv_3dt_sqr;
            m.vel.y += c + b;
            b = (-2.0 * t * m.vel.z + 3.0 * m.pos_b.z - 3.0 * m.pos.z) * t_sqr_inv_2dt;
            c = (t * m.vel.z - m.pos_b.z - m.pos_b.z + m.pos.z + m.pos.z) * t_cub_inv_3dt_sqr;
            m.vel.z += c + b;
        }
    } else if kind == PA_SINK || kind == PA_SINK_VELOCITY {
        var r = make_random(g_seed, g_step, a, idx);
        let sample = select(m.vel, m.pos, kind == PA_SINK);
        kill = !(within_domain(load_domain(a, 0u), sample, &r) != (action_u(a) != 0u));
    } else if kind == PA_SPEED_LIMIT {
        let min_sqr = action_f(a, 0u) * action_f(a, 0u);
        let max_sqr = action_f(a, 1u) * action_f(a, 1u);
        let s_sqr = length2(m.vel);
        if s_sqr < min_sqr && s_sqr != 0.0 {
            m.vel *= action_f(a, 0u) / sqrt(s_sqr);
        } else if s_sqr > max_sqr {
            m.vel *= action_f(a, 1u) / sqrt(s_sqr);
        }
    } else if kind == PA_TARGET_COLOR {
        let scale_fac = action_f(a, 1u) * dt;
        if !(m.age < action_f(a, 2u) * g_tm_max || m.age > action_f(a, 3u) * g_tm_max) {
            let f = 1.0 / 255.0;
            let al = f * f32(m.color >> 24u);
            let rr = f * f32((m.color >> 16u) & 0xFFu);
            let gg = f * f32((m.color >> 8u) & 0xFFu);
            let bb = f * f32(m.color & 0xFFu);
            let col = action_vec(a, 0u);
            m.color = particle_color(
                al + (action_f(a, 0u) - al) * scale_fac,
                rr + (col.x - rr) * scale_fac,
                gg + (col.y - gg) * scale_fac,
                bb + (col.z - bb) * scale_fac,
            );
        }
    } else if kind == PA_TARGET_SIZE {
        let goal = action_vec(a, 0u);
        let scale = action_vec(a, 1u);
        let dif = (goal - m.size) * scale * dt;
        m.size += dif;
    } else if kind == PA_TARGET_ROTATE || kind == PA_TARGET_ROTATE_D {
        let scale_fac = action_f(a, 0u) * dt;
        let r_goal = abs(action_vec(a, 0u).x);
        let sign_fac = select(-scale_fac, scale_fac, m.rot >= 0.0);
        m.rot += (r_goal - abs(m.rot)) * sign_fac;
    } else if kind == PA_TARGET_VELOCITY || kind == PA_TARGET_VELOCITY_D {
        m.vel += (action_vec(a, 0u) - m.vel) * (action_f(a, 0u) * dt);
    } else if kind == PA_VORTEX {
        let center = action_vec(a, 0u);
        let axis = action_vec(a, 1u);
        var offset = m.pos - center;
        let r_sqr = length2(offset);
        if !(max_radius_sqr < P_MAXFLOAT && r_sqr > max_radius_sqr) {
            let rad = sqrt(r_sqr);
            let off_norm = div_r(offset, rad);
            let axis_proj = dot3(off_norm, axis);
            let w = axis * axis_proj;
            let u = off_norm - w;
            let v = cross3(axis, u);
            let theta = mag_dt / (r_sqr + epsilon);
            offset = (u * cos(theta) + v * sin(theta) + w) * rad;
            m.pos = offset + center;
        }
    } else if kind == PA_TURBULENCE {
        let frequency = action_f(a, 0u);
        let magnitude = action_f(a, 1u);
        let eps = action_f(a, 2u);
        let octaves = i32(action_u(a));
        let pv = m.pos + action_vec(a, 0u) * g_state[a];
        let d = fractal_sum3(pv, frequency, octaves);
        var dv = vec3<f32>(
            fractal_sum3(vec3<f32>(pv.x + eps, pv.y, pv.z), frequency, octaves),
            fractal_sum3(vec3<f32>(pv.x, pv.y + eps, pv.z), frequency, octaves),
            fractal_sum3(vec3<f32>(pv.x, pv.y, pv.z + eps), frequency, octaves),
        );
        dv = (dv - vec3<f32>(d, d, d)) * magnitude;
        let vmo = sqrt((m.vel.x * m.vel.x + m.vel.z * m.vel.z) + m.vel.y * m.vel.y);
        m.vel += dv;
        let vmn = sqrt((m.vel.x * m.vel.x + m.vel.z * m.vel.z) + m.vel.y * m.vel.y);
        m.vel *= vmo / vmn;
    }
    return StepResult(m, kill);
}

fn source_rate(a: u32, dt: f32) -> u32 {
    if g_silent[a] != 0u {
        return 0u;
    }
    let particle_rate = action_f(a, 1u);
    var rate = i32(floor(particle_rate * dt));
    var dither = make_random(g_seed, g_step, a, NO_INDEX);
    if rand_f(&dither) < particle_rate * dt - f32(rate) {
        rate += 1;
    }
    let max_p = def_u(g_def, D_MAX);
    if g_count + u32(max(rate, 0)) > max_p {
        rate = i32(max_p) - i32(g_count);
    }
    return u32(max(rate, 0));
}

fn source_particle(a: u32, k: u32) {
    let df = def_flags();
    var r = make_random(g_seed, g_step, a, k);
    var p: FParticle;
    p.pos = generate_domain(load_domain(a, 0u), &r);
    var siz = generate_domain(load_domain(a, 3u), &r);
    if (action_flags(a) & AF_SINGLE_SIZE) != 0u {
        siz = vec3<f32>(siz.x, siz.x, siz.x);
    }
    let rt = generate_domain(load_domain(a, 2u), &r);
    let vel = generate_domain(load_domain(a, 1u), &r) + action_vec(a, 0u);
    let col = generate_domain(load_domain(a, 4u), &r);
    let ag = action_f(a, 2u) + n_rand(action_f(a, 3u), &r);
    p.pos_b = select(vec3<f32>(0.0), p.pos, (action_flags(a) & AF_VERTEXB_TRACKS) != 0u);
    p.size = siz;
    p.rot = rt.x;
    p.vel = vel;
    p.color = particle_color(action_f(a, 0u), col.x, col.y, col.z);
    p.age = ag;
    p.frame = 0u;
    p.flags = 0u;
    p.child = NO_INDEX;
    if (df & DF_RANDOM_FRAME) != 0u {
        let fcount = max(i32(def_u(g_def, D_FRAMECOUNT)), 1);
        p.frame = u32(i32(floor(f32(rand_i(&r) % fcount) * 255.0))) & 0xFFFFu;
    }
    if (df & DF_ANIMATED) != 0u && (df & DF_RANDOM_PLAYBACK) != 0u && (rand_i(&r) % 2) != 0 {
        p.flags |= 1u;
    }
    store_particle(g_slot + g_count + k, p);
}

fn pairs_action(a: u32, kind: u32, dt: f32) {
    let mag_dt = action_f(a, 0u) * dt;
    let epsilon = action_f(a, 1u);
    let max_radius_sqr = action_f(a, 2u) * action_f(a, 2u);
    for (var i = 0u; i < g_count; i += 1u) {
        var m = load_particle(g_slot + i);
        for (var j = i + 1u; j < g_count; j += 1u) {
            var mj = load_particle(g_slot + j);
            let to_him = mj.pos - m.pos;
            var l = length2(to_him);
            if kind == PA_GRAVITATE {
                l += P_EPS_S;
            }
            if max_radius_sqr < P_MAXFLOAT && !(l < max_radius_sqr) {
                continue;
            }
            var acc = mj.vel * (mag_dt / (l + epsilon));
            if kind == PA_GRAVITATE {
                acc = to_him * (mag_dt / (sqrt(l) * (l + epsilon)));
            }
            m.vel += acc;
            mj.vel -= acc;
            store_particle(g_slot + j, mj);
        }
        store_particle(g_slot + i, m);
    }
}

fn execute_action(a: u32, dt: f32, t: u32) {
    let kind = action_kind(a);
    let kills = kind == PA_KILL_OLD || kind == PA_SINK || kind == PA_SINK_VELOCITY;
    if t == 0u {
        if kind == PA_KILL_OLD {
            g_tm_max = action_f(a, 0u);
        }
        if kind == PA_TURBULENCE {
            g_state[a] += dt;
        }
        g_rate = 0u;
        if kind == PA_SOURCE {
            g_rate = source_rate(a, dt);
        }
    }
    for (var w = t; w < KILL_WORDS; w += THREADS) {
        atomicStore(&g_kill[w], 0u);
    }
    workgroupBarrier();
    let count = g_count;
    if kind == PA_SOURCE {
        for (var k = t; k < g_rate; k += THREADS) {
            source_particle(a, k);
        }
    } else if kind == PA_GRAVITATE || kind == PA_MATCH_VELOCITY {
        if t == 0u {
            pairs_action(a, kind, dt);
        }
    } else {
        for (var i = t; i < count; i += THREADS) {
            let m = load_particle(g_slot + i);
            let res = execute_particle(a, kind, dt, i, m);
            if res.kill {
                mark_kill(i);
            } else if !kills {
                store_particle(g_slot + i, res.p);
            }
        }
    }
    workgroupBarrier();
    if t == 0u {
        if kills {
            var i = i32(count) - 1;
            loop {
                if i < 0 {
                    break;
                }
                let ui = u32(i);
                if ((atomicLoad(&g_kill[ui >> 5u]) >> (ui & 31u)) & 1u) != 0u {
                    remove_particle(ui);
                }
                i -= 1;
            }
        }
        if kind == PA_SOURCE {
            let rate = g_rate;
            for (var k = 0u; k < rate; k += 1u) {
                on_birth(count + k);
            }
            g_count = count + rate;
        }
        if kind == PA_EXPLOSION {
            g_state[a] += dt;
        }
        if kind == PA_RESTORE {
            g_state[a] -= dt;
        }
    }
    workgroupBarrier();
}

fn animate_particles(t: u32, dt: f32) {
    let animated = (def_flags() & (DF_FRAMED | DF_ANIMATED)) != 0u;
    if animated {
        let speed_fac = def_f(g_def, D_FRAMESPEED) * dt;
        let frame_count = f32(i32(def_u(g_def, D_FRAMECOUNT)));
        for (var i = t; i < g_count; i += THREADS) {
            var m = load_particle(g_slot + i);
            let dir_sign = select(1.0, -1.0, (m.flags & 1u) != 0u);
            var f = f32(m.frame) / 255.0 + dir_sign * speed_fac;
            if f > frame_count {
                f -= frame_count;
            }
            if f < 0.0 {
                f += frame_count;
            }
            m.frame = u32(i32(floor(f * 255.0))) & 0xFFFFu;
            store_particle(g_slot + i, m);
        }
    }
    workgroupBarrier();
}

// ---- Sprite output into `render_data` (Bevy metres, -Z forward) -------------

fn to_bevy(p: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(p.x, p.y, -p.z);
}

fn store_texel(idx: u32, val: vec4<f32>) {
    textureStore(
        render_data,
        vec2<i32>(i32(idx % RENDER_WIDTH), i32(idx / RENDER_WIDTH)),
        val,
    );
}

fn write_sprite(slot: u32, m: FParticle) {
    let df = def_flags();
    var lt = vec2<f32>(0.0, 0.0);
    var rb = vec2<f32>(1.0, 1.0);
    if (df & DF_FRAMED) != 0u {
        let frame = i32(floor(f32(m.frame) / 255.0));
        let dim_x = max(i32(def_u(g_def, D_FRAMEDIMX)), 1);
        let fsize = vec2<f32>(def_f(g_def, D_FRAMESIZE), def_f(g_def, D_FRAMESIZE + 1u));
        lt = vec2<f32>(f32(frame % dim_x) * fsize.x, f32(frame / dim_x) * fsize.y);
        rb = lt + fsize;
    }
    var rx = m.size.x * 0.5;
    var ry = m.size.y * 0.5;
    var speed = 0.0;
    if (df & DF_VELOCITY_SCALE) != 0u {
        speed = len_v(m.vel);
        rx += speed * def_f(g_def, D_VELSCALE);
        ry += speed * def_f(g_def, D_VELSCALE + 1u);
    }
    var mode = 0.0;
    var t_axis = vec3<f32>(0.0);
    var r_axis = vec3<f32>(0.0);
    if (df & DF_ALIGN_TO_PATH) != 0u {
        speed = len_v(m.vel);
        let ap = vec3<f32>(
            def_f(g_def, D_APROT),
            def_f(g_def, D_APROT + 1u),
            def_f(g_def, D_APROT + 2u),
        );
        if speed < P_EPS_S && (df & DF_WORLD_ALIGN) != 0u {
            let h = ap.y;
            let p = ap.x;
            let b = ap.z;
            let sh = sin(h);
            let ch = cos(h);
            let sp = sin(p);
            let cp = cos(p);
            let sb = sin(b);
            let cb = cos(b);
            let cc = ch * cb;
            let cs = ch * sb;
            let sc = sh * cb;
            let ss = sh * sb;
            mode = 2.0;
            r_axis = vec3<f32>(cc - sp * ss, -cp * sb, sp * cs + sc);
            t_axis = vec3<f32>(-cp * sh, sp, cp * ch);
        } else if speed >= P_EPS_S && (df & DF_FACE_ALIGN) != 0u {
            let k = div_v(m.vel, speed);
            var j = vec3<f32>(0.0, 1.0, 0.0);
            if abs(dot3(j, k)) > 0.99 {
                j = vec3<f32>(0.0, 0.0, 1.0);
            }
            var i = cross3(j, k);
            i *= sqrt(1.0 / length2(i));
            j = cross3(k, i);
            j *= sqrt(1.0 / length2(j));
            mode = 2.0;
            t_axis = j;
            r_axis = i;
        } else {
            mode = 1.0;
            if speed >= P_EPS_S {
                t_axis = div_v(m.vel, speed);
            } else {
                let h = -ap.y;
                let p = -ap.x;
                t_axis = vec3<f32>(-cos(p) * sin(h), sin(p), cos(p) * cos(h));
            }
        }
    }
    let f = 1.0 / 255.0;
    let base = slot * RENDER_TEXELS;
    let pos = to_bevy(m.pos);
    let tb = to_bevy(t_axis);
    let rb_axis = to_bevy(r_axis);
    store_texel(base + 0u, vec4<f32>(pos.x, pos.y, pos.z, mode));
    store_texel(
        base + 1u,
        vec4<f32>(
            f * f32((m.color >> 16u) & 0xFFu),
            f * f32((m.color >> 8u) & 0xFFu),
            f * f32(m.color & 0xFFu),
            f * f32(m.color >> 24u),
        ),
    );
    store_texel(base + 2u, vec4<f32>(rx, ry, sin(m.rot), cos(m.rot)));
    store_texel(base + 3u, vec4<f32>(tb.x, tb.y, tb.z, 0.0));
    store_texel(base + 4u, vec4<f32>(lt.x, lt.y, rb.x, rb.y));
    store_texel(base + 5u, vec4<f32>(rb_axis.x, rb_axis.y, rb_axis.z, 0.0));
}

fn write_dead(slot: u32) {
    store_texel(slot * RENDER_TEXELS, vec4<f32>(0.0, 0.0, 0.0, -1.0));
}

// ---- Emitter frame ----------------------------------------------------------

fn effect_main(list_offset: u32, list_count: u32, group_id: vec3<u32>, t: u32) {
    let index = group_id.y * 65535u + group_id.x;
    if index >= list_count {
        return;
    }
    if t == 0u {
        let e = frame_inputs[list_offset + index];
        let d = emitter_u(e, E_DEF);
        let flags = emitter_u(e, E_FLAGS);
        let frame_ms = emitter_u(e, E_FRAMEMS);
        g_emitter = e;
        g_def = d;
        g_flags = flags;
        g_count = emitter_u(e, E_COUNT);
        g_mem_dt = emitter_u(e, E_MEMDT);
        g_elapsed = emitter_f(e, E_ELAPSED);
        g_seed = emitter_u(e, E_SEED);
        g_step = emitter_u(e, E_STEP);
        g_slot = emitter_u(e, E_SLOT);
        g_action_state = emitter_u(e, E_ACTIONSTATE);
        g_item = emitter_u(e, E_ITEM);
        g_region = emitter_u(e, E_REGION);
        g_frame_ms = frame_ms;
        g_max = def_u(d, D_MAX);
        g_action_count = min(def_u(d, D_ACTIONCOUNT), MAX_ACTIONS);
        g_steps = 0u;
        g_break = 0u;
        if (flags & EF_INUSE) == 0u {
            let need_clear = (flags & EF_CLEARED) == 0u || uniforms.force_render != 0u;
            g_run_state = select(0u, 1u, need_clear);
        } else {
            let changed = uniforms.force_render != 0u
                || frame_ms > 0u
                || (flags & (EF_DIRTY | EF_CLEARED)) != 0u;
            g_run_state = select(0u, 2u, changed);
        }
    }
    let run_state = workgroupUniformLoad(&g_run_state);
    if run_state == 0u {
        return;
    }
    if run_state == 1u {
        let max_p = g_max;
        let slot = g_slot;
        for (var i = t; i < max_p; i += THREADS) {
            write_dead(slot + i);
        }
        if t == 0u {
            set_emitter_u(g_emitter, E_FLAGS, g_flags | EF_CLEARED);
        }
        return;
    }

    let e = g_emitter;
    var m: FMatrix;
    m.i = vec3<f32>(emitter_f(e, E_M + 0u), emitter_f(e, E_M + 1u), emitter_f(e, E_M + 2u));
    m.j = vec3<f32>(emitter_f(e, E_M + 4u), emitter_f(e, E_M + 5u), emitter_f(e, E_M + 6u));
    m.k = vec3<f32>(emitter_f(e, E_M + 8u), emitter_f(e, E_M + 9u), emitter_f(e, E_M + 10u));
    m.c = vec3<f32>(emitter_f(e, E_M + 12u), emitter_f(e, E_M + 13u), emitter_f(e, E_M + 14u));
    let vel = vec3<f32>(emitter_f(e, E_VEL + 0u), emitter_f(e, E_VEL + 1u), emitter_f(e, E_VEL + 2u));
    var mt: FMatrix;
    mt.i = vec3<f32>(1.0, 0.0, 0.0);
    mt.j = vec3<f32>(0.0, 1.0, 0.0);
    mt.k = vec3<f32>(0.0, 0.0, 1.0);
    mt.c = m.c;

    let first = def_u(g_def, D_ACTIONFIRST);
    for (var a = t; a < g_action_count; a += THREADS) {
        for (var k = 0u; k < ACTION_VECS; k += 1u) {
            g_action[a * ACTION_VECS + k] = load_table_action_vec((first + a) * ACTION_VECS + k);
        }
        g_state[a] = bitcast<f32>(action_states[g_action_state + a * 2u]);
        g_silent[a] = action_states[g_action_state + a * 2u + 1u];
        let kind = action_kind(a);
        var xf = mt;
        if (action_flags(a) & AF_ALLOW_ROTATE) != 0u {
            xf = m;
        }
        if kind == PA_AVOID || kind == PA_BOUNCE || kind == PA_SINK {
            store_domain(a, 0u, transform_domain(load_domain(a, 0u), xf));
        } else if kind == PA_EXPLOSION || kind == PA_ORBIT_POINT || kind == PA_SCATTER {
            set_action_vec(a, 0u, transform_tiny(xf, action_vec(a, 0u)));
        } else if kind == PA_JET {
            set_action_vec(a, 0u, transform_tiny(xf, action_vec(a, 0u)));
            store_domain(a, 0u, transform_domain_dir(load_domain(a, 0u), xf));
        } else if kind == PA_ORBIT_LINE || kind == PA_VORTEX {
            let c_pt = transform_tiny(xf, action_vec(a, 0u));
            let ax = transform_dir(xf, action_vec(a, 1u));
            set_action_vec(a, 0u, c_pt);
            set_action_vec(a, 1u, ax);
        } else if kind == PA_RANDOM_ACCEL || kind == PA_RANDOM_DISPLACE
            || kind == PA_RANDOM_VELOCITY || kind == PA_SINK_VELOCITY
        {
            store_domain(a, 0u, transform_domain_dir(load_domain(a, 0u), xf));
        } else if kind == PA_SOURCE {
            store_domain(a, 0u, transform_domain(load_domain(a, 0u), xf));
            store_domain(a, 1u, transform_domain_dir(load_domain(a, 1u), xf));
            set_action_vec(a, 0u, vel * action_f(a, 4u));
        } else if kind == PA_TARGET_VELOCITY || kind == PA_TARGET_VELOCITY_D {
            set_action_vec(a, 0u, transform_dir(xf, action_vec(a, 0u)));
        }
    }
    let action_count = workgroupUniformLoad(&g_action_count);

    if t == 0u && (g_flags & EF_PLAYING) != 0u && g_frame_ms > 0u {
        g_mem_dt += g_frame_ms;
        var steps = 0u;
        if g_mem_dt >= UDT_STEP {
            steps = min(g_mem_dt / UDT_STEP, 3u);
            g_mem_dt = g_mem_dt % UDT_STEP;
        }
        g_steps = steps;
    }
    let steps = workgroupUniformLoad(&g_steps);
    let df = def_flags();

    for (var step = 0u; step < steps; step += 1u) {
        workgroupBarrier();
        if t == 0u {
            if (df & DF_TIME_LIMIT) != 0u && (g_flags & EF_DEFERRED) == 0u {
                g_elapsed -= FDT_STEP;
                if g_elapsed < 0.0 {
                    g_elapsed = def_f(g_def, D_TIMELIMIT);
                    for (var a = 0u; a < action_count; a += 1u) {
                        if action_kind(a) == PA_SOURCE {
                            g_silent[a] = 1u;
                        }
                    }
                    g_flags |= EF_DEFERRED;
                    g_break = 1u;
                }
            }
            g_tm_max = 1.0;
        }
        if workgroupUniformLoad(&g_break) != 0u {
            break;
        }
        for (var a = 0u; a < action_count; a += 1u) {
            execute_action(a, FDT_STEP, t);
        }
        animate_particles(t, FDT_STEP);
        collide_particles(t, FDT_STEP);
        if t == 0u {
            g_step += 1u;
            if (g_flags & EF_DEFERRED) != 0u && g_count == 0u {
                g_flags &= ~(EF_PLAYING | EF_DEFERRED);
                g_break = 1u;
            }
        }
        if workgroupUniformLoad(&g_break) != 0u {
            break;
        }
    }

    if g_item != NO_INDEX
        && (g_flags & EF_PLAYING) != 0u
        && (items[g_item * ITEM_DWORDS + I_FLAGS] & IF_ON_PLAY_CHILD) != 0u
    {
        for (var i = t; i < g_count; i += THREADS) {
            let p = load_particle(g_slot + i);
            if p.child != NO_INDEX {
                let v = div_v(p.pos - p.pos_b, FDT_STEP);
                set_emitter_f(p.child, E_M + 12u, p.pos.x);
                set_emitter_f(p.child, E_M + 13u, p.pos.y);
                set_emitter_f(p.child, E_M + 14u, p.pos.z);
                set_emitter_f(p.child, E_VEL + 0u, v.x);
                set_emitter_f(p.child, E_VEL + 1u, v.y);
                set_emitter_f(p.child, E_VEL + 2u, v.z);
            }
        }
    }

    let max_p = g_max;
    let live_count = g_count;
    let slot_base = g_slot;
    for (var i = t; i < max_p; i += THREADS) {
        if i < live_count {
            write_sprite(slot_base + i, load_particle(slot_base + i));
        } else {
            write_dead(slot_base + i);
        }
    }

    if t == 0u {
        var flags = g_flags & ~(EF_DIRTY | EF_CLEARED);
        if (flags & (EF_PLAYING | EF_CHILD | EF_INUSE)) == (EF_CHILD | EF_INUSE) {
            if (flags & EF_RELATED) != 0u {
                if (flags & EF_REWIND) != 0u {
                    for (var a = 0u; a < action_count; a += 1u) {
                        let kind = action_kind(a);
                        if kind == PA_SOURCE {
                            g_silent[a] = 0u;
                        }
                        if kind == PA_EXPLOSION || kind == PA_TURBULENCE {
                            g_state[a] = 0.0;
                        }
                    }
                    flags = (flags & ~EF_DEFERRED) | EF_PLAYING;
                }
            } else {
                flags &= ~EF_INUSE;
            }
        }
        for (var a = 0u; a < action_count; a += 1u) {
            action_states[g_action_state + a * 2u] = bitcast<u32>(g_state[a]);
            action_states[g_action_state + a * 2u + 1u] = g_silent[a];
        }
        set_emitter_u(e, E_FLAGS, flags);
        set_emitter_u(e, E_COUNT, live_count);
        set_emitter_u(e, E_MEMDT, g_mem_dt);
        set_emitter_f(e, E_ELAPSED, g_elapsed);
        set_emitter_u(e, E_STEP, g_step);
        set_emitter_u(e, E_FRAMEMS, 0u);
    }
}

@compute @workgroup_size(64, 1, 1)
fn effect_main_cs(
    @builtin(workgroup_id) group_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
) {
    effect_main(uniforms.effects_offset, uniforms.effect_count, group_id, local_id.x);
}

@compute @workgroup_size(64, 1, 1)
fn effect_child_cs(
    @builtin(workgroup_id) group_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
) {
    effect_main(uniforms.children_offset, uniforms.child_count, group_id, local_id.x);
}
