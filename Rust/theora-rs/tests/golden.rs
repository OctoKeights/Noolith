//! The dumps of examples/dump.rs for the videos in tests/data, against what
//! libtheora 1.1.1 printed for them (compare/dump.c, hashed): the port checked
//! against the C library without it there. Each video is decoded at several
//! post-processing levels, whole and with its packets damaged (the third number
//! is the damage's seed; 0 is none).
//!
//! compare/compare.sh does the same against the library itself, for any videos
//! and as many seeds as wanted. The values below are what its C side prints:
//! `dump <file> <level> <seed>`, hashed as `hash_of` does.

#[path = "../examples/dump.rs"]
mod dump;

const GOLDEN: &[(&str, i32, u32, u32)] = &[
    ("bitrate.ogv", 0, 0, 0x48041c63),
    ("bitrate.ogv", 3, 0, 0x07c67d4e),
    ("bitrate.ogv", 7, 0, 0xdf551d1a),
    ("bitrate.ogv", 0, 1, 0xb6567fdb),
    ("bitrate.ogv", 7, 2, 0x24aa8c02),
    ("bitrate.ogv", 4, 3, 0x563c1456),
    ("bitrate.ogv", 0, 4, 0x4270e033),
    ("bitrate.ogv", 6, 8, 0x6599cdf1),
    ("crafted.ogv", 0, 0, 0xf70d7425),
    ("crafted.ogv", 3, 0, 0xc1a8ca37),
    ("crafted.ogv", 7, 0, 0x5d255a37),
    ("crafted.ogv", 0, 1, 0xcd724b42),
    ("crafted.ogv", 7, 2, 0x00dd639b),
    ("crafted.ogv", 4, 3, 0xd818b1d4),
    ("crafted.ogv", 0, 4, 0xaf9276f2),
    ("crafted.ogv", 6, 8, 0x4618f5e6),
    ("dropped.ogv", 0, 0, 0x3d70c814),
    ("dropped.ogv", 3, 0, 0x88ce43e1),
    ("dropped.ogv", 7, 0, 0x54396f24),
    ("dropped.ogv", 0, 1, 0x00273c64),
    ("dropped.ogv", 7, 2, 0xef9afb2b),
    ("dropped.ogv", 4, 3, 0x72ff9445),
    ("dropped.ogv", 0, 4, 0x4e9e1aa6),
    ("dropped.ogv", 6, 8, 0x4295041d),
    ("moving.ogv", 0, 0, 0xab07e685),
    ("moving.ogv", 3, 0, 0xb01c45e1),
    ("moving.ogv", 7, 0, 0xceac5b47),
    ("moving.ogv", 0, 1, 0xca5480e2),
    ("moving.ogv", 7, 2, 0x47d1b234),
    ("moving.ogv", 4, 3, 0x9c6385bf),
    ("moving.ogv", 0, 4, 0x1680bff7),
    ("moving.ogv", 6, 8, 0x2f1c29a4),
    ("nokey.ogv", 0, 0, 0x262f4024),
    ("nokey.ogv", 3, 0, 0x29c7c449),
    ("nokey.ogv", 7, 0, 0x2fe22e24),
    ("nokey.ogv", 0, 1, 0x262f4024),
    ("nokey.ogv", 7, 2, 0x895276ac),
    ("nokey.ogv", 4, 3, 0x1e21198a),
    ("nokey.ogv", 0, 4, 0xd11b600e),
    ("nokey.ogv", 6, 8, 0x8da68e7e),
    ("nomatrix.ogv", 0, 0, 0x2419128a),
    ("nomatrix.ogv", 3, 0, 0x2419128a),
    ("nomatrix.ogv", 7, 0, 0x2419128a),
    ("nomatrix.ogv", 0, 1, 0x2419128a),
    ("nomatrix.ogv", 7, 2, 0x2419128a),
    ("nomatrix.ogv", 4, 3, 0x2419128a),
    ("nomatrix.ogv", 0, 4, 0x53decb6c),
    ("nomatrix.ogv", 6, 8, 0xff725fc3),
    ("p420.ogv", 0, 0, 0x4940720a),
    ("p420.ogv", 3, 0, 0xabf1843c),
    ("p420.ogv", 7, 0, 0xc1e95b1f),
    ("p420.ogv", 0, 1, 0x0ed6f95e),
    ("p420.ogv", 7, 2, 0x56ed8852),
    ("p420.ogv", 4, 3, 0x6dc440b2),
    ("p420.ogv", 0, 4, 0x69d37fa7),
    ("p420.ogv", 6, 8, 0x69d37fa7),
    ("p422.ogv", 0, 0, 0x69f0cbf2),
    ("p422.ogv", 3, 0, 0xe635a0ab),
    ("p422.ogv", 7, 0, 0x792469c6),
    ("p422.ogv", 0, 1, 0x29e988bf),
    ("p422.ogv", 7, 2, 0xce32662a),
    ("p422.ogv", 4, 3, 0xc39b1f8c),
    ("p422.ogv", 0, 4, 0x44e55d3c),
    ("p422.ogv", 6, 8, 0xe8be774a),
    ("p444.ogv", 0, 0, 0x287e40ef),
    ("p444.ogv", 3, 0, 0xdd8d13df),
    ("p444.ogv", 7, 0, 0x29a22711),
    ("p444.ogv", 0, 1, 0x0ce8d9e1),
    ("p444.ogv", 7, 2, 0xcd81a8c2),
    ("p444.ogv", 4, 3, 0x94e5f32d),
    ("p444.ogv", 0, 4, 0x3b55f24a),
    ("p444.ogv", 6, 8, 0x7ccb187a),
    ("still.ogv", 0, 0, 0x5027a0fa),
    ("still.ogv", 3, 0, 0x48017d3d),
    ("still.ogv", 7, 0, 0xe01bd465),
    ("still.ogv", 0, 1, 0x5027a0fa),
    ("still.ogv", 7, 2, 0xe01bd465),
    ("still.ogv", 4, 3, 0x36b1994e),
    ("still.ogv", 0, 4, 0xb9104339),
    ("still.ogv", 6, 8, 0x21ced486),
    ("tiny.ogv", 0, 0, 0x4ff0181f),
    ("tiny.ogv", 3, 0, 0x3de98c90),
    ("tiny.ogv", 7, 0, 0xc1e36868),
    ("tiny.ogv", 0, 1, 0xfd9b30ed),
    ("tiny.ogv", 7, 2, 0x7c45bceb),
    ("tiny.ogv", 4, 3, 0xe3521793),
    ("tiny.ogv", 0, 4, 0xe0595a95),
    ("tiny.ogv", 6, 8, 0x33374c67),
    ("toolong.ogv", 0, 0, 0x2419128a),
    ("toolong.ogv", 3, 0, 0x2419128a),
    ("toolong.ogv", 7, 0, 0x2419128a),
    ("toolong.ogv", 0, 1, 0x2419128a),
    ("toolong.ogv", 7, 2, 0x2419128a),
    ("toolong.ogv", 4, 3, 0x2419128a),
    ("toolong.ogv", 0, 4, 0x53decb6c),
    ("toolong.ogv", 6, 8, 0xff725fc3),
];

#[test]
fn the_same_as_libtheora() {
    for &(name, level, seed, expected) in GOLDEN {
        let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(&path).unwrap();
        let text = dump::run(&bytes, level, seed);
        assert_eq!(
            dump::hash_of(&text),
            expected,
            "{name} at level {level} with seed {seed}"
        );
    }
}
