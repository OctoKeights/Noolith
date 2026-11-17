//! The stream's description and comments, and unpacking the three header
//! packets: the port of libtheora's `info.c` and `decinfo.c`.

use crate::bitpack::PackBuf;
use crate::huffdec::{huff_trees_unpack, HuffTree};
use crate::quant::{quant_params_unpack, QuantInfo};
use crate::{TH_EBADHEADER, TH_ENOTFORMAT, TH_EVERSION};
use ogg_rs::Packet;

pub(crate) const TH_VERSION_MAJOR: u8 = 3;
pub(crate) const TH_VERSION_MINOR: u8 = 2;
pub(crate) const TH_VERSION_SUB: u8 = 1;

/// The currently defined color spaces (`th_colorspace`), as
/// [`Info::colorspace`] holds them. The color space was not specified at the
/// encoder. It may be conveyed by an external means.
pub const TH_CS_UNSPECIFIED: u32 = 0;
/// A color space designed for NTSC content.
pub const TH_CS_ITU_REC_470M: u32 = 1;
/// A color space designed for PAL/SECAM content.
pub const TH_CS_ITU_REC_470BG: u32 = 2;
/// The total number of currently defined color spaces.
pub const TH_CS_NSPACES: u32 = 3;

/// The currently defined pixel formats (`th_pixel_fmt`): how the two chroma
/// planes are decimated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PixelFmt {
    /// Chroma decimation by 2 in both the X and Y directions (4:2:0). The Cb and Cr
    /// chroma planes are half the width and half the height of the luma plane.
    #[default]
    Pf420 = 0,
    /// Currently reserved.
    Rsvd = 1,
    /// Chroma decimation by 2 in the X direction (4:2:2). The Cb and Cr chroma
    /// planes are half the width of the luma plane, but full height.
    Pf422 = 2,
    /// No chroma decimation (4:4:4). The Cb and Cr chroma planes are full width and
    /// full height.
    Pf444 = 3,
}

impl PixelFmt {
    fn from_bits(bits: i64) -> Self {
        match bits & 3 {
            0 => PixelFmt::Pf420,
            1 => PixelFmt::Rsvd,
            2 => PixelFmt::Pf422,
            _ => PixelFmt::Pf444,
        }
    }
}

/// Theora bitstream information (`th_info`): the basic parameters of a video
/// stream, as its first header packet gives them.
///
/// The picture (`pic_width` by `pic_height` at `pic_x`, `pic_y`) is the part of
/// the encoded frame (`frame_width` by `frame_height`, multiples of 16) that is
/// meant to be shown; `pic_y` counts from the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub version_major: u8,
    pub version_minor: u8,
    pub version_subminor: u8,
    /// The encoded frame width. This must be a multiple of 16, and less than
    /// 1048576.
    pub frame_width: u32,
    /// The encoded frame height. This must be a multiple of 16, and less than
    /// 1048576.
    pub frame_height: u32,
    /// The displayed picture width. This must be no larger than the frame width.
    pub pic_width: u32,
    /// The displayed picture height. This must be no larger than the frame height.
    pub pic_height: u32,
    /// The X offset of the displayed picture. This must be no larger than
    /// `frame_width - pic_width` or 255, whichever is smaller.
    pub pic_x: u32,
    /// The Y offset of the displayed picture, from the top. This must be no larger
    /// than `frame_height - pic_height`, and `frame_height - pic_height - pic_y`
    /// must be no larger than 255.
    pub pic_y: u32,
    /// The frame rate, as a fraction. If either is 0, the frame rate is undefined.
    pub fps_numerator: u32,
    pub fps_denominator: u32,
    /// The aspect ratio of the pixels, as a fraction. If either value is zero, the
    /// aspect ratio is undefined.
    pub aspect_numerator: u32,
    pub aspect_denominator: u32,
    /// The color space: one of the `TH_CS_*` values, or whatever else the stream
    /// says.
    pub colorspace: u32,
    /// The pixel format.
    pub pixel_fmt: PixelFmt,
    /// The target bit-rate in bits per second.
    pub target_bitrate: i32,
    /// The target quality level, 0 to 63.
    pub quality: i32,
    /// The amount to shift to extract the last keyframe number from the granule
    /// position.
    pub keyframe_granule_shift: i32,
}

