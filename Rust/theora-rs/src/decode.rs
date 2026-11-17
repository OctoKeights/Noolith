//! Decoding a frame: the port of libtheora's `decode.c` (without its telemetry,
//! which draws on the picture with the Cairo library and is not in a build of
//! libtheora unless asked for).

use crate::bitpack::PackBuf;
use crate::huffdec::HuffTree;
use crate::info::{Info, SetupInfo};
use crate::internal::*;
use crate::quant::{dequant_index, dequant_tables_init};
use crate::state::{try_vec, ImgGeom, State};
use crate::{ImgPlane, YCbCrBuffer, TH_DUPFRAME, TH_EBADPACKET, TH_EIMPL, TH_EINVAL};
use ogg_rs::Packet;

/// No post-processing.
const OC_PP_LEVEL_DISABLED: i32 = 0;
/// Keep track of DC qi for each block only.
const OC_PP_LEVEL_TRACKDCQI: i32 = 1;
/// Deblock the luma plane.
const OC_PP_LEVEL_DEBLOCKY: i32 = 2;
/// Dering the luma plane.
const OC_PP_LEVEL_DERINGY: i32 = 3;
/// Stronger luma plane deringing.
const OC_PP_LEVEL_SDERINGY: i32 = 4;
/// Deblock the chroma planes.
const OC_PP_LEVEL_DEBLOCKC: i32 = 5;
/// Dering the chroma planes.
#[allow(dead_code)]
const OC_PP_LEVEL_DERINGC: i32 = 6;
/// Stronger chroma plane deringing.
const OC_PP_LEVEL_SDERINGC: i32 = 7;
/// Maximum valid post-processing level.
const OC_PP_LEVEL_MAX: i32 = 7;

const NOMV: u8 = OC_MODE_INTER_NOMV as u8;
const INTRA: u8 = OC_MODE_INTRA as u8;
const MV: u8 = OC_MODE_INTER_MV as u8;
const LAST: u8 = OC_MODE_INTER_MV_LAST as u8;
const LAST2: u8 = OC_MODE_INTER_MV_LAST2 as u8;
const GOLDEN: u8 = OC_MODE_GOLDEN_NOMV as u8;
const GOLDEN_MV: u8 = OC_MODE_GOLDEN_MV as u8;
const FOUR: u8 = OC_MODE_INTER_MV_FOUR as u8;

/// The mode alphabets for the various mode coding schemes. Scheme 0 uses a
/// custom alphabet, which is not stored in this table.
const OC_MODE_ALPHABETS: [[u8; OC_NMODES]; 7] = [
    // Last MV dominates.
    [LAST, LAST2, MV, NOMV, INTRA, GOLDEN, GOLDEN_MV, FOUR],
    [LAST, LAST2, NOMV, MV, INTRA, GOLDEN, GOLDEN_MV, FOUR],
    [LAST, MV, LAST2, NOMV, INTRA, GOLDEN, GOLDEN_MV, FOUR],
    [LAST, MV, NOMV, LAST2, INTRA, GOLDEN, GOLDEN_MV, FOUR],
    // No MV dominates.
    [NOMV, LAST, LAST2, MV, INTRA, GOLDEN, GOLDEN_MV, FOUR],
    [NOMV, GOLDEN, LAST, LAST2, MV, INTRA, GOLDEN_MV, FOUR],
    // Default ordering.
    [NOMV, INTRA, MV, LAST, LAST2, GOLDEN, GOLDEN_MV, FOUR],
];

// The original DCT tokens are extended and reordered during the construction of
// the Huffman tables. The extension means more bits can be read with fewer
// calls to the bitpacker during the Huffman decoding process, and fewer tokens
// require additional extra bits. The revised ordering reveals essential
// information in the token value itself: whether or not there are additional
// extra bits to read and the parameter to which those extra bits are applied.
// The token is used to fetch a code word from the OC_DCT_CODE_WORD table below.
// The extra bits are added into the code word at the bit position inferred from
// the token value, giving the final code word from which all required
// parameters are derived. The number of EOBs and the leading zero run length
// can be extracted directly. The coefficient magnitude is optionally negated
// before extraction, according to a 'flip' bit.

/// The number of additional extra bits that are decoded with each of the
/// internal DCT tokens.
const OC_INTERNAL_DCT_TOKEN_EXTRA_BITS: [u8; 15] = [12, 4, 3, 3, 4, 4, 5, 5, 8, 8, 8, 8, 3, 3, 6];

/// Whether or not an internal token needs any additional extra bits.
#[inline(always)]
fn token_needs_more(token: usize) -> bool {
    token < OC_INTERNAL_DCT_TOKEN_EXTRA_BITS.len()
}

/// This token (OC_DCT_REPEAT_RUN3_TOKEN) requires more than 8 extra bits.
const OC_DCT_TOKEN_FAT_EOB: usize = 0;

/// The number of EOBs to use for an end-of-frame token.
const OC_DCT_EOB_FINISH: isize = isize::MAX;

/// The location of the (6) run length bits in the code word.
const OC_DCT_CW_RLEN_SHIFT: i32 = 0;
/// The location of the (12) EOB bits in the code word.
const OC_DCT_CW_EOB_SHIFT: i32 = 8;
/// The location of the (1) flip bit in the code word. This must be right under
/// the magnitude bits.
const OC_DCT_CW_FLIP_BIT: i32 = 20;
/// The location of the (11) token magnitude bits in the code word. These must
/// be last, and rely on a sign-extending right shift.
const OC_DCT_CW_MAG_SHIFT: i32 = 21;

/// Pack the given fields into a code word.
const fn cw(eobs: i32, rlen: i32, mag: i32, flip: i32) -> i32 {
    eobs << OC_DCT_CW_EOB_SHIFT
        | rlen << OC_DCT_CW_RLEN_SHIFT
        | flip << OC_DCT_CW_FLIP_BIT
        | (mag - flip) << OC_DCT_CW_MAG_SHIFT
}

/// A special code word value that signals the end of the frame (a long EOB run
/// of zero).
const OC_DCT_CW_FINISH: i32 = 0;

/// The position at which to insert the extra bits in the code word.
#[inline(always)]
fn token_eb_pos(token: usize) -> i32 {
    if token < 2 {
        OC_DCT_CW_EOB_SHIFT
    } else if token < 12 {
        OC_DCT_CW_MAG_SHIFT
    } else {
        OC_DCT_CW_RLEN_SHIFT
    }
}

/// The code words for each internal token. See the notes at OC_DCT_TOKEN_MAP
/// for the reasons why things are out of order.
const OC_DCT_CODE_WORD: [i32; 92] = [
    // These tokens require additional extra bits for the EOB count.
    // OC_DCT_REPEAT_RUN3_TOKEN (12 extra bits)
    OC_DCT_CW_FINISH,
    // OC_DCT_REPEAT_RUN2_TOKEN (4 extra bits)
    cw(16, 0, 0, 0),
    // These tokens require additional extra bits for the magnitude.
    // OC_DCT_VAL_CAT5 (4 extra bits-1 already read)
    cw(0, 0, 13, 0),
    cw(0, 0, 13, 1),
    // OC_DCT_VAL_CAT6 (5 extra bits-1 already read)
    cw(0, 0, 21, 0),
    cw(0, 0, 21, 1),
    // OC_DCT_VAL_CAT7 (6 extra bits-1 already read)
    cw(0, 0, 37, 0),
    cw(0, 0, 37, 1),
    // OC_DCT_VAL_CAT8 (10 extra bits-2 already read)
    cw(0, 0, 69, 0),
    cw(0, 0, 325, 0),
    cw(0, 0, 69, 1),
    cw(0, 0, 325, 1),
    // These tokens require additional extra bits for the run length.
    // OC_DCT_RUN_CAT1C (4 extra bits-1 already read)
    cw(0, 10, 1, 0),
    cw(0, 10, -1, 0),
    // OC_DCT_ZRL_TOKEN (6 extra bits). Flip is set to distinguish this from
    // OC_DCT_CW_FINISH.
    cw(0, 0, 0, 1),
    // The remaining tokens require no additional extra bits.
    // OC_DCT_EOB1_TOKEN (0 extra bits)
    cw(1, 0, 0, 0),
    // OC_DCT_EOB2_TOKEN (0 extra bits)
    cw(2, 0, 0, 0),
    // OC_DCT_EOB3_TOKEN (0 extra bits)
    cw(3, 0, 0, 0),
    // OC_DCT_RUN_CAT1A (1 extra bit-1 already read)x5
    cw(0, 1, 1, 0),
    cw(0, 1, -1, 0),
    cw(0, 2, 1, 0),
    cw(0, 2, -1, 0),
    cw(0, 3, 1, 0),
    cw(0, 3, -1, 0),
    cw(0, 4, 1, 0),
    cw(0, 4, -1, 0),
    cw(0, 5, 1, 0),
    cw(0, 5, -1, 0),
    // OC_DCT_RUN_CAT2A (2 extra bits-2 already read)
    cw(0, 1, 2, 0),
    cw(0, 1, 3, 0),
    cw(0, 1, -2, 0),
    cw(0, 1, -3, 0),
    // OC_DCT_RUN_CAT1B (3 extra bits-3 already read)
    cw(0, 6, 1, 0),
    cw(0, 7, 1, 0),
    cw(0, 8, 1, 0),
    cw(0, 9, 1, 0),
    cw(0, 6, -1, 0),
    cw(0, 7, -1, 0),
    cw(0, 8, -1, 0),
    cw(0, 9, -1, 0),
    // OC_DCT_RUN_CAT2B (3 extra bits-3 already read)
    cw(0, 2, 2, 0),
    cw(0, 3, 2, 0),
    cw(0, 2, 3, 0),
    cw(0, 3, 3, 0),
    cw(0, 2, -2, 0),
    cw(0, 3, -2, 0),
    cw(0, 2, -3, 0),
    cw(0, 3, -3, 0),
    // OC_DCT_SHORT_ZRL_TOKEN (3 extra bits-3 already read). Flip is set on the
    // first one to distinguish it from OC_DCT_CW_FINISH.
    cw(0, 0, 0, 1),
    cw(0, 1, 0, 0),
    cw(0, 2, 0, 0),
    cw(0, 3, 0, 0),
    cw(0, 4, 0, 0),
    cw(0, 5, 0, 0),
    cw(0, 6, 0, 0),
    cw(0, 7, 0, 0),
    // OC_ONE_TOKEN (0 extra bits)
    cw(0, 0, 1, 0),
    // OC_MINUS_ONE_TOKEN (0 extra bits)
    cw(0, 0, -1, 0),
    // OC_TWO_TOKEN (0 extra bits)
    cw(0, 0, 2, 0),
    // OC_MINUS_TWO_TOKEN (0 extra bits)
    cw(0, 0, -2, 0),
    // OC_DCT_VAL_CAT2 (1 extra bit-1 already read)x4
    cw(0, 0, 3, 0),
    cw(0, 0, -3, 0),
    cw(0, 0, 4, 0),
    cw(0, 0, -4, 0),
    cw(0, 0, 5, 0),
    cw(0, 0, -5, 0),
    cw(0, 0, 6, 0),
    cw(0, 0, -6, 0),
    // OC_DCT_VAL_CAT3 (2 extra bits-2 already read)
    cw(0, 0, 7, 0),
    cw(0, 0, 8, 0),
    cw(0, 0, -7, 0),
    cw(0, 0, -8, 0),
    // OC_DCT_VAL_CAT4 (3 extra bits-3 already read)
    cw(0, 0, 9, 0),
    cw(0, 0, 10, 0),
    cw(0, 0, 11, 0),
    cw(0, 0, 12, 0),
    cw(0, 0, -9, 0),
    cw(0, 0, -10, 0),
    cw(0, 0, -11, 0),
    cw(0, 0, -12, 0),
    // OC_DCT_REPEAT_RUN1_TOKEN (3 extra bits-3 already read)
    cw(8, 0, 0, 0),
    cw(9, 0, 0, 0),
    cw(10, 0, 0, 0),
    cw(11, 0, 0, 0),
    cw(12, 0, 0, 0),
    cw(13, 0, 0, 0),
    cw(14, 0, 0, 0),
    cw(15, 0, 0, 0),
    // OC_DCT_REPEAT_RUN0_TOKEN (2 extra bits-2 already read)
    cw(4, 0, 0, 0),
    cw(5, 0, 0, 0),
    cw(6, 0, 0, 0),
    cw(7, 0, 0, 0),
];

