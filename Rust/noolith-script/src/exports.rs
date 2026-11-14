//! What the engine gives the scripts (the port of `Source/NoolithScript/Private/Core`'s
//! exports, begun): so far the `vector` class.

use crate::engine_class::ScriptClass;
use crate::math::Fvector;
use crate::state::{Lua, Stack, Value};

impl ScriptClass for Fvector {}

/// What the argument at `index` is, for choosing among a method's forms as luabind's overloads
/// did.
enum Arg {
    None,
    Number(f32),
    Vector(Fvector),
    Other,
}

fn arg(stack: &Stack, index: i32) -> Arg {
    match stack.value(index) {
        Value::Nil if index > stack.top() => Arg::None,
        Value::Number(n) => Arg::Number(n as f32),
        _ => match stack.get::<Fvector>(index) {
            Ok(v) => Arg::Vector(v),
            Err(_) => Arg::Other,
        },
    }
}

// A call with the wrong arguments.
//
// X-Ray's luabind doesn't refuse one: a method with several forms that matches none of them does
// nothing and returns nothing, and a method with one form is called whatever it was given (a
// number that isn't one is 0; an object that isn't one crashed the game). The scripts were
// written against that, so here a wrong call is quiet too: it does nothing and returns nothing,
// and a number that isn't one is 0.
const QUIET: &str = "\u{1}quiet";

fn mismatch(_name: &str) -> String {
    QUIET.to_string()
}

fn quiet(result: Result<i32, String>) -> Result<i32, String> {
    match result {
        Err(error) if error == QUIET => Ok(0),
        other => other,
    }
}

/// The vector a method was called on; a wrong one makes the call quiet.
fn this(stack: &Stack) -> Result<Fvector, String> {
    stack.get::<Fvector>(1).map_err(|_| QUIET.to_string())
}

macro_rules! method {
    ($body:expr) => {
        |s: &mut Stack| -> Result<i32, String> {
            let body: fn(&mut Stack) -> Result<i32, String> = $body;
            quiet(body(s))
        }
    };
}

/// A method that changes its vector and returns it (luabind's `return_reference_to<1>`).
fn changed(stack: &mut Stack, value: Fvector) -> Result<i32, String> {
    stack.put(1, value).map_err(|_| QUIET.to_string())?;
    stack.push_copy(1);
    Ok(1)
}

fn number(stack: &mut Stack, value: f32) -> Result<i32, String> {
    stack.push_number(value as f64);
    Ok(1)
}

fn vector_new(stack: &mut Stack) -> Result<Fvector, String> {
    // (The object being made is at 1. Arguments are ignored, as luabind's one constructor did.)
    let _ = stack;
    Ok(Fvector::default())
}

/// The four forms `add`, `sub`, `mul` and `div` share: (number), (vector), (vector, vector),
/// (vector, number).
fn arithmetic(stack: &mut Stack, name: &str, with_vector: fn(Fvector, Fvector) -> Fvector, with_scalar: fn(Fvector, f32) -> Fvector) -> Result<i32, String> {
    let this = this(stack)?;
    let result = match (arg(stack, 2), arg(stack, 3)) {
        (Arg::Number(s), Arg::None) => with_scalar(this, s),
        (Arg::Vector(v), Arg::None) => with_vector(this, v),
        (Arg::Vector(a), Arg::Vector(b)) => with_vector(a, b),
        (Arg::Vector(a), Arg::Number(s)) => with_scalar(a, s),
        _ => return Err(mismatch(name)),
    };
    changed(stack, result)
}

/// The two forms `min`, `max`, `average` share: (vector) with this one, or (vector, vector).
fn pairwise(stack: &mut Stack, name: &str, f: fn(Fvector, Fvector) -> Fvector) -> Result<i32, String> {
    let this = this(stack)?;
    let result = match (arg(stack, 2), arg(stack, 3)) {
        (Arg::Vector(v), Arg::None) => f(this, v),
        (Arg::Vector(a), Arg::Vector(b)) => f(a, b),
        _ => return Err(mismatch(name)),
    };
    changed(stack, result)
}

