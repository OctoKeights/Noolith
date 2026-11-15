//! The Rust half of the comparison with bc7enc_rdo: runs the port over made-up blocks and
//! prints a running hash of what comes out, as `compare/dump.cpp` does with the C++ library.
//! `compare/compare.sh` compares the two.
//!
//!   dump bc7decomp <seed> <blocks>   BC7 blocks of every mode (and of none) unpacked
//!   dump unpack <seed> <blocks>      BC1, BC3, BC4 and BC5 blocks unpacked every way, and solid
//!                                    BC1 blocks made
//!   dump bc1 <seed> <blocks>         made-up pixels packed as BC1 at every level, with every
//!                                    flag, for each way of interpolating, and unpacked again
//!   dump bc345 <seed> <blocks>       the same pixels packed as BC3, BC4 and BC5, each way

// (The arithmetic is written as dump.cpp has it.)
#![allow(clippy::manual_is_multiple_of, clippy::needless_range_loop)]

use bc7enc_rdo::bc7decomp;
use bc7enc_rdo::rgbcx::{self, Bc1ApproxMode, Rgbcx};

/// The two programs make the same blocks from the same seed: a 64-bit linear congruential
/// generator, the high half of its state.
struct Random {
    state: u64,
}

impl Random {
    fn next(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.state >> 32) as u32
    }
}

/// FNV-1a, 64 bits.
struct Hash {
    value: u64,
}

impl Hash {
    fn new() -> Hash {
        Hash { value: 14695981039346656037 }
    }

    fn add(&mut self, data: &[u8]) {
        for &byte in data {
            self.value ^= u64::from(byte);
            self.value = self.value.wrapping_mul(1099511628211);
        }
    }
}

fn dump_bc7decomp(seed: u64, blocks: u32) {
    let mut random = Random { state: seed };
    let mut hash = Hash::new();
    let mut unpacked = [0u32; 9];
    for i in 0..blocks {
        let mut block = [0u8; 16];
        for byte in &mut block {
            *byte = random.next() as u8;
        }
        // Every third block is of a mode chosen in turn (8: of none); the rest are as they fell.
        if i % 3 == 0 {
            let mode = (i / 3) % 9;
            block[0] = if mode == 8 { 0 } else { ((u32::from(block[0]) & !((2u32 << mode) - 1)) | (1 << mode)) as u8 };
        }
        let mut pixels = [[0xEEu8; 4]; 16];
        let ok = bc7decomp::unpack_bc7(&block, &mut pixels);
        let mode = (block[0].trailing_zeros() as usize).min(8);
        unpacked[mode] += u32::from(ok);
        hash.add(&[u8::from(ok)]);
        hash.add(pixels.as_flattened());
        if (i + 1) % 100000 == 0 || i + 1 == blocks {
            println!("bc7decomp {} {:016x}", i + 1, hash.value);
        }
    }
    print!("bc7decomp unpacked by mode:");
    for count in unpacked {
        print!(" {count}");
    }
    println!();
}

