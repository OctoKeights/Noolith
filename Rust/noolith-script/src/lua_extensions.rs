//! Anomaly / CoC `lua_extensions` module (`string.trim*`, `string.gsplit`,
//! `table.size`/`keys`/`values`/`random`/`spairs`/`copy`/`merge`/`invert`,
//! `math.clamp`/`round`/`lerp`/`isnan`), installed in `_G` and exposed through
//! `package.preload["lua_extensions"]`.

use crate::ffi::*;
use crate::state::{Lua, Stack, push_function};
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::c_int;

thread_local! {
    static EXT_RNG: Cell<u64> = const { Cell::new(0x9E37_79B9_7F4A_7C15) };
}

fn next_rand_u64() -> u64 {
    EXT_RNG.with(|cell| {
        let mut x = cell.get();
        if x == 0 {
            x = 0x9E37_79B9_7F4A_7C15;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        cell.set(x);
        x
    })
}

const fn is_ascii_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C)
}

fn with_raw_string(stack: &mut Stack, f: impl FnOnce(&[u8]) -> &[u8]) -> Result<i32, String> {
    let l = stack.l;
    // SAFETY: copying raw bytes from arg 1 before pushing output string so single-byte
    // CP1251 characters (`0x80..=0xFF`) stay intact without UTF-8 transcoding.
    unsafe {
        if stack.top() < 1 || lua_isnil(l, 1) {
            lua_pushlstring(l, c"".as_ptr(), 0);
            return Ok(1);
        }
        let mut len = 0usize;
        let ptr = lua_tolstring(l, 1, &mut len);
        if ptr.is_null() || len == 0 {
            lua_pushlstring(l, c"".as_ptr(), 0);
            return Ok(1);
        }
        let input = std::slice::from_raw_parts(ptr.cast::<u8>(), len).to_vec();
        let trimmed = f(&input);
        lua_pushlstring(l, trimmed.as_ptr().cast(), trimmed.len());
    }
    Ok(1)
}

fn str_trim(stack: &mut Stack) -> Result<i32, String> {
    with_raw_string(stack, |b| {
        let start = b.iter().position(|&c| !is_ascii_ws(c)).unwrap_or(b.len());
        let end = b[start..]
            .iter()
            .rposition(|&c| !is_ascii_ws(c))
            .map_or(start, |p| start + p + 1);
        &b[start..end]
    })
}

fn str_trim_l(stack: &mut Stack) -> Result<i32, String> {
    with_raw_string(stack, |b| {
        let start = b.iter().position(|&c| !is_ascii_ws(c)).unwrap_or(b.len());
        &b[start..]
    })
}

fn str_trim_r(stack: &mut Stack) -> Result<i32, String> {
    with_raw_string(stack, |b| {
        let end = b
            .iter()
            .rposition(|&c| !is_ascii_ws(c))
            .map_or(0, |p| p + 1);
        &b[..end]
    })
}

fn str_trim_w(stack: &mut Stack) -> Result<i32, String> {
    with_raw_string(stack, |b| {
        let start = b.iter().position(|&c| !is_ascii_ws(c)).unwrap_or(b.len());
        let rest = &b[start..];
        let len = rest
            .iter()
            .position(|&c| is_ascii_ws(c))
            .unwrap_or(rest.len());
        &rest[..len]
    })
}

fn tbl_size(stack: &mut Stack) -> Result<i32, String> {
    let l = stack.l;
    // SAFETY: `l` is live; iterating table at arg 1 with `lua_next`.
    let count = unsafe {
        if stack.top() < 1 || !lua_istable(l, 1) {
            0usize
        } else {
            let mut n = 0usize;
            lua_pushnil(l);
            while lua_next(l, 1) != 0 {
                n += 1;
                lua_pop(l, 1);
            }
            n
        }
    };
    stack.push_number(count as f64);
    Ok(1)
}

