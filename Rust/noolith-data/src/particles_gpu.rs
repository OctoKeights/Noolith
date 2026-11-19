//! The records the graphics card's particle simulation
//! (Shaders/NoolithParticles.usf) works on, built from the particle library.
//! The port of `Converter/NoolithData/src/ParticlesGpu.cpp`.
//!
//! They are effect definitions and their actions (uploaded once), and per
//! player (an effect or a group played somewhere) its emitters, group items and
//! pools of child effects. The layouts here and in the shader must match, and
//! the constants are repeated there.
//!
//! Unreal's NoolithGpu module used it (on the `unreal-last` branch), as will
//! the Bevy front end's particles; the C++ tests run the shader's code on the
//! CPU and compare it with the C++ particles.

use crate::cpp::f32_to_i32;
use crate::particles::{
    PA_EXPLOSION, PA_RESTORE, PAction, PDomain, PVec, ParticleEffectDef, ParticleGroupDef,
    ParticleGroupItem, ParticleLibrary, particle_item_seed, particle_noise_gradients,
    particle_noise_permutation,
};
use std::cmp::Ordering;

pub const MAX_ACTIONS: u32 = 16;
pub const ACTION_VECS: u32 = 31;
pub const DEF_DWORDS: u32 = 32;
pub const EMITTER_DWORDS: u32 = 32;
pub const PLAYER_DWORDS: u32 = 16;
pub const ITEM_DWORDS: u32 = 16;
pub const POOL_DWORDS: u32 = 8;
pub const PARTICLE_VECS: u32 = 5;
pub const RENDER_TEXELS: u32 = 6;
pub const RENDER_WIDTH: u32 = 4096;
pub const MAX_PARTICLES_PER_EFFECT: u32 = 16384;
pub const NONE: u32 = 0xFFFF_FFFF;

// Emitter fields and flags.
pub const E_DEF: u32 = 0;
pub const E_FLAGS: u32 = 1;
pub const E_COUNT: u32 = 2;
pub const E_MEMDT: u32 = 3;
pub const E_ELAPSED: u32 = 4;
pub const E_SEED: u32 = 5;
pub const E_STEP: u32 = 6;
pub const E_SLOT: u32 = 7;
pub const E_ACTIONSTATE: u32 = 8;
pub const E_FRAMEMS: u32 = 9;
pub const E_PLAYER: u32 = 10;
pub const E_ITEM: u32 = 11;
pub const E_M: u32 = 12;
pub const E_VEL: u32 = 28;
pub const E_REGION: u32 = 31;

pub const EF_PLAYING: u32 = 1;
pub const EF_DEFERRED: u32 = 2;
pub const EF_INUSE: u32 = 4;
pub const EF_RELATED: u32 = 8;
pub const EF_REWIND: u32 = 16;
pub const EF_CLEARED: u32 = 32;
pub const EF_DIRTY: u32 = 64;
pub const EF_CHILD: u32 = 128;

pub const P_KIND: u32 = 0;
pub const P_FLAGS: u32 = 1;
pub const P_FIRSTITEM: u32 = 2;
pub const P_ITEMCOUNT: u32 = 3;
pub const P_TIME: u32 = 4;
pub const P_TIMELIMIT: u32 = 5;
pub const P_EMITTER: u32 = 6;
pub const P_REGION: u32 = 7;

pub const PF_PLAYING: u32 = 1;
pub const PF_DEFERRED: u32 = 2;

pub const I_EMITTER: u32 = 0;
pub const I_FLAGS: u32 = 1;
pub const I_TIME0: u32 = 2;
pub const I_TIME1: u32 = 3;
pub const I_POOLPLAY: u32 = 4;
pub const I_POOLBIRTH: u32 = 5;
pub const I_POOLDEAD: u32 = 6;
pub const I_PLAYER: u32 = 7;

pub const PO_FIRST: u32 = 0;
pub const PO_COUNT: u32 = 1;
pub const PO_DEF: u32 = 2;
pub const PO_KIND: u32 = 3;
pub const PO_ITEM: u32 = 4;

// Player commands (bits).
pub const CMD_UPDATE_PARENT: u32 = 1;
pub const CMD_STOP: u32 = 2;
pub const CMD_STOP_DEFERRED: u32 = 4;
pub const CMD_PLAY: u32 = 8;
pub const CMD_ON_FRAME: u32 = 16;

