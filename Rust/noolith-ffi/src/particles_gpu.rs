//! The graphics card's particle players through the C interface: the
//! bookkeeping of `FNoolithGpuParticles` (its `FImpl` in
//! Source/NoolithGpu/Private/NoolithGpuParticles.cpp) over
//! `noolith_data::particles_gpu`'s records.
//!
//! The front end keeps the buffers and runs the shaders. This part says what
//! goes into them each frame (tables, writes, commands and which emitters run)
//! and how big they are. X-Ray space.

use crate::particles::{NoolithParticleLibrary, NoolithParticleRegion};
use crate::{NoolithStr, guard};
use noolith_data::particles::{PVec, ParticleLibrary};
use noolith_data::particles_gpu::{
    CMD_ON_FRAME, CMD_STOP, CMD_STOP_DEFERRED, CMD_UPDATE_PARENT, E_REGION, EMITTER_DWORDS, NONE,
    ParticleAllocators, ParticleCollisionRegion, ParticleCollisionTables, ParticlePlayerLayout,
    ParticleWrite, W_EMITTERS, append_collision_region, build_particle_player,
    build_particle_tables, free_particle_player, pack_particle_command,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::sync::Arc;

#[derive(Default)]
struct Command {
    ops: u32,
    ms: u32,
    m: [f32; 16],
    velocity: [f32; 3],
}

/// What a flush hands out, kept until the next flush.
#[derive(Default)]
struct FrameStore {
    defs: Vec<u32>,
    actions: Vec<[u32; 4]>,
    noise_perm: Vec<i32>,
    noise_grad: Vec<[f32; 4]>,
    regions: Vec<u32>,
    cells: Vec<[u32; 2]>,
    cell_tris: Vec<u32>,
    tris: Vec<[f32; 4]>,
    players: Vec<u32>,
    effects: Vec<u32>,
    children: Vec<u32>,
    commands: Vec<[u32; 4]>,
    writes: Vec<[u32; 4]>,
}

#[derive(Default)]
struct State {
    library: Option<Arc<ParticleLibrary>>,
    library_dirty: bool,
    alloc: ParticleAllocators,
    writes: Vec<[u32; 4]>,
    commands: BTreeMap<u32, Command>,
    command_order: Vec<u32>,
    /// In the order they were made.
    live: Vec<ParticlePlayerLayout>,
    /// In the order they were set.
    regions: Vec<(u32, ParticleCollisionRegion)>,
    regions_dirty: bool,
    created: BTreeMap<u32, u64>,
    fresh: Vec<u32>,
    frame: u64,
    /// The draw batches of the last player made.
    batches: Vec<NoolithGpuParticleBatch>,
    out: FrameStore,
}

impl State {
    fn add_writes(&mut self, writes: &[ParticleWrite]) {
        self.writes
            .extend(writes.iter().map(|w| [w.buffer, w.dword, w.value, 0]));
    }

    fn layout(&self, player: u32) -> Option<&ParticlePlayerLayout> {
        self.live.iter().find(|l| l.player == player)
    }
}

/// The graphics card's particle players of a level.
pub struct NoolithGpuParticles {
    state: RefCell<State>,
}

/// A run of particle slots drawn with one effect's sprites.
#[repr(C)]
pub struct NoolithGpuParticleBatch {
    /// The effect's index in the library.
    pub def: u32,
    pub slot_first: u32,
    pub slots: u32,
    /// Its group item (0 for an effect).
    pub item: u32,
    /// 0 for the item's effect, 1 for on-play children, 2 for on-birth and 3 for
    /// on-death.
    pub kind: u32,
}

/// A player made: where its records are, and what to draw.
#[repr(C)]
pub struct NoolithGpuParticlePlayer {
    pub player: u32,
    pub emitter_first: u32,
    pub emitter_count: u32,
    /// The first emitters: the items' (or the effect's).
    pub main_emitters: u32,
    pub slot_first: u32,
    pub slot_count: u32,
    /// True if some of its effects collide with the level, so it wants a region.
    pub collides: bool,
    /// They live in the handle until the handle's next call that makes a player.
    pub batches: *const NoolithGpuParticleBatch,
    pub batch_count: usize,
}

/// What to run this frame. The lists live in the handle until its next flush. A
/// table that hasn't changed since the last flush is empty (`has_tables` or
/// `has_regions` is false).
#[repr(C)]
pub struct NoolithGpuParticleFrame {
    /// This frame's number. Players made in it or after aren't reported yet.
    pub frame: u64,
    pub force_render: bool,
    /// The library's tables, when it changed.
    pub has_tables: bool,
    pub defs: *const u32,
    pub def_count: usize,
    /// Four dwords each.
    pub actions: *const u32,
    pub action_count: usize,
    pub noise_perm: *const i32,
    pub noise_perm_count: usize,
    /// Four floats each.
    pub noise_grad: *const f32,
    pub noise_grad_count: usize,
    /// The collision regions, when they changed.
    pub has_regions: bool,
    pub regions: *const u32,
    pub region_count: usize,
    /// Two dwords each: first and count.
    pub cells: *const u32,
    pub cell_count: usize,
    pub cell_tris: *const u32,
    pub cell_tri_count: usize,
    /// Four floats each, three to a triangle.
    pub tris: *const f32,
    pub tri_count: usize,
    /// The players to run, with their main and child emitters.
    pub players: *const u32,
    pub player_count: usize,
    pub effects: *const u32,
    pub effect_count: usize,
    pub children: *const u32,
    pub child_count: usize,
    /// `PlayerCS`'s commands: four dwords each, six to a player.
    pub commands: *const u32,
    pub command_count: usize,
    /// `WriteCS`'s writes: buffer (`NOOLITH_GPU_W_*`), dword, value and 0, one to a
    /// dword.
    pub writes: *const u32,
    pub write_count: usize,
    /// How big the buffers have to be, in records.
    pub emitters: u32,
    pub action_states: u32,
    pub slots: u32,
    pub player_records: u32,
    pub items: u32,
    pub pools: u32,
}

fn list<T>(v: &[T]) -> (*const T, usize) {
    (
        if v.is_empty() {
            std::ptr::null()
        } else {
            v.as_ptr()
        },
        v.len(),
    )
}

unsafe fn gpu<'a>(handle: *const NoolithGpuParticles) -> Result<&'a NoolithGpuParticles, String> {
    // SAFETY: the callers pass null or a live handle, as noolith.h asks.
    unsafe {
        handle
            .as_ref()
            .ok_or_else(|| "no GPU particles".to_string())
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn noolith_gpu_particles_new() -> *mut NoolithGpuParticles {
    Box::into_raw(Box::new(NoolithGpuParticles {
        state: RefCell::new(State {
            frame: 1,
            ..State::default()
        }),
    }))
}

/// # Safety
/// `gpu` is null or a handle from `noolith_gpu_particles_new`, not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_gpu_particles_free(handle: *mut NoolithGpuParticles) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !handle.is_null() {
            drop(Box::from_raw(handle));
        }
    }
}

