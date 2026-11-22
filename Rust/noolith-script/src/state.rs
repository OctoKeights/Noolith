//! A Lua state and the two ways across its border: running Lua from Rust, and
//! calling Rust from Lua.
//!
//! The rule that keeps the border safe: **Lua errors never cross live Rust
//! values.** Lua code is run through protected calls only, so its errors come
//! back as `Err`. A Rust function given to Lua returns `Result`, and the
//! trampoline turns an `Err` (or a panic) into a Lua error itself, after
//! everything the function owned has been dropped. Please write exports as
//! ordinary Rust that never calls `lua_error`.

use crate::ffi::*;
use noolith_data::text::{from_game_bytes, to_game_bytes};
use std::ffi::{CString, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// A Lua value brought across to Rust. Text is a game string
/// (`noolith_data::text`).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Nil,
    Bool(bool),
    Number(f64),
    Str(String),
    /// A table, function, userdata or thread: left in Lua, and named by its type
    /// here.
    Other(&'static str),
}

/// A Rust function Lua can call. Its arguments are on the stack, and it pushes
/// its results and says how many. An `Err` becomes a Lua error with that
/// message.
pub type RustFunction = fn(stack: &mut Stack) -> Result<i32, String>;

/// The Lua stack as a called Rust function sees it.
pub struct Stack {
    pub(crate) l: *mut lua_State,
}

impl Stack {
    /// Returns how many arguments were passed (or values are on the stack).
    pub fn top(&self) -> i32 {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { lua_gettop(self.l) }
    }

    /// Returns the value at `index` (1 is the first argument).
    pub fn value(&self, index: i32) -> Value {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { value_at(self.l, index) }
    }

    /// Returns the number at `index`, or an error naming the argument if it isn't
    /// one.
    pub fn number(&self, index: i32) -> Result<f64, String> {
        match self.value(index) {
            Value::Number(n) => Ok(n),
            other => Err(format!(
                "argument {index}: a number expected, got {}",
                type_name(&other)
            )),
        }
    }

    /// Returns the string at `index`, or an error naming the argument if it isn't
    /// one.
    pub fn string(&self, index: i32) -> Result<String, String> {
        match self.value(index) {
            Value::Str(s) => Ok(s),
            other => Err(format!(
                "argument {index}: a string expected, got {}",
                type_name(&other)
            )),
        }
    }

    /// Returns the string at `index` as luabind takes a `const char*`
    /// (`lua_tostring`): a number is its text, and anything else is no string.
    pub fn string_lenient(&self, index: i32) -> String {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe {
            if lua_type(self.l, index) != LUA_TSTRING && lua_type(self.l, index) != LUA_TNUMBER {
                return String::new();
            }
            lua_pushvalue(self.l, index);
            let mut length = 0usize;
            let text = lua_tolstring(self.l, -1, &mut length);
            let result = if text.is_null() {
                String::new()
            } else {
                noolith_data::text::from_game_bytes(std::slice::from_raw_parts(
                    text.cast::<u8>(),
                    length,
                ))
            };
            lua_settop(self.l, -2);
            result
        }
    }

    /// Returns the number at `index`, or `fallback` if nothing (or nil) was passed
    /// there.
    pub fn number_or(&self, index: i32, fallback: f64) -> Result<f64, String> {
        match self.value(index) {
            Value::Nil => Ok(fallback),
            _ => self.number(index),
        }
    }

    /// Returns the number at `index` as luabind's X-Ray build read one: whatever is
    /// there turned into a number (a numeric string counts), or 0 if it can't be.
    pub fn number_lenient(&self, index: i32) -> f64 {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { lua_tonumber(self.l, index) }
    }

    /// Returns Lua's truth of the value at `index`.
    pub fn boolean(&self, index: i32) -> bool {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { lua_toboolean(self.l, index) != 0 }
    }

    pub fn push(&mut self, value: &Value) {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { push_value(self.l, value) }
    }

    pub fn push_number(&mut self, value: f64) {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { lua_pushnumber(self.l, value) }
    }

    pub fn push_bool(&mut self, value: bool) {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { lua_pushboolean(self.l, value as c_int) }
    }
}

fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Nil => "nil",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::Str(_) => "string",
        Value::Other(name) => name,
    }
}

