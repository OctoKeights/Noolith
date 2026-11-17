//! Particle effects played on the CPU through the C interface:
//! `noolith_data::particles`, with X-Ray's particles.xr effects and groups and
//! `CParticlesObject`. Unreal's NoolithParticles.cpp draws them as sprites, and
//! NoolithScriptEffects.cpp asks about them. X-Ray space.
//!
//! The graphics card's player (NoolithGpuParticles.cpp's) is another part.

use crate::{Kept, NoolithStr, guard};
use noolith_data::particles::{
    PVec, ParticleEffectDef, ParticleLibrary, ParticlePlayer, ParticleRayPick,
};
use noolith_data::particles_gpu::{ParticleCollisionRegion, region_ray_pick};
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::Arc;

/// A game's particles.xr.
pub struct NoolithParticleLibrary {
    pub(crate) library: Arc<ParticleLibrary>,
    kept: Kept,
}

/// An effect's definition, as the front end needs it to draw it.
#[repr(C)]
pub struct NoolithParticleEffectDef {
    /// Its name, such as "zones\\zone_thermal_idle".
    pub name: NoolithStr,
    /// Its shader, such as "particles\\add" or "particles\\blend".
    pub shader: NoolithStr,
    /// Its texture, such as "pfx\\pfx_smoke_01".
    pub texture: NoolithStr,
    /// `NOOLITH_PARTICLE_*` flags.
    pub flags: u32,
    pub max_particles: u32,
    /// In seconds, when it has `NOOLITH_PARTICLE_TIME_LIMIT`.
    pub time_limit: f32,
}

/// Reads particles.xr. Effects whose action lists don't decode are left out, so
/// it always gives a handle.
///
/// # Safety
/// `bytes` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particles_load(bytes: NoolithStr) -> *mut NoolithParticleLibrary {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let mut library = ParticleLibrary::default();
            library.load(bytes.bytes());
            Ok(Box::into_raw(Box::new(NoolithParticleLibrary {
                library: Arc::new(library),
                kept: Kept::default(),
            })))
        })
    }
}

/// # Safety
/// `library` is null or a handle from `noolith_particles_load`, not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particles_free(library: *mut NoolithParticleLibrary) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !library.is_null() {
            drop(Box::from_raw(library));
        }
    }
}

/// # Safety
/// `library` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particles_effect_count(
    library: *const NoolithParticleLibrary,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            Ok(library.as_ref().map_or(0, |l| l.library.effect_count()))
        })
    }
}

/// # Safety
/// `library` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particles_group_count(
    library: *const NoolithParticleLibrary,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            Ok(library.as_ref().map_or(0, |l| l.library.group_count()))
        })
    }
}

/// Returns an effect's index by name (in any case, with `\` or `/`), or -1 if
/// there is none.
///
/// # Safety
/// `library` is a live handle or null; `name` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particles_find_effect(
    library: *const NoolithParticleLibrary,
    name: NoolithStr,
) -> i32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(-1, || {
            Ok(library
                .as_ref()
                .and_then(|l| l.library.find_effect_index(&name.game()))
                .map_or(-1, |i| i as i32))
        })
    }
}

/// Returns true if the library has an effect or a group with this name.
///
/// # Safety
/// `library` is a live handle or null; `name` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particles_exists(
    library: *const NoolithParticleLibrary,
    name: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let Some(l) = library.as_ref() else {
                return Ok(false);
            };
            let name = name.game();
            Ok(l.library.find_group(&name).is_some() || l.library.find_effect(&name).is_some())
        })
    }
}

/// Gives an effect's definition by index. Its text lives in the library until
/// the library's next call that gives text. Returns false if there is no such
/// index.
///
/// # Safety
/// `library` is a live handle; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particles_effect(
    library: *const NoolithParticleLibrary,
    index: usize,
    out: *mut NoolithParticleEffectDef,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let l = library.as_ref().ok_or("no particle library")?;
            let out = out.as_mut().ok_or("nowhere to put the effect")?;
            if index >= l.library.effect_count() {
                return Ok(false);
            }
            let d = l.library.effect_at(index);
            let [name, shader, texture] = l.kept.keep([&d.name, &d.shader, &d.texture]);
            *out = NoolithParticleEffectDef {
                name,
                shader,
                texture,
                flags: d.flags,
                max_particles: d.max_particles,
                time_limit: d.time_limit,
            };
            Ok(true)
        })
    }
}