/// Sets the library its players play, and keeps it. Its tables go up with the
/// next flush when it has changed.
///
/// # Safety
/// `gpu` is a live handle; `library` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_gpu_particles_set_library(
    handle: *const NoolithGpuParticles,
    library: *const NoolithParticleLibrary,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            let mut s = gpu(handle)?.state.borrow_mut();
            let new = library.as_ref().map(|l| Arc::clone(&l.library));
            let same = match (&s.library, &new) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            if !same {
                s.library = new;
                s.library_dirty = true;
            }
            Ok(())
        })
    }
}

/// Makes a player for an effect or a group: its records' ranges and the writes
/// that set them up, which go with the next flush. Returns false, with the
/// reason, if there is no library or no such effect or group.
///
/// # Safety
/// `gpu` is a live handle; `name` as [`NoolithStr::bytes`]; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_gpu_particles_create_player(
    handle: *const NoolithGpuParticles,
    name: NoolithStr,
    seed: u32,
    out: *mut NoolithGpuParticlePlayer,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let mut s = gpu(handle)?.state.borrow_mut();
            let out = out.as_mut().ok_or("nowhere to put the player")?;
            let library = s.library.clone().ok_or("no particle library")?;
            let name = name.game();
            let mut writes = Vec::new();
            let layout = build_particle_player(&library, &name, seed, &mut s.alloc, &mut writes)
                .ok_or_else(|| format!("no particle effect or group {name}"))?;
            s.add_writes(&writes);
            let frame = s.frame;
            s.created.insert(layout.player, frame);
            s.fresh.push(layout.player);
            s.batches = layout
                .batches
                .iter()
                .map(|b| NoolithGpuParticleBatch {
                    def: b.def,
                    slot_first: b.slot_first,
                    slots: b.slots,
                    item: b.item,
                    kind: b.kind,
                })
                .collect();
            let (batches, batch_count) = list(&s.batches);
            *out = NoolithGpuParticlePlayer {
                player: layout.player,
                emitter_first: layout.emitter_first,
                emitter_count: layout.emitter_count,
                main_emitters: layout.main_emitters,
                slot_first: layout.slot_first,
                slot_count: layout.slot_count,
                collides: layout.collides,
                batches,
                batch_count,
            };
            s.live.push(layout);
            Ok(true)
        })
    }
}

