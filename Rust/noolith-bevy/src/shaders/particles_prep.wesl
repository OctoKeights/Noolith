// GPU particle player setup, command dispatch and completion status: the
// `WriteCS`, `PlayerCS` and `PlayerFinishCS` entry points of
// `Shaders/NoolithParticles.usf` (`NoolithGpuParticles.cpp`, on the
// `unreal-last` branch). See `particles/gpu.rs` and `particles_sim.wesl`.
//
// Separated from `particles_sim.wesl` so each compute pipeline binds at most 8
// storage buffers (`wgpu::Limits::default().max_storage_buffers_per_shader_stage`).

const ACTION_VECS: u32 = 31u;
const DEF_DWORDS: u32 = 32u;
const EMITTER_DWORDS: u32 = 32u;
const PLAYER_DWORDS: u32 = 16u;
const ITEM_DWORDS: u32 = 16u;
const POOL_DWORDS: u32 = 8u;
const NO_INDEX: u32 = 0xFFFFFFFFu;

const EF_PLAYING: u32 = 1u;
const EF_DEFERRED: u32 = 2u;
const EF_INUSE: u32 = 4u;
const EF_RELATED: u32 = 8u;
const EF_REWIND: u32 = 16u;
const EF_DIRTY: u32 = 64u;

const PF_PLAYING: u32 = 1u;
const PF_DEFERRED: u32 = 2u;

const CMD_UPDATE_PARENT: u32 = 1u;
const CMD_STOP: u32 = 2u;
const CMD_STOP_DEFERRED: u32 = 4u;
const CMD_PLAY: u32 = 8u;
const CMD_ON_FRAME: u32 = 16u;

const IF_DEFERRED_STOP: u32 = 1u;
const IF_ENABLED: u32 = 4u;

const PA_EXPLOSION: u32 = 5u;
const PA_SOURCE: u32 = 21u;
const PA_TURBULENCE: u32 = 30u;

const D_ACTIONFIRST: u32 = 2u;
const D_ACTIONCOUNT: u32 = 3u;

const E_DEF: u32 = 0u;
const E_FLAGS: u32 = 1u;
const E_COUNT: u32 = 2u;
const E_ACTIONSTATE: u32 = 8u;
const E_FRAMEMS: u32 = 9u;
const E_M: u32 = 12u;
const E_VEL: u32 = 28u;

const P_KIND: u32 = 0u;
const P_FLAGS: u32 = 1u;
const P_FIRSTITEM: u32 = 2u;
const P_ITEMCOUNT: u32 = 3u;
const P_TIME: u32 = 4u;
const P_TIMELIMIT: u32 = 5u;
const P_EMITTER: u32 = 6u;

const I_EMITTER: u32 = 0u;
const I_FLAGS: u32 = 1u;
const I_TIME0: u32 = 2u;
const I_TIME1: u32 = 3u;
const I_POOLPLAY: u32 = 4u;

const PO_FIRST: u32 = 0u;
const PO_COUNT: u32 = 1u;

struct PrepUniform {
    actions_offset: u32,
    write_count: u32,
    commands_offset: u32,
    command_count: u32,
    players_offset: u32,
    player_list_count: u32,
    _pad0: u32,
    _pad1: u32,
}

struct FMatrix {
    i: vec3<f32>,
    j: vec3<f32>,
    k: vec3<f32>,
    c: vec3<f32>,
}

@group(0) @binding(0) var<storage, read> static_tables: array<u32>;
@group(0) @binding(1) var<storage, read> frame_inputs: array<u32>;
@group(0) @binding(2) var<storage, read_write> emitters: array<u32>;
@group(0) @binding(3) var<storage, read_write> action_states: array<u32>;
@group(0) @binding(4) var<storage, read_write> players: array<u32>;
@group(0) @binding(5) var<storage, read_write> items: array<u32>;
@group(0) @binding(6) var<storage, read_write> pools: array<u32>;
@group(0) @binding(7) var<storage, read_write> status: array<u32>;
@group(0) @binding(8) var<uniform> uniforms: PrepUniform;