unsafe fn value_at(l: *mut lua_State, index: c_int) -> Value {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        match lua_type(l, index) {
            LUA_TNIL => Value::Nil,
            LUA_TBOOLEAN => Value::Bool(lua_toboolean(l, index) != 0),
            LUA_TNUMBER => Value::Number(lua_tonumber(l, index)),
            LUA_TSTRING => {
                let mut length = 0usize;
                let text = lua_tolstring(l, index, &mut length);
                Value::Str(from_game_bytes(std::slice::from_raw_parts(
                    text.cast::<u8>(),
                    length,
                )))
            }
            LUA_TTABLE => Value::Other("table"),
            LUA_TFUNCTION => Value::Other("function"),
            LUA_TUSERDATA | LUA_TLIGHTUSERDATA => Value::Other("userdata"),
            LUA_TTHREAD => Value::Other("thread"),
            _ => Value::Nil, // LUA_TNONE: past the top of the stack
        }
    }
}

unsafe fn push_value(l: *mut lua_State, value: &Value) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        match value {
            Value::Nil | Value::Other(_) => lua_pushnil(l),
            Value::Bool(b) => lua_pushboolean(l, *b as c_int),
            Value::Number(n) => lua_pushnumber(l, *n),
            Value::Str(s) => {
                let bytes = to_game_bytes(s);
                let mut stack_buf = [0u8; 256];
                if bytes.len() <= stack_buf.len() {
                    let len = bytes.len();
                    stack_buf[..len].copy_from_slice(&bytes);
                    drop(bytes);
                    lua_pushlstring(l, stack_buf.as_ptr().cast(), len);
                } else {
                    lua_pushlstring(l, bytes.as_ptr().cast(), bytes.len());
                }
            }
        }
    }
}

/// The error of an export in which a script the engine called failed (an
/// evaluator inside `action_planner:update()`).
///
/// luabind's call of the script has let go of the script's message by the time
/// the export's caller is given the error, so what the caller gets as the error
/// is whatever is on top of the stack: the export's last argument. Whoever
/// catches it with the engine's traceback handler reads "(error object is not a
/// string)".
pub(crate) const SCRIPT_ERROR: &str = "\u{1}script error";

/// Every Rust function goes to Lua as this C function, with the Rust function
/// as its upvalue.
unsafe extern "C-unwind" fn trampoline(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let pointer = lua_touserdata(l, lua_upvalueindex(1));
        let function: RustFunction = std::mem::transmute::<*mut c_void, RustFunction>(pointer);
        let arguments = lua_gettop(l);
        // Everything the function owns lives and dies inside this block, and only plain
        // bytes come out.
        let outcome: Result<c_int, Vec<u8>> = {
            let mut stack = Stack { l };
            match catch_unwind(AssertUnwindSafe(|| function(&mut stack))) {
                Ok(Ok(results)) => Ok(results),
                Ok(Err(message)) if message == SCRIPT_ERROR => {
                    // What luabind raises then: its last argument (see `SCRIPT_ERROR`).
                    drop(message);
                    lua_settop(l, arguments);
                    if arguments == 0 {
                        lua_pushnil(l);
                    }
                    return lua_error(l); // nothing with a destructor is alive here
                }
                Ok(Err(message)) => Err(to_game_bytes(&message)),
                Err(_) => Err(b"a Rust function panicked".to_vec()),
            }
        };
        finish(l, outcome)
    }
}

/// How every trampoline ends: the results' count, or a Lua error raised with
/// nothing but plain bytes having been alive.
pub(crate) unsafe fn finish(l: *mut lua_State, outcome: Result<c_int, Vec<u8>>) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        match outcome {
            Ok(results) => results,
            Err(message) => {
                let mut buf = [0u8; 2048];
                let len = message.len().min(buf.len());
                buf[..len].copy_from_slice(&message[..len]);
                drop(message);
                lua_pushlstring(l, buf.as_ptr().cast(), len); // Lua copies it
                lua_error(l) // does not return; nothing with a destructor is alive here
            }
        }
    }
}

