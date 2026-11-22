//! Classes the engine gives the scripts: what luabind's `class_<T>("name")` did
//! for the C++ engine. A Rust type is registered under a name with its
//! constructor, methods, properties and constants. Scripts make its objects,
//! call them and derive their own classes from it (`class "my_binder"
//! (object_binder)`), and the engine reaches what a script overrode by calling
//! the object's member by name.
//!
//! The Lua side is luabind's (see `class`): an engine class is a class whose
//! objects carry an engine object, a Rust value owned by the Lua object and
//! dropped when it is collected.
//!
//! Please write exports as ordinary Rust (see `state` for why they return
//! `Result` and never raise Lua errors themselves). A method that takes its
//! object as `&mut T` has it borrowed for the call, and using the same object
//! again inside the call is an error, not undefined behaviour.

use crate::class::{self, ClassRep};
use crate::ffi::*;
use crate::state::{Lua, RustFunction, SCRIPT_ERROR, Stack, finish};
use noolith_data::text::to_game_bytes;
use std::any::{Any, TypeId};
use std::cell::{Cell, UnsafeCell};
use std::collections::HashMap;
use std::ffi::{CString, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// A Rust type whose values the scripts hold as objects.
///
/// X-Ray's classes inherit, and Rust's types don't. A type that stands for a
/// derived class holds its base as a field and hands it out here, so that the
/// base's methods work on it.
pub trait ScriptClass: Any {
    /// Returns this value as its base class `wanted`, if it has one directly in
    /// fields it owns.
    fn base_ref(&self, _wanted: TypeId) -> Option<&dyn Any> {
        None
    }
    fn base_mut(&mut self, _wanted: TypeId) -> Option<&mut dyn Any> {
        None
    }
    /// Gives this value as its base class `wanted` (holding any borrow guard
    /// needed for the duration of `f`), returning true if it matched.
    fn with_base(&self, wanted: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        let Some(base) = self.base_ref(wanted) else {
            return false;
        };
        f(base);
        true
    }
    fn with_base_mut(&mut self, wanted: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        let Some(base) = self.base_mut(wanted) else {
            return false;
        };
        f(base);
        true
    }
}

/// The engine object behind a script object, and whether it is in use.
struct Holder {
    value: UnsafeCell<Box<dyn ScriptClass>>,
    /// 0 when free, above 0 for that many readers, and -1 for one writer.
    borrow: Cell<isize>,
}

unsafe fn drop_holder(instance: *mut c_void) {
    // SAFETY: Lua's collector hands back a holder this module made, once.
    unsafe {
        // A value's own Drop must not unwind into Lua's collector.
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(Box::from_raw(instance.cast::<Holder>()))
        }));
    }
}

/// What a state knows of its engine classes. It is owned by the `Lua`, and
/// found from a `lua_State` through the registry.
#[derive(Default)]
pub(crate) struct Shared {
    classes: HashMap<TypeId, Registered>,
}

struct Registered {
    class: *mut ClassRep,
    name: String,
}

static SHARED_KEY: u8 = 4;

pub(crate) unsafe fn install_shared(l: *mut lua_State, shared: *mut Shared) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        class::set_drop_instance(drop_holder);
        lua_pushlightuserdata(l, &SHARED_KEY as *const u8 as *mut c_void);
        lua_pushlightuserdata(l, shared.cast());
        lua_rawset(l, LUA_REGISTRYINDEX);
    }
}

unsafe fn shared<'a>(l: *mut lua_State) -> &'a mut Shared {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_pushlightuserdata(l, &SHARED_KEY as *const u8 as *mut c_void);
        lua_rawget(l, LUA_REGISTRYINDEX);
        let pointer = lua_touserdata(l, -1).cast::<Shared>();
        lua_pop(l, 1);
        &mut *pointer
    }
}

fn class_name<T: 'static>(l: *mut lua_State) -> String {
    // SAFETY: callers pass a live state that has had `install_shared`.
    unsafe {
        shared(l)
            .classes
            .get(&TypeId::of::<T>())
            .map(|r| r.name.clone())
    }
    .unwrap_or_else(|| std::any::type_name::<T>().to_string())
}

