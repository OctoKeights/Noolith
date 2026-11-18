//! The codecs X-Ray's archives use. The port of `Crc32.cpp`, `Lzo1x.cpp`,
//! `LzHuf.cpp` and `TrivialEncryptor.cpp` (OpenXRay `xrCore/crc32.cpp`,
//! `LzHuf.cpp`, `Crypto/trivial_encryptor.cpp` and `Math/Random32.hpp`).

/// Standard CRC-32 (the same as zlib's), as stored in archive file tables.
pub fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
                k += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc = (crc >> 8) ^ TABLE[((crc ^ byte as u32) & 0xFF) as usize];
    }
    crc ^ 0xFFFF_FFFF
}

/// Where LZO1X's state machine is (the C++'s labels), and its end.
enum LzoState {
    Loop,
    FirstLiteralRun,
    Match,
    MatchDone,
    MatchNext,
    End,
}

/// LZO1X's decoder: the input, where it is in it, the last length read, and the
/// output so far.
struct LzoDecoder<'a> {
    input: &'a [u8],
    ip: usize,
    t: usize,
    out: Vec<u8>,
    expected: usize,
}

impl LzoDecoder<'_> {
    /// Fails unless `n` more bytes of input are left.
    fn need(&self, n: usize) -> Option<()> {
        (self.ip + n <= self.input.len()).then_some(())
    }

    fn copy_literals(&mut self, n: usize) -> Option<()> {
        self.need(n)?;
        (self.out.len() + n <= self.expected).then_some(())?;
        self.out
            .extend_from_slice(&self.input[self.ip..self.ip + n]);
        self.ip += n;
        Some(())
    }

    fn copy_match(&mut self, from: usize, n: usize) -> Option<()> {
        (from < self.out.len() && self.out.len() + n <= self.expected).then_some(())?;
        // Byte by byte: the source may overlap the destination.
        for i in 0..n {
            let byte = self.out[from + i];
            self.out.push(byte);
        }
        Some(())
    }

    /// Returns `out.len() - distance`, failing on a look-behind past the start.
    fn behind(&self, distance: usize) -> Option<usize> {
        self.out.len().checked_sub(distance)
    }

    /// Adds a length written as zero bytes (255 each) and a last one.
    fn read_long_length(&mut self, base: usize) -> Option<()> {
        loop {
            self.need(1)?;
            if self.input[self.ip] != 0 {
                break;
            }
            self.t += 255;
            self.ip += 1;
        }
        self.t += base + self.input[self.ip] as usize;
        self.ip += 1;
        Some(())
    }

    fn byte(&self, at: usize) -> usize {
        self.input[at] as usize
    }

    /// Reads the next byte into `t`.
    fn read_t(&mut self) -> Option<()> {
        self.need(1)?;
        self.t = self.byte(self.ip);
        self.ip += 1;
        Some(())
    }

    /// The stream's start: a first byte over 17 is a literal run of its own.
    fn start(&mut self) -> Option<LzoState> {
        self.need(1)?;
        if self.input[self.ip] <= 17 {
            return Some(LzoState::Loop);
        }
        self.t = self.input[self.ip] as usize - 17;
        self.ip += 1;
        if self.t < 4 {
            return Some(LzoState::MatchNext);
        }
        self.copy_literals(self.t)?;
        Some(LzoState::FirstLiteralRun)
    }

    /// `loop`: a literal run, or a match.
    fn literal_run(&mut self) -> Option<LzoState> {
        self.read_t()?;
        if self.t >= 16 {
            return Some(LzoState::Match);
        }
        if self.t == 0 {
            self.read_long_length(15)?;
        }
        self.copy_literals(self.t + 3)?;
        Some(LzoState::FirstLiteralRun)
    }

    /// `first_literal_run`: after a literal run, a match, or three bytes from
    /// just over 2 KiB back.
    fn after_literal_run(&mut self) -> Option<LzoState> {
        self.read_t()?;
        if self.t >= 16 {
            return Some(LzoState::Match);
        }
        self.need(1)?;
        let position = self.behind(1 + 0x0800 + (self.t >> 2) + (self.byte(self.ip) << 2))?;
        self.ip += 1;
        self.copy_match(position, 3)?;
        Some(LzoState::MatchDone)
    }

    /// `match`: a match of one of the four kinds the length's top bits name, or
    /// the end of the stream.
    fn copy_next_match(&mut self) -> Option<LzoState> {
        let position;
        if self.t >= 64 {
            self.need(1)?;
            position = self.behind(1 + ((self.t >> 2) & 7) + (self.byte(self.ip) << 3))?;
            self.ip += 1;
            self.t = (self.t >> 5) - 1;
        } else if self.t >= 32 {
            self.t &= 31;
            if self.t == 0 {
                self.read_long_length(31)?;
            }
            self.need(2)?;
            position =
                self.behind(1 + ((self.byte(self.ip) >> 2) + (self.byte(self.ip + 1) << 6)))?;
            self.ip += 2;
        } else if self.t >= 16 {
            let mut distance = (self.t & 8) << 11;
            self.t &= 7;
            if self.t == 0 {
                self.read_long_length(7)?;
            }
            self.need(2)?;
            distance += (self.byte(self.ip) >> 2) + (self.byte(self.ip + 1) << 6);
            self.ip += 2;
            if distance == 0 {
                return Some(LzoState::End);
            }
            position = self.behind(distance + 0x4000)?;
        } else {
            self.need(1)?;
            let position = self.behind(1 + (self.t >> 2) + (self.byte(self.ip) << 2))?;
            self.ip += 1;
            self.copy_match(position, 2)?;
            return Some(LzoState::MatchDone);
        }
        self.copy_match(position, self.t + 2)?;
        Some(LzoState::MatchDone)
    }

    /// `match_done`: the last match's low bits say how many literals follow.
    fn match_done(&mut self) -> LzoState {
        self.t = self.byte(self.ip - 2) & 3;
        if self.t == 0 {
            LzoState::Loop
        } else {
            LzoState::MatchNext
        }
    }

    /// `match_next`: those literals, and the next match.
    fn match_next(&mut self) -> Option<LzoState> {
        self.copy_literals(self.t)?;
        self.read_t()?;
        Some(LzoState::Match)
    }
}