impl Default for Info {
    /// `th_info_init`.
    fn default() -> Self {
        Self {
            version_major: TH_VERSION_MAJOR,
            version_minor: TH_VERSION_MINOR,
            version_subminor: TH_VERSION_SUB,
            keyframe_granule_shift: 6,
            ..Self::cleared()
        }
    }
}

impl Info {
    /// `th_info_init`.
    pub fn new() -> Self {
        Self::default()
    }

    fn cleared() -> Self {
        Self {
            version_major: 0,
            version_minor: 0,
            version_subminor: 0,
            frame_width: 0,
            frame_height: 0,
            pic_width: 0,
            pic_height: 0,
            pic_x: 0,
            pic_y: 0,
            fps_numerator: 0,
            fps_denominator: 0,
            aspect_numerator: 0,
            aspect_denominator: 0,
            colorspace: 0,
            pixel_fmt: PixelFmt::Pf420,
            target_bitrate: 0,
            quality: 0,
            keyframe_granule_shift: 0,
        }
    }

    /// `th_info_clear`: everything to zero.
    pub fn clear(&mut self) {
        *self = Self::cleared();
    }

    /// `TH_VERSION_CHECK`: the stream is of this version or a later one.
    pub(crate) fn version_check(&self, maj: u8, min: u8, sub: u8) -> bool {
        self.version_major > maj
            || self.version_major == maj
                && (self.version_minor > min
                    || self.version_minor == min && self.version_subminor >= sub)
    }
}

/// The comment information (`th_comment`): the second header packet, a vendor
/// string and a list of comments, by convention of the form `TAG=value`. They
/// are bytes: the specification asks for UTF-8, and nothing holds a stream to
/// it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comment {
    /// The comment strings.
    pub user_comments: Vec<Vec<u8>>,
    /// The vendor string, which identifies the software used to encode the stream.
    /// `None` until a comment header has been read.
    pub vendor: Option<Vec<u8>>,
}

/// More or less the same as `strncasecmp`: false when the comment begins with
/// the tag and an equals sign.
fn tagcompare(s1: &[u8], s2: &[u8]) -> bool {
    for c in 0..s2.len() {
        // (Past its end a C string has a zero, which no tag holds.)
        if !s1.get(c).copied().unwrap_or(0).eq_ignore_ascii_case(&s2[c]) {
            return true;
        }
    }
    s1.get(s2.len()) != Some(&b'=')
}

/// What C sees of a string: up to its first zero.
fn c_str(s: &[u8]) -> &[u8] {
    &s[..s.iter().position(|&b| b == 0).unwrap_or(s.len())]
}

impl Comment {
    /// `th_comment_init`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `th_comment_add`: adds a comment, which should be of the form `TAG=value`.
    pub fn add(&mut self, comment: &[u8]) {
        self.user_comments.push(c_str(comment).to_vec());
    }

    /// `th_comment_add_tag`: adds a comment made of a tag and its value.
    pub fn add_tag(&mut self, tag: &[u8], val: &[u8]) {
        let mut comment = c_str(tag).to_vec();
        comment.push(b'=');
        comment.extend_from_slice(c_str(val));
        self.user_comments.push(comment);
    }

    /// `th_comment_query`: the value of the `count`-th comment (from 0) with this
    /// tag, whatever its case. Several comments may have one tag.
    pub fn query(&self, tag: &[u8], count: i32) -> Option<&[u8]> {
        let tag = c_str(tag);
        let mut found = 0;
        for comment in &self.user_comments {
            if !tagcompare(comment, tag) {
                if count == found {
                    return Some(c_str(&comment[tag.len() + 1..]));
                }
                found += 1;
            }
        }
        None
    }

