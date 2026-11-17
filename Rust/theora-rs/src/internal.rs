//! Tables and small functions shared by the decoder's parts: the port of the
//! decoder's share of libtheora's `internal.c` and `internal.h`.

pub(crate) const OC_INTRA_FRAME: u8 = 0;
/// A frame of unknown type (the frame type decision has not yet been made): the
/// C library's -1 in its `unsigned char`.
pub(crate) const OC_UNKWN_FRAME: u8 = 255;

/// The amount of padding to add to the reconstructed frame buffers on all
/// sides. This is used to allow unrestricted motion vectors without special
/// casing.
pub(crate) const OC_UMV_PADDING: i32 = 16;

// Frame classification indices.
/// The previous golden frame.
pub(crate) const OC_FRAME_GOLD: usize = 0;
/// The previous frame.
pub(crate) const OC_FRAME_PREV: usize = 1;
/// The current frame.
pub(crate) const OC_FRAME_SELF: usize = 2;

// Macroblock modes.
/// Macro block is invalid: it is never coded.
pub(crate) const OC_MODE_INVALID: i8 = -1;
/// Encoded difference from the same macro block in the previous frame.
pub(crate) const OC_MODE_INTER_NOMV: i32 = 0;
/// Encoded with no motion compensated prediction.
pub(crate) const OC_MODE_INTRA: i32 = 1;
/// Encoded difference from the previous frame offset by the given motion
/// vector.
pub(crate) const OC_MODE_INTER_MV: i32 = 2;
/// Encoded difference from the previous frame offset by the last coded motion
/// vector.
pub(crate) const OC_MODE_INTER_MV_LAST: i32 = 3;
/// Encoded difference from the previous frame offset by the second to last
/// coded motion vector.
pub(crate) const OC_MODE_INTER_MV_LAST2: i32 = 4;
/// Encoded difference from the same macro block in the previous golden frame.
pub(crate) const OC_MODE_GOLDEN_NOMV: i32 = 5;
/// Encoded difference from the previous golden frame offset by the given motion
/// vector.
pub(crate) const OC_MODE_GOLDEN_MV: i32 = 6;
/// Encoded difference from the previous frame offset by the individual motion
/// vectors given for each luma block.
pub(crate) const OC_MODE_INTER_MV_FOUR: i32 = 7;
/// The number of (coded) modes.
pub(crate) const OC_NMODES: usize = 8;

/// `OC_FRAME_FOR_MODE`: the reference frame each macro block mode predicts
/// from.
pub(crate) const OC_FRAME_FOR_MODE: [usize; 8] = [
    OC_FRAME_PREV,
    OC_FRAME_SELF,
    OC_FRAME_PREV,
    OC_FRAME_PREV,
    OC_FRAME_PREV,
    OC_FRAME_GOLD,
    OC_FRAME_GOLD,
    OC_FRAME_PREV,
];

/// A map from the index in the zig zag scan to the coefficient number in a
/// block. All zig zag indices beyond 63 are sent to coefficient 64, so that
/// zero runs past the end of a block in corrupt streams are dumped where they
/// do no harm.
pub(crate) const OC_FZIG_ZAG: [u8; 128] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
    64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
    64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
    64, 64, 64, 64, 64, 64,
];

/// A map from physical macro block ordering to bitstream macro block ordering
/// within a super block.
pub(crate) const OC_MB_MAP: [[u8; 2]; 2] = [[0, 3], [1, 2]];

/// A list of the indices in the macro block map that can be valid for each of
/// the various chroma decimation types.
pub(crate) const OC_MB_MAP_IDXS: [[u8; 12]; 4] = [
    [0, 1, 2, 3, 4, 8, 0, 0, 0, 0, 0, 0],
    [0, 1, 2, 3, 4, 5, 8, 9, 0, 0, 0, 0],
    [0, 1, 2, 3, 4, 6, 8, 10, 0, 0, 0, 0],
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
];

/// The number of indices in the macro block map that can be valid for each of
/// the various chroma decimation types.
pub(crate) const OC_MB_MAP_NIDXS: [usize; 4] = [6, 8, 8, 12];

/// `oc_ilog`: the number of bits needed to write `v`.
pub(crate) fn oc_ilog(mut v: u32) -> i32 {
    let mut ret = 0;
    while v != 0 {
        ret += 1;
        v >>= 1;
    }
    ret
}

/// `OC_DIV_ROUND_POW2`: right shifts `dividend` by `shift`, adding `rval`, and
/// subtracting one for negative dividends first.
fn div_round_pow2(dividend: i32, shift: i32, rval: i32) -> i32 {
    (dividend + (-i32::from(dividend < 0)) + rval) >> shift
}

/// Fills in the chroma plane motion vectors for a macro block when four
/// different motion vectors are specified in the luma plane
/// (`OC_SET_CHROMA_MVS_TABLE`, by pixel format).
pub(crate) fn set_chroma_mvs(pixel_fmt: usize, cbmvs: &mut [[i8; 2]; 4], lbmvs: &[[i8; 2]; 4]) {
    let l = |bi: usize, c: usize| i32::from(lbmvs[bi][c]);
    match pixel_fmt {
        // Chroma decimated in the X and Y directions (4:2:0).
        0 => {
            let dx = l(0, 0) + l(1, 0) + l(2, 0) + l(3, 0);
            let dy = l(0, 1) + l(1, 1) + l(2, 1) + l(3, 1);
            cbmvs[0][0] = div_round_pow2(dx, 2, 2) as i8;
            cbmvs[0][1] = div_round_pow2(dy, 2, 2) as i8;
        }
        // Chroma decimated in the Y direction.
        1 => {
            let dx = l(0, 0) + l(2, 0);
            let dy = l(0, 1) + l(2, 1);
            cbmvs[0][0] = div_round_pow2(dx, 1, 1) as i8;
            cbmvs[0][1] = div_round_pow2(dy, 1, 1) as i8;
            let dx = l(1, 0) + l(3, 0);
            let dy = l(1, 1) + l(3, 1);
            cbmvs[1][0] = div_round_pow2(dx, 1, 1) as i8;
            cbmvs[1][1] = div_round_pow2(dy, 1, 1) as i8;
        }
        // Chroma decimated in the X direction (4:2:2).
        2 => {
            let dx = l(0, 0) + l(1, 0);
            let dy = l(0, 1) + l(1, 1);
            cbmvs[0][0] = div_round_pow2(dx, 1, 1) as i8;
            cbmvs[0][1] = div_round_pow2(dy, 1, 1) as i8;
            let dx = l(2, 0) + l(3, 0);
            let dy = l(2, 1) + l(3, 1);
            cbmvs[2][0] = div_round_pow2(dx, 1, 1) as i8;
            cbmvs[2][1] = div_round_pow2(dy, 1, 1) as i8;
        }
        // No chroma decimation (4:4:4).
        _ => *cbmvs = *lbmvs,
    }
}

/// `OC_CLAMP255`.
#[inline]
pub(crate) fn clamp255(x: i32) -> u8 {
    x.clamp(0, 255) as u8
}
