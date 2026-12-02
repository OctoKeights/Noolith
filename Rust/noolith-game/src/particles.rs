//! Particle effects: sprite vertex expansion, material selection, script
//! handle tracking, and GPU simulation frame bookkeeping. The plain-Rust port
//! of `ANoolithParticles` and `UNoolithParticleSubsystem`
//! (`NoolithParticles.cpp`), `FNoolithGpuParticles` (`NoolithGpuParticles.cpp`),
//! and the particle half of `FNoolithScriptEffects`
//! (`NoolithScriptEffects.cpp`), on the `unreal-last` branch.
//!
//! X-Ray's particle library parser, CPU simulator and GPU record packers live
//! in `noolith_data::particles` and `noolith_data::particles_gpu`. Everything
//! here works in X-Ray's own space (metres, Y up); `noolith-bevy` turns the
//! resulting sprites and GPU buffers into Bevy draws and compute passes.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

use noolith_data::particles::{PVec, ParticleEffect, ParticleEffectDef, ParticleLibrary};
use noolith_data::particles_gpu::{
    CMD_ON_FRAME, CMD_STOP, CMD_STOP_DEFERRED, CMD_UPDATE_PARENT, E_REGION, EMITTER_DWORDS, NONE,
    ParticleAllocators, ParticleCollisionRegion, ParticleCollisionTables, ParticlePlayerLayout,
    ParticleTables, ParticleWrite, W_EMITTERS, append_collision_region, build_particle_player,
    build_particle_tables, free_particle_player, pack_particle_command,
};

use crate::materials::texture_key;

/// Half-width (X and Z, metres) of the level collision region gathered round an
/// effect that collides (`RegionHalfSize` in `NoolithParticles.cpp`).
pub const REGION_HALF_SIZE: f32 = 20.0;
/// Half-height (Y, metres) of that collision region (`RegionHalfSize * 1.5`).
pub const REGION_HALF_HEIGHT: f32 = 30.0;
/// Distance (metres) an effect moves before its collision region is gathered
/// anew (`RegionRefresh` in `NoolithParticles.cpp`).
pub const REGION_REFRESH: f32 = 10.0;
/// `CParticlesObject::Play` advances the first 33 ms at once.
pub const INITIAL_PLAY_MS: u32 = 33;

/// Reads a converted game's `particles.xr`.
pub fn read_library(game_dir: &Path) -> Result<ParticleLibrary, String> {
    let file = game_dir.join("particles.xr");
    let bytes = std::fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
    let mut library = ParticleLibrary::default();
    library.load(&bytes);
    Ok(library)
}

/// Whether an effect or group plays forever until stopped
/// (`FNoolithScriptEffects::AreParticlesLooped`).
pub fn is_looped(library: &ParticleLibrary, name: &str) -> bool {
    if let Some(effect) = library.find_effect(name) {
        return (effect.flags & ParticleEffectDef::TIME_LIMIT) == 0;
    }
    if let Some(group) = library.find_group(name) {
        return group.time_limit <= 0.0;
    }
    false
}

/// Whether an effect or group exists in the library.
pub fn exists(library: &ParticleLibrary, name: &str) -> bool {
    library.find_effect(name).is_some() || library.find_group(name).is_some()
}

/// Whether an effect, or any item or child effect of a group, collides with
/// the level (`NoolithParticles.cpp`, `PlayCpu`).
pub fn collides(library: &ParticleLibrary, name: &str) -> bool {
    if let Some(effect) = library.find_effect(name) {
        return (effect.flags & ParticleEffectDef::COLLISION) != 0;
    }
    let Some(group) = library.find_group(name) else {
        return false;
    };
    for item in &group.items {
        for child in [
            &item.effect,
            &item.on_play_child,
            &item.on_birth_child,
            &item.on_dead_child,
        ] {
            if !child.is_empty()
                && library
                    .find_effect(child)
                    .is_some_and(|def| (def.flags & ParticleEffectDef::COLLISION) != 0)
            {
                return true;
            }
        }
    }
    false
}

