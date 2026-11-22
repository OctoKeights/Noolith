//! luabind's class system as the games' scripts see it: the port of the Lua
//! side of `ThirdParty/luabind` (`open.cpp`, `create_class.cpp`,
//! `class_rep.cpp`, `object_rep.cpp` and `class_registry.cpp`).
//!
//! ```lua
//! class "motivator_binder" (object_binder)
//! function motivator_binder:__init(obj) super(obj) ... end
//! local binder = motivator_binder(obj)
//! ```
//!
//! It keeps luabind's quirks, because the scripts were written against them:
//! - `class "name"` puts the class in the calling script's local `this` table
//!   (X-Ray's change: the script's namespace), or in the globals if there is
//!   none.
//! - Deriving copies the base's members into the new class at that moment (all
//!   but `__init` and `__finalize`). A member given to the base afterwards
//!   isn't seen by the derived class.
//! - A class's members live in two tables: one the objects read, and one
//!   `Class.member` reads.
//! - An object starts out sharing its class's member table, and gets a table of
//!   its own at the first assignment to it.
//! - `super(...)` is a global that exists while a constructor runs.
//! - Every operator goes to a member of that name (`__eq`, `__tostring`,
//!   `__call`, ...). An object whose class has none raises "No such operator
//!   defined".
//!
//! Unlike the rest of the crate (see `state`), these functions are luabind's C
//! functions line for line: they use Lua's C interface directly and raise Lua
//! errors themselves. That is safe here because they hold nothing but plain
//! numbers and pointers, so there is no Rust value alive for an error to pass
//! over.

use crate::ffi::*;
use std::ffi::{CStr, c_char, c_int, c_void};

/// luabind's `class_rep`, as far as script classes need it. It lives in a Lua
/// userdata and is never collected: like luabind's, it holds a reference to
/// itself.
#[repr(C)]
pub struct ClassRep {
    /// The members objects read (`m_table`).
    table: c_int,
    /// The members `Class.member` reads (`m_default_table`).
    default_table: c_int,
    self_ref: c_int,
    /// The name, kept as a Lua string.
    name_ref: c_int,
    name: *const c_char,
    /// The class it derives from (`bases()[0]`), or null.
    base: *mut ClassRep,
    /// True for a class made by a script; false for one the engine registers.
    lua_class: bool,
    /// An engine class's named numbers (`m_static_constants`: its enums), as a
    /// table. `LUA_NOREF` for none.
    constants: c_int,
}

/// luabind's `object_rep`: an object of a class. `instance` is the engine
/// object behind it, or null for a pure script object.
#[repr(C)]
pub struct ObjectRep {
    pub(crate) instance: *mut c_void,
    pub(crate) class: *mut ClassRep,
}

/// Drops the engine object behind a script object that is being collected. It
/// is set by `engine_class`, which knows what `instance` points at.
pub(crate) type DropInstance = unsafe fn(instance: *mut c_void);
static DROP_INSTANCE: std::sync::OnceLock<DropInstance> = std::sync::OnceLock::new();

pub(crate) fn set_drop_instance(function: DropInstance) {
    let _ = DROP_INSTANCE.set(function);
}

// The registry keys of the two metatables, and the mark of a property. Their
// addresses are what count.
//
// luabind tells its own functions by their addresses. Rust doesn't promise a
// function one address, so a property is told by this mark and an object by its
// metatable.
static CLASS_METATABLE_KEY: u8 = 1;
static INSTANCE_METATABLE_KEY: u8 = 2;
static PROPERTY_MARK: u8 = 3;

const OPERATORS: [&CStr; 14] = [
    c"__add",
    c"__sub",
    c"__mul",
    c"__div",
    c"__mod",
    c"__pow",
    c"__lt",
    c"__le",
    c"__eq",
    c"__call",
    c"__unm",
    c"__tostring",
    c"__concat",
    c"__len",
];

