//! `ini_file` as the scripts see it (`ScriptIni.h` and `ExportIni` in
//! ScriptExports.cpp; OpenXRay xrServerEntities/script_ini_file.cpp): an ini
//! the engine opened from the configs folder, one it was given (`system_ini`, a
//! server object's `spawn_ini`), or one made from text (`create_ini_file`).

use crate::engine::SharedIni;
use crate::engine_class::ScriptClass;
use crate::exports::runtime_error;
use crate::ffi::*;
use crate::math::Fvector;
use crate::state::{Lua, Stack, Value};
use noolith_data::cpp::{f64_to_i32, f64_to_u32};
use noolith_data::ini::{Ini, get_item};
use noolith_data::text::{atof, strtol, to_game_bytes};
use std::cell::RefCell;
use std::rc::Rc;

/// `CScriptIniFile`.
#[derive(Clone)]
pub struct ScriptIni {
    pub ini: SharedIni,
}

impl ScriptClass for ScriptIni {}

impl ScriptIni {
    pub fn new(ini: Ini) -> ScriptIni {
        ScriptIni {
            ini: Rc::new(RefCell::new(ini)),
        }
    }

    /// Borrows the value of a line that has to be there in a single INI pass.
    fn with_value<R>(
        &self,
        section: Option<&str>,
        line: Option<&str>,
        f: impl FnOnce(Option<&str>) -> R,
    ) -> Result<R, String> {
        let ini = self.ini.borrow();
        let Some(section) = section else {
            return Err(runtime_error("Cannot find section (nil)"));
        };
        let Some(line) = line else {
            if !ini.section_exist(section) {
                return Err(runtime_error(&format!("Cannot find section {section}")));
            }
            return Err(runtime_error(&format!(
                "Cannot find line (nil) in [{section}]"
            )));
        };
        match ini.try_read_str(section, line) {
            Ok(val) => Ok(f(val)),
            Err(false) => Err(runtime_error(&format!("Cannot find section {section}"))),
            Err(true) => Err(runtime_error(&format!(
                "Cannot find line {line} in [{section}]"
            ))),
        }
    }
}

/// Returns a text argument as luabind gives a `const char*`: nil is no text.
fn text(stack: &mut Stack, index: i32) -> Option<String> {
    match stack.value(index) {
        Value::Str(s) => Some(s),
        Value::Number(_) => Some(stack.describe(index)),
        _ => None,
    }
}

fn push_text(stack: &mut Stack, value: Option<String>) -> Result<i32, String> {
    stack.push(&value.map_or(Value::Nil, Value::Str));
    Ok(1)
}

fn read_with<R>(
    this: &mut ScriptIni,
    stack: &mut Stack,
    f: impl FnOnce(Option<&str>) -> R,
) -> Result<R, String> {
    let (section, line) = (text(stack, 2), text(stack, 3));
    this.with_value(section.as_deref(), line.as_deref(), f)
}

/// Returns the section and the line a reader was called with, and the value
/// there.
fn read(this: &mut ScriptIni, stack: &mut Stack) -> Result<Option<String>, String> {
    read_with(this, stack, |v| v.map(str::to_string))
}