fn tbl_keys(stack: &mut Stack) -> Result<i32, String> {
    let l = stack.l;
    // SAFETY: `l` is live; building 1-indexed array of keys from table at arg 1.
    unsafe {
        let has_tbl = stack.top() >= 1 && lua_istable(l, 1);
        lua_newtable(l);
        let out = lua_gettop(l);
        if has_tbl {
            let mut idx: c_int = 1;
            lua_pushnil(l);
            while lua_next(l, 1) != 0 {
                lua_pop(l, 1);
                lua_pushvalue(l, -1);
                lua_rawseti(l, out, idx);
                idx += 1;
            }
        }
    }
    Ok(1)
}

fn tbl_values(stack: &mut Stack) -> Result<i32, String> {
    let l = stack.l;
    // SAFETY: `l` is live; building 1-indexed array of values from table at arg 1.
    unsafe {
        let has_tbl = stack.top() >= 1 && lua_istable(l, 1);
        lua_newtable(l);
        let out = lua_gettop(l);
        if has_tbl {
            let mut idx: c_int = 1;
            lua_pushnil(l);
            while lua_next(l, 1) != 0 {
                lua_rawseti(l, out, idx);
                idx += 1;
            }
        }
    }
    Ok(1)
}

fn tbl_random(stack: &mut Stack) -> Result<i32, String> {
    let l = stack.l;
    // SAFETY: reservoir sampling (1 pass) over table at arg 1, returning `(val, key)`.
    unsafe {
        if stack.top() < 1 || !lua_istable(l, 1) {
            return Ok(0);
        }
        lua_pushnil(l);
        let chosen_val = lua_gettop(l);
        lua_pushnil(l);
        let chosen_key = lua_gettop(l);
        let mut seen = 0u64;
        lua_pushnil(l);
        while lua_next(l, 1) != 0 {
            seen += 1;
            if seen == 1 || next_rand_u64().is_multiple_of(seen) {
                lua_pushvalue(l, -1);
                lua_replace(l, chosen_val);
                lua_pushvalue(l, -2);
                lua_replace(l, chosen_key);
            }
            lua_pop(l, 1);
        }
        if seen == 0 {
            lua_pop(l, 2);
            return Ok(0);
        }
    }
    Ok(2)
}

/// Copies the value at `src_idx` onto top of `l`, optionally recursing into tables.
///
/// # Safety
/// `l` must be a live Lua state; `seen_tbl` is a positive stack index of a table.
unsafe fn copy_value(
    l: *mut lua_State,
    src_idx: c_int,
    deep: bool,
    seen_tbl: c_int,
    seen: &mut HashMap<usize, c_int>,
    next_id: &mut c_int,
    depth: usize,
) -> Result<(), String> {
    if depth > 256 {
        return Err("table.copy: maximum depth exceeded".to_string());
    }
    // SAFETY: `l` is live; reserving stack room for recursion.
    if unsafe { lua_checkstack(l, 8) } == 0 {
        return Err("table.copy: stack overflow".to_string());
    }
    // SAFETY: converting `src_idx` to positive index and copying value/table.
    unsafe {
        let abs = if src_idx < 0 {
            lua_gettop(l) + src_idx + 1
        } else {
            src_idx
        };
        if !lua_istable(l, abs) || (!deep && depth > 0) {
            lua_pushvalue(l, abs);
            return Ok(());
        }
        let ptr = lua_topointer(l, abs) as usize;
        if let Some(&id) = seen.get(&ptr) {
            lua_rawgeti(l, seen_tbl, id);
            return Ok(());
        }
        *next_id += 1;
        let id = *next_id;
        seen.insert(ptr, id);
        lua_newtable(l);
        let dst = lua_gettop(l);
        lua_pushvalue(l, dst);
        lua_rawseti(l, seen_tbl, id);

        lua_pushnil(l);
        while lua_next(l, abs) != 0 {
            let (k_idx, v_idx) = (lua_gettop(l) - 1, lua_gettop(l));
            copy_value(l, k_idx, deep, seen_tbl, seen, next_id, depth + 1)?;
            copy_value(l, v_idx, deep, seen_tbl, seen, next_id, depth + 1)?;
            lua_rawset(l, dst);
            lua_pop(l, 1);
        }
    }
    Ok(())
}