unsafe fn push_registry(l: *mut lua_State, key: &'static u8) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_pushlightuserdata(l, key as *const u8 as *mut c_void);
        lua_rawget(l, LUA_REGISTRYINDEX);
    }
}

unsafe fn get_table(l: *mut lua_State, class: *mut ClassRep) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_rawgeti(l, LUA_REGISTRYINDEX, (*class).table);
    }
}

unsafe fn get_default_table(l: *mut lua_State, class: *mut ClassRep) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_rawgeti(l, LUA_REGISTRYINDEX, (*class).default_table);
    }
}

/// `property_tag`: a property is a closure of this function over its get and
/// set functions.
unsafe extern "C-unwind" fn property_tag(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_pushstring(
            l,
            c"luabind: property_tag function can't be called".as_ptr(),
        );
        lua_error(l)
    }
}

/// `make_property`: the scripts' `property(get [, set])`.
unsafe extern "C-unwind" fn make_property(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let args = lua_gettop(l);
        if args == 0 || args > 2 {
            lua_pushstring(
                l,
                c"make_property() called with wrong number of arguments.".as_ptr(),
            );
            lua_error(l);
        }
        if args == 1 {
            lua_pushnil(l);
        }
        lua_pushlightuserdata(l, &PROPERTY_MARK as *const u8 as *mut c_void);
        lua_pushcclosure(l, property_tag, 3);
        1
    }
}

/// Returns whether the value on top of the stack is a property (in luabind,
/// whether its C function is `property_tag`).
unsafe fn is_property(l: *mut lua_State) -> bool {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        if lua_tocfunction(l, -1).is_none() || lua_getupvalue(l, -1, 3).is_null() {
            return false;
        }
        let mark = lua_type(l, -1) == LUA_TLIGHTUSERDATA
            && lua_touserdata(l, -1) == &PROPERTY_MARK as *const u8 as *mut c_void;
        lua_pop(l, 1);
        mark
    }
}

/// What `super` is until the first constructor runs (luabind's
/// `deprecated_super`).
unsafe extern "C-unwind" fn deprecated_super(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_pushstring(
        l,
        c"DEPRECATION: 'super' has been deprecated in favor of directly calling the base class __init() function. This error can be disabled by calling 'luabind::disable_super_deprecation()'."
            .as_ptr(),
    );
        lua_error(l)
    }
}

/// `is_class_rep`: returns whether the value at `index` is a class.
unsafe fn is_class_rep(l: *mut lua_State, index: c_int) -> bool {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        if lua_getmetatable(l, index) == 0 {
            return false;
        }
        lua_pushstring(l, c"__luabind_classrep".as_ptr());
        lua_gettable(l, -2);
        let is = lua_toboolean(l, -1) != 0;
        lua_pop(l, 2);
        is
    }
}

/// `copy_member_table`: expects the destination and the source tables on the
/// stack, and copies all but `__init` and `__finalize`.
unsafe fn copy_member_table(l: *mut lua_State) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_pushnil(l);
        while lua_next(l, -2) != 0 {
            lua_pushstring(l, c"__init".as_ptr());
            if lua_equal(l, -1, -3) != 0 {
                lua_pop(l, 2);
                continue;
            }
            lua_pop(l, 1);
            lua_pushstring(l, c"__finalize".as_ptr());
            if lua_equal(l, -1, -3) != 0 {
                lua_pop(l, 2);
                continue;
            }
            lua_pop(l, 1);
            lua_pushvalue(l, -2); // copy key
            lua_insert(l, -2);
            lua_settable(l, -5);
        }
    }
}