/// Returns the holder of the object at `index`, or why there is none.
unsafe fn holder_at<'a, T: 'static>(l: *mut lua_State, index: c_int) -> Result<&'a Holder, String> {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let object = class::get_instance(l, index);
        if object.is_null() || (*object).instance.is_null() {
            return Err(format!(
                "argument {index}: a {} expected",
                class_name::<T>(l)
            ));
        }
        Ok(&*(*object).instance.cast::<Holder>())
    }
}

/// Resets a holder's borrow when the use of it ends, however it ends.
struct Release<'a>(&'a Cell<isize>, isize);

impl Drop for Release<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() - self.1);
    }
}

unsafe fn with_ref<T: ScriptClass, R>(
    l: *mut lua_State,
    index: c_int,
    f: impl FnOnce(&T) -> R,
) -> Result<R, String> {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let holder = holder_at::<T>(l, index)?;
        if holder.borrow.get() < 0 {
            return Err(format!(
                "argument {index}: the {} is in use by the call it was passed to",
                class_name::<T>(l)
            ));
        }
        holder.borrow.set(holder.borrow.get() + 1);
        let _release = Release(&holder.borrow, 1);
        let value: &dyn ScriptClass = (*holder.value.get()).as_ref();
        let mut out: Option<R> = None;
        let mut f = Some(f);
        if let Some(t) = (value as &dyn Any).downcast_ref::<T>() {
            out = f.take().map(|f| f(t));
        } else {
            value.with_base(TypeId::of::<T>(), &mut |base| {
                if let Some(t) = base.downcast_ref::<T>()
                    && let Some(f) = f.take()
                {
                    out = Some(f(t));
                }
            });
        }
        match out {
            Some(r) => Ok(r),
            None => Err(format!(
                "argument {index}: a {} expected",
                class_name::<T>(l)
            )),
        }
    }
}

unsafe fn with_mut<T: ScriptClass, R>(
    l: *mut lua_State,
    index: c_int,
    f: impl FnOnce(&mut T) -> R,
) -> Result<R, String> {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let holder = holder_at::<T>(l, index)?;
        if holder.borrow.get() != 0 {
            return Err(format!(
                "argument {index}: the {} is in use by the call it was passed to",
                class_name::<T>(l)
            ));
        }
        holder.borrow.set(-1);
        let _release = Release(&holder.borrow, -1);
        let value: &mut dyn ScriptClass = (*holder.value.get()).as_mut();
        let direct = (value as &dyn Any).is::<T>();
        let mut out: Option<R> = None;
        let mut f = Some(f);
        if direct {
            if let Some(t) = (value as &mut dyn Any).downcast_mut::<T>() {
                out = f.take().map(|f| f(t));
            }
        } else {
            value.with_base_mut(TypeId::of::<T>(), &mut |base| {
                if let Some(t) = base.downcast_mut::<T>()
                    && let Some(f) = f.take()
                {
                    out = Some(f(t));
                }
            });
        }
        match out {
            Some(r) => Ok(r),
            None => Err(format!(
                "argument {index}: a {} expected",
                class_name::<T>(l)
            )),
        }
    }
}

impl Stack {
    /// Returns whether the value at `index` is an object of engine class `T` (or of
    /// a class built on it).
    pub fn is<T: ScriptClass>(&self, index: i32) -> bool {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { with_ref::<T, ()>(self.l, index, |_| ()).is_ok() }
    }

    /// Reads the engine object at `index`.
    pub fn with<T: ScriptClass, R>(
        &self,
        index: i32,
        f: impl FnOnce(&T) -> R,
    ) -> Result<R, String> {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { with_ref(self.l, index, f) }
    }

    /// Changes the engine object at `index`.
    pub fn with_mut<T: ScriptClass, R>(
        &mut self,
        index: i32,
        f: impl FnOnce(&mut T) -> R,
    ) -> Result<R, String> {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { with_mut(self.l, index, f) }
    }

    /// Returns a copy of the engine object at `index`, for small values like
    /// vectors that are passed by value.
    pub fn get<T: ScriptClass + Clone>(&self, index: i32) -> Result<T, String> {
        self.with(index, T::clone)
    }

