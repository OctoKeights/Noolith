//! Light colour animations (lanims.xr) through the C interface
//! (noolith_data::light_animations): named colour key frames that lamps, campfires and
//! anomalies cycle through. What Unreal's NoolithAnomalies.cpp colours a zone's light with.

use crate::{guard, Kept, NoolithStr};
use noolith_data::light_animations::LightAnimationLibrary;
use std::ffi::c_void;

/// A game's light animations.
pub struct NoolithLightAnimations {
    library: LightAnimationLibrary,
    kept: Kept,
}

/// One animation.
#[repr(C)]
pub struct NoolithLightAnimation {
    /// lower case
    pub name: NoolithStr,
    pub fps: f32,
    pub frame_count: i32,
    pub key_count: usize,
}

/// A key: the frame and its colour, 0xAARRGGBB.
pub type NoolithEachLightKey =
    Option<unsafe extern "C" fn(user: *mut c_void, frame: i32, color: u32)>;

/// Reads lanims.xr; null (and why) if it doesn't decode.
///
/// # Safety
/// `bytes` as [`NoolithStr::bytes`].
#[no_mangle]
pub unsafe extern "C" fn noolith_light_animations_load(
    bytes: NoolithStr,
) -> *mut NoolithLightAnimations {
    guard(std::ptr::null_mut(), || {
        let mut library = LightAnimationLibrary::default();
        if !library.load(bytes.bytes()) {
            return Err("not light animations (lanims.xr)".to_string());
        }
        Ok(Box::into_raw(Box::new(NoolithLightAnimations {
            library,
            kept: Kept::default(),
        })))
    })
}

/// # Safety
/// `animations` null or a handle from `noolith_light_animations_load`, not used again.
#[no_mangle]
pub unsafe extern "C" fn noolith_light_animations_free(animations: *mut NoolithLightAnimations) {
    if !animations.is_null() {
        drop(Box::from_raw(animations));
    }
}

/// # Safety
/// `animations` a live handle or null.
#[no_mangle]
pub unsafe extern "C" fn noolith_light_animations_count(
    animations: *const NoolithLightAnimations,
) -> usize {
    guard(0, || {
        Ok(animations.as_ref().map_or(0, |a| a.library.items().len()))
    })
}

/// An animation by name, any case; -1 if there is none.
///
/// # Safety
/// `animations` a live handle or null; `name` as [`NoolithStr::bytes`].
#[no_mangle]
pub unsafe extern "C" fn noolith_light_animations_index_of(
    animations: *const NoolithLightAnimations,
    name: NoolithStr,
) -> i32 {
    guard(-1, || {
        let Some(a) = animations.as_ref() else {
            return Ok(-1);
        };
        let Some(found) = a.library.find(&name.game()) else {
            return Ok(-1);
        };
        Ok(a.library
            .items()
            .iter()
            .position(|item| std::ptr::eq(item, found))
            .map_or(-1, |i| i as i32))
    })
}

/// An animation; its name lives in the handle until its next call that gives text. False if
/// there is no such index.
///
/// # Safety
/// `animations` a live handle; `out` writable.
#[no_mangle]
pub unsafe extern "C" fn noolith_light_animations_get(
    animations: *const NoolithLightAnimations,
    index: usize,
    out: *mut NoolithLightAnimation,
) -> bool {
    guard(false, || {
        let a = animations.as_ref().ok_or("no light animations")?;
        let out = out.as_mut().ok_or("nowhere to put the animation")?;
        let Some(item) = a.library.items().get(index) else {
            return Ok(false);
        };
        let [name] = a.kept.keep([&item.name]);
        *out = NoolithLightAnimation {
            name,
            fps: item.fps,
            frame_count: item.frame_count,
            key_count: item.keys.len(),
        };
        Ok(true)
    })
}

/// An animation's keys in frame order.
///
/// # Safety
/// `animations` a live handle or null; `each` null or callable with `user`.
#[no_mangle]
pub unsafe extern "C" fn noolith_light_animations_each_key(
    animations: *const NoolithLightAnimations,
    index: usize,
    each: NoolithEachLightKey,
    user: *mut c_void,
) {
    guard((), || {
        let (Some(a), Some(each)) = (animations.as_ref(), each) else {
            return Ok(());
        };
        if let Some(item) = a.library.items().get(index) {
            for (&frame, &color) in &item.keys {
                each(user, frame, color);
            }
        }
        Ok(())
    })
}

/// The colour at time t (s), looping (CLAItem::CalculateRGB): 0xAARRGGBB; white if there is no
/// such index.
///
/// # Safety
/// `animations` a live handle or null.
#[no_mangle]
pub unsafe extern "C" fn noolith_light_animations_calculate(
    animations: *const NoolithLightAnimations,
    index: usize,
    t: f32,
) -> u32 {
    guard(0xFFFF_FFFF, || {
        Ok(animations
            .as_ref()
            .and_then(|a| a.library.items().get(index))
            .map_or(0xFFFF_FFFF, |item| item.calculate(t)))
    })
}

/// The same as 0..1 red, green, blue, alpha; false (and white) if there is no such index.
///
/// # Safety
/// `animations` a live handle or null; `rgba` four writable floats.
#[no_mangle]
pub unsafe extern "C" fn noolith_light_animations_color(
    animations: *const NoolithLightAnimations,
    index: usize,
    t: f32,
    rgba: *mut f32,
) -> bool {
    guard(false, || {
        let item = animations
            .as_ref()
            .and_then(|a| a.library.items().get(index));
        let color = item.map_or([1.0; 4], |item| item.color(t));
        if !rgba.is_null() {
            std::slice::from_raw_parts_mut(rgba, 4).copy_from_slice(&color);
        }
        Ok(item.is_some())
    })
}
