//! Sandboxed LuaFileSystem (`lfs`) implementation for Anomaly (`require("lfs")`).
//!
//! All file and directory queries/mutations go through [`Core`]'s lexical
//! sandbox resolver and [`Host`] methods: reads are confined to `{appdata_dir,
//! saves_dir, data_dir}` and writes strictly to `{appdata_dir, saves_dir}`.
//! Process-wide `std::env::set_current_dir` is never called; `lfs.currentdir`
//! and `lfs.chdir` operate on a per-[`Core`] virtual working directory.

use crate::engine::{Core, FsMetadata};
use crate::engine_class::ScriptClass;
use crate::ffi::*;
use crate::state::{Lua, Stack, Value, push_function};
use noolith_data::text::{from_game_bytes, to_game_bytes};

/// Directory iterator object returned as the second value of `lfs.dir(path)`.
pub struct LfsDir {
    entries: Vec<String>,
    cursor: usize,
    closed: bool,
}

impl ScriptClass for LfsDir {}

impl LfsDir {
    fn next_entry(&mut self) -> Option<String> {
        if self.closed || self.cursor >= self.entries.len() {
            self.closed = true;
            return None;
        }
        let name = self.entries[self.cursor].clone();
        self.cursor += 1;
        Some(name)
    }
}

fn raw_path_arg(stack: &Stack, idx: i32) -> Option<String> {
    match stack.value(idx) {
        Value::Str(s) => Some(s),
        _ => None,
    }
}

fn push_nil_err(stack: &mut Stack, msg: &str) -> Result<i32, String> {
    stack.push(&Value::Nil);
    stack.push(&Value::Str(msg.to_string()));
    stack.push_number(2.0);
    Ok(3)
}

fn push_attr_field(stack: &mut Stack, meta: &FsMetadata, name: &str) -> bool {
    match name {
        "mode" => stack.push(&Value::Str(
            if meta.is_dir { "directory" } else { "file" }.to_string(),
        )),
        "size" => stack.push_number(meta.size as f64),
        "modification" => stack.push_number(meta.modified_unix_secs as f64),
        "access" => stack.push_number(meta.accessed_unix_secs as f64),
        "change" => stack.push_number(meta.created_unix_secs as f64),
        "permissions" => stack.push(&Value::Str(
            if meta.readonly {
                "r--r--r--"
            } else {
                "rw-rw-rw-"
            }
            .to_string(),
        )),
        "dev" | "ino" | "uid" | "gid" | "rdev" => stack.push_number(0.0),
        "nlink" => stack.push_number(1.0),
        _ => return false,
    }
    true
}

fn fill_attr_table(stack: &mut Stack, tbl_idx: i32, meta: &FsMetadata) {
    let l = stack.l;
    let mode = if meta.is_dir { "directory" } else { "file" };
    let perms = if meta.readonly {
        "r--r--r--"
    } else {
        "rw-rw-rw-"
    };
    // SAFETY: `tbl_idx` is a positive index of a table on `l`.
    unsafe {
        let mode_b = mode.as_bytes();
        lua_pushlstring(l, mode_b.as_ptr().cast(), mode_b.len());
        lua_setfield(l, tbl_idx, c"mode".as_ptr());

        lua_pushnumber(l, meta.size as f64);
        lua_setfield(l, tbl_idx, c"size".as_ptr());

        lua_pushnumber(l, meta.modified_unix_secs as f64);
        lua_setfield(l, tbl_idx, c"modification".as_ptr());

        lua_pushnumber(l, meta.accessed_unix_secs as f64);
        lua_setfield(l, tbl_idx, c"access".as_ptr());

        lua_pushnumber(l, meta.created_unix_secs as f64);
        lua_setfield(l, tbl_idx, c"change".as_ptr());

        let perm_b = perms.as_bytes();
        lua_pushlstring(l, perm_b.as_ptr().cast(), perm_b.len());
        lua_setfield(l, tbl_idx, c"permissions".as_ptr());

        lua_pushnumber(l, 0.0);
        lua_setfield(l, tbl_idx, c"dev".as_ptr());
        lua_pushnumber(l, 0.0);
        lua_setfield(l, tbl_idx, c"ino".as_ptr());
        lua_pushnumber(l, 1.0);
        lua_setfield(l, tbl_idx, c"nlink".as_ptr());
        lua_pushnumber(l, 0.0);
        lua_setfield(l, tbl_idx, c"uid".as_ptr());
        lua_pushnumber(l, 0.0);
        lua_setfield(l, tbl_idx, c"gid".as_ptr());
        lua_pushnumber(l, 0.0);
        lua_setfield(l, tbl_idx, c"rdev".as_ptr());
    }
}

