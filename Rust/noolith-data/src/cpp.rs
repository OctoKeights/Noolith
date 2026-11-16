//! What the C++ does that Rust's own would do differently: number conversions as the C++ build
//! makes them, and the standard library's heap. The ports use these where the result shows.

/// `static_cast<int>` of a float. C++ leaves open what a float that fits no int (or is not a
/// number) becomes; the C++ build (x86) gives the lowest int there is, and so does this.
pub fn to_int(v: f32) -> i32 {
    if v >= -2_147_483_648.0 && v < 2_147_483_648.0 {
        v as i32
    } else {
        i32::MIN
    }
}

/// `static_cast<std::uint32_t>` of a float, as the C++ build (x86-64) makes it: through a
/// 64-bit integer, of which the low half is kept, so a negative number wraps round; a float
/// that fits no 64-bit integer (or is not a number) gives 0.
pub fn to_u32(v: f32) -> u32 {
    if v.abs() < 9_223_372_036_854_775_808.0 {
        v as i64 as u32
    } else {
        0
    }
}

/// `static_cast<std::uint32_t>` of a double, made the same way as [`to_u32`].
pub fn f64_to_u32(v: f64) -> u32 {
    if v.abs() < 9_223_372_036_854_775_808.0 {
        v as i64 as u32
    } else {
        0
    }
}

/// `std::min` for floats: the first unless the second is less (so the first when either is not
/// a number).
pub fn min_f32(a: f32, b: f32) -> f32 {
    if b < a {
        b
    } else {
        a
    }
}

/// `std::max` for floats: the first unless it is less than the second.
pub fn max_f32(a: f32, b: f32) -> f32 {
    if a < b {
        b
    } else {
        a
    }
}

/// `static_cast<std::uint64_t>` of a double, as the C++ build (x86-64, GCC) makes it: a
/// negative number wraps round, as do those past the 63rd bit up to the 64th; what fits
/// neither way gives the 63rd bit alone, or 0 from 2^64 up.
pub fn f64_to_u64(v: f64) -> u64 {
    const TWO_63: f64 = 9_223_372_036_854_775_808.0;
    if v.is_nan() {
        1 << 63
    } else if v < TWO_63 {
        if v >= -TWO_63 {
            v as i64 as u64
        } else {
            1 << 63
        }
    } else if v - TWO_63 < TWO_63 {
        ((v - TWO_63) as i64 as u64) ^ (1 << 63)
    } else {
        0
    }
}

/// `static_cast<int>` of a double, as the C++ build (x86-64) makes it: a double that fits no
/// `int` (or is not a number) gives the lowest `int`.
pub fn f64_to_int(v: f64) -> i32 {
    if v > -2_147_483_649.0 && v < 2_147_483_648.0 {
        v as i32
    } else {
        i32::MIN
    }
}

/// `std::push_heap` over the whole of `heap`, whose last item is the new one. `less` is the
/// heap's order (for a `std::priority_queue` with `std::greater`, "greater than"). The standard
/// libraries the game is built with all do this the same way, and `pop_heap` too, so items
/// that compare equal come out in the same order here as there.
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
    // The hole left at the top goes down to a leaf along the larger children, then the last
    // item goes up from there.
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
    if child == last_parent && length % 2 == 0 {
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
        assert_eq!((to_int(-1.9), to_int(2.5), to_int(3e9), to_int(-3e9), to_int(f32::NAN)), (-1, 2, i32::MIN, i32::MIN, i32::MIN));
        assert_eq!((to_u32(7.9), to_u32(-1.0), to_u32(4_294_967_296.0), to_u32(1e30), to_u32(f32::NAN)), (7, u32::MAX, 0, 0, 0));
        assert_eq!((f64_to_u32(7.9), f64_to_u32(-1.0), f64_to_u32(4_294_967_297.0), f64_to_u32(1e30), f64_to_u32(f64::INFINITY)), (7, u32::MAX, 1, 0, 0));
        assert!(min_f32(1.0, 2.0) == 1.0 && min_f32(f32::NAN, 2.0).is_nan() && min_f32(2.0, f32::NAN) == 2.0 && max_f32(1.0, 2.0) == 2.0 && max_f32(2.0, f32::NAN) == 2.0);
        assert_eq!((f64_to_u64(7.9), f64_to_u64(-1.0), f64_to_u64(1e19), f64_to_u64(1e30), f64_to_u64(f64::NAN)), (7, u64::MAX, 10_000_000_000_000_000_000, 0, 1 << 63));
        assert_eq!((f64_to_int(-1.9), f64_to_int(2_147_483_647.5), f64_to_int(3e9), f64_to_int(-3e9), f64_to_int(f64::NAN)), (-1, i32::MAX, i32::MIN, i32::MIN, i32::MIN));
    }

    #[test]
    fn heap_order() {
        // A min-heap, as std::priority_queue with std::greater: every item comes out, lowest
        // first.
        let greater = |a: &(u32, u32), b: &(u32, u32)| a.0 > b.0;
        let mut heap: Vec<(u32, u32)> = Vec::new();
        let mut state = 7u32;
        for i in 0..200 {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            heap.push(((state >> 8) % 20, i));
            push_heap(&mut heap, greater);
        }
        let mut last = 0;
        let mut seen = vec![false; 200];
        while let Some((key, id)) = pop_heap(&mut heap, greater) {
            assert!(key >= last);
            last = key;
            seen[id as usize] = true;
        }
        assert!(seen.iter().all(|&s| s));
    }
}