fn open(stack: &mut Stack) -> Result<ScriptIni, String> {
    // Supports:
    //   `ini_file("misc\\file.ltx")` -> configs folder, readonly = true
    //   `ini_file("$game_config$", "misc\\file.ltx")` -> alias + fname (2 strings)
    //   `ini_file("appdata\\axr_options.ltx", false[, load])` -> Anomaly `ini_file_ex`
    let top = stack.top();
    let two_strings = top >= 3 && matches!(stack.value(3), Value::Str(_));
    let (file, readonly, load) = if two_strings {
        let alias = text(stack, 2);
        let rel = text(stack, 3).unwrap_or_default();
        let ro = if top >= 4 && matches!(stack.value(4), Value::Bool(_)) {
            stack.boolean(4)
        } else {
            true
        };
        let path = match (stack.core(), alias.as_deref()) {
            (Some(core), Some(a)) if a != "$game_config$" => {
                let root = core.fs_root(Some(a));
                if root.is_empty() {
                    rel
                } else {
                    format!("{root}{rel}")
                }
            }
            _ => rel,
        };
        (path, ro, true)
    } else {
        let f = text(stack, 2).unwrap_or_default();
        let ro = if top >= 3 && matches!(stack.value(3), Value::Bool(_)) {
            stack.boolean(3)
        } else {
            true
        };
        let ld = if top >= 4 && matches!(stack.value(4), Value::Bool(_)) {
            stack.boolean(4)
        } else {
            true
        };
        (f, ro, ld)
    };
    let mut ini = stack
        .core()
        .map_or_else(Ini::new, |core| core.open_ini_path(&file, load));
    ini.set_readonly(readonly);
    Ok(ScriptIni::new(ini))
}

fn write_ini_value(this: &mut ScriptIni, stack: &mut Stack, value: String) -> Result<i32, String> {
    let section = text(stack, 2).unwrap_or_default();
    let line = text(stack, 3).unwrap_or_default();
    this.ini.borrow_mut().write_string(&section, &line, &value);
    Ok(0)
}

fn save_ini_to(
    this: &mut ScriptIni,
    stack: &mut Stack,
    new_path: Option<String>,
) -> Result<i32, String> {
    let Some(core) = stack.core() else {
        stack.push_bool(false);
        return Ok(1);
    };
    let (target_raw, content) = {
        let mut ini = this.ini.borrow_mut();
        if let Some(p) = new_path.filter(|p| !p.is_empty()) {
            ini.set_file_name(&p);
        }
        (ini.file_name().to_string(), ini.to_ltx_string())
    };
    if target_raw.is_empty() {
        stack.push_bool(false);
        return Ok(1);
    }
    let ok = core
        .resolve_sandbox_write(&target_raw)
        .and_then(|resolved| {
            core.host()
                .write_file_bytes(&resolved, &to_game_bytes(&content))
        })
        .is_ok();
    stack.push_bool(ok);
    Ok(1)
}