/// The run length of a run of super blocks.
fn sb_run_unpack(opb: &mut PackBuf) -> i32 {
    // Coding scheme:
    //    Codeword            Run Length
    //  0                       1
    //  10x                     2-3
    //  110x                    4-5
    //  1110xx                  6-9
    //  11110xxx                10-17
    //  111110xxxx              18-33
    //  111111xxxxxxxxxxxx      34-4129
    let bits = opb.read1();
    if bits == 0 {
        return 1;
    }
    let bits = opb.read(2) as i32;
    if bits & 2 == 0 {
        return 2 + bits;
    } else if bits & 1 == 0 {
        let bits = opb.read1();
        return 4 + bits;
    }
    let bits = opb.read(3) as i32;
    if bits & 4 == 0 {
        return 6 + bits;
    } else if bits & 2 == 0 {
        let ret = 10 + ((bits & 1) << 2);
        let bits = opb.read(2) as i32;
        return ret + bits;
    } else if bits & 1 == 0 {
        let bits = opb.read(4) as i32;
        return 18 + bits;
    }
    let bits = opb.read(12) as i32;
    34 + bits
}

/// The run length of a run of blocks.
fn block_run_unpack(opb: &mut PackBuf) -> i32 {
    // Coding scheme:
    //    Codeword             Run Length
    //    0x                      1-2
    //    10x                     3-4
    //    110x                    5-6
    //    1110xx                  7-10
    //    11110xx                 11-14
    //    11111xxxx               15-30
    let bits = opb.read(2) as i32;
    if bits & 2 == 0 {
        return 1 + bits;
    } else if bits & 1 == 0 {
        let bits = opb.read1();
        return 3 + bits;
    }
    let bits = opb.read(2) as i32;
    if bits & 2 == 0 {
        return 5 + bits;
    } else if bits & 1 == 0 {
        let bits = opb.read(2) as i32;
        return 7 + bits;
    }
    let bits = opb.read(3) as i32;
    if bits & 4 == 0 {
        return 11 + bits;
    }
    let bits2 = opb.read(2) as i32;
    15 + ((bits & 3) << 2) + bits2
}

fn vlc_mode_unpack(opb: &mut PackBuf) -> usize {
    let mut i = 0;
    while i < 7 {
        if opb.read1() == 0 {
            break;
        }
        i += 1;
    }
    i
}

fn clc_mode_unpack(opb: &mut PackBuf) -> usize {
    opb.read(3) as usize
}

fn vlc_mv_comp_unpack(opb: &mut PackBuf) -> i32 {
    let mut bits = opb.read(3) as i32;
    let mv;
    match bits {
        0 => return 0,
        1 => return 1,
        2 => return -1,
        3 | 4 => {
            mv = bits - 1;
            bits = opb.read1();
        }
        // 5, 6, 7
        _ => {
            let mut wide = 1 << (bits - 3);
            bits = opb.read(bits - 2) as i32;
            wide += bits >> 1;
            mv = wide;
            bits &= 1;
        }
    }
    let mask = -bits;
    (mv + mask) ^ mask
}

fn clc_mv_comp_unpack(opb: &mut PackBuf) -> i32 {
    let bits = opb.read(6) as i32;
    let mv = bits >> 1;
    let mask = -(bits & 1);
    (mv + mask) ^ mask
}

/// Where a plane of the frame handed out lies: in the buffer of a reference
/// frame, or in the post-processing buffer.
#[derive(Clone, Copy)]
enum PlaneBuf {
    Ref(usize),
    Pp,
}

