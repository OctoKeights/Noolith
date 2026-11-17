//! Prints what the port makes of a video, for comparing with libtheora
//! (compare/dump.c prints the same from the C library). See compare/compare.sh.
//!
//!     dump <file> <post-processing level> [seed]
//!
//! The file is an Ogg file; its first Theora stream is decoded. With a seed
//! (not 0), the packets are damaged first: bits flipped, packets cut short or
//! emptied.

#![allow(dead_code, clippy::manual_is_multiple_of)]

use ogg_rs::{StreamState, SyncState};
use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use theora_rs::{
    Comment, DecCtx, Info, Packet, YCbCrBuffer, decode_headerin, packet_isheader, packet_iskeyframe,
};

struct Random(u32);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        self.0 >> 8
    }
}

fn hash_bytes(mut h: u32, data: &[u8]) -> u32 {
    for &byte in data {
        h ^= u32::from(byte);
        h = h.wrapping_mul(16777619);
    }
    h
}

/// Every page of the file, the first stream whose first packet is a Theora
/// header.
pub fn demux(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut packets = Vec::new();
    let mut sync = SyncState::new();
    sync.write(bytes);
    let mut stream: Option<StreamState> = None;
    loop {
        let (got, page) = sync.pageout();
        if got == 0 {
            break;
        }
        let Some(page) = page else { continue };
        match &mut stream {
            None => {
                if !page.bos() {
                    continue;
                }
                let mut probe = StreamState::new(page.serialno());
                probe.pagein(&page);
                let theora = matches!(probe.packetpeek(), (1, Some(first)) if first.packet.len() >= 7 && first.packet[0] == 0x80 && &first.packet[1..7] == b"theora");
                if !theora {
                    continue;
                }
                stream = Some(probe);
            }
            Some(stream) => {
                if i64::from(page.serialno()) != stream.serialno() {
                    continue;
                }
                stream.pagein(&page);
            }
        }
        let stream = stream.as_mut().unwrap();
        while let (1, Some(packet)) = stream.packetout() {
            packets.push(packet.packet.to_vec());
        }
    }
    packets
}

fn damage(packets: &mut [Vec<u8>], random: &mut Random) {
    let headers = random.0 % 4 == 0; // Every fourth seed goes for the headers.

    // And no two videos are damaged alike.
    random.0 ^= (packets.len() as u32).wrapping_mul(2654435761);
    for (i, packet) in packets.iter_mut().enumerate() {
        let r = random.next() % 100;
        let mut flips = 0;
        if packet.is_empty() {
            continue;
        }
        if i < 3 {
            if headers {
                if r < 50 {
                    flips = random.next() % 4 + 1;
                }
            } else if r < 2 {
                flips = 1;
            }
        } else if r < 30 {
            flips = random.next() % 3 + 1;
        } else if r == 98 {
            packet.clear();
        } else if r == 99 {
            let to = (random.next() % packet.len() as u32) as usize;
            packet.truncate(to);
        }
        for _ in 0..flips {
            let at = (random.next() % packet.len() as u32) as usize;
            let bit = random.next() % 8;
            packet[at] ^= 1u8 << bit;
        }
    }
}

fn print_bytes(out: &mut String, what: &str, data: &[u8]) {
    write!(out, "{what} {} ", data.len()).unwrap();
    for byte in data {
        write!(out, "{byte:02x}").unwrap();
    }
    out.push('\n');
}

/// What C sees of a string: up to its first zero.
fn c_str(s: &[u8]) -> &[u8] {
    &s[..s.iter().position(|&b| b == 0).unwrap_or(s.len())]
}

