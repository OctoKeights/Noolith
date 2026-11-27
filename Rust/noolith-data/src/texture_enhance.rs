//! The optional quality pass applied while converting textures. The port of
//! `Converter/NoolithData/src/TextureEnhance.cpp`:
//! - A 2x upscale (bicubic, wrapping, since most game textures tile).
//! - A subtle unsharp mask and a slight contrast lift on colour textures.
//! - A fresh mip chain, encoded again to the source's block format.
//!
//! Normal and bump maps are only upscaled, as sharpening or contrast would bend
//! the normals. Cube maps, volumes, lightmaps, UI and mask textures are left as
//! they are.
//!
//! The block formats are packed and unpacked by `rustbcx`, the port of the
//! C++'s bc7enc_rdo.

use crate::cpp::clamp_f32;
use crate::texture::{
    NTEX_FLAG_HAS_ALPHA, NTEX_FLAG_SRGB, NTEX_HEADER_SIZE, NTEX_MAGIC, NTEX_MIP_SIZE, NTEX_VERSION,
    NtexMip, PixelFormat, TextureImage, TextureKind, TextureRole, mip_data_size,
};
use rustbcx::bc7decomp;
use rustbcx::bc7enc::{Bc7Enc, CompressBlockParams};
use rustbcx::rgbcx::{self, Bc1ApproxMode, Rgbcx};
use std::fmt;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};

/// The enhance pass on a graphics card, supplied by the engine's side (the CLI
/// has none). The callback gets the decoded top mip, and returns the finished,
/// block-compressed mip chain.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuTextureJob {
    /// The source size.
    pub width: u32,
    pub height: u32,
    /// The source pixels, RGBA8 as stored (sRGB stays sRGB).
    pub rgba: Vec<u8>,
    /// The integer upscale.
    pub scale: u32,
    /// True to apply the sharpening and contrast (colour textures only).
    pub colour: bool,
    pub sharpen: f32,
    pub contrast: f32,
    /// BC1, BC3, BC4 or BC5.
    pub format: PixelFormat,
    /// The mips to produce, from the upscaled top down.
    pub mip_count: u32,
}

/// What the graphics card made of a [`GpuTextureJob`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuTextureResult {
    /// The top mip's size.
    pub width: u32,
    pub height: u32,
    pub mips: Vec<NtexMip>,
    /// Mip-major blocks, as in `.ntex`.
    pub data: Vec<u8>,
}

/// Returns `None` when the graphics card can't do the job, and the texture is
/// then enhanced on the CPU.
pub type GpuTextureFn = dyn Fn(&GpuTextureJob) -> Option<GpuTextureResult> + Send + Sync;

#[derive(Clone)]
pub struct TextureEnhanceOptions {
    pub enabled: bool,
    /// The integer upscale factor (1 for no upscale).
    pub scale: u32,
    /// The unsharp mask amount on colour textures (0 for off).
    pub sharpen: f32,
    /// The contrast around mid grey on colour textures (1 for off).
    pub contrast: f32,
    /// Don't upscale beyond this width or height.
    pub max_size: u32,
    /// If set, used for BC1, BC3, BC4 and BC5 textures (BC7 and others are done on
    /// the CPU).
    pub gpu: Option<Arc<GpuTextureFn>>,
}

impl Default for TextureEnhanceOptions {
    fn default() -> TextureEnhanceOptions {
        TextureEnhanceOptions {
            enabled: true,
            scale: 2,
            sharpen: 0.5,
            contrast: 1.05,
            max_size: 4096,
            gpu: None,
        }
    }
}

/// Why a texture could not be enhanced or decoded. The messages are the C++'s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnhanceError {
    /// The top mip is smaller than its size says, or than its format needs.
    TruncatedMip,
    UnsupportedFormat,
    UnsupportedBlockFormat,
    /// Too short for a `.ntex` header.
    NotNtex,
    /// The magic number or version is not this one's.
    OtherNtexVersion,
    /// A cube map, a volume or a texture with no mips.
    NotTexture2D,
    /// The mip table runs past the end.
    TruncatedNtex,
    UnknownRole,
}

impl fmt::Display for EnhanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            EnhanceError::TruncatedMip => "enhance: truncated mip 0",
            EnhanceError::UnsupportedFormat => "enhance: unsupported format",
            EnhanceError::UnsupportedBlockFormat => "enhance: unsupported block format",
            EnhanceError::NotNtex => "not an .ntex file",
            EnhanceError::OtherNtexVersion => "not an .ntex file (or another version)",
            EnhanceError::NotTexture2D => "only 2D textures can be decoded",
            EnhanceError::TruncatedNtex => "truncated .ntex",
            EnhanceError::UnknownRole => "unknown texture role",
        })
    }
}

impl std::error::Error for EnhanceError {}

/// For the callers that still report errors as text.
impl From<EnhanceError> for String {
    fn from(error: EnhanceError) -> String {
        error.to_string()
    }
}

/// A pixel's red, green, blue and alpha, 0..1.
type Pixel = [f32; 4];

/// An image of RGBA floats, in the texture's stored space (sRGB stays sRGB).
#[derive(Clone)]
struct Rgba {
    width: u32,
    height: u32,
    /// Row by row.
    px: Vec<Pixel>,
}

impl Rgba {
    fn new(width: u32, height: u32, fill: f32) -> Rgba {
        Rgba {
            width,
            height,
            px: vec![[fill; 4]; width as usize * height as usize],
        }
    }

    fn index(&self, x: u32, y: u32) -> usize {
        y as usize * self.width as usize + x as usize
    }

    fn at(&self, x: u32, y: u32) -> Pixel {
        self.px[self.index(x, y)]
    }

    fn at_mut(&mut self, x: u32, y: u32) -> &mut Pixel {
        let at = self.index(x, y);
        &mut self.px[at]
    }
}

/// A byte as a value 0..1.
fn unit(byte: u8) -> f32 {
    f32::from(byte) / 255.0
}

/// The block encoders with the tables they make once (`InitEncoders`).
struct Encoders {
    rgbcx: Rgbcx,
    bc7: Bc7Enc,
}

fn encoders() -> &'static Encoders {
    static ENCODERS: OnceLock<Encoders> = OnceLock::new();
    ENCODERS.get_or_init(|| Encoders {
        rgbcx: Rgbcx::new(Bc1ApproxMode::Ideal),
        bc7: Bc7Enc::new(),
    })
}

fn is_block(format: PixelFormat) -> bool {
    matches!(
        format,
        PixelFormat::Bc1
            | PixelFormat::Bc2
            | PixelFormat::Bc3
            | PixelFormat::Bc4
            | PixelFormat::Bc5
            | PixelFormat::Bc7
    )
}

fn block_bytes(format: PixelFormat) -> usize {
    if matches!(format, PixelFormat::Bc1 | PixelFormat::Bc4) {
        8
    } else {
        16
    }
}