/// Called with rows of a frame as they become ready, and with the first and the
/// row past the last of them, counted from the top in rows of the luma plane.
pub type StripeCallback = Box<dyn FnMut(&YCbCrBuffer<'_>, i32, i32) + Send>;

/// A Theora decoder (`th_dec_ctx`).
pub struct DecCtx {
    state: State,
    huff_tables: Vec<HuffTree>,
    /// The index of the first token in each plane for each coefficient.
    ti0: [[isize; 64]; 3],
    /// The number of outstanding EOB runs at the start of each coefficient in each
    /// plane.
    eob_runs: [[isize; 64]; 3],
    /// The DCT token lists.
    dct_tokens: Vec<u8>,
    dct_tokens_count: isize,
    /// The level of post-processing.
    pp_level: i32,
    /// The DC scale used for out-of-loop deblocking.
    pp_dc_scale: [i32; 64],
    /// The sharpen modifier used for out-of-loop deringing.
    pp_sharp_mod: [i32; 64],
    /// The DC quantization index of each block.
    dc_qis: Option<Vec<u8>>,
    /// The variance of each block.
    variances: Option<Vec<i32>>,
    /// The storage for the post-processed frame buffer.
    pp_frame_data: Option<Vec<u8>>,
    /// Whether or not the post-processed frame buffer is valid.
    pp_frame_state: i32,
    /// The buffer used for the post-processed frame. Note that this is not
    /// guaranteed to have the same strides and offsets as the reference frame
    /// buffers.
    pp_frame_buf: [ImgGeom; 3],
    pp_frame_src: [PlaneBuf; 3],
    /// The striped decode callback function.
    stripe_cb: Option<StripeCallback>,
}

struct Pipeline {
    bounding_values: [i32; 256],
    ti: [[isize; 64]; 3],
    eob_runs: [[isize; 64]; 3],
    /// Where each plane's coded and uncoded fragments are in the lists.
    coded_fragis: [isize; 3],
    uncoded_fragis: [isize; 3],
    ncoded_fragis: [isize; 3],
    nuncoded_fragis: [isize; 3],
    /// The tables of the frame's quality indices, as indices into the
    /// dequantisation tables.
    dequant: [[[usize; 2]; 3]; 3],
    fragy0: [i32; 3],
    fragy_end: [i32; 3],
    pred_last: [[i32; 3]; 3],
    mcu_nvfrags: i32,
    loop_filter: bool,
    pp_level: i32,
}

impl DecCtx {
    /// `th_decode_alloc`: a decoder for the stream the headers describe. `None`
    /// when the description is not one a decoder can be made for (see [`Info`]), or
    /// there is not the memory for its frames.
    pub fn alloc(info: &Info, setup: &SetupInfo) -> Option<DecCtx> {
        let mut state = State::new(info).ok()?;
        let huff_tables = setup.huff_tables.clone();
        // For each fragment, allocate one byte for every DCT coefficient token, plus
        // one byte for extra-bits for each token, plus one more byte for the long EOB
        // run, just in case it's the very last token and has a run length of one.
        let dct_tokens = try_vec((64 + 64 + 1) * state.nfrags as usize, 0u8).ok()?;
        state.dequant_tables = vec![[0u16; 64]; 64 * 3 * 2];
        let mut pp_dc_scale = [0i32; 64];
        dequant_tables_init(&mut state.dequant_tables, &mut pp_dc_scale, &setup.qinfo);
        let mut pp_sharp_mod = [0i32; 64];
        for qi in 0..64 {
            let mut qsum: i32 = 0;
            for qti in 0..2 {
                for pli in 0..3 {
                    // (The C library indexes its tables here as [qti][pli][qi] where they are
                    // [qi][pli][qti], and so adds up other tables than it means to: the ones
                    // of quality indices 0 to 12. The same tables are added up here.)
                    let table = &state.dequant_tables[qti * 6 + pli * 2 + qi];
                    qsum += (i32::from(table[12])
                        + i32::from(table[17])
                        + i32::from(table[18])
                        + i32::from(table[24]))
                        << i32::from(pli == 0);
                }
            }
            pp_sharp_mod[qi] = -(qsum >> 11);
        }
        state.loop_filter_limits = setup.qinfo.loop_filter_limits;
        state.curframe_num = 0;
        let pp_frame_buf = state.ref_frame_bufs;
        Some(DecCtx {
            state,
            huff_tables,
            ti0: [[0; 64]; 3],
            eob_runs: [[0; 64]; 3],
            dct_tokens,
            dct_tokens_count: 0,
            pp_level: OC_PP_LEVEL_DISABLED,
            pp_dc_scale,
            pp_sharp_mod,
            dc_qis: None,
            variances: None,
            pp_frame_data: None,
            pp_frame_state: 0,
            pp_frame_buf,
            pp_frame_src: [PlaneBuf::Ref(0); 3],
            stripe_cb: None,
        })
    }

    /// The stream's description, as the decoder was made with it.
    pub fn info(&self) -> Info {
        let mut info = self.state.info.clone();
        // (The decoder keeps pic_y in the bitstream's sense, from the bottom.)
        info.pic_y = info.frame_height - info.pic_height - info.pic_y;
        info
    }

    /// `th_decode_ctl` with `TH_DECCTL_GET_PPLEVEL_MAX`: the maximum
    /// post-processing level.
    pub fn pplevel_max(&self) -> i32 {
        OC_PP_LEVEL_MAX
    }

    /// `th_decode_ctl` with `TH_DECCTL_SET_PPLEVEL`: sets the post-processing
    /// level, from 0 (none, as a decoder starts) to
    /// [`pplevel_max`](Self::pplevel_max): deblocking, then deringing, of the luma
    /// plane and then of the chroma planes as well. It takes effect from the next
    /// key frame. Returns 0, or [`TH_EINVAL`](crate::TH_EINVAL) for a level out of
    /// range.
    pub fn set_pplevel(&mut self, pp_level: i32) -> i32 {
        if !(0..=OC_PP_LEVEL_MAX).contains(&pp_level) {
            return TH_EINVAL;
        }
        self.pp_level = pp_level;
        0
    }

    /// `th_decode_ctl` with `TH_DECCTL_SET_GRANPOS`: sets the granule position,
    /// after a seek: the position of the frame before the next one to be given.
    /// Returns 0, or [`TH_EINVAL`](crate::TH_EINVAL) for a negative position.
    pub fn set_granpos(&mut self, granpos: i64) -> i32 {
        if granpos < 0 {
            return TH_EINVAL;
        }
        let shift = self.state.info.keyframe_granule_shift;
        self.state.granpos = granpos;
        self.state.keyframe_num = (granpos >> shift) - i64::from(self.state.granpos_bias);
        self.state.curframe_num = self.state.keyframe_num + (granpos & ((1i64 << shift) - 1));
        0
    }

    /// `th_decode_ctl` with `TH_DECCTL_SET_STRIPE_CB`: sets (or with `None`
    /// removes) a function called with each part of a frame as soon as it is
    /// decoded, so that the data can be used while it is still in the processor's
    /// cache.
    pub fn set_stripe_cb(&mut self, callback: Option<StripeCallback>) {
        self.stripe_cb = callback;
    }

    /// `th_granule_frame`: the index of the frame a granule position is of, from 0;
    /// -1 for a negative position.
    pub fn granule_frame(&self, granpos: i64) -> i64 {
        self.state.granule_frame(granpos)
    }

    /// `th_granule_time`: the time in seconds a granule position's frame ends at;
    /// -1 for a negative position.
    pub fn granule_time(&self, granpos: i64) -> f64 {
        self.state.granule_time(granpos)
    }

    fn frame_header_unpack(&mut self, opb: &mut PackBuf) -> i32 {
        // Check to make sure this is a data packet.
        if opb.read1() != 0 {
            return TH_EBADPACKET;
        }
        // Read in the frame type (I or P).
        self.state.frame_type = opb.read1() as u8;
        // Read in the qi list.
        self.state.qis[0] = opb.read(6) as u8;
        if opb.read1() == 0 {
            self.state.nqis = 1;
        } else {
            self.state.qis[1] = opb.read(6) as u8;
            if opb.read1() == 0 {
                self.state.nqis = 2;
            } else {
                self.state.qis[2] = opb.read(6) as u8;
                self.state.nqis = 3;
            }
        }
        if self.state.frame_type == OC_INTRA_FRAME {
            // Keyframes have 3 unused configuration bits, holdovers from VP3 days. Most of
            // the other unused bits in the VP3 headers were eliminated. I don't know why
            // these remain.
            if opb.read(3) != 0 {
                return TH_EIMPL;
            }
        }
        0
    }

    /// Mark all fragments as coded and in OC_MODE_INTRA. This also builds up the
    /// coded fragment list (in coded order), and clears the uncoded fragment list.
    fn mark_all_intra(&mut self) {
        let state = &mut self.state;
        let mut ncoded_fragis = 0isize;
        let mut prev_ncoded_fragis = 0isize;
        let mut sbi = 0usize;
        let mut nsbs = 0usize;
        for pli in 0..3 {
            nsbs += state.fplanes[pli].nsbs as usize;
            while sbi < nsbs {
                for quadi in 0..4 {
                    if state.sb_flags[sbi].quad_valid & (1 << quadi) != 0 {
                        for bi in 0..4 {
                            let fragi = state.sb_maps[sbi][quadi][bi];
                            if fragi >= 0 {
                                state.frags[fragi as usize].coded = true;
                                state.frags[fragi as usize].mb_mode = INTRA;
                                state.coded_fragis[ncoded_fragis as usize] = fragi;
                                ncoded_fragis += 1;
                            }
                        }
                    }
                }
                sbi += 1;
            }
            state.ncoded_fragis[pli] = ncoded_fragis - prev_ncoded_fragis;
            prev_ncoded_fragis = ncoded_fragis;
        }
        state.ntotal_coded_fragis = ncoded_fragis;
    }

    /// Decodes the bit flags indicating whether each super block is partially coded
    /// or not. Returns the number of partially coded super blocks.
    fn partial_sb_flags_unpack(&mut self, opb: &mut PackBuf) -> u32 {
        let mut flag = opb.read1() != 0;
        let nsbs = self.state.nsbs as usize;
        let sb_flags = &mut self.state.sb_flags;
        let mut sbi = 0usize;
        let mut npartial = 0u32;
        while sbi < nsbs {
            let mut run_count = sb_run_unpack(opb);
            let full_run = run_count >= 4129;
            loop {
                sb_flags[sbi].coded_partially = flag;
                sb_flags[sbi].coded_fully = false;
                npartial += u32::from(flag);
                sbi += 1;
                run_count -= 1;
                if !(run_count > 0 && sbi < nsbs) {
                    break;
                }
            }
            if full_run && sbi < nsbs {
                flag = opb.read1() != 0;
            } else {
                flag = !flag;
            }
        }
        npartial
    }

    /// Decodes the bit flags for whether or not each non-partially-coded super
    /// block is fully coded or not. This should only be called if there is at least
    /// one non-partially-coded super block.
    fn coded_sb_flags_unpack(&mut self, opb: &mut PackBuf) {
        let nsbs = self.state.nsbs as usize;
        let sb_flags = &mut self.state.sb_flags;
        // Skip partially coded super blocks.
        let mut sbi = 0usize;
        while sb_flags[sbi].coded_partially {
            sbi += 1;
        }
        let mut flag = opb.read1() != 0;
        loop {
            let mut run_count = sb_run_unpack(opb);
            let full_run = run_count >= 4129;
            while sbi < nsbs {
                if !sb_flags[sbi].coded_partially {
                    let exhausted = run_count <= 0;
                    run_count -= 1;
                    if exhausted {
                        break;
                    }
                    sb_flags[sbi].coded_fully = flag;
                }
                sbi += 1;
            }
            if full_run && sbi < nsbs {
                flag = opb.read1() != 0;
            } else {
                flag = !flag;
            }
            if sbi >= nsbs {
                break;
            }
        }
    }

    fn coded_flags_unpack(&mut self, opb: &mut PackBuf) {
        let npartial = self.partial_sb_flags_unpack(opb);
        if npartial < self.state.nsbs {
            self.coded_sb_flags_unpack(opb);
        }
        let mut flag = if npartial > 0 {
            opb.read1() == 0
        } else {
            false
        };
        let state = &mut self.state;
        let mut sbi = 0usize;
        let mut nsbs = 0usize;
        let mut run_count = 0i32;
        let uncoded_fragis = state.nfrags;
        let mut ncoded_fragis = 0isize;
        let mut nuncoded_fragis = 0isize;
        let mut prev_ncoded_fragis = 0isize;
        for pli in 0..3 {
            nsbs += state.fplanes[pli].nsbs as usize;
            while sbi < nsbs {
                for quadi in 0..4 {
                    if state.sb_flags[sbi].quad_valid & (1 << quadi) != 0 {
                        for bi in 0..4 {
                            let fragi = state.sb_maps[sbi][quadi][bi];
                            if fragi >= 0 {
                                let coded;
                                if state.sb_flags[sbi].coded_fully {
                                    coded = true;
                                } else if !state.sb_flags[sbi].coded_partially {
                                    coded = false;
                                } else {
                                    if run_count <= 0 {
                                        run_count = block_run_unpack(opb);
                                        flag = !flag;
                                    }
                                    run_count -= 1;
                                    coded = flag;
                                }
                                if coded {
                                    state.coded_fragis[ncoded_fragis as usize] = fragi;
                                    ncoded_fragis += 1;
                                } else {
                                    nuncoded_fragis += 1;
                                    state.coded_fragis
                                        [(uncoded_fragis - nuncoded_fragis) as usize] = fragi;
                                }
                                state.frags[fragi as usize].coded = coded;
                            }
                        }
                    }
                }
                sbi += 1;
            }
            state.ncoded_fragis[pli] = ncoded_fragis - prev_ncoded_fragis;
            prev_ncoded_fragis = ncoded_fragis;
        }
        state.ntotal_coded_fragis = ncoded_fragis;
    }

    /// Unpacks the list of macro block modes for INTER frames.
    fn mb_modes_unpack(&mut self, opb: &mut PackBuf) {
        let mode_scheme = opb.read(3) as usize;
        let mut scheme0_alphabet = [NOMV; 8];
        let alphabet: &[u8; 8] = if mode_scheme == 0 {
            // Just in case, the modes were initialized to something. If the bitstream
            // doesn't contain each index exactly once, it's likely corrupt and the rest of
            // the packet is garbage anyway, but this way we won't crash, and we'll decode
            // SOMETHING.
            for mi in 0..OC_NMODES {
                let val = opb.read(3) as usize;
                scheme0_alphabet[val] = OC_MODE_ALPHABETS[6][mi];
            }
            &scheme0_alphabet
        } else {
            &OC_MODE_ALPHABETS[mode_scheme - 1]
        };
        let state = &mut self.state;
        for mbi in 0..state.nmbs {
            if state.mb_modes[mbi] != OC_MODE_INVALID {
                // Check for a coded luma block in this macro block.
                let coded = (0..4).any(|bi| state.frags[state.mb_maps[mbi][0][bi] as usize].coded);
                if coded {
                    // We found one, decode a mode.
                    let mode = if mode_scheme == 7 {
                        clc_mode_unpack(opb)
                    } else {
                        vlc_mode_unpack(opb)
                    };
                    state.mb_modes[mbi] = alphabet[mode] as i8;
                } else {
                    // There were none: INTER_NOMV is forced.
                    state.mb_modes[mbi] = NOMV as i8;
                }
            }
        }
    }

    /// Unpacks the list of motion vectors for INTER frames, and propagates the
    /// macro block modes and motion vectors to the individual fragments.
    fn mv_unpack_and_frag_modes_fill(&mut self, opb: &mut PackBuf) {
        let state = &mut self.state;
        let pixel_fmt = state.pixel_fmt;
        let clc = opb.read1() != 0;
        let mv_comp_unpack = |opb: &mut PackBuf| -> i8 {
            (if clc {
                clc_mv_comp_unpack(opb)
            } else {
                vlc_mv_comp_unpack(opb)
            }) as i8
        };
        let map_idxs = &OC_MB_MAP_IDXS[pixel_fmt];
        let map_nidxs = OC_MB_MAP_NIDXS[pixel_fmt];
        let mut last_mv = [[0i8; 2]; 2];
        let mut cbmvs = [[0i8; 2]; 4];
        for mbi in 0..state.nmbs {
            let mb_mode = state.mb_modes[mbi];
            if mb_mode == OC_MODE_INVALID {
                continue;
            }
            let mb_mode = mb_mode as u8;
            let map = state.mb_maps[mbi];
            let mut coded = [0i32; 13];
            let mut ncoded = 0usize;
            // Search for at least one coded fragment.
            for &mapi in &map_idxs[..map_nidxs] {
                let fragi = map[usize::from(mapi >> 2)][usize::from(mapi & 3)];
                if state.frags[fragi as usize].coded {
                    coded[ncoded] = i32::from(mapi);
                    ncoded += 1;
                }
            }
            if ncoded == 0 {
                continue;
            }
            let mut mbmv = [0i8; 2];
            match mb_mode {
                FOUR => {
                    let mut lbmvs = [[0i8; 2]; 4];
                    // Mark the tail of the list, so we don't accidentally go past it.
                    coded[ncoded] = -1;
                    let mut codedi = 0usize;
                    for bi in 0..4 {
                        if coded[codedi] == bi as i32 {
                            codedi += 1;
                            let fragi = map[0][bi] as usize;
                            state.frags[fragi].mb_mode = mb_mode;
                            lbmvs[bi][0] = mv_comp_unpack(opb);
                            lbmvs[bi][1] = mv_comp_unpack(opb);
                            state.frag_mvs[fragi] = lbmvs[bi];
                        } else {
                            lbmvs[bi] = [0, 0];
                        }
                    }
                    if codedi > 0 {
                        last_mv[1] = last_mv[0];
                        last_mv[0] = lbmvs[coded[codedi - 1] as usize];
                    }
                    if codedi < ncoded {
                        set_chroma_mvs(pixel_fmt, &mut cbmvs, &lbmvs);
                        while codedi < ncoded {
                            let mapi = coded[codedi] as usize;
                            let bi = mapi & 3;
                            let fragi = map[mapi >> 2][bi] as usize;
                            state.frags[fragi].mb_mode = mb_mode;
                            state.frag_mvs[fragi] = cbmvs[bi];
                            codedi += 1;
                        }
                    }
                }
                MV => {
                    last_mv[1] = last_mv[0];
                    last_mv[0][0] = mv_comp_unpack(opb);
                    last_mv[0][1] = mv_comp_unpack(opb);
                    mbmv = last_mv[0];
                }
                LAST => mbmv = last_mv[0],
                LAST2 => {
                    mbmv = last_mv[1];
                    last_mv[1] = last_mv[0];
                    last_mv[0] = mbmv;
                }
                GOLDEN_MV => {
                    mbmv[0] = mv_comp_unpack(opb);
                    mbmv[1] = mv_comp_unpack(opb);
                }
                _ => {}
            }
            // 4MV mode fills in the fragments itself. For all other modes we can use this
            // common code.
            if mb_mode != FOUR {
                for &mapi in &coded[..ncoded] {
                    let mapi = mapi as usize;
                    let fragi = map[mapi >> 2][mapi & 3] as usize;
                    state.frags[fragi].mb_mode = mb_mode;
                    state.frag_mvs[fragi] = mbmv;
                }
            }
        }
    }

    fn block_qis_unpack(&mut self, opb: &mut PackBuf) {
        let state = &mut self.state;
        let ncoded_fragis = state.ntotal_coded_fragis as usize;
        if ncoded_fragis == 0 {
            return;
        }
        if state.nqis == 1 {
            // If this frame has only a single qi value, then just use it for all coded
            // fragments.
            for fragii in 0..ncoded_fragis {
                state.frags[state.coded_fragis[fragii] as usize].qii = 0;
            }
        } else {
            // Otherwise, we decode a qi index for each fragment, using two passes of the
            // same binary RLE scheme used for super-block coded bits. The first pass marks
            // each fragment as having a qii of 0 or greater than 0, and the second pass (if
            // necessary), distinguishes between a qii of 1 and 2.
            let mut flag = opb.read1() != 0;
            let mut nqi1 = 0;
            let mut fragii = 0usize;
            while fragii < ncoded_fragis {
                let mut run_count = sb_run_unpack(opb);
                let full_run = run_count >= 4129;
                loop {
                    state.frags[state.coded_fragis[fragii] as usize].qii = u8::from(flag);
                    fragii += 1;
                    nqi1 += i32::from(flag);
                    run_count -= 1;
                    if !(run_count > 0 && fragii < ncoded_fragis) {
                        break;
                    }
                }
                if full_run && fragii < ncoded_fragis {
                    flag = opb.read1() != 0;
                } else {
                    flag = !flag;
                }
            }
            // If we have 3 different qi's for this frame, and there was at least one
            // fragment with a non-zero qi, make the second pass.
            if state.nqis == 3 && nqi1 > 0 {
                // Skip qii==0 fragments.
                fragii = 0;
                while state.frags[state.coded_fragis[fragii] as usize].qii == 0 {
                    fragii += 1;
                }
                flag = opb.read1() != 0;
                loop {
                    let mut run_count = sb_run_unpack(opb);
                    let full_run = run_count >= 4129;
                    while fragii < ncoded_fragis {
                        let fragi = state.coded_fragis[fragii] as usize;
                        if state.frags[fragi].qii != 0 {
                            let exhausted = run_count <= 0;
                            run_count -= 1;
                            if exhausted {
                                break;
                            }
                            state.frags[fragi].qii += u8::from(flag);
                        }
                        fragii += 1;
                    }
                    if full_run && fragii < ncoded_fragis {
                        flag = opb.read1() != 0;
                    } else {
                        flag = !flag;
                    }
                    if fragii >= ncoded_fragis {
                        break;
                    }
                }
            }
        }
    }

    /// Reads one token and its extra bits into the token list, and gives its code
    /// word.
    #[inline(always)]
    fn token_unpack(&mut self, opb: &mut PackBuf, huff_idx: usize, ti: &mut isize) -> i32 {
        let token = self.huff_tables[huff_idx].token_decode(opb);
        self.dct_tokens[*ti as usize] = token as u8;
        *ti += 1;
        let mut eb = 0;
        if token_needs_more(token) {
            eb = opb.read(i32::from(OC_INTERNAL_DCT_TOKEN_EXTRA_BITS[token])) as i32;
            self.dct_tokens[*ti as usize] = eb as u8;
            *ti += 1;
            if token == OC_DCT_TOKEN_FAT_EOB {
                self.dct_tokens[*ti as usize] = (eb >> 8) as u8;
                *ti += 1;
            }
            eb <<= token_eb_pos(token);
        }
        OC_DCT_CODE_WORD[token] + eb
    }

    /// Unpacks the DC coefficient tokens. Unlike when unpacking the AC coefficient
    /// tokens, we actually need to decode the DC coefficient values now so that we
    /// can do DC prediction. `ntoks_left` is the number of tokens left to be
    /// decoded in each color plane for each coefficient, updated as EOB tokens and
    /// zero run tokens are decoded. Returns the length of any outstanding EOB run.
    fn dc_coeff_unpack(
        &mut self,
        opb: &mut PackBuf,
        huff_idxs: [usize; 2],
        ntoks_left: &mut [[isize; 64]; 3],
    ) -> isize {
        let mut ncoded_fragis = 0isize;
        let mut fragii = 0isize;
        let mut eobs = 0isize;
        let mut ti = 0isize;
        for pli in 0..3 {
            let mut run_counts = [0isize; 64];
            ncoded_fragis += self.state.ncoded_fragis[pli];
            self.eob_runs[pli][0] = eobs;
            self.ti0[pli][0] = ti;
            // Continue any previous EOB run, if there was one.
            let mut eobi = eobs;
            if ncoded_fragis - fragii < eobi {
                eobi = ncoded_fragis - fragii;
            }
            let mut eob_count = eobi;
            eobs -= eobi;
            while eobi > 0 {
                let fragi = self.state.coded_fragis[fragii as usize] as usize;
                self.state.frags[fragi].dc = 0;
                fragii += 1;
                eobi -= 1;
            }
            while fragii < ncoded_fragis {
                let mut cw = self.token_unpack(opb, huff_idxs[(pli + 1) >> 1], &mut ti);
                eobs = ((cw >> OC_DCT_CW_EOB_SHIFT) & 0xFFF) as isize;
                if cw == OC_DCT_CW_FINISH {
                    eobs = OC_DCT_EOB_FINISH;
                }
                if eobs != 0 {
                    eobi = eobs.min(ncoded_fragis - fragii);
                    eob_count += eobi;
                    eobs -= eobi;
                    while eobi > 0 {
                        let fragi = self.state.coded_fragis[fragii as usize] as usize;
                        self.state.frags[fragi].dc = 0;
                        fragii += 1;
                        eobi -= 1;
                    }
                } else {
                    let skip = ((cw >> OC_DCT_CW_RLEN_SHIFT) & 0xFF) as usize;
                    cw ^= -(cw & (1 << OC_DCT_CW_FLIP_BIT));
                    let mut coeff = cw >> OC_DCT_CW_MAG_SHIFT;
                    if skip != 0 {
                        coeff = 0;
                    }
                    run_counts[skip] += 1;
                    let fragi = self.state.coded_fragis[fragii as usize] as usize;
                    self.state.frags[fragi].dc = coeff as i16;
                    fragii += 1;
                }
            }
            // Add the total EOB count to the longest run length.
            run_counts[63] += eob_count;
            // And convert the run_counts array to a moment table.
            for rli in (0..63).rev() {
                run_counts[rli] += run_counts[rli + 1];
            }
            // Finally, subtract off the number of coefficients that have been accounted for
            // by runs started in this coefficient.
            for rli in (0..64).rev() {
                ntoks_left[pli][rli] -= run_counts[rli];
            }
        }
        self.dct_tokens_count = ti;
        eobs
    }

    /// Unpacks the AC coefficient tokens. This can completely discard coefficient
    /// values while unpacking, and so is somewhat simpler than unpacking the DC
    /// coefficient tokens. `eobs` is the length of any outstanding EOB run from
    /// previous coefficients; returns the length of any outstanding EOB run.
    fn ac_coeff_unpack(
        &mut self,
        opb: &mut PackBuf,
        zzi: usize,
        huff_idxs: [usize; 2],
        ntoks_left: &mut [[isize; 64]; 3],
        mut eobs: isize,
    ) -> isize {
        let mut ti = self.dct_tokens_count;
        for pli in 0..3 {
            let mut run_counts = [0isize; 64];
            self.eob_runs[pli][zzi] = eobs;
            self.ti0[pli][zzi] = ti;
            // (These two are unsigned in the C library: a count a corrupt stream has taken
            // below zero is a very large one.)
            let ntoks_left_here = ntoks_left[pli][zzi] as usize;
            let mut eob_count = 0isize;
            let mut ntoks = 0usize;
            while ntoks.wrapping_add(eobs as usize) < ntoks_left_here {
                ntoks = ntoks.wrapping_add(eobs as usize);
                eob_count = eob_count.wrapping_add(eobs);
                let cw = self.token_unpack(opb, huff_idxs[(pli + 1) >> 1], &mut ti);
                let skip = ((cw >> OC_DCT_CW_RLEN_SHIFT) & 0xFF) as usize;
                eobs = ((cw >> OC_DCT_CW_EOB_SHIFT) & 0xFFF) as isize;
                if cw == OC_DCT_CW_FINISH {
                    eobs = OC_DCT_EOB_FINISH;
                }
                if eobs == 0 {
                    run_counts[skip] += 1;
                    ntoks += 1;
                }
            }
            // Add the portion of the last EOB run actually used by this coefficient.
            let used = ntoks_left_here.wrapping_sub(ntoks) as isize;
            eob_count = eob_count.wrapping_add(used);
            // And remove it from the remaining EOB count.
            eobs = eobs.wrapping_sub(used);
            // Add the total EOB count to the longest run length.
            run_counts[63] = run_counts[63].wrapping_add(eob_count);
            // And convert the run_counts array to a moment table.
            for rli in (0..63).rev() {
                run_counts[rli] = run_counts[rli].wrapping_add(run_counts[rli + 1]);
            }
            // Finally, subtract off the number of coefficients that have been accounted for
            // by runs started in this coefficient.
            for rli in (0..64 - zzi).rev() {
                ntoks_left[pli][zzi + rli] =
                    ntoks_left[pli][zzi + rli].wrapping_sub(run_counts[rli]);
            }
        }
        self.dct_tokens_count = ti;
        eobs
    }

    /// Tokens describing the DCT coefficients that belong to each fragment are
    /// stored in the bitstream grouped by coefficient, not by fragment. Here
    /// separate lists of tokens are made for each coefficient, so that the next
    /// token required can be pulled off the head of the appropriate list when
    /// decoding a specific fragment: one to three bytes per token, and a counter
    /// for each of the 64 coefficients in each color plane.
    fn residual_tokens_unpack(&mut self, opb: &mut PackBuf) {
        const OC_HUFF_LIST_MAX: [usize; 5] = [1, 6, 15, 28, 64];
        let mut ntoks_left = [[0isize; 64]; 3];
        for pli in 0..3 {
            ntoks_left[pli] = [self.state.ncoded_fragis[pli]; 64];
        }
        let mut huff_idxs = [0usize; 2];
        huff_idxs[0] = opb.read(4) as usize;
        huff_idxs[1] = opb.read(4) as usize;
        self.eob_runs[0][0] = 0;
        let mut eobs = self.dc_coeff_unpack(opb, huff_idxs, &mut ntoks_left);
        huff_idxs[0] = opb.read(4) as usize;
        huff_idxs[1] = opb.read(4) as usize;
        let mut zzi = 1;
        for hgi in 1..5 {
            huff_idxs[0] += 16;
            huff_idxs[1] += 16;
            while zzi < OC_HUFF_LIST_MAX[hgi] {
                eobs = self.ac_coeff_unpack(opb, zzi, huff_idxs, &mut ntoks_left, eobs);
                zzi += 1;
            }
        }
    }

    /// Returns true when there is nothing to post-process with.
    fn postprocess_init(&mut self) -> bool {
        // pp_level 0: disabled; free any memory used and return.
        if self.pp_level <= OC_PP_LEVEL_DISABLED {
            if self.dc_qis.is_some() {
                self.dc_qis = None;
                self.variances = None;
                self.pp_frame_data = None;
            }
            return true;
        }
        let state = &self.state;
        match &mut self.dc_qis {
            None => {
                // If we haven't been tracking DC quantization indices, there's no point in
                // starting now.
                if state.frame_type != OC_INTRA_FRAME {
                    return true;
                }
                match try_vec(state.nfrags as usize, state.qis[0]) {
                    Ok(dc_qis) => self.dc_qis = Some(dc_qis),
                    Err(_) => return true,
                }
            }
            Some(dc_qis) => {
                // Update the DC quantization index of each coded block.
                let ncoded_fragis = (state.ncoded_fragis[0]
                    + state.ncoded_fragis[1]
                    + state.ncoded_fragis[2]) as usize;
                let qi0 = state.qis[0];
                for &fragi in &state.coded_fragis[..ncoded_fragis] {
                    dc_qis[fragi as usize] = qi0;
                }
            }
        }
        // pp_level 1: Stop after updating DC quantization indices.
        if self.pp_level <= OC_PP_LEVEL_TRACKDCQI {
            if self.variances.is_some() {
                self.variances = None;
                self.pp_frame_data = None;
            }
            return true;
        }
        let frame_width = state.info.frame_width as i32;
        let frame_height = state.info.frame_height as i32;
        let y_sz = frame_width as usize * frame_height as usize;
        let c_w = frame_width >> i32::from(state.pixel_fmt & 1 == 0);
        let c_h = frame_height >> i32::from(state.pixel_fmt & 2 == 0);
        let c_sz = c_w as usize * c_h as usize;
        if self.variances.is_none() {
            // Allocate space for the chroma planes, even if we're not going to use them;
            // this simplifies allocation state management.
            let frame_sz = y_sz + (c_sz << 1);
            match (try_vec(frame_sz, 0u8), try_vec(state.nfrags as usize, 0i32)) {
                (Ok(pp_frame_data), Ok(variances)) => {
                    self.pp_frame_data = Some(pp_frame_data);
                    self.variances = Some(variances);
                }
                _ => return true,
            }
            // Force an update of the PP buffer pointers.
            self.pp_frame_state = 0;
        }
        // Update the PP buffer pointers if necessary.
        let chroma = self.pp_level >= OC_PP_LEVEL_DEBLOCKC;
        if self.pp_frame_state != 1 + i32::from(chroma) {
            if !chroma {
                // If chroma processing is disabled, just use the PP luma plane.
                let stride = -frame_width;
                self.pp_frame_buf[0] = ImgGeom {
                    width: frame_width,
                    height: frame_height,
                    stride,
                    data: (1 - frame_height) as isize * stride as isize,
                };
            } else {
                // Otherwise, set up pointers to all three PP planes.
                self.pp_frame_buf[0] = ImgGeom {
                    width: frame_width,
                    height: frame_height,
                    stride: frame_width,
                    data: 0,
                }
                .flip();
                self.pp_frame_buf[1] = ImgGeom {
                    width: c_w,
                    height: c_h,
                    stride: c_w,
                    data: y_sz as isize,
                }
                .flip();
                self.pp_frame_buf[2] = ImgGeom {
                    width: c_w,
                    height: c_h,
                    stride: c_w,
                    data: (y_sz + c_sz) as isize,
                }
                .flip();
                self.pp_frame_src[1] = PlaneBuf::Pp;
                self.pp_frame_src[2] = PlaneBuf::Pp;
            }
            self.pp_frame_src[0] = PlaneBuf::Pp;
            self.pp_frame_state = 1 + i32::from(chroma);
        }
        // If we're not processing chroma, copy the reference frame's chroma planes.
        if !chroma {
            let refi = state.ref_frame_idx[OC_FRAME_SELF] as usize;
            for pli in 1..3 {
                self.pp_frame_buf[pli] = state.ref_frame_bufs[pli];
                self.pp_frame_src[pli] = PlaneBuf::Ref(refi);
            }
        }
        false
    }

    /// Initialize the main decoding pipeline.
    fn pipeline_init(&mut self) -> Box<Pipeline> {
        let mut pipe = Box::new(Pipeline {
            bounding_values: [0; 256],
            // Initialize the token and extra bits indices for each plane and coefficient.
            ti: self.ti0,
            // Also copy over the initial the EOB run counts.
            eob_runs: self.eob_runs,
            coded_fragis: [0; 3],
            uncoded_fragis: [0; 3],
            ncoded_fragis: [0; 3],
            nuncoded_fragis: [0; 3],
            dequant: [[[0; 2]; 3]; 3],
            fragy0: [0; 3],
            fragy_end: [0; 3],
            // Set the previous DC predictor to 0 for all color planes and frame types.
            pred_last: [[0; 3]; 3],
            // If chroma is sub-sampled in the vertical direction, we have to decode two
            // super block rows of Y' for each super block row of Cb and Cr.
            mcu_nvfrags: 4 << i32::from(self.state.pixel_fmt & 2 == 0),
            loop_filter: false,
            pp_level: OC_PP_LEVEL_DISABLED,
        });
        // Set up per-plane pointers to the coded and uncoded fragments lists.
        let mut coded_fragis = 0isize;
        let mut uncoded_fragis = self.state.nfrags;
        for pli in 0..3 {
            pipe.coded_fragis[pli] = coded_fragis;
            pipe.uncoded_fragis[pli] = uncoded_fragis;
            let ncoded_fragis = self.state.ncoded_fragis[pli];
            coded_fragis += ncoded_fragis;
            uncoded_fragis += ncoded_fragis - self.state.fplanes[pli].nfrags;
        }
        // Set up condensed quantizer tables.
        for pli in 0..3 {
            for qii in 0..usize::from(self.state.nqis) {
                for qti in 0..2 {
                    pipe.dequant[pli][qii][qti] =
                        dequant_index(usize::from(self.state.qis[qii]), pli, qti);
                }
            }
        }
        // Initialize the bounding value array for the loop filter.
        pipe.loop_filter = self.state.loop_filter_init(&mut pipe.bounding_values);
        // Initialize any buffers needed for post-processing. We also save the current
        // post-processing level, to guard against the user changing it from a callback.
        if !self.postprocess_init() {
            pipe.pp_level = self.pp_level;
        } else {
            // If we don't have enough information to post-process, disable it, regardless
            // of the user-requested level.
            pipe.pp_level = OC_PP_LEVEL_DISABLED;
            self.pp_frame_buf = self.state.ref_frame_bufs;
            self.pp_frame_src =
                [PlaneBuf::Ref(self.state.ref_frame_idx[OC_FRAME_SELF] as usize); 3];
        }
        pipe
    }

    /// Undo the DC prediction in a single plane of an MCU (one or two super block
    /// rows). As a side effect, the number of coded and uncoded fragments in this
    /// plane of the MCU is also computed.
    fn dc_unpredict_mcu_plane(&mut self, pipe: &mut Pipeline, pli: usize) {
        // Compute the first and last fragment row of the current MCU for this plane.
        let fplane = self.state.fplanes[pli];
        let fragy0 = pipe.fragy0[pli];
        let fragy_end = pipe.fragy_end[pli];
        let nhfrags = fplane.nhfrags as usize;
        let pred_last = &mut pipe.pred_last[pli];
        let frags = &mut self.state.frags;
        let mut ncoded_fragis = 0isize;
        let mut fragi = fplane.froffset as usize + fragy0 as usize * nhfrags;
        let ref_of = |frags: &[crate::state::Fragment], fragi: usize| -> i32 {
            if frags[fragi].coded {
                OC_FRAME_FOR_MODE[usize::from(frags[fragi].mb_mode)] as i32
            } else {
                -1
            }
        };
        for fragy in fragy0..fragy_end {
            if fragy == 0 {
                // For the first row, all of the cases reduce to just using the previous
                // predictor for the same reference frame.
                for _ in 0..nhfrags {
                    if frags[fragi].coded {
                        let reference = OC_FRAME_FOR_MODE[usize::from(frags[fragi].mb_mode)];
                        let dc = (i32::from(frags[fragi].dc) + pred_last[reference]) as i16;
                        frags[fragi].dc = dc;
                        pred_last[reference] = i32::from(dc);
                        ncoded_fragis += 1;
                    }
                    fragi += 1;
                }
            } else {
                // The fragments of the row above.
                let up = |fragi: usize| fragi - nhfrags;
                let mut l_ref = -1;
                let mut ul_ref = -1;
                let mut u_ref = ref_of(frags, up(fragi));
                for fragx in 0..nhfrags {
                    let ur_ref = if fragx + 1 >= nhfrags {
                        -1
                    } else {
                        ref_of(frags, up(fragi) + 1)
                    };
                    if frags[fragi].coded {
                        let reference = OC_FRAME_FOR_MODE[usize::from(frags[fragi].mb_mode)] as i32;
                        let dc = |fragi: usize| i32::from(frags[fragi].dc);
                        // We break out a separate case based on which of our neighbors use
                        // the same reference frames.
                        let which = i32::from(l_ref == reference)
                            | i32::from(ul_ref == reference) << 1
                            | i32::from(u_ref == reference) << 2
                            | i32::from(ur_ref == reference) << 3;
                        let pred = match which {
                            1 | 3 => dc(fragi - 1),
                            2 => dc(up(fragi) - 1),
                            4 | 6 | 12 => dc(up(fragi)),
                            5 => (dc(fragi - 1) + dc(up(fragi))) / 2,
                            8 => dc(up(fragi) + 1),
                            9 | 11 | 13 => (75 * dc(fragi - 1) + 53 * dc(up(fragi) + 1)) / 128,
                            10 => (dc(up(fragi) - 1) + dc(up(fragi) + 1)) / 2,
                            14 => {
                                (3 * (dc(up(fragi) - 1) + dc(up(fragi) + 1)) + 10 * dc(up(fragi)))
                                    / 16
                            }
                            7 | 15 => {
                                let p0 = dc(fragi - 1);
                                let p1 = dc(up(fragi) - 1);
                                let p2 = dc(up(fragi));
                                let pred = (29 * (p0 + p2) - 26 * p1) / 32;
                                if (pred - p2).abs() > 128 {
                                    p2
                                } else if (pred - p0).abs() > 128 {
                                    p0
                                } else if (pred - p1).abs() > 128 {
                                    p1
                                } else {
                                    pred
                                }
                            }
                            _ => pred_last[reference as usize],
                        };
                        let value = (i32::from(frags[fragi].dc) + pred) as i16;
                        frags[fragi].dc = value;
                        pred_last[reference as usize] = i32::from(value);
                        ncoded_fragis += 1;
                        l_ref = reference;
                    } else {
                        l_ref = -1;
                    }
                    ul_ref = u_ref;
                    u_ref = ur_ref;
                    fragi += 1;
                }
            }
        }
        pipe.ncoded_fragis[pli] = ncoded_fragis;
        // Also save the number of uncoded fragments so we know how many to copy.
        pipe.nuncoded_fragis[pli] =
            (fragy_end - fragy0) as isize * nhfrags as isize - ncoded_fragis;
    }

    /// Reconstructs all coded fragments in a single MCU (one or two super block
    /// rows). This requires that each coded fragment have a proper macro block mode
    /// and motion vector (if not in INTRA mode), and have its DC value decoded,
    /// with the DC prediction process reversed, and the number of coded and uncoded
    /// fragments in this plane of the MCU be counted. The token lists for each
    /// color plane and coefficient should also be filled in, along with initial
    /// token offsets, extra bits offsets, and EOB run counts.
    fn frags_recon_mcu_plane(&mut self, frame: &mut [u8], pipe: &mut Pipeline, pli: usize) {
        let state = &self.state;
        let dct_tokens = &self.dct_tokens;
        let coded_fragis = pipe.coded_fragis[pli] as usize;
        let ncoded_fragis = pipe.ncoded_fragis[pli] as usize;
        let ti = &mut pipe.ti[pli];
        let eob_runs = &mut pipe.eob_runs[pli];
        let dc_quant = [
            state.dequant_tables[pipe.dequant[pli][0][0]][0],
            state.dequant_tables[pipe.dequant[pli][0][1]][0],
        ];
        for &fragi in &state.coded_fragis[coded_fragis..coded_fragis + ncoded_fragis] {
            let fragi = fragi as usize;
            let mut dct_coeffs = [0i16; 64];
            let qti = usize::from(state.frags[fragi].mb_mode != INTRA);
            let ac_quant =
                &state.dequant_tables[pipe.dequant[pli][usize::from(state.frags[fragi].qii)][qti]];
            // Decode the AC coefficients.
            let mut last_zzi = 0;
            let mut zzi = 0usize;
            while zzi < 64 {
                last_zzi = zzi;
                if eob_runs[zzi] != 0 {
                    eob_runs[zzi] -= 1;
                    break;
                }
                let mut lti = ti[zzi] as usize;
                let token = usize::from(dct_tokens[lti]);
                lti += 1;
                let mut cw = OC_DCT_CODE_WORD[token];
                // These parts could be done branchless, but the branches are fairly
                // predictable.
                if token_needs_more(token) {
                    cw += i32::from(dct_tokens[lti]) << token_eb_pos(token);
                    lti += 1;
                }
                let mut eob = ((cw >> OC_DCT_CW_EOB_SHIFT) & 0xFFF) as isize;
                if token == OC_DCT_TOKEN_FAT_EOB {
                    eob += isize::from(dct_tokens[lti]) << 8;
                    lti += 1;
                    if eob == 0 {
                        eob = OC_DCT_EOB_FINISH;
                    }
                }
                let rlen = ((cw >> OC_DCT_CW_RLEN_SHIFT) & 0xFF) as usize;
                cw ^= -(cw & (1 << OC_DCT_CW_FLIP_BIT));
                let coeff = cw >> OC_DCT_CW_MAG_SHIFT;
                eob_runs[zzi] = eob;
                ti[zzi] = lti as isize;
                zzi += rlen;
                // (The C library's zig-zag table sends an index past the end of the block,
                // which a corrupt stream can make, to a dumping ground.)
                if zzi < 64 {
                    dct_coeffs[usize::from(OC_FZIG_ZAG[zzi])] =
                        (coeff * i32::from(ac_quant[zzi])) as i16;
                }
                zzi += usize::from(eob == 0);
            }
            dct_coeffs[0] = state.frags[fragi].dc;
            state.frag_recon(
                frame,
                fragi,
                pli,
                &mut dct_coeffs,
                last_zzi as i32,
                dc_quant[qti],
            );
        }
        pipe.coded_fragis[pli] += ncoded_fragis as isize;
        // Right now the reconstructed MCU has only the coded blocks in it. Copy the
        // uncoded blocks from the previous reference frame.
        pipe.uncoded_fragis[pli] -= pipe.nuncoded_fragis[pli];
        let from = pipe.uncoded_fragis[pli] as usize;
        state.frag_copy_list(
            frame,
            &state.coded_fragis[from..from + pipe.nuncoded_fragis[pli] as usize],
            OC_FRAME_PREV,
            pli,
        );
    }

    /// The out-of-loop deblocking filter, on the fragment rows from `fragy0` up to
    /// `fragy_end` of a plane of the frame, into the post-processing buffer.
    fn deblock_frag_rows(&mut self, frame: &[u8], pli: usize, fragy0: i32, fragy_end: i32) {
        let dst_plane = self.pp_frame_buf[pli];
        let src_plane = self.state.ref_frame_bufs[pli];
        let fplane = self.state.fplanes[pli];
        let (Some(pp), Some(variances), Some(dc_qis)) = (
            self.pp_frame_data.as_mut(),
            self.variances.as_mut(),
            self.dc_qis.as_ref(),
        ) else {
            return;
        };
        let nhfrags = fplane.nhfrags as usize;
        let froffset = fplane.froffset as usize + fragy0 as usize * nhfrags;
        let mut variance = froffset;
        let mut dc_qi = froffset;
        let notstart = usize::from(fragy0 > 0);
        let notdone = usize::from(fragy_end < fplane.nvfrags);
        // We want to clear an extra row of variances, except at the end.
        let clear_from = variance + if notstart != 0 { nhfrags } else { 0 };
        let clear_rows = (fragy_end as usize + notdone) - fragy0 as usize - notstart;
        variances[clear_from..clear_from + clear_rows * nhfrags].fill(0);
        // Except for the first time, we want to point to the middle of the row.
        let mut y = (fragy0 << 3) + ((notstart as i32) << 2);
        let dst_ystride = dst_plane.stride as isize;
        let src_ystride = src_plane.stride as isize;
        let mut dst = dst_plane.data + y as isize * dst_ystride;
        let mut src = src_plane.data + y as isize * src_ystride;
        let width = dst_plane.width as usize;
        while y < 4 {
            pp[dst as usize..dst as usize + width]
                .copy_from_slice(&frame[src as usize..src as usize + width]);
            dst += dst_ystride;
            src += src_ystride;
            y += 1;
        }
        // We also want to skip the last row in the frame for this loop.
        let y_end = (fragy_end - i32::from(notdone == 0)) << 3;
        while y < y_end {
            let qstep = self.pp_dc_scale[usize::from(dc_qis[dc_qi])];
            let flimit = (qstep * 3) >> 2;
            filter_hedge(
                pp,
                dst,
                dst_ystride,
                frame,
                src - src_ystride,
                src_ystride,
                qstep,
                flimit,
                variances,
                variance,
                variance + nhfrags,
            );
            variance += 1;
            dc_qi += 1;
            let mut x = 8;
            while x < width {
                let qstep = self.pp_dc_scale[usize::from(dc_qis[dc_qi])];
                let flimit = (qstep * 3) >> 2;
                filter_hedge(
                    pp,
                    dst + x as isize,
                    dst_ystride,
                    frame,
                    src + x as isize - src_ystride,
                    src_ystride,
                    qstep,
                    flimit,
                    variances,
                    variance,
                    variance + nhfrags,
                );
                filter_vedge(
                    pp,
                    dst + x as isize - (dst_ystride << 2) - 4,
                    dst_ystride,
                    qstep,
                    flimit,
                    variances,
                    variance - 1,
                );
                variance += 1;
                dc_qi += 1;
                x += 8;
            }
            dst += dst_ystride << 3;
            src += src_ystride << 3;
            y += 8;
        }
        // And finally, handle the last row in the frame, if it's in the range.
        if notdone == 0 {
            let height = dst_plane.height;
            while y < height {
                pp[dst as usize..dst as usize + width]
                    .copy_from_slice(&frame[src as usize..src as usize + width]);
                dst += dst_ystride;
                src += src_ystride;
                y += 1;
            }
            // Filter the last row of vertical block edges.
            dc_qi += 1;
            let mut x = 8;
            while x < width {
                let qstep = self.pp_dc_scale[usize::from(dc_qis[dc_qi])];
                dc_qi += 1;
                let flimit = (qstep * 3) >> 2;
                filter_vedge(
                    pp,
                    dst + x as isize - (dst_ystride << 3) - 4,
                    dst_ystride,
                    qstep,
                    flimit,
                    variances,
                    variance,
                );
                variance += 1;
                x += 8;
            }
        }
    }

    /// The out-of-loop deringing filter, on the fragment rows from `fragy0` up to
    /// `fragy_end` of a plane of the post-processing buffer.
    fn dering_frag_rows(&mut self, pli: usize, fragy0: i32, fragy_end: i32) {
        let iplane = self.pp_frame_buf[pli];
        let fplane = self.state.fplanes[pli];
        let (Some(pp), Some(variances)) = (self.pp_frame_data.as_mut(), self.variances.as_ref())
        else {
            return;
        };
        let nhfrags = fplane.nhfrags as usize;
        let froffset = fplane.froffset as usize + fragy0 as usize * nhfrags;
        let mut variance = froffset;
        let mut frag = froffset;
        let strong = self.pp_level
            >= if pli != 0 {
                OC_PP_LEVEL_SDERINGC
            } else {
                OC_PP_LEVEL_SDERINGY
            };
        let sthresh = if pli != 0 {
            OC_DERING_THRESH4
        } else {
            OC_DERING_THRESH3
        };
        let mut y = fragy0 << 3;
        let ystride = iplane.stride as isize;
        let mut idata = iplane.data + y as isize * ystride;
        let y_end = fragy_end << 3;
        let width = iplane.width;
        let height = iplane.height;
        while y < y_end {
            let mut x = 0;
            while x < width {
                let qi = usize::from(self.state.qis[usize::from(self.state.frags[frag].qii)]);
                let var = variances[variance];
                let b = i32::from(x <= 0)
                    | i32::from(x + 8 >= width) << 1
                    | i32::from(y <= 0) << 2
                    | i32::from(y + 8 >= height) << 3;
                let dc_scale = self.pp_dc_scale[qi];
                let sharp_mod = self.pp_sharp_mod[qi];
                let at = idata + x as isize;
                if strong && var > sthresh {
                    dering_block(pp, at, ystride, b, dc_scale, sharp_mod, 1);
                    if pli != 0
                        || b & 1 == 0 && variances[variance - 1] > OC_DERING_THRESH4
                        || b & 2 == 0 && variances[variance + 1] > OC_DERING_THRESH4
                        || b & 4 == 0 && variances[variance - nhfrags] > OC_DERING_THRESH4
                        || b & 8 == 0 && variances[variance + nhfrags] > OC_DERING_THRESH4
                    {
                        dering_block(pp, at, ystride, b, dc_scale, sharp_mod, 1);
                        dering_block(pp, at, ystride, b, dc_scale, sharp_mod, 1);
                    }
                } else if var > OC_DERING_THRESH2 {
                    dering_block(pp, at, ystride, b, dc_scale, sharp_mod, 1);
                } else if var > OC_DERING_THRESH1 {
                    dering_block(pp, at, ystride, b, dc_scale, sharp_mod, 0);
                }
                frag += 1;
                variance += 1;
                x += 8;
            }
            idata += ystride << 3;
            y += 8;
        }
    }

    /// We're decoding an INTER frame, but have no initialized reference buffers
    /// (i.e., decoding did not start on a key frame). We initialize them to a solid
    /// gray here.
    fn init_dummy_frame(&mut self) {
        self.state.ref_frame_idx[OC_FRAME_GOLD] = 0;
        self.state.ref_frame_idx[OC_FRAME_PREV] = 0;
        self.state.ref_frame_idx[OC_FRAME_SELF] = 1;
        self.state.ref_frame_data[0].fill(0x80);
    }

    fn granpos_update(&mut self, granpos: Option<&mut i64>) {
        let state = &mut self.state;
        state.granpos = ((state.keyframe_num + i64::from(state.granpos_bias))
            << state.info.keyframe_granule_shift)
            + (state.curframe_num - state.keyframe_num);
        state.curframe_num += 1;
        if let Some(granpos) = granpos {
            *granpos = state.granpos;
        }
    }

    /// `th_decode_packetin`: gives the decoder the next video data packet. The
    /// packets must be given in order, without the three header packets.
    ///
    /// Returns 0 when the packet decoded to a new picture, which
    /// [`ycbcr_out`](Self::ycbcr_out) then has; [`TH_DUPFRAME`](crate::TH_DUPFRAME)
    /// for a packet with no bytes, a dropped frame: the picture is the one before
    /// again; and a negative value for a packet that is not a video data packet
    /// ([`TH_EBADPACKET`](crate::TH_EBADPACKET)) or that asks for something of a
    /// later version of the format ([`TH_EIMPL`](crate::TH_EIMPL)).
    ///
    /// `granpos` is given the granule position of the frame: see
    /// [`granule_frame`](Self::granule_frame) and
    /// [`granule_time`](Self::granule_time).
    pub fn packetin(&mut self, op: &Packet, granpos: Option<&mut i64>) -> i32 {
        // A completely empty packet indicates a dropped frame and is treated exactly
        // like an inter frame with no coded blocks. Only proceed if we have a non-empty
        // packet.
        if op.packet.is_empty() {
            if self.state.ref_frame_idx[OC_FRAME_GOLD] < 0
                || self.state.ref_frame_idx[OC_FRAME_PREV] < 0
            {
                // No reference frames yet!
                self.init_dummy_frame();
                let refi = self.state.ref_frame_idx[OC_FRAME_PREV];
                self.state.ref_frame_idx[OC_FRAME_SELF] = refi;
                self.pp_frame_buf = self.state.ref_frame_bufs;
                self.pp_frame_src = [PlaneBuf::Ref(refi as usize); 3];
            }
            // Just update the granule position and return.
            self.granpos_update(granpos);
            return TH_DUPFRAME;
        }
        let mut opb = PackBuf::new(op.packet);
        let ret = self.frame_header_unpack(&mut opb);
        if ret < 0 {
            return ret;
        }
        // Select a free buffer to use for the reconstructed version of this frame.
        let refi;
        if self.state.frame_type != OC_INTRA_FRAME
            && (self.state.ref_frame_idx[OC_FRAME_GOLD] < 0
                || self.state.ref_frame_idx[OC_FRAME_PREV] < 0)
        {
            // No reference frames yet!
            self.init_dummy_frame();
            refi = self.state.ref_frame_idx[OC_FRAME_SELF];
        } else {
            let mut free = 0;
            while free == self.state.ref_frame_idx[OC_FRAME_GOLD]
                || free == self.state.ref_frame_idx[OC_FRAME_PREV]
            {
                free += 1;
            }
            refi = free;
            self.state.ref_frame_idx[OC_FRAME_SELF] = refi;
        }
        if self.state.frame_type == OC_INTRA_FRAME {
            self.mark_all_intra();
            self.state.keyframe_num = self.state.curframe_num;
        } else {
            self.coded_flags_unpack(&mut opb);
            self.mb_modes_unpack(&mut opb);
            self.mv_unpack_and_frag_modes_fill(&mut opb);
        }
        self.block_qis_unpack(&mut opb);
        self.residual_tokens_unpack(&mut opb);
        // Update granule position. This must be done before the striped decode
        // callbacks so that the application knows what to do with the frame data.
        self.granpos_update(granpos);
        // All of the rest of the operations -- DC prediction reversal, reconstructing
        // coded fragments, copying uncoded fragments, loop filtering, extending
        // borders, and out-of-loop post-processing -- are pipelined. I.e., DC
        // prediction reversal, reconstruction, and uncoded fragment copying are done
        // for one or two super block rows, then loop filtering is run as far as it can,
        // then bordering copying, then post-processing. For 4:2:0 video a Minimum
        // Codable Unit or MCU contains two luma super block rows, and one chroma.
        // Otherwise, an MCU consists of one super block row from each plane. Inside
        // each MCU, we perform all of the steps on one color plane before moving on to
        // the next. After reconstruction, the additional filtering stages introduce a
        // delay since they need some pixels from the next fragment row. Thus the actual
        // number of decoded rows available is slightly smaller for the first MCU, and
        // slightly larger for the last.
        let mut pipe = self.pipeline_init();
        let refi = refi as usize;
        // The frame being decoded is taken out of the state while it is written, so
        // that the frames it is predicted from can be read beside it.
        let mut frame = std::mem::take(&mut self.state.ref_frame_data[refi]);
        let mut notstart = 0;
        let mut notdone = true;
        let mut stripe_fragy = 0;
        while notdone {
            let nvfrags = self.state.fplanes[0].nvfrags;
            let mut avail_fragy0 = nvfrags;
            let mut avail_fragy_end = nvfrags;
            notdone = stripe_fragy + pipe.mcu_nvfrags < avail_fragy_end;
            for pli in 0..3 {
                let fplane = self.state.fplanes[pli];
                // Compute the first and last fragment row of the current MCU for this plane.
                let frag_shift = i32::from(pli != 0 && self.state.pixel_fmt & 2 == 0);
                pipe.fragy0[pli] = stripe_fragy >> frag_shift;
                pipe.fragy_end[pli] = fplane
                    .nvfrags
                    .min(pipe.fragy0[pli] + (pipe.mcu_nvfrags >> frag_shift));
                self.dc_unpredict_mcu_plane(&mut pipe, pli);
                self.frags_recon_mcu_plane(&mut frame, &mut pipe, pli);
                let mut sdelay = 0;
                let mut edelay = 0;
                if pipe.loop_filter {
                    sdelay += notstart;
                    edelay += i32::from(notdone);
                    self.state.loop_filter_frag_rows(
                        &mut frame,
                        &pipe.bounding_values,
                        pli,
                        pipe.fragy0[pli] - sdelay,
                        pipe.fragy_end[pli] - edelay,
                    );
                }
                // To fill the borders, we have an additional two pixel delay, since a fragment
                // in the next row could filter its top edge, using two pixels from a fragment
                // in this row. But there's no reason to delay a full fragment between the two.
                self.state.borders_fill_rows(
                    &mut frame,
                    pli,
                    ((pipe.fragy0[pli] - sdelay) << 3) - (sdelay << 1),
                    ((pipe.fragy_end[pli] - edelay) << 3) - (edelay << 1),
                );
                // Out-of-loop post-processing.
                let pp_offset = 3 * i32::from(pli != 0);
                if pipe.pp_level >= OC_PP_LEVEL_DEBLOCKY + pp_offset {
                    // Perform de-blocking in one plane.
                    sdelay += notstart;
                    edelay += i32::from(notdone);
                    self.deblock_frag_rows(
                        &frame,
                        pli,
                        pipe.fragy0[pli] - sdelay,
                        pipe.fragy_end[pli] - edelay,
                    );
                    if pipe.pp_level >= OC_PP_LEVEL_DERINGY + pp_offset {
                        // Perform de-ringing in one plane.
                        sdelay += notstart;
                        edelay += i32::from(notdone);
                        self.dering_frag_rows(
                            pli,
                            pipe.fragy0[pli] - sdelay,
                            pipe.fragy_end[pli] - edelay,
                        );
                    }
                } else if pipe.loop_filter {
                    // If no post-processing is done, we still need to delay a row for the loop
                    // filter, thanks to the strange filtering order VP3 chose.
                    sdelay += notstart;
                    edelay += i32::from(notdone);
                }
                // Compute the intersection of the available rows in all planes. If chroma is
                // sub-sampled, the effect of each of its delays is doubled, but luma might
                // have more post-processing filters enabled than chroma, so we don't know up
                // front which one is the limiting factor.
                avail_fragy0 = avail_fragy0.min((pipe.fragy0[pli] - sdelay) << frag_shift);
                avail_fragy_end = avail_fragy_end.min((pipe.fragy_end[pli] - edelay) << frag_shift);
            }
            if let Some(mut callback) = self.stripe_cb.take() {
                // Make the callback, ensuring we flip the sense of the "start" and "end" of
                // the available region upside down.
                self.state.ref_frame_data[refi] = frame;
                callback(
                    &self.ycbcr_out(),
                    nvfrags - avail_fragy_end,
                    nvfrags - avail_fragy0,
                );
                frame = std::mem::take(&mut self.state.ref_frame_data[refi]);
                self.stripe_cb = Some(callback);
            }
            notstart = 1;
            stripe_fragy += pipe.mcu_nvfrags;
        }
        // Finish filling in the reference frame borders.
        for pli in 0..3 {
            self.state.borders_fill_caps(&mut frame, pli);
        }
        self.state.ref_frame_data[refi] = frame;
        // Update the reference frame indices.
        if self.state.frame_type == OC_INTRA_FRAME {
            // The new frame becomes both the previous and gold reference frames.
            self.state.ref_frame_idx[OC_FRAME_GOLD] = self.state.ref_frame_idx[OC_FRAME_SELF];
            self.state.ref_frame_idx[OC_FRAME_PREV] = self.state.ref_frame_idx[OC_FRAME_SELF];
        } else {
            // Otherwise, just replace the previous reference frame.
            self.state.ref_frame_idx[OC_FRAME_PREV] = self.state.ref_frame_idx[OC_FRAME_SELF];
        }
        0
    }

    /// `th_decode_ycbcr_out`: the picture of the last packet given: three planes,
    /// Y', Cb and Cr, each with its rows top to bottom. It is the whole encoded
    /// frame; the part meant to be shown is the one [`Info`] describes. Before any
    /// packet has been given, it is zeros.
    ///
    /// The picture is good until the next packet is given.
    pub fn ycbcr_out(&self) -> YCbCrBuffer<'_> {
        let plane = |pli: usize| {
            // oc_ycbcr_buffer_flip: the rows from the top, with a positive stride.
            let geom = self.pp_frame_buf[pli].flip();
            let buffer: &[u8] = match self.pp_frame_src[pli] {
                PlaneBuf::Ref(refi) => &self.state.ref_frame_data[refi],
                PlaneBuf::Pp => self.pp_frame_data.as_deref().unwrap_or(&[]),
            };
            let start = geom.data as usize;
            let len = (geom.height as usize - 1) * geom.stride as usize + geom.width as usize;
            ImgPlane {
                width: geom.width,
                height: geom.height,
                stride: geom.stride,
                data: &buffer[start..start + len],
            }
        };
        [plane(0), plane(1), plane(2)]
    }
}

