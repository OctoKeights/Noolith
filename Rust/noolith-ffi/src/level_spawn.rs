//! A level's spawn data and static particles through the C interface
//! (`noolith_data::level_spawn`): level.spawn holds the objects the level
//! starts with and level.ps_static its static effects, which Unreal's
//! NoolithLevelActor.cpp places. Also X-Ray's angles as an Unreal transform,
//! which NoolithPopulation.cpp and NoolithPlayerHud.cpp use.
//!
//! Like the rest of the converted data, these positions and transforms are in
//! Unreal space (cm), as the data crate makes them.

use crate::{Kept, NoolithEachStr, NoolithStr, each_text, guard};
use noolith_data::level_spawn::{
    SpawnObject, StaticParticle, read_level_spawn, read_static_particles, xray_angles_to_unreal,
    xray_matrix_to_unreal,
};
use noolith_data::text::to_game_bytes;
use std::ffi::c_void;

/// A level's spawn objects.
pub struct NoolithLevelSpawn {
    objects: Vec<SpawnObject>,
    kept: Kept,
}

/// One object of level.spawn.
#[repr(C)]
pub struct NoolithSpawnObject {
    /// Its section, such as "physic_object", "actor" or "medkit".
    pub section: NoolithStr,
    /// Its name, such as "zat_physic_object_0015".
    pub name: NoolithStr,
    /// In Unreal space, cm.
    pub position: [f32; 3],
    /// X-Ray's `o_Angle`: pitch, yaw and roll in radians.
    pub angles: [f32; 3],
    /// Rows for the X, Y and Z axes, then the translation, in Unreal space.
    pub transform: [f32; 12],
    /// The spawn packet's version.
    pub version: u16,
    pub id: u16,
    /// The object whose inventory it is inside, or 0xFFFF for none.
    pub parent: u16,
    /// How many strings its packet holds (see `noolith_level_spawn_each_string`).
    pub string_count: usize,
    /// The entity's own data (`CSE_Abstract::STATE_Read`), for its class to read.
    pub state: NoolithStr,
}

/// Reads level.spawn. Packets that don't decode are left out, so it always
/// gives a handle.
///
/// # Safety
/// `bytes` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_level_spawn_read(bytes: NoolithStr) -> *mut NoolithLevelSpawn {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            Ok(Box::into_raw(Box::new(NoolithLevelSpawn {
                objects: read_level_spawn(bytes.bytes()),
                kept: Kept::default(),
            })))
        })
    }
}

/// # Safety
/// `spawn` null or a handle from `noolith_level_spawn_read`, not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_level_spawn_free(spawn: *mut NoolithLevelSpawn) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !spawn.is_null() {
            drop(Box::from_raw(spawn));
        }
    }
}

/// # Safety
/// `spawn` a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_level_spawn_count(spawn: *const NoolithLevelSpawn) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { guard(0, || Ok(spawn.as_ref().map_or(0, |s| s.objects.len()))) }
}

/// Gives an object. Its text and state live in the handle until the handle's
/// next call that gives text. Returns false if there is no such index.
///
/// # Safety
/// `spawn` is a live handle; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_level_spawn_get(
    spawn: *const NoolithLevelSpawn,
    index: usize,
    out: *mut NoolithSpawnObject,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let spawn = spawn.as_ref().ok_or("no level spawn")?;
            let out = out.as_mut().ok_or("nowhere to put the object")?;
            let Some(o) = spawn.objects.get(index) else {
                return Ok(false);
            };
            let [section, name, state] = spawn.kept.keep_all([
                to_game_bytes(&o.section),
                to_game_bytes(&o.name),
                o.state.clone(),
            ]);
            *out = NoolithSpawnObject {
                section,
                name,
                position: o.position,
                angles: o.angles,
                transform: o.transform,
                version: o.version,
                id: o.id,
                parent: o.parent,
                string_count: o.strings.len(),
                state,
            };
            Ok(true)
        })
    }
}

