//! The maths classes besides `vector` (`ExportMath` in ScriptExports.cpp;
//! OpenXRay xrServerEntities/script_fvector_script.cpp,
//! script_fcolor_script.cpp and script_flags_script.cpp): `vector2`, `Fbox`,
//! `Frect`, `fcolor`, `flags8`, `flags16` and `flags32`.

use crate::engine_class::ScriptClass;
use crate::exports::{QUIET, quiet};
use crate::math::{Fbox, Fcolor, Flags8, Flags16, Flags32, Frect, Fvector, Fvector2};
use crate::state::{Lua, Stack, Value};

impl ScriptClass for Fvector2 {}
impl ScriptClass for Fbox {}
impl ScriptClass for Frect {}
impl ScriptClass for Fcolor {}
impl ScriptClass for Flags8 {}
impl ScriptClass for Flags16 {}
impl ScriptClass for Flags32 {}

fn is_number(stack: &Stack, index: i32) -> bool {
    matches!(stack.value(index), Value::Number(_))
}

fn absent(stack: &Stack, index: i32) -> bool {
    index > stack.top()
}

fn float(stack: &Stack, index: i32) -> f32 {
    stack.number_lenient(index) as f32
}

/// Returns the object a method was called on. A wrong one makes the call quiet.
fn this<T: ScriptClass + Clone>(stack: &Stack) -> Result<T, String> {
    stack.get::<T>(1).map_err(|_| QUIET.to_string())
}

/// A method that changes its object and returns it (luabind's
/// `return_reference_to<1>`).
fn changed<T: ScriptClass>(stack: &mut Stack, value: T) -> Result<i32, String> {
    stack.put(1, value).map_err(|_| QUIET.to_string())?;
    stack.push_copy(1);
    Ok(1)
}

/// A float field of a class: read, and written with whatever number is given.
macro_rules! field {
    ($builder:expr_2021, $ty:ty, $name:literal, $field:ident) => {
        $builder.property(
            $name,
            |s: &mut Stack| {
                quiet((|s: &mut Stack| {
                    let v = this::<$ty>(s)?;
                    s.push_number(f64::from(v.$field));
                    Ok(1)
                })(s))
            },
            Some(|s: &mut Stack| {
                let n = float(s, 2);
                let _ = s.with_mut(1, |v: &mut $ty| v.$field = n);
                Ok(0)
            }),
        )
    };
}

/// A flags class of one width.
macro_rules! flags_class {
    ($lua:expr_2021, $ty:ident, $int:ty, $name:literal) => {{
        // Returns a number as luabind hands it to a method taking the width's integer.
        fn mask(stack: &Stack, index: i32) -> $int {
            (stack.number_lenient(index) as i64) as $int
        }
        fn other(stack: &Stack, index: i32) -> Option<$ty> {
            stack.get::<$ty>(index).ok()
        }
        fn truth(stack: &mut Stack, value: bool) -> Result<i32, String> {
            stack.push_bool(value);
            Ok(1)
        }
        $lua.class::<$ty>($name)
            .constructor(|_| Ok($ty::default()))
            .function("get", |s| {
                quiet((|s: &mut Stack| {
                    let f = this::<$ty>(s)?;
                    s.push_number(f.0 as f64);
                    Ok(1)
                })(s))
            })
            .function("zero", |s| {
                quiet((|s: &mut Stack| {
                    this::<$ty>(s)?;
                    changed(s, $ty(0))
                })(s))
            })
            .function("one", |s| {
                quiet((|s: &mut Stack| {
                    this::<$ty>(s)?;
                    changed(s, $ty(!0))
                })(s))
            })
            .function("invert", |s| {
                quiet((|s: &mut Stack| {
                    let f = this::<$ty>(s)?;
                    let value = if absent(s, 2) {
                        !f.0
                    } else if let Some(o) = other(s, 2) {
                        !o.0
                    } else if is_number(s, 2) {
                        f.0 ^ mask(s, 2)
                    } else {
                        return Err(QUIET.to_string());
                    };
                    changed(s, $ty(value))
                })(s))
            })
            .function("assign", |s| {
                quiet((|s: &mut Stack| {
                    this::<$ty>(s)?;
                    let value = if let Some(o) = other(s, 2) {
                        o.0
                    } else if is_number(s, 2) {
                        mask(s, 2)
                    } else {
                        return Err(QUIET.to_string());
                    };
                    changed(s, $ty(value))
                })(s))
            })
            .function("or", |s| {
                quiet((|s: &mut Stack| {
                    let f = this::<$ty>(s)?;
                    let value = if is_number(s, 2) && absent(s, 3) {
                        f.0 | mask(s, 2)
                    } else if let (Some(o), true) = (other(s, 2), is_number(s, 3)) {
                        o.0 | mask(s, 3)
                    } else {
                        return Err(QUIET.to_string());
                    };
                    changed(s, $ty(value))
                })(s))
            })
            .function("and", |s| {
                quiet((|s: &mut Stack| {
                    let f = this::<$ty>(s)?;
                    let value = if is_number(s, 2) && absent(s, 3) {
                        f.0 & mask(s, 2)
                    } else if let (Some(o), true) = (other(s, 2), is_number(s, 3)) {
                        o.0 & mask(s, 3)
                    } else {
                        return Err(QUIET.to_string());
                    };
                    changed(s, $ty(value))
                })(s))
            })
            .function("set", |s| {
                quiet((|s: &mut Stack| {
                    let f = this::<$ty>(s)?;
                    let m = mask(s, 2);
                    changed(s, $ty(if s.boolean(3) { f.0 | m } else { f.0 & !m }))
                })(s))
            })
            .function("is", |s| {
                quiet((|s: &mut Stack| {
                    let f = this::<$ty>(s)?;
                    let m = mask(s, 2);
                    truth(s, m == (f.0 & m))
                })(s))
            })
            .function("is_any", |s| {
                quiet((|s: &mut Stack| {
                    let f = this::<$ty>(s)?;
                    let m = mask(s, 2);
                    truth(s, (f.0 & m) != 0)
                })(s))
            })
            .function("test", |s| {
                quiet((|s: &mut Stack| {
                    let f = this::<$ty>(s)?;
                    let m = mask(s, 2);
                    truth(s, (f.0 & m) != 0)
                })(s))
            })
            .function("equal", |s| {
                quiet((|s: &mut Stack| {
                    let f = this::<$ty>(s)?;
                    let Some(o) = other(s, 2) else {
                        return Err(QUIET.to_string());
                    };
                    if absent(s, 3) {
                        truth(s, f.0 == o.0)
                    } else if is_number(s, 3) {
                        let m = mask(s, 3);
                        truth(s, (f.0 & m) == (o.0 & m))
                    } else {
                        Err(QUIET.to_string())
                    }
                })(s))
            })
            .register()
    }};
}