/// How an effect's sprites are drawn (`ANoolithParticles::MakeSpriteMaterial`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SpriteLook {
    /// Converted texture key (`textures/...`, without `.ntex`).
    pub texture_key: String,
    /// `particles\add` or `particles\alpha_add`: added to the scene rather than
    /// alpha-blended.
    pub additive: bool,
    /// On additive effects, whether texture * vertex alpha scales the glow
    /// (`particles\alpha_add`).
    pub use_alpha: bool,
}

/// Returns how `def`'s sprites are drawn, or `None` for effects without a
/// texture or heat-haze distortion effects (`distort`), which X-Ray draws in a
/// separate refraction pass.
pub fn sprite_look(def: &ParticleEffectDef) -> Option<SpriteLook> {
    let shader = def.shader.to_ascii_lowercase();
    let texture = def.texture.to_ascii_lowercase();
    if texture.is_empty() || texture.contains("distort") || shader.contains("distort") {
        return None;
    }
    let key = texture_key(&def.texture)?;
    Some(SpriteLook {
        texture_key: key,
        additive: shader.contains("add"),
        use_alpha: shader.contains("alpha"),
    })
}

/// Accumulates frame deltas into whole milliseconds (`Device.dwTimeDelta`),
/// carrying sub-millisecond remainders across frames (`ANoolithParticles::FrameMS`).
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameClock {
    carry_ms: f64,
}

impl FrameClock {
    pub fn step(&mut self, delta_seconds: f32) -> u32 {
        self.carry_ms += f64::from(delta_seconds.clamp(0.0, 1.0)) * 1000.0;
        let ms = self.carry_ms.floor() as u32;
        self.carry_ms -= f64::from(ms);
        ms
    }

    pub fn reset(&mut self) {
        self.carry_ms = 0.0;
    }
}

/// Expanded sprite vertices for one effect definition (`DrawCpu` in
/// `NoolithParticles.cpp`). Positions are in X-Ray metres.
#[derive(Clone, Debug, Default)]
pub struct SpriteBatch {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    /// Linear RGBA (`pow(rgb, 2.2)`, `a` in `0..=1`).
    pub colors: Vec<[f32; 4]>,
}

impl SpriteBatch {
    pub fn clear(&mut self) {
        self.positions.clear();
        self.uvs.clear();
        self.colors.clear();
    }

    pub fn quad_count(&self) -> usize {
        self.positions.len() / 4
    }

    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    /// Appends every live particle of `effect` as a 4-vertex quad, using camera
    /// axes in X-Ray space (`CParticleEffect::ParticleRenderStream` /
    /// `FillSprite`).
    pub fn append_effect(
        &mut self,
        effect: &ParticleEffect,
        cam_right: [f32; 3],
        cam_up: [f32; 3],
        cam_fwd: [f32; 3],
    ) {
        let particles = effect.particles();
        if particles.is_empty() {
            return;
        }
        self.positions.reserve(particles.len() * 4);
        self.uvs.reserve(particles.len() * 4);
        self.colors.reserve(particles.len() * 4);

        let right = PVec::new(cam_right[0], cam_right[1], cam_right[2]);
        let up = PVec::new(cam_up[0], cam_up[1], cam_up[2]);
        let fwd = PVec::new(cam_fwd[0], cam_fwd[1], cam_fwd[2]);

        for p in particles {
            let sp = effect.sprite(p);
            let (t_axis, r_axis) = match sp.mode {
                1 => {
                    let t = sp.t;
                    let mut r = PVec::new(
                        t.y * fwd.z - t.z * fwd.y,
                        t.z * fwd.x - t.x * fwd.z,
                        t.x * fwd.y - t.y * fwd.x,
                    );
                    let len_sq = r.x * r.x + r.y * r.y + r.z * r.z;
                    if len_sq > 1e-16 {
                        r = r * (1.0 / len_sq.sqrt());
                    } else {
                        r = right;
                    }
                    (t, r)
                }
                2 => (sp.t, sp.r),
                _ => (up, right),
            };
            let vr = (t_axis * sp.sina + r_axis * sp.cosa) * sp.rx;
            let vt = (t_axis * sp.cosa - r_axis * sp.sina) * sp.ry;
            let a = vt - vr;
            let b = vt + vr;
            let pos = sp.pos;

            let c0 = pos - b;
            let c1 = pos + a;
            let c2 = pos - a;
            let c3 = pos + b;
            self.positions.extend([
                [c0.x, c0.y, c0.z],
                [c1.x, c1.y, c1.z],
                [c2.x, c2.y, c2.z],
                [c3.x, c3.y, c3.z],
            ]);
            self.uvs.extend([
                [sp.uv[0], sp.uv[3]],
                [sp.uv[0], sp.uv[1]],
                [sp.uv[2], sp.uv[3]],
                [sp.uv[2], sp.uv[1]],
            ]);
            let gamma_to_linear = |v: f32| {
                static LUT: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
                let lut = LUT.get_or_init(|| std::array::from_fn(|i| (i as f32 / 255.0).powf(2.2)));
                lut[(v.clamp(0.0, 1.0) * 255.0 + 0.5) as usize]
            };
            let color = [
                gamma_to_linear(p.r()),
                gamma_to_linear(p.g()),
                gamma_to_linear(p.b()),
                p.a().clamp(0.0, 1.0),
            ];
            self.colors.extend([color; 4]);
        }
    }
}

