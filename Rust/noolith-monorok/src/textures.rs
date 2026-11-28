//! Converted textures (`.ntex`) decoded for Monorok's [`EngineAssetStore`]:
//! unpacks `BC1`–`BC7`, `RGBA8`, `BGRA8`, `G8`, and `RGBA16F` 2D `.ntex`
//! files via `noolith_data::texture_enhance::decode_ntex`, swizzles `BGRA8`
//! into `RGBA8`, caps large scene textures cleanly for fast GPU atlas upload,
//! and reconstructs tangent-space normal maps from X-Ray's `*_bump` + `*_bump#`
//! pair (`sload.h`).

use std::fs::File;
use std::path::Path;
use std::sync::OnceLock;

use monorok::{
    CompressedTextureAsset, CompressedTextureFormat, CompressedTextureMip, RuntimeTextureAsset,
};
use noolith_data::texture::{PixelFormat, TextureKind, read_ntex};
use noolith_data::texture_enhance::{
    DecodedCubeMipTexture, DecodedMipTexture, decode_cube_ntex_capped,
    decode_cube_ntex_from_reader, decode_ntex_capped, decode_ntex_from_reader,
};

/// Maximum width/height retained on CPU for fallback `256x256`-per-tile
/// `PbrAtlasPacker` uploads.
pub const MAX_SCENE_TEXTURE_SIDE: u32 = 256;

/// Maximum width/height retained for native hardware block-compressed `BC1`–`BC7`
/// 3D textures streamed into Monorok's `gBindlessTextures` array (`up to 4K`).
pub const MAX_BINDLESS_TEXTURE_SIDE: u32 = 4_096;

/// Maximum width/height retained for reconstructed tangent-space `*_bump` +
/// `*_bump#` normal maps uploaded with full renormalized mip chains.
pub const MAX_BINDLESS_BUMP_SIDE: u32 = 1_024;

/// Maximum `gBindlessTextures` slots registered in `EngineAssetStore` (`< 2,048`).
pub const MAX_BINDLESS_TEXTURES: usize = 2_040;

/// Maximum width/height retained on CPU for hero 3D material `.ntex` uploads
/// into Monorok's `1024x1024` `16x`-anisotropic `gHiResPbrArray`.
pub const MAX_HERO_TEXTURE_SIDE: u32 = 1_024;

/// Maximum width/height retained on CPU for hero reconstructed tangent-space
/// `*_bump` normal maps (`brick/`, `crete/`, `wood/`, `mtl/`, `ston/`, `wpn/`, `act/`).
pub const MAX_HERO_BUMP_SIDE: u32 = 512;

/// Maximum `gHiResPbrArray` layers registered in `EngineAssetStore` (`< 224`).
pub const MAX_HIRES_3D_TEXTURES: usize = 220;

/// Maximum per-face resolution for decoded weather skybox cubemaps (`6x1` strip).
pub const MAX_SKY_CUBE_FACE_SIDE: u32 = 512;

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

/// Registers a high-frequency 3D texture into Monorok's `512x512` hardware-wrap
/// `gHiResPbrArray` while below `hires_limit`, seamlessly downsampling and
/// falling back to `gPbrAtlas` (`256x256`) once the hero array budget is full.
pub fn register_hero_or_atlas_texture(
    assets: &mut monorok::EngineAssetStore,
    mut tex: RuntimeTextureAsset,
    hires_limit: usize,
    atlas_cap: usize,
) -> Option<u32> {
    let hi_cap = hires_limit.min(MAX_HIRES_3D_TEXTURES);
    if assets.hires_3d_texture_count() < hi_cap {
        return Some(assets.register_hires_3d_rgba8_texture(tex.width, tex.height, tex.rgba8));
    }
    while tex.width > MAX_SCENE_TEXTURE_SIDE || tex.height > MAX_SCENE_TEXTURE_SIDE {
        tex = downsample_2x(&tex);
    }
    register_texture_capped(assets, tex.width, tex.height, tex.rgba8, atlas_cap)
}