/// `class_rep::shared_init` for a script class: expects the new userdata on top
/// of the stack.
unsafe fn init_class(l: *mut lua_State, class: *mut ClassRep, name_index: c_int) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_newtable(l);
        (*class).table = luaL_ref(l, LUA_REGISTRYINDEX);
        lua_newtable(l);
        (*class).default_table = luaL_ref(l, LUA_REGISTRYINDEX);
        lua_pushvalue(l, name_index);
        (*class).name = lua_tolstring(l, -1, std::ptr::null_mut());
        (*class).name_ref = luaL_ref(l, LUA_REGISTRYINDEX);
        (*class).base = std::ptr::null_mut();
        (*class).lua_class = true;
        (*class).constants = LUA_NOREF;

        push_registry(l, &CLASS_METATABLE_KEY);
        lua_setmetatable(l, -2);

        lua_pushvalue(l, -1); // duplicate our user data
        (*class).self_ref = luaL_ref(l, LUA_REGISTRYINDEX);
    }
}

/// `create_class::stage2`: what `class "name"` returns, called with the base:
/// `(base)`.
unsafe extern "C-unwind" fn create_class_stage2(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let class = lua_touserdata(l, lua_upvalueindex(1)).cast::<ClassRep>();
        if !is_class_rep(l, 1) {
            lua_pushstring(l, c"expected class to derive from or a newline".as_ptr());
            lua_error(l);
        }
        let base = lua_touserdata(l, 1).cast::<ClassRep>();
        derive(l, class, base);
        0
    }
}

/// `add_base_class` and the copying of the base's members that follows it.
pub(crate) unsafe fn derive(l: *mut lua_State, class: *mut ClassRep, base: *mut ClassRep) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        (*class).base = base;
        // Import all the static constants.
        if (*base).constants != LUA_NOREF {
            if (*class).constants == LUA_NOREF {
                lua_newtable(l);
                (*class).constants = luaL_ref(l, LUA_REGISTRYINDEX);
            }
            lua_rawgeti(l, LUA_REGISTRYINDEX, (*class).constants);
            lua_rawgeti(l, LUA_REGISTRYINDEX, (*base).constants);
            lua_pushnil(l);
            while lua_next(l, -2) != 0 {
                lua_pushvalue(l, -2);
                lua_insert(l, -2);
                lua_rawset(l, -5);
            }
            lua_pop(l, 2);
        }

        // Copy the base class's members.
        get_table(l, class);
        get_table(l, base);
        copy_member_table(l);

        get_default_table(l, class);
        get_default_table(l, base);
        copy_member_table(l);
        lua_pop(l, 4);
    }
}

/// `create_class::stage1`: the scripts' `class "name"`.
unsafe extern "C-unwind" fn create_class_stage1(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        if lua_gettop(l) != 1 || lua_type(l, 1) != LUA_TSTRING || lua_isnumber(l, 1) != 0 {
            lua_pushstring(l, c"invalid construct, expected class name".as_ptr());
            lua_error(l);
        }
        let name = lua_tolstring(l, 1, std::ptr::null_mut());
        if CStr::from_ptr(name).to_bytes().len() != lua_objlen(l, 1) {
            lua_pushstring(
                l,
                c"luabind does not support class names with extra nulls".as_ptr(),
            );
            lua_error(l);
        }

        // Try to add the class to the namespace, if a local "this" exists.
        let mut index: Option<c_int> = None;
        let mut ar = std::mem::MaybeUninit::<lua_Debug>::zeroed();
        if lua_getstack(l, 1, ar.as_mut_ptr()) != 0 {
            let mut i = 1;
            loop {
                let local = lua_getlocal(l, ar.as_ptr(), i);
                i += 1;
                if local.is_null() {
                    break;
                }
                if CStr::from_ptr(local).to_bytes() == b"this" {
                    if lua_istable(l, -1) {
                        index = Some(lua_gettop(l));
                    } else {
                        lua_pop(l, 1);
                    }
                    break;
                }
                lua_pop(l, 1); // remove variable value
            }
        }

        let class = lua_newuserdata(l, std::mem::size_of::<ClassRep>()).cast::<ClassRep>();
        init_class(l, class, 1);

        // Make the class available globally.
        match index {
            None => {
                lua_pushvalue(l, -1);
                lua_setglobal(l, name);
            }
            Some(index) => {
                lua_pushstring(l, name);
                lua_pushvalue(l, -2);
                lua_settable(l, index);
                lua_remove(l, index);
            }
        }

        // Also add it to the closure, as the return value.
        lua_pushcclosure(l, create_class_stage2, 1);
        1
    }
}

