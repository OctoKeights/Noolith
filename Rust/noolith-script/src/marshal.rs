//! Binary table and value serializer (`marshal`), built into Anomaly's X-Ray
//! Monolith engine for saving `m_storage` tables (`require("marshal")`).
//!
//! Operates on raw Lua byte slices (`lua_tolstring` / `lua_pushlstring`) rather
//! than game-encoding strings so arbitrary binary bytes (`\0`, `0x80..=0xFF`)
//! round-trip losslessly, and tracks visited tables to preserve shared DAGs and
//! self-referential cycles without leaking Lua registry entries on error.

use crate::ffi::*;
use crate::state::{Lua, Stack, push_function};
use std::collections::HashMap;
use std::ffi::c_int;

const MAGIC: &[u8; 4] = b"NMAR";
const VERSION: u8 = 1;
const MAX_DEPTH: usize = 256;

const TAG_NIL: u8 = 0x00;
const TAG_FALSE: u8 = 0x01;
const TAG_TRUE: u8 = 0x02;
const TAG_INT8: u8 = 0x03;
const TAG_INT32: u8 = 0x04;
const TAG_FLOAT64: u8 = 0x05;
const TAG_STRING: u8 = 0x06;
const TAG_TABLE: u8 = 0x07;
const TAG_REF: u8 = 0x08;
const TAG_CONST: u8 = 0x09;

struct Encoder {
    buf: Vec<u8>,
    refs: HashMap<usize, u32>,
    next_ref: u32,
    const_idx: Option<c_int>,
    const_len: usize,
}

impl Encoder {
    fn new(const_idx: Option<c_int>, const_len: usize) -> Self {
        let mut buf = Vec::with_capacity(128);
        buf.extend_from_slice(MAGIC);
        buf.push(VERSION);
        Self {
            buf,
            refs: HashMap::new(),
            next_ref: 1,
            const_idx,
            const_len,
        }
    }

    /// Checks whether the value at `abs_idx` matches an entry in `constants`.
    ///
    /// # Safety
    /// `l` must be a valid `lua_State` and `abs_idx` a valid positive stack index.
    unsafe fn find_constant(&self, l: *mut lua_State, abs_idx: c_int) -> Option<u32> {
        let c_idx = self.const_idx?;
        for i in 1..=self.const_len {
            // SAFETY: `c_idx` is a table on `l` and stack has room checked by caller.
            let matched = unsafe {
                lua_rawgeti(l, c_idx, i as c_int);
                let eq = lua_rawequal(l, abs_idx, -1) != 0;
                lua_pop(l, 1);
                eq
            };
            if matched {
                return u32::try_from(i).ok();
            }
        }
        None
    }