/// LZO1X, used for the files inside archives: a bounds-checked decompressor
/// written from the stream format (what X-Ray's `rtc_decompress` reads), with
/// no code from the LZO library.
///
/// Returns `None` if the stream is corrupt or doesn't produce exactly
/// `expected_size` bytes.
pub fn lzo1x_decompress(input: &[u8], expected_size: usize) -> Option<Vec<u8>> {
    let mut d = LzoDecoder {
        input,
        ip: 0,
        t: 0,
        out: Vec::with_capacity(expected_size),
        expected: expected_size,
    };
    let mut state = d.start()?;
    loop {
        state = match state {
            LzoState::Loop => d.literal_run()?,
            LzoState::FirstLiteralRun => d.after_literal_run()?,
            LzoState::Match => d.copy_next_match()?,
            LzoState::MatchDone => d.match_done(),
            LzoState::MatchNext => d.match_next()?,
            LzoState::End => return (d.out.len() == expected_size).then_some(d.out),
        };
    }
}

// LZHuf (LZSS with adaptive Huffman coding; LZHUF.C by Haruyasu Yoshizaki,
// 1988), used for archive file tables.
const N: usize = 4096; // ring buffer size
const F: usize = 60; // look-ahead size
const THRESHOLD: usize = 2;
const N_CHAR: usize = 256 - THRESHOLD + F;
const T: usize = N_CHAR * 2 - 1; // Huffman table size
const R: usize = T - 1; // root position
const MAX_FREQ: u32 = 0x4000;

