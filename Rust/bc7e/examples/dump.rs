//! The Rust half of the comparison with bc7e.ispc: packs made-up blocks with the port and
//! prints a hash of the blocks for each group, as `compare/dump.cpp` does with the ISPC
//! encoder. `compare/compare.sh` compares the two.
//!
//!   dump presets <seed> <blocks> [file]    the same blocks with each of the seven profiles,
//!                                          for both error measures
//!   dump settings <seed> <blocks> [file]   the blocks in groups of 32, each group with
//!                                          settings made up from the seed
//!
//! With a file named, every packed block is written to it as well.

use bc7e::Bc7e;
use std::io::Write;

#[path = "../tests/made_up/mod.rs"]
mod made_up;

use made_up::{hash, make_blocks, make_settings, Random, PROFILES};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(what), Some(seed), Some(blocks)) = (args.get(1), args.get(2).and_then(|s| s.parse::<u64>().ok()), args.get(3).and_then(|s| s.parse::<u32>().ok())) else {
        eprintln!("usage: dump presets|settings <seed> <blocks> [file]");
        std::process::exit(2);
    };
    let presets = what == "presets";
    if !presets && what != "settings" {
        std::process::exit(2);
    }
    let mut random = Random { state: seed };
    let mut file = args.get(4).map(|path| std::fs::File::create(path).expect("the file for the blocks"));

    let encoder = Bc7e::new();
    let pixels = make_blocks(&mut random, blocks);
    let mut packed = vec![[0u8; 16]; blocks as usize];
    let mut modes = [0u32; 9];

    if presets {
        for (name, profile) in PROFILES {
            for perceptual in [false, true] {
                encoder.compress_blocks(&mut packed, &pixels, &profile(perceptual));
                println!("{name} {} {:016x}", if perceptual { "perceptual" } else { "linear" }, hash(&packed, &mut modes));
                if let Some(file) = &mut file {
                    file.write_all(packed.as_flattened()).expect("writing the blocks");
                }
            }
        }
    } else {
        let mut first = 0usize;
        while first < blocks as usize {
            let count = (blocks as usize - first).min(32);
            let params = make_settings(&mut random);
            encoder.compress_blocks(&mut packed[first..first + count], &pixels[first..first + count], &params);
            first += count;
        }
        println!("settings {:016x}", hash(&packed, &mut modes));
        if let Some(file) = &mut file {
            file.write_all(packed.as_flattened()).expect("writing the blocks");
        }
    }
    print!("blocks by mode:");
    for count in modes {
        print!(" {count}");
    }
    println!();
}
