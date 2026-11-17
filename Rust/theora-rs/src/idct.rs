//! The inverse DCT: the port of libtheora's `idct.c`.

// cos(n*pi/16) (resp. sin(m*pi/16)) scaled by 65536.
const OC_C1S7: i32 = 64277;
const OC_C2S6: i32 = 60547;
const OC_C3S5: i32 = 54491;
const OC_C4S4: i32 = 46341;
const OC_C5S3: i32 = 36410;
const OC_C6S2: i32 = 25080;
const OC_C7S1: i32 = 12785;

/// Stage 4 of every variant: the butterflies that place the eight outputs, one
/// in every 8th entry of `y` (a column of an 8x8 block).
#[inline(always)]
fn place(y: &mut [i16; 64], at: usize, t: &[i32; 8]) {
    y[at] = (t[0] + t[7]) as i16;
    y[at + 8] = (t[1] + t[6]) as i16;
    y[at + 16] = (t[2] + t[5]) as i16;
    y[at + 24] = (t[3] + t[4]) as i16;
    y[at + 32] = (t[3] - t[4]) as i16;
    y[at + 40] = (t[2] - t[5]) as i16;
    y[at + 48] = (t[1] - t[6]) as i16;
    y[at + 56] = (t[0] - t[7]) as i16;
}

/// Performs an inverse 8 point Type-II DCT transform. The output is scaled by a
/// factor of 2 relative to the orthonormal version of the transform. `x` is a
/// row of 8 coefficients; the result goes into column `at` of `y`.
#[inline(always)]
fn idct8(y: &mut [i16; 64], at: usize, x: &[i16]) {
    let x = |i: usize| i32::from(x[i]);
    let mut t = [0i32; 8];
    // Stage 1:
    // 0-1 butterfly.
    t[0] = (OC_C4S4 * i32::from((x(0) + x(4)) as i16)) >> 16;
    t[1] = (OC_C4S4 * i32::from((x(0) - x(4)) as i16)) >> 16;
    // 2-3 rotation by 6pi/16.
    t[2] = ((OC_C6S2 * x(2)) >> 16) - ((OC_C2S6 * x(6)) >> 16);
    t[3] = ((OC_C2S6 * x(2)) >> 16) + ((OC_C6S2 * x(6)) >> 16);
    // 4-7 rotation by 7pi/16.
    t[4] = ((OC_C7S1 * x(1)) >> 16) - ((OC_C1S7 * x(7)) >> 16);
    // 5-6 rotation by 3pi/16.
    t[5] = ((OC_C3S5 * x(5)) >> 16) - ((OC_C5S3 * x(3)) >> 16);
    t[6] = ((OC_C5S3 * x(5)) >> 16) + ((OC_C3S5 * x(3)) >> 16);
    t[7] = ((OC_C1S7 * x(1)) >> 16) + ((OC_C7S1 * x(7)) >> 16);
    // Stage 2:
    // 4-5 butterfly.
    let r = t[4] + t[5];
    t[5] = (OC_C4S4 * i32::from((t[4] - t[5]) as i16)) >> 16;
    t[4] = r;
    // 7-6 butterfly.
    let r = t[7] + t[6];
    t[6] = (OC_C4S4 * i32::from((t[7] - t[6]) as i16)) >> 16;
    t[7] = r;
    // Stage 3:
    // 0-3 butterfly.
    let r = t[0] + t[3];
    t[3] = t[0] - t[3];
    t[0] = r;
    // 1-2 butterfly.
    let r = t[1] + t[2];
    t[2] = t[1] - t[2];
    t[1] = r;
    // 6-5 butterfly.
    let r = t[6] + t[5];
    t[5] = t[6] - t[5];
    t[6] = r;
    // Stage 4:
    place(y, at, &t);
}

/// [`idct8`] where only the first 4 entries of `x` are used; the other 4 are
/// assumed to be 0.
#[inline(always)]
fn idct8_4(y: &mut [i16; 64], at: usize, x: &[i16]) {
    let x = |i: usize| i32::from(x[i]);
    let mut t = [0i32; 8];
    // Stage 1:
    t[0] = (OC_C4S4 * x(0)) >> 16;
    t[2] = (OC_C6S2 * x(2)) >> 16;
    t[3] = (OC_C2S6 * x(2)) >> 16;
    t[4] = (OC_C7S1 * x(1)) >> 16;
    t[5] = -((OC_C5S3 * x(3)) >> 16);
    t[6] = (OC_C3S5 * x(3)) >> 16;
    t[7] = (OC_C1S7 * x(1)) >> 16;
    // Stage 2:
    let r = t[4] + t[5];
    t[5] = (OC_C4S4 * i32::from((t[4] - t[5]) as i16)) >> 16;
    t[4] = r;
    let r = t[7] + t[6];
    t[6] = (OC_C4S4 * i32::from((t[7] - t[6]) as i16)) >> 16;
    t[7] = r;
    // Stage 3:
    t[1] = t[0] + t[2];
    t[2] = t[0] - t[2];
    let r = t[0] + t[3];
    t[3] = t[0] - t[3];
    t[0] = r;
    let r = t[6] + t[5];
    t[5] = t[6] - t[5];
    t[6] = r;
    // Stage 4:
    place(y, at, &t);
}