/// Sixteen made-up pixels of one of eight kinds, the same in both programs.
fn make_pixels(random: &mut Random) -> [[u8; 4]; 16] {
    let mut pixels = [[0u8; 4]; 16];
    let kind = random.next() % 8;
    let clamp = |v: i32| v.clamp(0, 255) as u8;
    match kind {
        // noise
        0 => {
            for pixel in &mut pixels {
                for value in pixel {
                    *value = random.next() as u8;
                }
            }
        }
        // from one colour to another, with a little noise
        1 => {
            let (mut a, mut b) = ([0u8; 4], [0u8; 4]);
            for c in 0..4 {
                a[c] = random.next() as u8;
                b[c] = random.next() as u8;
            }
            let noise = random.next() % 9;
            for pixel in &mut pixels {
                let t = (random.next() % 256) as i32;
                for c in 0..4 {
                    let n = if noise != 0 { (random.next() % (noise + 1)) as i32 - (noise / 2) as i32 } else { 0 };
                    pixel[c] = clamp((i32::from(a[c]) * (255 - t) + i32::from(b[c]) * t) / 255 + n);
                }
            }
        }
        // greys
        2 => {
            for pixel in &mut pixels {
                let v = random.next() as u8;
                *pixel = [v, v, v, random.next() as u8];
            }
        }
        // greys one step apart
        3 => {
            let base = random.next() % 255;
            for pixel in &mut pixels {
                let v = (base + random.next() % 2) as u8;
                *pixel = [v, v, v, (base + random.next() % 3) as u8];
            }
        }
        // one colour, or one colour but for a pixel
        4 | 5 => {
            let mut a = [0u8; 4];
            for value in &mut a {
                *value = random.next() as u8;
            }
            pixels = [a; 16];
            if kind == 5 {
                let at = (random.next() % 16) as usize;
                for c in 0..4 {
                    pixels[at][c] = (u32::from(a[c]) + 1 + random.next() % 40) as u8;
                }
            }
        }
        // dark, with pixels that count as black
        6 => {
            for pixel in &mut pixels {
                let bright = random.next() % 4 == 0;
                for value in pixel {
                    *value = if bright { random.next() as u8 } else { (random.next() % 8) as u8 };
                }
            }
        }
        // three colours
        _ => {
            let mut palette = [[0u8; 4]; 3];
            for color in &mut palette {
                for value in color {
                    *value = random.next() as u8;
                }
            }
            for pixel in &mut pixels {
                *pixel = palette[(random.next() % 3) as usize];
            }
        }
    }
    pixels
}

const MODES: [Bc1ApproxMode; 4] = [Bc1ApproxMode::Ideal, Bc1ApproxMode::NVidia, Bc1ApproxMode::Amd, Bc1ApproxMode::IdealRound4];

fn halves(block: &[u8; 16]) -> (&[u8; 8], &[u8; 8]) {
    let (first, second) = block.split_at(8);
    (first.try_into().unwrap(), second.try_into().unwrap())
}

fn dump_unpack(seed: u64, blocks: u32) {
    let encoders = MODES.map(Rgbcx::new);
    let mut random = Random { state: seed };
    let mut hash = Hash::new();
    let mut punchthrough = 0u32;
    for i in 0..blocks {
        let mut block = [0u8; 16];
        for byte in &mut block {
            *byte = random.next() as u8;
        }
        let mode = MODES[(i % 4) as usize];
        let (first, second) = halves(&block);

        let mut colors = [[0u8; 4]; 4];
        let flag = rgbcx::unpack_bc1_block_colors(first, &mut colors, mode);
        hash.add(&[u8::from(flag)]);
        hash.add(colors.as_flattened());

        let mut pixels = [[0x77u8; 4]; 16];
        let flag = rgbcx::unpack_bc1(first, &mut pixels, true, mode);
        punchthrough += u32::from(flag);
        hash.add(&[u8::from(flag)]);
        hash.add(pixels.as_flattened());

        let mut pixels = [[0x77u8; 4]; 16];
        let flag = rgbcx::unpack_bc1(second, &mut pixels, false, mode);
        hash.add(&[u8::from(flag)]);
        hash.add(pixels.as_flattened());

        let mut pixels = [[0x77u8; 4]; 16];
        let flag = rgbcx::unpack_bc3(&block, &mut pixels, mode);
        hash.add(&[u8::from(flag)]);
        hash.add(pixels.as_flattened());

        let mut bytes = [0x77u8; 64];
        rgbcx::unpack_bc4(first, &mut bytes, 1);
        rgbcx::unpack_bc4(second, &mut bytes[16..], 3);
        hash.add(&bytes);

        let mut bytes = [0x77u8; 64];
        rgbcx::unpack_bc5(&block, &mut bytes, 0, 1, 4);
        rgbcx::unpack_bc5(&block, &mut bytes, 3, 2, 4);
        hash.add(&bytes);

        // A solid block of a made-up colour, and of one whose channels are close together.
        let encoder = &encoders[((i / 4) % 4) as usize];
        let mut solid = [0u8; 8];
        let (r, g, b) = (random.next() % 256, random.next() % 256, random.next() % 256);
        encoder.encode_bc1_solid_block(&mut solid, r, g, b, i % 2 == 0);
        hash.add(&solid);
        let (g, b) = ((r + random.next() % 3) % 256, (r + random.next() % 3) % 256);
        encoder.encode_bc1_solid_block(&mut solid, r, g, b, i % 2 == 1);
        hash.add(&solid);

        if (i + 1) % 100000 == 0 || i + 1 == blocks {
            println!("unpack {} {:016x}", i + 1, hash.value);
        }
    }
    println!("unpack punchthrough: {punchthrough}");
}

