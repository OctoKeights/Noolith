//! The game's exports (`ScriptExportsGame.cpp`, begun): `game.CTime` (xrTime), `game.time` and
//! `game.get_game_time`.

use crate::engine_class::ScriptClass;
use crate::exports::{quiet, QUIET};
use crate::game_time::{generate_time, split_time};
use crate::state::{Lua, RustFunction, Stack, Value};
use noolith_data::cpp::f64_to_int;

/// xrTime (game.CTime): a game time, ms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct XrTime(pub u64);

impl ScriptClass for XrTime {}

impl XrTime {
    /// InventoryUtilities::GetTimeAsString (the formats the PDA shows).
    pub fn time_to_string(self, mode: i32) -> String {
        let (_, _, _, h, mi, s, ms) = split_time(self.0);
        match mode {
            0 => format!("{h:02}"),
            1 => format!("{h:02}:{mi:02}"),
            2 => format!("{h:02}:{mi:02}:{s:02}"),
            _ => format!("{h:02}:{mi:02}:{s:02} {ms:03}"),
        }
    }

    /// InventoryUtilities::GetDateAsString.
    pub fn date_to_string(self, mode: i32) -> String {
        let (y, mo, d, ..) = split_time(self.0);
        match mode {
            2 => format!("{y:04}"),
            1 => format!("{mo:02}.{y:04}"),
            _ => format!("{d:02}.{mo:02}.{y:04}"),
        }
    }

    pub fn diff_sec(self, o: XrTime) -> f32 {
        if self > o {
            (self.0 - o.0) as f32 / 1000.0
        } else {
            -((o.0 - self.0) as f32) / 1000.0
        }
    }
}

/// An int argument as luabind hands it to a function taking one, then as the unsigned number
/// the time's arithmetic makes of it.
fn part(stack: &Stack, index: i32) -> u32 {
    f64_to_int(stack.number_lenient(index)) as u32
}

fn this(stack: &Stack) -> Result<XrTime, String> {
    stack.get::<XrTime>(1).map_err(|_| QUIET.to_string())
}

fn other(stack: &Stack) -> Result<XrTime, String> {
    stack.get::<XrTime>(2).map_err(|_| QUIET.to_string())
}

fn set(stack: &mut Stack, value: XrTime) -> Result<i32, String> {
    stack.put(1, value).map_err(|_| QUIET.to_string())?;
    Ok(0)
}

/// Makes a function a member of a table of the globals (luabind's `module(L, "game")`), the
/// table made if it isn't there.
pub(crate) fn namespace_function(lua: &mut Lua, namespace: &str, name: &str, function: RustFunction) {
    lua.register("__noolith_new", function);
    move_into_namespace(lua, namespace, "__noolith_new", name);
}

/// Moves a global into a table of the globals under a name.
pub(crate) fn move_into_namespace(lua: &mut Lua, namespace: &str, global: &str, name: &str) {
    let _ = lua.run_str(&format!("local t = rawget(_G, \"{namespace}\") if t == nil then t = {{}} rawset(_G, \"{namespace}\", t) end t[\"{name}\"] = rawget(_G, \"{global}\") rawset(_G, \"{global}\", nil)"));
}

/// Registers the game's exports ported so far.
pub fn register_game(lua: &mut Lua) -> Result<(), String> {
    lua.class::<XrTime>("CTime")
        .constant("DateToDay", 0.0)
        .constant("DateToMonth", 1.0)
        .constant("DateToYear", 2.0)
        .constant("TimeToHours", 0.0)
        .constant("TimeToMinutes", 1.0)
        .constant("TimeToSeconds", 2.0)
        .constant("TimeToMilisecs", 3.0)
        // CTime() and CTime(another)
        .constructor(|s| Ok(s.get::<XrTime>(2).unwrap_or_default()))
        .function("__lt", |s| quiet((|s: &mut Stack| { let (a, b) = (this(s)?, other(s)?); s.push_bool(a < b); Ok(1) })(s)))
        .function("__le", |s| quiet((|s: &mut Stack| { let (a, b) = (this(s)?, other(s)?); s.push_bool(a <= b); Ok(1) })(s)))
        .function("__eq", |s| quiet((|s: &mut Stack| { let (a, b) = (this(s)?, other(s)?); s.push_bool(a == b); Ok(1) })(s)))
        .function("__add", |s| quiet((|s: &mut Stack| { let (a, b) = (this(s)?, other(s)?); s.push_object(XrTime(a.0.wrapping_add(b.0))).map(|()| 1) })(s)))
        .function("__sub", |s| quiet((|s: &mut Stack| { let (a, b) = (this(s)?, other(s)?); s.push_object(XrTime(a.0.saturating_sub(b.0))).map(|()| 1) })(s)))
        .function("diffSec", |s| quiet((|s: &mut Stack| { let (a, b) = (this(s)?, other(s)?); s.push_number(f64::from(a.diff_sec(b))); Ok(1) })(s)))
        .function("add", |s| quiet((|s: &mut Stack| { let (a, b) = (this(s)?, other(s)?); set(s, XrTime(a.0.wrapping_add(b.0))) })(s)))
        .function("sub", |s| quiet((|s: &mut Stack| { let (a, b) = (this(s)?, other(s)?); set(s, XrTime(a.0.saturating_sub(b.0))) })(s)))
        .function("setHMS", |s| quiet((|s: &mut Stack| { this(s)?; let time = generate_time(1, 1, 1, part(s, 2), part(s, 3), part(s, 4), 0); set(s, XrTime(time)) })(s)))
        .function("setHMSms", |s| quiet((|s: &mut Stack| { this(s)?; let time = generate_time(1, 1, 1, part(s, 2), part(s, 3), part(s, 4), part(s, 5)); set(s, XrTime(time)) })(s)))
        .function("set", |s| quiet((|s: &mut Stack| {
            this(s)?;
            let time = generate_time(part(s, 2), part(s, 3), part(s, 4), part(s, 5), part(s, 6), part(s, 7), part(s, 8));
            set(s, XrTime(time))
        })(s)))
        .function("get", |s| quiet((|s: &mut Stack| {
            // (year, month, day, hours, minutes, seconds, ms) come back, whatever was passed
            let (y, mo, d, h, mi, sec, ms) = split_time(this(s)?.0);
            for value in [y, mo, d, h, mi, sec, ms] {
                s.push_number(f64::from(value));
            }
            Ok(7)
        })(s)))
        .function("dateToString", |s| quiet((|s: &mut Stack| { let text = this(s)?.date_to_string(f64_to_int(s.number_lenient(2))); s.push(&Value::Str(text)); Ok(1) })(s)))
        .function("timeToString", |s| quiet((|s: &mut Stack| { let text = this(s)?.time_to_string(f64_to_int(s.number_lenient(2))); s.push(&Value::Str(text)); Ok(1) })(s)))
        .register()?;
    move_into_namespace(lua, "game", "CTime", "CTime");
    namespace_function(lua, "game", "time", |s| {
        let now = s.core().map_or(0, |core| core.host().game_time());
        s.push_number((now & 0xFFFF_FFFF) as f64);
        Ok(1)
    });
    namespace_function(lua, "game", "get_game_time", |s| {
        let now = s.core().map_or(0, |core| core.host().game_time());
        s.push_object(XrTime(now)).map(|()| 1)
    });
    Ok(())
}