    /// Pushes a new object of engine class `T` holding `value`.
    pub fn push_object<T: ScriptClass>(&mut self, value: T) -> Result<(), String> {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe {
            let Some(class) = shared(self.l)
                .classes
                .get(&TypeId::of::<T>())
                .map(|r| r.class)
            else {
                return Err(format!(
                    "the class of {} isn't registered",
                    std::any::type_name::<T>()
                ));
            };
            let object = class::push_new_instance(self.l, class);
            let holder = Box::new(Holder {
                value: UnsafeCell::new(Box::new(value)),
                borrow: Cell::new(0),
            });
            (*object).instance = Box::into_raw(holder).cast();
        }
        Ok(())
    }

    /// Pushes a new object of engine class `C` that holds a `T` instead: a `T` that
    /// hands out a `C` kept somewhere else (through `ScriptClass::with_base`), as
    /// luabind's objects that are references into another object (a server object's
    /// `position`).
    pub fn push_object_as<C: ScriptClass, T: ScriptClass>(
        &mut self,
        value: T,
    ) -> Result<(), String> {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe {
            let Some(class) = shared(self.l)
                .classes
                .get(&TypeId::of::<C>())
                .map(|r| r.class)
            else {
                return Err(format!(
                    "the class of {} isn't registered",
                    std::any::type_name::<C>()
                ));
            };
            let object = class::push_new_instance(self.l, class);
            let holder = Box::new(Holder {
                value: UnsafeCell::new(Box::new(value)),
                borrow: Cell::new(0),
            });
            (*object).instance = Box::into_raw(holder).cast();
        }
        Ok(())
    }

    /// Replaces the engine object at `index` with `value` (the other half of
    /// `get`).
    pub fn put<T: ScriptClass>(&mut self, index: i32, value: T) -> Result<(), String> {
        self.with_mut(index, |slot: &mut T| *slot = value)
    }

    /// Pushes the value at `index` again. A method returning its own object pushes
    /// 1.
    pub fn push_copy(&mut self, index: i32) {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { lua_pushvalue(self.l, index) }
    }
}

/// A method of an engine class: its object, then the stack with the object at 1
/// and the arguments from 2.
pub type Method<T> = fn(this: &mut T, stack: &mut Stack) -> Result<i32, String>;
/// A constructor: the stack has the object being made at 1, and the arguments
/// from 2.
pub type Constructor<T> = fn(stack: &mut Stack) -> Result<T, String>;

unsafe extern "C-unwind" fn method_trampoline<T: ScriptClass>(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let function: Method<T> =
            std::mem::transmute::<*mut c_void, Method<T>>(lua_touserdata(l, lua_upvalueindex(1)));
        let arguments = lua_gettop(l);
        let outcome: Result<c_int, Vec<u8>> = {
            let result = catch_unwind(AssertUnwindSafe(|| {
                // The object is borrowed for as long as the method runs.
                let mut stack = Stack { l };
                with_mut::<T, Result<i32, String>>(l, 1, |this| function(this, &mut stack))
                    .and_then(|r| r)
            }));
            match result {
                Ok(Ok(results)) => Ok(results),
                Ok(Err(message)) if message == SCRIPT_ERROR => {
                    drop(message);
                    lua_settop(l, arguments);
                    if arguments == 0 {
                        lua_pushnil(l);
                    }
                    return lua_error(l);
                }
                Ok(Err(message)) => Err(to_game_bytes(&message)),
                Err(_) => Err(b"a Rust function panicked".to_vec()),
            }
        };
        finish(l, outcome)
    }
}

unsafe extern "C-unwind" fn constructor_trampoline<T: ScriptClass>(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let function: Constructor<T> = std::mem::transmute::<*mut c_void, Constructor<T>>(
            lua_touserdata(l, lua_upvalueindex(1)),
        );
        let outcome: Result<c_int, Vec<u8>> = {
            let result = catch_unwind(AssertUnwindSafe(|| {
                let object = class::get_instance(l, 1);
                if object.is_null() {
                    return Err(format!(
                        "{}'s constructor called without the object to make",
                        class_name::<T>(l)
                    ));
                }
                let mut stack = Stack { l };
                let value = function(&mut stack)?;
                let holder = Box::new(Holder {
                    value: UnsafeCell::new(Box::new(value)),
                    borrow: Cell::new(0),
                });
                if !(*object).instance.is_null() {
                    drop_holder((*object).instance);
                }
                (*object).instance = Box::into_raw(holder).cast();
                Ok(0)
            }));
            match result {
                Ok(Ok(results)) => Ok(results),
                Ok(Err(message)) => Err(to_game_bytes(&message)),
                Err(_) => Err(b"a Rust function panicked".to_vec()),
            }
        };
        finish(l, outcome)
    }
}

