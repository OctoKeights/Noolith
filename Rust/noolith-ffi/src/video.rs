//! The games' videos through the C interface: `NoolithVideo`
//! (`noolith_data::video`'s `TheoraVideo`), an .ogm (Ogg with a Theora stream)
//! decoded into a BGRA surface. Unreal's NoolithGameUi.cpp plays it in place of
//! a UI texture ("textures/<name>.ogm").

use crate::{NoolithStr, guard};
use noolith_data::video::TheoraVideo;

/// A video being played.
pub struct NoolithVideo {
    video: TheoraVideo,
}

/// Opens a video from its file's bytes, and decodes the first picture straight
/// away. Returns null, with the reason, if it has no Theora stream.
///
/// # Safety
/// `bytes` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_video_open(bytes: NoolithStr) -> *mut NoolithVideo {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let mut video = TheoraVideo::new();
            video.open(bytes.bytes())?;
            Ok(Box::into_raw(Box::new(NoolithVideo { video })))
        })
    }
}

/// # Safety
/// `video` is null or a handle from `noolith_video_open`, not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_video_free(video: *mut NoolithVideo) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !video.is_null() {
            drop(Box::from_raw(video));
        }
    }
}

/// Opens the alpha video ("<name>#alpha.ogm"), whose brightness becomes the
/// surface's alpha. Returns false if it isn't a video of the same size, and the
/// video then plays without it.
///
/// # Safety
/// `video` is a live handle; `bytes` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_video_open_alpha(
    video: *mut NoolithVideo,
    bytes: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let video = video.as_mut().ok_or("no video")?;
            if video.video.open_alpha(bytes.bytes()) {
                Ok(true)
            } else {
                Err("not an alpha video of the same size".to_string())
            }
        })
    }
}

/// # Safety
/// `video` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_video_width(video: *const NoolithVideo) -> i32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { guard(0, || Ok(video.as_ref().map_or(0, |v| v.video.width()))) }
}

/// # Safety
/// `video` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_video_height(video: *const NoolithVideo) -> i32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { guard(0, || Ok(video.as_ref().map_or(0, |v| v.video.height()))) }
}

/// Returns the surface's width: the next power of two from the video's.
///
/// # Safety
/// `video` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_video_surface_width(video: *const NoolithVideo) -> i32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            Ok(video.as_ref().map_or(0, |v| v.video.surface_width()))
        })
    }
}

/// # Safety
/// `video` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_video_surface_height(video: *const NoolithVideo) -> i32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            Ok(video.as_ref().map_or(0, |v| v.video.surface_height()))
        })
    }
}

/// # Safety
/// `video` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_video_fps(video: *const NoolithVideo) -> f64 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { guard(0.0, || Ok(video.as_ref().map_or(0.0, |v| v.video.fps()))) }
}

/// # Safety
/// `video` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_video_duration_ms(video: *const NoolithVideo) -> u32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            Ok(video.as_ref().map_or(0, |v| v.video.duration_ms()))
        })
    }
}

/// Brings the picture to the frame playing `time_ms` after the start, looping
/// when looped and otherwise holding the last frame. Returns true if the
/// picture changed.
///
/// # Safety
/// `video` is a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_video_update(
    video: *mut NoolithVideo,
    time_ms: u32,
    looped: bool,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            Ok(video
                .as_mut()
                .is_some_and(|v| v.video.update(time_ms, looped)))
        })
    }
}

/// Returns the surface: `surface_width` x `surface_height` BGRA bytes, rows top
/// to bottom, with the picture in its top left corner. It lives until the next
/// update or `open_alpha`.
///
/// # Safety
/// `video` is a live handle; `size` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_video_bgra(
    video: *const NoolithVideo,
    size: *mut usize,
) -> *const u8 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        let pixels = guard(&[][..], || {
            Ok(video.as_ref().map_or(&[][..], |v| v.video.bgra()))
        });
        if let Some(size) = size.as_mut() {
            *size = pixels.len();
        }
        if pixels.is_empty() {
            std::ptr::null()
        } else {
            pixels.as_ptr()
        }
    }
}
