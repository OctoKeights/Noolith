//! What the C++ does that Rust's own would do differently: number conversions
//! as the C++ build makes them, `std::min`, `std::max` and `std::clamp` for
//! floats, `std::mt19937` and its distributions as GCC's library draws them,
//! and the standard library's heap. The ports use these where the result
//! shows.

/// 2^63, where a double stops fitting an `i64`.
const TWO_TO_63: f64 = 9_223_372_036_854_775_808.0;

/// `static_cast<int>` of a double, as the C++ build (x86-64) makes it: a double
/// that fits no `int` (or is not a number) gives the lowest `int`.
pub fn f64_to_i32(v: f64) -> i32 {
    if v > -2_147_483_649.0 && v < 2_147_483_648.0 {
        v as i32
    } else {
        i32::MIN
    }
}

/// `static_cast<int>` of a float, made the same way as [`f64_to_i32`].
pub fn f32_to_i32(v: f32) -> i32 {
    f64_to_i32(f64::from(v))
}

/// `static_cast<std::uint32_t>` of a double, as the C++ build (x86-64) makes
/// it: through a 64-bit integer, of which the low half is kept, so a negative
/// number wraps round. A double that fits no 64-bit integer (or is not a
/// number) gives 0.
pub fn f64_to_u32(v: f64) -> u32 {
    if v.abs() < TWO_TO_63 {
        v as i64 as u32
    } else {
        0
    }
}

/// `static_cast<std::uint32_t>` of a float, made the same way as
/// [`f64_to_u32`].
pub fn f32_to_u32(v: f32) -> u32 {
    f64_to_u32(f64::from(v))
}

/// `static_cast<std::uint64_t>` of a double, as the C++ build (x86-64, GCC)
/// makes it: a negative number wraps round, as do those past the 63rd bit up to
/// the 64th. What fits neither way gives the 63rd bit alone, or 0 from 2^64 up.
pub fn f64_to_u64(v: f64) -> u64 {
    const TOP_BIT: u64 = 1 << 63;
    if v.is_nan() {
        TOP_BIT
    } else if v < TWO_TO_63 {
        if v >= -TWO_TO_63 {
            v as i64 as u64
        } else {
            TOP_BIT
        }
    } else if v - TWO_TO_63 < TWO_TO_63 {
        ((v - TWO_TO_63) as i64 as u64) ^ TOP_BIT
    } else {
        0
    }
}

/// `std::min` for floats: the first unless the second is less, so the first
/// when either is not a number.
pub fn min_f32(a: f32, b: f32) -> f32 {
    if b < a { b } else { a }
}

/// `std::max` for floats: the first unless it is less than the second.
pub fn max_f32(a: f32, b: f32) -> f32 {
    if a < b { b } else { a }
}

/// `std::clamp` for floats as GCC's library makes it (`std::min(std::max(value,
/// low), high)`): the value itself when it is not a number, and for a range the
/// wrong way round (which C++ leaves open), the upper end.
pub fn clamp_f32(value: f32, low: f32, high: f32) -> f32 {
    let raised = if value < low { low } else { value };
    if high < raised { high } else { raised }
}

/// `std::mt19937`: the Mersenne Twister, which gives the same numbers from
/// every C++ library.
#[derive(Clone, Debug)]
pub struct Mt19937 {
    state: [u32; Mt19937::STATE_SIZE],
    index: usize,
}

impl Default for Mt19937 {
    /// The generator as `std::mt19937` constructs it with no seed (5489).
    fn default() -> Mt19937 {
        Mt19937::new(5489)
    }
}

impl Mt19937 {
    /// The size of the generator's state, in 32-bit words.
    const STATE_SIZE: usize = 624;
    /// How far apart the words mixed with each other are.
    const SHIFT_SIZE: usize = 397;

    /// The generator seeded with `seed`.
    pub fn new(seed: u32) -> Mt19937 {
        let mut state = [0u32; Mt19937::STATE_SIZE];
        state[0] = seed;
        for i in 1..Mt19937::STATE_SIZE {
            let previous = state[i - 1];
            state[i] = 1_812_433_253u32
                .wrapping_mul(previous ^ (previous >> 30))
                .wrapping_add(i as u32);
        }
        Mt19937 {
            state,
            index: Mt19937::STATE_SIZE,
        }
    }

