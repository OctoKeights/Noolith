//! Textures: reading X-Ray's DDS and THM data, and writing Noolith texture
//! files (`.ntex`). The port of `Converter/NoolithData/src/Texture.cpp`.
//!
//! The `.ntex` layout is little-endian. [`write_ntex`], [`read_ntex`] and the
//! C++ writer (`Converter/NoolithData/src/Texture.cpp`) have the same layout,
//! so please keep the three in step and raise [`NTEX_VERSION`] on any change.
//!
//! ```text
//! header                   64 bytes
//! NtexMip[mip count]       24 bytes each
//! pixel data, mip-major: for each mip, every face (cube) or slice (volume)
//! back to back, rows tightly packed (BC formats: rows of 4x4 blocks).
//! ```

use crate::text::{from_game_bytes, lower};
use std::fmt;

/// "NTEX".
pub const NTEX_MAGIC: u32 = 0x5845_544E;
pub const NTEX_VERSION: u32 = 1;
/// The size of a `.ntex` file's header.
pub const NTEX_HEADER_SIZE: usize = 64;
/// The size of one mip's entry after the header.
pub const NTEX_MIP_SIZE: usize = 24;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum PixelFormat {
    #[default]
    Unknown = 0,
    /// DXT1.
    Bc1 = 1,
    /// DXT3.
    Bc2 = 2,
    /// DXT5.
    Bc3 = 3,
    Bc4 = 4,
    Bc5 = 5,
    Bc7 = 6,
    Bgra8 = 7,
    Rgba8 = 8,
    G8 = 9,
    Rgba16F = 10,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum TextureKind {
    #[default]
    Texture2D = 0,
    Cube = 1,
    Volume = 2,
}

/// How the texture is used. It decides sRGB and, later, how materials consume
/// it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum TextureRole {
    /// Colour (sRGB).
    #[default]
    Diffuse = 0,
    /// X-Ray's `*_bump`: a packed normal and specular (linear).
    Bump = 1,
    /// X-Ray's `*_bump#`: normal error correction and height (linear).
    BumpError = 2,
    /// `levels\*\lmap#N_1` and `_2` (linear).
    Lightmap = 3,
    /// Terrain masks and other data textures (linear).
    Mask = 4,
    /// Detail textures (sRGB).
    Detail = 5,
    /// Sky cube maps (sRGB).
    Sky = 6,
    /// Interface (sRGB).
    Ui = 7,
    /// Standard tangent-space normal maps, such as water (linear).
    Normal = 8,
}

pub const NTEX_FLAG_SRGB: u32 = 1 << 0;
pub const NTEX_FLAG_HAS_ALPHA: u32 = 1 << 1;

/// One mip level's entry in a `.ntex` file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NtexMip {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub reserved: u32,
    /// The bytes for this mip, all faces and slices.
    pub data_size: u64,
}

impl Default for NtexMip {
    fn default() -> NtexMip {
        NtexMip {
            width: 0,
            height: 0,
            depth: 1,
            reserved: 0,
            data_size: 0,
        }
    }
}

/// A decoded image, ready to write as `.ntex`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextureImage {
    pub format: PixelFormat,
    pub kind: TextureKind,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub faces: u32,
    pub mips: Vec<NtexMip>,
    /// Mip-major, as in the file.
    pub data: Vec<u8>,
    pub has_alpha: bool,
    /// Such as "DXT5" or "A8R8G8B8", for reports.
    pub source_format: String,
}

impl Default for TextureImage {
    fn default() -> TextureImage {
        TextureImage {
            format: PixelFormat::Unknown,
            kind: TextureKind::Texture2D,
            width: 0,
            height: 0,
            depth: 1,
            faces: 1,
            mips: Vec::new(),
            data: Vec::new(),
            has_alpha: false,
            source_format: String::new(),
        }
    }
}

/// Texture parameters from `.thm` files and `textures\textures.ltx`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextureParams {
    /// `STextureParams::ETType` (0 image, 1 cube, 2 bump, 3 normal and 4 terrain).
    pub thm_type: Option<u32>,
    /// Such as "wood\wood_board1_bump".
    pub bump_name: String,
    pub detail_name: String,
    pub detail_scale: f32,
    /// "diffuse", "bump" or "diffuse_or_bump".
    pub detail_usage: String,
    /// The X-Ray material index and weight.
    pub material: Option<f32>,
}

// ---- DDS constants ----
const DDSD_MIPMAPCOUNT: u32 = 0x20000;
const DDPF_ALPHAPIXELS: u32 = 0x1;
const DDPF_ALPHA: u32 = 0x2;
const DDPF_FOURCC: u32 = 0x4;
const DDPF_RGB: u32 = 0x40;
const DDPF_LUMINANCE: u32 = 0x20000;
const DDSCAPS2_CUBEMAP: u32 = 0x200;
const DDSCAPS2_VOLUME: u32 = 0x20_0000;

const fn four_cc(text: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*text)
}

/// Returns the four bytes at `at` as a number. The callers have checked that
/// they are there.
fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

/// Why a DDS file could not be read. The messages are the C++'s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DdsError {
    NotDds,
    BadHeaderSize,
    /// A side of 0, or of more than 16384.
    BadDimensions,
    TruncatedDx10Header,
    TextureArray,
    UnsupportedDxgiFormat(u32),
    /// The FourCC as C reads it (or its number, if it is under 256).
    UnsupportedFourCc(String),
    /// An uncompressed layout of this many bits a pixel that isn't one of the
    /// known ones.
    UnsupportedLayout(u32),
    /// Not even the first mip level is all there.
    NoCompleteMip,
}

impl fmt::Display for DdsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DdsError::NotDds => f.write_str("not a DDS file"),
            DdsError::BadHeaderSize => f.write_str("bad DDS header size"),
            DdsError::BadDimensions => f.write_str("bad DDS dimensions"),
            DdsError::TruncatedDx10Header => f.write_str("truncated DX10 header"),
            DdsError::TextureArray => f.write_str("texture arrays are not supported"),
            DdsError::UnsupportedDxgiFormat(dxgi) => write!(f, "unsupported DXGI format {dxgi}"),
            DdsError::UnsupportedFourCc(name) => write!(f, "unsupported FourCC {name}"),
            DdsError::UnsupportedLayout(bits) => {
                write!(f, "unsupported uncompressed DDS layout ({bits} bpp)")
            }
            DdsError::NoCompleteMip => f.write_str("DDS has no complete mip level"),
        }
    }
}

impl std::error::Error for DdsError {}

/// For the callers that still report errors as text.
impl From<DdsError> for String {
    fn from(error: DdsError) -> String {
        error.to_string()
    }
}