/// Indices for `quad_count` 4-vertex quads, wound counter-clockwise facing the
/// camera in Bevy's right-handed space (`0: bottom-left`, `1: top-left`,
/// `2: bottom-right`, `3: top-right`).
pub fn quad_indices(quad_count: usize) -> Vec<u32> {
    let mut indices = Vec::with_capacity(quad_count * 6);
    for q in 0..quad_count {
        let b = (q * 4) as u32;
        indices.extend([b, b + 2, b + 1, b + 1, b + 2, b + 3]);
    }
    indices
}

/// A deterministic non-zero random seed from an X-Ray position.
pub fn position_seed(xray_pos: [f32; 3]) -> u32 {
    let mut h = 0x811C_9DC5u32;
    for axis in xray_pos {
        h ^= axis.to_bits();
        h = h.wrapping_mul(0x0100_0193);
    }
    if h == 0 { 1 } else { h }
}

// ---- Script particles (`particles_object`) ----------------------------------

/// An action queued by Lua's `particles_object` on the script host, to be
/// applied to ECS particle entities on the frame update.
#[derive(Clone, Debug, PartialEq)]
pub enum ScriptParticleAction {
    Start {
        handle: u32,
        name: String,
        position: [f32; 3],
    },
    Move {
        handle: u32,
        position: [f32; 3],
    },
    Stop {
        handle: u32,
        deferred: bool,
    },
    Remove {
        handle: u32,
    },
}

/// Tracks active `particles_object` handles for the script engine
/// (`FNoolithScriptEffects`, `NoolithScriptEffects.cpp`).
#[derive(Default)]
pub struct ScriptParticles {
    next_handle: u32,
    playing: HashMap<u32, String>,
    actions: Vec<ScriptParticleAction>,
}

impl ScriptParticles {
    pub fn start(&mut self, name: &str, position: [f32; 3], effect_exists: bool) -> u32 {
        if name.is_empty() || !effect_exists {
            return 0;
        }
        self.next_handle = self.next_handle.wrapping_add(1).max(1);
        let handle = self.next_handle;
        self.playing.insert(handle, name.to_owned());
        self.actions.push(ScriptParticleAction::Start {
            handle,
            name: name.to_owned(),
            position,
        });
        handle
    }

    pub fn move_to(&mut self, handle: u32, position: [f32; 3]) {
        if self.playing.contains_key(&handle) {
            self.actions
                .push(ScriptParticleAction::Move { handle, position });
        }
    }

    pub fn stop(&mut self, handle: u32, deferred: bool) {
        if self.playing.remove(&handle).is_some() {
            self.actions
                .push(ScriptParticleAction::Stop { handle, deferred });
        }
    }