/// Lets go of a player, with its commands and region. Its ranges go back, and a
/// new player that gets them writes all its records afresh.
///
/// # Safety
/// `gpu` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_gpu_particles_destroy_player(
    handle: *const NoolithGpuParticles,
    player: u32,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            let Some(h) = handle.as_ref() else {
                return Ok(());
            };
            let mut s = h.state.borrow_mut();
            let Some(at) = s
                .live
                .iter()
                .position(|l| l.player == player)
                .filter(|_| player != NONE)
            else {
                return Ok(());
            };
            s.commands.remove(&player);
            s.command_order.retain(|&p| p != player);
            s.fresh.retain(|&p| p != player);
            let before = s.regions.len();
            s.regions.retain(|(p, _)| *p != player);
            if s.regions.len() != before {
                s.regions_dirty = true;
            }
            let layout = s.live.remove(at);
            s.created.remove(&player);
            free_particle_player(&mut s.alloc, &layout);
            Ok(())
        })
    }
}

/// Queues a command for a player this frame, as `NOOLITH_GPU_CMD_*` bits merged
/// with the frame's others: ms with `ON_FRAME`, and the X-Ray matrix and
/// velocity with `UPDATE_PARENT`.
///
/// # Safety
/// `gpu` is a live handle; `matrix` is sixteen readable floats or null;
/// `velocity` is three or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_gpu_particles_command(
    handle: *const NoolithGpuParticles,
    player: u32,
    ops: u32,
    ms: u32,
    matrix: *const f32,
    velocity: *const f32,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            let mut s = gpu(handle)?.state.borrow_mut();
            let s = &mut *s;
            let c = match s.commands.entry(player) {
                Entry::Occupied(c) => c.into_mut(),
                Entry::Vacant(c) => {
                    s.command_order.push(player);
                    c.insert(Command::default())
                }
            };
            c.ops |= ops;
            if ops & CMD_ON_FRAME != 0 {
                c.ms = ms;
            }
            if ops & CMD_UPDATE_PARENT != 0 {
                if !matrix.is_null() {
                    c.m.copy_from_slice(std::slice::from_raw_parts(matrix, 16));
                }
                c.velocity = if velocity.is_null() {
                    [0.0; 3]
                } else {
                    [*velocity, *velocity.add(1), *velocity.add(2)]
                };
            }
            if ops & CMD_STOP != 0 {
                c.ops = (c.ops & !CMD_STOP_DEFERRED) | (ops & CMD_STOP_DEFERRED);
            }
            Ok(())
        })
    }
}