/// Pushes a Rust function as a Lua function.
pub(crate) unsafe fn push_function(l: *mut lua_State, function: RustFunction) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_pushlightuserdata(l, function as *mut c_void);
        lua_pushcclosure(l, trampoline, 1);
    }
}

/// A Lua value the engine keeps hold of (see `Lua::run_ref`).
#[derive(Debug)]
pub struct LuaRef(pub(crate) c_int);

/// X-Ray's name for the globals as a namespace.
pub const GLOBAL_NAMESPACE: &str = "_G";

/// A Lua state with the standard libraries and the class system open. It is
/// closed when dropped.
pub struct Lua {
    l: *mut lua_State,
    /// Precompiled `call_member` helper kept in `LUA_REGISTRYINDEX`.
    call_member_fn: c_int,
    /// What the state knows of its engine classes, reached from Lua's side through
    /// the registry.
    _shared: Box<crate::engine_class::Shared>,
}

impl Lua {
    pub fn new() -> Self {
        // SAFETY: a new state, checked below before anything uses it.
        unsafe {
            let l = luaL_newstate();
            assert!(
                !l.is_null(),
                "LuaJIT could not make a state (out of memory)"
            );
            // openxray.ltx's [lua_scripting] `allow_escape_sequences = false`: the games'
            // scripts are written for that (`CScriptEngine::init`).
            lj_allow_escape_sequences(0);
            luaL_openlibs(l);
            crate::class::open(l);
            let mut shared = Box::<crate::engine_class::Shared>::default();
            crate::engine_class::install_shared(l, &mut *shared);
            const CALL_MEMBER_SRC: &[u8] = b"local function rest(object, name, ...) return object[name](object, ...) end return rest(...)";
            let ok = luaL_loadbuffer(
                l,
                CALL_MEMBER_SRC.as_ptr().cast(),
                CALL_MEMBER_SRC.len(),
                c"=call_member".as_ptr(),
            );
            assert_eq!(ok, 0, "call_member chunk compiles");
            let call_member_fn = luaL_ref(l, LUA_REGISTRYINDEX);
            Lua {
                l,
                call_member_fn,
                _shared: shared,
            }
        }
    }

    /// Compiles a chunk without running it. Returns `Err` with LuaJIT's message if
    /// it doesn't parse. `name` is what errors call the chunk.
    pub fn check(&mut self, code: &[u8], name: &str) -> Result<(), String> {
        // SAFETY: `self.l` is this value's own state, open until it is dropped.
        unsafe {
            let result = self.load(code, name);
            lua_settop(self.l, 0);
            result
        }
    }

    /// Runs a chunk, and brings back what it returned.
    pub fn run(&mut self, code: &[u8], name: &str) -> Result<Vec<Value>, String> {
        // SAFETY: `self.l` is this value's own state, open until it is dropped.
        unsafe {
            lua_settop(self.l, 0);
            if let Err(error) = self.load(code, name) {
                lua_settop(self.l, 0);
                return Err(error);
            }
            if lua_pcall(self.l, 0, LUA_MULTRET, 0) != 0 {
                let error = self.error_text();
                lua_settop(self.l, 0);
                return Err(error);
            }
            let values = (1..=lua_gettop(self.l))
                .map(|i| value_at(self.l, i))
                .collect();
            lua_settop(self.l, 0);
            Ok(values)
        }
    }

    /// Runs Lua source given as a Rust string.
    pub fn run_str(&mut self, code: &str) -> Result<Vec<Value>, String> {
        self.run(&to_game_bytes(code), "=code")
    }