/// Legacy uncompressed layouts that are expanded to BGRA8 (or passed through as
/// G8).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Legacy {
    /// Already a target format.
    None,
    /// 32-bit, with no alpha.
    Bgrx8,
    /// 32-bit, with R in the low byte: kept as RGBA8.
    Rgba8Masks,
    /// 24-bit.
    Rgb8,
    R5G6B5,
    A1R5G5B5,
    A4R4G4B4,
    L8,
    A8,
    A8L8,
}

impl Legacy {
    /// Returns true for the layouts that are expanded to BGRA8. L8 stays one byte
    /// a pixel, as G8.
    fn expands(self) -> bool {
        !matches!(self, Legacy::None | Legacy::Rgba8Masks | Legacy::L8)
    }

    /// The bytes of one pixel in the file.
    fn source_bytes_per_pixel(self) -> u32 {
        match self {
            Legacy::Rgb8 => 3,
            Legacy::R5G6B5 | Legacy::A1R5G5B5 | Legacy::A4R4G4B4 | Legacy::A8L8 => 2,
            Legacy::L8 | Legacy::A8 => 1,
            Legacy::None | Legacy::Bgrx8 | Legacy::Rgba8Masks => 4,
        }
    }

    /// Returns one pixel of the layout as BGRA8.
    fn to_bgra(self, pixel: &[u8]) -> [u8; 4] {
        let packed = || u32::from(pixel[0]) | (u32::from(pixel[1]) << 8);
        match self {
            Legacy::Bgrx8 | Legacy::Rgb8 => [pixel[0], pixel[1], pixel[2], 255],
            Legacy::R5G6B5 => {
                let v = packed();
                [
                    expand(v & 31, 5),
                    expand((v >> 5) & 63, 6),
                    expand((v >> 11) & 31, 5),
                    255,
                ]
            }
            Legacy::A1R5G5B5 => {
                let v = packed();
                let alpha = if v & 0x8000 != 0 { 255 } else { 0 };
                [
                    expand(v & 31, 5),
                    expand((v >> 5) & 31, 5),
                    expand((v >> 10) & 31, 5),
                    alpha,
                ]
            }
            Legacy::A4R4G4B4 => {
                let v = packed();
                [
                    expand(v & 15, 4),
                    expand((v >> 4) & 15, 4),
                    expand((v >> 8) & 15, 4),
                    expand((v >> 12) & 15, 4),
                ]
            }
            Legacy::A8 => [255, 255, 255, pixel[0]],
            Legacy::A8L8 => [pixel[0], pixel[0], pixel[0], pixel[1]],
            Legacy::None | Legacy::Rgba8Masks | Legacy::L8 => [0, 0, 0, 255],
        }
    }
}

/// Scales a value of `bits` bits to a byte, rounding.
fn expand(v: u32, bits: u32) -> u8 {
    let max = (1u32 << bits) - 1;
    ((v * 255 + max / 2) / max) as u8
}

/// Converts one level of a legacy layout into BGRA8 (`dst` has four bytes for
/// each pixel).
fn expand_to_bgra(legacy: Legacy, src: &[u8], dst: &mut [u8]) {
    let source = src.chunks_exact(legacy.source_bytes_per_pixel() as usize);
    for (out, pixel) in dst.as_chunks_mut::<4>().0.iter_mut().zip(source) {
        *out = legacy.to_bgra(pixel);
    }
}

/// Returns the byte size of one mip level of one face or slice.
pub fn mip_data_size(format: PixelFormat, width: u32, height: u32) -> u64 {
    let w = u64::from(width.max(1));
    let h = u64::from(height.max(1));
    match format {
        PixelFormat::Bc1 | PixelFormat::Bc4 => w.div_ceil(4) * h.div_ceil(4) * 8,
        PixelFormat::Bc2 | PixelFormat::Bc3 | PixelFormat::Bc5 | PixelFormat::Bc7 => {
            w.div_ceil(4) * h.div_ceil(4) * 16
        }
        PixelFormat::Bgra8 | PixelFormat::Rgba8 => w * h * 4,
        PixelFormat::G8 => w * h,
        PixelFormat::Rgba16F => w * h * 8,
        PixelFormat::Unknown => 0,
    }
}

/// What a DDS file's header says, as far as Noolith needs it.
struct DdsHeader {
    flags: u32,
    width: u32,
    height: u32,
    depth: u32,
    mip_count: u32,
    /// The pixel format's flags, FourCC, bit count and red, green, blue and
    /// alpha masks.
    pf_flags: u32,
    four_cc: u32,
    bits: u32,
    masks: [u32; 4],
    caps2: u32,
}

impl DdsHeader {
    fn read(file: &[u8]) -> Result<DdsHeader, DdsError> {
        if file.len() < 128 || u32_at(file, 0) != four_cc(b"DDS ") {
            return Err(DdsError::NotDds);
        }
        let header = &file[4..];
        if u32_at(header, 0) != 124 {
            return Err(DdsError::BadHeaderSize);
        }
        let pf = &header[72..];
        Ok(DdsHeader {
            flags: u32_at(header, 4),
            height: u32_at(header, 8),
            width: u32_at(header, 12),
            depth: u32_at(header, 20),
            mip_count: u32_at(header, 24),
            pf_flags: u32_at(pf, 4),
            four_cc: u32_at(pf, 8),
            bits: u32_at(pf, 12),
            masks: [16, 20, 24, 28].map(|at| u32_at(pf, at)),
            caps2: u32_at(header, 108),
        })
    }
}

/// A pixel format as a DDS file stores it: what it becomes, its name for
/// reports, whether it has alpha and how it is laid out.
struct SourceFormat {
    format: PixelFormat,
    name: String,
    has_alpha: bool,
    legacy: Legacy,
}

impl SourceFormat {
    fn new(format: PixelFormat, name: &str, has_alpha: bool, legacy: Legacy) -> SourceFormat {
        SourceFormat {
            format,
            name: name.to_string(),
            has_alpha,
            legacy,
        }
    }
}

