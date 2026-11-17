//! A level's detail objects (level.details: grass, flowers and small stones)
//! through the C interface (`noolith_data::details`), which Unreal's
//! NoolithGrass.cpp scatters.
//!
//! Unlike the rest of the interface, these are in Unreal space (cm, X forward,
//! Y right, Z up), as the data crate makes them for Unreal's instanced meshes.
//! A slot (sx, sy) covers Unreal X from sx * 200 to sx * 200 + 200 cm, and Y
//! likewise.

use crate::{Kept, NoolithStr, guard};
use noolith_data::details::{DetailData, DetailInstance};
use std::ffi::c_void;

/// A level's details.
pub struct NoolithDetails {
    details: DetailData,
    kept: Kept,
}

/// One of the small meshes.
#[repr(C)]
pub struct NoolithDetailObject {
    /// Its shader, such as "details\\blend".
    pub shader: NoolithStr,
    /// Its texture, such as "build_details": the level's own
    /// (levels/<name>/<texture>), or else textures/<texture>.
    pub texture: NoolithStr,
    /// 1 if it doesn't sway in the wind.
    pub flags: u32,
    pub min_scale: f32,
    pub max_scale: f32,
    pub vertex_count: usize,
    pub index_count: usize,
}

/// A slot's data, for placing its instances elsewhere (on the graphics card)
/// the same way `noolith_details_generate_slot` does.
#[repr(C)]
pub struct NoolithDetailSlot {
    /// X-Ray's slot coordinates (sy, sx).
    pub xr_x: i32,
    pub xr_z: i32,
    /// In X-Ray metres.
    pub y_base: f32,
    pub y_height: f32,
    /// The object of each part. 0x3F for none.
    pub id: [u8; 4],
    /// Each part's four corner densities, from 0 to 255.
    pub alpha: [[f32; 4]; 4],
    pub sun: f32,
    pub hemi: f32,
}

/// An instance placed.
#[repr(C)]
pub struct NoolithDetailInstance {
    /// The object's index.
    pub object: u32,
    /// On the ground, in Unreal cm.
    pub position: [f32; 3],
    /// Radians about Unreal Z.
    pub yaw: f32,
    pub scale: f32,
    /// The slot's baked light, from 0 to 1.
    pub sun: f32,
    pub hemi: f32,
}

/// Finds the ground under (x, y) between top and bottom (Unreal cm). Returns
/// true with its height, or false if there is no ground there that takes grass.
pub type NoolithDetailGround = Option<
    unsafe extern "C" fn(
        user: *mut c_void,
        x: f32,
        y: f32,
        top: f32,
        bottom: f32,
        z: *mut f32,
    ) -> bool,
>;
pub type NoolithEachDetailInstance =
    Option<unsafe extern "C" fn(user: *mut c_void, instance: *const NoolithDetailInstance)>;

/// Reads level.details (version 3). Returns null, with the reason, on bad data.
///
/// # Safety
/// `bytes` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_details_load(bytes: NoolithStr) -> *mut NoolithDetails {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let mut details = DetailData::default();
            details.load(bytes.bytes())?;
            Ok(Box::into_raw(Box::new(NoolithDetails {
                details,
                kept: Kept::default(),
            })))
        })
    }
}

/// # Safety
/// `details` null or a handle from `noolith_details_load`, not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_details_free(details: *mut NoolithDetails) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !details.is_null() {
            drop(Box::from_raw(details));
        }
    }
}

/// # Safety
/// `details` a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_details_object_count(details: *const NoolithDetails) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            Ok(details.as_ref().map_or(0, |d| d.details.objects().len()))
        })
    }
}

/// Gives an object. Its text lives in the handle until the handle's next call
/// that gives text. Returns false if there is no such index.
///
/// # Safety
/// `details` is a live handle; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_details_object(
    details: *const NoolithDetails,
    index: usize,
    out: *mut NoolithDetailObject,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let details = details.as_ref().ok_or("no details")?;
            let out = out.as_mut().ok_or("nowhere to put the object")?;
            let Some(o) = details.details.objects().get(index) else {
                return Ok(false);
            };
            let [shader, texture] = details.kept.keep([&o.shader, &o.texture]);
            *out = NoolithDetailObject {
                shader,
                texture,
                flags: o.flags,
                min_scale: o.min_scale,
                max_scale: o.max_scale,
                vertex_count: o.vertices.len(),
                index_count: o.indices.len(),
            };
            Ok(true)
        })
    }
}

