//! A level's spawn data (level.spawn: the objects the level starts with) and static particles
//! (level.ps_static) through the C interface (noolith_data::level_spawn), what Unreal's
//! NoolithLevelActor.cpp places; and X-Ray's angles as an Unreal transform, which
//! NoolithPopulation.cpp and NoolithPlayerHud.cpp use. Like the rest of the converted data these
//! positions and transforms are in Unreal space (cm), as the data crate makes them.

use crate::{each_text, guard, Kept, NoolithEachStr, NoolithStr};
use noolith_data::level_spawn::{
    read_level_spawn, read_static_particles, xray_angles_to_unreal, xray_matrix_to_unreal,
    SpawnObject, StaticParticle,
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
    /// "physic_object", "actor", "medkit", ...
    pub section: NoolithStr,
    /// "zat_physic_object_0015"
    pub name: NoolithStr,
    /// Unreal space, cm
    pub position: [f32; 3],
    /// X-Ray's o_Angle (radians: pitch, yaw, roll)
    pub angles: [f32; 3],
    /// rows X, Y, Z axes, translation (Unreal space)
    pub transform: [f32; 12],
    /// the spawn packet's version
    pub version: u16,
    pub id: u16,
    /// 0xFFFF: none; else it is inside that one's inventory
    pub parent: u16,
    /// how many strings its packet holds (`noolith_level_spawn_each_string`)
    pub string_count: usize,
    /// the entity's own data (CSE_Abstract::STATE_Read), for its class to read
    pub state: NoolithStr,
}

/// Reads level.spawn; packets that don't decode are left out, so it always gives a handle.
///
/// # Safety
/// `bytes` as [`NoolithStr::bytes`].
#[no_mangle]
pub unsafe extern "C" fn noolith_level_spawn_read(bytes: NoolithStr) -> *mut NoolithLevelSpawn {
    guard(std::ptr::null_mut(), || {
        Ok(Box::into_raw(Box::new(NoolithLevelSpawn {
            objects: read_level_spawn(bytes.bytes()),
            kept: Kept::default(),
        })))
    })
}

/// # Safety
/// `spawn` null or a handle from `noolith_level_spawn_read`, not used again.
#[no_mangle]
pub unsafe extern "C" fn noolith_level_spawn_free(spawn: *mut NoolithLevelSpawn) {
    if !spawn.is_null() {
        drop(Box::from_raw(spawn));
    }
}

/// # Safety
/// `spawn` a live handle or null.
#[no_mangle]
pub unsafe extern "C" fn noolith_level_spawn_count(spawn: *const NoolithLevelSpawn) -> usize {
    guard(0, || Ok(spawn.as_ref().map_or(0, |s| s.objects.len())))
}

/// An object; its text and state live in the handle until its next call that gives text.
/// False if there is no such index.
///
/// # Safety
/// `spawn` a live handle; `out` writable.
#[no_mangle]
pub unsafe extern "C" fn noolith_level_spawn_get(
    spawn: *const NoolithLevelSpawn,
    index: usize,
    out: *mut NoolithSpawnObject,
) -> bool {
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

/// The strings an object's packet holds, in order (its name first, then the printable
/// zero-terminated ones of three characters or more): its model is one of them.
///
/// # Safety
/// `spawn` a live handle or null; `each` null or callable with `user`.
#[no_mangle]
pub unsafe extern "C" fn noolith_level_spawn_each_string(
    spawn: *const NoolithLevelSpawn,
    index: usize,
    each: NoolithEachStr,
    user: *mut c_void,
) {
    guard((), || {
        if let Some(o) = spawn.as_ref().and_then(|s| s.objects.get(index)) {
            for text in &o.strings {
                each_text(each, user, text);
            }
        }
        Ok(())
    })
}

/// A level's static particle effects.
pub struct NoolithStaticParticles {
    particles: Vec<StaticParticle>,
    kept: Kept,
}

/// Reads level.ps_static; what doesn't decode is left out, so it always gives a handle.
///
/// # Safety
/// `bytes` as [`NoolithStr::bytes`].
#[no_mangle]
pub unsafe extern "C" fn noolith_static_particles_read(
    bytes: NoolithStr,
) -> *mut NoolithStaticParticles {
    guard(std::ptr::null_mut(), || {
        Ok(Box::into_raw(Box::new(NoolithStaticParticles {
            particles: read_static_particles(bytes.bytes()),
            kept: Kept::default(),
        })))
    })
}

/// # Safety
/// `particles` null or a handle from `noolith_static_particles_read`, not used again.
#[no_mangle]
pub unsafe extern "C" fn noolith_static_particles_free(particles: *mut NoolithStaticParticles) {
    if !particles.is_null() {
        drop(Box::from_raw(particles));
    }
}

/// # Safety
/// `particles` a live handle or null.
#[no_mangle]
pub unsafe extern "C" fn noolith_static_particles_count(
    particles: *const NoolithStaticParticles,
) -> usize {
    guard(0, || {
        Ok(particles.as_ref().map_or(0, |p| p.particles.len()))
    })
}

/// An effect ("zones\\zone_thermal_idle", living in the handle until its next call that gives
/// text) and its transform (rows X, Y, Z axes, translation, Unreal space); false if there is no
/// such index.
///
/// # Safety
/// `particles` a live handle; `effect` null or writable; `transform` null or twelve writable
/// floats.
#[no_mangle]
pub unsafe extern "C" fn noolith_static_particles_get(
    particles: *const NoolithStaticParticles,
    index: usize,
    effect: *mut NoolithStr,
    transform: *mut f32,
) -> bool {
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

/// X-Ray's Fmatrix::setXYZ(angles) placed at a position (X-Ray metres), as an Unreal transform:
/// rows X, Y, Z axes, translation (cm).
///
/// # Safety
/// `angles` and `position` three readable floats each; `out` twelve writable floats.
#[no_mangle]
pub unsafe extern "C" fn noolith_xray_angles_to_unreal(
    angles: *const f32,
    position: *const f32,
    out: *mut f32,
) {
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

/// An X-Ray matrix (row-major 4 x 4: rows i, j, k, c; metres) as an Unreal transform.
///
/// # Safety
/// `matrix` sixteen readable floats; `out` twelve writable floats.
#[no_mangle]
pub unsafe extern "C" fn noolith_xray_matrix_to_unreal(matrix: *const f32, out: *mut f32) {
    if matrix.is_null() || out.is_null() {
        return;
    }
    let m: [f32; 16] = std::slice::from_raw_parts(matrix, 16)
        .try_into()
        .expect("sixteen");
    std::slice::from_raw_parts_mut(out, 12).copy_from_slice(&xray_matrix_to_unreal(&m));
}