/// Reads a FourCC format. A DX10 header can also make the texture a cube map,
/// which goes into `kind` and `faces`.
fn four_cc_format(
    code: u32,
    file: &[u8],
    kind: &mut TextureKind,
    faces: &mut u32,
) -> Result<SourceFormat, DdsError> {
    const DXT1: u32 = four_cc(b"DXT1");
    const DXT2: u32 = four_cc(b"DXT2");
    const DXT3: u32 = four_cc(b"DXT3");
    const DXT4: u32 = four_cc(b"DXT4");
    const DXT5: u32 = four_cc(b"DXT5");
    const ATI1: u32 = four_cc(b"ATI1");
    const BC4U: u32 = four_cc(b"BC4U");
    const ATI2: u32 = four_cc(b"ATI2");
    const BC5U: u32 = four_cc(b"BC5U");
    const DX10: u32 = four_cc(b"DX10");
    /// `D3DFMT_A16B16G16R16F`.
    const A16B16G16R16F: u32 = 113;
    let plain =
        |format: PixelFormat, name: &str, has_alpha: bool| -> Result<SourceFormat, DdsError> {
            Ok(SourceFormat::new(format, name, has_alpha, Legacy::None))
        };
    match code {
        DXT1 => plain(PixelFormat::Bc1, "DXT1", false),
        DXT2 | DXT3 => plain(PixelFormat::Bc2, "DXT3", true),
        DXT4 | DXT5 => plain(PixelFormat::Bc3, "DXT5", true),
        ATI1 | BC4U => plain(PixelFormat::Bc4, "BC4", false),
        ATI2 | BC5U => plain(PixelFormat::Bc5, "BC5", false),
        A16B16G16R16F => plain(PixelFormat::Rgba16F, "A16B16G16R16F", true),
        DX10 => {
            if file.len() < 148 {
                return Err(DdsError::TruncatedDx10Header);
            }
            let dx10 = &file[128..];
            let dxgi = u32_at(dx10, 0);
            let misc_flag = u32_at(dx10, 8);
            let array_size = u32_at(dx10, 12);
            // `D3D11_RESOURCE_MISC_TEXTURECUBE`.
            if misc_flag & 0x4 != 0 {
                *kind = TextureKind::Cube;
                *faces = 6;
            }
            if array_size > 1 && *kind != TextureKind::Cube {
                return Err(DdsError::TextureArray);
            }
            let (format, has_alpha) = match dxgi {
                71 | 72 => (PixelFormat::Bc1, false),
                74 | 75 => (PixelFormat::Bc2, true),
                77 | 78 => (PixelFormat::Bc3, true),
                80 | 81 => (PixelFormat::Bc4, false),
                83 | 84 => (PixelFormat::Bc5, false),
                98 | 99 => (PixelFormat::Bc7, true),
                28 | 29 => (PixelFormat::Rgba8, true),
                87 | 91 => (PixelFormat::Bgra8, true),
                61 => (PixelFormat::G8, false),
                10 => (PixelFormat::Rgba16F, true),
                _ => return Err(DdsError::UnsupportedDxgiFormat(dxgi)),
            };
            plain(format, &format!("DXGI_{dxgi}"), has_alpha)
        }
        _ => {
            // The four characters, up to the first that is zero, as C reads them.
            let name = if code < 256 {
                code.to_string()
            } else {
                from_game_bytes(
                    code.to_le_bytes()
                        .split(|&c| c == 0)
                        .next()
                        .unwrap_or_default(),
                )
            };
            Err(DdsError::UnsupportedFourCc(name))
        }
    }
}

/// Reads an uncompressed format from its flags, bit count and masks.
fn uncompressed_format(header: &DdsHeader) -> Result<SourceFormat, DdsError> {
    let flag = |wanted: u32| header.pf_flags & wanted != 0;
    let [r_mask, g_mask, b_mask, a_mask] = header.masks;
    let format = match header.bits {
        32 if r_mask == 0x00FF_0000 && g_mask == 0x0000_FF00 && b_mask == 0x0000_00FF => {
            if flag(DDPF_ALPHAPIXELS) && a_mask == 0xFF00_0000 {
                SourceFormat::new(PixelFormat::Bgra8, "A8R8G8B8", true, Legacy::None)
            } else {
                SourceFormat::new(PixelFormat::Bgra8, "X8R8G8B8", false, Legacy::Bgrx8)
            }
        }
        32 if r_mask == 0x0000_00FF && g_mask == 0x0000_FF00 && b_mask == 0x00FF_0000 => {
            let has_alpha = flag(DDPF_ALPHAPIXELS);
            SourceFormat::new(
                PixelFormat::Rgba8,
                "A8B8G8R8",
                has_alpha,
                Legacy::Rgba8Masks,
            )
        }
        24 if flag(DDPF_RGB) => {
            SourceFormat::new(PixelFormat::Bgra8, "R8G8B8", false, Legacy::Rgb8)
        }
        16 if flag(DDPF_RGB) && r_mask == 0xF800 => {
            SourceFormat::new(PixelFormat::Bgra8, "R5G6B5", false, Legacy::R5G6B5)
        }
        16 if flag(DDPF_RGB) && r_mask == 0x7C00 => {
            SourceFormat::new(PixelFormat::Bgra8, "A1R5G5B5", true, Legacy::A1R5G5B5)
        }
        16 if flag(DDPF_RGB) && r_mask == 0x0F00 => {
            SourceFormat::new(PixelFormat::Bgra8, "A4R4G4B4", true, Legacy::A4R4G4B4)
        }
        16 if flag(DDPF_LUMINANCE) => {
            SourceFormat::new(PixelFormat::Bgra8, "A8L8", true, Legacy::A8L8)
        }
        8 if flag(DDPF_LUMINANCE) => SourceFormat::new(PixelFormat::G8, "L8", false, Legacy::L8),
        8 if flag(DDPF_ALPHA) => SourceFormat::new(PixelFormat::Bgra8, "A8", true, Legacy::A8),
        bits => return Err(DdsError::UnsupportedLayout(bits)),
    };
    Ok(format)
}

/// One mip level while a DDS file is read.
struct Level {
    w: u32,
    h: u32,
    d: u32,
    /// One face, in the source layout.
    source_size: u64,
    /// One face, in the target format.
    target_size: u64,
}

/// Returns the mip levels that are all in the file: as many as the header
/// says, at most the full chain for the largest side, and cut at the first
/// that runs past the end. Also returns the size of one face's levels in the
/// file.
fn complete_levels(
    image: &TextureImage,
    header: &DdsHeader,
    legacy: Legacy,
    data_offset: usize,
    file_size: usize,
) -> (Vec<Level>, u64) {
    let wanted = if header.flags & DDSD_MIPMAPCOUNT != 0 && header.mip_count > 0 {
        header.mip_count
    } else {
        1
    };
    let full_chain = image.width.max(image.height).max(image.depth).ilog2() + 1;
    let faces = u64::from(image.faces);
    let mut levels = Vec::new();
    let mut per_face = 0u64;
    for m in 0..wanted.min(full_chain) {
        let w = (image.width >> m).max(1);
        let h = (image.height >> m).max(1);
        let d = if image.kind == TextureKind::Volume {
            (image.depth >> m).max(1)
        } else {
            1
        };
        let target_size = mip_data_size(image.format, w, h).wrapping_mul(u64::from(d));
        let source_size = if legacy.expands() {
            (u64::from(w) * u64::from(h))
                .wrapping_mul(u64::from(d))
                .wrapping_mul(u64::from(legacy.source_bytes_per_pixel()))
        } else {
            target_size
        };
        let end = (data_offset as u64)
            .wrapping_add(per_face.wrapping_add(source_size).wrapping_mul(faces));
        if end > file_size as u64 {
            break; // truncated chain: keep the complete mips
        }
        per_face += source_size;
        levels.push(Level {
            w,
            h,
            d,
            source_size,
            target_size,
        });
    }
    (levels, per_face)
}