#[rustfmt::skip]
const D_CODE: [u8; 256] = [
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01,
    0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02,
    0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03,
    0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05,
    0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07,
    0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x09, 0x09, 0x09, 0x09, 0x09, 0x09, 0x09, 0x09,
    0x0A, 0x0A, 0x0A, 0x0A, 0x0A, 0x0A, 0x0A, 0x0A, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B,
    0x0C, 0x0C, 0x0C, 0x0C, 0x0D, 0x0D, 0x0D, 0x0D, 0x0E, 0x0E, 0x0E, 0x0E, 0x0F, 0x0F, 0x0F, 0x0F,
    0x10, 0x10, 0x10, 0x10, 0x11, 0x11, 0x11, 0x11, 0x12, 0x12, 0x12, 0x12, 0x13, 0x13, 0x13, 0x13,
    0x14, 0x14, 0x14, 0x14, 0x15, 0x15, 0x15, 0x15, 0x16, 0x16, 0x16, 0x16, 0x17, 0x17, 0x17, 0x17,
    0x18, 0x18, 0x19, 0x19, 0x1A, 0x1A, 0x1B, 0x1B, 0x1C, 0x1C, 0x1D, 0x1D, 0x1E, 0x1E, 0x1F, 0x1F,
    0x20, 0x20, 0x21, 0x21, 0x22, 0x22, 0x23, 0x23, 0x24, 0x24, 0x25, 0x25, 0x26, 0x26, 0x27, 0x27,
    0x28, 0x28, 0x29, 0x29, 0x2A, 0x2A, 0x2B, 0x2B, 0x2C, 0x2C, 0x2D, 0x2D, 0x2E, 0x2E, 0x2F, 0x2F,
    0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F,
];

#[rustfmt::skip]
const D_LEN: [u8; 256] = [
    0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03,
    0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03,
    0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04,
    0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04,
    0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04,
    0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05,
    0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05,
    0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05,
    0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05,
    0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06,
    0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06,
    0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06,
    0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07,
    0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07,
    0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07,
    0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08,
];

struct LzHufDecoder<'a> {
    input: &'a [u8],
    at: usize,
    bit_buf: u32,
    bit_len: i32,
    freq: [u32; T + 1],
    parent: [usize; T + N_CHAR],
    son: [usize; T],
}

impl LzHufDecoder<'_> {
    /// Returns the next byte, or 0 past the end, as the original reads.
    fn read_byte_raw(&mut self) -> u32 {
        let byte = self.input.get(self.at).copied().unwrap_or(0);
        if self.at < self.input.len() {
            self.at += 1;
        }
        byte as u32
    }

    fn fill(&mut self) {
        while self.bit_len <= 8 {
            self.bit_buf |= self.read_byte_raw() << (8 - self.bit_len);
            self.bit_len += 8;
        }
    }

    fn get_bit(&mut self) -> usize {
        self.fill();
        let v = self.bit_buf;
        self.bit_buf <<= 1;
        self.bit_len -= 1;
        ((v & 0x8000) >> 15) as usize
    }

    fn get_byte(&mut self) -> usize {
        self.fill();
        let v = self.bit_buf;
        self.bit_buf <<= 8;
        self.bit_len -= 8;
        ((v & 0xFF00) >> 8) as usize
    }

    fn start_huff(&mut self) {
        for i in 0..N_CHAR {
            self.freq[i] = 1;
            self.son[i] = i + T;
            self.parent[i + T] = i;
        }
        let (mut i, mut j) = (0, N_CHAR);
        while j <= R {
            self.freq[j] = self.freq[i] + self.freq[i + 1];
            self.son[j] = i;
            self.parent[i] = j;
            self.parent[i + 1] = j;
            i += 2;
            j += 1;
        }
        self.freq[T] = 0xFFFF;
        self.parent[R] = 0;
    }

    fn reconstruct(&mut self) {
        // Collect the leaves into the first half, halving their frequencies.
        let mut j = 0;
        for i in 0..T {
            if self.son[i] >= T {
                self.freq[j] = self.freq[i].div_ceil(2);
                self.son[j] = self.son[i];
                j += 1;
            }
        }
        // Rebuild the tree by connecting the sons.
        let mut i = 0;
        let mut j = N_CHAR;
        while j < T {
            let f = self.freq[i] + self.freq[i + 1];
            self.freq[j] = f;
            let mut k = j as isize - 1;
            while f < self.freq[k as usize] {
                k -= 1;
            }
            let k = (k + 1) as usize;
            self.freq.copy_within(k..j, k + 1);
            self.freq[k] = f;
            self.son.copy_within(k..j, k + 1);
            self.son[k] = i;
            i += 2;
            j += 1;
        }
        // Reconnect the parents.
        for i in 0..T {
            let k = self.son[i];
            if k >= T {
                self.parent[k] = i;
            } else {
                self.parent[k] = i;
                self.parent[k + 1] = i;
            }
        }
    }

    fn update(&mut self, c: usize) {
        if self.freq[R] == MAX_FREQ {
            self.reconstruct();
        }
        let mut c = self.parent[c + T];
        loop {
            self.freq[c] += 1;
            let k = self.freq[c];
            let mut l = c + 1;
            if k > self.freq[l] {
                loop {
                    l += 1;
                    if k <= self.freq[l] {
                        break;
                    }
                }
                l -= 1;
                self.freq[c] = self.freq[l];
                self.freq[l] = k;

                let i = self.son[c];
                self.parent[i] = l;
                if i < T {
                    self.parent[i + 1] = l;
                }
                let j = self.son[l];
                self.son[l] = i;
                self.parent[j] = c;
                if j < T {
                    self.parent[j + 1] = c;
                }
                self.son[c] = j;
                c = l;
            }
            c = self.parent[c];
            if c == 0 {
                break;
            }
        }
    }

    fn decode_char(&mut self) -> usize {
        let mut c = self.son[R];
        while c < T {
            c += self.get_bit();
            c = self.son[c];
        }
        c -= T;
        self.update(c);
        c
    }

    fn decode_position(&mut self) -> usize {
        let mut i = self.get_byte();
        let c = (D_CODE[i] as usize) << 6;
        let mut j = D_LEN[i] as i32 - 2;
        while j > 0 {
            i = (i << 1) + self.get_bit();
            j -= 1;
        }
        c | (i & 0x3F)
    }
}

