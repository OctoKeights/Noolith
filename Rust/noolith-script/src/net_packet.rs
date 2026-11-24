//! `NET_Packet`, the port of `NetPacket` in `ServerObjects.h` and
//! `ServerObjects.cpp` (OpenXRay xrCore/NET_utils.cpp), and its export as
//! `net_packet` (from `ScriptServerObjects.cpp`): the bytes a server object's
//! state is read from and written to.

use crate::engine_class::ScriptClass;
use crate::math::Fvector;
use crate::state::{Lua, Stack};
use noolith_data::chunks::ByteReader;
use noolith_data::cpp::{f64_to_i32, f64_to_u64};
use noolith_data::text::{from_game_bytes, to_game_bytes};
use std::cell::RefCell;
use std::rc::Rc;

use std::f32::consts::TAU as PI2;

/// A packet: bytes written at the end and read from a position. A read past the
/// end gives zeros and marks the packet failed.
#[derive(Default, Clone)]
pub struct NetPacket {
    pub data: Vec<u8>,
    pub read_pos: usize,
    pub failed: bool,
}

impl NetPacket {
    pub fn new(data: Vec<u8>) -> NetPacket {
        NetPacket {
            data,
            read_pos: 0,
            failed: false,
        }
    }

    fn get<const N: usize>(&mut self) -> [u8; N] {
        if self.read_pos + N > self.data.len() {
            self.failed = true;
            self.read_pos = self.data.len();
            return [0; N];
        }
        let mut bytes = [0u8; N];
        bytes.copy_from_slice(&self.data[self.read_pos..self.read_pos + N]);
        self.read_pos += N;
        bytes
    }

    pub fn r_u8(&mut self) -> u8 {
        self.get::<1>()[0]
    }
    pub fn r_s8(&mut self) -> i8 {
        self.get::<1>()[0] as i8
    }
    pub fn r_u16(&mut self) -> u16 {
        u16::from_le_bytes(self.get())
    }
    pub fn r_s16(&mut self) -> i16 {
        i16::from_le_bytes(self.get())
    }
    pub fn r_u32(&mut self) -> u32 {
        u32::from_le_bytes(self.get())
    }
    pub fn r_s32(&mut self) -> i32 {
        i32::from_le_bytes(self.get())
    }
    pub fn r_u64(&mut self) -> u64 {
        u64::from_le_bytes(self.get())
    }
    pub fn r_s64(&mut self) -> i64 {
        i64::from_le_bytes(self.get())
    }
    pub fn r_float(&mut self) -> f32 {
        f32::from_le_bytes(self.get())
    }
    pub fn r_bool(&mut self) -> bool {
        self.r_u8() != 0
    }

    pub fn r_vec3(&mut self) -> Fvector {
        let x = self.r_float();
        let y = self.r_float();
        let z = self.r_float();
        Fvector::new(x, y, z)
    }

    /// Reads the bytes up to a zero (the game's own encoding).
    pub fn r_string_bytes(&mut self) -> Vec<u8> {
        let mut s = Vec::new();
        while self.read_pos < self.data.len() && self.data[self.read_pos] != 0 {
            s.push(self.data[self.read_pos]);
            self.read_pos += 1;
        }
        if self.read_pos < self.data.len() {
            self.read_pos += 1;
        } else {
            self.failed = true;
        }
        s
    }

    pub fn r_string_z(&mut self) -> String {
        from_game_bytes(&self.r_string_bytes())
    }

    pub fn r_float_q16(&mut self, min: f32, max: f32) -> f32 {
        let v = self.r_u16();
        v as f32 * (max - min) / 65535.0 + min
    }

    pub fn r_float_q8(&mut self, min: f32, max: f32) -> f32 {
        let v = self.r_u8();
        v as f32 / 255.0 * (max - min) + min
    }

    pub fn r_angle16(&mut self) -> f32 {
        self.r_float_q16(0.0, PI2)
    }

    pub fn r_angle8(&mut self) -> f32 {
        self.r_float_q8(0.0, PI2)
    }

