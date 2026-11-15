//! The Rust half of the comparison with bc7enc_rdo: runs the port over made-up blocks and
//! prints a running hash of what comes out, as `compare/dump.cpp` does with the C++ library.
//! `compare/compare.sh` compares the two.
//!
//!   dump bc7decomp <seed> <blocks>   BC7 blocks of every mode (and of none) unpacked

use bc7enc_rdo::bc7decomp;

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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(what), Some(seed), Some(blocks)) = (args.get(1), args.get(2).and_then(|s| s.parse::<u64>().ok()), args.get(3).and_then(|s| s.parse::<u32>().ok())) else {
        eprintln!("usage: dump <what> <seed> <blocks>   (see the top of dump.rs)");
        std::process::exit(2);
    };
    match what.as_str() {
        "bc7decomp" => dump_bc7decomp(seed, blocks),
        _ => std::process::exit(2),
    }
}