/// Filter a horizontal block edge.
#[allow(clippy::too_many_arguments)]
fn filter_hedge(
    dst_buf: &mut [u8],
    dst: isize,
    dst_ystride: isize,
    src_buf: &[u8],
    src: isize,
    src_ystride: isize,
    qstep: i32,
    flimit: i32,
    variances: &mut [i32],
    variance0: usize,
    variance1: usize,
) {
    let mut r = [0i32; 10];
    for bx in 0..8isize {
        let mut cdst = dst + bx;
        let mut csrc = src + bx;
        for value in r.iter_mut() {
            *value = i32::from(src_buf[csrc as usize]);
            csrc += src_ystride;
        }
        let mut sum0 = 0;
        let mut sum1 = 0;
        for by in 0..4 {
            sum0 += (r[by + 1] - r[by]).abs();
            sum1 += (r[by + 5] - r[by + 6]).abs();
        }
        variances[variance0] += sum0.min(255);
        variances[variance1] += sum1.min(255);
        let mut put = |value: i32, last: bool| {
            dst_buf[cdst as usize] = value as u8;
            if !last {
                cdst += dst_ystride;
            }
        };
        if sum0 < flimit && sum1 < flimit && r[5] - r[4] < qstep && r[4] - r[5] < qstep {
            put((r[0] * 3 + r[1] * 2 + r[2] + r[3] + r[4] + 4) >> 3, false);
            put(
                (r[0] * 2 + r[1] + r[2] * 2 + r[3] + r[4] + r[5] + 4) >> 3,
                false,
            );
            for by in 0..4 {
                put(
                    (r[by]
                        + r[by + 1]
                        + r[by + 2]
                        + r[by + 3] * 2
                        + r[by + 4]
                        + r[by + 5]
                        + r[by + 6]
                        + 4)
                        >> 3,
                    false,
                );
            }
            put(
                (r[4] + r[5] + r[6] + r[7] * 2 + r[8] + r[9] * 2 + 4) >> 3,
                false,
            );
            put((r[5] + r[6] + r[7] + r[8] * 2 + r[9] * 3 + 4) >> 3, true);
        } else {
            for by in 1..=8 {
                put(r[by], by == 8);
            }
        }
    }
}