// Write targets (`WriteCS`).
pub const W_EMITTERS: u32 = 0;
pub const W_ACTIONSTATES: u32 = 1;
pub const W_PLAYERS: u32 = 2;
pub const W_ITEMS: u32 = 3;
pub const W_POOLS: u32 = 4;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParticleTables {
    /// `DEF_DWORDS` per effect (in `ParticleLibrary::effect_at`'s order).
    pub defs: Vec<u32>,
    /// `ACTION_VECS` per action.
    pub actions: Vec<[u32; 4]>,
    /// 514 entries.
    pub noise_perm: Vec<i32>,
    /// 514 entries.
    pub noise_grad: Vec<[f32; 4]>,
}

fn bits(f: f32) -> u32 {
    f.to_bits()
}

fn pack_domain(d: &PDomain, out: &mut [[u32; 4]]) {
    out[0] = [bits(d.p1.x), bits(d.p1.y), bits(d.p1.z), d.kind];
    out[1] = [bits(d.p2.x), bits(d.p2.y), bits(d.p2.z), bits(d.radius1)];
    out[2] = [bits(d.u.x), bits(d.u.y), bits(d.u.z), bits(d.radius2)];
    out[3] = [bits(d.v.x), bits(d.v.y), bits(d.v.z), bits(d.radius1_sqr)];
    out[4] = [bits(d.radius2_sqr), 0, 0, 0];
}

fn max_of(d: &ParticleEffectDef) -> u32 {
    d.max_particles.min(MAX_PARTICLES_PER_EFFECT)
}

fn actions_of(d: &ParticleEffectDef) -> u32 {
    (d.actions.len() as u32).min(MAX_ACTIONS)
}

/// Writes the initial action states of a new effect
/// (`CParticleEffect::Compile`: the actions as loaded).
fn init_action_states(d: &ParticleEffectDef, first: u32, w: &mut Vec<ParticleWrite>) {
    for (a, x) in d.actions.iter().take(MAX_ACTIONS as usize).enumerate() {
        let state = match x.kind {
            PA_RESTORE => x.f[0],
            PA_EXPLOSION => x.f[3],
            _ => 0.0,
        };
        w.push(ParticleWrite {
            buffer: W_ACTIONSTATES,
            dword: first + a as u32 * 2,
            value: bits(state),
        });
        w.push(ParticleWrite {
            buffer: W_ACTIONSTATES,
            dword: first + a as u32 * 2 + 1,
            value: (x.flags >> 30) & 1,
        });
    }
}

/// What a new emitter starts with.
struct EmitterInit {
    def: u32,
    flags: u32,
    seed: u32,
    /// Its first particle slot.
    slot: u32,
    /// Its first action state.
    action_state: u32,
    player: u32,
    /// Its group item, or `NONE`.
    item: u32,
    elapsed: f32,
}

/// Writes emitter `e` as it starts.
fn init_emitter(e: u32, init: &EmitterInit, w: &mut Vec<ParticleWrite>) {
    let mut r = [0u32; EMITTER_DWORDS as usize];
    r[E_DEF as usize] = init.def;
    r[E_FLAGS as usize] = init.flags;
    r[E_ELAPSED as usize] = bits(init.elapsed);
    r[E_SEED as usize] = init.seed;
    r[E_SLOT as usize] = init.slot;
    r[E_ACTIONSTATE as usize] = init.action_state;
    r[E_PLAYER as usize] = init.player;
    r[E_ITEM as usize] = init.item;
    for k in [0, 5, 10, 15] {
        r[E_M as usize + k] = bits(1.0);
    }
    r[E_REGION as usize] = NONE;
    write_record(w, W_EMITTERS, e * EMITTER_DWORDS, r);
}

/// Adds the writes of a record: `values` from dword `first` of `buffer` on.
fn write_record(
    w: &mut Vec<ParticleWrite>,
    buffer: u32,
    first: u32,
    values: impl IntoIterator<Item = u32>,
) {
    w.extend((first..).zip(values).map(|(dword, value)| ParticleWrite {
        buffer,
        dword,
        value,
    }));
}