/// What `dump <file> <pp_level> <seed>` prints for a file's bytes.
pub fn run(bytes: &[u8], pp_level: i32, seed: u32) -> String {
    let mut out = String::new();
    let mut packets = demux(bytes);
    writeln!(out, "packets {}", packets.len()).unwrap();
    if seed != 0 {
        damage(&mut packets, &mut Random(seed));
    }

    let mut info = Info::new();
    let mut comment = Comment::new();
    let mut setup = None;
    let mut first_data = packets.len();
    let mut ret = 0;
    for (i, bytes) in packets.iter().enumerate() {
        let p = Packet {
            packet: bytes,
            b_o_s: i64::from(i == 0),
            granulepos: -1,
            packetno: i as i64,
            ..Packet::default()
        };
        writeln!(out, "is {} {}", packet_isheader(&p), packet_iskeyframe(&p)).unwrap();
        ret = decode_headerin(&mut info, &mut comment, &mut setup, &p);
        writeln!(out, "headerin {ret}").unwrap();
        if ret <= 0 {
            first_data = i;
            break;
        }
    }
    writeln!(
        out,
        "info {}.{}.{} {}x{} {}x{}+{}+{} {}/{} {}/{} {} {} {} {} {}",
        info.version_major,
        info.version_minor,
        info.version_subminor,
        info.frame_width,
        info.frame_height,
        info.pic_width,
        info.pic_height,
        info.pic_x,
        info.pic_y,
        info.fps_numerator,
        info.fps_denominator,
        info.aspect_numerator,
        info.aspect_denominator,
        info.colorspace,
        info.pixel_fmt as i32,
        info.target_bitrate,
        info.quality,
        info.keyframe_granule_shift
    )
    .unwrap();
    if let Some(vendor) = &comment.vendor {
        print_bytes(&mut out, "vendor", c_str(vendor));
    }
    for user_comment in &comment.user_comments {
        print_bytes(&mut out, "comment", user_comment);
    }
    {
        // The functions a program makes comments of its own with.
        let text =
            |bytes: Option<&[u8]>| String::from_utf8_lossy(bytes.unwrap_or(b"(null)")).into_owned();
        let mut made = Comment::new();
        made.add(b"TITLE=first");
        made.add_tag(b"Artist", b"someone");
        made.add(b"title=second");
        made.add(b"TITLES=not this");
        writeln!(
            out,
            "made {} {} {} {} {} {} {}",
            made.user_comments.len(),
            made.query_count(b"title"),
            text(made.query(b"Title", 0)),
            text(made.query(b"TITLE", 1)),
            text(made.query(b"artist", 0)),
            i32::from(made.query(b"TITLE", 2).is_none()),
            text(Some(&made.user_comments[1]))
        )
        .unwrap();
        writeln!(
            out,
            "version {} {:06x}",
            theora_rs::version_string(),
            theora_rs::version_number()
        )
        .unwrap();
    }
    writeln!(out, "encoders {}", comment.query_count(b"ENCODER")).unwrap();
    if let Some(encoder) = comment.query(b"encoder", 0) {
        print_bytes(&mut out, "encoder", encoder);
    }
    let (0, Some(setup)) = (ret, &setup) else {
        out.push_str("no decoder\n");
        return out;
    };
    // A damaged header can describe a frame of gigabytes, which both sides then
    // decode alike, for minutes: it is the caller's to refuse those, and this
    // caller does.
    if u64::from(info.frame_width) * u64::from(info.frame_height) > 1 << 24 {
        out.push_str("too large\n");
        return out;
    }
    let Some(mut decoder) = DecCtx::alloc(&info, setup) else {
        out.push_str("no decoder\n");
        return out;
    };
    writeln!(
        out,
        "pplevel max {} set {} bad {}",
        decoder.pplevel_max(),
        decoder.set_pplevel(pp_level),
        decoder.set_pplevel(8)
    )
    .unwrap();
    let stripes = Arc::new(AtomicU32::new(2166136261));
    let stripes_seen = stripes.clone();
    decoder.set_stripe_cb(Some(Box::new(
        move |buffer: &YCbCrBuffer, y0: i32, yend: i32| {
            let mut h = stripes_seen.load(Ordering::Relaxed);
            h = (h ^ y0 as u32).wrapping_mul(16777619);
            h = (h ^ yend as u32).wrapping_mul(16777619);
            // The rows the callback is told are ready, of the luma plane.
            let mut row = y0 * 8;
            while row < yend * 8 && row < buffer[0].height {
                let at = row as usize * buffer[0].stride as usize;
                h = hash_bytes(h, &buffer[0].data[at..at + buffer[0].width as usize]);
                row += 1;
            }
            stripes_seen.store(h, Ordering::Relaxed);
        },
    )));
    for (frame, bytes) in packets[first_data..].iter().enumerate() {
        let p = Packet {
            packet: bytes,
            granulepos: -1,
            packetno: (first_data + frame) as i64,
            ..Packet::default()
        };
        let mut granpos = -7;
        if frame == 20 {
            // The post-processing level changed on the way, and the position set as after a
            // seek.
            let to = (3i64 << info.keyframe_granule_shift) + 2;
            writeln!(
                out,
                "ctl {} {}",
                decoder.set_pplevel((pp_level + 3) % 8),
                decoder.set_granpos(to)
            )
            .unwrap();
        }
        let ret = decoder.packetin(&p, Some(&mut granpos));
        write!(
            out,
            "frame {} {} {} {} {} {:.6} {:08x}",
            frame,
            packet_iskeyframe(&p),
            ret,
            granpos,
            decoder.granule_frame(granpos),
            decoder.granule_time(granpos),
            stripes.load(Ordering::Relaxed)
        )
        .unwrap();
        if ret >= 0 {
            for plane in decoder.ycbcr_out() {
                let mut h = 2166136261u32;
                for row in 0..plane.height as usize {
                    let at = row * plane.stride as usize;
                    h = hash_bytes(h, &plane.data[at..at + plane.width as usize]);
                }
                write!(out, " {}x{} {:08x}", plane.width, plane.height, h).unwrap();
            }
        }
        out.push('\n');
    }
    out
}

/// The hash the dumps use, for tests/golden.rs.
pub fn hash_of(text: &str) -> u32 {
    hash_bytes(2166136261, text.as_bytes())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: dump <file> <post-processing level> [seed]");
        std::process::exit(2);
    }
    let Ok(bytes) = std::fs::read(&args[1]) else {
        std::process::exit(2)
    };
    let pp_level = args[2].parse().unwrap_or(0);
    let seed = args.get(3).and_then(|seed| seed.parse().ok()).unwrap_or(0);
    print!("{}", run(&bytes, pp_level, seed));
}
