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

use crate::text::clamp_f32;
use crate::texture::{
    mip_data_size, NtexMip, PixelFormat, TextureImage, TextureKind, TextureRole,
    NTEX_FLAG_HAS_ALPHA, NTEX_FLAG_SRGB, NTEX_HEADER_SIZE, NTEX_MAGIC, NTEX_MIP_SIZE, NTEX_VERSION,
};
use rustbcx::bc7decomp;
use rustbcx::bc7enc::{Bc7Enc, CompressBlockParams};
use rustbcx::rgbcx::{self, Bc1ApproxMode, Rgbcx};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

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

/// 4 floats per pixel, 0..1, in the texture's stored space (sRGB stays sRGB).
#[derive(Clone)]
struct Rgba {
    width: u32,
    height: u32,
    px: Vec<f32>,
}

impl Rgba {
    fn new(width: u32, height: u32, fill: f32) -> Rgba {
        Rgba {
            width,
            height,
            px: vec![fill; width as usize * height as usize * 4],
        }
    }

    fn index(&self, x: u32, y: u32) -> usize {
        (y as usize * self.width as usize + x as usize) * 4
    }

    fn at(&self, x: u32, y: u32) -> &[f32] {
        let at = self.index(x, y);
        &self.px[at..at + 4]
    }

    fn at_mut(&mut self, x: u32, y: u32) -> &mut [f32] {
        let at = self.index(x, y);
        &mut self.px[at..at + 4]
    }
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
fn decode(image: &TextureImage) -> Result<Rgba, String> {
    // Checked before allocating, as the size comes from the file for a decoded
    // .ntex.
    let available = image.mips.first().map_or(0, |mip| mip.data_size);
    if image.width == 0
        || image.height == 0
        || available > image.data.len() as u64
        || available < mip_data_size(image.format, image.width, image.height)
    {
        return Err("enhance: truncated mip 0".to_string());
    }
    // The C++ finds this out at the first pixel.
    if !is_block(image.format)
        && !matches!(
            image.format,
            PixelFormat::Bgra8 | PixelFormat::Rgba8 | PixelFormat::G8
        )
    {
        return Err("enhance: unsupported format".to_string());
    }
    let mut img = Rgba::new(image.width, image.height, 1.0);
    let src = &image.data;

    if is_block(image.format) {
        let (bw, bh, bytes) = (
            img.width.div_ceil(4),
            img.height.div_ceil(4),
            block_bytes(image.format),
        );
        for by in 0..bh {
            for bx in 0..bw {
                let b = &src[(by as usize * bw as usize + bx as usize) * bytes..][..bytes];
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
                    PixelFormat::Bc5 => {
                        rgbcx::unpack_bc5(first16(b), block.as_flattened_mut(), 0, 1, 4)
                    }
                    PixelFormat::Bc7 => {
                        bc7decomp::unpack_bc7(first16(b), &mut block);
                    }
                    _ => {}
                }
                for py in 0..4u32 {
                    for pxl in 0..4u32 {
                        let (x, y) = (bx * 4 + pxl, by * 4 + py);
                        if x >= img.width || y >= img.height {
                            continue;
                        }
                        let from = block[(py * 4 + pxl) as usize];
                        let d = img.at_mut(x, y);
                        for c in 0..4 {
                            d[c] = f32::from(from[c]) / 255.0;
                        }
                    }
                }
            }
        }
        return Ok(img);
    }

    for y in 0..img.height {
        for x in 0..img.width {
            let i = y as usize * img.width as usize + x as usize;
            let d = img.at_mut(x, y);
            match image.format {
                PixelFormat::Bgra8 => {
                    d[0] = f32::from(src[i * 4 + 2]) / 255.0;
                    d[1] = f32::from(src[i * 4 + 1]) / 255.0;
                    d[2] = f32::from(src[i * 4]) / 255.0;
                    d[3] = f32::from(src[i * 4 + 3]) / 255.0;
                }
                PixelFormat::Rgba8 => {
                    for c in 0..4 {
                        d[c] = f32::from(src[i * 4 + c]) / 255.0;
                    }
                }
                _ => {
                    // G8.
                    let v = f32::from(src[i]) / 255.0;
                    d[0] = v;
                    d[1] = v;
                    d[2] = v;
                }
            }
        }
    }
    Ok(img)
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
                    for c in 0..4 {
                        acc[c] += w * s[c];
                    }
                }
            }
            let d = out.at_mut(x, y);
            for c in 0..4 {
                d[c] = clamp_f32(acc[c], 0.0, 1.0);
            }
        }
    }
    out
}

