//! Makes the made-up test videos in tests/data out of a real one, for the parts
//! of the format no encoder at hand writes.
//!
//!     craft <640x480 4:2:0 video> <out: crafted.ogv> <out: dropped.ogv>
//!           <out: nokey.ogv> <out: toolong.ogv> <out: nomatrix.ogv>
//!
//! The first argument is a short Theora video of 640 by 480 in 4:2:0 (the sizes
//! below are worked out for that; tests/data/make.sh makes one with ffmpeg).
//! The outputs keep its frames.
//!
//! - crafted: the setup header is written again so that the quantisation
//!   matrices of inter blocks are said to be those of intra blocks (one of the
//!   three ways the header has of saying where a set of matrices comes from,
//!   and the one encoders do not use). After the first key frame come two
//!   frames written here bit by bit: a key frame with three quality indices,
//!   and an inter frame with two, each with a run of block quality flags as
//!   long as the format has them (4129, which is followed by a flag of its
//!   own). Past what is written the packets end, and the decoder reads zeros
//!   for the rest.
//! - dropped: the stream without its first key frame, and with an empty packet
//!   in its place, so that decoding begins with a dropped frame.
//! - nokey: the stream without its first key frame, so that decoding begins
//!   with inter frames that have nothing to refer to.
//! - toolong and nomatrix: the headers and one frame, with a setup header no
//!   decoder may take: its first set of quantisation matrices has ranges that
//!   add up to too much, or asks for a base matrix that is not there.

use ogg_rs::{PackReaderB, PackWriterB, Packet, StreamState};
use std::io::Write as _;

#[path = "dump.rs"]
mod dump;

/// The code of a run of super blocks or of block flags of the longest kind: 34
/// to 4129.
fn long_run(w: &mut PackWriterB, run: u32) {
    assert!((34..=4129).contains(&run));
    w.write(0b111111, 6);
    w.write(run - 34, 12);
}

fn ilog(mut v: u32) -> i32 {
    let mut ret = 0;
    while v != 0 {
        ret += 1;
        v >>= 1;
    }
    ret
}

/// What to write a setup header's quantisation matrices as.
#[derive(Clone, Copy, PartialEq)]
enum Ranges {
    /// The inter matrices are said to be the intra ones.
    Copies,
    /// The first set's ranges add up to more than the 63 they have to.
    TooLong,
    /// The first set asks for a base matrix the header does not have.
    NoSuchMatrix,
}

/// The setup header with the ranges of its quantisation matrices written again.
fn setup_with(setup: &[u8], ranges: Ranges) -> Vec<u8> {
    let mut r = PackReaderB::new(setup);
    let mut w = PackWriterB::new();
    let copy = |r: &mut PackReaderB, w: &mut PackWriterB, bits: i32| -> u32 {
        let value = r.read(bits) as u32;
        w.write(value, bits);
        value
    };
    // The packet type and "theora".
    for _ in 0..7 {
        copy(&mut r, &mut w, 8);
    }
    // The loop filter limits, the AC and the DC scales.
    let nbits = copy(&mut r, &mut w, 3) as i32;
    for _ in 0..64 {
        copy(&mut r, &mut w, nbits);
    }
    for _ in 0..2 {
        let nbits = copy(&mut r, &mut w, 4) as i32 + 1;
        for _ in 0..64 {
            copy(&mut r, &mut w, nbits);
        }
    }
    // The base matrices.
    let nbase_mats = copy(&mut r, &mut w, 9) + 1;
    for _ in 0..nbase_mats * 64 {
        copy(&mut r, &mut w, 8);
    }
    let nbits = ilog(nbase_mats - 1);
    // The six sets of ranges: read all, write the three intra ones as they are.
    for i in 0..6 {
        let keep = i < 3 && ranges == Ranges::Copies;
        let mut sink = PackWriterB::new();
        let w = if keep { &mut w } else { &mut sink };
        if i > 0 {
            let new = copy(&mut r, w, 1);
            if new == 0 {
                if i >= 3 {
                    copy(&mut r, w, 1);
                }
                continue;
            }
        }
        copy(&mut r, w, nbits);
        let mut qi = 0;
        while qi < 63 {
            qi += copy(&mut r, w, ilog(62 - qi)) + 1;
            copy(&mut r, w, nbits);
        }
    }
    match ranges {
        // The three inter ones: not new, and those of the intra blocks of the same
        // plane.
        Ranges::Copies => {
            for _ in 0..3 {
                w.write(0, 1);
                w.write(1, 1);
            }
        }
        // One range of 64 quality indices, where there are 63 to share out.
        Ranges::TooLong => {
            w.write(0, nbits);
            w.write(63, 6);
            w.write(0, nbits);
        }
        // One range of the right length, from a matrix past the last.
        Ranges::NoSuchMatrix => {
            assert!(
                nbase_mats < 1 << nbits,
                "every index the header can write is a matrix it has"
            );
            w.write(nbase_mats, nbits);
            w.write(62, 6);
            w.write(0, nbits);
        }
    }
    // The Huffman trees, to the end.
    loop {
        let bit = r.read1();
        if bit < 0 {
            break;
        }
        w.write(bit as u32, 1);
    }
    w.get_buffer().to_vec()
}