    /// `th_comment_query_count`: how many comments have this tag.
    pub fn query_count(&self, tag: &[u8]) -> i32 {
        let tag = c_str(tag);
        self.user_comments
            .iter()
            .filter(|comment| !tagcompare(comment, tag))
            .count() as i32
    }

    /// `th_comment_clear`.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// What the third header packet holds (`th_setup_info`): the Huffman trees and
/// the quantisation parameters a decoder is made from.
#[derive(Clone)]
pub struct SetupInfo {
    pub(crate) huff_tables: Vec<HuffTree>,
    pub(crate) qinfo: QuantInfo,
}

impl SetupInfo {
    /// The quantisation parameters.
    pub fn quant_info(&self) -> &QuantInfo {
        &self.qinfo
    }
}

/// Unpacks a series of octets.
fn unpack_octets(opb: &mut PackBuf, len: usize) -> Vec<u8> {
    (0..len).map(|_| opb.read(8) as u8).collect()
}

/// Unpacks a 32-bit integer encoded by octets in little-endian form.
fn unpack_length(opb: &mut PackBuf) -> i64 {
    let mut ret = [0i64; 4];
    for value in ret.iter_mut() {
        *value = opb.read(8);
    }
    ret[0] | ret[1] << 8 | ret[2] << 16 | ret[3] << 24
}

fn info_unpack(opb: &mut PackBuf, info: &mut Info) -> i32 {
    // Check the codec bitstream version.
    info.version_major = opb.read(8) as u8;
    info.version_minor = opb.read(8) as u8;
    info.version_subminor = opb.read(8) as u8;
    // Verify we can parse this bitstream version. We accept earlier minors and all
    // subminors, by spec.
    if info.version_major > TH_VERSION_MAJOR
        || info.version_major == TH_VERSION_MAJOR && info.version_minor > TH_VERSION_MINOR
    {
        return TH_EVERSION;
    }
    // Read the encoded frame description.
    info.frame_width = (opb.read(16) as u32) << 4;
    info.frame_height = (opb.read(16) as u32) << 4;
    info.pic_width = opb.read(24) as u32;
    info.pic_height = opb.read(24) as u32;
    info.pic_x = opb.read(8) as u32;
    info.pic_y = opb.read(8) as u32;
    info.fps_numerator = opb.read(32) as u32;
    info.fps_denominator = opb.read(32) as u32;
    if info.frame_width == 0
        || info.frame_height == 0
        || info.pic_width + info.pic_x > info.frame_width
        || info.pic_height + info.pic_y > info.frame_height
        || info.fps_numerator == 0
        || info.fps_denominator == 0
    {
        return TH_EBADHEADER;
    }
    // Note: the sense of pic_y is inverted in what we pass back to the application
    // compared to how it is stored in the bitstream. This is because the bitstream
    // uses a right-handed coordinate system, while applications expect a
    // left-handed one.
    info.pic_y = info.frame_height - info.pic_height - info.pic_y;
    info.aspect_numerator = opb.read(24) as u32;
    info.aspect_denominator = opb.read(24) as u32;
    info.colorspace = opb.read(8) as u32;
    info.target_bitrate = opb.read(24) as i32;
    info.quality = opb.read(6) as i32;
    info.keyframe_granule_shift = opb.read(5) as i32;
    info.pixel_fmt = PixelFmt::from_bits(opb.read(2));
    if info.pixel_fmt == PixelFmt::Rsvd {
        return TH_EBADHEADER;
    }
    let val = opb.read(3);
    if val != 0 || opb.bytes_left() < 0 {
        return TH_EBADHEADER;
    }
    0
}

fn comment_unpack(opb: &mut PackBuf, tc: &mut Comment) -> i32 {
    // Read the vendor string.
    let len = unpack_length(opb);
    if len < 0 || len > opb.bytes_left() {
        return TH_EBADHEADER;
    }
    tc.vendor = Some(unpack_octets(opb, len as usize));
    // Read the user comments. (The count is the C library's int.)
    let comments = unpack_length(opb) as i32;
    let len = i64::from(comments);
    if len < 0 || len << 2 > opb.bytes_left() {
        return TH_EBADHEADER;
    }
    for _ in 0..comments {
        let len = unpack_length(opb);
        if len < 0 || len > opb.bytes_left() {
            return TH_EBADHEADER;
        }
        tc.user_comments.push(unpack_octets(opb, len as usize));
    }
    if opb.bytes_left() < 0 {
        TH_EBADHEADER
    } else {
        0
    }
}

fn setup_unpack(opb: &mut PackBuf) -> Result<SetupInfo, i32> {
    // Read the quantizer tables.
    let qinfo = quant_params_unpack(opb)?;
    // Read the Huffman trees.
    let huff_tables = huff_trees_unpack(opb)?;
    Ok(SetupInfo { huff_tables, qinfo })
}

/// `th_decode_headerin`: decodes one header packet. Call it with the packets at
/// the beginning of the stream, in order, until it returns 0.
///
/// Returns a positive value when a header was read (3 for the info header, 2
/// for the comment header, 1 for the setup header); 0 when the packet is the
/// first video data packet, with all three headers read (then make a decoder
/// and give it this packet); and a negative value on error:
/// [`TH_EBADHEADER`](crate::TH_EBADHEADER) for a bad header or one out of
/// order, [`TH_EVERSION`](crate::TH_EVERSION) for a stream of a later version,
/// [`TH_ENOTFORMAT`](crate::TH_ENOTFORMAT) for a packet that is not a Theora
/// header.
pub fn decode_headerin(
    info: &mut Info,
    tc: &mut Comment,
    setup: &mut Option<SetupInfo>,
    op: &Packet,
) -> i32 {
    let mut opb = PackBuf::new(op.packet);
    let packtype = opb.read(8) as i32;
    // If we're at a data packet and we have received all three headers, we're done.
    if packtype & 0x80 == 0 && info.frame_width > 0 && tc.vendor.is_some() && setup.is_some() {
        return 0;
    }
    // Check the codec string.
    let buffer = unpack_octets(&mut opb, 6);
    if buffer != b"theora" {
        return TH_ENOTFORMAT;
    }
    match packtype {
        // Codec info header.
        0x80 => {
            // This should be the first packet, and we should not already be initialized.
            if op.b_o_s == 0 || info.frame_width > 0 {
                return TH_EBADHEADER;
            }
            let ret = info_unpack(&mut opb, info);
            if ret < 0 {
                info.clear();
                ret
            } else {
                3
            }
        }
        // Comment header.
        0x81 => {
            // We should have already decoded the info header, and should not yet have
            // decoded the comment header.
            if info.frame_width == 0 || tc.vendor.is_some() {
                return TH_EBADHEADER;
            }
            let ret = comment_unpack(&mut opb, tc);
            if ret < 0 {
                tc.clear();
                ret
            } else {
                2
            }
        }
        // Codec setup header.
        0x82 => {
            // We should have already decoded the info header and the comment header, and
            // should not yet have decoded the setup header.
            if info.frame_width == 0 || tc.vendor.is_none() || setup.is_some() {
                return TH_EBADHEADER;
            }
            match setup_unpack(&mut opb) {
                Ok(unpacked) => {
                    *setup = Some(unpacked);
                    1
                }
                Err(ret) => ret,
            }
        }
        // We don't know what this header is.
        _ => TH_EBADHEADER,
    }
}

/// `th_version_string`: the version of the library this is the port of.
pub fn version_string() -> &'static str {
    "Xiph.Org libtheora 1.1 20090822 (Thusnelda)"
}