/// An unsharp mask (3x3 Gaussian) and contrast around 0.5, on RGB only.
fn sharpen_and_contrast(img: &mut Rgba, amount: f32, contrast: f32) {
    if amount <= 0.0 && contrast == 1.0 {
        return;
    }
    let src = img.clone();
    let k = [0.25f32, 0.5, 0.25];
    for y in 0..img.height {
        for x in 0..img.width {
            let mut blur = [0.0f32; 3];
            for j in -1i32..=1 {
                for i in -1i32..=1 {
                    let xx = (x + img.width).wrapping_add(i as u32) % img.width;
                    let yy = (y + img.height).wrapping_add(j as u32) % img.height;
                    let s = src.at(xx, yy);
                    let w = k[(i + 1) as usize] * k[(j + 1) as usize];
                    for c in 0..3 {
                        blur[c] += w * s[c];
                    }
                }
            }
            let s = src.at(x, y);
            let d = img.at_mut(x, y);
            for c in 0..3 {
                let mut v = s[c] + amount * (s[c] - blur[c]);
                v = 0.5 + (v - 0.5) * contrast;
                d[c] = clamp_f32(v, 0.0, 1.0);
            }
        }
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
                    for c in 0..4 {
                        acc[c] += s[c];
                    }
                    n += 1;
                }
            }
            let d = out.at_mut(x, y);
            for c in 0..4 {
                d[c] = acc[c] / n as f32;
            }
        }
    }
    out
}

fn to_byte(v: f32) -> u8 {
    (clamp_f32(v, 0.0, 1.0) * 255.0).round() as u8
}

fn encode(img: &Rgba, format: PixelFormat, out: &mut Vec<u8>) -> Result<(), String> {
    if !is_block(format) {
        for y in 0..img.height {
            for x in 0..img.width {
                let s = img.at(x, y);
                match format {
                    PixelFormat::Bgra8 => out.extend_from_slice(&[
                        to_byte(s[2]),
                        to_byte(s[1]),
                        to_byte(s[0]),
                        to_byte(s[3]),
                    ]),
                    PixelFormat::Rgba8 => out.extend_from_slice(&[
                        to_byte(s[0]),
                        to_byte(s[1]),
                        to_byte(s[2]),
                        to_byte(s[3]),
                    ]),
                    PixelFormat::G8 => out.push(to_byte(s[0])),
                    _ => return Err("enhance: unsupported format".to_string()),
                }
            }
        }
        return Ok(());
    }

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
                    let s = img.at(x, y);
                    for c in 0..4 {
                        block[(py * 4 + pxl) as usize][c] = to_byte(s[c]);
                    }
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
                _ => return Err("enhance: unsupported block format".to_string()),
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
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        while *running >= 2 {
            running = BIG_JOBS
                .changed
                .wait(running)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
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
            .unwrap_or_else(|poisoned| poisoned.into_inner()) -= 1;
        BIG_JOBS.changed.notify_one();
    }
}

