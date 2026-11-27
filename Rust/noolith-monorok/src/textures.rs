//! Converted textures (`.ntex`) decoded for Monorok's [`EngineAssetStore`]:
//! unpacks `BC1`–`BC7`, `RGBA8`, `BGRA8`, `G8`, and `RGBA16F` 2D `.ntex`
//! files via `noolith_data::texture_enhance::decode_ntex`, swizzles `BGRA8`
//! into `RGBA8`, caps large scene textures cleanly for fast GPU atlas upload,
//! and reconstructs tangent-space normal maps from X-Ray's `*_bump` + `*_bump#`
//! pair (`sload.h`).

use std::fs::File;
use std::path::Path;
use std::sync::OnceLock;

use monorok::RuntimeTextureAsset;
use noolith_data::texture_enhance::{
    DecodedMipTexture, decode_ntex_capped, decode_ntex_from_reader,
};

/// Maximum width/height retained on CPU for 3D scene `.ntex` uploads into
/// Monorok's `256x256`-per-tile `PbrAtlasPacker`.
pub const MAX_SCENE_TEXTURE_SIDE: u32 = 256;

/// Maximum width/height retained on CPU for 2D UI `.ntex` sprite sheets and
/// bitmap font atlases uploaded into Monorok's `1024x1024`-per-tile high-res
/// `gUiHiResAtlas`.
pub const MAX_UI_TEXTURE_SIDE: u32 = 1_024;

/// Hard ceiling on `EngineAssetStore` textures (`< 32x32 = 1,024` tiles in
/// Monorok's unified `8192x8192` `gPbrAtlas`, reserving 7 built-in engine tiles
/// plus headroom) so every 2D UI atlas, `.ogm` video, 3D albedo, terrain splat,
/// and reconstructed normal map resolves to a valid GPU tile.
pub const MAX_ATLAS_TEXTURES: usize = 1_008;

/// Registers a decoded `RGBA8` texture into `assets` while below `cap`,
/// returning `None` when the atlas budget for this category is full.
pub fn register_texture_capped(
    assets: &mut monorok::EngineAssetStore,
    width: u32,
    height: u32,
    rgba8: Vec<u8>,
    cap: usize,
) -> Option<u32> {
    let limit = cap.min(MAX_ATLAS_TEXTURES);
    if assets.texture_count() >= limit {
        return None;
    }
    Some(assets.register_rgba8_texture(width, height, rgba8))
}

/// Converts a single 8-bit sRGB channel (`0..=255`) to 8-bit linear reflectance
/// (`0..=255`) for `VK_FORMAT_R8G8B8A8_UNORM` 3D PBR atlas sampling.
#[must_use]
pub fn srgb_u8_to_linear_u8(v: u8) -> u8 {
    let s = f32::from(v) / 255.0;
    let lin = if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    };
    (lin.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn srgb_to_linear_lut() -> &'static [u8; 256] {
    static LUT: OnceLock<[u8; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut lut = [0u8; 256];
        for (i, slot) in lut.iter_mut().enumerate() {
            *slot = srgb_u8_to_linear_u8(i as u8);
        }
        lut
    })
}

fn linearize_rgba8_in_place(rgba8: &mut [u8]) {
    let lut = srgb_to_linear_lut();
    for px in rgba8.as_chunks_mut::<4>().0 {
        px[0] = lut[px[0] as usize];
        px[1] = lut[px[1] as usize];
        px[2] = lut[px[2] as usize];
    }
}

fn finish_decoded_mip(
    decoded: DecodedMipTexture,
    max_side: u32,
) -> Option<(RuntimeTextureAsset, [u32; 2])> {
    if decoded.width == 0 || decoded.height == 0 {
        return None;
    }
    let orig = [decoded.orig_width.max(1), decoded.orig_height.max(1)];
    let rgba8: Vec<u8> = decoded
        .bgra
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[2], p[1], p[0], p[3]])
        .collect();
    let mut tex = RuntimeTextureAsset {
        width: decoded.width,
        height: decoded.height,
        rgba8,
    };
    let cap = max_side.max(1);
    while tex.width > cap || tex.height > cap {
        tex = downsample_2x(&tex);
    }
    Some((tex, orig))
}