    /// `seed`: starts the generator again from `seed`.
    pub fn seed(&mut self, seed: u32) {
        *self = Mt19937::new(seed);
    }

    /// Makes the next 624 words of state.
    fn twist(&mut self) {
        let size = Mt19937::STATE_SIZE;
        for i in 0..size {
            let y = (self.state[i] & 0x8000_0000) | (self.state[(i + 1) % size] & 0x7FFF_FFFF);
            let odd = if y & 1 != 0 { 0x9908_B0DF } else { 0 };
            self.state[i] = self.state[(i + Mt19937::SHIFT_SIZE) % size] ^ (y >> 1) ^ odd;
        }
        self.index = 0;
    }

    /// `operator()`: the generator's next number.
    pub fn next_u32(&mut self) -> u32 {
        if self.index >= Mt19937::STATE_SIZE {
            self.twist();
        }
        let mut y = self.state[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9D2C_5680;
        y ^= (y << 15) & 0xEFC6_0000;
        y ^ (y >> 18)
    }

    /// `std::uniform_real_distribution<float>(from, to)` as GCC's library draws it
    /// (the C++ standard leaves the way open, and Microsoft's library takes
    /// another): one number of the generator over 2^32 as a float, kept under 1,
    /// and scaled.
    pub fn uniform_f32(&mut self, from: f32, to: f32) -> f32 {
        const BELOW_ONE: f32 = f32::from_bits(0x3F7F_FFFF); // nextafter(1, 0)
        let canonical = (self.next_u32() as f32 / 4_294_967_296.0).min(BELOW_ONE);
        canonical * (to - from) + from
    }

    /// `std::uniform_int_distribution<int>(0, count - 1)` as GCC's library draws it
    /// (Lemire's method over the generator's 32 bits). `count` is at least 1.
    pub fn uniform_below(&mut self, count: u32) -> u32 {
        // The generator's number times `count`: the high half is the draw, and the
        // low half says whether it has to be drawn again.
        let mut scaled = || u64::from(self.next_u32()) * u64::from(count);
        let low_half = |product: u64| product as u32;
        let mut product = scaled();
        if low_half(product) < count {
            let threshold = count.wrapping_neg() % count;
            while low_half(product) < threshold {
                product = scaled();
            }
        }
        (product >> 32) as u32
    }
}

/// `std::push_heap` over the whole of `heap`, whose last item is the new one.
/// `less` is the heap's order (for a `std::priority_queue` with `std::greater`,
/// "greater than").
///
/// The standard libraries the game is built with all do this the same way, and
/// `pop_heap` too, so items that compare equal come out in the same order here
/// as there.
pub fn push_heap<T: Copy>(heap: &mut [T], less: impl Fn(&T, &T) -> bool) {
    let Some(&value) = heap.last() else { return };
    sift_up(heap, heap.len() - 1, value, &less);
}

fn sift_up<T: Copy>(heap: &mut [T], mut hole: usize, value: T, less: &impl Fn(&T, &T) -> bool) {
    while hole > 0 {
        let parent = (hole - 1) / 2;
        if !less(&heap[parent], &value) {
            break;
        }
        heap[hole] = heap[parent];
        hole = parent;
    }
    heap[hole] = value;
}

/// `std::pop_heap` and `pop_back`: takes the top item off the heap.
pub fn pop_heap<T: Copy>(heap: &mut Vec<T>, less: impl Fn(&T, &T) -> bool) -> Option<T> {
    let value = heap.pop()?;
    let length = heap.len();
    if length == 0 {
        return Some(value);
    }
    let top = heap[0];
    // The hole left at the top goes down to a leaf along the larger children, then
    // the last item goes up from there.
    let mut hole = 0usize;
    let mut child = 0usize;
    let last_parent = (length - 1) / 2;
    while child < last_parent {
        child = 2 * child + 2;
        if less(&heap[child], &heap[child - 1]) {
            child -= 1;
        }
        heap[hole] = heap[child];
        hole = child;
    }
    if child == last_parent && length.is_multiple_of(2) {
        heap[hole] = heap[length - 1];
        hole = length - 1;
    }
    sift_up(heap, hole, value, &less);
    Some(top)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions() {
        assert_eq!(
            (
                f32_to_i32(-1.9),
                f32_to_i32(2.5),
                f32_to_i32(3e9),
                f32_to_i32(-3e9),
                f32_to_i32(f32::NAN)
            ),
            (-1, 2, i32::MIN, i32::MIN, i32::MIN)
        );
        assert_eq!(
            (
                f32_to_u32(7.9),
                f32_to_u32(-1.0),
                f32_to_u32(4_294_967_296.0),
                f32_to_u32(1e30),
                f32_to_u32(f32::NAN)
            ),
            (7, u32::MAX, 0, 0, 0)
        );
        assert_eq!(
            (
                f64_to_u32(7.9),
                f64_to_u32(-1.0),
                f64_to_u32(4_294_967_297.0),
                f64_to_u32(1e30),
                f64_to_u32(f64::INFINITY)
            ),
            (7, u32::MAX, 1, 0, 0)
        );
        // The C++ standard's own check of mt19937: its 10,000th number from the default
        // seed.
        let mut random = Mt19937::default();
        assert_eq!(
            (0..10_000).map(|_| random.next_u32()).last(),
            Some(4_123_659_995)
        );
        let mut random = Mt19937::new(1);
        let drawn: Vec<u32> = (0..2000).map(|_| random.uniform_below(6)).collect();
        assert!(drawn.iter().all(|&n| n < 6) && (0..6).all(|n| drawn.contains(&n)));
        assert!(
            (0..2000)
                .map(|_| random.uniform_f32(0.5, 1.5))
                .all(|v| (0.5..1.5).contains(&v))
        );
        assert!(
            clamp_f32(5.0, 0.0, 1.0) == 1.0
                && clamp_f32(-5.0, 0.0, 1.0) == 0.0
                && clamp_f32(f32::NAN, 0.0, 1.0).is_nan()
        );
        assert!(
            clamp_f32(-5.0, 1.0, 0.0) == 0.0
                && clamp_f32(0.5, 1.0, 0.0) == 0.0
                && clamp_f32(5.0, 1.0, 0.0) == 0.0
        );
        assert!(
            min_f32(1.0, 2.0) == 1.0
                && min_f32(f32::NAN, 2.0).is_nan()
                && min_f32(2.0, f32::NAN) == 2.0
                && max_f32(1.0, 2.0) == 2.0
                && max_f32(2.0, f32::NAN) == 2.0
        );
        assert_eq!(
            (
                f64_to_u64(7.9),
                f64_to_u64(-1.0),
                f64_to_u64(1e19),
                f64_to_u64(1e30),
                f64_to_u64(f64::NAN)
            ),
            (7, u64::MAX, 10_000_000_000_000_000_000, 0, 1 << 63)
        );
        assert_eq!(
            (
                f64_to_i32(-1.9),
                f64_to_i32(2_147_483_647.5),
                f64_to_i32(3e9),
                f64_to_i32(-3e9),
                f64_to_i32(f64::NAN)
            ),
            (-1, i32::MAX, i32::MIN, i32::MIN, i32::MIN)
        );
    }

    #[test]
    fn heap_order() {
        // A min-heap, as `std::priority_queue` with `std::greater`: every item comes
        // out, lowest first.
        let greater = |a: &(u32, u32), b: &(u32, u32)| a.0 > b.0;
        let mut heap: Vec<(u32, u32)> = Vec::new();
        let mut state = 7u32;
        for i in 0..200 {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            heap.push(((state >> 8) % 20, i));
            push_heap(&mut heap, greater);
        }
        let mut last = 0;
        let mut seen = [false; 200];
        while let Some((key, id)) = pop_heap(&mut heap, greater) {
            assert!(key >= last);
            last = key;
            seen[id as usize] = true;
        }
        assert!(seen.iter().all(|&s| s));
    }
}