/// Parses a DDS file. Uncompressed legacy formats (24-bit, 16-bit, A8, A8L8)
/// are expanded to BGRA8, and L8 becomes G8. Truncated mip chains are cut at
/// the last complete mip.
pub fn read_dds(file: &[u8]) -> Result<TextureImage, DdsError> {
    let header = DdsHeader::read(file)?;
    let mut img = TextureImage {
        height: header.height,
        width: header.width,
        ..TextureImage::default()
    };
    if img.width == 0 || img.height == 0 || img.width > 16384 || img.height > 16384 {
        return Err(DdsError::BadDimensions);
    }
    if header.caps2 & DDSCAPS2_CUBEMAP != 0 {
        img.kind = TextureKind::Cube;
        img.faces = 6;
    } else if header.caps2 & DDSCAPS2_VOLUME != 0 && header.depth > 1 {
        img.kind = TextureKind::Volume;
        img.depth = header.depth;
    }

    let (source, data_offset) = if header.pf_flags & DDPF_FOURCC != 0 {
        let source = four_cc_format(header.four_cc, file, &mut img.kind, &mut img.faces)?;
        let offset = if header.four_cc == four_cc(b"DX10") {
            148
        } else {
            128
        };
        (source, offset)
    } else {
        (uncompressed_format(&header)?, 128)
    };
    img.format = source.format;
    img.source_format = source.name;
    img.has_alpha = source.has_alpha;
    let legacy = source.legacy;

    // DDS stores cube maps face-major (all mips of face 0, then face 1, ...).
    // Noolith stores them mip-major, so the per-mip offsets are gathered first.
    let (levels, per_face) = complete_levels(&img, &header, legacy, data_offset, file.len());
    if levels.is_empty() {
        return Err(DdsError::NoCompleteMip);
    }

    let faces = u64::from(img.faces);
    let total: u64 = levels.iter().map(|l| l.target_size * faces).sum();
    img.data = vec![0u8; total as usize];
    let mut out = 0usize;
    let mut mip_source_offset = 0usize;
    for l in &levels {
        img.mips.push(NtexMip {
            width: l.w,
            height: l.h,
            depth: l.d,
            reserved: 0,
            data_size: l.target_size * faces,
        });
        let target_size = l.target_size as usize;
        for face in 0..img.faces as usize {
            let from = data_offset + face * per_face as usize + mip_source_offset;
            let dst = &mut img.data[out..out + target_size];
            if legacy.expands() {
                expand_to_bgra(legacy, &file[from..from + l.source_size as usize], dst);
            } else {
                dst.copy_from_slice(&file[from..from + target_size]);
            }
            out += target_size;
        }
        mip_source_offset += l.source_size as usize;
    }
    Ok(img)
}

/// Reads a string of at most `max` bytes that ends at a zero byte, and returns
/// it with how many bytes it took with that zero.
fn read_string(p: &[u8], max: usize) -> (String, usize) {
    let max = max.min(p.len());
    let n = p[..max].iter().position(|&c| c == 0).unwrap_or(max);
    (from_game_bytes(&p[..n]), (n + 1).min(max))
}

/// Parses a binary `.thm` file. Returns nothing if it isn't one.
pub fn read_thm(file: &[u8]) -> Option<TextureParams> {
    // Chunked: {u32 id, u32 size, data}. See OpenXRay
    // Layers/xrRender/ETextureParams.cpp.
    const PARAMS: u32 = 0x0812;
    const TYPE: u32 = 0x0814;
    const DETAIL: u32 = 0x0815;
    const MATERIAL: u32 = 0x0816;
    const BUMP: u32 = 0x0817;
    let mut params = TextureParams::default();
    let mut saw_params = false;
    let mut rest = file;
    while let Some((head, after)) = rest.split_first_chunk::<8>() {
        let id = u32_at(head, 0) & 0x7FFF_FFFF;
        let size = u32_at(head, 4) as usize;
        let (p, after) = after.split_at_checked(size)?;
        match id {
            PARAMS => saw_params = size >= 32,
            TYPE if size >= 4 => params.thm_type = Some(u32_at(p, 0)),
            DETAIL => {
                let (name, used) = read_string(p, size);
                params.detail_name = name;
                if size >= used + 4 {
                    params.detail_scale = f32::from_bits(u32_at(p, used));
                }
            }
            MATERIAL if size >= 8 => {
                params.material = Some(u32_at(p, 0) as f32 + f32::from_bits(u32_at(p, 4)));
            }
            // float virtual height, u32 mode (2 = use, 3 = use parallax) and name.
            BUMP if size >= 8 && matches!(u32_at(p, 4), 2 | 3) => {
                params.bump_name = read_string(&p[8..], size - 8).0;
            }
            _ => {}
        }
        rest = after;
    }
    saw_params.then_some(params)
}

/// Decides the role from the texture's game path (such as
/// "textures\wood\wood_board1_bump") and THM type.
pub fn guess_texture_role(
    game_path: &str,
    params: Option<&TextureParams>,
    kind: TextureKind,
) -> TextureRole {
    let mut p = lower(game_path).replace('/', "\\");
    if let Some(dot) = p.rfind('.')
        && !p[dot..].contains('\\')
    {
        p.truncate(dot);
    }
    let file = &p[p.rfind('\\').map_or(0, |slash| slash + 1)..];
    let thm_type = params.and_then(|params| params.thm_type);

    if p.ends_with("_bump#") {
        return TextureRole::BumpError;
    }
    if p.ends_with("_bump") || thm_type == Some(2) {
        return TextureRole::Bump;
    }
    if thm_type == Some(3)
        || file.contains("normal")
        || file.contains("_nmap")
        || file.contains("bump")
    {
        return TextureRole::Normal;
    }
    if p.starts_with("levels\\") && file.starts_with("lmap#") {
        return TextureRole::Lightmap;
    }
    if kind == TextureKind::Cube || p.starts_with("textures\\sky\\") {
        return TextureRole::Sky;
    }
    if p.starts_with("textures\\ui\\") || p.starts_with("textures\\intro\\") {
        return TextureRole::Ui;
    }
    if p.starts_with("textures\\detail\\") {
        return TextureRole::Detail;
    }
    if p.ends_with("_mask") || p.ends_with("_lm") {
        return TextureRole::Mask;
    }
    TextureRole::Diffuse
}

/// Returns whether sRGB decoding applies: to colour roles only.
pub fn is_srgb_role(role: TextureRole) -> bool {
    matches!(
        role,
        TextureRole::Diffuse | TextureRole::Detail | TextureRole::Sky | TextureRole::Ui
    )
}