/// Registers `ini_file`, `system_ini`, `game_ini` and `create_ini_file`.
pub fn register_ini(lua: &mut Lua) -> Result<(), String> {
    lua.class::<ScriptIni>("ini_file")
        .constructor(open)
        .method("fname", |this, s| { let name = this.ini.borrow().file_name().to_string(); push_text(s, Some(name)) })
        .method("section_exist", |this, s| { let section = text(s, 2); s.push_bool(section.is_some_and(|section| this.ini.borrow().section_exist(&section))); Ok(1) })
        .method("line_exist", |this, s| {
            let (section, line) = (text(s, 2), text(s, 3));
            let exists = matches!((section, line), (Some(section), Some(line)) if this.ini.borrow().line_exist(&section, &line));
            s.push_bool(exists);
            Ok(1)
        })
        .method("line_count", |this, s| {
            // `R_ASSERT3_CURE`: a missing section counts as empty.
            let section = text(s, 2);
            let ini = this.ini.borrow();
            let count = section.filter(|section| ini.section_exist(section)).map_or(0, |section| ini.line_count(&section));
            s.push_number(f64::from(count));
            Ok(1)
        })
        .method("section_count", |this, s| { s.push_number(f64::from(this.ini.borrow().section_count())); Ok(1) })
        .method("r_string", |this, s| { let value = read(this, s)?; push_text(s, value) })
        .method("r_string_wq", string_without_quotes)
        .method("r_string_wb", string_without_quotes)
        .method("r_bool", |this, s| { let v = read_with(this, s, |v| v.is_some_and(Ini::is_bool))?; s.push_bool(v); Ok(1) })
        .method("r_u32", |this, s| { let v = read_with(this, s, |v| v.map_or(0, |v| strtol(v).0 as u32))?; s.push_number(f64::from(v)); Ok(1) })
        .method("r_s32", |this, s| { let v = read_with(this, s, |v| v.map_or(0, |v| strtol(v).0))?; s.push_number(f64::from(v)); Ok(1) })
        .method("r_float", |this, s| { let v = read_with(this, s, |v| v.map_or(0.0, |v| atof(v) as f32))?; s.push_number(f64::from(v)); Ok(1) })
        .method("r_clsid", |this, s| {
            let raw = read_with(this, s, |v| v.map(crate::factory::make_clsid))?;
            let clsid = match (s.core(), raw) {
                (Some(core), Some(raw)) => core.factory().script_clsid(raw),
                _ => -1,
            };
            s.push_number(f64::from(clsid));
            Ok(1)
        })
        .method("r_line", |this, s| {
            // (section, line number) gives whether there is such a line, its name and its
            // value.
            let section = text(s, 2);
            let index = s.number_lenient(3);
            let ini = this.ini.borrow();
            let Some(section) = section.as_deref().filter(|section| ini.section_exist(section)) else { return Err(runtime_error(&format!("Cannot find section {}", section.as_deref().unwrap_or("(nil)")))) };
            let found = ini.read_line(section, noolith_data::cpp::f64_to_i32(index)).map(|item| (item.name.clone(), if item.has_value { item.value.clone() } else { String::new() }));
            drop(ini);
            s.push_bool(found.is_some());
            let (name, value) = found.unwrap_or_default();
            s.push(&Value::Str(name));
            s.push(&Value::Str(value));
            Ok(3)
        })
        .method("w_string", |this, s| {
            let value = text(s, 4).unwrap_or_default();
            write_ini_value(this, s, value)
        })
        .method("w_bool", |this, s| {
            let v = if s.boolean(4) { "true" } else { "false" }.to_string();
            write_ini_value(this, s, v)
        })
        .method("w_u8", |this, s| {
            let v = (f64_to_u32(s.number_lenient(4)) as u8).to_string();
            write_ini_value(this, s, v)
        })
        .method("w_u16", |this, s| {
            let v = (f64_to_u32(s.number_lenient(4)) as u16).to_string();
            write_ini_value(this, s, v)
        })
        .method("w_u32", |this, s| {
            let v = f64_to_u32(s.number_lenient(4)).to_string();
            write_ini_value(this, s, v)
        })
        .method("w_s8", |this, s| {
            let v = (f64_to_i32(s.number_lenient(4)) as i8).to_string();
            write_ini_value(this, s, v)
        })
        .method("w_s16", |this, s| {
            let v = (f64_to_i32(s.number_lenient(4)) as i16).to_string();
            write_ini_value(this, s, v)
        })
        .method("w_s32", |this, s| {
            let v = f64_to_i32(s.number_lenient(4)).to_string();
            write_ini_value(this, s, v)
        })
        .method("w_float", |this, s| {
            let n = s.number_lenient(4) as f32;
            let v = if n.is_finite() { format!("{n}") } else { "0".to_string() };
            write_ini_value(this, s, v)
        })
        .method("w_vector", |this, s| {
            let v = s.get::<Fvector>(4).unwrap_or_default();
            write_ini_value(this, s, format!("{},{},{}", v.x, v.y, v.z))
        })
        .method("r_u8", |this, s| {
            let v = read_with(this, s, |v| v.map_or(0, |v| strtol(v).0 as u8))?;
            s.push_number(f64::from(v));
            Ok(1)
        })
        .method("r_u16", |this, s| {
            let v = read_with(this, s, |v| v.map_or(0, |v| strtol(v).0 as u16))?;
            s.push_number(f64::from(v));
            Ok(1)
        })
        .method("r_s8", |this, s| {
            let v = read_with(this, s, |v| v.map_or(0, |v| strtol(v).0 as i8))?;
            s.push_number(f64::from(v));
            Ok(1)
        })
        .method("r_s16", |this, s| {
            let v = read_with(this, s, |v| v.map_or(0, |v| strtol(v).0 as i16))?;
            s.push_number(f64::from(v));
            Ok(1)
        })
        .method("r_vector", |this, s| {
            let value = read(this, s)?.unwrap_or_default();
            let v = Fvector::new(
                atof(&get_item(&value, 0, ',')) as f32,
                atof(&get_item(&value, 1, ',')) as f32,
                atof(&get_item(&value, 2, ',')) as f32,
            );
            s.push_object(v)?;
            Ok(1)
        })
        .method("r_bool_ex", |this, s| {
            let (sec, line) = (text(s, 2), text(s, 3));
            let default = s.top() >= 4 && s.boolean(4);
            let ini = this.ini.borrow();
            let res = match (sec.as_deref(), line.as_deref()) {
                (Some(sec), Some(line)) if ini.line_exist(sec, line) => {
                    ini.read_string(sec, line).is_some_and(Ini::is_bool)
                }
                _ => default,
            };
            s.push_bool(res);
            Ok(1)
        })
        .method("r_string_ex", |this, s| {
            let (sec, line) = (text(s, 2), text(s, 3));
            let ini = this.ini.borrow();
            let found = match (sec.as_deref(), line.as_deref()) {
                (Some(sec), Some(line)) if ini.line_exist(sec, line) => {
                    ini.read_string(sec, line).map(str::to_string)
                }
                _ => None,
            };
            drop(ini);
            match found {
                Some(v) => push_text(s, Some(v)),
                None if s.top() >= 4 => {
                    s.push_copy(4);
                    Ok(1)
                }
                None => push_text(s, None),
            }
        })
        .method("r_float_ex", |this, s| {
            let (sec, line) = (text(s, 2), text(s, 3));
            let ini = this.ini.borrow();
            let found = match (sec.as_deref(), line.as_deref()) {
                (Some(sec), Some(line)) if ini.line_exist(sec, line) => {
                    ini.read_string(sec, line).map(|v| atof(v) as f32)
                }
                _ => None,
            };
            drop(ini);
            match found {
                Some(v) => {
                    s.push_number(f64::from(v));
                    Ok(1)
                }
                None if s.top() >= 4 => {
                    s.push_copy(4);
                    Ok(1)
                }
                None => push_text(s, None),
            }
        })
        .method("r_value", |this, s| {
            let (sec, line) = (text(s, 2), text(s, 3));
            let mode = if s.top() >= 4 { f64_to_i32(s.number_lenient(4)) } else { 0 };
            let ini = this.ini.borrow();
            let raw = match (sec.as_deref(), line.as_deref()) {
                (Some(sec), Some(line)) if ini.line_exist(sec, line) => {
                    Some(ini.read_string(sec, line).unwrap_or("").to_string())
                }
                _ => None,
            };
            drop(ini);
            let Some(v) = raw else {
                if s.top() >= 5 {
                    s.push_copy(5);
                } else {
                    s.push(&Value::Nil);
                }
                return Ok(1);
            };
            match mode {
                1 => s.push_bool(Ini::is_bool(&v)),
                2 => s.push_number(atof(&v)),
                _ => s.push(&Value::Str(v)),
            }
            Ok(1)
        })
        .method("readonly", |this, s| {
            s.push_bool(this.ini.borrow().is_readonly());
            Ok(1)
        })
        .method("set_readonly", |this, s| {
            this.ini.borrow_mut().set_readonly(s.boolean(2));
            Ok(0)
        })
        .method("set_override_names", |this, s| {
            this.ini.borrow_mut().set_override_names(s.boolean(2));
            Ok(0)
        })
        .method("save", |this, s| save_ini_to(this, s, None))
        .method("save_as", |this, s| {
            let new_path = text(s, 2);
            save_ini_to(this, s, new_path)
        })
        .method("section_for_each", |this, s| {
            let l = s.l;
            // SAFETY: verify arg 2 is a Lua function before iterating.
            let is_fn = unsafe { s.top() >= 2 && lua_isfunction(l, 2) };
            if !is_fn {
                return Ok(0);
            }
            // Snapshot section names and drop borrow BEFORE invoking Lua callback so
            // callbacks can freely read or mutate `self` without RefCell borrow panics.
            let names: Vec<String> = this
                .ini
                .borrow()
                .sections()
                .iter()
                .map(|sec| sec.name.clone())
                .collect();
            for name in names {
                let bytes = to_game_bytes(&name);
                // SAFETY: `l` is live; calling `callback(section_name)` with traceback.
                unsafe {
                    let top = lua_gettop(l);
                    lua_pushcclosure(l, crate::engine::traceback, 0);
                    lua_pushvalue(l, 2);
                    lua_pushlstring(l, bytes.as_ptr().cast(), bytes.len());
                    if lua_pcall(l, 1, 1, top + 1) != 0 {
                        let mut len = 0usize;
                        let ptr = lua_tolstring(l, -1, &mut len);
                        let err = if ptr.is_null() {
                            "section_for_each error".to_string()
                        } else {
                            noolith_data::text::from_game_bytes(std::slice::from_raw_parts(
                                ptr.cast::<u8>(),
                                len,
                            ))
                        };
                        lua_settop(l, top);
                        return Err(err);
                    }
                    let stop = lua_toboolean(l, -1) != 0;
                    lua_settop(l, top);
                    if stop {
                        break;
                    }
                }
            }
            Ok(0)
        })
        .method("collect_section", |this, s| {
            let sec = text(s, 2);
            let l = s.l;
            // SAFETY: creating Lua result table on `l`.
            unsafe { lua_newtable(l) };
            let out = s.top();
            let ini = this.ini.borrow();
            if let Some(found) = sec.as_deref().and_then(|name| ini.find_section(name)) {
                for item in &found.data {
                    let k = to_game_bytes(&item.name);
                    // SAFETY: populating `out` table with `item.name -> item.value | true`.
                    unsafe {
                        lua_pushlstring(l, k.as_ptr().cast(), k.len());
                        if item.has_value {
                            let v = to_game_bytes(&item.value);
                            lua_pushlstring(l, v.as_ptr().cast(), v.len());
                        } else {
                            lua_pushboolean(l, 1);
                        }
                        lua_rawset(l, out);
                    }
                }
            }
            Ok(1)
        })
        .method("remove_line", |this, s| {
            let (section, line) = (text(s, 2).unwrap_or_default(), text(s, 3).unwrap_or_default());
            this.ini.borrow_mut().remove_line(&section, &line);
            Ok(0)
        })
        .method("remove_section", |this, s| {
            let section = text(s, 2).unwrap_or_default();
            this.ini.borrow_mut().remove_section(&section);
            Ok(0)
        })
        .register()?;
    lua.register("system_ini", |s| {
        let Some(ini) = s.core().map(|core| core.system_ini()) else {
            return Ok(0);
        };
        s.push_object(ScriptIni { ini }).map(|()| 1)
    });
    lua.register("game_ini", |s| {
        let Some(ini) = s.core().map(|core| core.game_ini()) else {
            return Ok(0);
        };
        s.push_object(ScriptIni { ini }).map(|()| 1)
    });
    lua.register("create_ini_file", |s| {
        let source = text(s, 1).unwrap_or_default();
        let ini = s.core().map_or_else(
            || Ini::parse(&source, "", &noolith_data::ini::NoFiles),
            |core| core.parse_config(&source),
        );
        s.push_object(ScriptIni::new(ini)).map(|()| 1)
    });
    Ok(())
}

/// `r_string_wq` and `r_string_wb`: the value without the quotes round it.
fn string_without_quotes(this: &mut ScriptIni, stack: &mut Stack) -> Result<i32, String> {
    let mut out = read(this, stack)?.unwrap_or_default();
    if out.ends_with('"') {
        out.pop();
    }
    if out.starts_with('"') {
        out.remove(0);
    }
    push_text(stack, Some(out))
}