/// `push_new_instance`: pushes a new object of the class, sharing the class's
/// member table.
pub(crate) unsafe fn push_new_instance(l: *mut lua_State, class: *mut ClassRep) -> *mut ObjectRep {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let object = lua_newuserdata(l, std::mem::size_of::<ObjectRep>()).cast::<ObjectRep>();
        (*object).instance = std::ptr::null_mut();
        (*object).class = class;
        get_table(l, class);
        lua_setfenv(l, -2);
        push_registry(l, &INSTANCE_METATABLE_KEY);
        lua_setmetatable(l, -2);
        object
    }
}

/// `class_rep::super_callback`: the global `super` while a constructor runs. It
/// calls the base's `__init` on the object being made.
unsafe extern "C-unwind" fn super_callback(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let args = lua_gettop(l);
        let class = lua_touserdata(l, lua_upvalueindex(1)).cast::<ClassRep>();
        let base = (*class).base;

        if (*base).base.is_null() {
            lua_pushnil(l);
            lua_setglobal(l, c"super".as_ptr());
        } else {
            lua_pushlightuserdata(l, base.cast());
            lua_pushvalue(l, lua_upvalueindex(2));
            lua_pushcclosure(l, super_callback, 2);
            lua_setglobal(l, c"super".as_ptr());
        }

        get_table(l, base);
        lua_pushstring(l, c"__init".as_ptr());
        lua_gettable(l, -2);
        lua_insert(l, 1);
        lua_pop(l, 1);

        lua_pushvalue(l, lua_upvalueindex(2));
        lua_insert(l, 2);

        let status = lua_pcall(l, args + 1, 0, 0);

        lua_pushnil(l);
        lua_setglobal(l, c"super".as_ptr());
        if status != 0 {
            return lua_error(l);
        }
        0
    }
}

/// `class_rep::constructor_dispatcher`: a class called, `Class(...)`, makes the
/// object and runs its `__init`.
unsafe extern "C-unwind" fn constructor_dispatcher(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let class = lua_touserdata(l, 1).cast::<ClassRep>();
        let args = lua_gettop(l);

        push_new_instance(l, class);

        // X-Ray turns luabind's "super deprecation" off, so `super` is always there.
        if (*class).lua_class && !(*class).base.is_null() {
            lua_pushvalue(l, 1);
            lua_pushvalue(l, -2);
            lua_pushcclosure(l, super_callback, 2);
            lua_setglobal(l, c"super".as_ptr());
        }

        lua_pushvalue(l, -1);
        lua_replace(l, 1);

        get_table(l, class);
        lua_pushstring(l, c"__init".as_ptr());
        lua_gettable(l, -2);

        lua_insert(l, 1);

        lua_pop(l, 1);
        lua_insert(l, 1);

        let status = lua_pcall(l, args, 0, 0);

        lua_pushnil(l);
        lua_setglobal(l, c"super".as_ptr());
        if status != 0 {
            return lua_error(l);
        }

        // Noolith's check in luabind: an engine class, or a script class built on one,
        // must have its engine object by now. An object without one would fail at its
        // first use.
        let made = lua_touserdata(l, -1).cast::<ObjectRep>();
        if !made.is_null() && needs_instance(class) && (*made).instance.is_null() {
            if !(*class).lua_class {
                lua_pushfstring(
                    l,
                    c"no constructor of %s takes these arguments".as_ptr(),
                    (*class).name,
                );
            } else {
                lua_pushfstring(
                    l,
                    c"%s was made without its C++ base (its __init didn't construct it)".as_ptr(),
                    (*class).name,
                );
            }
            lua_error(l);
        }
        1
    }
}

