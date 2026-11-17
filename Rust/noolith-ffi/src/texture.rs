//! Textures through the C interface: an .ntex (the converter's texture file)
//! decoded to 8-bit BGRA (`noolith_data::texture_enhance`'s `decode_ntex`).
//! Unreal's NoolithTextureLoader.cpp builds missing mips from it, and
//! NoolithTextureImport.cpp imports it into the editor.

use crate::{guard, NoolithStr};
use noolith_data::texture_enhance::{decode_ntex, DecodedTexture};

/// The top mip of a 2D texture, decoded.
pub struct NoolithTexture {
    texture: DecodedTexture,
}

/// A decoded texture's size and use.
#[repr(C)]
pub struct NoolithTextureInfo {
    pub width: u32,
    pub height: u32,
    /// One of `NOOLITH_TEXTURE_ROLE_*`.
    pub role: i32,
    pub srgb: bool,
    pub has_alpha: bool,
}

/// Decodes an .ntex's top mip. Returns null, with the reason, for cube maps,
/// volumes and what doesn't decode.
///
/// # Safety
/// `ntex` as [`NoolithStr::bytes`].
#[no_mangle]
pub unsafe extern "C" fn noolith_texture_decode_ntex(ntex: NoolithStr) -> *mut NoolithTexture {
    guard(std::ptr::null_mut(), || {
        Ok(Box::into_raw(Box::new(NoolithTexture {
            texture: decode_ntex(ntex.bytes())?,
        })))
    })
}

/// # Safety
/// `texture` is null or a handle from `noolith_texture_decode_ntex`, not used
/// again.
#[no_mangle]
pub unsafe extern "C" fn noolith_texture_free(texture: *mut NoolithTexture) {
    if !texture.is_null() {
        drop(Box::from_raw(texture));
    }
}

/// # Safety
/// `texture` is a live handle; `out` is writable.
#[no_mangle]
pub unsafe extern "C" fn noolith_texture_info(
    texture: *const NoolithTexture,
    out: *mut NoolithTextureInfo,
) -> bool {
    guard(false, || {
        let t = &texture.as_ref().ok_or("no texture")?.texture;
        let out = out.as_mut().ok_or("nowhere to put the texture's size")?;
        *out = NoolithTextureInfo {
            width: t.width,
            height: t.height,
            role: t.role as i32,
            srgb: t.srgb,
            has_alpha: t.has_alpha,
        };
        Ok(true)
    })
}

/// Returns width x height BGRA bytes, rows top to bottom. They live as long as
/// the texture.
///
/// # Safety
/// `texture` is a live handle; `size` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn noolith_texture_bgra(
    texture: *const NoolithTexture,
    size: *mut usize,
) -> *const u8 {
    let pixels = guard(&[][..], || {
        Ok(texture.as_ref().map_or(&[][..], |t| &t.texture.bgra[..]))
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