fn tbl_copy(stack: &mut Stack) -> Result<i32, String> {
    let l = stack.l;
    // SAFETY: `l` is live; `deep` defaults to `true` when omitted.
    unsafe {
        if stack.top() < 1 || !lua_istable(l, 1) {
            lua_newtable(l);
            return Ok(1);
        }
        let deep = stack.top() < 2 || lua_isnil(l, 2) || lua_toboolean(l, 2) != 0;
        let base_top = lua_gettop(l);
        lua_newtable(l);
        let seen_tbl = lua_gettop(l);
        let mut seen = HashMap::new();
        let mut next_id = 0;
        if let Err(e) = copy_value(l, 1, deep, seen_tbl, &mut seen, &mut next_id, 0) {
            lua_settop(l, base_top);
            return Err(e);
        }
        lua_remove(l, seen_tbl);
    }
    Ok(1)
}

fn tbl_merge(stack: &mut Stack) -> Result<i32, String> {
    let l = stack.l;
    // SAFETY: copies all `(k, v)` pairs from table 2 into table 1 and returns table 1.
    unsafe {
        if stack.top() < 1 || !lua_istable(l, 1) {
            lua_newtable(l);
            return Ok(1);
        }
        if stack.top() >= 2 && lua_istable(l, 2) {
            lua_pushnil(l);
            while lua_next(l, 2) != 0 {
                lua_pushvalue(l, -2);
                lua_insert(l, -2);
                lua_settable(l, 1);
            }
        }
        lua_pushvalue(l, 1);
    }
    Ok(1)
}

fn tbl_invert(stack: &mut Stack) -> Result<i32, String> {
    let l = stack.l;
    // SAFETY: builds `{ [v] = k }` for all pairs in table 1.
    unsafe {
        lua_newtable(l);
        let out = lua_gettop(l);
        if stack.top() >= 2 && lua_istable(l, 1) {
            lua_pushnil(l);
            while lua_next(l, 1) != 0 {
                lua_pushvalue(l, -2);
                lua_rawset(l, out);
            }
        }
    }
    Ok(1)
}

fn math_clamp(stack: &mut Stack) -> Result<i32, String> {
    let val = stack.number_lenient(1);
    let mut lo = stack.number_lenient(2);
    let mut hi = stack.number_lenient(3);
    if lo > hi {
        std::mem::swap(&mut lo, &mut hi);
    }
    stack.push_number(val.clamp(lo, hi));
    Ok(1)
}

fn math_round(stack: &mut Stack) -> Result<i32, String> {
    let val = stack.number_lenient(1);
    let idp = if stack.top() >= 2 {
        stack.number_lenient(2) as i32
    } else {
        0
    };
    let mult = 10.0_f64.powi(idp);
    let rounded = if val >= 0.0 {
        (val * mult + 0.5).floor() / mult
    } else {
        (val * mult - 0.5).ceil() / mult
    };
    stack.push_number(rounded);
    Ok(1)
}

fn math_lerp(stack: &mut Stack) -> Result<i32, String> {
    let a = stack.number_lenient(1);
    let b = stack.number_lenient(2);
    let t = stack.number_lenient(3);
    stack.push_number(a + (b - a) * t);
    Ok(1)
}

fn math_isnan(stack: &mut Stack) -> Result<i32, String> {
    let l = stack.l;
    // SAFETY: `l` is live.
    let is_nan =
        unsafe { stack.top() >= 1 && lua_isnumber(l, 1) != 0 && lua_tonumber(l, 1).is_nan() };
    stack.push_bool(is_nan);
    Ok(1)
}