/// Returns whether the class's objects carry an engine object: an engine class,
/// or a script class with one among its bases.
unsafe fn needs_instance(mut class: *mut ClassRep) -> bool {
    // SAFETY: the callers pass a class that is null or live, as are its bases.
    unsafe {
        while !class.is_null() {
            if !(*class).lua_class {
                return true;
            }
            class = (*class).base;
        }
        false
    }
}

/// `class_rep::lua_settable_dispatcher`: `Class.member = value` and `function
/// Class:member()`.
unsafe extern "C-unwind" fn class_settable(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let class = lua_touserdata(l, 1).cast::<ClassRep>();

        // Get the first table.
        get_table(l, class);
        // Copy the key and the value.
        lua_pushvalue(l, -3);
        lua_pushvalue(l, -3);
        lua_rawset(l, -3);
        // Pop the table.
        lua_pop(l, 1);

        // Get the default table.
        get_default_table(l, class);
        lua_replace(l, 1);
        lua_rawset(l, -3);
        0
    }
}

/// `class_rep::static_class_gettable`: `Class.member`.
unsafe extern "C-unwind" fn class_gettable(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let class = lua_touserdata(l, 1).cast::<ClassRep>();

        // Look in the static function table.
        get_default_table(l, class);
        lua_pushvalue(l, 2);
        lua_gettable(l, -2);
        if !lua_isnil(l, -1) {
            return 1;
        }
        lua_pop(l, 2);

        let key = lua_tolstring(l, 2, std::ptr::null_mut());
        if key.is_null() || CStr::from_ptr(key).to_bytes().len() != lua_objlen(l, 2) {
            lua_pushnil(l);
            return 1;
        }
        // An engine class's static constants.
        if (*class).constants != LUA_NOREF {
            lua_rawgeti(l, LUA_REGISTRYINDEX, (*class).constants);
            lua_pushvalue(l, 2);
            lua_rawget(l, -2);
            if !lua_isnil(l, -1) {
                return 1;
            }
            lua_pop(l, 2);
        }
        lua_pushfstring(
            l,
            c"no static '%s' in class '%s'".as_ptr(),
            key,
            (*class).name,
        );
        lua_error(l)
    }
}

/// `destroy_instance`: an object is collected, and its `__finalize` runs.
unsafe extern "C-unwind" fn destroy_instance(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_pushstring(l, c"__finalize".as_ptr());
        lua_gettable(l, 1);
        if lua_isnil(l, -1) {
            lua_pop(l, 1);
        } else {
            lua_pushvalue(l, 1);
            if lua_pcall(l, 1, 0, 0) != 0 {
                lua_pop(l, 1);
            }
        }
        let object = lua_touserdata(l, 1).cast::<ObjectRep>();
        if !object.is_null() && !(*object).instance.is_null() {
            if let Some(drop_instance) = DROP_INSTANCE.get() {
                drop_instance((*object).instance);
            }
            (*object).instance = std::ptr::null_mut();
        }
        lua_pushnil(l);
        lua_setmetatable(l, 1);
        0
    }
}

/// `set_instance_value`: `object.member = value`.
unsafe extern "C-unwind" fn set_instance_value(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_getfenv(l, 1);
        lua_pushvalue(l, 2);
        lua_rawget(l, -2);

        if lua_isnil(l, -1) && lua_getmetatable(l, -2) != 0 {
            lua_pushvalue(l, 2);
            lua_rawget(l, -2);
            lua_replace(l, -3);
            lua_pop(l, 1);
        }

        if is_property(l) {
            // This member is a property: extract the "set" function and call it.
            lua_getupvalue(l, -1, 2);
            if lua_isnil(l, -1) {
                lua_pushfstring(
                    l,
                    c"property '%s' is read only".as_ptr(),
                    lua_tolstring(l, 2, std::ptr::null_mut()),
                );
                lua_error(l);
            }
            lua_pushvalue(l, 1);
            lua_pushvalue(l, 3);
            lua_call(l, 2, 0);
            return 0;
        }

        lua_pop(l, 1);

        // The object still shares its class's table, so it gets its own, with the
        // class's behind it.
        if lua_getmetatable(l, 4) == 0 {
            lua_newtable(l);
            lua_pushvalue(l, -1);
            lua_setfenv(l, 1);
            lua_pushvalue(l, 4);
            lua_setmetatable(l, -2);
        } else {
            lua_pop(l, 1);
        }

        lua_pushvalue(l, 2);
        lua_pushvalue(l, 3);
        lua_rawset(l, -3);
        0
    }
}