/// Decodes a 3D diffuse/albedo `.ntex` buffer into linear-light `RGBA8`
/// (linearizing RGB from sRGB while preserving linear alpha) so Monorok's
/// `VK_FORMAT_R8G8B8A8_UNORM` PBR atlas + `pow(1/2.2)` display encode produces
/// accurate Zone colours without double-gamma washout.
#[must_use]
pub fn decode_ntex_srgb_to_linear_rgba8(
    bytes: &[u8],
    max_side: u32,
) -> Option<RuntimeTextureAsset> {
    let mut tex = decode_ntex_to_rgba8(bytes, max_side)?;
    linearize_rgba8_in_place(&mut tex.rgba8);
    Some(tex)
}

/// Decodes a `.ntex` file on disk by seeking straight to the first `<= max_side`
/// mip level (avoiding multi-megabyte Mip 0 reads and BC7/BC3 unpacks), returning
/// `(texture, [orig_width, orig_height])`.
#[must_use]
pub fn decode_ntex_file_with_orig_size(
    path: &Path,
    max_side: u32,
) -> Option<(RuntimeTextureAsset, [u32; 2])> {
    let mut file = File::open(path).ok()?;
    let decoded = decode_ntex_from_reader(&mut file, max_side).ok()?;
    finish_decoded_mip(decoded, max_side)
}

/// Decodes a non-color/linear `.ntex` file on disk (terrain splat masks, X-Ray
/// `*_bump` and `*_bump#` maps) directly from its `<= max_side` mip level
/// without sRGB linearization.
#[must_use]
pub fn decode_ntex_file_linear_rgba8(path: &Path, max_side: u32) -> Option<RuntimeTextureAsset> {
    decode_ntex_file_with_orig_size(path, max_side).map(|(tex, _)| tex)
}

/// Decodes a 3D diffuse/albedo `.ntex` file on disk directly from its `<= max_side`
/// mip level into linear-light `RGBA8`.
#[must_use]
pub fn decode_ntex_file_srgb_to_linear_rgba8(
    path: &Path,
    max_side: u32,
) -> Option<RuntimeTextureAsset> {
    let (mut tex, _) = decode_ntex_file_with_orig_size(path, max_side)?;
    linearize_rgba8_in_place(&mut tex.rgba8);
    Some(tex)
}

/// Decodes a `.ntex` buffer into a Monorok [`RuntimeTextureAsset`] (`RGBA8`),
/// selecting the first stored mip within `max_side` (and box-downsampling only
/// when single-mip files exceed `max_side`). Returns `None` for non-2D textures
/// (such as cubemaps or volumes) or corrupt data.
#[must_use]
pub fn decode_ntex_to_rgba8(bytes: &[u8], max_side: u32) -> Option<RuntimeTextureAsset> {
    let decoded = decode_ntex_capped(bytes, max_side).ok()?;
    finish_decoded_mip(decoded, max_side).map(|(tex, _)| tex)
}

/// Box-averages a `RuntimeTextureAsset` to half resolution along each axis
/// (`>= 1`).
#[must_use]
pub fn downsample_2x(src: &RuntimeTextureAsset) -> RuntimeTextureAsset {
    let dst_w = (src.width / 2).max(1);
    let dst_h = (src.height / 2).max(1);
    let mut out = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    for dy in 0..dst_h {
        let sy0 = (dy * 2).min(src.height - 1);
        let sy1 = (dy * 2 + 1).min(src.height - 1);
        for dx in 0..dst_w {
            let sx0 = (dx * 2).min(src.width - 1);
            let sx1 = (dx * 2 + 1).min(src.width - 1);
            let mut acc = [0u32; 4];
            for (sx, sy) in [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)] {
                let idx = ((sy * src.width + sx) as usize) * 4;
                for c in 0..4 {
                    acc[c] += u32::from(src.rgba8[idx + c]);
                }
            }
            let out_idx = ((dy * dst_w + dx) as usize) * 4;
            for c in 0..4 {
                out[out_idx + c] = ((acc[c] + 2) / 4) as u8;
            }
        }
    }
    RuntimeTextureAsset {
        width: dst_w,
        height: dst_h,
        rgba8: out,
    }
}