pub fn build_particle_tables(library: &ParticleLibrary) -> ParticleTables {
    let mut t = ParticleTables {
        defs: vec![0; library.effect_count() * DEF_DWORDS as usize],
        ..Default::default()
    };
    for i in 0..library.effect_count() {
        let d = library.effect_at(i);
        let first_action = (t.actions.len() / ACTION_VECS as usize) as u32;
        let r = &mut t.defs[i * DEF_DWORDS as usize..(i + 1) * DEF_DWORDS as usize];
        r[0] = d.flags;
        r[1] = max_of(d);
        r[2] = first_action;
        r[3] = actions_of(d);
        r[4] = bits(d.frame_size[0]);
        r[5] = bits(d.frame_size[1]);
        r[6] = d.frame_dim_x.max(1) as u32;
        r[7] = d.frame_count.max(1) as u32;
        r[8] = bits(d.frame_speed);
        r[9] = bits(d.time_limit);
        r[10] = bits(d.collide_one_minus_friction);
        r[11] = bits(d.collide_resilience);
        r[12] = bits(d.collide_sqr_cutoff);
        for k in 0..3 {
            r[13 + k] = bits(d.velocity_scale[k]);
            r[16 + k] = bits(d.ap_default_rotation[k]);
        }
        for x in d.actions.iter().take(MAX_ACTIONS as usize) {
            let x: &PAction = x;
            let mut v = [[0u32; 4]; ACTION_VECS as usize];
            v[0] = [x.kind, x.flags, x.u, 0];
            v[1] = [bits(x.f[0]), bits(x.f[1]), bits(x.f[2]), bits(x.f[3])];
            v[2] = [bits(x.f[4]), bits(x.f[5]), bits(x.f[6]), bits(x.f[7])];
            for k in 0..3 {
                v[3 + k] = [bits(x.vec[k].x), bits(x.vec[k].y), bits(x.vec[k].z), 0];
            }
            for k in 0..5 {
                pack_domain(&x.domain[k], &mut v[6 + k * 5..]);
            }
            t.actions.extend_from_slice(&v);
        }
    }
    t.noise_perm = particle_noise_permutation().to_vec();
    t.noise_grad = particle_noise_gradients()
        .iter()
        .map(|g| [g[0], g[1], g[2], 0.0])
        .collect();
    t
}

/// First-fit ranges of a growable array (emitters, particle slots, ...).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RangeAllocator {
    /// Sorted (first, count).
    free: Vec<(u32, u32)>,
    size: u32,
}

impl RangeAllocator {
    pub fn allocate(&mut self, count: u32) -> u32 {
        if count == 0 {
            return 0;
        }
        for i in 0..self.free.len() {
            let (first, n) = &mut self.free[i];
            if *n >= count {
                let at = *first;
                *first += count;
                *n -= count;
                if *n == 0 {
                    self.free.remove(i);
                }
                return at;
            }
        }
        let at = self.size;
        self.size = self.size.wrapping_add(count);
        at
    }

    pub fn free(&mut self, first: u32, count: u32) {
        if count == 0 {
            return;
        }
        let mut it = self.free.partition_point(|range| *range < (first, 0));
        self.free.insert(it, (first, count));
        // Merge with the neighbours.
        if it + 1 != self.free.len()
            && self.free[it].0.wrapping_add(self.free[it].1) == self.free[it + 1].0
        {
            self.free[it].1 = self.free[it].1.wrapping_add(self.free[it + 1].1);
            self.free.remove(it + 1);
        }
        if it != 0 && self.free[it - 1].0.wrapping_add(self.free[it - 1].1) == self.free[it].0 {
            self.free[it - 1].1 = self.free[it - 1].1.wrapping_add(self.free[it].1);
            self.free.remove(it);
            it -= 1;
        }
        let _ = it;
    }