    /// `pvDecompress`: a direction packed in 16 bits, kept as an up vector.
    pub fn r_dir(&mut self) -> Fvector {
        self.r_u16();
        Fvector::new(0.0, 1.0, 0.0)
    }

    pub fn r_sdir(&mut self) -> Fvector {
        let d = self.r_dir();
        let s = self.r_float();
        Fvector::new(d.x * s, d.y * s, d.z * s)
    }

    pub fn r_skip(&mut self, bytes: usize) {
        if self.read_pos + bytes > self.data.len() {
            self.failed = true;
            self.read_pos = self.data.len();
            return;
        }
        self.read_pos += bytes;
    }

    /// Runs a [`ByteReader`] decoder from `noolith_data` over the unread packet
    /// slice, advancing `read_pos` on success or marking `failed` on error.
    pub fn read_with<T, E>(
        &mut self,
        f: impl FnOnce(&mut ByteReader<'_>) -> Result<T, E>,
    ) -> Option<T> {
        if self.failed {
            return None;
        }
        let mut r = ByteReader::new(&self.data[self.read_pos..]);
        match f(&mut r) {
            Ok(value) => {
                self.read_pos += r.position();
                Some(value)
            }
            Err(_) => {
                self.failed = true;
                self.read_pos = self.data.len();
                None
            }
        }
    }

    pub fn r_eof(&self) -> bool {
        self.read_pos >= self.data.len()
    }

    pub fn r_tell(&self) -> u32 {
        self.read_pos as u32
    }

    pub fn r_seek(&mut self, pos: u32) {
        self.read_pos = (pos as usize).min(self.data.len());
    }

    pub fn r_elapsed(&self) -> u32 {
        (self.data.len() - self.read_pos) as u32
    }

    pub fn r_begin(&mut self) -> u16 {
        self.read_pos = 0;
        self.r_u16()
    }

    pub fn w_begin(&mut self, kind: u16) {
        self.data.clear();
        self.read_pos = 0;
        self.w_u16(kind);
    }

    pub fn w_u8(&mut self, v: u8) {
        self.data.push(v);
    }
    pub fn w_s8(&mut self, v: i8) {
        self.data.push(v as u8);
    }
    pub fn w_u16(&mut self, v: u16) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }
    pub fn w_s16(&mut self, v: i16) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }
    pub fn w_u32(&mut self, v: u32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }
    pub fn w_s32(&mut self, v: i32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }
    pub fn w_u64(&mut self, v: u64) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }
    pub fn w_s64(&mut self, v: i64) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }
    pub fn w_float(&mut self, v: f32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }
    pub fn w_bool(&mut self, v: bool) {
        self.w_u8(v as u8);
    }

    pub fn w_vec3(&mut self, v: Fvector) {
        self.w_float(v.x);
        self.w_float(v.y);
        self.w_float(v.z);
    }

    pub fn w_string_bytes(&mut self, text: &[u8]) {
        // As C's `strlen`: up to the first zero.
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        self.data.extend_from_slice(&text[..end]);
        self.data.push(0);
    }

    pub fn w_string_z(&mut self, text: &str) {
        self.w_string_bytes(&to_game_bytes(text));
    }

    pub fn w_float_q16(&mut self, v: f32, min: f32, max: f32) {
        let k = clamp01((v - min) / (max - min));
        self.w_u16(lround(k * 65535.0) as u16);
    }

    pub fn w_float_q8(&mut self, v: f32, min: f32, max: f32) {
        let k = clamp01((v - min) / (max - min));
        self.w_u8(lround(k * 255.0) as u8);
    }

    pub fn w_angle16(&mut self, v: f32) {
        self.w_float_q16(((v % PI2) + PI2) % PI2, 0.0, PI2);
    }

    pub fn w_angle8(&mut self, v: f32) {
        self.w_float_q8(((v % PI2) + PI2) % PI2, 0.0, PI2);
    }

    pub fn w_dir(&mut self, _v: Fvector) {
        self.w_u16(0);
    }

    pub fn w_sdir(&mut self, v: Fvector) {
        self.w_dir(v);
        self.w_float((v.x * v.x + v.y * v.y + v.z * v.z).sqrt());
    }

    pub fn w_tell(&self) -> u32 {
        self.data.len() as u32
    }

    /// Leaves room for a chunk's size (a byte), and returns where.
    pub fn w_chunk_open8(&mut self) -> u32 {
        let position = self.w_tell();
        self.w_u8(0);
        position
    }

    pub fn w_chunk_close8(&mut self, position: u32) {
        let position = position as usize;
        if position < self.data.len() {
            self.data[position] = (self.data.len() - position - 1) as u8;
        }
    }

    pub fn w_chunk_open16(&mut self) -> u32 {
        let position = self.w_tell();
        self.w_u16(0);
        position
    }

    pub fn w_chunk_close16(&mut self, position: u32) {
        let position = position as usize;
        if position + 1 < self.data.len() {
            let size = (self.data.len() - position - 2) as u16;
            self.data[position..position + 2].copy_from_slice(&size.to_le_bytes());
        }
    }
}

