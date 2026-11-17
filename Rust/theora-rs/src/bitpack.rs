//! Unpacking variable sized words from an octet stream: the port of libtheora's
//! `bitpack.c`, and of the two functions of it that `huffdec.c` keeps its own
//! copies of.
//!
//! Most significant bit first. Reading past the end gives zeros; the functions
//! of `bitpack.c` note it (`bytes_left` then says -1), the ones of `huffdec.c`
//! do not, as in the C library.

/// The window is the C library's `unsigned long` where it has 64 bits.
const OC_PB_WINDOW_SIZE: i32 = 64;
/// A large, positive constant: the bits "available" once the end has been
/// passed.
const OC_LOTS_OF_BITS: i32 = 0x4000_0000;

pub(crate) struct PackBuf<'a> {
    window: u64,
    data: &'a [u8],
    ptr: usize,
    bits: i32,
    eof: bool,
}

impl<'a> PackBuf<'a> {
    /// `oc_pack_readinit`.
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self {
            window: 0,
            data,
            ptr: 0,
            bits: 0,
            eof: false,
        }
    }

    fn refill(&mut self, bits: i32) -> u64 {
        let mut window = self.window;
        let mut available = self.bits;
        while available <= OC_PB_WINDOW_SIZE - 8 && self.ptr < self.data.len() {
            available += 8;
            window |= u64::from(self.data[self.ptr]) << (OC_PB_WINDOW_SIZE - available);
            self.ptr += 1;
        }
        if bits > available {
            if self.ptr >= self.data.len() {
                self.eof = true;
                available = OC_LOTS_OF_BITS;
            } else {
                window |= u64::from(self.data[self.ptr]) >> (available & 7);
            }
        }
        self.bits = available;
        window
    }

    /// `oc_pack_read`: 0 to 32 bits.
    pub(crate) fn read(&mut self, bits: i32) -> i64 {
        let mut window = self.window;
        let mut available = self.bits;
        if bits == 0 {
            return 0;
        }
        if available < bits {
            window = self.refill(bits);
            available = self.bits;
        }
        let result = (window >> (OC_PB_WINDOW_SIZE - bits)) as i64;
        available -= bits;
        window <<= 1;
        window <<= bits - 1;
        self.bits = available;
        self.window = window;
        result
    }

    /// `oc_pack_read1`.
    pub(crate) fn read1(&mut self) -> i32 {
        let mut window = self.window;
        let mut available = self.bits;
        if available < 1 {
            window = self.refill(1);
            available = self.bits;
        }
        let result = (window >> (OC_PB_WINDOW_SIZE - 1)) as i32;
        available -= 1;
        window <<= 1;
        self.bits = available;
        self.window = window;
        result
    }

    /// `oc_pack_bytes_left`: -1 for a read beyond the end, or the number of whole
    /// bytes available.
    pub(crate) fn bytes_left(&self) -> i64 {
        if self.eof {
            return -1;
        }
        (self.data.len() - self.ptr) as i64 + i64::from(self.bits >> 3)
    }

    /// `huffdec.c`'s `oc_pack_refill`: it doesn't bother noting the end, because
    /// nothing checks for it once the DCT tokens are being decoded.
    fn refill_huff(&mut self) -> u64 {
        let mut window = self.window;
        let mut available = self.bits;
        if self.ptr >= self.data.len() {
            available = OC_LOTS_OF_BITS;
        }
        while available <= OC_PB_WINDOW_SIZE - 8 {
            available += 8;
            window |= u64::from(self.data[self.ptr]) << (OC_PB_WINDOW_SIZE - available);
            self.ptr += 1;
            if self.ptr >= self.data.len() {
                available = OC_LOTS_OF_BITS;
            }
        }
        // (With a window of 64 bits, more than the 32 a look can ask for are there
        // now.)
        self.bits = available;
        window
    }

    /// `huffdec.c`'s `oc_pack_look`: the next `bits` bits (0 to 32) without moving
    /// on.
    pub(crate) fn look(&mut self, bits: i32) -> usize {
        if bits == 0 {
            return 0;
        }
        if bits > self.bits {
            self.window = self.refill_huff();
        }
        (self.window >> (OC_PB_WINDOW_SIZE - bits)) as usize
    }

    /// `huffdec.c`'s `oc_pack_adv`: moves on by `bits` bits (never 0 or 32 of
    /// them).
    pub(crate) fn adv(&mut self, bits: i32) {
        self.window <<= bits;
        self.bits -= bits;
    }
}