fn def_u(d: u32, field: u32) -> u32 {
    return static_tables[d * DEF_DWORDS + field];
}

fn action_kind(action_idx: u32) -> u32 {
    return static_tables[uniforms.actions_offset + action_idx * ACTION_VECS * 4u];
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

fn stop_emitter(e: u32, deferred: bool) {
    let d = emitter_u(e, E_DEF);
    let first = def_u(d, D_ACTIONFIRST);
    let n = def_u(d, D_ACTIONCOUNT);
    let astate = emitter_u(e, E_ACTIONSTATE);
    for (var a = 0u; a < n; a += 1u) {
        if action_kind(first + a) == PA_SOURCE {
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
        let kind = action_kind(first + a);
        if kind == PA_SOURCE {
            action_states[astate + a * 2u + 1u] = 0u;
        }
        if kind == PA_EXPLOSION || kind == PA_TURBULENCE {
            action_states[astate + a * 2u] = bitcast<u32>(0.0);
        }
    }
    set_emitter_u(e, E_FLAGS, (emitter_u(e, E_FLAGS) & ~EF_DEFERRED) | EF_PLAYING | EF_DIRTY);
}

fn set_frame_ms(e: u32, ms: u32) {
    if e != NO_INDEX {
        set_emitter_u(e, E_FRAMEMS, ms);
    }
}

fn item_stop(item: u32, deferred: bool) {
    let e = items[item * ITEM_DWORDS + I_EMITTER];
    if e != NO_INDEX {
        stop_emitter(e, deferred);
    }
    for (var k = 0u; k < 3u; k += 1u) {
        let pool = items[item * ITEM_DWORDS + I_POOLPLAY + k];
        if pool == NO_INDEX {
            continue;
        }
        let first = pools[pool * POOL_DWORDS + PO_FIRST];
        let n = pools[pool * POOL_DWORDS + PO_COUNT];
        for (var c = 0u; c < n; c += 1u) {
            if (emitter_u(first + c, E_FLAGS) & EF_INUSE) == 0u {
                continue;
            }
            stop_emitter(first + c, deferred);
            if !deferred {
                set_emitter_u(
                    first + c,
                    E_FLAGS,
                    (emitter_u(first + c, E_FLAGS) & ~(EF_INUSE | EF_RELATED | EF_REWIND)) | EF_DIRTY,
                );
            }
        }
    }
}

fn item_frame_ms(item: u32, ms: u32) {
    set_frame_ms(items[item * ITEM_DWORDS + I_EMITTER], ms);
    for (var k = 0u; k < 3u; k += 1u) {
        let pool = items[item * ITEM_DWORDS + I_POOLPLAY + k];
        if pool == NO_INDEX {
            continue;
        }
        let first = pools[pool * POOL_DWORDS + PO_FIRST];
        let n = pools[pool * POOL_DWORDS + PO_COUNT];
        for (var c = 0u; c < n; c += 1u) {
            set_frame_ms(first + c, ms);
        }
    }
}

fn player_command(player: u32, ops: u32, ms: u32, m: FMatrix, vel: vec3<f32>) {
    let pb = player * PLAYER_DWORDS;
    let is_group = players[pb + P_KIND] == 1u;
    let first_item = players[pb + P_FIRSTITEM];
    let item_count = players[pb + P_ITEMCOUNT];
    if (ops & CMD_UPDATE_PARENT) != 0u {
        let count = select(1u, item_count, is_group);
        for (var k = 0u; k < count; k += 1u) {
            var e = players[pb + P_EMITTER];
            if is_group {
                e = items[(first_item + k) * ITEM_DWORDS + I_EMITTER];
            }
            if e == NO_INDEX {
                continue;
            }
            set_emitter_f(e, E_M + 0u, m.i.x);
            set_emitter_f(e, E_M + 1u, m.i.y);
            set_emitter_f(e, E_M + 2u, m.i.z);
            set_emitter_f(e, E_M + 4u, m.j.x);
            set_emitter_f(e, E_M + 5u, m.j.y);
            set_emitter_f(e, E_M + 6u, m.j.z);
            set_emitter_f(e, E_M + 8u, m.k.x);
            set_emitter_f(e, E_M + 9u, m.k.y);
            set_emitter_f(e, E_M + 10u, m.k.z);
            set_emitter_f(e, E_M + 12u, m.c.x);
            set_emitter_f(e, E_M + 13u, m.c.y);
            set_emitter_f(e, E_M + 14u, m.c.z);
            set_emitter_f(e, E_VEL + 0u, vel.x);
            set_emitter_f(e, E_VEL + 1u, vel.y);
            set_emitter_f(e, E_VEL + 2u, vel.z);
        }
    }
    if (ops & CMD_STOP) != 0u {
        let deferred = (ops & CMD_STOP_DEFERRED) != 0u;
        if is_group {
            let f = players[pb + P_FLAGS];
            players[pb + P_FLAGS] = select(f & ~PF_PLAYING, f | PF_DEFERRED, deferred);
            for (var k = 0u; k < item_count; k += 1u) {
                item_stop(first_item + k, deferred);
            }
        } else {
            let e = players[pb + P_EMITTER];
            if e != NO_INDEX {
                stop_emitter(e, deferred);
            }
        }
    }
    if (ops & CMD_PLAY) != 0u {
        if is_group {
            players[pb + P_TIME] = bitcast<u32>(0.0);
            players[pb + P_FLAGS] = (players[pb + P_FLAGS] & ~PF_DEFERRED) | PF_PLAYING;
        } else {
            let e = players[pb + P_EMITTER];
            if e != NO_INDEX {
                play_emitter(e);
            }
        }
    }
    if (ops & CMD_ON_FRAME) != 0u {
        if !is_group {
            set_frame_ms(players[pb + P_EMITTER], ms);
            return;
        }
        let f = players[pb + P_FLAGS];
        if (f & PF_PLAYING) == 0u {
            return;
        }
        var ct = bitcast<f32>(players[pb + P_TIME]);
        let fdt = f32(ms) / 1000.0;
        for (var k = 0u; k < item_count; k += 1u) {
            let item = first_item + k;
            let iflags = items[item * ITEM_DWORDS + I_FLAGS];
            if (iflags & IF_ENABLED) == 0u {
                continue;
            }
            let e = items[item * ITEM_DWORDS + I_EMITTER];
            let t0 = bitcast<f32>(items[item * ITEM_DWORDS + I_TIME0]);
            let t1 = bitcast<f32>(items[item * ITEM_DWORDS + I_TIME1]);
            if e != NO_INDEX && (emitter_u(e, E_FLAGS) & EF_PLAYING) != 0u {
                if ct <= t1 && ct + fdt >= t1 {
                    item_stop(item, (iflags & IF_DEFERRED_STOP) != 0u);
                }
            } else if (f & PF_DEFERRED) == 0u {
                if ct <= t0 && ct + fdt >= t0 && e != NO_INDEX {
                    play_emitter(e);
                }
            }
        }
        ct += fdt;
        players[pb + P_TIME] = bitcast<u32>(ct);
        let limit = bitcast<f32>(players[pb + P_TIMELIMIT]);
        if ct > limit && limit > 0.0 && (f & PF_DEFERRED) == 0u {
            players[pb + P_FLAGS] = f | PF_DEFERRED;
            for (var k2 = 0u; k2 < item_count; k2 += 1u) {
                item_stop(first_item + k2, true);
            }
        }
        for (var k3 = 0u; k3 < item_count; k3 += 1u) {
            item_frame_ms(first_item + k3, ms);
        }
    }
}

fn player_finish(player: u32) {
    let pb = player * PLAYER_DWORDS;
    if players[pb + P_KIND] != 1u {
        let e = players[pb + P_EMITTER];
        let is_active = e != NO_INDEX && (emitter_u(e, E_FLAGS) & EF_PLAYING) != 0u;
        status[player] = select(0u, 1u, is_active);
        return;
    }
    let f = players[pb + P_FLAGS];
    if (f & PF_PLAYING) != 0u {
        var playing = false;
        let first_item = players[pb + P_FIRSTITEM];
        let item_count = players[pb + P_ITEMCOUNT];
        for (var k = 0u; k < item_count; k += 1u) {
            let item = first_item + k;
            let e = items[item * ITEM_DWORDS + I_EMITTER];
            if e != NO_INDEX && (emitter_u(e, E_FLAGS) & EF_PLAYING) != 0u {
                playing = true;
            }
            for (var p = 0u; p < 3u; p += 1u) {
                let pool = items[item * ITEM_DWORDS + I_POOLPLAY + p];
                if pool == NO_INDEX {
                    continue;
                }
                let first = pools[pool * POOL_DWORDS + PO_FIRST];
                let n = pools[pool * POOL_DWORDS + PO_COUNT];
                for (var c = 0u; c < n; c += 1u) {
                    let cf = emitter_u(first + c, E_FLAGS);
                    if (cf & EF_INUSE) != 0u && (cf & EF_PLAYING) != 0u {
                        playing = true;
                    }
                }
            }
        }
        if (f & PF_DEFERRED) != 0u && !playing {
            players[pb + P_FLAGS] = f & ~(PF_PLAYING | PF_DEFERRED);
        }
    }
    status[player] = select(0u, 1u, (players[pb + P_FLAGS] & PF_PLAYING) != 0u);
}

@compute @workgroup_size(64, 1, 1)
fn write_cs(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= uniforms.write_count {
        return;
    }
    let base = id.x * 4u;
    let buf = frame_inputs[base];
    let dword = frame_inputs[base + 1u];
    let val = frame_inputs[base + 2u];
    if buf == 0u {
        emitters[dword] = val;
    } else if buf == 1u {
        action_states[dword] = val;
    } else if buf == 2u {
        players[dword] = val;
    } else if buf == 3u {
        items[dword] = val;
    } else if buf == 4u {
        pools[dword] = val;
    }
}

@compute @workgroup_size(64, 1, 1)
fn player_cs(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= uniforms.command_count {
        return;
    }
    let base = uniforms.commands_offset + id.x * 24u;
    let player = frame_inputs[base + 0u];
    let ops = frame_inputs[base + 1u];
    let ms = frame_inputs[base + 2u];
    var m: FMatrix;
    m.i = vec3<f32>(
        bitcast<f32>(frame_inputs[base + 4u]),
        bitcast<f32>(frame_inputs[base + 5u]),
        bitcast<f32>(frame_inputs[base + 6u]),
    );
    m.j = vec3<f32>(
        bitcast<f32>(frame_inputs[base + 8u]),
        bitcast<f32>(frame_inputs[base + 9u]),
        bitcast<f32>(frame_inputs[base + 10u]),
    );
    m.k = vec3<f32>(
        bitcast<f32>(frame_inputs[base + 12u]),
        bitcast<f32>(frame_inputs[base + 13u]),
        bitcast<f32>(frame_inputs[base + 14u]),
    );
    m.c = vec3<f32>(
        bitcast<f32>(frame_inputs[base + 16u]),
        bitcast<f32>(frame_inputs[base + 17u]),
        bitcast<f32>(frame_inputs[base + 18u]),
    );
    let vel = vec3<f32>(
        bitcast<f32>(frame_inputs[base + 20u]),
        bitcast<f32>(frame_inputs[base + 21u]),
        bitcast<f32>(frame_inputs[base + 22u]),
    );
    player_command(player, ops, ms, m, vel);
}

@compute @workgroup_size(64, 1, 1)
fn player_finish_cs(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= uniforms.player_list_count {
        return;
    }
    let player = frame_inputs[uniforms.players_offset + id.x];
    player_finish(player);
}