fn first8(block: &[u8]) -> &[u8; 8] {
    block[..8].try_into().expect("a block of 8 bytes")
}

fn first16(block: &[u8]) -> &[u8; 16] {
    block[..16].try_into().expect("a block of 16 bytes")
}

/// BC2 (DXT3): explicit 4-bit alpha and BC1 colour.
fn unpack_bc2(block: &[u8], out: &mut [[u8; 4]; 16]) {
    rgbcx::unpack_bc1(first8(&block[8..]), out, true, Bc1ApproxMode::Ideal);
    for i in 0..16 {
        let a = (block[i / 2] >> ((i & 1) * 4)) & 0xF;
        out[i][3] = a * 17;
    }
}

/// Decodes mip 0 of a 2D texture to RGBA floats.
fn decode(image: &TextureImage) -> Result<Rgba, EnhanceError> {
    // Checked before allocating, as the size comes from the file for a decoded
    // .ntex.
    let available = image.mips.first().map_or(0, |mip| mip.data_size);
    if image.width == 0
        || image.height == 0
        || available > image.data.len() as u64
        || available < mip_data_size(image.format, image.width, image.height)
    {
        return Err(EnhanceError::TruncatedMip);
    }
    // The C++ finds this out at the first pixel. It is checked here before the
    // image is made, for the same reason as the size.
    let supported = is_block(image.format)
        || matches!(
            image.format,
            PixelFormat::Bgra8 | PixelFormat::Rgba8 | PixelFormat::G8
        );
    if !supported {
        return Err(EnhanceError::UnsupportedFormat);
    }
    let mut img = Rgba::new(image.width, image.height, 1.0);
    let src = &image.data;
    let pixels = img.px.iter_mut();
    match image.format {
        PixelFormat::Bgra8 => {
            for (d, p) in pixels.zip(src.as_chunks::<4>().0) {
                *d = [unit(p[2]), unit(p[1]), unit(p[0]), unit(p[3])];
            }
        }
        PixelFormat::Rgba8 => {
            for (d, p) in pixels.zip(src.as_chunks::<4>().0) {
                *d = p.map(unit);
            }
        }
        PixelFormat::G8 => {
            for (d, &v) in pixels.zip(src) {
                d[..3].fill(unit(v));
            }
        }
        _ => decode_blocks(image, &mut img),
    }
    Ok(img)
}

/// Decodes the blocks of a block-compressed top mip into `img`.
fn decode_blocks(image: &TextureImage, img: &mut Rgba) {
    let bytes = block_bytes(image.format);
    let blocks_wide = img.width.div_ceil(4);
    let rows = image
        .data
        .chunks(bytes)
        .take((blocks_wide * img.height.div_ceil(4)) as usize);
    for (index, b) in rows.enumerate() {
        let (bx, by) = (index as u32 % blocks_wide, index as u32 / blocks_wide);
        let mut block = [[255u8; 4]; 16];
        match image.format {
            PixelFormat::Bc1 => {
                rgbcx::unpack_bc1(first8(b), &mut block, true, Bc1ApproxMode::Ideal);
            }
            PixelFormat::Bc2 => unpack_bc2(b, &mut block),
            PixelFormat::Bc3 => {
                rgbcx::unpack_bc3(first16(b), &mut block, Bc1ApproxMode::Ideal);
            }
            PixelFormat::Bc4 => rgbcx::unpack_bc4(first8(b), block.as_flattened_mut(), 4),
            PixelFormat::Bc5 => rgbcx::unpack_bc5(first16(b), block.as_flattened_mut(), 0, 1, 4),
            PixelFormat::Bc7 => {
                bc7decomp::unpack_bc7(first16(b), &mut block);
            }
            _ => {}
        }
        for (texel, from) in block.iter().enumerate() {
            let (x, y) = (bx * 4 + texel as u32 % 4, by * 4 + texel as u32 / 4);
            if x < img.width && y < img.height {
                *img.at_mut(x, y) = from.map(unit);
            }
        }
    }
}

/// Catmull-Rom cubic weights.
fn cubic_weights(t: f32) -> [f32; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [
        -0.5 * t3 + t2 - 0.5 * t,
        1.5 * t3 - 2.5 * t2 + 1.0,
        -1.5 * t3 + 2.0 * t2 + 0.5 * t,
        0.5 * t3 - 0.5 * t2,
    ]
}

fn upscale(input: &Rgba, scale: u32) -> Rgba {
    let mut out = Rgba::new(
        input.width.wrapping_mul(scale),
        input.height.wrapping_mul(scale),
        0.0,
    );
    let wrap = |v: i32, n: i32| ((v % n) + n) % n;
    for y in 0..out.height {
        let sy = (y as f32 + 0.5) / scale as f32 - 0.5;
        let iy = sy.floor() as i32;
        let wy = cubic_weights(sy - iy as f32);
        for x in 0..out.width {
            let sx = (x as f32 + 0.5) / scale as f32 - 0.5;
            let ix = sx.floor() as i32;
            let wx = cubic_weights(sx - ix as f32);
            let mut acc = [0.0f32; 4];
            for (j, weight_y) in wy.iter().enumerate() {
                let yy = wrap(iy - 1 + j as i32, input.height as i32);
                for (i, weight_x) in wx.iter().enumerate() {
                    let w = weight_x * weight_y;
                    let s = input.at(
                        wrap(ix - 1 + i as i32, input.width as i32) as u32,
                        yy as u32,
                    );
                    for (sum, v) in acc.iter_mut().zip(s) {
                        *sum += w * v;
                    }
                }
            }
            *out.at_mut(x, y) = acc.map(|v| clamp_f32(v, 0.0, 1.0));
        }
    }
    out
}

/// An unsharp mask (3x3 Gaussian) and contrast around 0.5, on RGB only, using
/// a rolling 3-row scratch buffer instead of cloning the whole image.
fn sharpen_and_contrast(img: &mut Rgba, amount: f32, contrast: f32) {
    if amount <= 0.0 && contrast == 1.0 {
        return;
    }
    let (w, h) = (img.width as usize, img.height as usize);
    if w == 0 || h == 0 {
        return;
    }
    let first_row = img.px[..w].to_vec();
    let mut prev_row = img.px[(h - 1) * w..h * w].to_vec();
    let mut curr_row = first_row.clone();
    let mut out_row = vec![[0.0f32; 4]; w];
    let k = [0.25f32, 0.5, 0.25];
    for y in 0..h {
        let next_row: &[Pixel] = if y + 1 < h {
            &img.px[(y + 1) * w..(y + 2) * w]
        } else {
            &first_row
        };
        let rows = [&prev_row[..], &curr_row[..], next_row];
        for (x, out) in out_row.iter_mut().enumerate() {
            let xm1 = if x == 0 { w - 1 } else { x - 1 };
            let xp1 = if x + 1 == w { 0 } else { x + 1 };
            let cols = [xm1, x, xp1];
            let mut blur = [0.0f32; 3];
            for (ry, &ky) in rows.iter().zip(&k) {
                for (&cx, &kx) in cols.iter().zip(&k) {
                    let w_xy = kx * ky;
                    let s = ry[cx];
                    for c in 0..3 {
                        blur[c] += w_xy * s[c];
                    }
                }
            }
            let s = curr_row[x];
            let mut d = s;
            for c in 0..3 {
                let mut v = s[c] + amount * (s[c] - blur[c]);
                v = 0.5 + (v - 0.5) * contrast;
                d[c] = clamp_f32(v, 0.0, 1.0);
            }
            *out = d;
        }
        prev_row.copy_from_slice(&curr_row);
        curr_row.copy_from_slice(next_row);
        img.px[y * w..(y + 1) * w].copy_from_slice(&out_row);
    }
}