/// Gives a group's name and time limit in seconds (0 for none) by index. The
/// name lives in the library until the library's next call that gives text.
/// Returns false if there is no such index.
///
/// # Safety
/// `library` is a live handle; `name` and `time_limit` are null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particles_group(
    library: *const NoolithParticleLibrary,
    index: usize,
    name: *mut NoolithStr,
    time_limit: *mut f32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let l = library.as_ref().ok_or("no particle library")?;
            if index >= l.library.group_count() {
                return Ok(false);
            }
            let g = l.library.group_at(index);
            let [text] = l.kept.keep([&g.name]);
            if let Some(name) = name.as_mut() {
                *name = text;
            }
            if let Some(time_limit) = time_limit.as_mut() {
                *time_limit = g.time_limit;
            }
            Ok(true)
        })
    }
}

/// `CParticleEffect::IsLooped` for a name: true for an effect, or a group, with
/// no time limit. False if there is neither.
///
/// # Safety
/// `library` is a live handle or null; `name` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particles_looped(
    library: *const NoolithParticleLibrary,
    name: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let Some(l) = library.as_ref() else {
                return Ok(false);
            };
            let name = name.game();
            if let Some(effect) = l.library.find_effect(&name) {
                return Ok(effect.flags & ParticleEffectDef::TIME_LIMIT == 0);
            }
            Ok(l.library
                .find_group(&name)
                .is_some_and(|group| group.time_limit <= 0.0))
        })
    }
}

/// Returns true if an effect, or any effect of a group (its items and their
/// children), collides with the level and so wants a region
/// (`noolith_particle_player_set_region`).
///
/// # Safety
/// `library` is a live handle or null; `name` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particles_collides(
    library: *const NoolithParticleLibrary,
    name: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let Some(l) = library.as_ref() else {
                return Ok(false);
            };
            let name = name.game();
            let collides = |effect: &str| {
                !effect.is_empty()
                    && l.library
                        .find_effect(effect)
                        .is_some_and(|d| d.flags & ParticleEffectDef::COLLISION != 0)
            };
            if let Some(group) = l.library.find_group(&name) {
                return Ok(group.items.iter().any(|item| {
                    [
                        &item.effect,
                        &item.on_play_child,
                        &item.on_birth_child,
                        &item.on_dead_child,
                    ]
                    .iter()
                    .any(|e| collides(e))
                }));
            }
            Ok(collides(&name))
        })
    }
}

/// An effect or a group playing.
pub struct NoolithParticlePlayer {
    library: Arc<ParticleLibrary>,
    player: RefCell<ParticlePlayer>,
}

/// One particle as `CParticleEffect::ParticleRenderStream` draws it. Its
/// corners are the position plus or minus the two half axes. Mode 0 faces the
/// camera (t is the camera's up, r its right). Mode 1 goes along its path (t is
/// its direction, r is normalize(t x the camera's direction)). Mode 2 has fixed
/// axes t and r.
#[repr(C)]
pub struct NoolithParticleSprite {
    pub mode: i32,
    pub position: [f32; 3],
    pub direction: [f32; 3],
    pub t: [f32; 3],
    pub r: [f32; 3],
    pub rx: f32,
    pub ry: f32,
    pub sina: f32,
    pub cosa: f32,
    /// The left top u and v, then the right bottom u and v.
    pub uv: [f32; 4],
    /// Its colour from 0 to 1, as the game has it (gamma).
    pub color: [f32; 4],
}

/// A sprite of the effect with this index in the library.
pub type NoolithEachParticleSprite = Option<
    unsafe extern "C" fn(user: *mut c_void, effect: usize, sprite: *const NoolithParticleSprite),
>;

/// The level's static triangles around an effect that collides, in X-Ray
/// metres. Nine floats make a triangle (in the level's winding), over a grid of
/// dim_x by dim_z cells from (min_x, min_z).
#[repr(C)]
pub struct NoolithParticleRegion {
    pub min_x: f32,
    pub min_z: f32,
    pub cell_size: f32,
    pub dim_x: u32,
    pub dim_z: u32,
    pub triangles: *const f32,
    pub triangle_count: usize,
}

fn vec3(v: PVec) -> [f32; 3] {
    [v.x, v.y, v.z]
}

unsafe fn player<'a>(
    handle: *const NoolithParticlePlayer,
) -> Result<&'a NoolithParticlePlayer, String> {
    // SAFETY: the callers pass null or a live handle, as noolith.h asks.
    unsafe {
        handle
            .as_ref()
            .ok_or_else(|| "no particle player".to_string())
    }
}

/// Makes a player of the effect or group with this name, looking for a group
/// first as `CParticlesObject` does. Its random sequences come from the seed.
/// Returns null, with the reason, if the library has neither.
///
/// # Safety
/// `library` is a live handle; `name` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particle_player_new(
    library: *const NoolithParticleLibrary,
    name: NoolithStr,
    seed: u32,
) -> *mut NoolithParticlePlayer {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let l = library.as_ref().ok_or("no particle library")?;
            let name = name.game();
            let mut player = ParticlePlayer::new();
            if !player.create(&l.library, &name, seed) {
                return Err(format!("no particle effect or group {name}"));
            }
            Ok(Box::into_raw(Box::new(NoolithParticlePlayer {
                library: Arc::clone(&l.library),
                player: RefCell::new(player),
            })))
        })
    }
}

