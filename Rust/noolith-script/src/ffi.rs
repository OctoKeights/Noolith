//! LuaJIT's C interface (Lua 5.1's `lua.h`, `lauxlib.h` and `lualib.h`), as
//! much of it as the engine uses so far.
//!
//! The functions are declared `"C-unwind"`: LuaJIT raises errors by unwinding
//! the stack, and an error raised inside one of these calls may pass back
//! through the Rust frame that made it.

#![allow(non_camel_case_types, non_snake_case)]

use std::ffi::{c_char, c_double, c_int, c_void};

#[repr(C)]
pub struct lua_State {
    _private: [u8; 0],
}

pub type lua_Number = c_double;
pub type lua_CFunction = unsafe extern "C-unwind" fn(l: *mut lua_State) -> c_int;

pub const LUA_REGISTRYINDEX: c_int = -10000;
pub const LUA_NOREF: c_int = -2;
pub const LUA_GCCOLLECT: c_int = 2;
pub const LUA_ENVIRONINDEX: c_int = -10001;
pub const LUA_GLOBALSINDEX: c_int = -10002;

pub const LUA_TNIL: c_int = 0;
pub const LUA_TBOOLEAN: c_int = 1;
pub const LUA_TLIGHTUSERDATA: c_int = 2;
pub const LUA_TNUMBER: c_int = 3;
pub const LUA_TSTRING: c_int = 4;
pub const LUA_TTABLE: c_int = 5;
pub const LUA_TFUNCTION: c_int = 6;
pub const LUA_TUSERDATA: c_int = 7;
pub const LUA_TTHREAD: c_int = 8;

pub const LUA_MULTRET: c_int = -1;

/// `lua_upvalueindex`.
pub const fn lua_upvalueindex(i: c_int) -> c_int {
    LUA_GLOBALSINDEX - i
}

unsafe extern "C-unwind" {
    pub fn luaL_newstate() -> *mut lua_State;
    pub fn luaL_openlibs(l: *mut lua_State);
    pub fn lua_close(l: *mut lua_State);

    pub fn luaL_loadbuffer(
        l: *mut lua_State,
        buffer: *const c_char,
        size: usize,
        name: *const c_char,
    ) -> c_int;
    pub fn lua_pcall(l: *mut lua_State, nargs: c_int, nresults: c_int, errfunc: c_int) -> c_int;
    pub fn lua_error(l: *mut lua_State) -> c_int;

    pub fn lua_gettop(l: *mut lua_State) -> c_int;
    pub fn lua_settop(l: *mut lua_State, index: c_int);
    pub fn lua_checkstack(l: *mut lua_State, extra: c_int) -> c_int;
    pub fn lua_gc(l: *mut lua_State, what: c_int, data: c_int) -> c_int;
    pub fn luaJIT_profile_start(
        l: *mut lua_State,
        mode: *const c_char,
        callback: unsafe extern "C" fn(*mut c_void, *mut lua_State, c_int, c_int),
        data: *mut c_void,
    );
    pub fn luaJIT_profile_stop(l: *mut lua_State);
    pub fn luaJIT_profile_dumpstack(
        l: *mut lua_State,
        format: *const c_char,
        depth: c_int,
        length: *mut usize,
    ) -> *const c_char;
    pub fn lua_pushvalue(l: *mut lua_State, index: c_int);
    pub fn lua_type(l: *mut lua_State, index: c_int) -> c_int;

    pub fn lua_toboolean(l: *mut lua_State, index: c_int) -> c_int;
    pub fn lua_tonumber(l: *mut lua_State, index: c_int) -> lua_Number;
    pub fn lua_tolstring(l: *mut lua_State, index: c_int, length: *mut usize) -> *const c_char;
    pub fn lua_touserdata(l: *mut lua_State, index: c_int) -> *mut c_void;

    pub fn lua_pushnil(l: *mut lua_State);
    pub fn lua_pushboolean(l: *mut lua_State, value: c_int);
    pub fn lua_pushnumber(l: *mut lua_State, value: lua_Number);
    pub fn lua_pushlstring(l: *mut lua_State, text: *const c_char, length: usize);
    pub fn lua_pushlightuserdata(l: *mut lua_State, pointer: *mut c_void);
    pub fn lua_pushcclosure(l: *mut lua_State, function: lua_CFunction, upvalues: c_int);

    pub fn lua_getfield(l: *mut lua_State, index: c_int, key: *const c_char);
    pub fn lua_setfield(l: *mut lua_State, index: c_int, key: *const c_char);

    pub fn lua_call(l: *mut lua_State, nargs: c_int, nresults: c_int);
    pub fn lua_insert(l: *mut lua_State, index: c_int);
    pub fn lua_remove(l: *mut lua_State, index: c_int);
    pub fn lua_replace(l: *mut lua_State, index: c_int);
    pub fn lua_equal(l: *mut lua_State, index1: c_int, index2: c_int) -> c_int;
    pub fn lua_rawequal(l: *mut lua_State, index1: c_int, index2: c_int) -> c_int;
    pub fn lua_isnumber(l: *mut lua_State, index: c_int) -> c_int;
    pub fn lua_objlen(l: *mut lua_State, index: c_int) -> usize;
    pub fn lua_tocfunction(l: *mut lua_State, index: c_int) -> Option<lua_CFunction>;

    pub fn lua_pushstring(l: *mut lua_State, text: *const c_char);
    pub fn lua_createtable(l: *mut lua_State, narr: c_int, nrec: c_int);
    pub fn lua_newuserdata(l: *mut lua_State, size: usize) -> *mut c_void;

    pub fn lua_gettable(l: *mut lua_State, index: c_int);
    pub fn lua_settable(l: *mut lua_State, index: c_int);
    pub fn lua_rawget(l: *mut lua_State, index: c_int);
    pub fn lua_rawset(l: *mut lua_State, index: c_int);
    pub fn lua_rawgeti(l: *mut lua_State, index: c_int, n: c_int);
    pub fn lua_rawseti(l: *mut lua_State, index: c_int, n: c_int);
    pub fn lua_next(l: *mut lua_State, index: c_int) -> c_int;
    pub fn lua_getmetatable(l: *mut lua_State, index: c_int) -> c_int;
    pub fn lua_setmetatable(l: *mut lua_State, index: c_int) -> c_int;
    pub fn lua_getfenv(l: *mut lua_State, index: c_int);
    pub fn lua_setfenv(l: *mut lua_State, index: c_int) -> c_int;
    pub fn lua_getupvalue(l: *mut lua_State, function: c_int, n: c_int) -> *const c_char;

    pub fn lua_getstack(l: *mut lua_State, level: c_int, ar: *mut lua_Debug) -> c_int;
    pub fn lua_getlocal(l: *mut lua_State, ar: *const lua_Debug, n: c_int) -> *const c_char;

    pub fn luaL_ref(l: *mut lua_State, table: c_int) -> c_int;
    pub fn luaL_unref(l: *mut lua_State, table: c_int, reference: c_int);
}