fn downsample(input: &Rgba) -> Rgba {
    let mut out = Rgba::new((input.width / 2).max(1), (input.height / 2).max(1), 0.0);
    for y in 0..out.height {
        for x in 0..out.width {
            let mut acc = [0.0f32; 4];
            let mut n = 0;
            for j in 0..2 {
                for i in 0..2 {
                    let (xx, yy) = (
                        (input.width - 1).min(x * 2 + i),
                        (input.height - 1).min(y * 2 + j),
                    );
                    let s = input.at(xx, yy);
                    for (sum, v) in acc.iter_mut().zip(s) {
                        *sum += v;
                    }
                    n += 1;
                }
            }
            *out.at_mut(x, y) = acc.map(|v| v / n as f32);
        }
    }
    out
}

fn to_byte(v: f32) -> u8 {
    (clamp_f32(v, 0.0, 1.0) * 255.0).round() as u8
}

fn encode(img: &Rgba, format: PixelFormat, out: &mut Vec<u8>) -> Result<(), EnhanceError> {
    // Row by row, as the pixels are stored.
    let bytes = |pixel: &Pixel| pixel.map(to_byte);
    match format {
        format if is_block(format) => encode_blocks(img, format, out),
        PixelFormat::Bgra8 => {
            for [r, g, b, a] in img.px.iter().map(bytes) {
                out.extend_from_slice(&[b, g, r, a]);
            }
            Ok(())
        }
        PixelFormat::Rgba8 => {
            out.extend(img.px.iter().flat_map(bytes));
            Ok(())
        }
        PixelFormat::G8 => {
            out.extend(img.px.iter().map(|pixel| to_byte(pixel[0])));
            Ok(())
        }
        _ => Err(EnhanceError::UnsupportedFormat),
    }
}

/// Encodes an image to a block format, adding the blocks to `out`.
fn encode_blocks(img: &Rgba, format: PixelFormat, out: &mut Vec<u8>) -> Result<(), EnhanceError> {
    let encoders = encoders();
    let bc7 = CompressBlockParams::new();
    let (bw, bh, bytes) = (
        img.width.div_ceil(4),
        img.height.div_ceil(4),
        block_bytes(format),
    );
    for by in 0..bh {
        for bx in 0..bw {
            let mut block = [[0u8; 4]; 16];
            for py in 0..4u32 {
                for pxl in 0..4u32 {
                    // Small mips: repeat edge pixels into the block.
                    let (x, y) = (
                        (img.width - 1).min(bx * 4 + pxl),
                        (img.height - 1).min(by * 4 + py),
                    );
                    block[(py * 4 + pxl) as usize] = img.at(x, y).map(to_byte);
                }
            }
            let mut small = [0u8; 8];
            let mut encoded = [0u8; 16];
            match format {
                PixelFormat::Bc1 => encoders
                    .rgbcx
                    .encode_bc1(10, &mut small, &block, false, false, None),
                PixelFormat::Bc3 => encoders.rgbcx.encode_bc3(10, &mut encoded, &block),
                PixelFormat::Bc4 => rgbcx::encode_bc4(&mut small, block.as_flattened(), 4),
                PixelFormat::Bc5 => rgbcx::encode_bc5(&mut encoded, block.as_flattened(), 0, 1, 4),
                PixelFormat::Bc7 => {
                    encoders.bc7.compress_block(&mut encoded, &block, &bc7);
                }
                _ => return Err(EnhanceError::UnsupportedBlockFormat),
            }
            out.extend_from_slice(if bytes == 8 { &small } else { &encoded });
        }
    }
    Ok(())
}

/// Large textures need a lot of memory while being processed (16 bytes per
/// pixel, a few copies), so only a couple of them run at once.
struct BigJobs {
    running: Mutex<i32>,
    changed: Condvar,
}

static BIG_JOBS: BigJobs = BigJobs {
    running: Mutex::new(0),
    changed: Condvar::new(),
};

/// A big job's place among the two that may run, given back when it is dropped.
struct BigJob;

impl BigJob {
    fn acquire() -> BigJob {
        let mut running = BIG_JOBS
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        while *running >= 2 {
            running = BIG_JOBS
                .changed
                .wait(running)
                .unwrap_or_else(PoisonError::into_inner);
        }
        *running += 1;
        BigJob
    }
}

impl Drop for BigJob {
    fn drop(&mut self) {
        *BIG_JOBS
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner) -= 1;
        BIG_JOBS.changed.notify_one();
    }
}

fn has_transparent_texels(img: &Rgba) -> bool {
    img.px.iter().any(|pixel| pixel[3] < 0.5)
}

fn is_colour_role(role: TextureRole) -> bool {
    matches!(role, TextureRole::Diffuse | TextureRole::Detail)
}

fn is_upscale_role(role: TextureRole) -> bool {
    is_colour_role(role)
        || matches!(
            role,
            TextureRole::Bump | TextureRole::BumpError | TextureRole::Normal
        )
}

fn target_format_and_mips(
    image: &TextureImage,
    transparent: bool,
    scale: u32,
) -> (PixelFormat, usize) {
    // Uncompressed 32-bit world textures pack into BC1 (or BC3 with alpha);
    // BC1 with punch-through alpha and BC2 (which has no encoder) use BC3.
    let mut format = image.format;
    if matches!(format, PixelFormat::Bgra8 | PixelFormat::Rgba8) {
        format = if transparent {
            PixelFormat::Bc3
        } else {
            PixelFormat::Bc1
        };
    } else if format == PixelFormat::Bc2 || (format == PixelFormat::Bc1 && transparent) {
        format = PixelFormat::Bc3;
    }

    // Textures shipped without mips get a full mip chain down to 1x1; those
    // with mips keep their smallest level plus the new top level.
    let mip_count = if image.mips.len() == 1 {
        (image.width.max(image.height) * scale).ilog2() as usize + 1
    } else {
        image.mips.len() + usize::from(scale > 1)
    };
    (format, mip_count)
}