/// `std::clamp(k, 0, 1)`: a NaN stays one.
fn clamp01(k: f32) -> f32 {
    k.clamp(0.0, 1.0)
}

/// C's `lround` (halves away from zero). A NaN is 0 here.
fn lround(v: f32) -> i64 {
    v.round() as i64
}

/// The packet a script holds. It is shared with the engine, which reads what a
/// script's `STATE_Write` wrote and hands a script's `STATE_Read` what it read
/// from.
#[derive(Clone, Default)]
pub struct ScriptPacket(pub Rc<RefCell<NetPacket>>);

impl ScriptClass for ScriptPacket {}

fn int(stack: &Stack, index: i32) -> i32 {
    f64_to_i32(stack.number_lenient(index))
}

fn float(stack: &Stack, index: i32) -> f32 {
    stack.number_lenient(index) as f32
}

macro_rules! reader {
    ($builder:ident, $name:literal, $read:ident) => {
        $builder = $builder.method($name, |this, stack| {
            let v = this.0.borrow_mut().$read();
            stack.push_number(v as f64);
            Ok(1)
        });
    };
}

macro_rules! writer {
    ($builder:ident, $name:literal, $write:ident, $convert:expr_2021) => {
        $builder = $builder.method($name, |this, stack| {
            let convert: fn(&Stack) -> _ = $convert;
            this.0.borrow_mut().$write(convert(stack));
            Ok(0)
        });
    };
}