/// Sets the level around a player that collides, copied. Null takes it away.
///
/// # Safety
/// `gpu` is a live handle; `region` is null or as
/// `noolith_particle_player_set_region`'s.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_gpu_particles_set_region(
    handle: *const NoolithGpuParticles,
    player: u32,
    region: *const NoolithParticleRegion,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            let mut s = gpu(handle)?.state.borrow_mut();
            match region.as_ref() {
                Some(r) => {
                    let floats = if r.triangles.is_null() {
                        &[][..]
                    } else {
                        std::slice::from_raw_parts(r.triangles, r.triangle_count * 9)
                    };
                    let region = ParticleCollisionRegion {
                        min_x: r.min_x,
                        min_z: r.min_z,
                        cell_size: r.cell_size,
                        dim_x: r.dim_x,
                        dim_z: r.dim_z,
                        triangles: floats.as_chunks::<9>().0.to_vec(),
                    };
                    match s.regions.iter_mut().find(|(p, _)| *p == player) {
                        Some(entry) => entry.1 = region,
                        None => s.regions.push((player, region)),
                    }
                }
                None => s.regions.retain(|(p, _)| *p != player),
            }
            s.regions_dirty = true;
            Ok(())
        })
    }
}

/// Returns the frame a player was made in (0 if there is no such player). The
/// graphics card's report of whether it is playing counts only from a later
/// frame.
///
/// # Safety
/// `gpu` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_gpu_particles_created_frame(
    handle: *const NoolithGpuParticles,
    player: u32,
) -> u64 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            Ok(handle
                .as_ref()
                .and_then(|h| h.state.borrow().created.get(&player).copied())
                .unwrap_or(0))
        })
    }
}

/// Returns the most particle slots in use so far, the size of the render
/// target's rows.
///
/// # Safety
/// `gpu` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_gpu_particles_slot_count(
    handle: *const NoolithGpuParticles,
) -> u32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            Ok(handle
                .as_ref()
                .map_or(0, |h| h.state.borrow().alloc.slots.size()))
        })
    }
}