/// Returns an object as an .nmesh (a two-sided masked material with that
/// texture), for Unreal's mesh loader. It lives in the handle until the
/// handle's next call that gives text. Empty if there is no such index.
///
/// # Safety
/// `details` is a live handle or null; `texture_key` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_details_object_nmesh(
    details: *const NoolithDetails,
    index: usize,
    texture_key: NoolithStr,
) -> NoolithStr {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(NoolithStr::EMPTY, || {
            let Some(details) = details.as_ref() else {
                return Ok(NoolithStr::EMPTY);
            };
            if index >= details.details.objects().len() {
                return Ok(NoolithStr::EMPTY);
            }
            let bytes = details.details.object_nmesh(index, &texture_key.game());
            Ok(details.kept.keep_bytes(bytes))
        })
    }
}

/// Gives the slots' range: min x, min y, max x and max y. Returns false if
/// there are no slots.
///
/// # Safety
/// `details` is a live handle or null; `range` is four writable ints.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_details_slot_range(
    details: *const NoolithDetails,
    range: *mut i32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let Some((min_x, min_y, max_x, max_y)) =
                details.as_ref().and_then(|d| d.details.slot_range())
            else {
                return Ok(false);
            };
            if !range.is_null() {
                std::slice::from_raw_parts_mut(range, 4)
                    .copy_from_slice(&[min_x, min_y, max_x, max_y]);
            }
            Ok(true)
        })
    }
}

/// # Safety
/// `details` a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_details_slot_empty(
    details: *const NoolithDetails,
    sx: i32,
    sy: i32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(true, || {
            Ok(details
                .as_ref()
                .is_none_or(|d| d.details.slot_empty(sx, sy)))
        })
    }
}

/// Gives a slot's data. Returns false outside the slots.
///
/// # Safety
/// `details` is a live handle; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_details_slot(
    details: *const NoolithDetails,
    sx: i32,
    sy: i32,
    out: *mut NoolithDetailSlot,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let details = details.as_ref().ok_or("no details")?;
            let out = out.as_mut().ok_or("nowhere to put the slot")?;
            let Some(s) = details.details.get_slot(sx, sy) else {
                return Ok(false);
            };
            *out = NoolithDetailSlot {
                xr_x: s.xr_x,
                xr_z: s.xr_z,
                y_base: s.y_base,
                y_height: s.y_height,
                id: s.id,
                alpha: s.alpha,
                sun: s.sun,
                hemi: s.hemi,
            };
            Ok(true)
        })
    }
}

/// Gives a slot's height range in cm (0 and 0 outside the slots).
///
/// # Safety
/// `details` is a live handle or null; `bottom` and `top` are null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_details_slot_height(
    details: *const NoolithDetails,
    sx: i32,
    sy: i32,
    bottom: *mut f32,
    top: *mut f32,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            let (b, t) = details
                .as_ref()
                .map_or((0.0, 0.0), |d| d.details.slot_height(sx, sy));
            if let Some(bottom) = bottom.as_mut() {
                *bottom = b;
            }
            if let Some(top) = top.as_mut() {
                *top = t;
            }
            Ok(())
        })
    }
}

/// Returns the 16 x 16 dither matrix that the slots' densities are compared
/// against, as [column][row]: 256 ints that live as long as the details.
///
/// # Safety
/// `details` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_details_dither(details: *const NoolithDetails) -> *const i32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null(), || {
            Ok(details.as_ref().map_or(std::ptr::null(), |d| {
                d.details.dither_matrix().as_ptr().cast()
            }))
        })
    }
}

/// Gives each of a slot's instances to `each`, placed as the game places them
/// (`cache_Decompress`, with its random sequences). Returns how many. `density`
/// is the spacing in metres (`r__detail_density`, 0.3 in the games; larger
/// gives fewer). `height_scale` is `r__detail_height` (1). `ground` drops each
/// instance onto the ground.
///
/// # Safety
/// `details` is a live handle or null; `ground` and `each` are null or callable
/// with their users.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_details_generate_slot(
    details: *const NoolithDetails,
    sx: i32,
    sy: i32,
    density: f32,
    height_scale: f32,
    ground: NoolithDetailGround,
    ground_user: *mut c_void,
    each: NoolithEachDetailInstance,
    each_user: *mut c_void,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            let (Some(details), Some(ground)) = (details.as_ref(), ground) else {
                return Ok(0);
            };
            let mut on_ground = |x: f32, y: f32, top: f32, bottom: f32| {
                let mut z = 0.0f32;
                ground(ground_user, x, y, top, bottom, &mut z).then_some(z)
            };
            let mut instances: Vec<DetailInstance> = Vec::new();
            details.details.generate_slot(
                sx,
                sy,
                density,
                height_scale,
                &mut on_ground,
                &mut instances,
            );
            if let Some(each) = each {
                for i in &instances {
                    let out = NoolithDetailInstance {
                        object: u32::from(i.object),
                        position: i.position,
                        yaw: i.yaw,
                        scale: i.scale,
                        sun: i.sun,
                        hemi: i.hemi,
                    };
                    each(each_user, &out);
                }
            }
            Ok(instances.len())
        })
    }
}