/// Returns the image as a `.ntex` file.
pub fn write_ntex(image: &TextureImage, role: TextureRole) -> Vec<u8> {
    let srgb = if is_srgb_role(role) {
        NTEX_FLAG_SRGB
    } else {
        0
    };
    let alpha = if image.has_alpha {
        NTEX_FLAG_HAS_ALPHA
    } else {
        0
    };
    let flags = srgb | alpha;
    let mut out =
        Vec::with_capacity(NTEX_HEADER_SIZE + image.mips.len() * NTEX_MIP_SIZE + image.data.len());
    let header = [
        NTEX_MAGIC,
        NTEX_VERSION,
        image.format as u32,
        image.kind as u32,
        image.width,
        image.height,
        image.depth,
        image.faces,
        image.mips.len() as u32,
        flags,
        role as u32,
        0,
        0,
        0,
        0,
        0,
    ];
    for field in header {
        out.extend_from_slice(&field.to_le_bytes());
    }
    for mip in &image.mips {
        for field in [mip.width, mip.height, mip.depth, mip.reserved] {
            out.extend_from_slice(&field.to_le_bytes());
        }
        out.extend_from_slice(&mip.data_size.to_le_bytes());
    }
    out.extend_from_slice(&image.data);
    out
}

impl PixelFormat {
    /// Whether the format is in 4x4 blocks (BC1 to BC7).
    pub fn is_block_compressed(self) -> bool {
        matches!(
            self,
            PixelFormat::Bc1
                | PixelFormat::Bc2
                | PixelFormat::Bc3
                | PixelFormat::Bc4
                | PixelFormat::Bc5
                | PixelFormat::Bc7
        )
    }
}

/// A `.ntex` file, read: the image as it was written, its role, and whether
/// its colour is sRGB.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ntex {
    /// The image, with its pixel data mip-major as in the file (`source_format`
    /// is empty: the file doesn't keep it).
    pub image: TextureImage,
    pub role: TextureRole,
    pub srgb: bool,
}

/// Why a `.ntex` file could not be read. The messages are the Unreal loader's
/// where it has them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NtexError {
    /// The file is shorter than a header.
    TooSmall,
    /// The file doesn't start with "NTEX".
    NotNtex,
    /// A version this reader doesn't know: the version.
    OtherVersion(u32),
    /// A pixel format this version doesn't know: its number.
    UnknownFormat(u32),
    /// A kind of texture this version doesn't know: its number.
    UnknownKind(u32),
    /// A role this version doesn't know: its number.
    UnknownRole(u32),
    /// A cube map without six faces: how many it has.
    CubeFaces(u32),
    /// A side of 0, no mips, or more than 16 of them.
    BadDimensions,
    /// A block-compressed texture whose sides aren't multiples of 4.
    NotBlocks { width: u32, height: u32 },
    /// The file ends inside the mip table.
    TruncatedMips,
    /// The file ends before the mips' data.
    TruncatedData,
}

impl fmt::Display for NtexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NtexError::TooSmall => f.write_str("file too small"),
            NtexError::NotNtex => f.write_str("not a .ntex file"),
            NtexError::OtherVersion(version) => write!(
                f,
                "unsupported .ntex version {version} (expected {NTEX_VERSION}); reconvert the game data"
            ),
            NtexError::UnknownFormat(format) => write!(f, "unknown pixel format {format}"),
            NtexError::UnknownKind(kind) => write!(f, "unknown texture kind {kind}"),
            NtexError::UnknownRole(role) => write!(f, "unknown texture role {role}"),
            NtexError::CubeFaces(faces) => write!(f, "cube map with {faces} faces"),
            NtexError::BadDimensions => f.write_str("bad dimensions or mip count"),
            NtexError::NotBlocks { width, height } => write!(
                f,
                "block-compressed texture size {width}x{height} is not a multiple of 4"
            ),
            NtexError::TruncatedMips => f.write_str("truncated mip table"),
            NtexError::TruncatedData => f.write_str("truncated pixel data"),
        }
    }
}

impl std::error::Error for NtexError {}

/// Reads only the dimensions from a `.ntex` file's 64-byte header, without
/// checking or copying its mip table and pixel data.
pub fn read_ntex_dimensions(ntex: &[u8]) -> Result<(u32, u32), NtexError> {
    let header = ntex
        .first_chunk::<NTEX_HEADER_SIZE>()
        .ok_or(NtexError::TooSmall)?;
    let words = header.as_chunks::<4>().0;
    let field = |index: usize| u32::from_le_bytes(words[index]);
    if field(0) != NTEX_MAGIC {
        return Err(NtexError::NotNtex);
    }
    if field(1) != NTEX_VERSION {
        return Err(NtexError::OtherVersion(field(1)));
    }
    let format = PixelFormat::from_u32(field(2))
        .filter(|format| *format != PixelFormat::Unknown)
        .ok_or(NtexError::UnknownFormat(field(2)))?;
    let kind = TextureKind::from_u32(field(3)).ok_or(NtexError::UnknownKind(field(3)))?;
    let (width, height, faces, mip_count) = (field(4), field(5), field(7), field(8));
    let _role = TextureRole::from_u32(field(10)).ok_or(NtexError::UnknownRole(field(10)))?;
    if kind == TextureKind::Cube && faces != 6 {
        return Err(NtexError::CubeFaces(faces));
    }
    if width == 0 || height == 0 || mip_count == 0 || mip_count > 16 {
        return Err(NtexError::BadDimensions);
    }
    if format.is_block_compressed() && (width % 4 != 0 || height % 4 != 0) {
        return Err(NtexError::NotBlocks { width, height });
    }
    Ok((width, height))
}