    /// Encodes the Lua value at `idx` into `self.buf`.
    ///
    /// # Safety
    /// `l` must be a live Lua state and `idx` a valid stack index.
    unsafe fn encode_value(
        &mut self,
        l: *mut lua_State,
        idx: c_int,
        depth: usize,
    ) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err("marshal.encode: maximum nesting depth exceeded".to_string());
        }
        // SAFETY: `l` is live; reserving 8 stack slots for table iteration & constants.
        if unsafe { lua_checkstack(l, 8) } == 0 {
            return Err("marshal.encode: Lua stack overflow".to_string());
        }
        // SAFETY: `l` is live; converting relative index to absolute positive index.
        let abs_idx = unsafe {
            if idx < 0 {
                lua_gettop(l) + idx + 1
            } else {
                idx
            }
        };
        // SAFETY: `abs_idx` is a valid positive stack index.
        let kind = unsafe { lua_type(l, abs_idx) };
        let const_id = if kind != LUA_TNIL {
            // SAFETY: `l` and `abs_idx` are valid per `encode_value`'s safety contract.
            unsafe { self.find_constant(l, abs_idx) }
        } else {
            None
        };
        if let Some(cid) = const_id {
            self.buf.push(TAG_CONST);
            self.buf.extend_from_slice(&cid.to_le_bytes());
            return Ok(());
        }
        match kind {
            LUA_TNIL => self.buf.push(TAG_NIL),
            LUA_TBOOLEAN => {
                // SAFETY: `abs_idx` is valid.
                let b = unsafe { lua_toboolean(l, abs_idx) != 0 };
                self.buf.push(if b { TAG_TRUE } else { TAG_FALSE });
            }
            LUA_TNUMBER => {
                // SAFETY: `abs_idx` holds a number.
                let n = unsafe { lua_tonumber(l, abs_idx) };
                let is_neg_zero = n == 0.0 && n.is_sign_negative();
                if !is_neg_zero
                    && n.is_finite()
                    && n.fract() == 0.0
                    && (f64::from(i8::MIN)..=f64::from(i8::MAX)).contains(&n)
                {
                    self.buf.push(TAG_INT8);
                    self.buf.push((n as i8) as u8);
                } else if !is_neg_zero
                    && n.is_finite()
                    && n.fract() == 0.0
                    && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&n)
                {
                    self.buf.push(TAG_INT32);
                    self.buf.extend_from_slice(&(n as i32).to_le_bytes());
                } else {
                    self.buf.push(TAG_FLOAT64);
                    self.buf.extend_from_slice(&n.to_le_bytes());
                }
            }
            LUA_TSTRING => {
                // SAFETY: `abs_idx` is `LUA_TSTRING` (so `lua_tolstring` does not mutate
                // the slot in place) and the returned slice stays valid until popped.
                let bytes = unsafe {
                    let mut len = 0usize;
                    let ptr = lua_tolstring(l, abs_idx, &mut len);
                    if ptr.is_null() || len == 0 {
                        &[][..]
                    } else {
                        std::slice::from_raw_parts(ptr.cast::<u8>(), len)
                    }
                };
                let len = u32::try_from(bytes.len())
                    .map_err(|_| "marshal.encode: string exceeds 4 GiB".to_string())?;
                self.buf.push(TAG_STRING);
                self.buf.extend_from_slice(&len.to_le_bytes());
                self.buf.extend_from_slice(bytes);
            }
            LUA_TTABLE => {
                // SAFETY: `abs_idx` holds a table.
                let ptr = unsafe { lua_topointer(l, abs_idx) } as usize;
                if let Some(&existing) = self.refs.get(&ptr) {
                    self.buf.push(TAG_REF);
                    self.buf.extend_from_slice(&existing.to_le_bytes());
                    return Ok(());
                }
                let ref_id = self.next_ref;
                self.next_ref += 1;
                self.refs.insert(ptr, ref_id);
                self.buf.push(TAG_TABLE);

                // SAFETY: iterating `abs_idx` with `lua_pushnil` + `lua_next`. On error
                // we pop key(/value) before returning so stack stays balanced.
                unsafe {
                    lua_pushnil(l);
                    while lua_next(l, abs_idx) != 0 {
                        let top = lua_gettop(l);
                        let (key_idx, val_idx) = (top - 1, top);
                        if let Err(e) = self.encode_value(l, key_idx, depth + 1) {
                            lua_pop(l, 2);
                            return Err(e);
                        }
                        if let Err(e) = self.encode_value(l, val_idx, depth + 1) {
                            lua_pop(l, 2);
                            return Err(e);
                        }
                        lua_pop(l, 1);
                    }
                }
                self.buf.push(TAG_NIL);
            }
            other => {
                // SAFETY: `lua_typename` returns a static NUL-terminated C string.
                let name = unsafe {
                    let p = lua_typename(l, other);
                    if p.is_null() {
                        "unknown"
                    } else {
                        std::ffi::CStr::from_ptr(p).to_str().unwrap_or("unknown")
                    }
                };
                return Err(format!("marshal.encode: unsupported type '{name}'"));
            }
        }
        Ok(())
    }
}

struct Decoder<'a> {
    bytes: &'a [u8],
    pos: usize,
    refs_tbl: c_int,
    next_ref: c_int,
    const_idx: Option<c_int>,
}

impl<'a> Decoder<'a> {
    fn new(bytes: &'a [u8], refs_tbl: c_int, const_idx: Option<c_int>) -> Result<Self, String> {
        if bytes.len() < 5 || &bytes[..4] != MAGIC {
            return Err("marshal.decode: invalid header".to_string());
        }
        if bytes[4] != VERSION {
            return Err(format!("marshal.decode: unsupported version {}", bytes[4]));
        }
        Ok(Self {
            bytes,
            pos: 5,
            refs_tbl,
            next_ref: 0,
            const_idx,
        })
    }

    fn read_u8(&mut self) -> Result<u8, String> {
        let &b = self
            .bytes
            .get(self.pos)
            .ok_or_else(|| "marshal.decode: unexpected end of buffer".to_string())?;
        self.pos += 1;
        Ok(b)
    }