/// # Safety
/// `player` is null or a handle from `noolith_particle_player_new`, not used
/// again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particle_player_free(player: *mut NoolithParticlePlayer) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !player.is_null() {
            drop(Box::from_raw(player));
        }
    }
}

/// Sets where it is: an X-Ray matrix (rows i, j, k and c, in metres) and its
/// velocity in metres a second.
///
/// # Safety
/// `player` is a live handle; `matrix` is sixteen readable floats; `velocity`
/// is three readable floats or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particle_player_update_parent(
    handle: *const NoolithParticlePlayer,
    matrix: *const f32,
    velocity: *const f32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let p = player(handle)?;
            if matrix.is_null() {
                return Err("no matrix".to_string());
            }
            let m: [f32; 16] = std::slice::from_raw_parts(matrix, 16)
                .try_into()
                .expect("sixteen");
            let v = if velocity.is_null() {
                PVec::default()
            } else {
                PVec::new(*velocity, *velocity.add(1), *velocity.add(2))
            };
            p.player.borrow_mut().update_parent(&m, v);
            Ok(true)
        })
    }
}

/// `CParticlesObject::Play`: starts it and runs its first 33 ms at once.
///
/// # Safety
/// `player` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particle_player_play(handle: *const NoolithParticlePlayer) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            player(handle)?.player.borrow_mut().play();
            Ok(())
        })
    }
}

/// Stops it, at once or deferred (what is flying flies on).
///
/// # Safety
/// `player` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particle_player_stop(
    handle: *const NoolithParticlePlayer,
    deferred: bool,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            player(handle)?.player.borrow_mut().stop(deferred);
            Ok(())
        })
    }
}

/// Runs a frame of whole milliseconds (X-Ray's `Device.dwTimeDelta`).
///
/// # Safety
/// `player` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particle_player_on_frame(
    handle: *const NoolithParticlePlayer,
    ms: u32,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            player(handle)?.player.borrow_mut().on_frame(ms);
            Ok(())
        })
    }
}

/// # Safety
/// `player` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particle_player_is_playing(
    handle: *const NoolithParticlePlayer,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            Ok(handle
                .as_ref()
                .is_some_and(|p| p.player.borrow().is_playing()))
        })
    }
}

/// Sets the level around it, copied, for its effects that collide. Null takes
/// it away.
///
/// # Safety
/// `player` is a live handle; `region` is null or readable, with
/// `triangle_count` x 9 readable floats of triangles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particle_player_set_region(
    handle: *const NoolithParticlePlayer,
    region: *const NoolithParticleRegion,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let p = player(handle)?;
            let Some(r) = region.as_ref() else {
                p.player.borrow_mut().set_ray_pick(None);
                return Ok(true);
            };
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
            let region = Arc::new(region);
            let pick: ParticleRayPick =
                Arc::new(move |s, d, range| region_ray_pick(&region, s, d, range));
            p.player.borrow_mut().set_ray_pick(Some(pick));
            Ok(true)
        })
    }
}

/// Gives every particle of every effect playing (a group's items and their
/// children) to `each` as a sprite, with its effect's index in the library.
/// Returns how many.
///
/// # Safety
/// `player` is a live handle or null; `each` is null or callable with `user`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_particle_player_each_sprite(
    handle: *const NoolithParticlePlayer,
    each: NoolithEachParticleSprite,
    user: *mut c_void,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            let Some(p) = handle.as_ref() else {
                return Ok(0);
            };
            let mut count = 0;
            p.player.borrow().for_each_effect(&mut |effect, _| {
                let index = p.library.index_of(effect.def()).unwrap_or(usize::MAX);
                for particle in effect.particles() {
                    let s = effect.sprite(particle);
                    count += 1;
                    if let Some(each) = each {
                        let sprite = NoolithParticleSprite {
                            mode: s.mode,
                            position: vec3(s.pos),
                            direction: vec3(s.dir),
                            t: vec3(s.t),
                            r: vec3(s.r),
                            rx: s.rx,
                            ry: s.ry,
                            sina: s.sina,
                            cosa: s.cosa,
                            uv: s.uv,
                            color: [particle.r(), particle.g(), particle.b(), particle.a()],
                        };
                        each(user, index, &sprite);
                    }
                }
            });
            Ok(count)
        })
    }
}