/// LZHuf. Returns `None` if the stream is invalid or would decode to more than
/// `max_output` bytes.
pub fn lzhuf_decompress(data: &[u8], max_output: usize) -> Option<Vec<u8>> {
    let mut decoder = LzHufDecoder {
        input: data,
        at: 0,
        bit_buf: 0,
        bit_len: 0,
        freq: [0; T + 1],
        parent: [0; T + N_CHAR],
        son: [0; T],
    };
    let mut text_size = 0u32;
    for b in 0..4 {
        text_size |= decoder.read_byte_raw() << (8 * b);
    }
    let text_size = text_size as usize;
    if text_size == 0 || text_size > max_output {
        return None;
    }
    let mut out = Vec::with_capacity(text_size);
    decoder.start_huff();
    let mut ring = [0u8; N + F];
    ring[..N - F].fill(b' ');
    let mut r = N - F;
    while out.len() < text_size {
        let c = decoder.decode_char();
        if c < 256 {
            out.push(c as u8);
            ring[r] = c as u8;
            r = (r + 1) & (N - 1);
        } else {
            let start = r.wrapping_sub(decoder.decode_position()).wrapping_sub(1) & (N - 1);
            let length = c - 255 + THRESHOLD;
            let mut k = 0;
            while k < length && out.len() < text_size {
                let byte = ring[(start + k) & (N - 1)];
                out.push(byte);
                ring[r] = byte;
                r = (r + 1) & (N - 1);
                k += 1;
            }
        }
    }
    Some(out)
}

/// Which of the two keys a Shadow of Chernobyl archive's file table is
/// scrambled with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XrKey {
    Worldwide,
    Russian,
}

impl XrKey {
    fn params(self) -> &'static KeyParams {
        match self {
            XrKey::Worldwide => &WORLDWIDE,
            XrKey::Russian => &RUSSIAN,
        }
    }
}

/// OpenXRay's `Random32`.
struct Random32 {
    seed: u32,
}

impl Random32 {
    fn next(&mut self, range: u32) -> u32 {
        self.seed = 0x0808_8405u32.wrapping_mul(self.seed).wrapping_add(1);
        ((self.seed as u64 * range as u64) >> 32) as u32
    }
}