    pub fn remove(&mut self, handle: u32) {
        self.playing.remove(&handle);
        self.actions.push(ScriptParticleAction::Remove { handle });
    }

    /// Marks an unstopped one-shot script effect as finished once its ECS
    /// player ends (`FNoolithScriptEffects::Tick`).
    pub fn finished(&mut self, handle: u32) {
        self.playing.remove(&handle);
    }

    pub fn playing(&self, handle: u32) -> bool {
        self.playing.contains_key(&handle)
    }

    pub fn take_actions(&mut self) -> Vec<ScriptParticleAction> {
        std::mem::take(&mut self.actions)
    }
}

// ---- GPU particle bookkeeping (`FNoolithGpuParticles`) ----------------------

#[derive(Default)]
struct QueuedCommand {
    ops: u32,
    ms: u32,
    m: [f32; 16],
    velocity: [f32; 3],
}

/// One frame's uploads and dispatches for the GPU compute particle pass
/// (`FNoolithGpuParticles::Flush`).
#[derive(Clone, Debug, Default)]
pub struct GpuParticleFrame {
    /// Monotonic frame counter (starting at 1); status readbacks from this
    /// dispatch carry this number.
    pub frame: u64,
    pub force_render: bool,
    /// True when compute passes must run or static tables must upload.
    pub has_work: bool,
    /// Present when `particles.xr` changed since the last flush.
    pub tables: Option<ParticleTables>,
    /// Present when any colliding player's region changed or was removed.
    pub regions: Option<ParticleCollisionTables>,
    /// Players whose `PlayerFinishCS` status should be updated this frame.
    pub players: Vec<u32>,
    /// Main emitters to simulate in the first `EffectCS` dispatch.
    pub effects: Vec<u32>,
    /// Child-pool emitters to simulate in the second `EffectCS` dispatch.
    pub children: Vec<u32>,
    /// Packed `PlayerCS` commands (6 `vec4<u32>` per command).
    pub commands: Vec<[u32; 4]>,
    /// Deduplicated `WriteCS` writes (`[buffer, dword, value, 0]`), keeping the
    /// last write to each `(buffer, dword)` so `WriteCS` is order-independent.
    pub writes: Vec<[u32; 4]>,
    /// Required GPU buffer capacities (in records, not bytes).
    pub emitters: u32,
    pub action_states: u32,
    pub slots: u32,
    pub player_records: u32,
    pub items: u32,
    pub pools: u32,
}

/// Safe Rust bookkeeping for the GPU compute particle simulator
/// (`FNoolithGpuParticles::FImpl` in `NoolithGpuParticles.cpp`).
pub struct GpuParticles {
    library: Option<Arc<ParticleLibrary>>,
    library_dirty: bool,
    alloc: ParticleAllocators,
    writes: Vec<[u32; 4]>,
    commands: BTreeMap<u32, QueuedCommand>,
    command_order: Vec<u32>,
    live: Vec<ParticlePlayerLayout>,
    regions: Vec<(u32, ParticleCollisionRegion)>,
    regions_dirty: bool,
    created: BTreeMap<u32, u64>,
    fresh: Vec<u32>,
    frame: u64,
}

impl Default for GpuParticles {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuParticles {
    pub fn new() -> Self {
        GpuParticles {
            library: None,
            library_dirty: false,
            alloc: ParticleAllocators::default(),
            writes: Vec::new(),
            commands: BTreeMap::new(),
            command_order: Vec::new(),
            live: Vec::new(),
            regions: Vec::new(),
            regions_dirty: false,
            created: BTreeMap::new(),
            fresh: Vec::new(),
            frame: 1,
        }
    }

    fn add_writes(&mut self, writes: &[ParticleWrite]) {
        self.writes
            .extend(writes.iter().map(|w| [w.buffer, w.dword, w.value, 0]));
    }

    /// Sets the active `particles.xr` library; its tables are uploaded on the
    /// next `flush` when the `Arc` changes.
    pub fn set_library(&mut self, library: Option<Arc<ParticleLibrary>>) {
        let same = match (&self.library, &library) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.library = library;
            self.library_dirty = self.library.is_some();
        }
    }