/// Reads a `.ntex` file as `write_ntex` writes it, checking it as Unreal's
/// loader did (`FNoolithTextureLoader::LoadFromMemory`,
/// NoolithTextureLoader.cpp on the `unreal-last` branch). What that loader
/// refused because Unreal couldn't draw it (volumes, a format the platform
/// lacks) is read here: the front end decides what it draws.
pub fn read_ntex(ntex: &[u8]) -> Result<Ntex, NtexError> {
    let header = ntex
        .first_chunk::<NTEX_HEADER_SIZE>()
        .ok_or(NtexError::TooSmall)?;
    let words = header.as_chunks::<4>().0;
    let field = |index: usize| u32::from_le_bytes(words[index]);
    if field(0) != NTEX_MAGIC {
        return Err(NtexError::NotNtex);
    }
    if field(1) != NTEX_VERSION {
        return Err(NtexError::OtherVersion(field(1)));
    }
    let format = PixelFormat::from_u32(field(2))
        .filter(|format| *format != PixelFormat::Unknown)
        .ok_or(NtexError::UnknownFormat(field(2)))?;
    let kind = TextureKind::from_u32(field(3)).ok_or(NtexError::UnknownKind(field(3)))?;
    let (width, height, depth, faces, mip_count, flags) =
        (field(4), field(5), field(6), field(7), field(8), field(9));
    let role = TextureRole::from_u32(field(10)).ok_or(NtexError::UnknownRole(field(10)))?;
    if kind == TextureKind::Cube && faces != 6 {
        return Err(NtexError::CubeFaces(faces));
    }
    if width == 0 || height == 0 || mip_count == 0 || mip_count > 16 {
        return Err(NtexError::BadDimensions);
    }
    if format.is_block_compressed() && (width % 4 != 0 || height % 4 != 0) {
        return Err(NtexError::NotBlocks { width, height });
    }
    let table_end = NTEX_HEADER_SIZE + mip_count as usize * NTEX_MIP_SIZE;
    let table = ntex
        .get(NTEX_HEADER_SIZE..table_end)
        .ok_or(NtexError::TruncatedMips)?;
    let mips: Vec<NtexMip> = table
        .as_chunks::<NTEX_MIP_SIZE>()
        .0
        .iter()
        .map(|entry| {
            let words = entry.as_chunks::<4>().0;
            let word = |index: usize| u32::from_le_bytes(words[index]);
            NtexMip {
                width: word(0),
                height: word(1),
                depth: word(2),
                reserved: word(3),
                data_size: u64::from(word(4)) | (u64::from(word(5)) << 32),
            }
        })
        .collect();
    let data_size = mips
        .iter()
        .try_fold(0u64, |sum, mip| sum.checked_add(mip.data_size))
        .ok_or(NtexError::TruncatedData)?;
    let data = usize::try_from(data_size)
        .ok()
        .and_then(|size| ntex.get(table_end..table_end.checked_add(size)?))
        .ok_or(NtexError::TruncatedData)?;
    Ok(Ntex {
        image: TextureImage {
            format,
            kind,
            width,
            height,
            depth,
            faces,
            mips,
            data: data.to_vec(),
            has_alpha: flags & NTEX_FLAG_HAS_ALPHA != 0,
            source_format: String::new(),
        },
        role,
        srgb: flags & NTEX_FLAG_SRGB != 0,
    })
}

impl PixelFormat {
    /// Returns the format a `.ntex` file's number stands for, if it is one.
    pub fn from_u32(value: u32) -> Option<PixelFormat> {
        PixelFormat::ALL
            .into_iter()
            .find(|format| *format as u32 == value)
    }

    /// Every format, in the order of their numbers.
    const ALL: [PixelFormat; 11] = [
        PixelFormat::Unknown,
        PixelFormat::Bc1,
        PixelFormat::Bc2,
        PixelFormat::Bc3,
        PixelFormat::Bc4,
        PixelFormat::Bc5,
        PixelFormat::Bc7,
        PixelFormat::Bgra8,
        PixelFormat::Rgba8,
        PixelFormat::G8,
        PixelFormat::Rgba16F,
    ];

    /// `ToString(PixelFormat)`.
    pub fn name(self) -> &'static str {
        match self {
            PixelFormat::Bc1 => "BC1",
            PixelFormat::Bc2 => "BC2",
            PixelFormat::Bc3 => "BC3",
            PixelFormat::Bc4 => "BC4",
            PixelFormat::Bc5 => "BC5",
            PixelFormat::Bc7 => "BC7",
            PixelFormat::Bgra8 => "BGRA8",
            PixelFormat::Rgba8 => "RGBA8",
            PixelFormat::G8 => "G8",
            PixelFormat::Rgba16F => "RGBA16F",
            PixelFormat::Unknown => "unknown",
        }
    }
}

impl TextureKind {
    /// Returns the kind a `.ntex` file's number stands for, if it is one.
    pub fn from_u32(value: u32) -> Option<TextureKind> {
        [
            TextureKind::Texture2D,
            TextureKind::Cube,
            TextureKind::Volume,
        ]
        .into_iter()
        .find(|kind| *kind as u32 == value)
    }

    /// `ToString(TextureKind)`.
    pub fn name(self) -> &'static str {
        match self {
            TextureKind::Texture2D => "2d",
            TextureKind::Cube => "cube",
            TextureKind::Volume => "volume",
        }
    }
}

impl TextureRole {
    /// Returns the role a `.ntex` file's number stands for, if it is one.
    pub fn from_u32(value: u32) -> Option<TextureRole> {
        TextureRole::ALL
            .into_iter()
            .find(|role| *role as u32 == value)
    }

    /// Every role, in the order of their numbers.
    const ALL: [TextureRole; 9] = [
        TextureRole::Diffuse,
        TextureRole::Bump,
        TextureRole::BumpError,
        TextureRole::Lightmap,
        TextureRole::Mask,
        TextureRole::Detail,
        TextureRole::Sky,
        TextureRole::Ui,
        TextureRole::Normal,
    ];