/// `th_version_number`: the version of the bitstream this decodes, as
/// `major << 16 | minor << 8 | subminor`.
pub fn version_number() -> u32 {
    (u32::from(TH_VERSION_MAJOR) << 16)
        + (u32::from(TH_VERSION_MINOR) << 8)
        + u32::from(TH_VERSION_SUB)
}

/// `th_packet_isheader`: 1 for a header packet, 0 for a data packet (an empty
/// packet is a data packet).
pub fn packet_isheader(op: &Packet) -> i32 {
    match op.packet.first() {
        Some(&first) => i32::from(first >> 7),
        None => 0,
    }
}

/// `th_packet_iskeyframe`: 1 for a key frame, 0 for a delta frame (an empty
/// packet is one), and -1 for a header packet.
pub fn packet_iskeyframe(op: &Packet) -> i32 {
    match op.packet.first() {
        None => 0,
        Some(&first) if first & 0x80 != 0 => -1,
        Some(&first) => i32::from(first & 0x40 == 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments() {
        let mut tc = Comment::new();
        tc.add(b"TITLE=first");
        tc.add_tag(b"Artist", b"someone");
        tc.add(b"title=second");
        tc.add(b"TITLES=not this");
        assert_eq!(tc.query_count(b"title"), 2);
        assert_eq!(tc.query(b"Title", 0), Some(&b"first"[..]));
        assert_eq!(tc.query(b"TITLE", 1), Some(&b"second"[..]));
        assert_eq!(tc.query(b"TITLE", 2), None);
        assert_eq!(tc.query(b"artist", 0), Some(&b"someone"[..]));
        assert_eq!(tc.query_count(b"album"), 0);
        tc.clear();
        assert_eq!(tc, Comment::new());
    }

    #[test]
    fn headers_out_of_order() {
        let mut info = Info::new();
        let mut tc = Comment::new();
        let mut setup = None;
        // Not a Theora packet at all.
        let op = Packet {
            packet: b"\x80vorbis\0",
            b_o_s: 1,
            ..Packet::default()
        };
        assert_eq!(
            decode_headerin(&mut info, &mut tc, &mut setup, &op),
            TH_ENOTFORMAT
        );
        // A comment header before the info header.
        let op = Packet {
            packet: b"\x81theora\0\0\0\0\0\0\0\0",
            ..Packet::default()
        };
        assert_eq!(
            decode_headerin(&mut info, &mut tc, &mut setup, &op),
            TH_EBADHEADER
        );
        // An info header of a later version.
        let op = Packet {
            packet: b"\x80theora\x04\0\0",
            b_o_s: 1,
            ..Packet::default()
        };
        assert_eq!(
            decode_headerin(&mut info, &mut tc, &mut setup, &op),
            TH_EVERSION
        );
        assert_eq!(info.frame_width, 0);
        // A header of a kind there is none of.
        let op = Packet {
            packet: b"\x83theora",
            ..Packet::default()
        };
        assert_eq!(
            decode_headerin(&mut info, &mut tc, &mut setup, &op),
            TH_EBADHEADER
        );
    }

    #[test]
    fn what_a_packet_is() {
        let p = |bytes: &'static [u8]| Packet {
            packet: bytes,
            ..Packet::default()
        };
        assert_eq!(
            (
                packet_isheader(&p(b"\x80theora")),
                packet_iskeyframe(&p(b"\x80theora"))
            ),
            (1, -1)
        );
        assert_eq!(
            (packet_isheader(&p(b"\x00")), packet_iskeyframe(&p(b"\x00"))),
            (0, 1)
        );
        assert_eq!(
            (packet_isheader(&p(b"\x40")), packet_iskeyframe(&p(b"\x40"))),
            (0, 0)
        );
        assert_eq!(
            (packet_isheader(&p(b"")), packet_iskeyframe(&p(b""))),
            (0, 0)
        );
        assert_eq!(version_number(), 0x030201);
    }
}