/// Registers `net_packet`.
pub fn register_net_packet(lua: &mut Lua) -> Result<(), String> {
    let mut b = lua
        .class::<ScriptPacket>("net_packet")
        .constructor(|_| Ok(ScriptPacket::default()));
    writer!(b, "w_begin", w_begin, |s| int(s, 2) as u16);
    reader!(b, "w_tell", w_tell);
    b = b.method("w_vec3", |this, stack| {
        let v = stack.get::<Fvector>(2).unwrap_or_default();
        this.0.borrow_mut().w_vec3(v);
        Ok(0)
    });
    writer!(b, "w_float", w_float, |s| float(s, 2));
    writer!(b, "w_u64", w_u64, |s| f64_to_u64(s.number_lenient(2)));
    writer!(b, "w_s64", w_s64, |s| s.number_lenient(2) as i64);
    writer!(b, "w_u32", w_u32, |s| noolith_data::cpp::f64_to_u32(
        s.number_lenient(2)
    ));
    writer!(b, "w_s32", w_s32, |s| int(s, 2));
    writer!(b, "w_u16", w_u16, |s| int(s, 2) as u16);
    writer!(b, "w_s16", w_s16, |s| int(s, 2) as i16);
    writer!(b, "w_u8", w_u8, |s| int(s, 2) as u8);
    writer!(b, "w_s8", w_s8, |s| int(s, 2) as i8);
    writer!(b, "w_bool", w_bool, |s| s.boolean(2));
    b = b.method("w_float_q16", |this, stack| {
        this.0
            .borrow_mut()
            .w_float_q16(float(stack, 2), float(stack, 3), float(stack, 4));
        Ok(0)
    });
    b = b.method("w_float_q8", |this, stack| {
        this.0
            .borrow_mut()
            .w_float_q8(float(stack, 2), float(stack, 3), float(stack, 4));
        Ok(0)
    });
    writer!(b, "w_angle16", w_angle16, |s| float(s, 2));
    writer!(b, "w_angle8", w_angle8, |s| float(s, 2));
    b = b.method("w_dir", |this, stack| {
        let v = stack.get::<Fvector>(2).unwrap_or_default();
        this.0.borrow_mut().w_dir(v);
        Ok(0)
    });
    b = b.method("w_sdir", |this, stack| {
        let v = stack.get::<Fvector>(2).unwrap_or_default();
        this.0.borrow_mut().w_sdir(v);
        Ok(0)
    });
    b = b.method("w_stringZ", |this, stack| {
        let text = stack.string_lenient(2);
        this.0.borrow_mut().w_string_z(&text);
        Ok(0)
    });
    // `out_value`: the position comes back.
    reader!(b, "w_chunk_open8", w_chunk_open8);
    writer!(b, "w_chunk_close8", w_chunk_close8, |s| {
        noolith_data::cpp::f64_to_u32(s.number_lenient(2))
    });
    reader!(b, "w_chunk_open16", w_chunk_open16);
    writer!(b, "w_chunk_close16", w_chunk_close16, |s| {
        noolith_data::cpp::f64_to_u32(s.number_lenient(2))
    });
    writer!(b, "r_seek", r_seek, |s| noolith_data::cpp::f64_to_u32(
        s.number_lenient(2)
    ));
    reader!(b, "r_tell", r_tell);
    b = b.method("r_vec3", |this, stack| {
        let v = this.0.borrow_mut().r_vec3();
        let _ = stack.put(2, v);
        stack.push_object(v)?;
        Ok(1)
    });
    b = b.method("r_bool", |this, stack| {
        let v = this.0.borrow_mut().r_bool();
        stack.push_bool(v);
        Ok(1)
    });
    reader!(b, "r_float", r_float);
    reader!(b, "r_u64", r_u64);
    reader!(b, "r_s64", r_s64);
    reader!(b, "r_u32", r_u32);
    reader!(b, "r_s32", r_s32);
    reader!(b, "r_u16", r_u16);
    reader!(b, "r_s16", r_s16);
    reader!(b, "r_u8", r_u8);
    reader!(b, "r_s8", r_s8);
    b = b.method("r_float_q16", |this, stack| {
        let v = this
            .0
            .borrow_mut()
            .r_float_q16(float(stack, 2), float(stack, 3));
        stack.push_number(v as f64);
        Ok(1)
    });
    b = b.method("r_float_q8", |this, stack| {
        let v = this
            .0
            .borrow_mut()
            .r_float_q8(float(stack, 2), float(stack, 3));
        stack.push_number(v as f64);
        Ok(1)
    });
    reader!(b, "r_angle16", r_angle16);
    reader!(b, "r_angle8", r_angle8);
    b = b.method("r_dir", |this, stack| {
        let v = this.0.borrow_mut().r_dir();
        let _ = stack.put(2, v);
        stack.push_object(v)?;
        Ok(1)
    });
    b = b.method("r_sdir", |this, stack| {
        let v = this.0.borrow_mut().r_sdir();
        let _ = stack.put(2, v);
        stack.push_object(v)?;
        Ok(1)
    });
    b = b.method("r_stringZ", |this, stack| {
        let text = this.0.borrow_mut().r_string_z();
        stack.push(&crate::state::Value::Str(text));
        Ok(1)
    });
    reader!(b, "r_elapsed", r_elapsed);
    writer!(
        b,
        "r_advance",
        r_skip,
        |s| noolith_data::cpp::f64_to_u32(s.number_lenient(2)) as usize
    );
    b = b.method("r_eof", |this, stack| {
        let v = this.0.borrow().r_eof();
        stack.push_bool(v);
        Ok(1)
    });
    b.register()
}