    /// Runs a script as X-Ray does: a script file is a namespace. Its globals go
    /// into a table called `this`, stored under the namespace's name
    /// (`xr_motivator`, or `a.b` for a nested one), with the real globals behind
    /// it. `chunk` is what errors call it (`@scripts\\xr_motivator.script`). An
    /// empty namespace, or `_G`, runs it as plain globals.
    ///
    /// This is `Engine::LoadBuffer` and `DoFile` (X-Ray's `file_header_old` in
    /// script_engine.cpp). The header goes on the script's first line so that its
    /// line numbers stay.
    pub fn run_script(&mut self, code: &[u8], chunk: &str, namespace: &str) -> Result<(), String> {
        let mut buffer: Vec<u8> = Vec::with_capacity(code.len() + 160);
        if !namespace.is_empty() && namespace != GLOBAL_NAMESPACE {
            let (mut open, mut close) = (String::new(), String::new());
            for (i, part) in namespace.split('.').enumerate() {
                if part.is_empty() {
                    return Err(format!("the namespace name {namespace} is incorrect"));
                }
                if i > 0 {
                    open.push('{');
                    close.push('}');
                }
                open.push_str(part);
                open.push('=');
            }
            let header = format!(
                "local function script_name() return \"{namespace}\" end local this = {{}} {open} this {close} setmetatable(this, {{__index = _G}}) setfenv(1, this) "
            );
            buffer.extend_from_slice(&to_game_bytes(&header));
        }
        buffer.extend_from_slice(code);
        self.run(&buffer, chunk).map(|_| ())
    }

    /// Makes a Rust function a global of that name.
    pub fn register(&mut self, name: &str, function: RustFunction) {
        let name = CString::new(name).expect("a global's name has no NUL in it");
        // SAFETY: `self.l` is this value's own state, open until it is dropped.
        unsafe {
            push_function(self.l, function);
            lua_setfield(self.l, LUA_GLOBALSINDEX, name.as_ptr());
        }
    }

    pub(crate) fn raw(&mut self) -> *mut lua_State {
        self.l
    }

    /// Runs a chunk and keeps hold of the first value it returns (an object, a
    /// function, a table), for the engine to use later. The value lives until
    /// `release`.
    pub fn run_ref(&mut self, code: &str) -> Result<LuaRef, String> {
        // SAFETY: `self.l` is this value's own state, open until it is dropped.
        unsafe {
            lua_settop(self.l, 0);
            let bytes = to_game_bytes(code);
            if let Err(error) = self.load(&bytes, "=code") {
                lua_settop(self.l, 0);
                return Err(error);
            }
            if lua_pcall(self.l, 0, 1, 0) != 0 {
                let error = self.error_text();
                lua_settop(self.l, 0);
                return Err(error);
            }
            Ok(LuaRef(luaL_ref(self.l, LUA_REGISTRYINDEX)))
        }
    }

    /// Lets go of a value kept by `run_ref`.
    pub fn release(&mut self, reference: LuaRef) {
        // SAFETY: the engine's own state, and a reference it took in that state's
        // registry.
        unsafe { luaL_unref(self.l, LUA_REGISTRYINDEX, reference.0) }
    }

    /// Calls an object's member by name, `object:name(arguments)`: how the engine
    /// reaches a method a script class may have overridden (luabind's
    /// `call_member`). The script's version is found if there is one, and the
    /// engine's own if not.
    pub fn call_member(
        &mut self,
        object: &LuaRef,
        name: &str,
        arguments: &[Value],
    ) -> Result<Vec<Value>, String> {
        // SAFETY: `self.l` is this value's own state, open until it is dropped.
        unsafe {
            lua_settop(self.l, 0);
            // The lookup can raise an error too, so it happens inside the protected call.
            lua_rawgeti(self.l, LUA_REGISTRYINDEX, self.call_member_fn);
            lua_rawgeti(self.l, LUA_REGISTRYINDEX, object.0);
            push_value(self.l, &Value::Str(name.to_string()));
            for argument in arguments {
                push_value(self.l, argument);
            }
            if lua_pcall(self.l, 2 + arguments.len() as c_int, LUA_MULTRET, 0) != 0 {
                let error = self.error_text();
                lua_settop(self.l, 0);
                return Err(error);
            }
            let values = (1..=lua_gettop(self.l))
                .map(|i| value_at(self.l, i))
                .collect();
            lua_settop(self.l, 0);
            Ok(values)
        }
    }