    /// Returns the high-water mark.
    pub fn size(&self) -> u32 {
        self.size
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParticleAllocators {
    pub players: RangeAllocator,
    pub emitters: RangeAllocator,
    pub action_states: RangeAllocator,
    pub items: RangeAllocator,
    pub pools: RangeAllocator,
    pub slots: RangeAllocator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParticleWrite {
    pub buffer: u32,
    pub dword: u32,
    pub value: u32,
}

/// Something to draw: a run of particle slots with one effect's sprites (an
/// item's effect, or a pool of its child effects, all the same effect).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParticleDrawBatch {
    /// The effect definition.
    pub def: u32,
    pub slot_first: u32,
    pub slots: u32,
    /// The group item (0 for an effect).
    pub item: u32,
    /// 0 for the item's effect, 1 on-play children, 2 on-birth and 3 on-death.
    pub kind: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParticlePlayerLayout {
    pub player: u32,
    /// All of the player's emitters (consecutive).
    pub emitter_first: u32,
    pub emitter_count: u32,
    /// The first ones: the items' (or the effect's).
    pub main_emitters: u32,
    pub action_state_first: u32,
    pub action_state_count: u32,
    pub item_first: u32,
    pub item_count: u32,
    pub pool_first: u32,
    pub pool_count: u32,
    pub slot_first: u32,
    pub slot_count: u32,
    /// True if some of its effects collide with the level.
    pub collides: bool,
    pub batches: Vec<ParticleDrawBatch>,
}

impl Default for ParticlePlayerLayout {
    fn default() -> ParticlePlayerLayout {
        ParticlePlayerLayout {
            player: NONE,
            emitter_first: 0,
            emitter_count: 0,
            main_emitters: 0,
            action_state_first: 0,
            action_state_count: 0,
            item_first: 0,
            item_count: 0,
            pool_first: 0,
            pool_count: 0,
            slot_first: 0,
            slot_count: 0,
            collides: false,
            batches: Vec::new(),
        }
    }
}

/// Returns the child pools' size: how many children an item can have going at
/// once.
pub fn particle_pool_size(parent_max: u32, child_max: u32) -> u32 {
    // Children outlive their particles (on-death ones start as they die), so a pool
    // holds several per particle. The games' groups peak at about 4 per particle
    // (measured over every group).
    let mut n = parent_max.wrapping_mul(4).wrapping_add(16).clamp(16, 512);
    if let Some(per_child) = 65536u32.checked_div(child_max) {
        n = n.min(per_child.max(1));
    }
    n
}

/// A child pool of a group item: emitters of a child effect that its
/// particles start as they play, are born or die.
struct Pool {
    item: u32,
    /// 1 on play, 2 on birth and 3 on death.
    kind: u32,
    def: u32,
    count: u32,
}

/// What a player needs: a main emitter per item with an effect (or the
/// effect's one), and the items' child pools.
struct PlayerPlan<'a> {
    group: Option<&'a ParticleGroupDef>,
    /// Per item (or for the effect): its effect, if it has one.
    mains: Vec<Option<usize>>,
    pools: Vec<Pool>,
}

impl<'a> PlayerPlan<'a> {
    /// The plan for a group or effect by name, or `None` if there is no such
    /// group or effect.
    fn new(library: &'a ParticleLibrary, name: &str) -> Option<PlayerPlan<'a>> {
        if let Some(group) = library.find_group(name) {
            let group: &ParticleGroupDef = group;
            let mains: Vec<Option<usize>> = group
                .items
                .iter()
                .map(|item| library.find_effect_index(&item.effect))
                .collect();
            return Some(PlayerPlan {
                group: Some(group),
                pools: child_pools(library, group, &mains),
                mains,
            });
        }
        let effect = library.find_effect_index(name)?;
        Some(PlayerPlan {
            group: None,
            mains: vec![Some(effect)],
            pools: Vec::new(),
        })
    }

    /// Allocates what the plan needs, and returns the layout with no batches yet.
    fn allocate(
        &self,
        library: &ParticleLibrary,
        alloc: &mut ParticleAllocators,
    ) -> ParticlePlayerLayout {
        let mut out = ParticlePlayerLayout::default();
        let (mut main_count, mut slot_count, mut state_count) = (0u32, 0u32, 0u32);
        for &e in self.mains.iter().flatten() {
            let e = library.effect_at(e);
            main_count += 1;
            slot_count = slot_count.wrapping_add(max_of(e));
            state_count = state_count.wrapping_add(2 * actions_of(e));
            out.collides |= e.flags & ParticleEffectDef::COLLISION != 0;
        }
        let mut emitter_count = main_count;
        for p in &self.pools {
            let c = library.effect_at(p.def as usize);
            emitter_count = emitter_count.wrapping_add(p.count);
            slot_count = slot_count.wrapping_add(p.count.wrapping_mul(max_of(c)));
            state_count = state_count.wrapping_add(p.count.wrapping_mul(2 * actions_of(c)));
            out.collides |= c.flags & ParticleEffectDef::COLLISION != 0;
        }
        out.player = alloc.players.allocate(1);
        out.emitter_first = alloc.emitters.allocate(emitter_count);
        out.emitter_count = emitter_count;
        out.main_emitters = main_count;
        out.slot_first = alloc.slots.allocate(slot_count);
        out.slot_count = slot_count;
        out.action_state_first = alloc.action_states.allocate(state_count);
        out.action_state_count = state_count;
        out.item_count = self.group.map_or(0, |group| group.items.len() as u32);
        out.item_first = alloc.items.allocate(out.item_count);
        out.pool_count = self.pools.len() as u32;
        out.pool_first = alloc.pools.allocate(out.pool_count);
        out
    }
}

/// Returns the child pools of a group's items that have an effect (`mains`)
/// and a child effect for playing, birth or death.
fn child_pools(
    library: &ParticleLibrary,
    group: &ParticleGroupDef,
    mains: &[Option<usize>],
) -> Vec<Pool> {
    let mut pools = Vec::new();
    for ((i, it), main) in group.items.iter().enumerate().zip(mains) {
        let Some(e) = *main else { continue };
        let parent_max = max_of(library.effect_at(e));
        for (flag, child, kind) in [
            (ParticleGroupItem::ON_PLAY_CHILD, &it.on_play_child, 1),
            (ParticleGroupItem::ON_BIRTH_CHILD, &it.on_birth_child, 2),
            (ParticleGroupItem::ON_DEAD_CHILD, &it.on_dead_child, 3),
        ] {
            if it.flags & flag == 0 || child.is_empty() {
                continue;
            }
            if let Some(c) = library.find_effect_index(child) {
                pools.push(Pool {
                    item: i as u32,
                    kind,
                    def: c as u32,
                    count: particle_pool_size(parent_max, max_of(library.effect_at(c))),
                });
            }
        }
    }
    pools
}

/// Where the next emitter, particle slot and action state of a player go as
/// its emitters are written.
struct EmitterCursor {
    emitter: u32,
    slot: u32,
    state: u32,
}

impl EmitterCursor {
    /// Moves past an emitter of `def`.
    fn advance(&mut self, def: &ParticleEffectDef) {
        self.emitter += 1;
        self.slot = self.slot.wrapping_add(max_of(def));
        self.state = self.state.wrapping_add(2 * actions_of(def));
    }
}

/// Writes the main emitters, with their action states and draw batches, and
/// returns each item's emitter (`NONE` for an item without an effect).
fn write_main_emitters(
    library: &ParticleLibrary,
    plan: &PlayerPlan,
    seed: u32,
    out: &mut ParticlePlayerLayout,
    at: &mut EmitterCursor,
    w: &mut Vec<ParticleWrite>,
) -> Vec<u32> {
    let in_group = plan.group.is_some();
    let mut item_emitter = vec![NONE; plan.mains.len()];
    for (i, main) in plan.mains.iter().enumerate() {
        let Some(def) = *main else { continue };
        let d = library.effect_at(def);
        let init = EmitterInit {
            def: def as u32,
            flags: EF_INUSE | EF_DIRTY,
            seed: if in_group {
                particle_item_seed(seed, i as u32)
            } else {
                seed
            },
            slot: at.slot,
            action_state: at.state,
            player: out.player,
            item: if in_group {
                out.item_first + i as u32
            } else {
                NONE
            },
            elapsed: if d.flags & ParticleEffectDef::TIME_LIMIT != 0 {
                d.time_limit
            } else {
                0.0
            },
        };
        init_emitter(at.emitter, &init, w);
        init_action_states(d, at.state, w);
        out.batches.push(ParticleDrawBatch {
            def: def as u32,
            slot_first: at.slot,
            slots: max_of(d),
            item: i as u32,
            kind: 0,
        });
        item_emitter[i] = at.emitter;
        at.advance(d);
    }
    item_emitter
}

/// Writes the child pools, each with its emitters and draw batch, and returns
/// each item's pools for playing, birth and death (`NONE` where it has none).
fn write_pools(
    library: &ParticleLibrary,
    plan: &PlayerPlan,
    out: &mut ParticlePlayerLayout,
    at: &mut EmitterCursor,
    w: &mut Vec<ParticleWrite>,
) -> Vec<[u32; 3]> {
    let mut item_pools = vec![[NONE; 3]; plan.mains.len()];
    for (pool_index, pool) in (out.pool_first..).zip(&plan.pools) {
        let c = library.effect_at(pool.def as usize);
        let record = [
            at.emitter,
            pool.count,
            pool.def,
            pool.kind,
            out.item_first + pool.item,
            0,
            0,
            0,
        ];
        write_record(w, W_POOLS, pool_index * POOL_DWORDS, record);
        item_pools[pool.item as usize][pool.kind as usize - 1] = pool_index;
        out.batches.push(ParticleDrawBatch {
            def: pool.def,
            slot_first: at.slot,
            slots: pool.count.wrapping_mul(max_of(c)),
            item: pool.item,
            kind: pool.kind,
        });
        for _ in 0..pool.count {
            let init = EmitterInit {
                def: pool.def,
                flags: EF_CHILD,
                seed: 0,
                slot: at.slot,
                action_state: at.state,
                player: out.player,
                item: NONE,
                elapsed: 0.0,
            };
            init_emitter(at.emitter, &init, w);
            at.advance(c);
        }
    }
    item_pools
}

/// Writes a group's items: each one's emitter, flags, times and pools.
fn write_items(
    group: &ParticleGroupDef,
    item_emitter: &[u32],
    item_pools: &[[u32; 3]],
    out: &ParticlePlayerLayout,
    w: &mut Vec<ParticleWrite>,
) {
    for (i, it) in group.items.iter().enumerate() {
        let mut r = [0u32; ITEM_DWORDS as usize];
        let [on_play, on_birth, on_death] = item_pools[i];
        r[..8].copy_from_slice(&[
            item_emitter[i],
            it.flags,
            bits(it.time0),
            bits(it.time1),
            on_play,
            on_birth,
            on_death,
            out.player,
        ]);
        write_record(w, W_ITEMS, (out.item_first + i as u32) * ITEM_DWORDS, r);
    }
}

/// Writes the player's own record: whether it plays a group, its items, its
/// time and time limit, and the effect's emitter if it plays one.
fn write_player(
    group: Option<&ParticleGroupDef>,
    out: &ParticlePlayerLayout,
    w: &mut Vec<ParticleWrite>,
) {
    let mut r = [0u32; PLAYER_DWORDS as usize];
    r[..8].copy_from_slice(&[
        u32::from(group.is_some()),
        0,
        out.item_first,
        out.item_count,
        bits(0.0),
        bits(group.map_or(0.0, |group| group.time_limit)),
        if group.is_some() {
            NONE
        } else {
            out.emitter_first
        },
        NONE,
    ]);
    write_record(w, W_PLAYERS, out.player * PLAYER_DWORDS, r);
}

/// Allocates a player for an effect or group (by name), and adds the writes
/// that set up its records. Returns nothing if there's no such effect or group.
pub fn build_particle_player(
    library: &ParticleLibrary,
    name: &str,
    seed: u32,
    alloc: &mut ParticleAllocators,
    w: &mut Vec<ParticleWrite>,
) -> Option<ParticlePlayerLayout> {
    let plan = PlayerPlan::new(library, name)?;
    let mut out = plan.allocate(library, alloc);
    let mut at = EmitterCursor {
        emitter: out.emitter_first,
        slot: out.slot_first,
        state: out.action_state_first,
    };
    let item_emitter = write_main_emitters(library, &plan, seed, &mut out, &mut at, w);
    let item_pools = write_pools(library, &plan, &mut out, &mut at, w);
    if let Some(group) = plan.group {
        write_items(group, &item_emitter, &item_pools, &out, w);
    }
    write_player(plan.group, &out, w);
    Some(out)
}

pub fn free_particle_player(alloc: &mut ParticleAllocators, l: &ParticlePlayerLayout) {
    if l.player == NONE {
        return;
    }
    alloc.players.free(l.player, 1);
    alloc.emitters.free(l.emitter_first, l.emitter_count);
    alloc.slots.free(l.slot_first, l.slot_count);
    alloc
        .action_states
        .free(l.action_state_first, l.action_state_count);
    alloc.items.free(l.item_first, l.item_count);
    alloc.pools.free(l.pool_first, l.pool_count);
}

/// Packs a command for `PlayerCS`: 6 x uint4 (player, ops, ms, 0), the matrix
/// rows i, j, k and c, and the velocity.
pub fn pack_particle_command(
    player: u32,
    ops: u32,
    ms: u32,
    m: &[f32; 16],
    v: PVec,
    out: &mut Vec<[u32; 4]>,
) {
    out.push([player, ops, ms, 0]);
    for r in 0..4 {
        out.push([bits(m[r * 4]), bits(m[r * 4 + 1]), bits(m[r * 4 + 2]), 0]);
    }
    out.push([bits(v.x), bits(v.y), bits(v.z), 0]);
}

/// The level's static triangles around a player, for effects that collide
/// (`RayPick`).
#[derive(Clone, Debug, PartialEq)]
pub struct ParticleCollisionRegion {
    pub min_x: f32,
    pub min_z: f32,
    pub cell_size: f32,
    pub dim_x: u32,
    pub dim_z: u32,
    /// X-Ray metres, in the level's winding.
    pub triangles: Vec<[f32; 9]>,
}

impl Default for ParticleCollisionRegion {
    fn default() -> ParticleCollisionRegion {
        ParticleCollisionRegion {
            min_x: 0.0,
            min_z: 0.0,
            cell_size: 2.0,
            dim_x: 0,
            dim_z: 0,
            triangles: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParticleCollisionTables {
    /// 8 per region.
    pub regions: Vec<u32>,
    /// First, and count.
    pub cells: Vec<[u32; 2]>,
    pub cell_tris: Vec<u32>,
    /// 3 per triangle.
    pub tris: Vec<[f32; 4]>,
}

/// `std::min` of three: the first of the lowest.
fn min3(a: f32, b: f32, c: f32) -> f32 {
    let mut m = a;
    if b < m {
        m = b;
    }
    if c < m {
        m = c;
    }
    m
}

/// `std::max` of three: the first of the highest.
fn max3(a: f32, b: f32, c: f32) -> f32 {
    let mut m = a;
    if m < b {
        m = b;
    }
    if m < c {
        m = c;
    }
    m
}

pub fn append_collision_region(
    region: &ParticleCollisionRegion,
    out: &mut ParticleCollisionTables,
) {
    let cell_first = out.cells.len() as u32;
    let tri_first = (out.tris.len() / 3) as u32;
    let mut cells: Vec<Vec<u32>> = vec![Vec::new(); region.dim_x as usize * region.dim_z as usize];
    for (t, v) in region.triangles.iter().enumerate() {
        out.tris.push([v[0], v[1], v[2], 0.0]);
        out.tris.push([v[3], v[4], v[5], 0.0]);
        out.tris.push([v[6], v[7], v[8], 0.0]);
        let (x0, x1) = (min3(v[0], v[3], v[6]), max3(v[0], v[3], v[6]));
        let (z0, z1) = (min3(v[2], v[5], v[8]), max3(v[2], v[5], v[8]));
        let cx0 = f32_to_i32(((x0 - region.min_x) / region.cell_size).floor()).max(0);
        let cx1 = f32_to_i32(((x1 - region.min_x) / region.cell_size).floor())
            .min(region.dim_x as i32 - 1);
        let cz0 = f32_to_i32(((z0 - region.min_z) / region.cell_size).floor()).max(0);
        let cz1 = f32_to_i32(((z1 - region.min_z) / region.cell_size).floor())
            .min(region.dim_z as i32 - 1);
        for z in cz0..=cz1 {
            for x in cx0..=cx1 {
                cells[z as usize * region.dim_x as usize + x as usize].push(tri_first + t as u32);
            }
        }
    }
    for c in &cells {
        out.cells.push([out.cell_tris.len() as u32, c.len() as u32]);
        out.cell_tris.extend_from_slice(c);
    }
    out.regions.extend_from_slice(&[
        bits(region.min_x),
        bits(region.min_z),
        bits(region.cell_size),
        region.dim_x,
        region.dim_z,
        cell_first,
        0,
        0,
    ]);
}

/// The shader's `RayPick` on the CPU (for the CPU simulation), over every
/// triangle of the region. Returns the nearest hit's distance and the
/// triangle's normal.
pub fn region_ray_pick(
    region: &ParticleCollisionRegion,
    s: PVec,
    d: PVec,
    range: f32,
) -> Option<(f32, PVec)> {
    let sub = |a: PVec, b: PVec| PVec::new(a.x - b.x, a.y - b.y, a.z - b.z);
    let cross = |a: PVec, b: PVec| {
        PVec::new(
            a.y * b.z - a.z * b.y,
            a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x,
        )
    };
    let dot = |a: PVec, b: PVec| a.x * b.x + a.y * b.y + a.z * b.z;
    let mut found: Option<[PVec; 3]> = None;
    let mut hit = range;
    for t in &region.triangles {
        let (p0, p1, p2) = (
            PVec::new(t[0], t[1], t[2]),
            PVec::new(t[3], t[4], t[5]),
            PVec::new(t[6], t[7], t[8]),
        );
        // CDB's `ray_collider::_tri` with `OPT_CULL`.
        let (e1, e2) = (sub(p1, p0), sub(p2, p0));
        let pv = cross(d, e2);
        let det = dot(e1, pv);
        if det < 0.000_010_0 {
            continue;
        }
        let tv = sub(s, p0);
        let u = dot(tv, pv);
        if u < 0.0 || u > det {
            continue;
        }
        let qv = cross(tv, e1);
        let v = dot(d, qv);
        if v < 0.0 || u + v > det {
            continue;
        }
        let r = dot(e2, qv) * (1.0 / det);
        if r <= 0.0
            || r > hit
            || (found.is_some() && r.partial_cmp(&hit).is_none_or(Ordering::is_ge))
        {
            continue;
        }
        hit = r;
        found = Some([p0, p1, p2]);
    }
    let [h0, h1, h2] = found?;
    let mut c = cross(sub(h1, h0), sub(h2, h1)); // mknormal
    let m = dot(c, c);
    if m > 1.175_494_4e-38 {
        let k = (1.0 / m).sqrt();
        c = PVec::new(c.x * k, c.y * k, c.z * k);
    }
    Some((hit, c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        let mut ranges = RangeAllocator::default();
        assert_eq!(
            (
                ranges.allocate(4),
                ranges.allocate(2),
                ranges.allocate(0),
                ranges.allocate(3)
            ),
            (0, 4, 0, 6)
        );
        assert_eq!(ranges.size(), 9);
        // Freed ranges are used again, first fit, and neighbours join up.
        ranges.free(0, 4);
        assert_eq!(
            (ranges.allocate(5), ranges.allocate(3), ranges.allocate(1)),
            (9, 0, 3)
        );
        ranges.free(4, 2);
        ranges.free(6, 3);
        ranges.free(0, 3);
        ranges.free(3, 1);
        assert_eq!(ranges.free, [(0, 9)]);
        assert_eq!((ranges.allocate(9), ranges.size()), (0, 14));
    }

    #[test]
    fn pools_and_commands() {
        assert_eq!(
            (
                particle_pool_size(0, 0),
                particle_pool_size(10, 100),
                particle_pool_size(1000, 1),
                particle_pool_size(100, 16384),
                particle_pool_size(5, 70000)
            ),
            (16, 56, 512, 4, 1)
        );
        let mut m = [0.0f32; 16];
        m[0] = 1.0;
        m[13] = 2.5;
        let mut out = Vec::new();
        pack_particle_command(
            3,
            CMD_PLAY | CMD_ON_FRAME,
            33,
            &m,
            PVec::new(0.0, -1.0, 0.0),
            &mut out,
        );
        assert_eq!(out.len(), 6);
        assert_eq!(
            (out[0], out[1][0], out[4][1], out[5][1]),
            (
                [3, 24, 33, 0],
                1.0f32.to_bits(),
                2.5f32.to_bits(),
                (-1.0f32).to_bits()
            )
        );
    }

    #[test]
    fn collision() {
        // Two triangles facing up: one at height 0 over the first cell, and one at
        // height 1 over two.
        let region = ParticleCollisionRegion {
            dim_x: 2,
            dim_z: 1,
            triangles: vec![
                [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0, 1.0, 1.5, 3.0, 1.0, 0.0],
            ],
            ..Default::default()
        };
        let mut tables = ParticleCollisionTables::default();
        append_collision_region(&region, &mut tables);
        assert_eq!(
            (
                tables.tris.len(),
                tables.cells.as_slice(),
                tables.cell_tris.as_slice()
            ),
            (6, &[[0, 2], [2, 1]][..], &[0, 1, 1][..])
        );
        assert_eq!(tables.regions, [0, 0, 2.0f32.to_bits(), 2, 1, 0, 0, 0]);
        // Straight down from above both, the higher one is hit first, and under it, the
        // lower.
        let down = PVec::new(0.0, -1.0, 0.0);
        let (distance, normal) =
            region_ray_pick(&region, PVec::new(0.25, 3.0, 0.25), down, 10.0).unwrap();
        assert!(
            (distance - 2.0).abs() < 1e-5
                && normal.x == 0.0
                && (normal.y - 1.0).abs() < 1e-5
                && normal.z == 0.0
        );
        assert_eq!(
            region_ray_pick(&region, PVec::new(0.25, 0.5, 0.25), down, 10.0),
            Some((0.5, PVec::new(0.0, 1.0, 0.0)))
        );
        // Out of range, off to the side, and from below (the back of a triangle is not
        // hit).
        assert_eq!(
            region_ray_pick(&region, PVec::new(0.25, 3.0, 0.25), down, 1.0),
            None
        );
        assert_eq!(
            region_ray_pick(&region, PVec::new(5.0, 3.0, 0.25), down, 10.0),
            None
        );
        assert_eq!(
            region_ray_pick(
                &region,
                PVec::new(0.25, -1.0, 0.25),
                PVec::new(0.0, 1.0, 0.0),
                10.0
            ),
            None
        );
    }
}
