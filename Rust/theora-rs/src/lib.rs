//! A Theora video decoder, ported to Rust from libtheora 1.1.1 by the Xiph.Org
//! Foundation (<https://github.com/xiph/theora>): the library's decoder,
//! `libtheoradec`, with its `th_` functions.
//!
//! The functions keep the C library's names without their `th_` prefix and
//! return what it returns; a packet is the port of libogg's
//! ([`ogg_rs::Packet`]). The pictures are the same as the C library's to the
//! byte.
//!
//! A stream begins with three header packets, which [`decode_headerin`] reads
//! into an [`Info`], a [`Comment`] and a [`SetupInfo`]. A [`DecCtx`] made from
//! those takes the video packets one by one and has a picture after each:
//!
//! ```no_run
//! use theora_rs::{decode_headerin, Comment, DecCtx, Info, Packet};
//!
//! fn frames(packets: &[Vec<u8>]) -> Option<usize> {
//!     let mut info = Info::new();
//!     let mut comment = Comment::new();
//!     let mut setup = None;
//!     let mut decoder: Option<DecCtx> = None;
//!     let mut frames = 0;
//!     for (number, bytes) in packets.iter().enumerate() {
//!         let packet = Packet {
//!             packet: bytes,
//!             b_o_s: i64::from(number == 0),
//!             packetno: number as i64,
//!             ..Packet::default()
//!         };
//!         if decoder.is_none() {
//!             let read = decode_headerin(
//!                 &mut info,
//!                 &mut comment,
//!                 &mut setup,
//!                 &packet,
//!             );
//!             if read < 0 {
//!                 return None; // Not a Theora stream.
//!             }
//!             if read > 0 {
//!                 continue; // A header.
//!             }
//!             // The first video packet: the headers are complete.
//!             decoder = Some(DecCtx::alloc(&info, setup.as_ref()?)?);
//!         }
//!         let decoder = decoder.as_mut()?;
//!         if decoder.packetin(&packet, None) >= 0 {
//!             let [y, cb, cr] = decoder.ycbcr_out();
//!             // y.data[row * y.stride + column], and so on.
//!             let _ = (y, cb, cr);
//!             frames += 1;
//!         }
//!     }
//!     Some(frames)
//! }
//! ```

#![forbid(unsafe_code)]
// Loops over several tables by one index, and arithmetic, are kept as the C
// library has them.
#![allow(
    clippy::needless_range_loop,
    clippy::too_many_arguments,
    clippy::manual_range_contains,
    clippy::explicit_counter_loop
)]

mod bitpack;
mod decode;
mod huffdec;
mod idct;
mod info;
mod internal;
mod quant;
mod state;

pub use decode::{DecCtx, StripeCallback};
pub use info::{
    Comment, Info, PixelFmt, SetupInfo, TH_CS_ITU_REC_470BG, TH_CS_ITU_REC_470M, TH_CS_NSPACES,
    TH_CS_UNSPECIFIED, decode_headerin, packet_isheader, packet_iskeyframe, version_number,
    version_string,
};
pub use ogg_rs::Packet;
pub use quant::{QuantInfo, QuantRanges};

// Error codes.
/// An invalid pointer was provided. (Nothing in this crate returns it: it has
/// no pointers to be invalid.)
pub const TH_EFAULT: i32 = -1;
/// An invalid argument was provided.
pub const TH_EINVAL: i32 = -10;
/// The contents of the header were incomplete, invalid, or unexpected.
pub const TH_EBADHEADER: i32 = -20;
/// The header does not belong to a Theora stream.
pub const TH_ENOTFORMAT: i32 = -21;
/// The bitstream version is too high.
pub const TH_EVERSION: i32 = -22;
/// The specified function is not implemented.
pub const TH_EIMPL: i32 = -23;
/// There were errors in the video data packet.
pub const TH_EBADPACKET: i32 = -24;
/// The decoded packet represented a dropped frame. The player can continue to
/// display the current frame, as the contents of the decoded frame buffer have
/// not changed.
pub const TH_DUPFRAME: i32 = 1;

/// The number of Huffman tables used by Theora.
pub const TH_NHUFFMAN_TABLES: usize = 80;
/// The number of DCT token values in each table.
pub const TH_NDCT_TOKENS: usize = 32;

/// One plane of a picture (`th_img_plane`): `height` rows of `width` pixels, a
/// byte each, the rows `stride` bytes apart in `data`, top row first.
#[derive(Clone, Copy, Debug)]
pub struct ImgPlane<'a> {
    /// The width of this plane.
    pub width: i32,
    /// The height of this plane.
    pub height: i32,
    /// The offset in bytes between successive rows.
    pub stride: i32,
    /// The pixels, from the beginning of the first row.
    pub data: &'a [u8],
}

/// A picture (`th_ycbcr_buffer`): the Y', Cb and Cr planes, in that order. The
/// Y' plane is the size of the encoded frame; the two chroma planes are half as
/// wide, or half as wide and high, as the [`PixelFmt`] says. Cb and Cr are
/// sited as in the stream's color space.
pub type YCbCrBuffer<'a> = [ImgPlane<'a>; 3];