fn query_metadata(core: &Core, raw_path: &str) -> Result<FsMetadata, String> {
    let candidates = core.resolve_sandbox_read_candidates(raw_path)?;
    for candidate in &candidates {
        if let Some(meta) = core.host().fs_metadata(candidate) {
            return Ok(meta);
        }
        if core.host().file_exists(candidate) {
            let size = core
                .host()
                .read_file(candidate)
                .map_or(0, |b| b.len() as u64);
            return Ok(FsMetadata {
                is_dir: false,
                size,
                modified_unix_secs: 0,
                accessed_unix_secs: 0,
                created_unix_secs: 0,
                readonly: true,
            });
        }
        if !core.host().list_files(candidate, "*").is_empty() {
            return Ok(FsMetadata {
                is_dir: true,
                size: 0,
                modified_unix_secs: 0,
                accessed_unix_secs: 0,
                created_unix_secs: 0,
                readonly: true,
            });
        }
    }
    Err(format!(
        "cannot obtain information from file '{raw_path}': No such file or directory"
    ))
}

fn lfs_attributes(stack: &mut Stack) -> Result<i32, String> {
    let Some(core) = stack.core() else {
        return push_nil_err(stack, "no script engine core");
    };
    let Some(path) = raw_path_arg(stack, 1) else {
        return push_nil_err(stack, "bad argument #1 to 'attributes' (string expected)");
    };
    let meta = match query_metadata(core, &path) {
        Ok(m) => m,
        Err(err) => return push_nil_err(stack, &err),
    };
    if stack.top() >= 2 {
        let l = stack.l;
        // SAFETY: `l` is live; checking whether arg 2 is a string or destination table.
        let is_tbl = unsafe { lua_istable(l, 2) };
        if is_tbl {
            fill_attr_table(stack, 2, &meta);
            stack.push_copy(2);
            return Ok(1);
        }
        if let Value::Str(aname) = stack.value(2) {
            if push_attr_field(stack, &meta, &aname) {
                return Ok(1);
            }
            return push_nil_err(stack, &format!("invalid attribute name '{aname}'"));
        }
    }
    let l = stack.l;
    // SAFETY: creating attribute table on `l`.
    let tbl_idx = unsafe {
        lua_createtable(l, 0, 12);
        lua_gettop(l)
    };
    fill_attr_table(stack, tbl_idx, &meta);
    Ok(1)
}

fn dir_iter_step(stack: &mut Stack) -> Result<i32, String> {
    // Called as `iter_fn(dir_obj)` in `for f in lfs.dir(p) do`.
    let next = stack
        .with_mut(1, |d: &mut LfsDir| d.next_entry())
        .ok()
        .flatten();
    match next {
        Some(name) => {
            stack.push(&Value::Str(name));
            Ok(1)
        }
        None => {
            stack.push(&Value::Nil);
            Ok(1)
        }
    }
}

