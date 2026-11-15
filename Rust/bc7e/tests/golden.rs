//! The port against results recorded from bc7e.ispc itself, so that a change shows without
//! the ISPC compiler at hand.
//!
//! `tests/data/expected.txt` is what `compare/dump.cpp`, built against the strict build of
//! bc7e.ispc (see `compare/compare.sh`), prints for `presets 1 300` and then `settings 1 3000`:
//! a hash of the packed blocks for each of the seven profiles with each error measure, and one
//! for 3,000 blocks packed with 94 made-up settings. `compare/compare.sh` is the full
//! comparison.

mod made_up;

use bc7e::Bc7e;
use made_up::{hash, make_blocks, make_settings, Random, PROFILES};

#[test]
fn packs_as_the_ispc_encoder_does() {
    let encoder = Bc7e::new();
    let mut printed = String::new();

    // presets 1 300
    let mut random = Random { state: 1 };
    let pixels = make_blocks(&mut random, 300);
    let mut packed = vec![[0u8; 16]; pixels.len()];
    let mut modes = [0u32; 9];
    for (name, profile) in PROFILES {
        for perceptual in [false, true] {
            encoder.compress_blocks(&mut packed, &pixels, &profile(perceptual));
            printed += &format!("{name} {} {:016x}\n", if perceptual { "perceptual" } else { "linear" }, hash(&packed, &mut modes));
        }
    }
    printed += &format!("blocks by mode:{}\n", modes.map(|count| format!(" {count}")).concat());

    // settings 1 3000
    let mut random = Random { state: 1 };
    let pixels = make_blocks(&mut random, 3000);
    let mut packed = vec![[0u8; 16]; pixels.len()];
    let mut modes = [0u32; 9];
    for (packed, pixels) in packed.chunks_mut(32).zip(pixels.chunks(32)) {
        encoder.compress_blocks(packed, pixels, &make_settings(&mut random));
    }
    printed += &format!("settings {:016x}\n", hash(&packed, &mut modes));
    printed += &format!("blocks by mode:{}\n", modes.map(|count| format!(" {count}")).concat());

    let expected = include_str!("data/expected.txt");
    for (line, (ours, theirs)) in printed.lines().zip(expected.lines()).enumerate() {
        assert_eq!(ours, theirs, "line {}", line + 1);
    }
    assert_eq!(printed.lines().count(), expected.lines().count());
    // Every mode is in there.
    assert!(modes[..8].iter().all(|&count| count > 0), "{modes:?}");
}