/// Enhances a texture. Returns true if the image was changed, and fails on
/// undecodable data.
pub fn enhance_texture(
    image: &mut TextureImage,
    role: TextureRole,
    options: &TextureEnhanceOptions,
) -> Result<bool, EnhanceError> {
    if !options.enabled
        || image.kind != TextureKind::Texture2D
        || image.faces != 1
        || image.depth != 1
        || !is_upscale_role(role)
        || image.format == PixelFormat::Rgba16F
        || image.format == PixelFormat::Unknown
        || image.mips.is_empty()
    {
        return Ok(false);
    }
    let scale = options.scale.max(1);
    if image.width.wrapping_mul(scale) > options.max_size
        || image.height.wrapping_mul(scale) > options.max_size
        || image.width < 4
        || image.height < 4
    {
        return Ok(false);
    }

    let big =
        u64::from(image.width) * u64::from(image.height) * u64::from(scale) * u64::from(scale)
            >= 2048 * 2048;
    let _big_job = big.then(BigJob::acquire);

    let mut top = decode(image)?;
    let transparent = image.has_alpha || has_transparent_texels(&top);
    let (format, mip_count) = target_format_and_mips(image, transparent, scale);

    // On the graphics card when there is one: the upscale, sharpening, mips and
    // block compression.
    if let Some(gpu) = &options.gpu
        && matches!(
            format,
            PixelFormat::Bc1 | PixelFormat::Bc3 | PixelFormat::Bc4 | PixelFormat::Bc5
        )
    {
        let job = GpuTextureJob {
            width: image.width,
            height: image.height,
            rgba: top.px.as_flattened().iter().map(|&v| to_byte(v)).collect(),
            scale,
            colour: is_colour_role(role),
            sharpen: options.sharpen,
            contrast: options.contrast,
            format,
            mip_count: mip_count as u32,
        };
        if let Some(result) = gpu(&job).filter(|result| !result.mips.is_empty()) {
            image.format = format;
            image.width = result.width;
            image.height = result.height;
            image.mips = result.mips;
            image.data = result.data;
            image.has_alpha = image.has_alpha || (format == PixelFormat::Bc3 && transparent);
            return Ok(true);
        }
        // The graphics card is unavailable or failed, so this carries on on the CPU.
    }
    if scale > 1 {
        top = upscale(&top, scale);
    }
    if is_colour_role(role) {
        sharpen_and_contrast(&mut top, options.sharpen, options.contrast);
    }
    let (width, height) = (top.width, top.height);
    let top_bytes = if is_block(format) {
        (width.div_ceil(4) as usize) * (height.div_ceil(4) as usize) * block_bytes(format)
    } else {
        (width as usize) * (height as usize) * 4
    };
    let mut mips = Vec::with_capacity(mip_count);
    let mut data = Vec::with_capacity(top_bytes + top_bytes / 2);
    let mut level = top;
    for m in 0..mip_count {
        if m > 0 {
            level = downsample(&level);
        }
        let before = data.len();
        encode(&level, format, &mut data)?;
        mips.push(NtexMip {
            width: level.width,
            height: level.height,
            depth: 1,
            reserved: 0,
            data_size: (data.len() - before) as u64,
        });
        if level.width == 1 && level.height == 1 {
            break;
        }
    }
    image.format = format;
    image.width = width;
    image.height = height;
    image.mips = mips;
    image.data = data;
    image.has_alpha = image.has_alpha || (format == PixelFormat::Bc3 && transparent);
    Ok(true)
}

/// Builds and block-compresses mips for 2D world textures that shipped without
/// mips (`mips.len() == 1`) or uncompressed (`Bgra8`/`Rgba8`) when the upscale
/// pass was disabled or skipped for `max_size`.
pub fn compress_missing_mips(
    image: &mut TextureImage,
    role: TextureRole,
    gpu: Option<&Arc<GpuTextureFn>>,
) -> Result<bool, EnhanceError> {
    if image.kind != TextureKind::Texture2D
        || image.faces != 1
        || image.depth != 1
        || !is_upscale_role(role)
        || image.width < 4
        || image.height < 4
        || (image.mips.len() > 1
            && !matches!(image.format, PixelFormat::Bgra8 | PixelFormat::Rgba8))
    {
        return Ok(false);
    }
    enhance_texture(
        image,
        role,
        &TextureEnhanceOptions {
            enabled: true,
            scale: 1,
            max_size: u32::MAX,
            sharpen: 0.0,
            contrast: 1.0,
            gpu: gpu.cloned(),
        },
    )
}

/// The top mip of a 2D `.ntex` texture as 8-bit BGRA, for importing it into the
/// editor as an asset.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DecodedTexture {
    pub width: u32,
    pub height: u32,
    /// width * height * 4.
    pub bgra: Vec<u8>,
    pub role: TextureRole,
    pub srgb: bool,
    pub has_alpha: bool,
}

/// Decodes a `.ntex`. Fails, with the reason, for cube maps, volumes and
/// undecodable data.
///
/// One thing is not as in the C++: a file whose role is a number this version
/// doesn't know is refused here, where the C++ hands the number on as it is.
pub fn decode_ntex(ntex: &[u8]) -> Result<DecodedTexture, EnhanceError> {
    let Some(header) = ntex.first_chunk::<NTEX_HEADER_SIZE>() else {
        return Err(EnhanceError::NotNtex);
    };
    let header = header.as_chunks::<4>().0;
    let field = |index: usize| u32::from_le_bytes(header[index]);
    let (magic, version, format, kind, width, height, mip_count, flags, role) = (
        field(0),
        field(1),
        field(2),
        field(3),
        field(4),
        field(5),
        field(8),
        field(9),
        field(10),
    );
    if magic != NTEX_MAGIC || version != NTEX_VERSION {
        return Err(EnhanceError::OtherNtexVersion);
    }
    if kind != TextureKind::Texture2D as u32 || mip_count == 0 {
        return Err(EnhanceError::NotTexture2D);
    }
    let mip_table = NTEX_HEADER_SIZE as u64 + u64::from(mip_count) * NTEX_MIP_SIZE as u64;
    if (ntex.len() as u64) < mip_table {
        return Err(EnhanceError::TruncatedNtex);
    }
    let mip_table = mip_table as usize;
    let mut image = TextureImage {
        // A format this version doesn't know decodes like none at all: it can't be
        // decoded.
        format: PixelFormat::from_u32(format).unwrap_or(PixelFormat::Unknown),
        kind: TextureKind::Texture2D,
        width,
        height,
        ..TextureImage::default()
    };
    for entry in ntex[NTEX_HEADER_SIZE..mip_table]
        .as_chunks::<NTEX_MIP_SIZE>()
        .0
    {
        let words = entry.as_chunks::<4>().0;
        let word = |index: usize| u32::from_le_bytes(words[index]);
        image.mips.push(NtexMip {
            width: word(0),
            height: word(1),
            depth: word(2),
            reserved: word(3),
            data_size: u64::from(word(4)) | (u64::from(word(5)) << 32),
        });
    }
    image.data = ntex[mip_table..].to_vec();
    let rgba = decode(&image)?;
    let role = TextureRole::from_u32(role).ok_or(EnhanceError::UnknownRole)?;
    let q = |v: f32| (clamp_f32(v, 0.0, 1.0) * 255.0 + 0.5) as u8;
    let bgra = rgba
        .px
        .iter()
        .flat_map(|p| [q(p[2]), q(p[1]), q(p[0]), q(p[3])])
        .collect();
    Ok(DecodedTexture {
        width: rgba.width,
        height: rgba.height,
        bgra,
        role,
        srgb: flags & NTEX_FLAG_SRGB != 0,
        has_alpha: flags & NTEX_FLAG_HAS_ALPHA != 0,
    })
}

