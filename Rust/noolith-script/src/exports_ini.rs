//! `ini_file` as the scripts see it (`ScriptIni.h` and `ExportIni` in
//! ScriptExports.cpp; OpenXRay xrServerEntities/script_ini_file.cpp): an ini
//! the engine opened from the configs folder, one it was given (`system_ini`, a
//! server object's `spawn_ini`), or one made from text (`create_ini_file`).

use crate::engine::SharedIni;
use crate::engine_class::ScriptClass;
use crate::exports::runtime_error;
use crate::state::{Lua, Stack, Value};
use noolith_data::ini::Ini;
use noolith_data::text::{atof, strtol};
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

    /// Returns the value of a line that has to be there.
    fn value(&self, section: Option<&str>, line: Option<&str>) -> Result<Option<String>, String> {
        let ini = self.ini.borrow();
        let Some(section) = section.filter(|s| ini.section_exist(s)) else {
            return Err(runtime_error(&format!(
                "Cannot find section {}",
                section.unwrap_or("(nil)")
            )));
        };
        let Some(line) = line.filter(|l| ini.line_exist(section, l)) else {
            return Err(runtime_error(&format!(
                "Cannot find line {} in [{}]",
                line.unwrap_or("(nil)"),
                section
            )));
        };
        Ok(ini.read_string(section, line).map(str::to_string))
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

/// Returns the section and the line a reader was called with, and the value
/// there.
fn read(this: &mut ScriptIni, stack: &mut Stack) -> Result<Option<String>, String> {
    let (section, line) = (text(stack, 2), text(stack, 3));
    this.value(section.as_deref(), line.as_deref())
}

fn open(stack: &mut Stack) -> Result<ScriptIni, String> {
    // `ini_file("misc\\file.ltx")` is from the configs folder ($game_config$), and
    // `ini_file("$game_config$", "misc\\file.ltx")` is the same.
    let file = if stack.top() >= 3 {
        text(stack, 3)
    } else {
        text(stack, 2)
    }
    .unwrap_or_default();
    Ok(ScriptIni::new(
        stack
            .core()
            .map_or_else(Ini::new, |core| core.open_config(&file)),
    ))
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
        .method("r_bool", |this, s| { let value = read(this, s)?; s.push_bool(value.is_some_and(|v| Ini::is_bool(&v))); Ok(1) })
        .method("r_u32", |this, s| { let value = read(this, s)?; s.push_number(f64::from(value.map_or(0, |v| strtol(&v).0 as u32))); Ok(1) })
        .method("r_s32", |this, s| { let value = read(this, s)?; s.push_number(f64::from(value.map_or(0, |v| strtol(&v).0))); Ok(1) })
        .method("r_float", |this, s| { let value = read(this, s)?; s.push_number(f64::from(value.map_or(0.0, |v| atof(&v) as f32))); Ok(1) })
        .method("r_clsid", |this, s| {
            let value = read(this, s)?;
            let clsid = match (s.core(), value) {
                (Some(core), Some(value)) => core.factory().script_clsid(crate::factory::make_clsid(&value)),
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
            let found = ini.read_line(section, noolith_data::cpp::f64_to_int(index)).map(|item| (item.name.clone(), if item.has_value { item.value.clone() } else { String::new() }));
            drop(ini);
            s.push_bool(found.is_some());
            let (name, value) = found.unwrap_or_default();
            s.push(&Value::Str(name));
            s.push(&Value::Str(value));
            Ok(3)
        })
        .method("w_string", |this, s| {
            let (section, line, value) = (text(s, 2).unwrap_or_default(), text(s, 3).unwrap_or_default(), text(s, 4).unwrap_or_default());
            this.ini.borrow_mut().write_string(&section, &line, &value);
            Ok(0)
        })
        .method("remove_line", |this, s| {
            let (section, line) = (text(s, 2).unwrap_or_default(), text(s, 3).unwrap_or_default());
            this.ini.borrow_mut().remove_line(&section, &line);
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
