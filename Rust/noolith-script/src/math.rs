//! X-Ray's vector as the scripts use it, the port of `Fvector` in
//! `Source/NoolithScript/Private/Core/ScriptMath.h` (xrCore `_vector3d.h`).
//! Single precision, as the engine's is.

use std::f32::consts::FRAC_PI_2;
use std::ops::{Add, Div, Mul, Sub};

/// `Fvector`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fvector {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

// Component by component, as `Fvector`'s `add`, `sub`, `mul` and `div` are.

impl Add for Fvector {
    type Output = Fvector;

    fn add(self, o: Fvector) -> Fvector {
        Fvector::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for Fvector {
    type Output = Fvector;

    fn sub(self, o: Fvector) -> Fvector {
        Fvector::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul for Fvector {
    type Output = Fvector;

    fn mul(self, o: Fvector) -> Fvector {
        Fvector::new(self.x * o.x, self.y * o.y, self.z * o.z)
    }
}

impl Div for Fvector {
    type Output = Fvector;

    fn div(self, o: Fvector) -> Fvector {
        Fvector::new(self.x / o.x, self.y / o.y, self.z / o.z)
    }
}

/// C's `FLT_EPSILON`: X-Ray's `EPS_S`-like floor for a length worth dividing
/// by.
const FLT_EPSILON: f32 = f32::EPSILON;

impl Fvector {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Fvector { x, y, z }
    }

    pub fn add_scalar(self, s: f32) -> Fvector {
        Fvector::new(self.x + s, self.y + s, self.z + s)
    }
    pub fn sub_scalar(self, s: f32) -> Fvector {
        Fvector::new(self.x - s, self.y - s, self.z - s)
    }
    pub fn mul_scalar(self, s: f32) -> Fvector {
        Fvector::new(self.x * s, self.y * s, self.z * s)
    }
    pub fn div_scalar(self, s: f32) -> Fvector {
        Fvector::new(self.x / s, self.y / s, self.z / s)
    }
    pub fn invert(self) -> Fvector {
        Fvector::new(-self.x, -self.y, -self.z)
    }
    /// C's `fmin` on each component.
    pub fn min(self, o: Fvector) -> Fvector {
        Fvector::new(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    pub fn max(self, o: Fvector) -> Fvector {
        Fvector::new(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
    pub fn abs(self) -> Fvector {
        Fvector::new(self.x.abs(), self.y.abs(), self.z.abs())
    }
    pub fn similar(self, o: Fvector, epsilon: f32) -> bool {
        (self.x - o.x).abs() < epsilon
            && (self.y - o.y).abs() < epsilon
            && (self.z - o.z).abs() < epsilon
    }
    pub fn square_magnitude(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }
    pub fn magnitude(self) -> f32 {
        self.square_magnitude().sqrt()
    }
    pub fn set_length(self, length: f32) -> Fvector {
        let m = self.magnitude();
        if m > 1e-7 {
            self.mul_scalar(length / m)
        } else {
            self
        }
    }
    pub fn normalize(self) -> Fvector {
        let m = self.magnitude();
        if m > FLT_EPSILON {
            self.mul_scalar(1.0 / m)
        } else {
            self
        }
    }
    /// Returns a random direction (`Fvector::random_dir`), drawn from one generator
    /// for the whole program and seeded as the C++'s is. The three numbers are
    /// drawn in the order its compilers draw a call's arguments (the last first).
    pub fn random_dir() -> Fvector {
        RANDOM_DIR.with(|random| {
            let mut random = random.borrow_mut();
            loop {
                let z = random.uniform_f32(-1.0, 1.0);
                let y = random.uniform_f32(-1.0, 1.0);
                let x = random.uniform_f32(-1.0, 1.0);
                let v = Fvector { x, y, z };
                if !(v.square_magnitude() > 1.0 || v.square_magnitude() < 1e-6) {
                    return v.normalize();
                }
            }
        })
    }
    pub fn normalize_safe(self) -> Fvector {
        let m = self.square_magnitude();
        if m > FLT_EPSILON {
            self.mul_scalar(1.0 / m.sqrt())
        } else {
            self
        }
    }
    /// Normalizes in place, and returns the length it had.
    pub fn normalize_magnitude(&mut self) -> f32 {
        let m = self.magnitude();
        if m > FLT_EPSILON {
            *self = self.mul_scalar(1.0 / m);
        }
        m
    }
    /// `_vector3d.h`'s `align`: the main axis kept, and the others zeroed.
    pub fn align(self) -> Fvector {
        let (ax, ay, az) = (self.x.abs(), self.y.abs(), self.z.abs());
        if ax >= ay && ax >= az {
            Fvector::new(if self.x > 0.0 { 1.0 } else { -1.0 }, 0.0, 0.0)
        } else if ay >= ax && ay >= az {
            Fvector::new(0.0, if self.y > 0.0 { 1.0 } else { -1.0 }, 0.0)
        } else {
            Fvector::new(0.0, 0.0, if self.z > 0.0 { 1.0 } else { -1.0 })
        }
    }
    /// Returns each component held within plus and minus `limit`'s.
    pub fn clamp(self, limit: Fvector) -> Fvector {
        Fvector::new(
            (-limit.x).max(limit.x.min(self.x)),
            (-limit.y).max(limit.y.min(self.y)),
            (-limit.z).max(limit.z.min(self.z)),
        )
    }
    pub fn clamp_between(self, lo: Fvector, hi: Fvector) -> Fvector {
        Fvector::new(
            lo.x.max(hi.x.min(self.x)),
            lo.y.max(hi.y.min(self.y)),
            lo.z.max(hi.z.min(self.z)),
        )
    }
    pub fn inertion(self, p: Fvector, v: f32) -> Fvector {
        let inv = 1.0 - v;
        Fvector::new(
            v * self.x + inv * p.x,
            v * self.y + inv * p.y,
            v * self.z + inv * p.z,
        )
    }
    pub fn average(self, o: Fvector) -> Fvector {
        Fvector::new(
            (self.x + o.x) * 0.5,
            (self.y + o.y) * 0.5,
            (self.z + o.z) * 0.5,
        )
    }
    pub fn lerp(a: Fvector, b: Fvector, t: f32) -> Fvector {
        Fvector::new(
            a.x + (b.x - a.x) * t,
            a.y + (b.y - a.y) * t,
            a.z + (b.z - a.z) * t,
        )
    }
    /// `self + direction * scale`.
    pub fn mad(self, direction: Fvector, scale: f32) -> Fvector {
        Fvector::new(
            self.x + direction.x * scale,
            self.y + direction.y * scale,
            self.z + direction.z * scale,
        )
    }
    pub fn mad_vector(self, direction: Fvector, scale: Fvector) -> Fvector {
        Fvector::new(
            self.x + direction.x * scale.x,
            self.y + direction.y * scale.y,
            self.z + direction.z * scale.z,
        )
    }
    pub fn dotproduct(self, o: Fvector) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn crossproduct(a: Fvector, b: Fvector) -> Fvector {
        Fvector::new(
            a.y * b.z - a.z * b.y,
            a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x,
        )
    }
    pub fn distance_to_xz(self, o: Fvector) -> f32 {
        ((self.x - o.x) * (self.x - o.x) + (self.z - o.z) * (self.z - o.z)).sqrt()
    }
    pub fn distance_to_sqr(self, o: Fvector) -> f32 {
        (self.x - o.x) * (self.x - o.x)
            + (self.y - o.y) * (self.y - o.y)
            + (self.z - o.z) * (self.z - o.z)
    }
    pub fn distance_to(self, o: Fvector) -> f32 {
        self.distance_to_sqr(o).sqrt()
    }
    /// Returns the heading of the direction.
    pub fn get_h(self) -> f32 {
        if self.x.abs() < 1e-7 && self.z.abs() < 1e-7 {
            return 0.0;
        }
        -(-self.x).atan2(self.z)
    }
    /// Returns the pitch of the direction.
    pub fn get_p(self) -> f32 {
        if self.x.abs() < 1e-7 && self.z.abs() < 1e-7 {
            return if self.y > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 };
        }
        let hyp = (self.x * self.x + self.z * self.z).sqrt();
        self.y.atan2(hyp)
    }
    pub fn from_hp(h: f32, p: f32) -> Fvector {
        let (ch, sh, cp, sp) = (h.cos(), h.sin(), p.cos(), p.sin());
        Fvector::new(-cp * sh, sp, cp * ch)
    }
    pub fn reflect(direction: Fvector, normal: Fvector) -> Fvector {
        let d = 2.0 * direction.dotproduct(normal);
        Fvector::new(
            direction.x - normal.x * d,
            direction.y - normal.y * d,
            direction.z - normal.z * d,
        )
    }
    pub fn slide(direction: Fvector, normal: Fvector) -> Fvector {
        let d = direction.dotproduct(normal);
        Fvector::new(
            direction.x - normal.x * d,
            direction.y - normal.y * d,
            direction.z - normal.z * d,
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn random_directions_are_the_cpp_ones() {
        // What GCC's build of the C++ draws first (seed 0x5eed, the last argument
        // first).
        let want = [
            [0.630_119_8_f32, 0.529_392_7, -0.56806016],
            [-0.954_360_54, -0.2866126, 0.083_958_805],
            [-0.790_191_2, 0.461_983_6, 0.402_702_33],
        ];
        for w in want {
            let v = super::Fvector::random_dir();
            assert!(
                (v.x - w[0]).abs() < 1e-6 && (v.y - w[1]).abs() < 1e-6 && (v.z - w[2]).abs() < 1e-6,
                "{v:?} {w:?}"
            );
        }
    }

    use super::*;

    #[test]
    fn the_basics() {
        let v = Fvector::new(3.0, 0.0, 4.0);
        assert_eq!(v.magnitude(), 5.0);
        assert_eq!(v.normalize(), Fvector::new(0.6, 0.0, 0.8));
        assert_eq!(Fvector::default().normalize(), Fvector::default());
        assert_eq!(
            Fvector::crossproduct(Fvector::new(1.0, 0.0, 0.0), Fvector::new(0.0, 1.0, 0.0)),
            Fvector::new(0.0, 0.0, 1.0)
        );
        assert_eq!(
            Fvector::new(0.2, -5.0, 1.0).align(),
            Fvector::new(0.0, -1.0, 0.0)
        );
        assert_eq!(
            Fvector::new(5.0, -5.0, 0.5).clamp(Fvector::new(1.0, 2.0, 3.0)),
            Fvector::new(1.0, -2.0, 0.5)
        );
        let mut n = Fvector::new(0.0, 2.0, 0.0);
        assert_eq!(n.normalize_magnitude(), 2.0);
        assert_eq!(n, Fvector::new(0.0, 1.0, 0.0));
        assert_eq!(Fvector::new(0.0, 0.0, 1.0).get_h(), 0.0);
        assert_eq!(Fvector::new(0.0, 1.0, 0.0).get_p(), FRAC_PI_2);
    }
}

/// `Fvector2` (xrCore/_vector2.h), the scripts' `vector2`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fvector2 {
    pub x: f32,
    pub y: f32,
}

/// `Fbox`, the scripts' `Fbox`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fbox {
    pub min: Fvector,
    pub max: Fvector,
}

/// `Frect`, the scripts' `Frect`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frect {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

/// `Fcolor`, the scripts' `fcolor`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fcolor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Fcolor {
    pub fn from_argb(argb: u32) -> Fcolor {
        Fcolor {
            r: ((argb >> 16) & 0xFF) as f32 / 255.0,
            g: ((argb >> 8) & 0xFF) as f32 / 255.0,
            b: (argb & 0xFF) as f32 / 255.0,
            a: ((argb >> 24) & 0xFF) as f32 / 255.0,
        }
    }
}

/// `Flags<T>` (xrCore/_flags.h), the scripts' `flags8`, `flags16` and
/// `flags32`: the bits, kept in the width of the class.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags8(pub u8);
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags16(pub u16);
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags32(pub u32);

thread_local! {
    static RANDOM_DIR: std::cell::RefCell<noolith_data::cpp::Mt19937> = std::cell::RefCell::new(noolith_data::cpp::Mt19937::new(0x5eed));
}