impl Lua {
    /// Reads the engine object behind a kept script object.
    pub fn with_object<T: ScriptClass, R>(
        &mut self,
        object: &crate::state::LuaRef,
        f: impl FnOnce(&T) -> R,
    ) -> Result<R, String> {
        // SAFETY: `self.l` is this value's own state, open until it is dropped.
        unsafe {
            self.push_ref(object);
            let l = self.raw();
            let result = with_ref(l, -1, f);
            lua_pop(l, 1);
            result
        }
    }
}

/// Where luabind keeps a member, which decides who sees it.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// An ordinary method: the class's objects have it, and `Class.name` doesn't.
    Object,
    /// A virtual one: objects have it, and `Class.name(self, ...)` reaches the
    /// engine's own version from a script that overrode it.
    Virtual,
    /// A static function: only `Class.name`.
    Static,
}

unsafe fn place_member(
    l: *mut lua_State,
    class: *mut ClassRep,
    name: &std::ffi::CStr,
    place: Place,
) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        match place {
            Place::Object => class::set_object_member(l, class, name),
            Place::Virtual => class::set_member(l, class, name),
            Place::Static => class::set_static_member(l, class, name),
        }
    }
}

/// An engine class being described. `register` gives it to the scripts.
pub struct ClassBuilder<'lua, T: ScriptClass> {
    lua: &'lua mut Lua,
    name: String,
    base: Option<TypeId>,
    constructor: Option<Constructor<T>>,
    methods: Vec<(String, Method<T>, Place)>,
    functions: Vec<(String, RustFunction, Place)>,
    properties: Vec<(String, RustFunction, Option<RustFunction>)>,
    constants: Vec<(String, f64)>,
}

impl Lua {
    /// Starts describing the engine class the scripts will know as `name`.
    pub fn class<T: ScriptClass>(&mut self, name: &str) -> ClassBuilder<'_, T> {
        ClassBuilder {
            lua: self,
            name: name.to_string(),
            base: None,
            constructor: None,
            methods: Vec::new(),
            functions: Vec::new(),
            properties: Vec::new(),
            constants: Vec::new(),
        }
    }
}

