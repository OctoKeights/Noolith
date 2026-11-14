//! LuaJIT's C interface (Lua 5.1's `lua.h`, `lauxlib.h`, `lualib.h`), as much of it as the
//! engine uses so far.
//!
//! The functions are declared `"C-unwind"`: LuaJIT raises errors by unwinding the stack, and an
//! error raised inside one of these calls may pass back through the Rust frame that made it.

#![allow(non_camel_case_types, non_snake_case)]

use std::ffi::{c_char, c_double, c_int, c_void};

#[repr(C)]
pub struct lua_State {
    _private: [u8; 0],
}

pub type lua_Number = c_double;
pub type lua_CFunction = unsafe extern "C-unwind" fn(l: *mut lua_State) -> c_int;

pub const LUA_REGISTRYINDEX: c_int = -10000;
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

extern "C-unwind" {
    pub fn luaL_newstate() -> *mut lua_State;
    pub fn luaL_openlibs(l: *mut lua_State);
    pub fn lua_close(l: *mut lua_State);

    pub fn luaL_loadbuffer(l: *mut lua_State, buffer: *const c_char, size: usize, name: *const c_char) -> c_int;
    pub fn lua_pcall(l: *mut lua_State, nargs: c_int, nresults: c_int, errfunc: c_int) -> c_int;
    pub fn lua_error(l: *mut lua_State) -> c_int;

    pub fn lua_gettop(l: *mut lua_State) -> c_int;
    pub fn lua_settop(l: *mut lua_State, index: c_int);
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
}