/// `get_instance_value`: `object.member`, the object's own or else its class's.
unsafe extern "C-unwind" fn get_instance_value(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_getfenv(l, 1);
        lua_pushvalue(l, 2);
        lua_rawget(l, -2);

        if lua_isnil(l, -1) && lua_getmetatable(l, -2) != 0 {
            lua_pushvalue(l, 2);
            lua_rawget(l, -2);
        }

        if is_property(l) {
            // This member is a property: extract the "get" function and call it.
            lua_getupvalue(l, -1, 1);
            lua_pushvalue(l, 1);
            lua_call(l, 1, 1);
        }
        1
    }
}

/// `get_instance`: returns the object at `index`, or null if the value isn't
/// one.
pub(crate) unsafe fn get_instance(l: *mut lua_State, index: c_int) -> *mut ObjectRep {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let mut result = lua_touserdata(l, index).cast::<ObjectRep>();
        if result.is_null() || lua_getmetatable(l, index) == 0 {
            return std::ptr::null_mut();
        }
        push_registry(l, &INSTANCE_METATABLE_KEY);
        if lua_rawequal(l, -1, -2) == 0 {
            result = std::ptr::null_mut();
        }
        lua_pop(l, 2);
        result
    }
}

/// `dispatch_operator`: an operator on an object goes to its member of that
/// name.
unsafe extern "C-unwind" fn dispatch_operator(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        for i in 0..2 {
            if !get_instance(l, 1 + i).is_null() {
                let mut nargs = lua_gettop(l);

                lua_pushvalue(l, lua_upvalueindex(1));
                lua_gettable(l, 1 + i);

                if lua_isnil(l, -1) {
                    lua_pop(l, 1);
                    continue;
                }

                lua_insert(l, 1); // move the function to the bottom

                let unary = lua_toboolean(l, lua_upvalueindex(2)) != 0;
                if unary {
                    nargs = 1;
                    lua_remove(l, 3); // remove trailing nil
                }

                lua_call(l, nargs, 1);
                return 1;
            }
        }

        lua_settop(l, 0);
        lua_pushstring(l, c"No such operator defined".as_ptr());
        lua_error(l)
    }
}

/// `push_instance_metatable`: pushes the metatable every object has.
unsafe fn push_instance_metatable(l: *mut lua_State) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_newtable(l);

        lua_pushcclosure(l, destroy_instance, 0);
        lua_setfield(l, -2, c"__gc".as_ptr());

        lua_pushcclosure(l, get_instance_value, 0);
        lua_setfield(l, -2, c"__index".as_ptr());

        lua_pushcclosure(l, set_instance_value, 0);
        lua_setfield(l, -2, c"__newindex".as_ptr());

        for name in OPERATORS {
            lua_pushstring(l, name.as_ptr());
            lua_pushvalue(l, -1);
            let unary = name == c"__unm" || name == c"__len";
            lua_pushboolean(l, unary as c_int);
            lua_pushcclosure(l, dispatch_operator, 2);
            lua_settable(l, -3);
        }
    }
}

/// `create_cpp_class_metatable` (the script classes' is the same): pushes the
/// metatable every class has.
unsafe fn push_class_metatable(l: *mut lua_State) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_newtable(l);

        // Mark the table with our tag, which says that the userdata that has this
        // metatable is a `class_rep`.
        lua_pushstring(l, c"__luabind_classrep".as_ptr());
        lua_pushboolean(l, 1);
        lua_rawset(l, -3);

        lua_pushstring(l, c"__call".as_ptr());
        lua_pushcclosure(l, constructor_dispatcher, 0);
        lua_rawset(l, -3);

        lua_pushstring(l, c"__index".as_ptr());
        lua_pushcclosure(l, class_gettable, 0);
        lua_rawset(l, -3);

        lua_pushstring(l, c"__newindex".as_ptr());
        lua_pushcclosure(l, class_settable, 0);
        lua_rawset(l, -3);
    }
}