/// [`idct8`] where only the first 3 entries of `x` are used; the other 5 are
/// assumed to be 0.
#[inline(always)]
fn idct8_3(y: &mut [i16; 64], at: usize, x: &[i16]) {
    let x = |i: usize| i32::from(x[i]);
    let mut t = [0i32; 8];
    // Stage 1:
    t[0] = (OC_C4S4 * x(0)) >> 16;
    t[2] = (OC_C6S2 * x(2)) >> 16;
    t[3] = (OC_C2S6 * x(2)) >> 16;
    t[4] = (OC_C7S1 * x(1)) >> 16;
    t[7] = (OC_C1S7 * x(1)) >> 16;
    // Stage 2:
    t[5] = (OC_C4S4 * t[4]) >> 16;
    t[6] = (OC_C4S4 * t[7]) >> 16;
    // Stage 3:
    t[1] = t[0] + t[2];
    t[2] = t[0] - t[2];
    let r = t[0] + t[3];
    t[3] = t[0] - t[3];
    t[0] = r;
    let r = t[6] + t[5];
    t[5] = t[6] - t[5];
    t[6] = r;
    // Stage 4:
    place(y, at, &t);
}

/// [`idct8`] where only the first 2 entries of `x` are used; the other 6 are
/// assumed to be 0.
#[inline(always)]
fn idct8_2(y: &mut [i16; 64], at: usize, x: &[i16]) {
    let x = |i: usize| i32::from(x[i]);
    let mut t = [0i32; 8];
    // Stage 1:
    t[0] = (OC_C4S4 * x(0)) >> 16;
    t[4] = (OC_C7S1 * x(1)) >> 16;
    t[7] = (OC_C1S7 * x(1)) >> 16;
    // Stage 2:
    t[5] = (OC_C4S4 * t[4]) >> 16;
    t[6] = (OC_C4S4 * t[7]) >> 16;
    // Stage 3:
    let r = t[6] + t[5];
    t[5] = t[6] - t[5];
    t[6] = r;
    // Stage 4: (here every output is the first term with one of the others)
    t[1] = t[0];
    t[2] = t[0];
    t[3] = t[0];
    place(y, at, &t);
}

/// [`idct8`] where only the first entry of `x` is used; the other 7 are assumed
/// to be 0.
#[inline(always)]
fn idct8_1(y: &mut [i16; 64], at: usize, x: &[i16]) {
    let v = ((OC_C4S4 * i32::from(x[0])) >> 16) as i16;
    for row in 0..8 {
        y[at + row * 8] = v;
    }
}

/// Adjust for the scale factor.
#[inline(always)]
fn scale(y: &mut [i16; 64]) {
    for v in y.iter_mut() {
        *v = ((i32::from(*v) + 8) >> 4) as i16;
    }
}

/// Performs an inverse 8x8 Type-II DCT transform, where all coefficients but
/// the first 3 in zig-zag scan order are assumed to be 0.
fn idct8x8_3(y: &mut [i16; 64]) {
    let mut w = [0i16; 64];
    // Transform rows of x into columns of w.
    idct8_2(&mut w, 0, &y[0..]);
    idct8_1(&mut w, 1, &y[8..]);
    // Transform rows of w into columns of y.
    for i in 0..8 {
        idct8_2(y, i, &w[i * 8..]);
    }
    scale(y);
}

/// Performs an inverse 8x8 Type-II DCT transform, where all coefficients but
/// the first 10 in zig-zag scan order are assumed to be 0.
fn idct8x8_10(y: &mut [i16; 64]) {
    let mut w = [0i16; 64];
    // Transform rows of x into columns of w.
    idct8_4(&mut w, 0, &y[0..]);
    idct8_3(&mut w, 1, &y[8..]);
    idct8_2(&mut w, 2, &y[16..]);
    idct8_1(&mut w, 3, &y[24..]);
    // Transform rows of w into columns of y.
    for i in 0..8 {
        idct8_4(y, i, &w[i * 8..]);
    }
    scale(y);
}

/// Performs an inverse 8x8 Type-II DCT transform.
fn idct8x8_slow(y: &mut [i16; 64]) {
    let mut w = [0i16; 64];
    // Transform rows of x into columns of w.
    for i in 0..8 {
        idct8(&mut w, i, &y[i * 8..i * 8 + 8]);
    }
    // Transform rows of w into columns of y.
    for i in 0..8 {
        idct8(y, i, &w[i * 8..i * 8 + 8]);
    }
    scale(y);
}

/// `oc_idct8x8_c`: performs an inverse 8x8 Type-II DCT transform in place. The
/// input is assumed to be scaled by a factor of 4 relative to the orthonormal
/// version of the transform.
///
/// `last_zzi` is subtly different from an actual count of the number of
/// coefficients decoded for this block: it holds the zig-zag index before the
/// final token in the block was decoded. In most cases this is an EOB token,
/// and so this is the same as the coefficient count; where the block ends with
/// a long zero run instead, it lets a smaller transform be used.
pub(crate) fn idct8x8(y: &mut [i16; 64], last_zzi: i32) {
    if last_zzi < 3 {
        idct8x8_3(y);
    } else if last_zzi < 10 {
        idct8x8_10(y);
    } else {
        idct8x8_slow(y);
    }
}