    fn read_exact<const N: usize>(&mut self) -> Result<[u8; N], String> {
        if self.pos + N > self.bytes.len() {
            return Err("marshal.decode: unexpected end of buffer".to_string());
        }
        let mut out = [0u8; N];
        out.copy_from_slice(&self.bytes[self.pos..self.pos + N]);
        self.pos += N;
        Ok(out)
    }

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], String> {
        if self
            .pos
            .checked_add(len)
            .is_none_or(|end| end > self.bytes.len())
        {
            return Err("marshal.decode: truncated string".to_string());
        }
        let s = &self.bytes[self.pos..self.pos + len];
        self.pos += len;
        Ok(s)
    }

    /// Decodes one value onto the top of `l`'s stack, returning its wire tag.
    ///
    /// # Safety
    /// `l` must be a live Lua state and `self.refs_tbl` / `self.const_idx` valid
    /// positive stack indices of tables on `l`.
    unsafe fn decode_value(&mut self, l: *mut lua_State, depth: usize) -> Result<u8, String> {
        if depth > MAX_DEPTH {
            return Err("marshal.decode: maximum nesting depth exceeded".to_string());
        }
        // SAFETY: `l` is live; reserving stack slots before pushing values.
        if unsafe { lua_checkstack(l, 8) } == 0 {
            return Err("marshal.decode: Lua stack overflow".to_string());
        }
        let tag = self.read_u8()?;
        match tag {
            TAG_NIL => {
                // SAFETY: stack space was checked above.
                unsafe { lua_pushnil(l) };
            }
            TAG_FALSE => {
                // SAFETY: stack space was checked above.
                unsafe { lua_pushboolean(l, 0) };
            }
            TAG_TRUE => {
                // SAFETY: stack space was checked above.
                unsafe { lua_pushboolean(l, 1) };
            }
            TAG_INT8 => {
                let v = self.read_u8()? as i8;
                // SAFETY: stack space was checked above.
                unsafe { lua_pushnumber(l, f64::from(v)) };
            }
            TAG_INT32 => {
                let v = i32::from_le_bytes(self.read_exact::<4>()?);
                // SAFETY: stack space was checked above.
                unsafe { lua_pushnumber(l, f64::from(v)) };
            }
            TAG_FLOAT64 => {
                let v = f64::from_le_bytes(self.read_exact::<8>()?);
                // SAFETY: stack space was checked above.
                unsafe { lua_pushnumber(l, v) };
            }
            TAG_STRING => {
                let len = u32::from_le_bytes(self.read_exact::<4>()?) as usize;
                let s = self.read_slice(len)?;
                // SAFETY: `s` is valid for `s.len()` bytes; `lua_pushlstring` copies it.
                unsafe { lua_pushlstring(l, s.as_ptr().cast(), s.len()) };
            }
            TAG_TABLE => {
                self.next_ref += 1;
                let id = self.next_ref;
                // SAFETY: creating table, recording it in `refs_tbl[id]` BEFORE decoding
                // entries so cyclic `TAG_REF(id)` references resolve to this table.
                let tbl_idx = unsafe {
                    lua_newtable(l);
                    let tbl = lua_gettop(l);
                    lua_pushvalue(l, tbl);
                    lua_rawseti(l, self.refs_tbl, id);
                    tbl
                };
                loop {
                    // SAFETY: `l` and `self.refs_tbl` are valid for recursive key decode.
                    let key_tag = unsafe { self.decode_value(l, depth + 1)? };
                    if key_tag == TAG_NIL {
                        // SAFETY: popping the sentinel `nil` pushed for `TAG_NIL`.
                        unsafe { lua_pop(l, 1) };
                        break;
                    }
                    // SAFETY: `l` is live; if decoding value fails, clean up pushed key/table.
                    if let Err(e) = unsafe { self.decode_value(l, depth + 1) } {
                        // SAFETY: `tbl_idx - 1` restores stack top prior to this table.
                        unsafe { lua_settop(l, tbl_idx - 1) };
                        return Err(e);
                    }
                    // SAFETY: key is at `-2`, value is at `-1`, and `tbl_idx` is the table.
                    unsafe { lua_rawset(l, tbl_idx) };
                }
            }
            TAG_REF => {
                let id = u32::from_le_bytes(self.read_exact::<4>()?);
                let Ok(id_c) = c_int::try_from(id) else {
                    return Err("marshal.decode: invalid table reference".to_string());
                };
                if id_c < 1 || id_c > self.next_ref {
                    return Err(format!("marshal.decode: out-of-range table reference {id}"));
                }
                // SAFETY: `self.refs_tbl` holds `1..=self.next_ref`.
                unsafe { lua_rawgeti(l, self.refs_tbl, id_c) };
            }
            TAG_CONST => {
                let id = u32::from_le_bytes(self.read_exact::<4>()?);
                let Some(c_idx) = self.const_idx else {
                    return Err("marshal.decode: constant tag without constants table".to_string());
                };
                let Ok(id_c) = c_int::try_from(id) else {
                    return Err("marshal.decode: invalid constant index".to_string());
                };
                // SAFETY: `c_idx` is a valid table index on `l`.
                unsafe { lua_rawgeti(l, c_idx, id_c) };
            }
            other => {
                return Err(format!("marshal.decode: unknown tag 0x{other:02x}"));
            }
        }
        Ok(tag)
    }
}

