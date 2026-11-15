# bc7e

A BC7 texture block encoder that uses all eight modes, in Rust: a port of `bc7e.ispc`, Binomial's
encoder (the copy in Richard Geldreich's [bc7enc_rdo](https://github.com/richgel999/bc7enc_rdo),
which holds its latest version).

It has no dependencies and no `unsafe`, and it packs a block to the same bytes as the original
does when that is built without fast-math (see [How it is checked](#how-it-is-checked)).

`bc7e` is a working name: the crate lives in Noolith's workspace until it has a repository of
its own.

## Using it

```rust
use bc7e::{Bc7e, CompressBlockParams};

// Makes the encoder's tables: once, then share it.
let encoder = Bc7e::new();

// One of the seven profiles, for error measured as the eye sees it (true) or in plain RGB.
let params = CompressBlockParams::slow(true);

// Sixteen RGBA pixels, left to right and top to bottom.
let pixels = [[200u8, 120, 40, 255]; 16];
let mut block = [0u8; 16];
encoder.compress_block(&mut block, &pixels, &params);

// Or many at once.
let mut blocks = vec![[0u8; 16]; 4];
encoder.compress_blocks(&mut blocks, &[pixels; 4], &params);
```

The profiles are the original's, fastest first: `ultrafast`, `veryfast`, `fast`, `basic`, `slow`,
`veryslow`, `slowest`. `CompressBlockParams::new` gives the settings they all start from, and
every field can be set by hand: which modes may be used, how many partitions are estimated and
how many tried in full, the weights of the four channels, the uber level, the refinement passes.

`Bc7e` holds only tables, so one can be shared between threads; split the blocks between them.

## What to know

- **An opaque block can unpack with alpha 254.** Mode 6 has alpha, and for a block without
  transparency the encoder does not count alpha when it chooses the endpoints' last bits. Some
  or all pixels of such a block then unpack as 254, not 255. The original does the same. A
  shader that ignores alpha for opaque textures never sees it; to rule it out, switch mode 6 off
  for opaque blocks (`opaque_settings.use_mode[6] = false`).
- **It matches the strict build of the original, not the usual one.** `bc7e.ispc` is normally
  compiled with `--opt=fast-math` for several instruction sets, which lets the compiler reorder
  the arithmetic. That build packs about one block in eleven differently from the strict one,
  in the last bits of a choice and not in kind. This crate gives the strict build's blocks.
- **Oddities of the original are kept**, since changing them would change the blocks: mode 7's
  table of best endpoints for a single colour carries one p-bit pair's find over to the next,
  and its single-colour error is worked out from the six-bit values without widening them.
- **Solid blocks are exact.** A block of one colour is packed in mode 5 and unpacks to exactly
  that colour, alpha included.

## How it is checked

The original packs several blocks at once in the lanes of a vector register; this packs them one
after another with the same arithmetic in the same order. Built for SSE2 without fast-math, the
original gives the same bytes on every instruction set, at every vector width and optimisation
level, and whatever blocks are packed beside a block (tested before the port was begun), so
there is one answer to match.

`compare/compare.sh <folder with bc7e.ispc> [blocks] [seeds]` builds that reference with the
ISPC compiler (on the path, or named in `$ISPC`), packs made-up blocks with both and compares
the results byte for byte:

- `presets`: the same blocks with each of the seven profiles, for both error measures.
- `settings`: the blocks in groups of 32, each group with settings made up from the seed (modes
  switched on and off, partition counts, weights, masks, uber levels, refinement passes).

Half the blocks are opaque; they are noise, ramps, greys, single colours, dark blocks and blocks
of three colours. Compared so far, all identical: 1.68 million blocks through the profiles and
780,000 through about 24,000 made-up settings, with ISPC 1.32.0; a part of it was run again with
Rust's overflow checks on. Every mode is used.

`cargo test` needs no ISPC: `tests/golden.rs` packs 7,200 blocks and compares their hashes with
ones the reference printed (`tests/data/expected.txt`).

## Speed

On one thread of the machine it was written on, 70,000 blocks (5,000 through each profile and
error measure) took about 4.2 seconds here, 4.4 seconds in the strict SSE2 build of the
original, and 3.0 seconds in its AVX2 fast-math build. Take that as a rough guide only: it is
one machine and made-up blocks.

## Licence

Apache 2.0, as `bc7e.ispc` is: see [LICENSE](LICENSE) and [NOTICE](NOTICE). The original is
Copyright (C) 2018-2020 Binomial LLC.