fn lfs_dir(stack: &mut Stack) -> Result<i32, String> {
    let Some(core) = stack.core() else {
        return Err("lfs.dir: no script engine core".to_string());
    };
    let Some(raw_path) = raw_path_arg(stack, 1) else {
        return Err("bad argument #1 to 'dir' (string expected)".to_string());
    };
    let candidates = core.resolve_sandbox_read_candidates(&raw_path)?;
    let mut names = std::collections::BTreeSet::new();
    let mut any_found = false;
    for candidate in &candidates {
        if let Ok(entries) = core.host().fs_read_dir(candidate) {
            any_found = true;
            for e in entries {
                if e.name != "." && e.name != ".." && !e.name.is_empty() {
                    names.insert(e.name);
                }
            }
        }
        let listed = core.host().list_files(candidate, "*");
        if !listed.is_empty() {
            any_found = true;
            for f in listed {
                if f != "." && f != ".." && !f.is_empty() {
                    names.insert(f);
                }
            }
        }
    }
    if !any_found {
        for candidate in &candidates {
            if core.host().fs_metadata(candidate).is_some_and(|m| m.is_dir) {
                any_found = true;
                break;
            }
        }
    }
    if !any_found {
        return Err(format!("cannot open {raw_path}: No such file or directory"));
    }
    let mut entries = Vec::with_capacity(2 + names.len());
    entries.push(".".to_string());
    entries.push("..".to_string());
    entries.extend(names);

    // SAFETY: pushing iterator C closure and `LfsDir` instance object.
    unsafe {
        push_function(stack.l, dir_iter_step);
    }
    stack.push_object(LfsDir {
        entries,
        cursor: 0,
        closed: false,
    })?;
    Ok(2)
}

fn lfs_mkdir(stack: &mut Stack) -> Result<i32, String> {
    let Some(core) = stack.core() else {
        return push_nil_err(stack, "no script engine core");
    };
    let Some(raw) = raw_path_arg(stack, 1) else {
        return push_nil_err(stack, "bad argument #1 to 'mkdir' (string expected)");
    };
    let resolved = match core.resolve_sandbox_write(&raw) {
        Ok(p) => p,
        Err(e) => return push_nil_err(stack, &e),
    };
    match core.host().fs_mkdir(&resolved) {
        Ok(()) => {
            stack.push_bool(true);
            Ok(1)
        }
        Err(e) => push_nil_err(stack, &e),
    }
}

fn lfs_rmdir(stack: &mut Stack) -> Result<i32, String> {
    let Some(core) = stack.core() else {
        return push_nil_err(stack, "no script engine core");
    };
    let Some(raw) = raw_path_arg(stack, 1) else {
        return push_nil_err(stack, "bad argument #1 to 'rmdir' (string expected)");
    };
    let resolved = match core.resolve_sandbox_write(&raw) {
        Ok(p) => p,
        Err(e) => return push_nil_err(stack, &e),
    };
    match core.host().fs_rmdir(&resolved) {
        Ok(()) => {
            stack.push_bool(true);
            Ok(1)
        }
        Err(e) => push_nil_err(stack, &e),
    }
}

fn lfs_currentdir(stack: &mut Stack) -> Result<i32, String> {
    let Some(core) = stack.core() else {
        return push_nil_err(stack, "no script engine core");
    };
    stack.push(&Value::Str(core.virtual_cwd()));
    Ok(1)
}

fn lfs_chdir(stack: &mut Stack) -> Result<i32, String> {
    let Some(core) = stack.core() else {
        return push_nil_err(stack, "no script engine core");
    };
    let Some(raw) = raw_path_arg(stack, 1) else {
        return push_nil_err(stack, "bad argument #1 to 'chdir' (string expected)");
    };
    let candidates = match core.resolve_sandbox_read_candidates(&raw) {
        Ok(c) => c,
        Err(e) => return push_nil_err(stack, &e),
    };
    for candidate in candidates {
        let is_dir = core
            .host()
            .fs_metadata(&candidate)
            .is_some_and(|m| m.is_dir)
            || !core.host().list_files(&candidate, "*").is_empty()
            || candidate == core.data_dir();
        if is_dir {
            core.set_virtual_cwd(&candidate);
            stack.push_bool(true);
            return Ok(1);
        }
    }
    push_nil_err(
        stack,
        &format!("Unable to change working directory to '{raw}'"),
    )
}

