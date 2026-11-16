# theora-rs

A Theora video decoder in pure Rust: a port of the decoder of
[libtheora](https://github.com/xiph/theora) 1.1.1 by the Xiph.Org Foundation. It has no
`unsafe` code, nothing under it but [`ogg-rs`](../ogg-rs) (the port of libogg, for the packets),
and it gives the same pictures as the C library, byte for byte.

(`theora-rs` is a working name, while the crate lives in Noolith's repository.)

## What is in it

The C library's decoder, `libtheoradec`, with its `th_` functions:

- **The headers.** `decode_headerin` reads the three header packets of a stream into an `Info`
  (the frame's size, the picture's place in it, the frame rate, the pixel format), a `Comment`
  (the vendor and the `TAG=value` comments, with `query`, `query_count`, `add` and `add_tag`)
  and a `SetupInfo` (the Huffman trees and the quantisation parameters).
- **The decoder.** `DecCtx::alloc` makes one from those; `packetin` takes the video packets one
  by one; `ycbcr_out` has the picture after each: three planes, Y', Cb and Cr, in 4:2:0, 4:2:2
  or 4:4:4.
- **Post-processing.** `set_pplevel`, from 0 (none) to `pplevel_max` (7): the C library's
  deblocking and deringing filters, on the luma plane and then on the chroma planes too.
- **The rest of `th_decode_ctl`.** `set_granpos`, for after a seek, and `set_stripe_cb`, which
  has a function called with each part of a frame as soon as it is decoded.
- **Around it.** `granule_frame` and `granule_time`, `packet_isheader` and
  `packet_iskeyframe`, `version_string` and `version_number`.

The functions keep the C library's names without the `th_` prefix and return what it returns
(0, `TH_DUPFRAME`, or one of the negative `TH_E` values), so its documentation reads for this
crate too.

```rust
use theora_rs::{decode_headerin, Comment, DecCtx, Info, Packet};

fn frames(packets: &[Vec<u8>]) -> Option<usize> {
    let mut info = Info::new();
    let mut comment = Comment::new();
    let mut setup = None;
    let mut decoder: Option<DecCtx> = None;
    let mut frames = 0;
    for (number, bytes) in packets.iter().enumerate() {
        let packet = Packet { packet: bytes, b_o_s: i64::from(number == 0), packetno: number as i64, ..Packet::default() };
        if decoder.is_none() {
            let read = decode_headerin(&mut info, &mut comment, &mut setup, &packet);
            if read < 0 {
                return None; // not a Theora stream
            }
            if read > 0 {
                continue; // a header
            }
            // The first video packet: the headers are complete.
            decoder = Some(DecCtx::alloc(&info, setup.as_ref()?)?);
        }
        let decoder = decoder.as_mut()?;
        if decoder.packetin(&packet, None) >= 0 {
            let [y, cb, cr] = decoder.ycbcr_out();
            // y.data[row * y.stride + column], and so on.
            frames += 1;
        }
    }
    Some(frames)
}
```

The packets come out of an Ogg file with `ogg-rs`: `examples/dump.rs` has the whole way from a
file's bytes to pictures.

## What is not in it

- **The encoder** (`libtheoraenc`, about 10,000 lines of the C library). This crate decodes
  only.
- **The old API** of libtheora 1.0 (`theora_decode_init` and the other `theora_` functions),
  which the C library keeps as a wrapper around the `th_` functions for programs written
  before them.
- **Telemetry**, which draws the decoder's decisions onto the picture with the Cairo library.
  A build of the C library does not have it either unless it is asked for.

## Where it differs from the C library

- The planes of a picture are slices borrowed from the decoder, good until the next packet is
  given, where the C library hands out pointers into its buffers.
- There is nothing to free (`th_decode_free`, `th_setup_free`), and nothing can be passed that
  is not there, so `TH_EFAULT` is never returned.
- `th_decode_ctl`'s requests are methods of their own.
- Before the first packet, `ycbcr_out` gives a picture of zeros, where the C library gives
  whatever is in its memory.
- A header may describe a frame of up to 1,048,560 by 1,048,560 pixels. As with the C library,
  it is the caller's to refuse a size it does not want memory taken for: check `Info` before
  making a decoder for a stream you do not trust. Where the memory cannot be had,
  `DecCtx::alloc` gives `None`; the buffers are not written to until they are used.
- The C library adds up the wrong quantisation tables when it works out how much its
  deringing filter may sharpen (it indexes them the wrong way round). So does this crate: the
  pictures at post-processing levels 3 and up would differ otherwise.

## How it is checked

`compare/compare.sh <libtheora's sources> <libogg's sources> [seeds] <video>...` builds
`compare/dump.c` against the C library's decoder (the plain C, without its assembly) and runs
it beside `examples/dump.rs` on each video: at each of the eight post-processing levels, with
the level changed and the position set on the way, and then with the video's packets damaged
in as many ways as there are seeds (bits flipped in frames and, for every fourth seed, in the
headers; packets cut short or emptied). Both print what they make of the headers and, for every
frame, the return value, the position and a hash of each plane of the picture and of the
stripes the callback was given. The two printouts have to be the same byte for byte.

The videos it has been run on:

- The twelve in `tests/data` (`tests/data/make.sh` makes them): seven test patterns encoded
  with ffmpeg's libtheora in 4:2:0, 4:2:2 and 4:4:4, in sizes from 20 by 18 to 2560 by 1600,
  at the lowest and the highest quality and at a fixed bit rate; and five made up by
  `examples/craft.rs` for what no encoder at hand writes: a setup header whose inter matrices
  are said to be the intra ones, frames with two and three quality indices and runs of the
  greatest length, a stream that begins with a dropped frame, one that begins without a key
  frame, and two whose setup headers have to be refused.
- Eight longer ones of the same kinds as the seven.
- Six videos of two games (from 32 by 32 to 1920 by 1080; 1,265 frames; from libtheora's
  encoders of 2004, 2007 and 2008, the first a stream of version 3.2.0, whose positions count
  differently), which are not in the repository.

All twenty-six give the same from both sides at every level and with their packets damaged:
100 seeds each, 30 for five of the games' videos (4,708 runs). A damaged header that
describes a frame of more than 16 megapixels is refused by both dump programs, as a careful
caller would; one such, a frame of 2560 by 263,744, was decoded once by both to the same
pictures.

Measured with gcov, the runs on the first twenty-one reach every line of the C library's
decoder but these: the lines that handle a failed allocation; a decoder refused, or set
right, for a description no stream's header can give (a colour space the format does not
have, a granule shift over 31), which `cargo test` covers; the functions of the reserved
pixel format, which no stream can ask for; a branch for machines whose `long` has 32 bits;
and the functions that only the encoder calls.

`cargo test` runs 96 of those runs (1,192 frames) against what the C library printed for them,
so the check is there without the C library too.

On speed: decoding one of the games' videos (640 by 368, 235 frames) takes this crate about
0.37 s and the C library, built from its plain C with `-O2`, about 0.52 s (one core of the machine this was measured on; both
times include hashing every picture). The C library's builds for x86 have assembly for the
inner loops that this comparison leaves out, and this crate has no counterpart of.

## Licence

The same as libtheora's, the BSD 3-clause licence of the Xiph.Org Foundation: see `LICENSE`.
