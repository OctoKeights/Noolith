//! Texture block compression: a port to Rust of the encoders and decoders of Richard Geldreich's
//! [bc7enc_rdo](https://github.com/richgel999/bc7enc_rdo), function for function.
//!
//! - [`bc7decomp`]: BC7 blocks to pixels (`bc7decomp.cpp`).
//! - [`bc7enc`]: BC7 blocks from pixels (`bc7enc.cpp`).
//! - [`rgbcx`]: BC1, BC3, BC4 and BC5 blocks from pixels and back (`rgbcx.cpp`).
//!
//! It keeps the C++'s behaviour, so a block comes out as the same bytes from both. It has no
//! dependencies and no `unsafe`.

#![forbid(unsafe_code)]
// The code follows the C++'s line for line, and these are its shapes.
#![allow(clippy::needless_range_loop, clippy::too_many_arguments, clippy::manual_range_contains)]

pub mod bc7decomp;
pub mod bc7enc;
pub mod rgbcx;
mod rgbcx_tables;