fn has_transparent_texels(img: &Rgba) -> bool {
    img.px.iter().skip(3).step_by(4).any(|&alpha| alpha < 0.5)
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

/// Enhances a texture. Returns true if the image was changed, and fails on
/// undecodable data.
pub fn enhance_texture(
    image: &mut TextureImage,
    role: TextureRole,
    options: &TextureEnhanceOptions,
) -> Result<bool, String> {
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
            > 2048 * 2048;
    let _big_job = big.then(BigJob::acquire);

    let mut top = decode(image)?;
    let transparent = image.has_alpha || has_transparent_texels(&top);

    // BC1 can't keep punch-through alpha through this encoder, and BC2 has no
    // encoder, so BC3 is used.
    let mut format = image.format;
    if format == PixelFormat::Bc2 || (format == PixelFormat::Bc1 && transparent) {
        format = PixelFormat::Bc3;
    }

    // One more mip than before (the new top level), down to the same smallest size.
    let mip_count = image.mips.len() + usize::from(scale > 1);

    // On the graphics card when there is one: the upscale, sharpening, mips and
    // block compression.
    if let Some(gpu) = &options.gpu {
        if matches!(
            format,
            PixelFormat::Bc1 | PixelFormat::Bc3 | PixelFormat::Bc4 | PixelFormat::Bc5
        ) {
            let job = GpuTextureJob {
                width: image.width,
                height: image.height,
                rgba: top.px.iter().map(|&v| to_byte(v)).collect(),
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
    }
    if scale > 1 {
        top = upscale(&top, scale);
    }
    if is_colour_role(role) {
        sharpen_and_contrast(&mut top, options.sharpen, options.contrast);
    }
    let (width, height) = (top.width, top.height);
    let mut mips = Vec::new();
    let mut data = Vec::new();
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
pub fn decode_ntex(ntex: &[u8]) -> Result<DecodedTexture, String> {
    if ntex.len() < NTEX_HEADER_SIZE {
        return Err("not an .ntex file".to_string());
    }
    let field = |index: usize| {
        u32::from_le_bytes(ntex[index * 4..index * 4 + 4].try_into().expect("4 bytes"))
    };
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
        return Err("not an .ntex file (or another version)".to_string());
    }
    if kind != TextureKind::Texture2D as u32 || mip_count == 0 {
        return Err("only 2D textures can be decoded".to_string());
    }
    let mip_table = NTEX_HEADER_SIZE as u64 + u64::from(mip_count) * NTEX_MIP_SIZE as u64;
    if (ntex.len() as u64) < mip_table {
        return Err("truncated .ntex".to_string());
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
        let field = |index: usize| {
            u32::from_le_bytes(entry[index * 4..index * 4 + 4].try_into().expect("4 bytes"))
        };
        image.mips.push(NtexMip {
            width: field(0),
            height: field(1),
            depth: field(2),
            reserved: field(3),
            data_size: u64::from_le_bytes(entry[16..24].try_into().expect("8 bytes")),
        });
    }
    image.data = ntex[mip_table..].to_vec();
    let rgba = decode(&image)?;
    let role = TextureRole::from_u32(role).ok_or_else(|| "unknown texture role".to_string())?;
    let q = |v: f32| (clamp_f32(v, 0.0, 1.0) * 255.0 + 0.5) as u8;
    let mut bgra = Vec::with_capacity(rgba.px.len());
    for p in rgba.px.as_chunks::<4>().0 {
        bgra.extend_from_slice(&[q(p[2]), q(p[1]), q(p[0]), q(p[3])]);
    }
    Ok(DecodedTexture {
        width: rgba.width,
        height: rgba.height,
        bgra,
        role,
        srgb: flags & NTEX_FLAG_SRGB != 0,
        has_alpha: flags & NTEX_FLAG_HAS_ALPHA != 0,
    })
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
            Err("enhance: truncated mip 0".to_string())
        );
    }

    #[test]
    fn a_normal_map_of_one_colour_is_twice_the_size_and_the_same_colour() {
        let mut image = solid(PixelFormat::Bgra8, 4, 8, &[30, 20, 10, 200]);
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
            (PixelFormat::Bgra8, 8, 16)
        );
        // One more mip than before: the new top and the old size under it.
        let sizes: Vec<(u32, u32, u64)> = image
            .mips
            .iter()
            .map(|mip| (mip.width, mip.height, mip.data_size))
            .collect();
        assert_eq!(sizes, [(8, 16, 8 * 16 * 4), (4, 8, 4 * 8 * 4)]);
        assert!(image
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| *pixel == [30, 20, 10, 200]));
        assert!(!image.has_alpha);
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
        assert_eq!((image.width, image.height, image.mips.len()), (4, 4, 1));
        // 191/255 is a quarter above mid grey, and twice the contrast makes that a
        // half: white.
        assert_eq!(image.data, [255; 16]);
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
            (opaque.format, opaque.width, opaque.has_alpha),
            (PixelFormat::Bc1, 8, false)
        );
        assert_eq!(opaque.data.len(), 4 * 8 + 8);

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
        assert_eq!(clear.data.len(), 4 * 16 + 16);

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
        assert_eq!((bc5.width, bc5.data.len()), (8, 4 * 16 + 16));
        // It is not asked for BC7 or plain pixels.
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
        let mut plain = solid(PixelFormat::Rgba8, 4, 4, &[1, 2, 3, 4]);
        assert_eq!(
            enhance_texture(&mut plain, TextureRole::Normal, &options),
            Ok(true)
        );

        assert_eq!(
            *asked.lock().unwrap(),
            [
                (PixelFormat::Bc4, 8, 4, 2, true, 2, 8 * 4 * 4),
                (PixelFormat::Bc5, 4, 4, 2, false, 2, 4 * 4 * 4)
            ]
        );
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
        assert_eq!(
            decode_ntex(&ntex[..63]),
            Err("not an .ntex file".to_string())
        );
        let with = |at: usize, value: u32| {
            let mut bad = ntex.clone();
            bad[at..at + 4].copy_from_slice(&value.to_le_bytes());
            decode_ntex(&bad).map(|_| ())
        };
        assert_eq!(
            with(0, 1),
            Err("not an .ntex file (or another version)".to_string())
        );
        assert_eq!(
            with(4, 2),
            Err("not an .ntex file (or another version)".to_string())
        );
        assert_eq!(
            with(12, TextureKind::Cube as u32),
            Err("only 2D textures can be decoded".to_string())
        );
        assert_eq!(
            with(32, 0),
            Err("only 2D textures can be decoded".to_string())
        );
        assert_eq!(with(32, u32::MAX), Err("truncated .ntex".to_string()));
        assert_eq!(with(16, 5), Err("enhance: truncated mip 0".to_string()));
        assert_eq!(
            with(8, PixelFormat::Rgba16F as u32),
            Err("enhance: truncated mip 0".to_string())
        );
        assert_eq!(with(8, 99), Err("enhance: unsupported format".to_string()));
        assert_eq!(with(40, 99), Err("unknown texture role".to_string()));
        assert_eq!(with(40, TextureRole::Normal as u32), Ok(()));
    }
}