const LUA_HELPERS_CHUNK: &str = "\
function string.gsplit(s, sep, plain) \
    if s == nil then return function() return nil end end \
    s = tostring(s) \
    if sep == nil or sep == '' then sep = '%s+' end \
    local start = 1 \
    local done = false \
    return function() \
        if done then return nil end \
        local i, j = string.find(s, sep, start, plain) \
        if not i then \
            done = true \
            return string.sub(s, start) \
        end \
        local seg = string.sub(s, start, i - 1) \
        start = (j < start) and (start + 1) or (j + 1) \
        return seg \
    end \
end \
function table.spairs(t, order) \
    if type(t) ~= 'table' then return function() return nil end end \
    local keys = {} \
    for k in pairs(t) do keys[#keys + 1] = k end \
    if order then \
        table.sort(keys, function(a, b) return order(t, a, b) end) \
    else \
        table.sort(keys, function(a, b) \
            local ta, tb = type(a), type(b) \
            if ta == tb and (ta == 'number' or ta == 'string') then return a < b end \
            return tostring(a) < tostring(b) \
        end) \
    end \
    local i = 0 \
    return function() \
        while true do \
            i = i + 1 \
            local k = keys[i] \
            if k == nil then return nil end \
            local v = t[k] \
            if v ~= nil then return k, v end \
        end \
    end \
end \
if rawget(_G, 'spairs') == nil then rawset(_G, 'spairs', table.spairs) end";

fn preload_lua_extensions(stack: &mut Stack) -> Result<i32, String> {
    stack.push_bool(true);
    Ok(1)
}

/// Installs `string.*`, `table.*`, `math.*`, `spairs`, and `package.preload["lua_extensions"]`.
pub fn register_lua_extensions(lua: &mut Lua) {
    let l = lua.raw();
    // SAFETY: `l` is the engine's live Lua state during initialization.
    unsafe {
        let top = lua_gettop(l);

        lua_getfield(l, LUA_GLOBALSINDEX, c"string".as_ptr());
        if lua_istable(l, -1) {
            for (name, func) in [
                (c"trim", str_trim as fn(&mut Stack) -> Result<i32, String>),
                (c"trim_l", str_trim_l),
                (c"trim_r", str_trim_r),
                (c"trim_w", str_trim_w),
            ] {
                push_function(l, func);
                lua_setfield(l, -2, name.as_ptr());
            }
        }
        lua_settop(l, top);

        lua_getfield(l, LUA_GLOBALSINDEX, c"table".as_ptr());
        if lua_istable(l, -1) {
            for (name, func) in [
                (c"size", tbl_size as fn(&mut Stack) -> Result<i32, String>),
                (c"keys", tbl_keys),
                (c"values", tbl_values),
                (c"random", tbl_random),
                (c"copy", tbl_copy),
                (c"merge", tbl_merge),
                (c"invert", tbl_invert),
            ] {
                push_function(l, func);
                lua_setfield(l, -2, name.as_ptr());
            }
        }
        lua_settop(l, top);

        lua_getfield(l, LUA_GLOBALSINDEX, c"math".as_ptr());
        if lua_istable(l, -1) {
            for (name, func) in [
                (
                    c"clamp",
                    math_clamp as fn(&mut Stack) -> Result<i32, String>,
                ),
                (c"round", math_round),
                (c"lerp", math_lerp),
                (c"isnan", math_isnan),
            ] {
                push_function(l, func);
                lua_setfield(l, -2, name.as_ptr());
            }
        }
        lua_settop(l, top);

        lua_getfield(l, LUA_GLOBALSINDEX, c"package".as_ptr());
        if lua_istable(l, -1) {
            lua_getfield(l, -1, c"preload".as_ptr());
            if lua_istable(l, -1) {
                push_function(l, preload_lua_extensions);
                lua_setfield(l, -2, c"lua_extensions".as_ptr());
            }
        }
        lua_settop(l, top);
    }
    let _ = lua.run_str(LUA_HELPERS_CHUNK);
}