/// The two forms `invert`, `normalize`, `normalize_safe` share: of this one, or of (vector).
fn unary(stack: &mut Stack, name: &str, f: fn(Fvector) -> Fvector) -> Result<i32, String> {
    let this = this(stack)?;
    let result = match arg(stack, 2) {
        Arg::None => f(this),
        Arg::Vector(v) => f(v),
        _ => return Err(mismatch(name)),
    };
    changed(stack, result)
}

fn two_vectors(stack: &Stack, name: &str) -> Result<(Fvector, Fvector), String> {
    match (arg(stack, 2), arg(stack, 3)) {
        (Arg::Vector(a), Arg::Vector(b)) => Ok((a, b)),
        _ => Err(mismatch(name)),
    }
}

fn one_vector(stack: &Stack, name: &str) -> Result<Fvector, String> {
    match arg(stack, 2) {
        Arg::Vector(v) => Ok(v),
        _ => Err(mismatch(name)),
    }
}

/// Gives a state everything the engine has for the scripts so far.
pub fn register_all(lua: &mut Lua) -> Result<(), String> {
    register_vector(lua)
}

/// Registers `vector` (`class_<Fvector>("vector")` in ScriptExports.cpp).
pub fn register_vector(lua: &mut Lua) -> Result<(), String> {
    lua.class::<Fvector>("vector")
        .constructor(vector_new)
        .property("x", method!(|s| { let v = this(s)?; number(s, v.x) }), Some(|s| { let n = s.number_lenient(2) as f32; let _ = s.with_mut(1, |v: &mut Fvector| v.x = n); Ok(0) }))
        .property("y", method!(|s| { let v = this(s)?; number(s, v.y) }), Some(|s| { let n = s.number_lenient(2) as f32; let _ = s.with_mut(1, |v: &mut Fvector| v.y = n); Ok(0) }))
        .property("z", method!(|s| { let v = this(s)?; number(s, v.z) }), Some(|s| { let n = s.number_lenient(2) as f32; let _ = s.with_mut(1, |v: &mut Fvector| v.z = n); Ok(0) }))
        .function("set", method!(|s| {
            let value = match (arg(s, 2), arg(s, 3), arg(s, 4)) {
                (Arg::Number(x), Arg::Number(y), Arg::Number(z)) => Fvector::new(x, y, z),
                (Arg::Vector(v), Arg::None, Arg::None) => v,
                _ => return Err(mismatch("set")),
            };
            changed(s, value)
        }))
        .function("add", method!(|s| arithmetic(s, "add", Fvector::add, Fvector::add_scalar)))
        .function("sub", method!(|s| arithmetic(s, "sub", Fvector::sub, Fvector::sub_scalar)))
        .function("mul", method!(|s| arithmetic(s, "mul", Fvector::mul, Fvector::mul_scalar)))
        .function("div", method!(|s| arithmetic(s, "div", Fvector::div, Fvector::div_scalar)))
        .function("invert", method!(|s| unary(s, "invert", Fvector::invert)))
        .function("min", method!(|s| pairwise(s, "min", Fvector::min)))
        .function("max", method!(|s| pairwise(s, "max", Fvector::max)))
        .function("abs", method!(|s| { let v = one_vector(s, "abs")?; changed(s, v.abs()) }))
        .function("similar", method!(|s| {
            let this = this(s)?;
            let Arg::Vector(v) = arg(s, 2) else { return Err(mismatch("similar")) };
            let e = s.number_lenient(3) as f32;
            s.push_bool(this.similar(v, e));
            Ok(1)
        }))
        .function("set_length", method!(|s| { let this = this(s)?; let l = s.number_lenient(2) as f32; changed(s, this.set_length(l)) }))
        .function("align", method!(|s| { let this = this(s)?; changed(s, this.align()) }))
        .function("clamp", method!(|s| {
            let this = this(s)?;
            let value = match (arg(s, 2), arg(s, 3)) {
                (Arg::Vector(limit), Arg::None) => this.clamp(limit),
                (Arg::Vector(lo), Arg::Vector(hi)) => this.clamp_between(lo, hi),
                _ => return Err(mismatch("clamp")),
            };
            changed(s, value)
        }))
        .function("inertion", method!(|s| {
            let this = this(s)?;
            let Arg::Vector(p) = arg(s, 2) else { return Err(mismatch("inertion")) };
            let v = s.number_lenient(3) as f32;
            changed(s, this.inertion(p, v))
        }))
        .function("average", method!(|s| pairwise(s, "average", Fvector::average)))
        .function("lerp", method!(|s| {
            let (Arg::Vector(a), Arg::Vector(b)) = (arg(s, 2), arg(s, 3)) else { return Err(mismatch("lerp")) };
            let t = s.number_lenient(4) as f32;
            changed(s, Fvector::lerp(a, b, t))
        }))
        .function("mad", method!(|s| {
            let this = this(s)?;
            let value = match (arg(s, 2), arg(s, 3), arg(s, 4)) {
                (Arg::Vector(d), Arg::Number(m), Arg::None) => this.mad(d, m),
                (Arg::Vector(p), Arg::Vector(d), Arg::Number(m)) => p.mad(d, m),
                (Arg::Vector(d), Arg::Vector(scale), Arg::None) => this.mad_vector(d, scale),
                (Arg::Vector(p), Arg::Vector(d), Arg::Vector(scale)) => p.mad_vector(d, scale),
                _ => return Err(mismatch("mad")),
            };
            changed(s, value)
        }))
        .function("square_magnitude", method!(|s| { let this = this(s)?; number(s, this.square_magnitude()) }))
        .function("magnitude", method!(|s| { let this = this(s)?; number(s, this.magnitude()) }))
        .function("normalize_magnitude", method!(|s| {
            let mut this = this(s)?;
            let length = this.normalize_magnitude();
            s.put(1, this).map_err(|_| QUIET.to_string())?;
            number(s, length)
        }))
        .function("normalize", method!(|s| unary(s, "normalize", Fvector::normalize)))
        .function("normalize_safe", method!(|s| unary(s, "normalize_safe", Fvector::normalize_safe)))
        .function("dotproduct", method!(|s| { let this = this(s)?; let v = one_vector(s, "dotproduct")?; number(s, this.dotproduct(v)) }))
        .function("crossproduct", method!(|s| { let (a, b) = two_vectors(s, "crossproduct")?; changed(s, Fvector::crossproduct(a, b)) }))
        .function("distance_to_xz", method!(|s| { let this = this(s)?; let v = one_vector(s, "distance_to_xz")?; number(s, this.distance_to_xz(v)) }))
        .function("distance_to_sqr", method!(|s| { let this = this(s)?; let v = one_vector(s, "distance_to_sqr")?; number(s, this.distance_to_sqr(v)) }))
        .function("distance_to", method!(|s| { let this = this(s)?; let v = one_vector(s, "distance_to")?; number(s, this.distance_to(v)) }))
        .function("getH", method!(|s| { let this = this(s)?; number(s, this.get_h()) }))
        .function("getP", method!(|s| { let this = this(s)?; number(s, this.get_p()) }))
        .function("setHP", method!(|s| { let (h, p) = (s.number_lenient(2) as f32, s.number_lenient(3) as f32); this(s)?; changed(s, Fvector::from_hp(h, p)) }))
        .function("reflect", method!(|s| { let (d, n) = two_vectors(s, "reflect")?; this(s)?; changed(s, Fvector::reflect(d, n)) }))
        .function("slide", method!(|s| { let (d, n) = two_vectors(s, "slide")?; this(s)?; changed(s, Fvector::slide(d, n)) }))
        .register()
}