unsafe extern "C" {
    /// `lua_pushfstring` (`%s`, `%d`, `%f`, `%p`, `%c`, `%%` only).
    pub fn luaL_traceback(
        l: *mut lua_State,
        from: *mut lua_State,
        message: *const c_char,
        level: c_int,
    );
    pub fn luaL_newmetatable(l: *mut lua_State, name: *const c_char) -> c_int;
    pub fn lua_typename(l: *mut lua_State, kind: c_int) -> *const c_char;
    pub fn lua_topointer(l: *mut lua_State, index: c_int) -> *const c_void;
    /// OpenXRay's LuaJIT: whether a backslash in a string starts an escape
    /// sequence. The games' scripts are written for a Lua where it doesn't:
    /// `"gamedata\scripts"` and `"a\b"` alike.
    pub fn lj_allow_escape_sequences(allow: c_int);

    pub fn lua_pushfstring(l: *mut lua_State, format: *const c_char, ...) -> *const c_char;
}

/// LuaJIT's `lua_Debug` (`LUA_IDSIZE` is 60).
#[repr(C)]
pub struct lua_Debug {
    pub event: c_int,
    pub name: *const c_char,
    pub namewhat: *const c_char,
    pub what: *const c_char,
    pub source: *const c_char,
    pub currentline: c_int,
    pub nups: c_int,
    pub linedefined: c_int,
    pub lastlinedefined: c_int,
    pub short_src: [c_char; 60],
    pub i_ci: c_int,
}

// lua.h's macros. Each has the same `# Safety` contract: `l` is a live Lua
// state, `index` (where there is one) is an acceptable index of its stack, and
// `name` (where there is one) is a NUL-terminated string.

/// Pops `n` values.
///
/// # Safety
///
/// `l` is a live Lua state with at least `n` values on its stack.
pub unsafe fn lua_pop(l: *mut lua_State, n: c_int) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { lua_settop(l, -n - 1) }
}
/// Pushes a new, empty table.
///
/// # Safety
///
/// `l` is a live Lua state with room on its stack.
pub unsafe fn lua_newtable(l: *mut lua_State) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { lua_createtable(l, 0, 0) }
}
/// True if the value at `index` is nil.
///
/// # Safety
///
/// `l` is a live Lua state, and `index` an acceptable index of its stack.
pub unsafe fn lua_isnil(l: *mut lua_State, index: c_int) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { lua_type(l, index) == LUA_TNIL }
}
/// True if the value at `index` is a table.
///
/// # Safety
///
/// `l` is a live Lua state, and `index` an acceptable index of its stack.
pub unsafe fn lua_istable(l: *mut lua_State, index: c_int) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { lua_type(l, index) == LUA_TTABLE }
}
/// True if the value at `index` is a function.
///
/// # Safety
///
/// `l` is a live Lua state, and `index` an acceptable index of its stack.
pub unsafe fn lua_isfunction(l: *mut lua_State, index: c_int) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { lua_type(l, index) == LUA_TFUNCTION }
}
/// Pops a value and sets it as the global `name`.
///
/// # Safety
///
/// `l` is a live Lua state with a value on its stack, and `name` a
/// NUL-terminated string.
pub unsafe fn lua_setglobal(l: *mut lua_State, name: *const c_char) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { lua_setfield(l, LUA_GLOBALSINDEX, name) }
}
/// Pushes the global `name`.
///
/// # Safety
///
/// `l` is a live Lua state with room on its stack, and `name` a
/// NUL-terminated string.
pub unsafe fn lua_getglobal(l: *mut lua_State, name: *const c_char) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { lua_getfield(l, LUA_GLOBALSINDEX, name) }
}