/// Gives each string an object's packet holds to `each`, in order: its name
/// first, then the printable zero-terminated strings of three characters or
/// more. Its model is one of them.
///
/// # Safety
/// `spawn` is a live handle or null; `each` is null or callable with `user`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_level_spawn_each_string(
    spawn: *const NoolithLevelSpawn,
    index: usize,
    each: NoolithEachStr,
    user: *mut c_void,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            if let Some(o) = spawn.as_ref().and_then(|s| s.objects.get(index)) {
                for text in &o.strings {
                    each_text(each, user, text);
                }
            }
            Ok(())
        })
    }
}

/// A level's static particle effects.
pub struct NoolithStaticParticles {
    particles: Vec<StaticParticle>,
    kept: Kept,
}

/// Reads level.ps_static. Anything that doesn't decode is left out, so it
/// always gives a handle.
///
/// # Safety
/// `bytes` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_static_particles_read(
    bytes: NoolithStr,
) -> *mut NoolithStaticParticles {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            Ok(Box::into_raw(Box::new(NoolithStaticParticles {
                particles: read_static_particles(bytes.bytes()),
                kept: Kept::default(),
            })))
        })
    }
}

/// # Safety
/// `particles` is null or a handle from `noolith_static_particles_read`, not
/// used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_static_particles_free(particles: *mut NoolithStaticParticles) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !particles.is_null() {
            drop(Box::from_raw(particles));
        }
    }
}

/// # Safety
/// `particles` a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_static_particles_count(
    particles: *const NoolithStaticParticles,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            Ok(particles.as_ref().map_or(0, |p| p.particles.len()))
        })
    }
}

/// Gives an effect, such as "zones\\zone_thermal_idle", and its transform: rows
/// for the X, Y and Z axes, then the translation, in Unreal space. The name
/// lives in the handle until the handle's next call that gives text. Returns
/// false if there is no such index.
///
/// # Safety
/// `particles` is a live handle; `effect` is null or writable; `transform` is
/// null or twelve writable floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_static_particles_get(
    particles: *const NoolithStaticParticles,
    index: usize,
    effect: *mut NoolithStr,
    transform: *mut f32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let particles = particles.as_ref().ok_or("no static particles")?;
            let Some(p) = particles.particles.get(index) else {
                return Ok(false);
            };
            let [name] = particles.kept.keep([&p.effect]);
            if let Some(effect) = effect.as_mut() {
                *effect = name;
            }
            if !transform.is_null() {
                std::slice::from_raw_parts_mut(transform, 12).copy_from_slice(&p.transform);
            }
            Ok(true)
        })
    }
}

/// X-Ray's `Fmatrix::setXYZ(angles)`, placed at a position in X-Ray metres, as
/// an Unreal transform: rows for the X, Y and Z axes, then the translation in
/// cm.
///
/// # Safety
/// `angles` and `position` are three readable floats each; `out` is twelve
/// writable floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_xray_angles_to_unreal(
    angles: *const f32,
    position: *const f32,
    out: *mut f32,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if angles.is_null() || position.is_null() || out.is_null() {
            return;
        }
        let a: [f32; 3] = std::slice::from_raw_parts(angles, 3)
            .try_into()
            .expect("three");
        let p: [f32; 3] = std::slice::from_raw_parts(position, 3)
            .try_into()
            .expect("three");
        std::slice::from_raw_parts_mut(out, 12).copy_from_slice(&xray_angles_to_unreal(&a, &p));
    }
}

/// An X-Ray matrix (row-major 4 x 4: rows i, j, k and c, in metres) as an
/// Unreal transform.
///
/// # Safety
/// `matrix` is sixteen readable floats; `out` is twelve writable floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_xray_matrix_to_unreal(matrix: *const f32, out: *mut f32) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if matrix.is_null() || out.is_null() {
            return;
        }
        let m: [f32; 16] = std::slice::from_raw_parts(matrix, 16)
            .try_into()
            .expect("sixteen");
        std::slice::from_raw_parts_mut(out, 12).copy_from_slice(&xray_matrix_to_unreal(&m));
    }
}