fn dump_bc1(seed: u64, blocks: u32) {
    let encoders = MODES.map(Rgbcx::new);
    let mut random = Random { state: seed };
    let mut hash = Hash::new();
    let mut three_color = 0u32;
    for i in 0..blocks {
        // The four ways of interpolating take turns, a hundred blocks each.
        let mode = MODES[((i / 100) % 4) as usize];
        let encoder = &encoders[((i / 100) % 4) as usize];

        let pixels = make_pixels(&mut random);

        let mut forced = [0u8; 16];
        for value in &mut forced {
            *value = (random.next() % 4) as u8;
        }
        let options = random.next();
        let force = if options & 15 == 0 { Some(&forced) } else { None };

        let mut block = [0xEEu8; 8];
        if i % 3 != 2 {
            // By level: every level in turn, the slowest (19) once in 64 of its turns.
            let mut level = i % 20;
            if level == 19 && (i / 20) % 64 != 0 {
                level = 5 + (i / 20) % 3;
            }
            encoder.encode_bc1(level, &mut block, &pixels, options & 16 != 0, options & 32 != 0, force);
        } else {
            // By flags: any of them, with made-up numbers of orderings and rounds.
            const FLAGS: [u32; 13] = [
                rgbcx::ENCODE_BC1_USE_LIKELY_TOTAL_ORDERINGS,
                rgbcx::ENCODE_BC1_TWO_LEAST_SQUARES_PASSES,
                rgbcx::ENCODE_BC1_USE_3COLOR_BLOCKS_FOR_BLACK_PIXELS,
                rgbcx::ENCODE_BC1_USE_3COLOR_BLOCKS,
                rgbcx::ENCODE_BC1_ITERATIVE,
                rgbcx::ENCODE_BC1_BOUNDING_BOX,
                rgbcx::ENCODE_BC1_USE_FASTER_MSE_EVAL,
                rgbcx::ENCODE_BC1_USE_FULL_MSE_EVAL,
                rgbcx::ENCODE_BC1_USE_2D_LS,
                rgbcx::ENCODE_BC1_USE_6_POWER_ITERS,
                rgbcx::ENCODE_BC1_TRY_ALL_INITIAL_ENDPOINTS,
                rgbcx::ENCODE_BC1_BOUNDING_BOX_INT,
                0,
            ];
            let mut flags = 0u32;
            let bits = random.next();
            for (k, flag) in FLAGS.iter().enumerate() {
                if bits & (1 << k) != 0 {
                    flags |= flag;
                }
            }
            // (Without a need for the block's error the encoder takes one first guess only.)
            let needs_error = flags & (rgbcx::ENCODE_BC1_USE_LIKELY_TOTAL_ORDERINGS | rgbcx::ENCODE_BC1_USE_3COLOR_BLOCKS | rgbcx::ENCODE_BC1_USE_FULL_MSE_EVAL) != 0;
            if bits & (1 << 13) != 0 && needs_error {
                flags |= (random.next() % 40) << rgbcx::ENCODE_BC1_ENDPOINT_SEARCH_ROUNDS_SHIFT;
            }
            if !needs_error && flags & rgbcx::ENCODE_BC1_ENDPOINT_SEARCH_ROUNDS_MASK == 0 {
                flags &= !rgbcx::ENCODE_BC1_TRY_ALL_INITIAL_ENDPOINTS;
            }
            let (orderings4, orderings3) = (random.next() % 140, random.next() % 40);
            encoder.encode_bc1_with_flags(&mut block, &pixels, flags, orderings4, orderings3, force);
        }
        hash.add(&block);

        let mut unpacked = [[0u8; 4]; 16];
        let flag = rgbcx::unpack_bc1(&block, &mut unpacked, true, mode);
        three_color += u32::from(flag);
        hash.add(&[u8::from(flag)]);
        hash.add(unpacked.as_flattened());

        if (i + 1) % 20000 == 0 || i + 1 == blocks {
            println!("bc1 {} {:016x}", i + 1, hash.value);
        }
    }
    println!("bc1 blocks of three colours: {three_color}");
}