/// Reconstructs a standard tangent-space `RGBA8` normal map (`0.5 * N + 0.5`)
/// from X-Ray's `*_bump` (`normal` in `.abg`, gloss in `.r`) and optional
/// `*_bump#` (`error` in `.rgb`), matching OpenXRay's `sload.h`:
/// `normal = normalize(bump.abg + error.rgb - 1.0)`.
#[must_use]
pub fn reconstruct_xray_normal_map(
    bump: &RuntimeTextureAsset,
    error: Option<&RuntimeTextureAsset>,
) -> RuntimeTextureAsset {
    let w = bump.width.max(1);
    let h = bump.height.max(1);
    let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
    for y in 0..h {
        for x in 0..w {
            let b_idx = ((y * w + x) as usize) * 4;
            let b_g = f32::from(bump.rgba8[b_idx + 1]) / 255.0;
            let b_b = f32::from(bump.rgba8[b_idx + 2]) / 255.0;
            let b_a = f32::from(bump.rgba8[b_idx + 3]) / 255.0;

            let (e_r, e_g, e_b) = if let Some(err) = error {
                let ex = (x * err.width / w).min(err.width.saturating_sub(1));
                let ey = (y * err.height / h).min(err.height.saturating_sub(1));
                let e_idx = ((ey * err.width + ex) as usize) * 4;
                (
                    f32::from(err.rgba8[e_idx]) / 255.0,
                    f32::from(err.rgba8[e_idx + 1]) / 255.0,
                    f32::from(err.rgba8[e_idx + 2]) / 255.0,
                )
            } else {
                (0.5, 0.5, 0.5)
            };

            let nx = b_a + e_r - 1.0;
            let ny = b_b + e_g - 1.0;
            let nz = b_g + e_b - 1.0;
            let len = (nx * nx + ny * ny + nz * nz).sqrt();
            let (ux, uy, uz) = if len > 1e-5 {
                (nx / len, ny / len, (nz / len).max(0.05))
            } else {
                (0.0, 0.0, 1.0)
            };
            let norm_len = (ux * ux + uy * uy + uz * uz).sqrt().max(1e-5);
            out[b_idx] = ((ux / norm_len * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[b_idx + 1] = ((uy / norm_len * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[b_idx + 2] = ((uz / norm_len * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[b_idx + 3] = 255;
        }
    }
    RuntimeTextureAsset {
        width: w,
        height: h,
        rgba8: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::texture::{
        NtexMip, PixelFormat, TextureImage, TextureKind, TextureRole, write_ntex,
    };

    #[test]
    fn ntex_decodes_to_rgba8_and_caps_dimension() {
        let img = TextureImage {
            kind: TextureKind::Texture2D,
            format: PixelFormat::Rgba8,
            width: 8,
            height: 4,
            depth: 1,
            faces: 1,
            has_alpha: true,
            mips: vec![NtexMip {
                width: 8,
                height: 4,
                depth: 1,
                reserved: 0,
                data_size: 8 * 4 * 4,
            }],
            data: [12u8, 34, 56, 200].repeat(32),
            ..TextureImage::default()
        };
        let bytes = write_ntex(&img, TextureRole::Diffuse);
        let full = decode_ntex_to_rgba8(&bytes, 16).unwrap();
        assert_eq!((full.width, full.height), (8, 4));
        assert_eq!(&full.rgba8[..4], &[12, 34, 56, 200]);

        let capped = decode_ntex_to_rgba8(&bytes, 4).unwrap();
        assert_eq!((capped.width, capped.height), (4, 2));
        assert_eq!(&capped.rgba8[..4], &[12, 34, 56, 200]);
    }

    #[test]
    fn xray_bump_pair_reconstructs_flat_tangent_normal() {
        // bump.abg = (0.5, 0.5, 1.0) -> rgba = (gloss=128, g=255, b=128, a=128)
        // error.rgb = (0.5, 0.5, 0.5) -> normal = (0, 0, 0.5) -> normalized (0, 0, 1)
        let bump = RuntimeTextureAsset {
            width: 1,
            height: 1,
            rgba8: vec![128, 255, 128, 128],
        };
        let err = RuntimeTextureAsset {
            width: 1,
            height: 1,
            rgba8: vec![128, 128, 128, 255],
        };
        let nrm = reconstruct_xray_normal_map(&bump, Some(&err));
        assert!(nrm.rgba8[0].abs_diff(128) <= 2);
        assert!(nrm.rgba8[1].abs_diff(128) <= 2);
        assert!(nrm.rgba8[2] >= 250);
        assert_eq!(nrm.rgba8[3], 255);
    }
}