struct KeyParams {
    table_iterations: u32,
    table_seed: u32,
    encrypt_seed: u32,
}

const WORLDWIDE: KeyParams = KeyParams {
    table_iterations: 1024,
    table_seed: 6_011_979,
    encrypt_seed: 24_031_979,
};
const RUSSIAN: KeyParams = KeyParams {
    table_iterations: 2048,
    table_seed: 20_091_958,
    encrypt_seed: 20_031_955,
};

fn reverse_alphabet(key: &KeyParams) -> [u8; 256] {
    let mut alphabet: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut rng = Random32 {
        seed: key.table_seed,
    };
    for _ in 0..key.table_iterations {
        let j = rng.next(256);
        let mut k = rng.next(256);
        while j == k {
            k = rng.next(256);
        }
        alphabet.swap(j as usize, k as usize);
    }
    let mut back = [0u8; 256];
    for (i, &letter) in alphabet.iter().enumerate() {
        back[letter as usize] = i as u8;
    }
    back
}

/// Undoes, in place, the byte-substitution cipher protecting Shadow of
/// Chernobyl's archive file tables.
pub fn trivial_decrypt(data: &mut [u8], key: XrKey) {
    let params = key.params();
    let back = reverse_alphabet(params);
    let mut rng = Random32 {
        seed: params.encrypt_seed,
    };
    for byte in data {
        *byte = back[(*byte ^ (rng.next(256) & 0xFF) as u8) as usize];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_is_zlibs() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(
            crc32(b"The quick brown fox jumps over the lazy dog"),
            0x414F_A339
        );
    }

    #[test]
    fn lzo1x_literals_and_matches() {
        // A literal run of "abc" (first byte 17 + 3), then the end marker.
        assert_eq!(
            lzo1x_decompress(&[20, b'a', b'b', b'c', 0x11, 0, 0], 3).as_deref(),
            Some(b"abc".as_slice())
        );
        // The size must be the one expected, and a cut stream is refused.
        assert_eq!(
            lzo1x_decompress(&[20, b'a', b'b', b'c', 0x11, 0, 0], 4),
            None
        );
        assert_eq!(lzo1x_decompress(&[20, b'a', b'b'], 3), None);
        assert_eq!(lzo1x_decompress(&[], 0), None);
        // "abcabcabc": the literal run, then a match of 6 at distance 3 (0x20 | (6 -
        // 2), with the distance as (3 - 1) << 2 over two bytes), then the end.
        assert_eq!(
            lzo1x_decompress(&[20, b'a', b'b', b'c', 0x24, 0x08, 0x00, 0x11, 0, 0], 9).as_deref(),
            Some(b"abcabcabc".as_slice())
        );
        // A look-behind before the start is refused.
        assert_eq!(
            lzo1x_decompress(&[20, b'a', b'b', b'c', 0x24, 0x40, 0x00, 0x11, 0, 0], 9),
            None
        );
    }

    #[test]
    fn lzhuf_refuses_what_it_cant_be() {
        assert_eq!(lzhuf_decompress(&[], 100), None);
        assert_eq!(lzhuf_decompress(&[0, 0, 0, 0, 1, 2, 3], 100), None);
        // Says it holds more than allowed.
        assert_eq!(lzhuf_decompress(&[0xFF, 0xFF, 0, 0, 1, 2, 3], 100), None);
    }

    #[test]
    fn the_scrambler_is_a_substitution() {
        // Every byte value maps to a different one, for both keys, and the keys differ.
        for key in [XrKey::Worldwide, XrKey::Russian] {
            let back = reverse_alphabet(if key == XrKey::Russian {
                &RUSSIAN
            } else {
                &WORLDWIDE
            });
            let mut seen = [false; 256];
            for &b in &back {
                seen[b as usize] = true;
            }
            assert!(seen.iter().all(|&s| s));
        }
        let mut a = [0u8; 16];
        let mut b = [0u8; 16];
        trivial_decrypt(&mut a, XrKey::Worldwide);
        trivial_decrypt(&mut b, XrKey::Russian);
        assert_ne!(a, b);
        assert_ne!(a, [0u8; 16]);
    }
}