/// Filter a vertical block edge.
fn filter_vedge(
    dst_buf: &mut [u8],
    dst: isize,
    dst_ystride: isize,
    qstep: i32,
    flimit: i32,
    variances: &mut [i32],
    variance: usize,
) {
    let mut r = [0i32; 10];
    let mut cdst = dst;
    for _ in 0..8 {
        let at = (cdst - 1) as usize;
        for bx in 0..10 {
            r[bx] = i32::from(dst_buf[at + bx]);
        }
        let mut sum0 = 0;
        let mut sum1 = 0;
        for bx in 0..4 {
            sum0 += (r[bx + 1] - r[bx]).abs();
            sum1 += (r[bx + 5] - r[bx + 6]).abs();
        }
        variances[variance] += sum0.min(255);
        variances[variance + 1] += sum1.min(255);
        if sum0 < flimit && sum1 < flimit && r[5] - r[4] < qstep && r[4] - r[5] < qstep {
            let out = &mut dst_buf[cdst as usize..cdst as usize + 8];
            out[0] = ((r[0] * 3 + r[1] * 2 + r[2] + r[3] + r[4] + 4) >> 3) as u8;
            out[1] = ((r[0] * 2 + r[1] + r[2] * 2 + r[3] + r[4] + r[5] + 4) >> 3) as u8;
            for bx in 0..4 {
                out[2 + bx] = ((r[bx]
                    + r[bx + 1]
                    + r[bx + 2]
                    + r[bx + 3] * 2
                    + r[bx + 4]
                    + r[bx + 5]
                    + r[bx + 6]
                    + 4)
                    >> 3) as u8;
            }
            out[6] = ((r[4] + r[5] + r[6] + r[7] * 2 + r[8] + r[9] * 2 + 4) >> 3) as u8;
            out[7] = ((r[5] + r[6] + r[7] + r[8] * 2 + r[9] * 3 + 4) >> 3) as u8;
        }
        cdst += dst_ystride;
    }
}