/// A decoded mip of a 2D `.ntex` texture as 8-bit BGRA, keeping the header's
/// original top-mip dimensions (`orig_width`, `orig_height`) alongside the
/// chosen mip's `width` and `height`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DecodedMipTexture {
    pub orig_width: u32,
    pub orig_height: u32,
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub role: TextureRole,
    pub srgb: bool,
    pub has_alpha: bool,
}

/// Converts an IEEE 754 binary16 (`f16`) half-precision float to `f32`.
fn f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from(bits >> 15) << 31;
    let exp = u32::from((bits >> 10) & 0x1F);
    let mant = u32::from(bits & 0x03FF);
    let f_bits = if exp == 0 {
        if mant == 0 {
            sign
        } else {
            let mut m = mant;
            let mut e = 127u32 - 14;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            sign | (e << 23) | ((m & 0x03FF) << 13)
        }
    } else if exp == 31 {
        sign | 0x7F80_0000 | (mant << 13)
    } else {
        sign | ((exp + (127 - 15)) << 23) | (mant << 13)
    };
    f32::from_bits(f_bits)
}

fn decode_mip_to_bgra(
    format: PixelFormat,
    width: u32,
    height: u32,
    src: &[u8],
) -> Result<Vec<u8>, EnhanceError> {
    if width == 0 || height == 0 || (src.len() as u64) < mip_data_size(format, width, height) {
        return Err(EnhanceError::TruncatedMip);
    }
    let supported = is_block(format)
        || matches!(
            format,
            PixelFormat::Bgra8 | PixelFormat::Rgba8 | PixelFormat::G8 | PixelFormat::Rgba16F
        );
    if !supported {
        return Err(EnhanceError::UnsupportedFormat);
    }
    let pixel_count = (width as usize) * (height as usize);
    let mut bgra = vec![255u8; pixel_count * 4];
    match format {
        PixelFormat::Bgra8 => {
            bgra.copy_from_slice(&src[..pixel_count * 4]);
        }
        PixelFormat::Rgba8 => {
            for (dst, p) in bgra
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(src.as_chunks::<4>().0)
            {
                *dst = [p[2], p[1], p[0], p[3]];
            }
        }
        PixelFormat::G8 => {
            for (dst, &v) in bgra.as_chunks_mut::<4>().0.iter_mut().zip(src) {
                *dst = [v, v, v, 255];
            }
        }
        PixelFormat::Rgba16F => {
            for (dst, p) in bgra
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(src.as_chunks::<8>().0)
            {
                let r = to_byte(f16_to_f32(u16::from_le_bytes([p[0], p[1]])));
                let g = to_byte(f16_to_f32(u16::from_le_bytes([p[2], p[3]])));
                let b = to_byte(f16_to_f32(u16::from_le_bytes([p[4], p[5]])));
                let a = to_byte(f16_to_f32(u16::from_le_bytes([p[6], p[7]])));
                *dst = [b, g, r, a];
            }
        }
        _ => {
            let bytes = block_bytes(format);
            let blocks_wide = width.div_ceil(4);
            let total_blocks = (blocks_wide * height.div_ceil(4)) as usize;
            for (index, b) in src.chunks(bytes).take(total_blocks).enumerate() {
                let (bx, by) = (index as u32 % blocks_wide, index as u32 / blocks_wide);
                let mut block = [[255u8; 4]; 16];
                match format {
                    PixelFormat::Bc1 => {
                        rgbcx::unpack_bc1(first8(b), &mut block, true, Bc1ApproxMode::Ideal);
                    }
                    PixelFormat::Bc2 => unpack_bc2(b, &mut block),
                    PixelFormat::Bc3 => {
                        rgbcx::unpack_bc3(first16(b), &mut block, Bc1ApproxMode::Ideal);
                    }
                    PixelFormat::Bc4 => rgbcx::unpack_bc4(first8(b), block.as_flattened_mut(), 4),
                    PixelFormat::Bc5 => {
                        rgbcx::unpack_bc5(first16(b), block.as_flattened_mut(), 0, 1, 4);
                    }
                    PixelFormat::Bc7 => {
                        bc7decomp::unpack_bc7(first16(b), &mut block);
                    }
                    _ => {}
                }
                for (texel, from) in block.iter().enumerate() {
                    let (x, y) = (bx * 4 + texel as u32 % 4, by * 4 + texel as u32 / 4);
                    if x < width && y < height {
                        let out = ((y as usize) * (width as usize) + (x as usize)) * 4;
                        bgra[out] = from[2];
                        bgra[out + 1] = from[1];
                        bgra[out + 2] = from[0];
                        bgra[out + 3] = from[3];
                    }
                }
            }
        }
    }
    Ok(bgra)
}