fn lfs_touch(stack: &mut Stack) -> Result<i32, String> {
    let Some(core) = stack.core() else {
        return push_nil_err(stack, "no script engine core");
    };
    let Some(raw) = raw_path_arg(stack, 1) else {
        return push_nil_err(stack, "bad argument #1 to 'touch' (string expected)");
    };
    let resolved = match core.resolve_sandbox_write(&raw) {
        Ok(p) => p,
        Err(e) => return push_nil_err(stack, &e),
    };
    let atime = (stack.top() >= 2 && matches!(stack.value(2), Value::Number(_)))
        .then(|| stack.number_lenient(2).max(0.0) as u64);
    let mtime = if stack.top() >= 3 && matches!(stack.value(3), Value::Number(_)) {
        Some(stack.number_lenient(3).max(0.0) as u64)
    } else {
        atime
    };
    match core.host().fs_touch(&resolved, atime, mtime) {
        Ok(()) => {
            stack.push_bool(true);
            Ok(1)
        }
        Err(e) => push_nil_err(stack, &e),
    }
}

fn lfs_noop_true(stack: &mut Stack) -> Result<i32, String> {
    stack.push_bool(true);
    Ok(1)
}

fn lfs_setmode(stack: &mut Stack) -> Result<i32, String> {
    stack.push_bool(true);
    stack.push(&Value::Str("binary".to_string()));
    Ok(2)
}

fn lfs_lock_dir(stack: &mut Stack) -> Result<i32, String> {
    let l = stack.l;
    // SAFETY: creating `{ free = function() end }` lock handle table.
    unsafe {
        lua_createtable(l, 0, 1);
        push_function(l, |_| Ok(0));
        lua_setfield(l, -2, c"free".as_ptr());
    }
    Ok(1)
}

fn push_lfs_table(l: *mut lua_State) {
    // SAFETY: `l` is a live state with room on its stack.
    unsafe {
        lua_createtable(l, 0, 14);
        let ver = to_game_bytes("LuaFileSystem 1.8.0");
        lua_pushlstring(l, ver.as_ptr().cast(), ver.len());
        lua_setfield(l, -2, c"_VERSION".as_ptr());

        for (name, func) in [
            (
                c"attributes",
                lfs_attributes as fn(&mut Stack) -> Result<i32, String>,
            ),
            (c"symlinkattributes", lfs_attributes),
            (c"dir", lfs_dir),
            (c"mkdir", lfs_mkdir),
            (c"rmdir", lfs_rmdir),
            (c"currentdir", lfs_currentdir),
            (c"chdir", lfs_chdir),
            (c"touch", lfs_touch),
            (c"lock", lfs_noop_true),
            (c"unlock", lfs_noop_true),
            (c"lock_dir", lfs_lock_dir),
            (c"setmode", lfs_setmode),
        ] {
            push_function(l, func);
            lua_setfield(l, -2, name.as_ptr());
        }
    }
}

fn preload_lfs(stack: &mut Stack) -> Result<i32, String> {
    let _ = from_game_bytes(b"");
    push_lfs_table(stack.l);
    // SAFETY: also expose `lfs` in `_G`.
    unsafe {
        lua_pushvalue(stack.l, -1);
        lua_setfield(stack.l, LUA_GLOBALSINDEX, c"lfs".as_ptr());
    }
    Ok(1)
}

/// Registers `LfsDir`, global `lfs`, and `package.preload["lfs"]`.
pub fn register_lfs(lua: &mut Lua) {
    let _ = lua
        .class::<LfsDir>("__noolith_lfs_dir")
        .method("next", |this, s| match this.next_entry() {
            Some(name) => {
                s.push(&Value::Str(name));
                Ok(1)
            }
            None => {
                s.push(&Value::Nil);
                Ok(1)
            }
        })
        .method("close", |this, _| {
            this.closed = true;
            Ok(0)
        })
        .register();

    let l = lua.raw();
    // SAFETY: `l` is the engine's live Lua state during initialization.
    unsafe {
        let top = lua_gettop(l);
        push_lfs_table(l);
        lua_setfield(l, LUA_GLOBALSINDEX, c"lfs".as_ptr());

        lua_getfield(l, LUA_GLOBALSINDEX, c"package".as_ptr());
        if lua_istable(l, -1) {
            lua_getfield(l, -1, c"preload".as_ptr());
            if lua_istable(l, -1) {
                push_function(l, preload_lfs);
                lua_setfield(l, -2, c"lfs".as_ptr());
            }
        }
        lua_settop(l, top);
    }
}