    /// Pushes a kept value, for the crate's own use.
    pub(crate) unsafe fn push_ref(&mut self, reference: &LuaRef) {
        // SAFETY: `self.l` is this value's own state, and `reference` one it keeps.
        unsafe {
            lua_rawgeti(self.l, LUA_REGISTRYINDEX, reference.0);
        }
    }

    /// Leaves the compiled chunk on the stack, or returns the error's text in `Err`
    /// (the stack as it was plus the message, which the caller clears).
    unsafe fn load(&mut self, code: &[u8], name: &str) -> Result<(), String> {
        // SAFETY: `self.l` is this value's own state, open until it is dropped.
        unsafe {
            let name = CString::new(name).unwrap_or_else(|_| CString::new("?").expect("no NUL"));
            if luaL_loadbuffer(self.l, code.as_ptr().cast(), code.len(), name.as_ptr()) != 0 {
                return Err(self.error_text());
            }
            Ok(())
        }
    }

    unsafe fn error_text(&mut self) -> String {
        // SAFETY: `self.l` is this value's own state, with an error on top.
        unsafe {
            match value_at(self.l, -1) {
                Value::Str(text) => text,
                other => format!("(an error that is a {})", type_name(&other)),
            }
        }
    }
}

impl Default for Lua {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Lua {
    fn drop(&mut self) {
        // SAFETY: the state is this value's own, and nothing uses it after it is
        // closed.
        unsafe { lua_close(self.l) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_lua_and_brings_values_back() {
        let mut lua = Lua::new();
        let values = lua.run_str("local t = {} for i = 1, 10 do t[#t + 1] = i * i end return #t, t[10], 'ok', true, nil, t").unwrap();
        assert_eq!(
            values,
            vec![
                Value::Number(10.0),
                Value::Number(100.0),
                Value::Str("ok".into()),
                Value::Bool(true),
                Value::Nil,
                Value::Other("table")
            ]
        );
        // It is LuaJIT, so the jit and bit libraries are there.
        assert_eq!(
            lua.run_str("return type(jit), bit.band(12, 10)").unwrap(),
            vec![Value::Str("table".into()), Value::Number(8.0)]
        );
    }

    #[test]
    fn lua_errors_come_back_as_errors() {
        let mut lua = Lua::new();
        assert!(
            lua.run_str("return 1 +")
                .unwrap_err()
                .contains("unexpected symbol")
        );
        assert!(
            lua.run_str("error('broken here')")
                .unwrap_err()
                .contains("broken here")
        );
        assert!(
            lua.run_str("local t = nil return t.x")
                .unwrap_err()
                .contains("attempt to index")
        );
        // The state is still good afterwards.
        assert_eq!(
            lua.run_str("return 2 + 2").unwrap(),
            vec![Value::Number(4.0)]
        );
    }

    fn add(stack: &mut Stack) -> Result<i32, String> {
        let sum = stack.number(1)? + stack.number(2)?;
        stack.push(&Value::Number(sum));
        Ok(1)
    }

    fn shout(stack: &mut Stack) -> Result<i32, String> {
        // Owns a String while it fails, so the trampoline must drop it before raising
        // the error.
        let text = stack.string(1)?;
        if text.is_empty() {
            return Err(format!("nothing to shout ({} arguments)", stack.top()));
        }
        stack.push(&Value::Str(text.to_ascii_uppercase()));
        Ok(1)
    }

    fn panics(_stack: &mut Stack) -> Result<i32, String> {
        panic!("not Lua's business");
    }

    #[test]
    fn lua_calls_rust() {
        let mut lua = Lua::new();
        lua.register("add", add);
        lua.register("shout", shout);
        assert_eq!(
            lua.run_str("return add(2, 40), shout('zone')").unwrap(),
            vec![Value::Number(42.0), Value::Str("ZONE".into())]
        );
    }

    #[test]
    fn a_rust_error_is_a_lua_error() {
        let mut lua = Lua::new();
        lua.register("add", add);
        lua.register("shout", shout);
        // Lua can catch it...
        assert_eq!(
            lua.run_str("local ok, message = pcall(shout, '') return ok, message")
                .unwrap(),
            vec![
                Value::Bool(false),
                Value::Str("nothing to shout (1 arguments)".into())
            ]
        );
        // ... or it comes back out of the call, many times over without harm.
        for _ in 0..1000 {
            assert!(lua.run_str("return add(1, 'x' .. {})").is_err());
            assert!(
                lua.run_str("return add(1)")
                    .unwrap_err()
                    .contains("argument 2: a number expected, got nil")
            );
        }
        assert_eq!(
            lua.run_str("return add(1, 2)").unwrap(),
            vec![Value::Number(3.0)]
        );
    }

    #[test]
    fn a_rust_panic_is_a_lua_error_too() {
        let mut lua = Lua::new();
        lua.register("panics", panics);
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {})); // keep the test's output quiet
        let result = lua.run_str("local ok, message = pcall(panics) return ok, message");
        std::panic::set_hook(hook);
        assert_eq!(
            result.unwrap(),
            vec![
                Value::Bool(false),
                Value::Str("a Rust function panicked".into())
            ]
        );
    }

