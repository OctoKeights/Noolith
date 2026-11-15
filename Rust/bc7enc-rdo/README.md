# bc7enc-rdo

Texture block compression in Rust, BC1 to BC5 and BC7: a port of Richard Geldreich's
[bc7enc_rdo](https://github.com/richgel999/bc7enc_rdo) and of the encoder that comes with it,
Binomial's `bc7e.ispc`.

It has no dependencies and no `unsafe`, and a block comes out as the same bytes as from the
originals (see [How it is checked](#how-it-is-checked)).

`bc7enc-rdo` is a working name: the crate lives in Noolith's workspace until it has a repository
of its own.

## What is in it

| | Port of | What it does |
|---|---|---|
| `rgbcx` | `rgbcx.cpp` | BC1, BC3, BC4 and BC5: pixels to blocks and back |
| `bc7decomp` | `bc7decomp.cpp` | BC7 blocks of every mode to pixels |
| `bc7enc` | `bc7enc.cpp` | Pixels to BC7, the small and quick encoder: modes 1 and 6 for opaque blocks, modes 5, 6 and 7 for blocks with alpha |
| `bc7e` | `bc7e.ispc` | Pixels to BC7, the thorough encoder: all eight modes, seven profiles from fastest to best |

bc7enc_rdo's rate-distortion pass (the "rdo" of its name) is not ported.

## Using it

A block is sixteen RGBA pixels, left to right and top to bottom.

BC7 with the thorough encoder:

```rust
use bc7enc_rdo::bc7e::{Bc7e, CompressBlockParams};

// Makes the encoder's tables: once, then share it.
let encoder = Bc7e::new();

// One of the seven profiles, for error measured as the eye sees it (true) or in plain RGB.
let params = CompressBlockParams::slow(true);

let pixels = [[200u8, 120, 40, 255]; 16];
let mut block = [0u8; 16];
encoder.compress_block(&mut block, &pixels, &params);

// Or many at once.
let mut blocks = vec![[0u8; 16]; 4];
encoder.compress_blocks(&mut blocks, &[pixels; 4], &params);
```

BC7 with the quick encoder, and back to pixels:

```rust
use bc7enc_rdo::bc7decomp;
use bc7enc_rdo::bc7enc::{Bc7Enc, CompressBlockParams};

let encoder = Bc7Enc::new();
let params = CompressBlockParams::new();

let pixels = [[200u8, 120, 40, 255]; 16];
let mut block = [0u8; 16];
encoder.compress_block(&mut block, &pixels, &params);

let mut unpacked = [[0u8; 4]; 16];
assert!(bc7decomp::unpack_bc7(&block, &mut unpacked));
```

BC1 (BC3, BC4 and BC5 are alike):

```rust
use bc7enc_rdo::rgbcx::{self, Bc1ApproxMode, Rgbcx};

let encoder = Rgbcx::new(Bc1ApproxMode::Ideal);

let pixels = [[200u8, 120, 40, 255]; 16];
let mut block = [0u8; 8];
// Level 0 is fastest and 18 best; no three-colour blocks, no transparent texels for black.
encoder.encode_bc1(10, &mut block, &pixels, false, false, None);

let mut unpacked = [[0u8; 4]; 16];
rgbcx::unpack_bc1(&block, &mut unpacked, true, Bc1ApproxMode::Ideal);
```

`Bc7e`, `Bc7Enc` and `Rgbcx` hold only tables, so one of each can be shared between threads;
split the blocks between them.

### Which BC7 encoder

- **`bc7e`** when quality matters. It can use every mode, so it does better on blocks the two
  or three modes of `bc7enc` suit poorly. Its profiles are the original's, fastest first:
  `ultrafast`, `veryfast`, `fast`, `basic`, `slow`, `veryslow`, `slowest`.
  `CompressBlockParams::new` gives the settings they all start from, and every field can be set
  by hand: which modes may be used, how many partitions are estimated and how many tried in
  full, the weights of the four channels, the uber level, the refinement passes.
- **`bc7enc`** when the blocks have to match what the C++ library gives, or for a small encoder
  with a few settings.

The two give different blocks for the same pixels: each matches its own original.

## What to know

- **With `bc7e`, an opaque block can unpack with alpha 254.** Mode 6 has alpha, and for a block
  without transparency the encoder does not count alpha when it chooses the endpoints' last
  bits. Some or all pixels of such a block then unpack as 254, not 255. The original does the
  same. A shader that ignores alpha for opaque textures never sees it; to rule it out, switch
  mode 6 off for opaque blocks (`opaque_settings.use_mode[6] = false`).
- **`bc7e` matches the strict build of the original, not the usual one.** `bc7e.ispc` is
  normally compiled with `--opt=fast-math` for several instruction sets, which lets the compiler
  reorder the arithmetic. That build packs about one block in eleven differently from the strict
  one, in the last bits of a choice and not in kind. This crate gives the strict build's blocks.
- **Oddities of the originals are kept**, since changing them would change the blocks. In
  `bc7e`, mode 7's table of best endpoints for a single colour carries one p-bit pair's find
  over to the next, and its single-colour error is worked out from the six-bit values without
  widening them.
- **With `bc7e`, solid blocks are exact.** A block of one colour is packed in mode 5 and unpacks
  to exactly that colour, alpha included.
- **`bc7enc` panics when its mode mask leaves a block no mode**, where the C++ asserts.

## How it is checked

`compare/compare.sh <folder with bc7enc_rdo's sources> [blocks] [seeds] [dumps]` builds the
originals from a checkout of bc7enc_rdo, runs made-up blocks through them and through the port,
and compares the results byte for byte.

**Against the C++ library** (`bc7decomp.cpp`, `bc7enc.cpp`, `rgbcx.cpp`, built without
contracting a multiply and an add into one instruction, which Rust never does):

- `bc7decomp`: BC7 blocks of every mode, and of none, unpacked.
- `unpack`: BC1, BC3, BC4 and BC5 blocks unpacked every way, and solid BC1 blocks made.
- `bc1`, `bc345`: made-up pixels packed at every level and with every flag, for each way a GPU
  interpolates, and unpacked again.
- `bc7enc`: the same pixels packed as BC7 with every setting varied, and unpacked again.
- `bc7block`: BC7 blocks of every mode written from made-up endpoints and selectors.

All identical. For the BC7 encoder that is 3 million blocks with every setting varied and
3 million written in all eight modes, with the C++ built by two compilers at several
optimisation levels and with Rust's overflow checks on.

**Against `bc7e.ispc`**, which needs the [ISPC compiler](https://github.com/ispc/ispc/releases)
(`ispc` on the path, or named in `$ISPC`). The original packs several blocks at once in the
lanes of a vector register; the port packs them one after another with the same arithmetic in
the same order. Built for SSE2 without fast-math, the original gives the same bytes on every
instruction set, at every vector width and optimisation level, and whatever blocks are packed
beside a block (tested before the port was begun), so there is one answer to match.

- `bc7e_presets`: the same blocks with each of the seven profiles, for both error measures.
- `bc7e_settings`: the blocks in groups of 32, each group with settings made up from the seed
  (modes switched on and off, partition counts, weights, masks, uber levels, refinement passes).

All identical: 1.68 million blocks through the profiles and 780,000 through about 24,000
made-up settings, with ISPC 1.32.0; a part of it was run again with Rust's overflow checks on.
Every mode is used.

The made-up blocks are noise, ramps, greys, single colours, dark blocks and blocks of a few
colours, with and without alpha.

`cargo test` needs neither a C++ compiler nor ISPC. Among its tests, two pack made-up blocks
and compare their hashes with ones recorded from the originals: `tests/bc7e_golden.rs` for
`bc7e` (7,200 blocks) and one in `src/bc7enc.rs` for `bc7enc`.

## Speed

For `bc7e`, on one thread of the machine it was written on, 70,000 blocks (5,000 through each
profile and error measure) took about 4.2 seconds here, 4.4 seconds in the strict SSE2 build of
the original, and 3.0 seconds in its AVX2 fast-math build. Take that as a rough guide only: it
is one machine and made-up blocks.

## Licence

Apache 2.0: see [LICENSE](LICENSE) and [NOTICE](NOTICE).

- `bc7e.ispc` is Copyright (C) 2018-2020 Binomial LLC, under Apache 2.0.
- bc7enc_rdo's C++ is by Richard Geldreich, Jr., who offers it under the MIT licence or as
  public domain; that notice is kept in [LICENSE-bc7enc_rdo.txt](LICENSE-bc7enc_rdo.txt).