fn dump_bc345(seed: u64, blocks: u32) {
    let encoders = MODES.map(Rgbcx::new);
    let mut random = Random { state: seed };
    let mut hash = Hash::new();
    let mut error = 0u64;
    for i in 0..blocks {
        let mode = MODES[((i / 100) % 4) as usize];
        let encoder = &encoders[((i / 100) % 4) as usize];

        let pixels = make_pixels(&mut random);
        let flat = pixels.as_flattened();
        let options = random.next();
        let level = options % 13;
        let radius = (options >> 8) % 6;
        let modes = 1 + (options >> 12) % 3;
        let mut forced = [0u8; 16];
        for value in &mut forced {
            *value = (random.next() % 8) as u8;
        }

        let mut block = [0xEEu8; 16];
        let mut unpacked = [[0u8; 4]; 16];
        encoder.encode_bc3(level, &mut block, &pixels);
        hash.add(&block);
        let flag = rgbcx::unpack_bc3(&block, &mut unpacked, mode);
        hash.add(&[u8::from(flag)]);
        hash.add(unpacked.as_flattened());

        // (Without a need for the block's error the encoder takes one first guess only.)
        let mut flags = options >> 16;
        if flags & (rgbcx::ENCODE_BC1_USE_LIKELY_TOTAL_ORDERINGS | rgbcx::ENCODE_BC1_USE_FULL_MSE_EVAL) == 0 {
            flags &= !rgbcx::ENCODE_BC1_TRY_ALL_INITIAL_ENDPOINTS;
        }
        let mut block = [0xEEu8; 16];
        encoder.encode_bc3_with_flags(&mut block, &pixels, flags, 1 + (options >> 4) % 12);
        hash.add(&block);

        let mut block = [0xEEu8; 16];
        encoder.encode_bc3_hq(level, &mut block, &pixels, radius, modes);
        hash.add(&block);

        let mut block = [0xEEu8; 16];
        let channel = (i % 4) as usize;
        {
            let (first, second) = block.split_at_mut(8);
            rgbcx::encode_bc4(first.try_into().unwrap(), &flat[channel..], 4);
            error += u64::from(rgbcx::encode_bc4_hq(second.try_into().unwrap(), &flat[channel..], 4, radius, modes, if options & 0x80 != 0 { Some(&forced) } else { None }));
        }
        hash.add(&block);
        let mut bytes = [0u8; 32];
        let (first, second) = halves(&block);
        rgbcx::unpack_bc4(first, &mut bytes, 1);
        rgbcx::unpack_bc4(second, &mut bytes[16..], 1);
        hash.add(&bytes);

        let mut block = [0xEEu8; 16];
        rgbcx::encode_bc5(&mut block, flat, 0, 1, 4);
        hash.add(&block);
        rgbcx::encode_bc5(&mut block, flat, 2, 3, 4);
        hash.add(&block);
        rgbcx::encode_bc5_hq(&mut block, flat, 1, 2, 4, radius, modes);
        hash.add(&block);
        let mut bytes = [0x77u8; 64];
        rgbcx::unpack_bc5(&block, &mut bytes, 1, 2, 4);
        hash.add(&bytes);

        if (i + 1) % 20000 == 0 || i + 1 == blocks {
            println!("bc345 {} {:016x}", i + 1, hash.value);
        }
    }
    println!("bc345 error of the searched BC4 blocks: {error}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(what), Some(seed), Some(blocks)) = (args.get(1), args.get(2).and_then(|s| s.parse::<u64>().ok()), args.get(3).and_then(|s| s.parse::<u32>().ok())) else {
        eprintln!("usage: dump <what> <seed> <blocks>   (see the top of dump.rs)");
        std::process::exit(2);
    };
    match what.as_str() {
        "bc7decomp" => dump_bc7decomp(seed, blocks),
        "unpack" => dump_unpack(seed, blocks),
        "bc1" => dump_bc1(seed, blocks),
        "bc345" => dump_bc345(seed, blocks),
        _ => std::process::exit(2),
    }
}