    pub fn library(&self) -> Option<&Arc<ParticleLibrary>> {
        self.library.as_ref()
    }

    /// Allocates GPU slots, emitters, items and pools for `name`, queueing
    /// their initial record writes for the next `flush`.
    pub fn create_player(&mut self, name: &str, seed: u32) -> Option<ParticlePlayerLayout> {
        let library = self.library.clone()?;
        let mut writes = Vec::new();
        let layout = build_particle_player(&library, name, seed, &mut self.alloc, &mut writes)?;
        self.add_writes(&writes);
        self.created.insert(layout.player, self.frame);
        self.fresh.push(layout.player);
        self.live.push(layout.clone());
        Some(layout)
    }

    /// Frees a player's ranges so later players can reuse them.
    pub fn destroy_player(&mut self, player: u32) {
        if player == NONE {
            return;
        }
        let Some(at) = self.live.iter().position(|l| l.player == player) else {
            return;
        };
        self.commands.remove(&player);
        self.command_order.retain(|&p| p != player);
        self.fresh.retain(|&p| p != player);
        let before = self.regions.len();
        self.regions.retain(|(p, _)| *p != player);
        if self.regions.len() != before {
            self.regions_dirty = true;
        }
        let layout = self.live.remove(at);
        self.created.remove(&player);
        free_particle_player(&mut self.alloc, &layout);
    }