/// Seeks directly to the first mip in `reader` whose width and height both fit
/// within `max_side` (or the smallest mip when all mips exceed `max_side`) and
/// decodes only that mip's bytes directly into 8-bit BGRA, avoiding multi-megabyte
/// Mip 0 reads and BC7/BC3 decompression.
pub fn decode_ntex_from_reader<R: Read + Seek>(
    reader: &mut R,
    max_side: u32,
) -> Result<DecodedMipTexture, EnhanceError> {
    let mut header = [0u8; NTEX_HEADER_SIZE];
    reader
        .read_exact(&mut header)
        .map_err(|_| EnhanceError::NotNtex)?;
    let words = header.as_chunks::<4>().0;
    let field = |index: usize| u32::from_le_bytes(words[index]);
    let (magic, version, format, kind, width, height, mip_count, flags, role) = (
        field(0),
        field(1),
        field(2),
        field(3),
        field(4),
        field(5),
        field(8),
        field(9),
        field(10),
    );
    if magic != NTEX_MAGIC || version != NTEX_VERSION {
        return Err(EnhanceError::OtherNtexVersion);
    }
    if kind != TextureKind::Texture2D as u32 || mip_count == 0 || mip_count > 32 {
        return Err(EnhanceError::NotTexture2D);
    }
    let role = TextureRole::from_u32(role).ok_or(EnhanceError::UnknownRole)?;
    let fmt = PixelFormat::from_u32(format).unwrap_or(PixelFormat::Unknown);

    let mut table = vec![0u8; (mip_count as usize) * NTEX_MIP_SIZE];
    reader
        .read_exact(&mut table)
        .map_err(|_| EnhanceError::TruncatedNtex)?;
    let mut mips = Vec::with_capacity(mip_count as usize);
    for entry in table.as_chunks::<NTEX_MIP_SIZE>().0 {
        let mw = entry.as_chunks::<4>().0;
        let word = |index: usize| u32::from_le_bytes(mw[index]);
        mips.push(NtexMip {
            width: word(0),
            height: word(1),
            depth: word(2),
            reserved: word(3),
            data_size: u64::from(word(4)) | (u64::from(word(5)) << 32),
        });
    }

    let cap = max_side.max(1);
    let chosen_idx = mips
        .iter()
        .position(|m| m.width <= cap && m.height <= cap)
        .unwrap_or(mips.len() - 1);
    let mut skip_bytes = 0u64;
    for m in &mips[..chosen_idx] {
        skip_bytes = skip_bytes
            .checked_add(m.data_size)
            .ok_or(EnhanceError::TruncatedMip)?;
    }
    if skip_bytes > 0 {
        let offset = i64::try_from(skip_bytes).map_err(|_| EnhanceError::TruncatedMip)?;
        reader
            .seek(SeekFrom::Current(offset))
            .map_err(|_| EnhanceError::TruncatedMip)?;
    }

    let chosen = &mips[chosen_idx];
    if chosen.width == 0
        || chosen.height == 0
        || chosen.data_size < mip_data_size(fmt, chosen.width, chosen.height)
        || chosen.data_size > 256 * 1024 * 1024
    {
        return Err(EnhanceError::TruncatedMip);
    }
    let mut mip_bytes = vec![0u8; chosen.data_size as usize];
    reader
        .read_exact(&mut mip_bytes)
        .map_err(|_| EnhanceError::TruncatedMip)?;
    let bgra = decode_mip_to_bgra(fmt, chosen.width, chosen.height, &mip_bytes)?;

    Ok(DecodedMipTexture {
        orig_width: width,
        orig_height: height,
        width: chosen.width,
        height: chosen.height,
        bgra,
        role,
        srgb: flags & NTEX_FLAG_SRGB != 0,
        has_alpha: flags & NTEX_FLAG_HAS_ALPHA != 0,
    })
}

/// Decodes the first mip in `ntex` whose dimensions fit within `max_side`
/// directly into 8-bit BGRA.
pub fn decode_ntex_capped(ntex: &[u8], max_side: u32) -> Result<DecodedMipTexture, EnhanceError> {
    let mut cursor = Cursor::new(ntex);
    decode_ntex_from_reader(&mut cursor, max_side)
}

/// Six decoded cube-map faces (`+X, -X, +Y, -Y, +Z, -Z` in DirectX DDS order)
/// from a `TextureKind::Cube` `.ntex` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedCubeMipTexture {
    pub face_side: u32,
    pub faces_bgra: [Vec<u8>; 6],
    pub srgb: bool,
}

/// Seeks directly to the first cubemap mip in `reader` whose face width/height
/// fits within `max_side` (or the smallest mip when all mips exceed `max_side`)
/// and decodes all 6 contiguous faces into 8-bit BGRA.
pub fn decode_cube_ntex_from_reader<R: Read + Seek>(
    reader: &mut R,
    max_side: u32,
) -> Result<DecodedCubeMipTexture, EnhanceError> {
    let mut header = [0u8; NTEX_HEADER_SIZE];
    reader
        .read_exact(&mut header)
        .map_err(|_| EnhanceError::NotNtex)?;
    let words = header.as_chunks::<4>().0;
    let field = |index: usize| u32::from_le_bytes(words[index]);
    let (magic, version, format, kind, faces, mip_count, flags, role) = (
        field(0),
        field(1),
        field(2),
        field(3),
        field(7),
        field(8),
        field(9),
        field(10),
    );
    if magic != NTEX_MAGIC || version != NTEX_VERSION {
        return Err(EnhanceError::OtherNtexVersion);
    }
    if kind != TextureKind::Cube as u32 || faces != 6 || mip_count == 0 || mip_count > 32 {
        return Err(EnhanceError::NotTexture2D);
    }
    let _ = TextureRole::from_u32(role).ok_or(EnhanceError::UnknownRole)?;
    let fmt = PixelFormat::from_u32(format).unwrap_or(PixelFormat::Unknown);

    let mut table = vec![0u8; (mip_count as usize) * NTEX_MIP_SIZE];
    reader
        .read_exact(&mut table)
        .map_err(|_| EnhanceError::TruncatedNtex)?;
    let mut mips = Vec::with_capacity(mip_count as usize);
    for entry in table.as_chunks::<NTEX_MIP_SIZE>().0 {
        let mw = entry.as_chunks::<4>().0;
        let word = |index: usize| u32::from_le_bytes(mw[index]);
        mips.push(NtexMip {
            width: word(0),
            height: word(1),
            depth: word(2),
            reserved: word(3),
            data_size: u64::from(word(4)) | (u64::from(word(5)) << 32),
        });
    }

    let cap = max_side.max(1);
    let chosen_idx = mips
        .iter()
        .position(|m| m.width <= cap && m.height <= cap)
        .unwrap_or(mips.len() - 1);
    let mut skip_bytes = 0u64;
    for m in &mips[..chosen_idx] {
        skip_bytes = skip_bytes
            .checked_add(m.data_size)
            .ok_or(EnhanceError::TruncatedMip)?;
    }
    if skip_bytes > 0 {
        let offset = i64::try_from(skip_bytes).map_err(|_| EnhanceError::TruncatedMip)?;
        reader
            .seek(SeekFrom::Current(offset))
            .map_err(|_| EnhanceError::TruncatedMip)?;
    }

    let chosen = &mips[chosen_idx];
    let face_bytes = mip_data_size(fmt, chosen.width, chosen.height);
    let total_needed = face_bytes
        .checked_mul(6)
        .ok_or(EnhanceError::TruncatedMip)?;
    if chosen.width == 0
        || chosen.width != chosen.height
        || chosen.data_size < total_needed
        || chosen.data_size > 256 * 1024 * 1024
    {
        return Err(EnhanceError::TruncatedMip);
    }
    let mut mip_bytes = vec![0u8; total_needed as usize];
    reader
        .read_exact(&mut mip_bytes)
        .map_err(|_| EnhanceError::TruncatedMip)?;
    let fb = face_bytes as usize;
    let mut faces_vec: Vec<Vec<u8>> = Vec::with_capacity(6);
    for f in 0..6 {
        faces_vec.push(decode_mip_to_bgra(
            fmt,
            chosen.width,
            chosen.height,
            &mip_bytes[f * fb..(f + 1) * fb],
        )?);
    }
    let faces_bgra: [Vec<u8>; 6] = faces_vec
        .try_into()
        .map_err(|_| EnhanceError::TruncatedMip)?;
    Ok(DecodedCubeMipTexture {
        face_side: chosen.width,
        faces_bgra,
        srgb: flags & NTEX_FLAG_SRGB != 0,
    })
}