fn write_file(path: &str, packets: &[Vec<u8>]) {
    let mut stream = StreamState::new(0x4e6f6f6c);
    let mut file = Vec::new();
    for (i, packet) in packets.iter().enumerate() {
        let last = i + 1 == packets.len();
        stream.packetin(&Packet {
            packet,
            e_o_s: i64::from(last),
            granulepos: if i < 3 { 0 } else { i as i64 - 2 },
            ..Packet::default()
        });
        // Each header on a page of its own, as the format asks.
        while let Some(page) = if i < 3 || last {
            stream.flush()
        } else {
            stream.pageout()
        } {
            file.extend_from_slice(page.header);
            file.extend_from_slice(page.body);
        }
    }
    std::fs::File::create(path)
        .unwrap()
        .write_all(&file)
        .unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 7 {
        eprintln!(
            "usage: craft <640x480 4:2:0 video> <out: crafted.ogv> <out: dropped.ogv> <out: nokey.ogv> <out: toolong.ogv> <out: nomatrix.ogv>"
        );
        std::process::exit(2);
    }
    let packets = dump::demux(&std::fs::read(&args[1]).unwrap());
    assert!(
        packets.len() > 5,
        "the video needs its three headers and some frames"
    );
    // 640 by 480 in 4:2:0: 80x60 luma blocks and twice 40x30 chroma blocks, in
    // 20x15 and twice 10x8 super blocks.
    const NFRAGS: u32 = 80 * 60 + 2 * 40 * 30;
    const NSBS: u32 = 20 * 15 + 2 * 10 * 8;
    const NMBS: u32 = 40 * 30;

    // A key frame with three quality indices.
    let mut key = PackWriterB::new();
    key.write(0, 1); // a data packet
    key.write(0, 1); // a key frame
    key.write(20, 6);
    key.write(1, 1);
    key.write(30, 6);
    key.write(1, 1);
    key.write(40, 6);
    key.write(0, 3);
    // Which blocks do not use the first index: all of them, in a run of 4129 and
    // the rest.
    key.write(1, 1);
    long_run(&mut key, 4129);
    key.write(1, 1); // the flag after a run of the full length
    long_run(&mut key, NFRAGS - 4129);
    // Which of those use the third: the first 4129.
    key.write(1, 1);
    long_run(&mut key, 4129);
    key.write(0, 1);
    long_run(&mut key, NFRAGS - 4129);
    key.write(0, 8); // the Huffman tables of the DC tokens

    // An inter frame with two quality indices, every block coded, nothing moving.
    let mut inter = PackWriterB::new();
    inter.write(0, 1);
    inter.write(1, 1); // an inter frame
    inter.write(25, 6);
    inter.write(1, 1);
    inter.write(45, 6);
    inter.write(0, 1);
    // No super block is partly coded; all are fully coded.
    inter.write(0, 1);
    long_run(&mut inter, NSBS);
    inter.write(1, 1);
    long_run(&mut inter, NSBS);
    // Modes: scheme 5, whose shortest code is "no motion".
    inter.write(5, 3);
    for _ in 0..NMBS {
        inter.write(0, 1);
    }
    inter.write(0, 1); // how motion vectors are coded (there are none)
    inter.write(0, 1);
    long_run(&mut inter, 4129);
    inter.write(1, 1);
    long_run(&mut inter, NFRAGS - 4129);
    inter.write(0, 8);

    let mut crafted = packets[..4].to_vec();
    crafted[2] = setup_with(&packets[2], Ranges::Copies);
    crafted.push(key.get_buffer().to_vec());
    crafted.push(inter.get_buffer().to_vec());
    crafted.extend_from_slice(&packets[4..]);
    write_file(&args[2], &crafted);

    let mut dropped = packets[..3].to_vec();
    dropped.push(Vec::new());
    dropped.extend_from_slice(&packets[4..]);
    write_file(&args[3], &dropped);

    let mut nokey = packets[..3].to_vec();
    nokey.extend_from_slice(&packets[4..]);
    write_file(&args[4], &nokey);

    for (out, ranges) in [
        (&args[5], Ranges::TooLong),
        (&args[6], Ranges::NoSuchMatrix),
    ] {
        let mut bad = packets[..4].to_vec();
        bad[2] = setup_with(&packets[2], ranges);
        write_file(out, &bad);
    }
}
