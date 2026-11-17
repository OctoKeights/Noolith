//! The quantisation parameters of the setup header and the tables made from
//! them: the port of libtheora's `dequant.c` and `quant.c`.

use crate::bitpack::PackBuf;
use crate::internal::{oc_ilog, OC_FZIG_ZAG};
use crate::TH_EBADHEADER;

/// A set of quantisation matrices over a range of quality indices
/// (`th_quant_ranges`): `nranges` ranges whose sizes sum to 63, with `nranges +
/// 1` base matrices; matrices `i` and `i + 1` are the endpoints of range `i`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuantRanges {
    pub nranges: i32,
    pub sizes: Vec<i32>,
    pub base_matrices: Vec<[u8; 64]>,
}

/// A complete set of quantisation parameters (`th_quant_info`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuantInfo {
    /// The DC scaling factors.
    pub dc_scale: [u16; 64],
    /// The AC scaling factors.
    pub ac_scale: [u16; 64],
    /// The loop filter limit values.
    pub loop_filter_limits: [u8; 64],
    /// The sets of quantisation matrices: `[qti][pli]`, intra then inter, for Y',
    /// Cb, Cr.
    pub qi_ranges: [[QuantRanges; 3]; 2],
}

impl Default for QuantInfo {
    fn default() -> Self {
        Self {
            dc_scale: [0; 64],
            ac_scale: [0; 64],
            loop_filter_limits: [0; 64],
            qi_ranges: Default::default(),
        }
    }
}

/// `oc_quant_params_unpack`.
pub(crate) fn quant_params_unpack(opb: &mut PackBuf) -> Result<QuantInfo, i32> {
    let mut qinfo = QuantInfo::default();
    let mut sizes = [0i32; 64];
    let mut indices = [0i32; 64];
    let nbits = opb.read(3) as i32;
    for qi in 0..64 {
        qinfo.loop_filter_limits[qi] = opb.read(nbits) as u8;
    }
    let nbits = opb.read(4) as i32 + 1;
    for qi in 0..64 {
        qinfo.ac_scale[qi] = opb.read(nbits) as u16;
    }
    let nbits = opb.read(4) as i32 + 1;
    for qi in 0..64 {
        qinfo.dc_scale[qi] = opb.read(nbits) as u16;
    }
    let nbase_mats = opb.read(9) as i32 + 1;
    let mut base_mats = vec![[0u8; 64]; nbase_mats as usize];
    for mat in base_mats.iter_mut() {
        for value in mat.iter_mut() {
            *value = opb.read(8) as u8;
        }
    }
    let nbits = oc_ilog((nbase_mats - 1) as u32);
    for i in 0..6 {
        let qti = i / 3;
        let pli = i % 3;
        if i > 0 {
            let val = opb.read1();
            if val == 0 {
                let (qtj, plj);
                if qti > 0 {
                    let val = opb.read1();
                    if val != 0 {
                        qtj = qti - 1;
                        plj = pli;
                    } else {
                        qtj = (i - 1) / 3;
                        plj = (i - 1) % 3;
                    }
                } else {
                    qtj = (i - 1) / 3;
                    plj = (i - 1) % 3;
                }
                qinfo.qi_ranges[qti][pli] = qinfo.qi_ranges[qtj][plj].clone();
                continue;
            }
        }
        indices[0] = opb.read(nbits) as i32;
        let mut qi = 0;
        let mut qri = 0usize;
        while qi < 63 {
            let val = opb.read(oc_ilog((62 - qi) as u32)) as i32;
            sizes[qri] = val + 1;
            qi += val + 1;
            qri += 1;
            indices[qri] = opb.read(nbits) as i32;
        }
        if qi > 63 {
            return Err(TH_EBADHEADER);
        }
        let mut qrbms = vec![[0u8; 64]; qri + 1];
        let mut at = qri;
        loop {
            let bmi = indices[at];
            if bmi >= nbase_mats {
                return Err(TH_EBADHEADER);
            }
            qrbms[at] = base_mats[bmi as usize];
            if at == 0 {
                break;
            }
            at -= 1;
        }
        qinfo.qi_ranges[qti][pli] = QuantRanges {
            nranges: qri as i32,
            sizes: sizes[..qri].to_vec(),
            base_matrices: qrbms,
        };
    }
    Ok(qinfo)
}

const OC_DC_QUANT_MIN: [u32; 2] = [4 << 2, 8 << 2];
const OC_AC_QUANT_MIN: [u32; 2] = [2 << 2, 4 << 2];
/// Maximum scaled quantizer value.
const OC_QUANT_MAX: u32 = 1024 << 2;

/// Where the table for a quality index, a plane and a coding type lies in the
/// dequantisation tables: the C library's `dequant_tables[qi][pli][qti]`.
#[inline]
pub(crate) fn dequant_index(qi: usize, pli: usize, qti: usize) -> usize {
    (qi * 3 + pli) * 2 + qti
}

/// `oc_dequant_tables_init`: the dequantisation tables, stored in zig-zag
/// order, from a set of quantizer info; and the DC scales post-processing goes
/// by.
pub(crate) fn dequant_tables_init(
    dequant: &mut [[u16; 64]],
    pp_dc_scale: &mut [i32; 64],
    qinfo: &QuantInfo,
) {
    // Coding mode: intra or inter.
    for qti in 0..2 {
        // Y', C_b, C_r.
        for pli in 0..3 {
            let ranges = &qinfo.qi_ranges[qti][pli];
            // Quality index.
            let mut qi: i32 = 0;
            // Range iterator.
            for qri in 0..=ranges.nranges as usize {
                let mut base = ranges.base_matrices[qri];
                let qi_start = qi;
                let qi_end = if qri as i32 == ranges.nranges {
                    qi + 1
                } else {
                    qi + ranges.sizes[qri]
                };
                // Iterate over quality indices in this range.
                loop {
                    let table = &mut dequant[dequant_index(qi as usize, pli, qti)];
                    let qfac = u32::from(qinfo.dc_scale[qi as usize]) * u32::from(base[0]);
                    // For postprocessing, not dequantization.
                    pp_dc_scale[qi as usize] = (qfac / 160) as i32;
                    // Scale DC the coefficient from the proper table.
                    let q = (qfac / 100) << 2;
                    table[0] = q.min(OC_QUANT_MAX).max(OC_DC_QUANT_MIN[qti]) as u16;
                    // Now scale AC coefficients from the proper table.
                    for zzi in 1..64 {
                        let q = (u32::from(qinfo.ac_scale[qi as usize])
                            * u32::from(base[usize::from(OC_FZIG_ZAG[zzi])])
                            / 100)
                            << 2;
                        table[zzi] = q.min(OC_QUANT_MAX).max(OC_AC_QUANT_MIN[qti]) as u16;
                    }
                    // (The C library points duplicate tables at one copy here, for the
                    // cache's sake; the values are the same.)
                    qi += 1;
                    if qi >= qi_end {
                        break;
                    }
                    // Interpolate the next base matrix.
                    let size = ranges.sizes[qri];
                    for ci in 0..64 {
                        base[ci] = ((2
                            * ((qi_end - qi) * i32::from(ranges.base_matrices[qri][ci])
                                + (qi - qi_start) * i32::from(ranges.base_matrices[qri + 1][ci]))
                            + size)
                            / (2 * size)) as u8;
                    }
                }
            }
        }
    }
}