/// Registers the maths classes besides `vector`.
pub fn register_math(lua: &mut Lua) -> Result<(), String> {
    let builder = lua
        .class::<Fvector2>("vector2")
        .constructor(|_| Ok(Fvector2::default()));
    let builder = field!(builder, Fvector2, "x", x);
    let builder = field!(builder, Fvector2, "y", y);
    builder
        .function("set", |s| {
            quiet((|s: &mut Stack| {
                this::<Fvector2>(s)?;
                let value = if is_number(s, 2) && is_number(s, 3) && absent(s, 4) {
                    Fvector2 {
                        x: float(s, 2),
                        y: float(s, 3),
                    }
                } else if let (Ok(v), true) = (s.get::<Fvector2>(2), absent(s, 3)) {
                    v
                } else {
                    return Err(QUIET.to_string());
                };
                changed(s, value)
            })(s))
        })
        .register()?;

    lua.class::<Fbox>("Fbox")
        .constructor(|_| Ok(Fbox::default()))
        .property(
            "min",
            |s| {
                quiet((|s: &mut Stack| {
                    let b = this::<Fbox>(s)?;
                    s.push_object(b.min).map(|()| 1)
                })(s))
            },
            Some(|s| {
                if let Ok(v) = s.get::<Fvector>(2) {
                    let _ = s.with_mut(1, |b: &mut Fbox| b.min = v);
                }
                Ok(0)
            }),
        )
        .property(
            "max",
            |s| {
                quiet((|s: &mut Stack| {
                    let b = this::<Fbox>(s)?;
                    s.push_object(b.max).map(|()| 1)
                })(s))
            },
            Some(|s| {
                if let Ok(v) = s.get::<Fvector>(2) {
                    let _ = s.with_mut(1, |b: &mut Fbox| b.max = v);
                }
                Ok(0)
            }),
        )
        .register()?;

    let builder = lua
        .class::<Frect>("Frect")
        .constructor(|_| Ok(Frect::default()))
        .function("set", |s| {
            quiet((|s: &mut Stack| {
                this::<Frect>(s)?;
                let value = Frect {
                    x1: float(s, 2),
                    y1: float(s, 3),
                    x2: float(s, 4),
                    y2: float(s, 5),
                };
                changed(s, value)
            })(s))
        });
    let builder = field!(builder, Frect, "x1", x1);
    let builder = field!(builder, Frect, "x2", x2);
    let builder = field!(builder, Frect, "y1", y1);
    let builder = field!(builder, Frect, "y2", y2);
    builder.register()?;

    let builder = lua
        .class::<Fcolor>("fcolor")
        .constructor(|_| Ok(Fcolor::default()));
    let builder = field!(builder, Fcolor, "r", r);
    let builder = field!(builder, Fcolor, "g", g);
    let builder = field!(builder, Fcolor, "b", b);
    let builder = field!(builder, Fcolor, "a", a);
    builder
        .function("set", |s| {
            quiet((|s: &mut Stack| {
                this::<Fcolor>(s)?;
                let value = if is_number(s, 2)
                    && is_number(s, 3)
                    && is_number(s, 4)
                    && is_number(s, 5)
                    && absent(s, 6)
                {
                    Fcolor {
                        r: float(s, 2),
                        g: float(s, 3),
                        b: float(s, 4),
                        a: float(s, 5),
                    }
                } else if let (Ok(c), true) = (s.get::<Fcolor>(2), absent(s, 3)) {
                    c
                } else if is_number(s, 2) && absent(s, 3) {
                    Fcolor::from_argb((s.number_lenient(2) as i64) as u32)
                } else {
                    return Err(QUIET.to_string());
                };
                changed(s, value)
            })(s))
        })
        .register()?;

    flags_class!(lua, Flags8, u8, "flags8")?;
    flags_class!(lua, Flags16, u16, "flags16")?;
    flags_class!(lua, Flags32, u32, "flags32")?;
    Ok(())
}