/// Decodes a `TextureKind::Cube` `.ntex` slice into 6 BGRA8 faces capped at `max_side`.
pub fn decode_cube_ntex_capped(
    ntex: &[u8],
    max_side: u32,
) -> Result<DecodedCubeMipTexture, EnhanceError> {
    let mut cursor = Cursor::new(ntex);
    decode_cube_ntex_from_reader(&mut cursor, max_side)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texture::write_ntex;

    /// Makes a texture of one mip, with every pixel the same.
    fn solid(format: PixelFormat, width: u32, height: u32, pixel: &[u8]) -> TextureImage {
        let data: Vec<u8> = pixel
            .iter()
            .copied()
            .cycle()
            .take(pixel.len() * (width * height) as usize)
            .collect();
        TextureImage {
            format,
            width,
            height,
            mips: vec![NtexMip {
                width,
                height,
                depth: 1,
                reserved: 0,
                data_size: data.len() as u64,
            }],
            data,
            ..TextureImage::default()
        }
    }

    #[test]
    fn what_is_left_alone() {
        let options = TextureEnhanceOptions::default();
        let image = solid(PixelFormat::Rgba8, 8, 8, &[10, 20, 30, 255]);

        for role in [
            TextureRole::Lightmap,
            TextureRole::Mask,
            TextureRole::Sky,
            TextureRole::Ui,
        ] {
            let mut same = image.clone();
            assert_eq!(enhance_texture(&mut same, role, &options), Ok(false));
            assert_eq!(same, image);
        }
        let changes = |change: &dyn Fn(&mut TextureImage, &mut TextureEnhanceOptions)| {
            let (mut changed, mut options) = (image.clone(), TextureEnhanceOptions::default());
            change(&mut changed, &mut options);
            let before = changed.clone();
            let result = enhance_texture(&mut changed, TextureRole::Diffuse, &options);
            assert_eq!(changed == before, result != Ok(true));
            result
        };
        assert_eq!(changes(&|_, _| {}), Ok(true));
        assert_eq!(changes(&|_, options| options.enabled = false), Ok(false));
        assert_eq!(changes(&|_, options| options.max_size = 15), Ok(false));
        assert_eq!(
            changes(&|image, _| image.kind = TextureKind::Cube),
            Ok(false)
        );
        assert_eq!(changes(&|image, _| image.faces = 6), Ok(false));
        assert_eq!(changes(&|image, _| image.depth = 2), Ok(false));
        assert_eq!(changes(&|image, _| image.width = 3), Ok(false));
        assert_eq!(
            changes(&|image, _| image.format = PixelFormat::Rgba16F),
            Ok(false)
        );
        assert_eq!(changes(&|image, _| image.mips.clear()), Ok(false));
        // Data that isn't all there is an error, and the image stays as it was.
        assert_eq!(
            changes(&|image, _| image.data.truncate(100)),
            Err(EnhanceError::TruncatedMip)
        );
    }

    #[test]
    fn a_normal_map_of_one_colour_is_twice_the_size_compressed_with_full_mips() {
        let mut image = solid(PixelFormat::Bgra8, 4, 8, &[32, 64, 128, 200]);
        assert_eq!(
            enhance_texture(
                &mut image,
                TextureRole::Normal,
                &TextureEnhanceOptions::default()
            ),
            Ok(true)
        );
        assert_eq!(
            (image.format, image.width, image.height),
            (PixelFormat::Bc1, 8, 16)
        );
        // Shipped without mips, so it gets a full mip chain down to 1x1.
        let sizes: Vec<(u32, u32, u64)> = image
            .mips
            .iter()
            .map(|mip| (mip.width, mip.height, mip.data_size))
            .collect();
        assert_eq!(
            sizes,
            [(8, 16, 64), (4, 8, 16), (2, 4, 8), (1, 2, 8), (1, 1, 8)]
        );
        assert!(!image.has_alpha);

        // Transparent uncompressed pixels pack into BC3 and mark alpha.
        let mut alpha_img = solid(PixelFormat::Bgra8, 4, 4, &[32, 64, 128, 40]);
        assert_eq!(
            enhance_texture(
                &mut alpha_img,
                TextureRole::Diffuse,
                &TextureEnhanceOptions::default()
            ),
            Ok(true)
        );
        assert_eq!(
            (alpha_img.format, alpha_img.has_alpha, alpha_img.mips.len()),
            (PixelFormat::Bc3, true, 4)
        );
    }

    #[test]
    fn colour_textures_get_more_contrast_and_scale_1_keeps_the_size() {
        let options = TextureEnhanceOptions {
            scale: 1,
            sharpen: 0.0,
            contrast: 2.0,
            ..TextureEnhanceOptions::default()
        };
        let mut image = solid(PixelFormat::G8, 4, 4, &[191]);
        assert_eq!(
            enhance_texture(&mut image, TextureRole::Diffuse, &options),
            Ok(true)
        );
        assert_eq!((image.width, image.height, image.mips.len()), (4, 4, 3));
        // 191/255 is a quarter above mid grey, and twice the contrast makes that a
        // half: white across all three mips (16 + 4 + 1 bytes).
        assert_eq!(image.data, [255; 21]);

        let bytes = write_ntex(&image, TextureRole::Diffuse);
        let full = decode_ntex(&bytes).unwrap();
        let capped_full = decode_ntex_capped(&bytes, 16).unwrap();
        assert_eq!(capped_full.bgra, full.bgra);
        assert_eq!((capped_full.orig_width, capped_full.orig_height), (4, 4));
        let capped_small = decode_ntex_capped(&bytes, 2).unwrap();
        assert_eq!((capped_small.orig_width, capped_small.orig_height), (4, 4));
        assert_eq!((capped_small.width, capped_small.height), (2, 2));
        assert_eq!(capped_small.bgra, [255; 16]);
    }

    #[test]
    fn bc1_stays_bc1_unless_it_has_see_through_pixels() {
        let options = TextureEnhanceOptions::default();
        // Colour 0 above colour 1, and every pixel colour 0: four opaque colours.
        let mut opaque = solid(
            PixelFormat::Bc1,
            4,
            4,
            &[0xFF, 0xFF, 0x00, 0x00, 0, 0, 0, 0],
        );
        assert_eq!(
            enhance_texture(&mut opaque, TextureRole::Normal, &options),
            Ok(true)
        );
        assert_eq!(
            (
                opaque.format,
                opaque.width,
                opaque.has_alpha,
                opaque.mips.len()
            ),
            (PixelFormat::Bc1, 8, false, 4)
        );
        assert_eq!(opaque.data.len(), 32 + 8 + 8 + 8);

        // Colour 0 not above colour 1, and every pixel the fourth: all see-through.
        let mut clear = solid(
            PixelFormat::Bc1,
            4,
            4,
            &[0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
        );
        assert_eq!(
            enhance_texture(&mut clear, TextureRole::Normal, &options),
            Ok(true)
        );
        assert_eq!((clear.format, clear.has_alpha), (PixelFormat::Bc3, true));
        assert_eq!(clear.data.len(), 64 + 16 + 16 + 16);

        // BC2 has no encoder and comes out as BC3.
        let mut bc2 = solid(PixelFormat::Bc2, 4, 4, &[0xFF; 16]);
        assert_eq!(
            enhance_texture(&mut bc2, TextureRole::Bump, &options),
            Ok(true)
        );
        assert_eq!((bc2.format, bc2.has_alpha), (PixelFormat::Bc3, false));
    }

    #[test]
    fn the_graphics_card_is_asked_for_the_formats_it_packs() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&asked);
        let gpu: Arc<GpuTextureFn> = Arc::new(move |job: &GpuTextureJob| {
            record.lock().unwrap().push((
                job.format,
                job.width,
                job.height,
                job.scale,
                job.colour,
                job.mip_count,
                job.rgba.len(),
            ));
            (job.format == PixelFormat::Bc4).then(|| GpuTextureResult {
                width: 80,
                height: 40,
                mips: vec![NtexMip {
                    width: 80,
                    height: 40,
                    depth: 1,
                    reserved: 0,
                    data_size: 3,
                }],
                data: vec![1, 2, 3],
            })
        });
        let options = TextureEnhanceOptions {
            gpu: Some(gpu),
            ..TextureEnhanceOptions::default()
        };

        // It does BC4 here, so what it hands back is the texture.
        let mut bc4 = solid(PixelFormat::Bc4, 8, 4, &[9; 8]);
        assert_eq!(
            enhance_texture(&mut bc4, TextureRole::Detail, &options),
            Ok(true)
        );
        assert_eq!(
            (bc4.width, bc4.height, bc4.data.as_slice()),
            (80, 40, &[1u8, 2, 3][..])
        );
        // It fails BC5, so the CPU does it.
        let mut bc5 = solid(PixelFormat::Bc5, 4, 4, &[9; 16]);
        assert_eq!(
            enhance_texture(&mut bc5, TextureRole::Normal, &options),
            Ok(true)
        );
        assert_eq!((bc5.width, bc5.data.len()), (8, 64 + 16 + 16 + 16));
        // It is not asked for BC7 or G8, while uncompressed RGBA8 is packed as BC3.
        let mut bc7 = solid(
            PixelFormat::Bc7,
            4,
            4,
            &[0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        );
        assert_eq!(
            enhance_texture(&mut bc7, TextureRole::Normal, &options),
            Ok(true)
        );
        assert_eq!((bc7.format, bc7.width), (PixelFormat::Bc7, 8));
        let mut g8 = solid(PixelFormat::G8, 4, 4, &[128]);
        assert_eq!(
            enhance_texture(&mut g8, TextureRole::Normal, &options),
            Ok(true)
        );
        let mut plain = solid(PixelFormat::Rgba8, 4, 4, &[1, 2, 3, 4]);
        assert_eq!(
            enhance_texture(&mut plain, TextureRole::Normal, &options),
            Ok(true)
        );
        assert_eq!(plain.format, PixelFormat::Bc3);

        assert_eq!(
            *asked.lock().unwrap(),
            [
                (PixelFormat::Bc4, 8, 4, 2, true, 5, 8 * 4 * 4),
                (PixelFormat::Bc5, 4, 4, 2, false, 4, 4 * 4 * 4),
                (PixelFormat::Bc3, 4, 4, 2, false, 4, 4 * 4 * 4),
            ]
        );
    }

    #[test]
    fn unenhanced_single_mip_textures_still_get_compressed_mips() {
        let mut world = solid(PixelFormat::Rgba8, 8, 8, &[20, 40, 80, 255]);
        assert_eq!(
            compress_missing_mips(&mut world, TextureRole::Diffuse, None),
            Ok(true)
        );
        assert_eq!(
            (world.format, world.width, world.height, world.mips.len()),
            (PixelFormat::Bc1, 8, 8, 4)
        );
        // UI textures stay uncompressed and single-mip.
        let mut ui = solid(PixelFormat::Rgba8, 8, 8, &[20, 40, 80, 255]);
        assert_eq!(
            compress_missing_mips(&mut ui, TextureRole::Ui, None),
            Ok(false)
        );
        assert_eq!((ui.format, ui.mips.len()), (PixelFormat::Rgba8, 1));
    }

    #[test]
    fn an_ntex_decodes_to_bgra() {
        let mut image = solid(PixelFormat::Rgba8, 2, 3, &[10, 20, 30, 40]);
        image.has_alpha = true;
        let ntex = write_ntex(&image, TextureRole::Detail);
        let decoded = decode_ntex(&ntex).unwrap();
        assert_eq!(
            (
                decoded.width,
                decoded.height,
                decoded.role,
                decoded.srgb,
                decoded.has_alpha
            ),
            (2, 3, TextureRole::Detail, true, true)
        );
        assert_eq!(decoded.bgra, [30, 20, 10, 40].repeat(6));

        // A block format: BC4's one channel is red, and the rest white.
        let ntex = write_ntex(
            &solid(PixelFormat::Bc4, 4, 4, &[77, 77, 0, 0, 0, 0, 0, 0]),
            TextureRole::Mask,
        );
        let decoded = decode_ntex(&ntex).unwrap();
        assert_eq!((decoded.srgb, decoded.has_alpha), (false, false));
        assert_eq!(decoded.bgra, [255, 255, 77, 255].repeat(16));
    }

    #[test]
    fn what_does_not_decode() {
        let image = solid(PixelFormat::G8, 4, 4, &[5]);
        let ntex = write_ntex(&image, TextureRole::Diffuse);
        assert_eq!(decode_ntex(&ntex[..63]), Err(EnhanceError::NotNtex));
        let with = |at: usize, value: u32| {
            let mut bad = ntex.clone();
            bad[at..at + 4].copy_from_slice(&value.to_le_bytes());
            decode_ntex(&bad).map(|_| ())
        };
        assert_eq!(with(0, 1), Err(EnhanceError::OtherNtexVersion));
        assert_eq!(with(4, 2), Err(EnhanceError::OtherNtexVersion));
        assert_eq!(
            with(12, TextureKind::Cube as u32),
            Err(EnhanceError::NotTexture2D)
        );
        assert_eq!(with(32, 0), Err(EnhanceError::NotTexture2D));
        assert_eq!(with(32, u32::MAX), Err(EnhanceError::TruncatedNtex));
        assert_eq!(with(16, 5), Err(EnhanceError::TruncatedMip));
        assert_eq!(
            with(8, PixelFormat::Rgba16F as u32),
            Err(EnhanceError::TruncatedMip)
        );
        assert_eq!(with(8, 99), Err(EnhanceError::UnsupportedFormat));
        assert_eq!(with(40, 99), Err(EnhanceError::UnknownRole));
        assert_eq!(with(40, TextureRole::Normal as u32), Ok(()));
    }
}