/// Makes a new engine class of that name, a global, as registering a
/// `class_<T>("name")` does. Leaves the stack as it was.
pub(crate) unsafe fn new_engine_class(l: *mut lua_State, name: &CStr) -> *mut ClassRep {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_pushstring(l, name.as_ptr());
        let name_index = lua_gettop(l);
        let class = lua_newuserdata(l, std::mem::size_of::<ClassRep>()).cast::<ClassRep>();
        init_class(l, class, name_index);
        (*class).lua_class = false;
        lua_setglobal(l, name.as_ptr());
        lua_pop(l, 1);
        class
    }
}

/// Gives a class a member, as `Class.name = value` from a script does. Expects
/// the value on top of the stack, and pops it.
pub(crate) unsafe fn set_member(l: *mut lua_State, class: *mut ClassRep, name: &CStr) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        get_table(l, class);
        lua_pushvalue(l, -2);
        lua_setfield(l, -2, name.as_ptr());
        lua_pop(l, 1);
        get_default_table(l, class);
        lua_insert(l, -2);
        lua_setfield(l, -2, name.as_ptr());
        lua_pop(l, 1);
    }
}

/// Gives a class a member its objects see but `Class.name` doesn't, as luabind
/// does with an engine class's ordinary methods and properties. Expects the
/// value on top of the stack, and pops it.
pub(crate) unsafe fn set_object_member(l: *mut lua_State, class: *mut ClassRep, name: &CStr) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        get_table(l, class);
        lua_insert(l, -2);
        lua_setfield(l, -2, name.as_ptr());
        lua_pop(l, 1);
    }
}

/// Gives a class a member only `Class.name` sees (a static function). Expects
/// the value on top of the stack, and pops it.
pub(crate) unsafe fn set_static_member(l: *mut lua_State, class: *mut ClassRep, name: &CStr) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        get_default_table(l, class);
        lua_insert(l, -2);
        lua_setfield(l, -2, name.as_ptr());
        lua_pop(l, 1);
    }
}

/// Derives an engine class from another engine class
/// (`class_registration::register_`'s bases): it gets the base's constants, and
/// those of its members it doesn't have itself. Please call it after the
/// class's own members are in.
pub(crate) unsafe fn derive_engine(l: *mut lua_State, class: *mut ClassRep, base: *mut ClassRep) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        (*class).base = base;
        if (*base).constants != LUA_NOREF {
            if (*class).constants == LUA_NOREF {
                lua_newtable(l);
                (*class).constants = luaL_ref(l, LUA_REGISTRYINDEX);
            }
            lua_rawgeti(l, LUA_REGISTRYINDEX, (*class).constants);
            lua_rawgeti(l, LUA_REGISTRYINDEX, (*base).constants);
            lua_pushnil(l);
            while lua_next(l, -2) != 0 {
                lua_pushvalue(l, -2);
                lua_insert(l, -2);
                lua_rawset(l, -5);
            }
            lua_pop(l, 2);
        }
        for defaults in [false, true] {
            if defaults {
                get_default_table(l, class);
                get_default_table(l, base);
            } else {
                get_table(l, class);
                get_table(l, base);
            }
            lua_pushnil(l);
            while lua_next(l, -2) != 0 {
                lua_pushvalue(l, -2); // copy key
                lua_gettable(l, -5);
                if !lua_isnil(l, -1) {
                    lua_pop(l, 2);
                    continue;
                }
                lua_pop(l, 1);
                lua_pushvalue(l, -2); // copy key
                lua_insert(l, -2);
                lua_settable(l, -5);
            }
            lua_pop(l, 2);
        }
    }
}