const OC_DERING_THRESH1: i32 = 384;
const OC_DERING_THRESH2: i32 = 4 * OC_DERING_THRESH1;
const OC_DERING_THRESH3: i32 = 5 * OC_DERING_THRESH1;
const OC_DERING_THRESH4: i32 = 10 * OC_DERING_THRESH1;

/// Dering one block in place. `b` says which of its sides are at the picture's
/// edge (1 left, 2 right, 4 top, 8 bottom), where there is no neighbour to
/// weigh.
fn dering_block(
    buf: &mut [u8],
    idata: isize,
    ystride: isize,
    b: i32,
    dc_scale: i32,
    sharp_mod: i32,
    strong: usize,
) {
    const OC_MOD_MAX: [i32; 2] = [24, 32];
    const OC_MOD_SHIFT: [i32; 2] = [1, 0];
    let mut vmod = [0i32; 72];
    let mut hmod = [0i32; 72];
    let mod_hi = (3 * dc_scale).min(OC_MOD_MAX[strong]);
    let px = |buf: &[u8], at: isize| i32::from(buf[at as usize]);
    let weigh = |a: i32, b: i32| {
        let m = 32 + dc_scale - ((a - b).abs() << OC_MOD_SHIFT[strong]);
        if m < -64 {
            sharp_mod
        } else {
            m.min(mod_hi).max(0)
        }
    };
    let dst0 = idata;
    let mut src = dst0;
    let mut psrc = src - if b & 4 == 0 { ystride } else { 0 };
    for by in 0..9 {
        for bx in 0..8 {
            vmod[(by << 3) + bx] = weigh(px(buf, src + bx as isize), px(buf, psrc + bx as isize));
        }
        psrc = src;
        if b & 8 == 0 || by < 7 {
            src += ystride;
        }
    }
    let mut nsrc = dst0;
    let mut psrc = dst0 - isize::from(b & 1 == 0);
    for bx in 0..9 {
        let mut src = nsrc;
        for by in 0..8 {
            hmod[(bx << 3) + by] = weigh(px(buf, src), px(buf, psrc));
            psrc += ystride;
            src += ystride;
        }
        psrc = nsrc;
        if b & 2 == 0 || bx < 7 {
            nsrc += 1;
        }
    }
    let mut dst = dst0;
    let mut src = dst0;
    let mut psrc = src - if b & 4 == 0 { ystride } else { 0 };
    let mut nsrc = src + ystride;
    for by in 0..8usize {
        let mut a = 128;
        let mut bb = 64;
        let mut w = hmod[by];
        a -= w;
        bb += w * px(buf, src - isize::from(b & 1 == 0));
        w = vmod[by << 3];
        a -= w;
        bb += w * px(buf, psrc);
        w = vmod[(by + 1) << 3];
        a -= w;
        bb += w * px(buf, nsrc);
        w = hmod[(1 << 3) + by];
        a -= w;
        bb += w * px(buf, src + 1);
        let value = clamp255((a * px(buf, src) + bb) >> 7);
        buf[dst as usize] = value;
        for bx in 1..7usize {
            let x = bx as isize;
            a = 128;
            bb = 64;
            w = hmod[(bx << 3) + by];
            a -= w;
            bb += w * px(buf, src + x - 1);
            w = vmod[(by << 3) + bx];
            a -= w;
            bb += w * px(buf, psrc + x);
            w = vmod[((by + 1) << 3) + bx];
            a -= w;
            bb += w * px(buf, nsrc + x);
            w = hmod[((bx + 1) << 3) + by];
            a -= w;
            bb += w * px(buf, src + x + 1);
            let value = clamp255((a * px(buf, src + x) + bb) >> 7);
            buf[(dst + x) as usize] = value;
        }
        a = 128;
        bb = 64;
        w = hmod[(7 << 3) + by];
        a -= w;
        bb += w * px(buf, src + 6);
        w = vmod[(by << 3) + 7];
        a -= w;
        bb += w * px(buf, psrc + 7);
        w = vmod[((by + 1) << 3) + 7];
        a -= w;
        bb += w * px(buf, nsrc + 7);
        w = hmod[(8 << 3) + by];
        a -= w;
        bb += w * px(buf, src + 7 + isize::from(b & 2 == 0));
        let value = clamp255((a * px(buf, src + 7) + bb) >> 7);
        buf[(dst + 7) as usize] = value;
        dst += ystride;
        psrc = src;
        src = nsrc;
        if b & 8 == 0 || by < 6 {
            nsrc += ystride;
        }
    }
}