    /// Queues `CMD_*` bits for `player`, merging multiple commands issued in
    /// the same frame while preserving first-command order.
    pub fn command(
        &mut self,
        player: u32,
        ops: u32,
        ms: u32,
        matrix: &[f32; 16],
        velocity: [f32; 3],
    ) {
        let cmd = match self.commands.entry(player) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                self.command_order.push(player);
                entry.insert(QueuedCommand::default())
            }
        };
        cmd.ops |= ops;
        if ops & CMD_ON_FRAME != 0 {
            cmd.ms = ms;
        }
        if ops & CMD_UPDATE_PARENT != 0 {
            cmd.m = *matrix;
            cmd.velocity = velocity;
        }
        if ops & CMD_STOP != 0 {
            cmd.ops = (cmd.ops & !CMD_STOP_DEFERRED) | (ops & CMD_STOP_DEFERRED);
        }
    }

    /// Sets or clears the level collision region around `player`.
    pub fn set_region(&mut self, player: u32, region: Option<ParticleCollisionRegion>) {
        match region {
            Some(region) => match self.regions.iter_mut().find(|(p, _)| *p == player) {
                Some(entry) => entry.1 = region,
                None => self.regions.push((player, region)),
            },
            None => self.regions.retain(|(p, _)| *p != player),
        }
        self.regions_dirty = true;
    }

    /// Whether `player` is still playing according to the latest GPU status
    /// readback `(status_frame, status)`. Returns `true` until a frame newer
    /// than the player's creation frame has reported back.
    pub fn is_playing(&self, player: u32, status_frame: u64, status: &[u32]) -> bool {
        let Some(&created) = self.created.get(&player) else {
            return false;
        };
        if status_frame <= created {
            return true;
        }
        status.get(player as usize).is_none_or(|&value| value != 0)
    }

    /// Total particle slots allocated across live high-water marks.
    pub fn slot_count(&self) -> u32 {
        self.alloc.slots.size()
    }

    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    /// Builds this frame's GPU uploads and dispatch lists.
    pub fn flush(&mut self, force_render: bool) -> GpuParticleFrame {
        let frame = self.frame;
        self.frame += 1;

        let tables = if self.library_dirty {
            self.library_dirty = false;
            self.library.as_deref().map(build_particle_tables)
        } else {
            None
        };

        let regions = if self.regions_dirty {
            self.regions_dirty = false;
            let mut packed = ParticleCollisionTables::default();
            for (index, (player, region)) in self.regions.iter().enumerate() {
                append_collision_region(region, &mut packed);
                if let Some(layout) = self.live.iter().find(|l| l.player == *player) {
                    for e in 0..layout.main_emitters {
                        self.writes.push([
                            W_EMITTERS,
                            (layout.emitter_first + e) * EMITTER_DWORDS + E_REGION,
                            index as u32,
                            0,
                        ]);
                    }
                }
            }
            for layout in &self.live {
                if layout.collides && !self.regions.iter().any(|(p, _)| *p == layout.player) {
                    for e in 0..layout.main_emitters {
                        self.writes.push([
                            W_EMITTERS,
                            (layout.emitter_first + e) * EMITTER_DWORDS + E_REGION,
                            NONE,
                            0,
                        ]);
                    }
                }
            }
            Some(packed)
        } else {
            None
        };

        let mut players = Vec::new();
        let mut effects = Vec::new();
        let mut children = Vec::new();
        let push_player = |player: u32,
                           live: &[ParticlePlayerLayout],
                           players: &mut Vec<u32>,
                           effects: &mut Vec<u32>,
                           children: &mut Vec<u32>| {
            if let Some(layout) = live.iter().find(|l| l.player == player) {
                players.push(player);
                for e in 0..layout.emitter_count {
                    if e < layout.main_emitters {
                        &mut *effects
                    } else {
                        &mut *children
                    }
                    .push(layout.emitter_first + e);
                }
            }
        };

        let mut commands = Vec::new();
        let order = std::mem::take(&mut self.command_order);
        for &player in &order {
            let c = &self.commands[&player];
            pack_particle_command(
                player,
                c.ops,
                c.ms,
                &c.m,
                PVec::new(c.velocity[0], c.velocity[1], c.velocity[2]),
                &mut commands,
            );
            push_player(
                player,
                &self.live,
                &mut players,
                &mut effects,
                &mut children,
            );
            self.fresh.retain(|&p| p != player);
        }
        for player in std::mem::take(&mut self.fresh) {
            push_player(
                player,
                &self.live,
                &mut players,
                &mut effects,
                &mut children,
            );
        }
        if force_render {
            effects.clear();
            children.clear();
            for layout in &self.live {
                for e in 0..layout.emitter_count {
                    if e < layout.main_emitters {
                        &mut effects
                    } else {
                        &mut children
                    }
                    .push(layout.emitter_first + e);
                }
            }
        }

        // Last write per `(buffer, dword)` wins so `WriteCS` can run in parallel.
        let mut last = HashMap::with_capacity(self.writes.len());
        for (i, w) in self.writes.iter().enumerate() {
            last.insert((u64::from(w[0]) << 32) | u64::from(w[1]), i);
        }
        let writes: Vec<[u32; 4]> = self
            .writes
            .iter()
            .enumerate()
            .filter(|(i, w)| last[&((u64::from(w[0]) << 32) | u64::from(w[1]))] == *i)
            .map(|(_, w)| *w)
            .collect();
        self.writes.clear();
        self.commands.clear();

        let has_work =
            tables.is_some() || !writes.is_empty() || !commands.is_empty() || force_render;
        GpuParticleFrame {
            frame,
            force_render,
            has_work,
            tables,
            regions,
            players,
            effects,
            children,
            commands,
            writes,
            emitters: self.alloc.emitters.size(),
            action_states: self.alloc.action_states.size(),
            slots: self.alloc.slots.size(),
            player_records: self.alloc.players.size(),
            items: self.alloc.items.size(),
            pools: self.alloc.pools.size(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::particles::{
        PA_KILL_OLD, PA_MOVE, PA_SOURCE, PAction, PD_POINT, ParticleGroupItem, ParticlePlayer,
    };
    use noolith_data::particles_gpu::CMD_PLAY;

    fn push_u32(b: &mut Vec<u8>, v: u32) {
        b.extend_from_slice(&v.to_le_bytes());
    }
    fn push_f32(b: &mut Vec<u8>, v: f32) {
        b.extend_from_slice(&v.to_le_bytes());
    }
    fn push_chunk(to: &mut Vec<u8>, id: u32, data: &[u8]) {
        push_u32(to, id);
        push_u32(to, data.len() as u32);
        to.extend_from_slice(data);
    }
    fn push_point(b: &mut Vec<u8>, p: [f32; 3]) {
        push_u32(b, PD_POINT);
        for v in p.into_iter().chain([0.0; 13]) {
            push_f32(b, v);
        }
    }

    fn encode_effect(
        name: &str,
        shader: &str,
        texture: &str,
        max: u32,
        flags: u32,
        time_limit: Option<f32>,
    ) -> Vec<u8> {
        let mut list = Vec::new();
        push_u32(&mut list, 3);
        for kind in [PA_SOURCE, PA_MOVE, PA_KILL_OLD] {
            push_u32(&mut list, kind);
            push_u32(&mut list, PAction::ALLOW_ROTATE);
            push_u32(&mut list, kind);
            match kind {
                PA_SOURCE => {
                    push_point(&mut list, [0.0, 0.0, 0.0]);
                    push_point(&mut list, [0.0, 0.0, 0.0]);
                    push_point(&mut list, [0.0, 0.0, 0.0]);
                    push_point(&mut list, [0.4, 0.4, 0.4]);
                    push_point(&mut list, [1.0, 0.5, 0.25]);
                    for v in [0.8, 100.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] {
                        push_f32(&mut list, v);
                    }
                }
                PA_KILL_OLD => {
                    push_f32(&mut list, 0.5);
                    push_u32(&mut list, 0);
                }
                _ => {}
            }
        }
        let mut body = Vec::new();
        push_chunk(&mut body, 1, &1u16.to_le_bytes());
        push_chunk(&mut body, 2, format!("{name}\0").as_bytes());
        push_chunk(&mut body, 3, &max.to_le_bytes());
        push_chunk(&mut body, 4, &list);
        push_chunk(
            &mut body,
            5,
            &(ParticleEffectDef::SPRITE | flags).to_le_bytes(),
        );
        push_chunk(&mut body, 7, format!("{shader}\0{texture}\0").as_bytes());
        if let Some(limit) = time_limit {
            push_chunk(&mut body, 8, &limit.to_le_bytes());
        }
        body
    }

    fn sample_library() -> ParticleLibrary {
        let mut effects = Vec::new();
        push_chunk(
            &mut effects,
            0,
            &encode_effect(
                "pfx\\campfire",
                "particles\\alpha_add",
                "pfx\\pfx_flame_01",
                16,
                ParticleEffectDef::COLLISION,
                None,
            ),
        );
        push_chunk(
            &mut effects,
            1,
            &encode_effect(
                "pfx\\spark_hit",
                "particles\\blend",
                "pfx\\pfx_spark",
                8,
                ParticleEffectDef::TIME_LIMIT,
                Some(0.1),
            ),
        );
        push_chunk(
            &mut effects,
            2,
            &encode_effect(
                "pfx\\heat_distort",
                "effects\\distort",
                "pfx\\pfx_distort",
                4,
                0,
                None,
            ),
        );

        let mut items = Vec::new();
        push_u32(&mut items, 1);
        items.extend_from_slice(b"pfx\\campfire\0\0\0\0");
        push_f32(&mut items, 0.0);
        push_f32(&mut items, 0.0);
        push_u32(
            &mut items,
            ParticleGroupItem::ENABLED | ParticleGroupItem::DEFERRED_STOP,
        );
        let mut group = Vec::new();
        push_chunk(&mut group, 1, &3u16.to_le_bytes());
        push_chunk(&mut group, 2, b"zones\\zone_campfire\0");
        push_chunk(&mut group, 4, &items);
        let mut groups = Vec::new();
        push_chunk(&mut groups, 0, &group);

        let mut file = Vec::new();
        push_chunk(&mut file, 3, &effects);
        push_chunk(&mut file, 4, &groups);
        let mut lib = ParticleLibrary::default();
        lib.load(&file);
        lib
    }

    #[test]
    fn sprite_looks_classify_additive_blend_and_distortion() {
        let lib = sample_library();
        assert_eq!(
            sprite_look(lib.find_effect("pfx\\campfire").unwrap()),
            Some(SpriteLook {
                texture_key: "textures/pfx/pfx_flame_01".to_owned(),
                additive: true,
                use_alpha: true,
            })
        );
        assert_eq!(
            sprite_look(lib.find_effect("pfx\\spark_hit").unwrap()),
            Some(SpriteLook {
                texture_key: "textures/pfx/pfx_spark".to_owned(),
                additive: false,
                use_alpha: false,
            })
        );
        assert_eq!(
            sprite_look(lib.find_effect("pfx\\heat_distort").unwrap()),
            None
        );
        assert!(is_looped(&lib, "pfx\\campfire"));
        assert!(is_looped(&lib, "zones\\zone_campfire"));
        assert!(!is_looped(&lib, "pfx\\spark_hit"));
        assert!(collides(&lib, "zones\\zone_campfire"));
        assert!(!collides(&lib, "pfx\\spark_hit"));
    }

    #[test]
    fn cpu_player_expands_billboard_sprites_and_clock_carries_sub_ms() {
        let lib = sample_library();
        let mut clock = FrameClock::default();
        assert_eq!(clock.step(0.0166), 16);
        assert_eq!(clock.step(0.0166), 17);

        let mut player = ParticlePlayer::default();
        assert!(player.create(&lib, "pfx\\campfire", 42));
        let identity = [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            2.0, 3.0, 4.0, 1.0,
        ];
        player.update_parent(&identity, PVec::default());
        player.play();
        player.on_frame(100);

        let mut batch = SpriteBatch::default();
        player.for_each_effect(&mut |effect, _| {
            batch.append_effect(effect, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        });
        assert!(batch.quad_count() >= 1);
        assert_eq!(
            quad_indices(batch.quad_count()).len(),
            batch.quad_count() * 6
        );
        // Centered around X-Ray (2, 3, 4) with half-size 0.2 m.
        let p0 = batch.positions[0];
        assert!(
            (p0[0] - 1.8).abs() < 1e-4 && (p0[1] - 2.8).abs() < 1e-4 && (p0[2] - 4.0).abs() < 1e-4
        );
    }

    #[test]
    fn gpu_bookkeeping_deduplicates_writes_and_tracks_status() {
        let lib = Arc::new(sample_library());
        let mut gpu = GpuParticles::new();
        gpu.set_library(Some(lib));

        let layout = gpu.create_player("pfx\\spark_hit", 7).unwrap();
        let identity = [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ];
        gpu.command(
            layout.player,
            CMD_UPDATE_PARENT | CMD_PLAY | CMD_ON_FRAME,
            INITIAL_PLAY_MS,
            &identity,
            [0.0; 3],
        );
        // Before any GPU frame reports back, the newly created player counts as playing.
        assert!(gpu.is_playing(layout.player, 0, &[]));

        let frame = gpu.flush(false);
        assert_eq!(frame.frame, 1);
        assert!(frame.has_work);
        assert!(frame.tables.is_some());
        assert_eq!(frame.players, vec![layout.player]);
        assert_eq!(frame.commands.len(), 6);
        // Frame 1 wasn't strictly after creation frame 1; frame 2's 0 ends it.
        assert!(gpu.is_playing(layout.player, 1, &[0]));
        assert!(!gpu.is_playing(layout.player, 2, &[0]));

        gpu.destroy_player(layout.player);
        assert!(!gpu.is_playing(layout.player, 2, &[1]));
    }

    #[test]
    fn script_particles_track_handles_and_stop_lifecycle() {
        let mut board = ScriptParticles::default();
        assert_eq!(board.start("missing", [0.0; 3], false), 0);
        let h = board.start("pfx\\campfire", [1.0, 2.0, 3.0], true);
        assert_eq!(h, 1);
        assert!(board.playing(h));
        board.move_to(h, [4.0, 5.0, 6.0]);
        board.stop(h, true);
        assert!(!board.playing(h));
        let actions = board.take_actions();
        assert_eq!(actions.len(), 3);
    }
}