    #[test]
    fn a_script_is_a_namespace() {
        let mut lua = Lua::new();
        lua.run_script(b"value = 5\nfunction double(x) return x * 2 end\nclass \"thing\"\nfunction thing:__init() self.name = script_name() end\n", "@scripts\\first.script", "first")
            .unwrap();
        // Its globals are in its table, not the real globals, and so are its classes.
        assert_eq!(
            lua.run_str("return first.value, first.double(4), value, type(first.thing), type(thing), first.thing().name").unwrap(),
            vec![Value::Number(5.0), Value::Number(8.0), Value::Nil, Value::Str("userdata".into()), Value::Str("nil".into()), Value::Str("first".into())]
        );
        // It reads the real globals, and other scripts through them.
        lua.run_script(
            b"answer = first.double(math.floor(10.5)) + first.value",
            "@scripts\\second.script",
            "second",
        )
        .unwrap();
        assert_eq!(
            lua.run_str("return second.answer").unwrap(),
            vec![Value::Number(25.0)]
        );
        // A nested namespace, and the globals as one.
        lua.run_script(b"x = 1", "@scripts\\c.script", "a.b")
            .unwrap();
        lua.run_script(b"plain_global = 2", "@scripts\\_g.script", "_G")
            .unwrap();
        assert_eq!(
            lua.run_str("return a.b.x, plain_global").unwrap(),
            vec![Value::Number(1.0), Value::Number(2.0)]
        );
        assert!(
            lua.run_script(b"x = 1", "@x", "a..b")
                .unwrap_err()
                .contains("is incorrect")
        );
        // An error names the script and the script's own line.
        let error = lua
            .run_script(
                b"local a = 1\nerror('on line two')",
                "@scripts\\bad.script",
                "bad",
            )
            .unwrap_err();
        assert!(error.contains("bad.script:2: on line two"), "{error}");
    }

    #[test]
    fn game_text_keeps_its_bytes() {
        let mut lua = Lua::new();
        // A Windows-1251 word as the games' files have it, which is not UTF-8.
        let code: Vec<u8> = [
            b"return '".as_slice(),
            &[0xC7, 0xEE, 0xED, 0xE0],
            b"', #'".as_slice(),
            &[0xC7, 0xEE, 0xED, 0xE0],
            b"'".as_slice(),
        ]
        .concat();
        let values = lua.run(&code, "=bytes").unwrap();
        assert_eq!(values[1], Value::Number(4.0));
        let Value::Str(text) = &values[0] else {
            panic!("a string expected")
        };
        assert_eq!(to_game_bytes(text), vec![0xC7, 0xEE, 0xED, 0xE0]);
    }
}