/// Gives an engine class a named number (an enum's value).
pub(crate) unsafe fn set_constant(
    l: *mut lua_State,
    class: *mut ClassRep,
    name: &CStr,
    value: f64,
) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        if (*class).constants == LUA_NOREF {
            lua_newtable(l);
            (*class).constants = luaL_ref(l, LUA_REGISTRYINDEX);
        }
        lua_rawgeti(l, LUA_REGISTRYINDEX, (*class).constants);
        lua_pushnumber(l, value);
        lua_setfield(l, -2, name.as_ptr());
        lua_pop(l, 1);
    }
}

/// Makes a property of the get and set functions on top of the stack (set may
/// be nil), and leaves it in their place.
pub(crate) unsafe fn push_property(l: *mut lua_State) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_pushlightuserdata(l, &PROPERTY_MARK as *const u8 as *mut c_void);
        lua_pushcclosure(l, property_tag, 3);
    }
}

/// `luabind::open`: gives a state the class system: the globals `class`,
/// `property` and `super`.
///
/// # Safety
/// `l` is a live state's main thread, and this is called once for it.
pub unsafe fn open(l: *mut lua_State) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        lua_pushlightuserdata(l, &CLASS_METATABLE_KEY as *const u8 as *mut c_void);
        push_class_metatable(l);
        lua_rawset(l, LUA_REGISTRYINDEX);

        lua_pushlightuserdata(l, &INSTANCE_METATABLE_KEY as *const u8 as *mut c_void);
        push_instance_metatable(l);
        lua_rawset(l, LUA_REGISTRYINDEX);

        // Add the functions (class, cast etc.).
        lua_pushcclosure(l, create_class_stage1, 0);
        lua_setglobal(l, c"class".as_ptr());

        lua_pushcclosure(l, make_property, 0);
        lua_setglobal(l, c"property".as_ptr());

        lua_pushcclosure(l, deprecated_super, 0);
        lua_setglobal(l, c"super".as_ptr());
    }
}

/// Returns whether the class at 1 has the member named at 2, an engine method
/// or a script one (Catalogue.cpp's `HasMember`).
pub(crate) unsafe fn has_member(l: *mut lua_State) -> bool {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        if !is_class_rep(l, 1) || !matches!(lua_type(l, 2), LUA_TSTRING | LUA_TNUMBER) {
            return false;
        }
        let class = lua_touserdata(l, 1).cast::<ClassRep>();
        get_table(l, class);
        lua_pushvalue(l, 2);
        lua_rawget(l, -2);
        let has = lua_type(l, -1) != LUA_TNIL;
        lua_settop(l, -3);
        has
    }
}

/// Gives the class at 1 the constant named at 2 with the value at 3, unless it
/// has one of that name where luabind finds a class's statics (Catalogue.cpp's
/// `AddConstant`).
pub(crate) unsafe fn add_constant(l: *mut lua_State) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        if !is_class_rep(l, 1) || !matches!(lua_type(l, 2), LUA_TSTRING | LUA_TNUMBER) {
            return;
        }
        let class = lua_touserdata(l, 1).cast::<ClassRep>();
        if (*class).constants != LUA_NOREF {
            lua_rawgeti(l, LUA_REGISTRYINDEX, (*class).constants);
            lua_pushvalue(l, 2);
            lua_rawget(l, -2);
            let is_static = lua_type(l, -1) != LUA_TNIL;
            lua_settop(l, -3);
            if is_static {
                return;
            }
        }
        get_default_table(l, class);
        lua_pushvalue(l, 2);
        lua_rawget(l, -2);
        let known = lua_type(l, -1) != LUA_TNIL;
        lua_settop(l, -2);
        if !known {
            lua_pushvalue(l, 2);
            lua_pushvalue(l, 3);
            lua_rawset(l, -3);
        }
        lua_settop(l, -2);
    }
}