    /// `ToString(TextureRole)`.
    pub fn name(self) -> &'static str {
        match self {
            TextureRole::Diffuse => "diffuse",
            TextureRole::Bump => "bump",
            TextureRole::BumpError => "bump_error",
            TextureRole::Lightmap => "lightmap",
            TextureRole::Mask => "mask",
            TextureRole::Detail => "detail",
            TextureRole::Sky => "sky",
            TextureRole::Ui => "ui",
            TextureRole::Normal => "normal",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Makes a DDS file with a FourCC and `payload` bytes that count up from zero
    /// (the C++ tests' `MakeDds`).
    fn make_dds(w: u32, h: u32, mips: u32, code: &[u8; 4], caps2: u32, payload: usize) -> Vec<u8> {
        let mut f = vec![0u8; 128 + payload];
        let mut put = |o: usize, v: u32| f[o..o + 4].copy_from_slice(&v.to_le_bytes());
        put(0, four_cc(b"DDS "));
        put(4, 124);
        put(8, 0x1007 | if mips > 1 { 0x20000 } else { 0 });
        put(12, h);
        put(16, w);
        put(28, mips);
        put(76, 32);
        put(80, 0x4);
        put(84, four_cc(code));
        put(112, caps2);
        for i in 0..payload {
            f[128 + i] = i as u8;
        }
        f
    }

    /// Makes the same file with its pixel format said by flags, bit count and
    /// masks, not a FourCC.
    fn make_legacy(
        w: u32,
        h: u32,
        flags: u32,
        bits: u32,
        masks: [u32; 4],
        payload: usize,
    ) -> Vec<u8> {
        let mut f = make_dds(w, h, 1, &[0; 4], 0, payload);
        for (o, v) in [
            (80, flags),
            (88, bits),
            (92, masks[0]),
            (96, masks[1]),
            (100, masks[2]),
            (104, masks[3]),
        ] {
            f[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
        f
    }

    #[test]
    fn dds() {
        // 8x8 DXT1 with 4 mips: 32 + 8 + 8 + 8 bytes.
        let a = read_dds(&make_dds(8, 8, 4, b"DXT1", 0, 56)).unwrap();
        assert!(
            a.format == PixelFormat::Bc1
                && a.mips.len() == 4
                && a.mips[1].width == 4
                && a.mips[3].width == 1
                && a.data.len() == 56,
            "DDS: DXT1 mip chain"
        );

        // A truncated chain keeps complete mips only.
        let b = read_dds(&make_dds(8, 8, 4, b"DXT1", 0, 45)).unwrap();
        assert_eq!(b.mips.len(), 2, "DDS: truncated mip chain is cut");

        // A cube map is reordered from face-major to mip-major: 4x4 DXT5, 2 mips (16 +
        // 16 bytes per face). Mip 1 of face 0 starts at source offset 16, and in the
        // output it follows the six mip-0 faces.
        let c = read_dds(&make_dds(4, 4, 2, b"DXT5", 0x200 | 0xFC00, 6 * 32)).unwrap();
        assert!(
            c.kind == TextureKind::Cube
                && c.faces == 6
                && c.data.len() == 192
                && c.data[96] == 16
                && c.data[16] == 32,
            "DDS: cube map mip-major layout"
        );

        // An 8-bit luminance image is kept as it is (G8): 4x4 with one more mip, 16 + 4
        // bytes.
        let mut luminance = make_dds(4, 4, 2, &[0; 4], 0, 20);
        luminance[80..84].copy_from_slice(&0x20000u32.to_le_bytes());
        luminance[88..92].copy_from_slice(&8u32.to_le_bytes());
        let l = read_dds(&luminance).unwrap();
        assert!(
            l.format == PixelFormat::G8
                && l.source_format == "L8"
                && l.mips.len() == 2
                && l.data.len() == 20
                && l.data[0] == 0
                && l.data[5] == 5
                && l.data[19] == 19,
            "DDS: L8 is passed through as G8"
        );

        let ntex = write_ntex(&a, TextureRole::Diffuse);
        assert_eq!(
            read_ntex_dimensions(&ntex[..NTEX_HEADER_SIZE]),
            Ok((8, 8)),
            "NTEX: dimensions read from the 64-byte header alone"
        );
        assert_eq!(u32_at(&ntex, 0), NTEX_MAGIC);
        assert_eq!(u32_at(&ntex, 32), 4, "NTEX: mip count");
        assert!(u32_at(&ntex, 36) & NTEX_FLAG_SRGB != 0);
        assert_eq!(
            ntex.len(),
            NTEX_HEADER_SIZE + 4 * NTEX_MIP_SIZE + 56,
            "NTEX: header and size"
        );
        // The second mip's entry: 4x4, depth 1, 8 bytes.
        assert_eq!(
            &ntex[NTEX_HEADER_SIZE + NTEX_MIP_SIZE..NTEX_HEADER_SIZE + 2 * NTEX_MIP_SIZE],
            &[
                4, 0, 0, 0, 4, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0
            ]
        );

        assert!(
            guess_texture_role(
                "textures\\wood\\wood_board1_bump.dds",
                None,
                TextureKind::Texture2D
            ) == TextureRole::Bump
                && guess_texture_role(
                    "textures\\wood\\wood_board1_bump#.dds",
                    None,
                    TextureKind::Texture2D
                ) == TextureRole::BumpError
                && guess_texture_role("levels\\zaton\\lmap#1_1.dds", None, TextureKind::Texture2D)
                    == TextureRole::Lightmap,
            "texture roles from names"
        );
    }

    #[test]
    fn dds_errors() {
        assert_eq!(read_dds(b"DDS "), Err(DdsError::NotDds));
        let mut bad = make_dds(4, 4, 1, b"DXT1", 0, 8);
        bad[4] = 100;
        assert_eq!(read_dds(&bad), Err(DdsError::BadHeaderSize));
        assert_eq!(
            read_dds(&make_dds(0, 4, 1, b"DXT1", 0, 8)),
            Err(DdsError::BadDimensions)
        );
        assert_eq!(
            read_dds(&make_dds(4, 4, 1, b"DXT1", 0, 7)),
            Err(DdsError::NoCompleteMip)
        );
        assert_eq!(
            read_dds(&make_dds(4, 4, 1, b"XYZW", 0, 8)),
            Err(DdsError::UnsupportedFourCc("XYZW".to_string()))
        );
        assert_eq!(
            read_dds(&make_dds(4, 4, 1, &[36, 0, 0, 0], 0, 8)),
            Err(DdsError::UnsupportedFourCc("36".to_string()))
        );
        assert_eq!(
            read_dds(&make_dds(4, 4, 1, b"DX10", 0, 8)),
            Err(DdsError::TruncatedDx10Header)
        );
        assert_eq!(
            read_dds(&make_legacy(4, 4, 0x40, 8, [0; 4], 64)),
            Err(DdsError::UnsupportedLayout(8))
        );
    }

    #[test]
    fn dds_legacy_layouts() {
        // 16-bit 5:6:5, one pixel of pure red and one of pure blue.
        let mut file = make_legacy(2, 1, 0x40, 16, [0xF800, 0x07E0, 0x001F, 0], 4);
        file[128..132].copy_from_slice(&[0x00, 0xF8, 0x1F, 0x00]);
        let image = read_dds(&file).unwrap();
        assert!(
            image.format == PixelFormat::Bgra8
                && image.source_format == "R5G6B5"
                && !image.has_alpha
        );
        assert_eq!(image.data, [0, 0, 255, 255, 255, 0, 0, 255]);

        // 4:4:4:4 expands each nibble to a byte.
        let mut file = make_legacy(1, 1, 0x41, 16, [0x0F00, 0x00F0, 0x000F, 0xF000], 2);
        file[128..130].copy_from_slice(&[0x5A, 0xF0]);
        let image = read_dds(&file).unwrap();
        assert!(image.source_format == "A4R4G4B4" && image.has_alpha);
        assert_eq!(image.data, [170, 85, 0, 255]);

        // 32 bits without alpha: the fourth byte is not kept.
        let file = make_legacy(
            1,
            1,
            0x40,
            32,
            [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0],
            4,
        );
        let image = read_dds(&file).unwrap();
        assert!(image.source_format == "X8R8G8B8" && !image.has_alpha);
        assert_eq!(image.data, [0, 1, 2, 255]);

        // Alpha alone is white with that alpha, and luminance with alpha is grey with
        // it.
        let image = read_dds(&make_legacy(2, 1, 0x2, 8, [0; 4], 2)).unwrap();
        assert_eq!(image.data, [255, 255, 255, 0, 255, 255, 255, 1]);
        let image = read_dds(&make_legacy(1, 1, 0x20000, 16, [0; 4], 2)).unwrap();
        assert_eq!(image.data, [0, 0, 0, 1]);
    }

    #[test]
    fn thm() {
        let mut file = Vec::new();
        let mut chunk = |id: u32, data: &[u8]| {
            file.extend_from_slice(&id.to_le_bytes());
            file.extend_from_slice(&(data.len() as u32).to_le_bytes());
            file.extend_from_slice(data);
        };
        chunk(0x0812, &[0; 32]);
        chunk(0x0814, &2u32.to_le_bytes());
        chunk(
            0x0815,
            &[b"detail\\detail_grnd\0".as_slice(), &4.5f32.to_le_bytes()].concat(),
        );
        chunk(
            0x0816,
            &[3u32.to_le_bytes(), 0.25f32.to_le_bytes()].concat(),
        );
        chunk(
            0x0817,
            &[
                &0.05f32.to_le_bytes(),
                &2u32.to_le_bytes(),
                b"wood\\wood_bump\0".as_slice(),
            ]
            .concat(),
        );
        let params = read_thm(&file).unwrap();
        assert_eq!(params.thm_type, Some(2));
        assert_eq!(params.detail_name, "detail\\detail_grnd");
        assert_eq!(params.detail_scale, 4.5);
        assert_eq!(params.material, Some(3.25));
        assert_eq!(params.bump_name, "wood\\wood_bump");
        assert_eq!(
            guess_texture_role(
                "textures\\wood\\wood",
                Some(&params),
                TextureKind::Texture2D
            ),
            TextureRole::Bump
        );

        // Without the parameters chunk it is not a THM, and nor is a file whose chunk
        // runs past its end.
        assert_eq!(read_thm(&file[40..]), None);
        assert_eq!(read_thm(&file[..file.len() - 1]), None);
        assert_eq!(read_thm(&[]), None);
    }

    #[test]
    fn roles() {
        let role = |path: &str, kind: TextureKind| guess_texture_role(path, None, kind);
        assert_eq!(
            role("Textures/Sky/sky_1_cube.dds", TextureKind::Texture2D),
            TextureRole::Sky
        );
        assert_eq!(
            role("textures\\act\\act_face", TextureKind::Cube),
            TextureRole::Sky
        );
        assert_eq!(
            role("textures\\ui\\ui_common", TextureKind::Texture2D),
            TextureRole::Ui
        );
        assert_eq!(
            role(
                "textures\\detail\\detail_grnd_grass",
                TextureKind::Texture2D
            ),
            TextureRole::Detail
        );
        assert_eq!(
            role(
                "textures\\terrain\\terrain_zaton_mask",
                TextureKind::Texture2D
            ),
            TextureRole::Mask
        );
        assert_eq!(
            role("textures\\water\\water_normal", TextureKind::Texture2D),
            TextureRole::Normal
        );
        assert_eq!(
            role("textures\\a.b\\wood", TextureKind::Texture2D),
            TextureRole::Diffuse
        );
        assert!(is_srgb_role(TextureRole::Ui) && !is_srgb_role(TextureRole::Bump));
        assert_eq!(
            (
                PixelFormat::Rgba16F.name(),
                TextureKind::Volume.name(),
                TextureRole::BumpError.name()
            ),
            ("RGBA16F", "volume", "bump_error")
        );
    }

    /// An image of the format with a mip per halving down to 1x1, every byte
    /// its offset's low bits.
    fn mipped(format: PixelFormat, kind: TextureKind, side: u32, faces: u32) -> TextureImage {
        let block = matches!(format, PixelFormat::Bc1 | PixelFormat::Bc4);
        let mut image = TextureImage {
            format,
            kind,
            width: side,
            height: side,
            faces,
            has_alpha: true,
            ..TextureImage::default()
        };
        let mut size = side;
        while size > 0 {
            let blocks = u64::from(size.div_ceil(4));
            let bytes = if block {
                blocks * blocks * 8
            } else {
                u64::from(size * size * 4)
            };
            image.mips.push(NtexMip {
                width: size,
                height: size,
                depth: 1,
                reserved: 0,
                data_size: bytes * u64::from(faces),
            });
            size /= 2;
        }
        let total: u64 = image.mips.iter().map(|mip| mip.data_size).sum();
        image.data = (0..total).map(|i| i as u8).collect();
        image
    }

    #[test]
    fn ntex_reads_back_what_was_written() {
        for (image, role) in [
            (
                mipped(PixelFormat::Bc1, TextureKind::Texture2D, 64, 1),
                TextureRole::Diffuse,
            ),
            (
                mipped(PixelFormat::Rgba8, TextureKind::Cube, 16, 6),
                TextureRole::Sky,
            ),
            (
                mipped(PixelFormat::Bc4, TextureKind::Texture2D, 8, 1),
                TextureRole::Mask,
            ),
        ] {
            let read = read_ntex(&write_ntex(&image, role)).unwrap();
            assert_eq!(read.image, image);
            assert_eq!(read.role, role);
            assert_eq!(read.srgb, is_srgb_role(role));
        }
        // Bytes after the mips' data are left alone.
        let image = mipped(PixelFormat::G8, TextureKind::Texture2D, 2, 1);
        let mut file = write_ntex(&image, TextureRole::Lightmap);
        file.push(9);
        assert_eq!(read_ntex(&file).unwrap().image.data, image.data);
    }

    #[test]
    fn ntex_reader_refuses_what_unreal_refuses() {
        let file = write_ntex(
            &mipped(PixelFormat::Bc7, TextureKind::Texture2D, 8, 1),
            TextureRole::Diffuse,
        );
        let changed = |at: usize, value: u32| {
            let mut copy = file.clone();
            copy[at..at + 4].copy_from_slice(&value.to_le_bytes());
            read_ntex(&copy)
        };
        assert_eq!(read_ntex(&file[..63]), Err(NtexError::TooSmall));
        assert_eq!(changed(0, 0), Err(NtexError::NotNtex));
        assert_eq!(changed(4, 2), Err(NtexError::OtherVersion(2)));
        assert_eq!(changed(8, 0), Err(NtexError::UnknownFormat(0)));
        assert_eq!(changed(8, 11), Err(NtexError::UnknownFormat(11)));
        assert_eq!(changed(12, 3), Err(NtexError::UnknownKind(3)));
        assert_eq!(changed(12, 1), Err(NtexError::CubeFaces(1)));
        assert_eq!(changed(16, 0), Err(NtexError::BadDimensions));
        assert_eq!(changed(32, 17), Err(NtexError::BadDimensions));
        assert_eq!(
            changed(16, 6),
            Err(NtexError::NotBlocks {
                width: 6,
                height: 8
            })
        );
        assert_eq!(changed(40, 9), Err(NtexError::UnknownRole(9)));
        assert_eq!(read_ntex(&file[..80]), Err(NtexError::TruncatedMips));
        assert_eq!(
            read_ntex(&file[..file.len() - 1]),
            Err(NtexError::TruncatedData)
        );
        assert_eq!(changed(64 + 16, u32::MAX), Err(NtexError::TruncatedData));
        assert_eq!(
            NtexError::NotBlocks {
                width: 6,
                height: 8
            }
            .to_string(),
            "block-compressed texture size 6x8 is not a multiple of 4"
        );
    }
}