impl<T: ScriptClass> ClassBuilder<'_, T> {
    /// Sets the engine class this one is built on (registered already). The class
    /// starts with its base's members, and `T` has to hand its base out through
    /// `ScriptClass`.
    pub fn base<B: ScriptClass>(mut self) -> Self {
        self.base = Some(TypeId::of::<B>());
        self
    }

    /// Sets what `Class(...)` runs, and what a script class built on this one
    /// reaches with `super(...)`.
    pub fn constructor(mut self, function: Constructor<T>) -> Self {
        self.constructor = Some(function);
        self
    }

    /// Adds a method that works on its object.
    pub fn method(mut self, name: &str, function: Method<T>) -> Self {
        self.methods
            .push((name.to_string(), function, Place::Object));
        self
    }

    /// Adds a method that scripts override in classes built on this one. The engine
    /// calls it on an object by name, which finds the script's version if there is
    /// one and this one if not. A script's version reaches this one as
    /// `Class.name(self, ...)`.
    pub fn virtual_method(mut self, name: &str, function: Method<T>) -> Self {
        self.methods
            .push((name.to_string(), function, Place::Virtual));
        self
    }

    /// Adds a method written as a plain function with its object at 1, for small
    /// values taken by value (read with `Stack::get` and written back with
    /// `Stack::put`).
    pub fn function(mut self, name: &str, function: RustFunction) -> Self {
        self.functions
            .push((name.to_string(), function, Place::Object));
        self
    }

    /// Adds a virtual method written as a plain function with its object at 1 (see
    /// `virtual_method`), for objects shared with the engine, which a call may come
    /// back to.
    pub fn virtual_function(mut self, name: &str, function: RustFunction) -> Self {
        self.functions
            .push((name.to_string(), function, Place::Virtual));
        self
    }

    /// Adds a function of the class itself, `Class.name(...)`.
    pub fn static_function(mut self, name: &str, function: RustFunction) -> Self {
        self.functions
            .push((name.to_string(), function, Place::Static));
        self
    }

    /// Adds a field of the object. `get` is called with the object at 1, and `set`
    /// with the object at 1 and the new value at 2. Without `set`, it can only be
    /// read.
    pub fn property(mut self, name: &str, get: RustFunction, set: Option<RustFunction>) -> Self {
        self.properties.push((name.to_string(), get, set));
        self
    }

    /// Adds a named number of the class (an enum's value): `Class.name`.
    pub fn constant(mut self, name: &str, value: f64) -> Self {
        self.constants.push((name.to_string(), value));
        self
    }

    /// Makes the class a global of its name.
    pub fn register(self) -> Result<(), String> {
        let l = self.lua.raw();
        let c_name = CString::new(self.name.clone())
            .map_err(|_| "a class name has no NUL in it".to_string())?;
        let cstring = |name: &str| {
            CString::new(name)
                .map_err(|_| format!("{}: a member's name has no NUL in it", self.name))
        };
        // SAFETY: the state this builder registers into, live while the builder borrows
        // it.
        unsafe {
            let base = match self.base {
                None => None,
                Some(id) => Some(
                    shared(l)
                        .classes
                        .get(&id)
                        .map(|r| r.class)
                        .ok_or_else(|| format!("{}: its base isn't registered", self.name))?,
                ),
            };
            // The names are checked before anything is made.
            let mut methods = Vec::new();
            for (name, method, place) in &self.methods {
                methods.push((cstring(name)?, *method, *place));
            }
            let mut functions = Vec::new();
            for (name, function, place) in &self.functions {
                functions.push((cstring(name)?, *function, *place));
            }
            let mut properties = Vec::new();
            for (name, get, set) in &self.properties {
                properties.push((cstring(name)?, *get, *set));
            }
            let mut constants = Vec::new();
            for (name, value) in &self.constants {
                constants.push((cstring(name)?, *value));
            }

            let class = class::new_engine_class(l, &c_name);
            if let Some(constructor) = self.constructor {
                // luabind keeps a constructor where both objects and `Class.__init` find it.
                lua_pushlightuserdata(l, constructor as *mut c_void);
                lua_pushcclosure(l, constructor_trampoline::<T>, 1);
                class::set_member(l, class, c"__init");
            }
            for (name, method, place) in &methods {
                lua_pushlightuserdata(l, *method as *mut c_void);
                lua_pushcclosure(l, method_trampoline::<T>, 1);
                place_member(l, class, name, *place);
            }
            for (name, function, place) in &functions {
                crate::state::push_function(l, *function);
                place_member(l, class, name, *place);
            }
            for (name, get, set) in &properties {
                crate::state::push_function(l, *get);
                match set {
                    Some(set) => crate::state::push_function(l, *set),
                    None => lua_pushnil(l),
                }
                class::push_property(l);
                class::set_object_member(l, class, name);
            }
            for (name, value) in &constants {
                class::set_constant(l, class, name, *value);
            }
            if let Some(base) = base {
                class::derive_engine(l, class, base);
            }
            shared(l).classes.insert(
                TypeId::of::<T>(),
                Registered {
                    class,
                    name: self.name.clone(),
                },
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Value;
    use std::cell::Cell;

    thread_local! {
        static DROPPED: Cell<u32> = const { Cell::new(0) };
    }

    /// Something like X-Ray's `object_binder`: the engine calls it, and scripts
    /// build on it.
    #[derive(Default)]
    struct Binder {
        spawns: u32,
        updates: u32,
    }
    impl ScriptClass for Binder {}
    impl Drop for Binder {
        fn drop(&mut self) {
            DROPPED.with(|d| d.set(d.get() + 1));
        }
    }

    #[derive(Default)]
    struct Animal {
        legs: u32,
    }
    impl ScriptClass for Animal {}

    /// A class built on another in the engine: it holds its base and hands it out.
    #[derive(Default)]
    struct Dog {
        animal: Animal,
        tricks: u32,
    }
    impl ScriptClass for Dog {
        fn base_ref(&self, wanted: TypeId) -> Option<&dyn Any> {
            (wanted == TypeId::of::<Animal>()).then_some(&self.animal as &dyn Any)
        }
        fn base_mut(&mut self, wanted: TypeId) -> Option<&mut dyn Any> {
            (wanted == TypeId::of::<Animal>()).then_some(&mut self.animal as &mut dyn Any)
        }
    }

    fn engine() -> Lua {
        let mut lua = Lua::new();
        lua.class::<Binder>("binder")
            .constructor(|_| Ok(Binder::default()))
            .virtual_method("net_spawn", |this, stack| {
                this.spawns += 1;
                stack.push_bool(true);
                Ok(1)
            })
            .method("update", |this, stack| {
                this.updates += stack.number_or(2, 1.0)? as u32;
                Ok(0)
            })
            .method("merge", |this, stack| {
                // Reads another binder while holding this one.
                this.updates += stack.with(2, |other: &Binder| other.updates)?;
                Ok(0)
            })
            .property(
                "updates",
                |s| {
                    let n = s.with(1, |b: &Binder| b.updates)?;
                    s.push_number(n as f64);
                    Ok(1)
                },
                None,
            )
            .static_function("make", |s| {
                s.push_object(Binder {
                    spawns: 0,
                    updates: 100,
                })?;
                Ok(1)
            })
            .constant("MAX", 64.0)
            .register()
            .unwrap();
        lua.class::<Animal>("animal")
            .constructor(|_| Ok(Animal { legs: 4 }))
            .method("legs", |this, s| {
                s.push_number(this.legs as f64);
                Ok(1)
            })
            .method("lose_leg", |this, _| {
                this.legs -= 1;
                Ok(0)
            })
            .constant("KINGDOM", 1.0)
            .register()
            .unwrap();
        lua.class::<Dog>("dog")
            .base::<Animal>()
            .constructor(|_| {
                Ok(Dog {
                    animal: Animal { legs: 4 },
                    tricks: 2,
                })
            })
            .method("tricks", |this, s| {
                s.push_number(this.tricks as f64);
                Ok(1)
            })
            .register()
            .unwrap();
        lua.register("legs_of", |s| {
            let n = s.with(1, |a: &Animal| a.legs)?;
            s.push_number(n as f64);
            Ok(1)
        });
        lua
    }

    fn numbers(values: Vec<Value>) -> Vec<f64> {
        values
            .into_iter()
            .map(|v| {
                if let Value::Number(n) = v {
                    n
                } else {
                    f64::NAN
                }
            })
            .collect()
    }

    #[test]
    fn scripts_use_an_engine_class() {
        let mut lua = engine();
        assert_eq!(numbers(lua.run_str("local b = binder() b:update() b:update(5) return b.updates, binder.MAX, binder.make().updates").unwrap()), vec![6.0, 64.0, 100.0]);
        // An ordinary method isn't reachable through the class, but a virtual one and a
        // static one are.
        assert!(
            lua.run_str("return binder.update")
                .unwrap_err()
                .contains("no static 'update' in class 'binder'")
        );
        assert_eq!(
            lua.run_str("return type(binder.net_spawn), type(binder.make), type(binder().make)")
                .unwrap()[2],
            Value::Str("nil".into())
        );
        assert!(
            lua.run_str("binder().updates = 3")
                .unwrap_err()
                .contains("property 'updates' is read only")
        );
        assert!(lua.run_str("binder.update({})").is_err());
    }

    #[test]
    fn the_engine_reaches_what_a_script_overrode() {
        let mut lua = engine();
        lua.run_str(
            "class 'my_binder' (binder)
             function my_binder:__init() super() self.log = {} end
             function my_binder:net_spawn(data)
                 self.log[#self.log + 1] = 'script ' .. tostring(data)
                 return binder.net_spawn(self, data)
             end
             class 'plain_binder' (binder)
             function plain_binder:__init() super() end",
        )
        .unwrap();
        let mine = lua.run_ref("return my_binder()").unwrap();
        let plain = lua.run_ref("return plain_binder()").unwrap();
        // The script's version runs, and calls the engine's own through the class.
        assert_eq!(
            lua.call_member(&mine, "net_spawn", &[Value::Str("packet".into())])
                .unwrap(),
            vec![Value::Bool(true)]
        );
        assert_eq!(lua.with_object(&mine, |b: &Binder| b.spawns).unwrap(), 1);
        // A class that didn't override it gets the engine's.
        assert_eq!(
            lua.call_member(&plain, "net_spawn", &[Value::Nil]).unwrap(),
            vec![Value::Bool(true)]
        );
        assert_eq!(lua.with_object(&plain, |b: &Binder| b.spawns).unwrap(), 1);
        // The script's constants come with the class it built on.
        assert_eq!(
            numbers(lua.run_str("return my_binder.MAX").unwrap()),
            vec![64.0]
        );
        assert!(lua.call_member(&mine, "no_such_member", &[]).is_err());
        lua.release(mine);
        lua.release(plain);
    }

    #[test]
    fn an_engine_class_built_on_another() {
        let mut lua = engine();
        // The base's methods work on it, and it passes where the base is expected.
        assert_eq!(numbers(lua.run_str("local d = dog() d:lose_leg() return d:legs(), d:tricks(), legs_of(d), legs_of(animal()), dog.KINGDOM").unwrap()), vec![3.0, 2.0, 3.0, 4.0, 1.0]);
        assert!(
            lua.run_str("return legs_of(binder())")
                .unwrap_err()
                .contains("argument 1: a animal expected")
        );
        assert!(lua.run_str("return animal().tricks").unwrap()[0] == Value::Nil);
    }

    #[test]
    fn an_object_in_use_cant_be_used_again() {
        let mut lua = engine();
        assert_eq!(
            numbers(
                lua.run_str(
                    "local a, b = binder.make(), binder.make() a:merge(b) return a.updates"
                )
                .unwrap()
            ),
            vec![200.0]
        );
        let error = lua
            .run_str("local a = binder.make() a:merge(a)")
            .unwrap_err();
        assert!(
            error.contains("is in use by the call it was passed to"),
            "{error}"
        );
        // The refusal leaves the object usable.
        assert_eq!(
            numbers(
                lua.run_str(
                    "local a = binder.make() pcall(a.merge, a, a) a:update(1) return a.updates"
                )
                .unwrap()
            ),
            vec![101.0]
        );
    }

    #[test]
    fn engine_objects_are_dropped_with_their_script_objects() {
        DROPPED.with(|d| d.set(0));
        {
            let mut lua = engine();
            lua.run_str("for i = 1, 10 do local b = binder() end collectgarbage('collect') collectgarbage('collect')").unwrap();
            assert_eq!(DROPPED.with(Cell::get), 10);
            lua.run_str("kept = binder()").unwrap();
            lua.run_str("collectgarbage('collect')").unwrap();
            assert_eq!(DROPPED.with(Cell::get), 10);
        }
        // Closing the state collects the rest.
        assert_eq!(DROPPED.with(Cell::get), 11);

        // An error in `__finalize` still drops the engine object, and a failing
        // derived `__init` still clears the global `super`.
        DROPPED.with(|d| d.set(0));
        let mut lua = engine();
        lua.run_str(
            "class 'bad_fin' (binder)
             function bad_fin:__init() super() end
             function bad_fin:__finalize() error('finalize boom') end
             do local x = bad_fin() end
             collectgarbage('collect') collectgarbage('collect')",
        )
        .unwrap();
        assert_eq!(DROPPED.with(Cell::get), 1);
        assert_eq!(
            lua.run_str(
                "class 'bad_init' (binder)
                 function bad_init:__init() error('init boom') end
                 local ok = pcall(bad_init)
                 return ok, type(super)"
            )
            .unwrap(),
            vec![Value::Bool(false), Value::Str("nil".into())]
        );
    }
}