/// Registers a native block-compressed (`BC1`–`BC7`) or mip-chained `RGBA8`/`BGRA8`
/// 3D texture into Monorok's `2,048`-slot `gBindlessTextures` array, falling back
/// to `gHiResPbrArray` / `gPbrAtlas` only if all `2,040` bindless slots are full.
pub fn register_bindless_or_fallback(
    assets: &mut monorok::EngineAssetStore,
    tex: CompressedTextureAsset,
    atlas_cap: usize,
) -> Option<u32> {
    if assets.compressed_texture_count() < MAX_BINDLESS_TEXTURES {
        return Some(assets.register_compressed_texture(tex));
    }
    let first = tex.mips.into_iter().next()?;
    match tex.format {
        CompressedTextureFormat::Rgba8Unorm => {
            let rt = RuntimeTextureAsset {
                width: first.width,
                height: first.height,
                rgba8: first.bytes,
            };
            register_hero_or_atlas_texture(assets, rt, MAX_HIRES_3D_TEXTURES, atlas_cap)
        }
        CompressedTextureFormat::Rgba8Srgb => {
            let mut rgba8 = first.bytes;
            linearize_rgba8_in_place(&mut rgba8);
            let rt = RuntimeTextureAsset {
                width: first.width,
                height: first.height,
                rgba8,
            };
            register_hero_or_atlas_texture(assets, rt, MAX_HIRES_3D_TEXTURES, atlas_cap)
        }
        _ => None,
    }
}

fn map_native_compressed_format(
    fmt: PixelFormat,
    is_srgb: bool,
) -> Option<CompressedTextureFormat> {
    match (fmt, is_srgb) {
        (PixelFormat::Bc1, true) => Some(CompressedTextureFormat::Bc1RgbaSrgb),
        (PixelFormat::Bc1, false) => Some(CompressedTextureFormat::Bc1RgbaUnorm),
        (PixelFormat::Bc2, true) => Some(CompressedTextureFormat::Bc2Srgb),
        (PixelFormat::Bc2, false) => Some(CompressedTextureFormat::Bc2Unorm),
        (PixelFormat::Bc3, true) => Some(CompressedTextureFormat::Bc3Srgb),
        (PixelFormat::Bc3, false) => Some(CompressedTextureFormat::Bc3Unorm),
        (PixelFormat::Bc4, false) => Some(CompressedTextureFormat::Bc4Unorm),
        (PixelFormat::Bc5, false) => Some(CompressedTextureFormat::Bc5Unorm),
        (PixelFormat::Bc7, true) => Some(CompressedTextureFormat::Bc7Srgb),
        (PixelFormat::Bc7, false) => Some(CompressedTextureFormat::Bc7Unorm),
        (PixelFormat::Bgra8, true) => Some(CompressedTextureFormat::Bgra8Srgb),
        (PixelFormat::Bgra8, false) => Some(CompressedTextureFormat::Bgra8Unorm),
        (PixelFormat::Rgba8, true) => Some(CompressedTextureFormat::Rgba8Srgb),
        (PixelFormat::Rgba8, false) => Some(CompressedTextureFormat::Rgba8Unorm),
        _ => None,
    }
}

/// Builds a full `1..=13` box-filtered mip chain for an uncompressed `RGBA8`
/// texture (`sRGB` or `UNORM`) for bindless hardware trilinear + `16x` aniso sampling.
#[must_use]
pub fn build_rgba8_mip_asset(base: RuntimeTextureAsset, is_srgb: bool) -> CompressedTextureAsset {
    let format = if is_srgb {
        CompressedTextureFormat::Rgba8Srgb
    } else {
        CompressedTextureFormat::Rgba8Unorm
    };
    let mut mips = Vec::with_capacity(13);
    let mut cur = base;
    loop {
        let w = cur.width.max(1);
        let h = cur.height.max(1);
        let done = (w == 1 && h == 1) || mips.len() >= 12;
        let next = if done {
            None
        } else {
            Some(downsample_2x(&cur))
        };
        mips.push(CompressedTextureMip {
            width: w,
            height: h,
            bytes: cur.rgba8,
        });
        if let Some(n) = next {
            cur = n;
        } else {
            break;
        }
    }
    let width = mips[0].width;
    let height = mips[0].height;
    CompressedTextureAsset {
        width,
        height,
        format,
        mips,
    }
}