fn encode_bytes(stack: &mut Stack) -> Result<Vec<u8>, String> {
    let l = stack.l;
    if stack.top() < 1 {
        let mut enc = Encoder::new(None, 0);
        enc.buf.push(TAG_NIL);
        return Ok(enc.buf);
    }
    // SAFETY: `l` is the live Lua state of this C call.
    let (const_idx, const_len) = unsafe {
        if stack.top() >= 2 && lua_istable(l, 2) {
            (Some(2), lua_objlen(l, 2))
        } else {
            (None, 0)
        }
    };
    let mut enc = Encoder::new(const_idx, const_len);
    // SAFETY: `l` is live and index 1 is present (`stack.top() >= 1`).
    unsafe { enc.encode_value(l, 1, 0)? };
    Ok(enc.buf)
}

fn marshal_encode(stack: &mut Stack) -> Result<i32, String> {
    let bytes = encode_bytes(stack)?;
    // SAFETY: `stack.l` is live and `lua_pushlstring` copies `bytes`.
    unsafe {
        lua_pushlstring(stack.l, bytes.as_ptr().cast(), bytes.len());
    }
    Ok(1)
}

fn decode_from_slice(
    l: *mut lua_State,
    bytes: &[u8],
    const_idx: Option<c_int>,
) -> Result<i32, String> {
    // SAFETY: `l` is live; we allocate a temporary stack table `refs_tbl` so any
    // error drops all references cleanly without leaking registry entries.
    unsafe {
        if lua_checkstack(l, 6) == 0 {
            return Err("marshal.decode: Lua stack overflow".to_string());
        }
        let base_top = lua_gettop(l);
        lua_newtable(l);
        let refs_tbl = lua_gettop(l);
        let mut dec = Decoder::new(bytes, refs_tbl, const_idx)?;
        if let Err(e) = dec.decode_value(l, 0) {
            lua_settop(l, base_top);
            return Err(e);
        }
        lua_remove(l, refs_tbl);
    }
    Ok(1)
}

fn marshal_decode(stack: &mut Stack) -> Result<i32, String> {
    let l = stack.l;
    // SAFETY: checking arg 1 is a string and copying raw bytes out before decoding
    // so GC or stack movement cannot invalidate the slice.
    let (bytes, const_idx) = unsafe {
        if stack.top() < 1 || lua_type(l, 1) != LUA_TSTRING {
            return Err("marshal.decode: expected binary string at argument 1".to_string());
        }
        let mut len = 0usize;
        let ptr = lua_tolstring(l, 1, &mut len);
        let copied = if ptr.is_null() || len == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(ptr.cast::<u8>(), len).to_vec()
        };
        let c_idx = (stack.top() >= 2 && lua_istable(l, 2)).then_some(2);
        (copied, c_idx)
    };
    decode_from_slice(l, &bytes, const_idx)
}

fn marshal_clone(stack: &mut Stack) -> Result<i32, String> {
    let bytes = encode_bytes(stack)?;
    let l = stack.l;
    // SAFETY: `l` is live.
    let const_idx = unsafe { (stack.top() >= 2 && lua_istable(l, 2)).then_some(2) };
    decode_from_slice(l, &bytes, const_idx)
}

fn push_marshal_table(l: *mut lua_State) {
    // SAFETY: `l` is a live state with room on its stack.
    unsafe {
        lua_createtable(l, 0, 3);
        push_function(l, marshal_encode);
        lua_setfield(l, -2, c"encode".as_ptr());
        push_function(l, marshal_decode);
        lua_setfield(l, -2, c"decode".as_ptr());
        push_function(l, marshal_clone);
        lua_setfield(l, -2, c"clone".as_ptr());
    }
}

fn preload_marshal(stack: &mut Stack) -> Result<i32, String> {
    push_marshal_table(stack.l);
    // SAFETY: also expose `marshal` in `_G` if not already set, matching Anomaly.
    unsafe {
        lua_pushvalue(stack.l, -1);
        lua_setfield(stack.l, LUA_GLOBALSINDEX, c"marshal".as_ptr());
    }
    Ok(1)
}

/// Registers `marshal` in both `_G` and `package.preload["marshal"]`.
pub fn register_marshal(lua: &mut Lua) {
    let l = lua.raw();
    // SAFETY: `l` is the engine's live Lua state during initialization.
    unsafe {
        let top = lua_gettop(l);
        push_marshal_table(l);
        lua_setfield(l, LUA_GLOBALSINDEX, c"marshal".as_ptr());

        lua_getfield(l, LUA_GLOBALSINDEX, c"package".as_ptr());
        if lua_istable(l, -1) {
            lua_getfield(l, -1, c"preload".as_ptr());
            if lua_istable(l, -1) {
                push_function(l, preload_marshal);
                lua_setfield(l, -2, c"marshal".as_ptr());
            }
        }
        lua_settop(l, top);
    }
}