/// Gives this frame's work (`FNoolithGpuParticles::Flush`): the tables that
/// changed, the players to run with their emitters, the commands, the writes
/// (the last to each dword) and the buffers' sizes. `force_render` runs every
/// live player's emitters. Returns false when there is nothing to run, only the
/// report to read back.
///
/// # Safety
/// `gpu` is a live handle; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_gpu_particles_flush(
    handle: *const NoolithGpuParticles,
    force_render: bool,
    out: *mut NoolithGpuParticleFrame,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let mut guard_state = gpu(handle)?.state.borrow_mut();
            let s = &mut *guard_state;
            let out = out.as_mut().ok_or("nowhere to put the frame")?;
            let frame = s.frame;
            s.frame += 1;
            let mut f = FrameStore::default();
            let mut has_tables = false;
            if s.library_dirty
                && let Some(library) = &s.library
            {
                s.library_dirty = false;
                has_tables = true;
                let t = build_particle_tables(library);
                f.defs = t.defs;
                f.actions = t.actions;
                f.noise_perm = t.noise_perm;
                f.noise_grad = t.noise_grad;
            }
            let has_regions = s.regions_dirty;
            if s.regions_dirty {
                s.regions_dirty = false;
                let mut t = ParticleCollisionTables::default();
                for (index, (player, region)) in s.regions.iter().enumerate() {
                    append_collision_region(region, &mut t);
                    if let Some(l) = s.live.iter().find(|l| l.player == *player) {
                        for e in 0..l.main_emitters {
                            s.writes.push([
                                W_EMITTERS,
                                (l.emitter_first + e) * EMITTER_DWORDS + E_REGION,
                                index as u32,
                                0,
                            ]);
                        }
                    }
                }
                // Players that lost theirs.
                for l in &s.live {
                    if l.collides && !s.regions.iter().any(|(p, _)| *p == l.player) {
                        for e in 0..l.main_emitters {
                            s.writes.push([
                                W_EMITTERS,
                                (l.emitter_first + e) * EMITTER_DWORDS + E_REGION,
                                NONE,
                                0,
                            ]);
                        }
                    }
                }
                f.regions = t.regions;
                f.cells = t.cells;
                f.cell_tris = t.cell_tris;
                f.tris = t.tris;
            }
            let mut packed = Vec::new();
            let run = |player: u32, f: &mut FrameStore, s: &State| {
                if let Some(l) = s.layout(player) {
                    f.players.push(player);
                    for e in 0..l.emitter_count {
                        if e < l.main_emitters {
                            &mut f.effects
                        } else {
                            &mut f.children
                        }
                        .push(l.emitter_first + e);
                    }
                }
            };
            let order = std::mem::take(&mut s.command_order);
            for &player in &order {
                let c = &s.commands[&player];
                pack_particle_command(
                    player,
                    c.ops,
                    c.ms,
                    &c.m,
                    PVec::new(c.velocity[0], c.velocity[1], c.velocity[2]),
                    &mut packed,
                );
                run(player, &mut f, s);
                s.fresh.retain(|&p| p != player);
            }
            for player in std::mem::take(&mut s.fresh) {
                run(player, &mut f, s);
            }
            if force_render {
                f.effects.clear();
                f.children.clear();
                for l in &s.live {
                    for e in 0..l.emitter_count {
                        if e < l.main_emitters {
                            &mut f.effects
                        } else {
                            &mut f.children
                        }
                        .push(l.emitter_first + e);
                    }
                }
            }
            f.commands = packed;
            // One write to a dword, as `WriteCS` runs them in parallel: the last one
            // counts.
            let mut last = std::collections::HashMap::with_capacity(s.writes.len());
            for (i, w) in s.writes.iter().enumerate() {
                last.insert((u64::from(w[0]) << 32) | u64::from(w[1]), i);
            }
            f.writes = s
                .writes
                .iter()
                .enumerate()
                .filter(|(i, w)| last[&((u64::from(w[0]) << 32) | u64::from(w[1]))] == *i)
                .map(|(_, w)| *w)
                .collect();
            s.writes.clear();
            s.commands.clear();
            s.out = f;
            let o = &s.out;
            let (defs, def_count) = list(&o.defs);
            let (actions, action_count) = list(&o.actions);
            let (noise_perm, noise_perm_count) = list(&o.noise_perm);
            let (noise_grad, noise_grad_count) = list(&o.noise_grad);
            let (regions, region_count) = list(&o.regions);
            let (cells, cell_count) = list(&o.cells);
            let (cell_tris, cell_tri_count) = list(&o.cell_tris);
            let (tris, tri_count) = list(&o.tris);
            let (players, player_count) = list(&o.players);
            let (effects, effect_count) = list(&o.effects);
            let (children, child_count) = list(&o.children);
            let (commands, command_count) = list(&o.commands);
            let (writes, write_count) = list(&o.writes);
            *out = NoolithGpuParticleFrame {
                frame,
                force_render,
                has_tables,
                defs,
                def_count,
                actions: actions.cast(),
                action_count,
                noise_perm,
                noise_perm_count,
                noise_grad: noise_grad.cast(),
                noise_grad_count,
                has_regions,
                regions,
                region_count,
                cells: cells.cast(),
                cell_count,
                cell_tris,
                cell_tri_count,
                tris: tris.cast(),
                tri_count,
                players,
                player_count,
                effects,
                effect_count,
                children,
                child_count,
                commands: commands.cast(),
                command_count,
                writes: writes.cast(),
                write_count,
                emitters: s.alloc.emitters.size(),
                action_states: s.alloc.action_states.size(),
                slots: s.alloc.slots.size(),
                player_records: s.alloc.players.size(),
                items: s.alloc.items.size(),
                pools: s.alloc.pools.size(),
            };
            Ok(has_tables || !o.writes.is_empty() || !o.commands.is_empty() || force_render)
        })
    }
}