fn downsample_normal_2x(src: &RuntimeTextureAsset) -> RuntimeTextureAsset {
    let dst_w = (src.width / 2).max(1);
    let dst_h = (src.height / 2).max(1);
    let mut out = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    for dy in 0..dst_h {
        let sy0 = (dy * 2).min(src.height - 1);
        let sy1 = (dy * 2 + 1).min(src.height - 1);
        for dx in 0..dst_w {
            let sx0 = (dx * 2).min(src.width - 1);
            let sx1 = (dx * 2 + 1).min(src.width - 1);
            let mut nx = 0.0f32;
            let mut ny = 0.0f32;
            let mut nz = 0.0f32;
            for (sx, sy) in [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)] {
                let idx = ((sy * src.width + sx) as usize) * 4;
                nx += f32::from(src.rgba8[idx]) * (2.0 / 255.0) - 1.0;
                ny += f32::from(src.rgba8[idx + 1]) * (2.0 / 255.0) - 1.0;
                nz += f32::from(src.rgba8[idx + 2]) * (2.0 / 255.0) - 1.0;
            }
            let len = (nx * nx + ny * ny + nz * nz).sqrt();
            let (ux, uy, uz) = if len > 1e-5 {
                (nx / len, ny / len, (nz / len).max(0.05))
            } else {
                (0.0, 0.0, 1.0)
            };
            let norm = (ux * ux + uy * uy + uz * uz).sqrt().max(1e-5);
            let out_idx = ((dy * dst_w + dx) as usize) * 4;
            out[out_idx] = ((ux / norm * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[out_idx + 1] = ((uy / norm * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[out_idx + 2] = ((uz / norm * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[out_idx + 3] = 255;
        }
    }
    RuntimeTextureAsset {
        width: dst_w,
        height: dst_h,
        rgba8: out,
    }
}

/// Builds a full renormalized tangent-space normal map mip chain (`Rgba8Unorm`)
/// from a reconstructed `*_bump` + `*_bump#` base map.
#[must_use]
pub fn build_normal_map_mip_asset(base: RuntimeTextureAsset) -> CompressedTextureAsset {
    let mut mips = Vec::with_capacity(13);
    let mut cur = base;
    loop {
        let w = cur.width.max(1);
        let h = cur.height.max(1);
        let done = (w == 1 && h == 1) || mips.len() >= 12;
        let next = if done {
            None
        } else {
            Some(downsample_normal_2x(&cur))
        };
        mips.push(CompressedTextureMip {
            width: w,
            height: h,
            bytes: cur.rgba8,
        });
        if let Some(n) = next {
            cur = n;
        } else {
            break;
        }
    }
    let width = mips[0].width;
    let height = mips[0].height;
    CompressedTextureAsset {
        width,
        height,
        format: CompressedTextureFormat::Rgba8Unorm,
        mips,
    }
}

/// Reads a `.ntex` byte buffer directly into a hardware block-compressed
/// [`CompressedTextureAsset`] (`BC1`–`BC7`, `BGRA8`, `RGBA8`) with its stored
/// mip chain intact — performing zero CPU `BC7` decompression and zero CPU
/// sRGB-to-linear LUT passes! Falls back to CPU `RGBA8` decode only for legacy
/// `G8`/`RGBA16F` or oversized single-mip textures.
#[must_use]
pub fn read_ntex_bytes_compressed(
    bytes: &[u8],
    is_srgb: bool,
    max_side: u32,
) -> Option<CompressedTextureAsset> {
    let cap = max_side.clamp(64, MAX_BINDLESS_TEXTURE_SIDE);
    if let Ok(ntex) = read_ntex(bytes)
        && ntex.image.kind == TextureKind::Texture2D
        && ntex.image.faces == 1
        && !ntex.image.mips.is_empty()
        && let Some(format) = map_native_compressed_format(ntex.image.format, is_srgb)
    {
        let total_mips = ntex.image.mips.len();
        let mut offset = 0usize;
        let mut kept: Vec<CompressedTextureMip> = Vec::with_capacity(total_mips.min(13));
        let mut valid = true;
        for (idx, mip) in ntex.image.mips.iter().enumerate() {
            let Ok(sz) = usize::try_from(mip.data_size) else {
                valid = false;
                break;
            };
            let Some(end) = offset.checked_add(sz) else {
                valid = false;
                break;
            };
            let Some(slice) = ntex.image.data.get(offset..end) else {
                valid = false;
                break;
            };
            offset = end;
            let remaining_after = total_mips - 1 - idx;
            if kept.is_empty() && remaining_after > 0 && (mip.width > cap || mip.height > cap) {
                continue;
            }
            if kept.len() < 13 {
                let w = mip.width.max(1);
                let h = mip.height.max(1);
                if w <= MAX_BINDLESS_TEXTURE_SIDE && h <= MAX_BINDLESS_TEXTURE_SIDE {
                    let expected = format.expected_mip_bytes(w, h);
                    if slice.len() == expected {
                        kept.push(CompressedTextureMip {
                            width: w,
                            height: h,
                            bytes: slice.to_vec(),
                        });
                    }
                }
            }
        }
        if valid && !kept.is_empty() && kept[0].width <= cap && kept[0].height <= cap {
            return Some(CompressedTextureAsset {
                width: kept[0].width,
                height: kept[0].height,
                format,
                mips: kept,
            });
        }
    }
    let decoded = decode_ntex_to_rgba8(bytes, cap)?;
    Some(build_rgba8_mip_asset(decoded, is_srgb))
}

/// Streams a 2D `.ntex` file from disk directly into a [`CompressedTextureAsset`]
/// without CPU `BC1`–`BC7` decompression.
#[must_use]
pub fn read_ntex_file_compressed(
    path: &Path,
    is_srgb: bool,
    max_side: u32,
) -> Option<CompressedTextureAsset> {
    let bytes = std::fs::read(path).ok()?;
    read_ntex_bytes_compressed(&bytes, is_srgb, max_side)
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

fn finish_decoded_cubemap_strip(
    cube: DecodedCubeMipTexture,
    max_face_side: u32,
) -> Option<RuntimeTextureAsset> {
    if cube.face_side == 0 {
        return None;
    }
    let cap = max_face_side.max(1);
    let mut faces: Vec<RuntimeTextureAsset> = cube
        .faces_bgra
        .into_iter()
        .map(|bgra| {
            let mut rgba8: Vec<u8> = bgra
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[2], p[1], p[0], p[3]])
                .collect();
            if cube.srgb {
                linearize_rgba8_in_place(&mut rgba8);
            }
            let mut tex = RuntimeTextureAsset {
                width: cube.face_side,
                height: cube.face_side,
                rgba8,
            };
            while tex.width > cap || tex.height > cap {
                tex = downsample_2x(&tex);
            }
            tex
        })
        .collect();
    if faces.len() != 6 {
        return None;
    }
    let side = faces[0].width.max(1);
    let strip_w = side * 6;
    let mut strip = vec![0u8; (strip_w as usize) * (side as usize) * 4];
    // Reorient X-Ray's left-handed DirectX DDS cubemap `[+X, -X, +Y, -Y, +Z_xr, -Z_xr]`
    // into Monorok's right-handed `[+X, -X, +Y, -Y, +Z, -Z]` horizontal `6x1` strip
    // (`(x, y, z_xr) = (d.x, d.y, -d.z)`):
    //   Mono 0 (+X) <- DDS 0 (+X) flip H
    //   Mono 1 (-X) <- DDS 1 (-X) flip H
    //   Mono 2 (+Y) <- DDS 2 (+Y) flip V
    //   Mono 3 (-Y) <- DDS 3 (-Y) flip V
    //   Mono 4 (+Z) <- DDS 5 (-Z_xr) flip H
    //   Mono 5 (-Z) <- DDS 4 (+Z_xr) flip H
    let mapping: [(usize, bool, bool); 6] = [
        (0, true, false),
        (1, true, false),
        (2, false, true),
        (3, false, true),
        (5, true, false),
        (4, true, false),
    ];
    for (dst_face, &(src_face, flip_h, flip_v)) in mapping.iter().enumerate() {
        let src = &faces[src_face];
        for y in 0..side {
            let sy = if flip_v { side - 1 - y } else { y };
            for x in 0..side {
                let sx = if flip_h { side - 1 - x } else { x };
                let s_idx = ((sy * side + sx) as usize) * 4;
                let d_idx = ((y * strip_w + dst_face as u32 * side + x) as usize) * 4;
                strip[d_idx..d_idx + 4].copy_from_slice(&src.rgba8[s_idx..s_idx + 4]);
            }
        }
    }
    faces.clear();
    Some(RuntimeTextureAsset {
        width: strip_w,
        height: side,
        rgba8: strip,
    })
}

/// Decodes a `TextureKind::Cube` `.ntex` skybox slice into a right-handed `6x1`
/// linear-light `RGBA8` horizontal cubemap strip for Monorok's `gSkyCubemapStripA/B`.
#[must_use]
pub fn decode_ntex_cubemap_strip(bytes: &[u8], max_face_side: u32) -> Option<RuntimeTextureAsset> {
    let cube = decode_cube_ntex_capped(bytes, max_face_side).ok()?;
    finish_decoded_cubemap_strip(cube, max_face_side)
}

/// Decodes a `TextureKind::Cube` `.ntex` skybox file on disk into a right-handed
/// `6x1` linear-light `RGBA8` horizontal cubemap strip.
#[must_use]
pub fn decode_ntex_cubemap_file_strip(
    path: &Path,
    max_face_side: u32,
) -> Option<RuntimeTextureAsset> {
    let mut file = File::open(path).ok()?;
    let cube = decode_cube_ntex_from_reader(&mut file, max_face_side).ok()?;
    finish_decoded_cubemap_strip(cube, max_face_side)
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

    #[test]
    fn cube_ntex_reorients_left_handed_dds_faces_into_right_handed_6x1_strip() {
        let mut data = Vec::new();
        // 6 faces of 2x2 Rgba8: tag each face (0..6) in R, x in G, y in B.
        for face in 0u8..6 {
            for y in 0u8..2 {
                for x in 0u8..2 {
                    data.extend_from_slice(&[face * 20, x * 100, y * 100, 255]);
                }
            }
        }
        let img = TextureImage {
            kind: TextureKind::Cube,
            format: PixelFormat::Rgba8,
            width: 2,
            height: 2,
            depth: 1,
            faces: 6,
            has_alpha: false,
            mips: vec![NtexMip {
                width: 2,
                height: 2,
                depth: 1,
                reserved: 0,
                data_size: 6 * 2 * 2 * 4,
            }],
            data,
            ..TextureImage::default()
        };
        // Role Mask keeps linear bytes (no sRGB LUT) so exact channel tags are easy to assert.
        let bytes = write_ntex(&img, TextureRole::Mask);
        let strip = decode_ntex_cubemap_strip(&bytes, 4).expect("6x1 cubemap strip");
        assert_eq!((strip.width, strip.height), (12, 2));

        let px = |fx: u32, x: u32, y: u32| -> [u8; 4] {
            let i = ((y * 12 + fx * 2 + x) as usize) * 4;
            strip.rgba8[i..i + 4].try_into().unwrap()
        };
        // Mono face 0 (+X) <- DDS face 0 flipped horizontally (x=0 reads sx=1 -> G=100).
        assert_eq!(px(0, 0, 0), [0, 100, 0, 255]);
        // Mono face 2 (+Y) <- DDS face 2 flipped vertically (y=0 reads sy=1 -> B=100).
        assert_eq!(px(2, 0, 0), [40, 0, 100, 255]);
        // Mono face 4 (+Z) <- DDS face 5 (-Z_xr, R=100) flipped horizontally.
        assert_eq!(px(4, 0, 0), [100, 100, 0, 255]);
        // Mono face 5 (-Z) <- DDS face 4 (+Z_xr, R=80) flipped horizontally.
        assert_eq!(px(5, 0, 0), [80, 100, 0, 255]);
    }

    #[test]
    fn compressed_ntex_retains_native_bc7_mips_without_cpu_decompression() {
        // 8x8 BC7 with 2 mips: 4*16 = 64 bytes + 1*16 = 16 bytes = 80 bytes.
        let payload: Vec<u8> = (0..80u8).collect();
        let img = TextureImage {
            kind: TextureKind::Texture2D,
            format: PixelFormat::Bc7,
            width: 8,
            height: 8,
            depth: 1,
            faces: 1,
            has_alpha: true,
            mips: vec![
                NtexMip {
                    width: 8,
                    height: 8,
                    depth: 1,
                    reserved: 0,
                    data_size: 64,
                },
                NtexMip {
                    width: 4,
                    height: 4,
                    depth: 1,
                    reserved: 0,
                    data_size: 16,
                },
            ],
            data: payload.clone(),
            ..TextureImage::default()
        };
        let bytes = write_ntex(&img, TextureRole::Diffuse);
        let asset = read_ntex_bytes_compressed(&bytes, true, 4096).expect("native BC7 asset");
        assert_eq!(asset.format, CompressedTextureFormat::Bc7Srgb);
        assert_eq!((asset.width, asset.height), (8, 8));
        assert_eq!(asset.mips.len(), 2);
        assert_eq!(asset.mips[0].bytes, &payload[..64]);
        assert_eq!(asset.mips[1].bytes, &payload[64..]);
    }
}
