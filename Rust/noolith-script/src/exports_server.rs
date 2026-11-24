//! The server entities as the scripts see them, the port of
//! `ScriptServerObjects.cpp` (OpenXRay xrServerEntities/*_script*.cpp and
//! xrServer_script_macroses.h): `CALifeSmartTerrainTask`, the brains and the
//! `cse_*` classes, each with the virtual functions X-Ray lets a script class
//! override. A script class derives from them (as `se_stalker` from
//! `cse_alife_human_stalker`), and the engine's calls reach its overrides.
//! `net_packet` is in `net_packet`.
//!
//! A script's object and the simulator share one `ServerObject`. Every class
//! has its own Rust type (`Cse<K>`) so that each is registered as itself, and
//! all of them hand out the same `ServerHandle`. The functions are plain
//! functions that take the object for as long as they need it, since the
//! engine's calls to a script's override come back here.

use crate::engine::Core;
use crate::engine_class::{ClassBuilder, ScriptClass};
use crate::exports::QUIET;
use crate::ffi::*;
use crate::math::Fvector;
use crate::net_packet::ScriptPacket;
use crate::server_objects::*;
use crate::state::{Lua, RustFunction, Stack, Value};
use noolith_data::cpp::{f64_to_i32, f64_to_u32};
use noolith_data::text::{from_game_bytes, to_game_bytes};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::ffi::{CStr, c_int, c_void};
use std::rc::Rc;

/// What every server class's script object holds.
pub struct ServerHandle(pub ServerRef);

impl ScriptClass for ServerHandle {}

/// The script object of class `K` (a `Kind`'s number).
pub struct Cse<const K: u16> {
    handle: ServerHandle,
}

impl<const K: u16> ScriptClass for Cse<K> {
    fn base_ref(&self, wanted: TypeId) -> Option<&dyn Any> {
        (wanted == TypeId::of::<ServerHandle>()).then_some(&self.handle as &dyn Any)
    }
    fn base_mut(&mut self, wanted: TypeId) -> Option<&mut dyn Any> {
        (wanted == TypeId::of::<ServerHandle>()).then_some(&mut self.handle as &mut dyn Any)
    }
}

/// `cse_alife_trader_abstract` itself: a class the scripts see but make no
/// objects of.
pub struct TraderAbstractClass;

impl ScriptClass for TraderAbstractClass {}

/// `CALifeMonsterBrain`: a monster's (or, as a human's, a person's) brain.
pub struct BrainRef {
    object: ServerRef,
    human: bool,
}

impl ScriptClass for BrainRef {}

/// `CALifeHumanBrain`.
pub struct HumanBrainRef(BrainRef);

impl ScriptClass for HumanBrainRef {
    fn base_ref(&self, wanted: TypeId) -> Option<&dyn Any> {
        (wanted == TypeId::of::<BrainRef>()).then_some(&self.0 as &dyn Any)
    }
    fn base_mut(&mut self, wanted: TypeId) -> Option<&mut dyn Any> {
        (wanted == TypeId::of::<BrainRef>()).then_some(&mut self.0 as &mut dyn Any)
    }
}

impl ScriptClass for SmartTerrainTask {}

#[derive(Clone, Copy)]
enum VectorField {
    Position,
    Angle,
    Torso,
}

/// A server object's vector as the scripts hold it. luabind hands out a
/// reference, so `object.position.x = 1` moves the object.
struct VectorRef {
    object: ServerRef,
    field: VectorField,
}

impl ScriptClass for VectorRef {
    fn with_base(&self, wanted: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        if wanted != TypeId::of::<Fvector>() {
            return false;
        }
        let Ok(object) = self.object.try_borrow() else {
            return false;
        };
        let vec = match self.field {
            VectorField::Position => &object.position,
            VectorField::Angle => &object.angle,
            VectorField::Torso => &object.torso,
        };
        f(vec);
        true
    }
    fn with_base_mut(&mut self, wanted: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        if wanted != TypeId::of::<Fvector>() {
            return false;
        }
        let Ok(mut object) = self.object.try_borrow_mut() else {
            return false;
        };
        let vec = match self.field {
            VectorField::Position => &mut object.position,
            VectorField::Angle => &mut object.angle,
            VectorField::Torso => &mut object.torso,
        };
        f(vec);
        true
    }
}

/// `SRotation` / `Fvector` hybrid for `o_torso`: supports both property access
/// (`se_obj.o_torso.x`, C++ parity) and method call (`se_obj:o_torso().yaw`,
/// Clear Sky).
struct TorsoRef {
    object: ServerRef,
}

impl ScriptClass for TorsoRef {
    fn with_base(&self, wanted: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        if wanted != TypeId::of::<Fvector>() {
            return false;
        }
        let Ok(object) = self.object.try_borrow() else {
            return false;
        };
        f(&object.torso);
        true
    }
    fn with_base_mut(&mut self, wanted: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        if wanted != TypeId::of::<Fvector>() {
            return false;
        }
        let Ok(mut object) = self.object.try_borrow_mut() else {
            return false;
        };
        f(&mut object.torso);
        true
    }
}

const OBJECTS_TABLE: &CStr = c"noolith.server_objects";
const SPAWN_INIS_TABLE: &CStr = c"noolith.spawn_inis";

/// Pushes a table of the registry, made weak (`mode`) the first time.
unsafe fn weak_table(l: *mut lua_State, name: &CStr, mode: &CStr) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_getfield(l, LUA_REGISTRYINDEX, name.as_ptr());
        if lua_istable(l, -1) {
            return;
        }
        lua_pop(l, 1);
        lua_newtable(l);
        lua_newtable(l);
        lua_pushstring(l, mode.as_ptr());
        lua_setfield(l, -2, c"__mode".as_ptr());
        lua_setmetatable(l, -2);
        lua_pushvalue(l, -1);
        lua_setfield(l, LUA_REGISTRYINDEX, name.as_ptr());
    }
}

fn key(object: &ServerRef) -> *mut c_void {
    Rc::as_ptr(object) as *mut c_void
}

impl Core {
    /// Makes a server object from system.ltx and the config files, once the
    /// simulator has been made (`ServerConfig`).
    pub fn new_server_object(&self, kind: Kind, section: &str) -> ServerObject {
        if !self.server_config.borrow().ready {
            return ServerObject::new(kind, section, None, &|_| None);
        }
        let system = self.system_ini();
        let system = system.borrow();
        let read = |file: &str| {
            self.host()
                .read_file(&format!(
                    "{}/{}",
                    self.config_dir(),
                    file.replace('\\', "/")
                ))
                .map(|bytes| from_game_bytes(&bytes))
        };
        ServerObject::new(kind, section, Some(&system), &read)
    }

    /// Returns a game vertex's place: on the level the objects are on, its level
    /// vertex's, and otherwise the game vertex's own
    /// (`ServerConfig::vertexPosition`).
    pub fn vertex_position(&self, game_vertex: u16, level_vertex: u32) -> Fvector {
        let level_name = self.level_name();
        let mut graphs = self.graphs().borrow_mut();
        let Some((point, on_level)) = graphs
            .game()
            .filter(|graph| graph.valid_vertex_id(u32::from(game_vertex)))
            .map(|graph| {
                let v = &graph.vertices()[game_vertex as usize];
                let current = if level_name.is_empty() {
                    None
                } else {
                    graph.find_level(&level_name)
                };
                (
                    v.level_point,
                    current.is_some_and(|level| level.id == v.level_id),
                )
            })
        else {
            return Fvector::default();
        };
        if on_level
            && let Some(level) = graphs
                .level(&level_name)
                .filter(|level| level.valid_vertex_id(level_vertex))
        {
            let p = level.position(level_vertex);
            return Fvector::new(p[0], p[1], p[2]);
        }
        Fvector::new(point[0], point[1], point[2])
    }

    /// Pushes the script object of a server object, or nil if the scripts no longer
    /// hold it.
    pub fn push_server_object(&self, object: &ServerRef) {
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let l = self.state();
            weak_table(l, OBJECTS_TABLE, c"v");
            lua_pushlightuserdata(l, key(object));
            lua_rawget(l, -2);
            lua_remove(l, -2);
        }
    }
}

/// Returns the server object at `index`. Anything else makes the call quiet.
fn object(stack: &Stack, index: i32) -> Result<ServerRef, String> {
    stack
        .with(index, |h: &ServerHandle| h.0.clone())
        .map_err(|_| QUIET.to_string())
}

/// Returns the server object at `index` if its class is `kind` or built on it.
fn object_of(stack: &Stack, index: i32, kind: Kind) -> Result<ServerRef, String> {
    let o = object(stack, index)?;
    let fits = o.try_borrow().is_ok_and(|o| o.kind.is(kind));
    if fits { Ok(o) } else { Err(QUIET.to_string()) }
}

fn trader(stack: &Stack) -> Result<ServerRef, String> {
    let o = object(stack, 1)?;
    let fits = o.try_borrow().is_ok_and(|o| o.kind.is_trader());
    if fits { Ok(o) } else { Err(QUIET.to_string()) }
}

fn packet(stack: &Stack, index: i32) -> Result<ScriptPacket, String> {
    stack
        .with(index, |p: &ScriptPacket| p.clone())
        .map_err(|_| QUIET.to_string())
}

fn int(stack: &Stack, index: i32) -> i32 {
    f64_to_i32(stack.number_lenient(index))
}

fn number(stack: &mut Stack, value: f64) -> Result<i32, String> {
    stack.push_number(value);
    Ok(1)
}

fn boolean(stack: &mut Stack, value: bool) -> Result<i32, String> {
    stack.push_bool(value);
    Ok(1)
}

fn text(stack: &mut Stack, value: &str) -> Result<i32, String> {
    stack.push(&Value::Str(value.to_string()));
    Ok(1)
}

/// A function's failure that is only a wrong call does nothing (see
/// `exports::QUIET`).
fn quietly(result: Result<i32, String>) -> Result<i32, String> {
    crate::exports::quiet(result)
}

macro_rules! f {
    ($body:expr_2021) => {
        |s: &mut Stack| -> Result<i32, String> {
            let body: fn(&mut Stack) -> Result<i32, String> = $body;
            quietly(body(s))
        }
    };
}

// ---- The virtual functions: each class's own version (`K` is the class asked)
// ----

fn construct<const K: u16>(stack: &mut Stack) -> Result<Cse<K>, String> {
    let kind = Kind::from_number(K);
    let section = stack.string_lenient(2);
    let made = match stack.core() {
        Some(core) => core.new_server_object(kind, &section),
        None => ServerObject::new(kind, &section, None, &|_| None),
    };
    let made = Rc::new(RefCell::new(made));
    // The script object being made is the one the engine finds the server object's
    // by.
    // SAFETY: the state that called this function, live while the function runs.
    unsafe {
        let l = stack.l;
        weak_table(l, OBJECTS_TABLE, c"v");
        lua_pushlightuserdata(l, key(&made));
        lua_pushvalue(l, 1);
        lua_rawset(l, -3);
        lua_pop(l, 1);
    }
    Ok(Cse {
        handle: ServerHandle(made),
    })
}

fn state_read<const K: u16>(s: &mut Stack) -> Result<i32, String> {
    quietly((|| {
        let o = object(s, 1)?;
        let p = packet(s, 2)?;
        let kind = Kind::from_number(K);
        let (group_id, members) = {
            let mut o = o.try_borrow_mut().map_err(|_| QUIET.to_string())?;
            let mut p = p.0.try_borrow_mut().map_err(|_| QUIET.to_string())?;
            o.state_read(kind, &mut p);
            if kind == Kind::Group && o.id != 0xFFFF {
                (o.id, o.members.clone())
            } else {
                (0xFFFF, Vec::new())
            }
        };
        if group_id != 0xFFFF
            && let Some(alife) = s.core().and_then(Core::alife)
        {
            let pace = members
                .first()
                .and_then(|&first| alife.object(first))
                .and_then(|first| {
                    let f = first.borrow();
                    f.kind
                        .is(Kind::Monster)
                        .then_some((f.travel_speed, f.level_travel_speed))
                });
            if let Some((going, level_going)) = pace
                && let Ok(mut g) = o.try_borrow_mut()
            {
                g.going_speed = going;
                g.level_going_speed = level_going;
            }
            for member in members {
                alife.on_group_member(group_id, member, true);
            }
        }
        Ok(0)
    })())
}

fn state_write<const K: u16>(s: &mut Stack) -> Result<i32, String> {
    quietly((|| {
        let o = object(s, 1)?;
        let p = packet(s, 2)?;
        let o = o.try_borrow().map_err(|_| QUIET.to_string())?;
        let mut p = p.0.try_borrow_mut().map_err(|_| QUIET.to_string())?;
        o.state_write(Kind::from_number(K), &mut p);
        Ok(0)
    })())
}

fn init<const K: u16>(s: &mut Stack) -> Result<i32, String> {
    if object(s, 1).is_err() {
        return Ok(0);
    }
    s.push_copy(1);
    Ok(1)
}

/// A function that asks the object something as class `K`.
macro_rules! asks {
    ($name:ident, $o:ident, $level:ident, $answer:expr_2021, $push:ident) => {
        fn $name<const K: u16>(s: &mut Stack) -> Result<i32, String> {
            let Ok(o) = object(s, 1) else { return Ok(0) };
            let answer = {
                let $o = o.borrow();
                let $level = Kind::from_number(K);
                $answer
            };
            $push(s, answer)
        }
    };
}

/// `can_switch_online` and `can_switch_offline`. With a boolean, the flag is
/// set instead.
macro_rules! switch {
    ($name:ident, $flag:ident, $ask:ident) => {
        fn $name<const K: u16>(s: &mut Stack) -> Result<i32, String> {
            let Ok(o) = object(s, 1) else { return Ok(0) };
            if let Value::Bool(value) = s.value(2) {
                o.borrow_mut().set_flag($flag, value);
                return Ok(0);
            }
            let answer = o.borrow().$ask(Kind::from_number(K));
            boolean(s, answer)
        }
    };
}

switch!(can_switch_online, SWITCH_ONLINE, can_switch_online);
switch!(can_switch_offline, SWITCH_OFFLINE, can_switch_offline);
asks!(interactive, o, level, o.interactive(level), boolean);
asks!(
    used_ai_locations,
    o,
    level,
    o.used_ai_locations(level),
    boolean
);
asks!(can_save, o, level, o.can_save(level), boolean);
asks!(g_team, o, level, f64::from(o.g_team(level)), number);
asks!(g_squad, o, level, f64::from(o.g_squad(level)), number);
asks!(g_group, o, level, f64::from(o.g_group(level)), number);

/// A virtual function that does nothing in the engine.
fn nothing(_: &mut Stack) -> Result<i32, String> {
    Ok(0)
}

fn answers_false(s: &mut Stack) -> Result<i32, String> {
    boolean(s, false)
}

fn answers_true(s: &mut Stack) -> Result<i32, String> {
    boolean(s, true)
}

fn answers_zero(s: &mut Stack) -> Result<i32, String> {
    number(s, 0.0)
}

/// A null pointer: nil.
fn answers_nil(s: &mut Stack) -> Result<i32, String> {
    s.push(&Value::Nil);
    Ok(1)
}

fn on_death<const K: u16>(s: &mut Stack) -> Result<i32, String> {
    let Ok(o) = object(s, 1) else { return Ok(0) };
    // The simulator's clock, for an object of the simulator's.
    let in_simulator = o.borrow().in_simulator;
    let time = s
        .core()
        .filter(|_| in_simulator)
        .and_then(|core| core.alife().map(|alife| alife.game_time(core)))
        .unwrap_or(0);
    o.borrow_mut().on_death(Kind::from_number(K), time);
    Ok(0)
}

/// `update`: a monster's and a squad's are the simulator's, and the zones' do
/// nothing.
fn update<const K: u16>(s: &mut Stack) -> Result<i32, String> {
    let Ok(o) = object(s, 1) else { return Ok(0) };
    let Some(core) = s.core() else { return Ok(0) };
    let level = Kind::from_number(K);
    let done = if level.is(Kind::Monster) {
        match core.alife() {
            Some(alife) => alife.monster_update(core, &o),
            // No simulator: only the question it asks first.
            None => core.virtual_bool(&o, "interactive").map(|_| ()),
        }
    } else if level.is(Kind::Group) {
        core.alife()
            .map_or(Ok(()), |alife| alife.group_update(core, &o))
    } else {
        Ok(())
    };
    done.map_err(crate::exports_alife::script_error)?;
    Ok(0)
}

/// `on_unregister`: a monster leaves its squad.
fn on_unregister<const K: u16>(s: &mut Stack) -> Result<i32, String> {
    let Ok(o) = object(s, 1) else { return Ok(0) };
    if !Kind::from_number(K).is(Kind::Monster) {
        return Ok(0);
    }
    let (id, group_id, in_simulator) = {
        let o = o.borrow();
        (o.id, o.group_id, o.in_simulator)
    };
    if group_id != 0xFFFF
        && in_simulator
        && let Some(alife) = s.core().and_then(|core| core.alife())
        && let Some(squad) = alife
            .object(group_id)
            .filter(|squad| squad.borrow().kind.is(Kind::Group))
    {
        alife.group_unregister_member(&squad, id);
    }
    Ok(0)
}

/// `cse_alife_monster_abstract:force_set_goodwill(goodwill, to)`:
/// `RELATION_REGISTRY::ForceSetGoodwill`, the personal goodwill set so that the
/// general one comes to `goodwill`.
fn force_set_goodwill(s: &mut Stack) -> Result<i32, String> {
    let o = object_of(s, 1, Kind::Monster)?;
    let (goodwill, to) = (int(s, 2), int(s, 3) as u16);
    let Some(core) = s.core() else { return Ok(0) };
    let Some(alife) = core.alife() else {
        return Ok(0);
    };
    let id = o.borrow().id;
    let community = alife.community_of(id);
    let relation = alife.with_communities(core, |table| {
        table.relation(community, alife.community_of(to))
    });
    alife.set_goodwill(
        core,
        id,
        to,
        goodwill
            .wrapping_sub(alife.community_goodwill(community, to))
            .wrapping_sub(relation),
    );
    Ok(0)
}

// ---- The classes' own functions ----

fn vector_property(stack: &mut Stack, kind: Kind, field: VectorField) -> Result<i32, String> {
    let o = object_of(stack, 1, kind)?;
    if matches!(field, VectorField::Torso) {
        stack.push_object(TorsoRef { object: o })?;
    } else {
        stack.push_object_as::<Fvector, VectorRef>(VectorRef { object: o, field })?;
    }
    Ok(1)
}

fn set_vector_property(stack: &mut Stack, kind: Kind, field: VectorField) -> Result<i32, String> {
    let o = object_of(stack, 1, kind)?;
    let value = stack.get::<Fvector>(2).map_err(|_| QUIET.to_string())?;
    let mut o = o.borrow_mut();
    match field {
        VectorField::Position => o.position = value,
        VectorField::Angle => o.angle = value,
        VectorField::Torso => o.torso = value,
    }
    Ok(0)
}

/// `cse_abstract`'s and `game_object`'s `spawn_ini()`: the object's custom data
/// as an `ini_file`, kept with the object.
pub(crate) fn push_spawn_ini(stack: &mut Stack, o: &ServerRef) -> Result<i32, String> {
    let (stale, data) = {
        let o = o.borrow();
        (o.spawn_ini_stale, o.custom_data.clone())
    };
    // SAFETY: the state that called this function, live while the function runs.
    unsafe {
        let l = stack.l;
        weak_table(l, SPAWN_INIS_TABLE, c"k");
        if !stale {
            lua_pushvalue(l, 1);
            lua_rawget(l, -2);
            if !lua_isnil(l, -1) {
                lua_remove(l, -2);
                return Ok(1);
            }
            lua_pop(l, 1);
        }
        lua_getglobal(l, c"create_ini_file".as_ptr());
        let bytes = to_game_bytes(&data);
        // As C's string: up to the first zero.
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        lua_pushlstring(l, bytes.as_ptr().cast(), end);
        if lua_pcall(l, 1, 1, 0) != 0 {
            let mut length = 0usize;
            let message = lua_tolstring(l, -1, &mut length);
            let message = if message.is_null() {
                String::new()
            } else {
                from_game_bytes(std::slice::from_raw_parts(message.cast::<u8>(), length))
            };
            lua_pop(l, 2);
            return Err(message);
        }
        lua_pushvalue(l, 1);
        lua_pushvalue(l, -2);
        lua_rawset(l, -4);
        lua_remove(l, -2);
    }
    o.borrow_mut().spawn_ini_stale = false;
    Ok(1)
}

fn spawn_ini(stack: &mut Stack) -> Result<i32, String> {
    let o = object(stack, 1)?;
    push_spawn_ini(stack, &o)
}

unsafe extern "C-unwind" fn squad_members_iterator(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let index = lua_tonumber(l, lua_upvalueindex(2)) as c_int;
        lua_rawgeti(l, lua_upvalueindex(1), index);
        lua_pushnumber(l, f64::from(index + 1));
        lua_replace(l, lua_upvalueindex(2));
        1
    }
}

/// `sim_squad_scripted:squad_members()`: an iterator over {id = member id,
/// object = its server object}.
fn squad_members(stack: &mut Stack) -> Result<i32, String> {
    let o = object_of(stack, 1, Kind::Group)?;
    let members = o.borrow().members.clone();
    // SAFETY: the state that called this function, live while the function runs.
    unsafe {
        let l = stack.l;
        lua_newtable(l);
        let simulator = stack
            .core()
            .and_then(|core| core.alife().map(|alife| (core, alife)));
        for (i, id) in members.iter().enumerate() {
            lua_newtable(l);
            lua_pushnumber(l, f64::from(*id));
            lua_setfield(l, -2, c"id".as_ptr());
            if let Some((core, alife)) = &simulator {
                alife.push_script_object(core, *id);
                lua_setfield(l, -2, c"object".as_ptr());
            }
            lua_rawseti(l, -2, i as c_int + 1);
        }
        lua_pushnumber(l, 1.0);
        lua_pushcclosure(l, squad_members_iterator, 2);
    }
    Ok(1)
}

/// `CSE_SmartCover::set_available_loopholes`: the table of loophole names to
/// whether they're open.
fn set_available_loopholes(stack: &mut Stack) -> Result<i32, String> {
    let o = object_of(stack, 1, Kind::SmartCover)?;
    let mut loopholes = Vec::new();
    // SAFETY: the state that called this function, live while the function runs.
    unsafe {
        let l = stack.l;
        if lua_istable(l, 2) {
            lua_pushvalue(l, 2);
            lua_pushnil(l);
            while lua_next(l, -2) != 0 {
                if lua_type(l, -2) == LUA_TSTRING {
                    let mut length = 0usize;
                    let name = lua_tolstring(l, -2, &mut length);
                    loopholes.push((
                        from_game_bytes(std::slice::from_raw_parts(name.cast::<u8>(), length)),
                        lua_toboolean(l, -1) != 0,
                    ));
                }
                lua_pop(l, 1);
            }
            lua_pop(l, 1);
        }
    }
    o.borrow_mut().available_loopholes = loopholes;
    Ok(0)
}

/// A class's members that aren't virtual.
fn own_members<const K: u16>(mut b: ClassBuilder<'_, Cse<K>>) -> ClassBuilder<'_, Cse<K>> {
    let kind = Kind::from_number(K);
    match kind {
        Kind::Abstract => {
            b = b
                .property(
                    "id",
                    f!(|s| {
                        let v = object(s, 1)?.borrow().id;
                        number(s, f64::from(v))
                    }),
                    None,
                )
                .property(
                    "parent_id",
                    f!(|s| {
                        let v = object(s, 1)?.borrow().parent_id;
                        number(s, f64::from(v))
                    }),
                    None,
                )
                .property(
                    "script_version",
                    f!(|s| {
                        let v = object(s, 1)?.borrow().script_version;
                        number(s, f64::from(v))
                    }),
                    None,
                )
                .property(
                    "position",
                    f!(|s| vector_property(s, Kind::Abstract, VectorField::Position)),
                    Some(f!(|s| set_vector_property(
                        s,
                        Kind::Abstract,
                        VectorField::Position
                    ))),
                )
                .property(
                    "angle",
                    f!(|s| vector_property(s, Kind::Abstract, VectorField::Angle)),
                    Some(f!(|s| set_vector_property(
                        s,
                        Kind::Abstract,
                        VectorField::Angle
                    ))),
                )
                .function(
                    "name",
                    f!(|s| {
                        let v = object(s, 1)?.borrow().name_replace.clone();
                        text(s, &v)
                    }),
                )
                .function(
                    "section_name",
                    f!(|s| {
                        let v = object(s, 1)?.borrow().section_name.clone();
                        text(s, &v)
                    }),
                )
                .function(
                    "clsid",
                    f!(|s| {
                        let v = object(s, 1)?.borrow().script_clsid;
                        number(s, f64::from(v))
                    }),
                )
                .function(
                    "set_yaw",
                    f!(|s| {
                        object(s, 1)?.borrow_mut().angle.y = s.number_lenient(2) as f32;
                        Ok(0)
                    }),
                )
                .function("spawn_ini", f!(spawn_ini))
                // The member is virtual, so the object's own class reads.
                .function(
                    "UPDATE_Read",
                    f!(|s| {
                        let o = object(s, 1)?;
                        let p = packet(s, 2)?;
                        let mut o = o.try_borrow_mut().map_err(|_| QUIET.to_string())?;
                        let mut p = p.0.try_borrow_mut().map_err(|_| QUIET.to_string())?;
                        let kind = o.kind;
                        o.update_read(kind, &mut p);
                        Ok(0)
                    }),
                )
                .function(
                    "UPDATE_Write",
                    f!(|s| {
                        let o = object(s, 1)?;
                        let p = packet(s, 2)?;
                        let o = o.try_borrow().map_err(|_| QUIET.to_string())?;
                        let mut p = p.0.try_borrow_mut().map_err(|_| QUIET.to_string())?;
                        o.update_write(o.kind, &mut p);
                        Ok(0)
                    }),
                );
        }
        Kind::ALifeObject => {
            b = b
                .property(
                    "online",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::ALifeObject)?.borrow().online;
                        boolean(s, v)
                    }),
                    None,
                )
                .property(
                    "m_level_vertex_id",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::ALifeObject)?.borrow().level_vertex_id;
                        number(s, f64::from(v))
                    }),
                    Some(f!(|s| {
                        object_of(s, 1, Kind::ALifeObject)?
                            .borrow_mut()
                            .level_vertex_id = f64_to_u32(s.number_lenient(2));
                        Ok(0)
                    })),
                )
                .property(
                    "m_game_vertex_id",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::ALifeObject)?.borrow().game_vertex_id;
                        number(s, f64::from(v))
                    }),
                    Some(f!(|s| {
                        object_of(s, 1, Kind::ALifeObject)?
                            .borrow_mut()
                            .game_vertex_id = int(s, 2) as u16;
                        Ok(0)
                    })),
                )
                .property(
                    "m_story_id",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::ALifeObject)?.borrow().story_id;
                        number(s, f64::from(v))
                    }),
                    None,
                )
                .function(
                    "use_ai_locations",
                    f!(|s| {
                        object_of(s, 1, Kind::ALifeObject)?
                            .borrow_mut()
                            .set_flag(USED_AI_LOCATIONS, s.boolean(2));
                        Ok(0)
                    }),
                )
                .function(
                    "move_offline",
                    f!(|s| {
                        let o = object_of(s, 1, Kind::ALifeObject)?;
                        if let Value::Bool(value) = s.value(2) {
                            o.borrow_mut().set_flag(OFFLINE_NO_MOVE, !value);
                            return Ok(0);
                        }
                        let v = o.borrow().flags & OFFLINE_NO_MOVE == 0;
                        boolean(s, v)
                    }),
                )
                .function(
                    "visible_for_map",
                    f!(|s| {
                        let o = object_of(s, 1, Kind::ALifeObject)?;
                        if let Value::Bool(value) = s.value(2) {
                            o.borrow_mut().set_flag(VISIBLE_FOR_MAP, value);
                            return Ok(0);
                        }
                        let v = o.borrow().flags & VISIBLE_FOR_MAP != 0;
                        boolean(s, v)
                    }),
                );
        }
        Kind::Creature => {
            b = b
                .function(
                    "health",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::Creature)?.borrow().health;
                        number(s, f64::from(v))
                    }),
                )
                .function(
                    "alive",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::Creature)?.borrow().alive();
                        boolean(s, v)
                    }),
                )
                .property(
                    "team",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::Creature)?.borrow().team;
                        number(s, f64::from(v))
                    }),
                    Some(f!(|s| {
                        object_of(s, 1, Kind::Creature)?.borrow_mut().team = int(s, 2) as u8;
                        Ok(0)
                    })),
                )
                .property(
                    "squad",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::Creature)?.borrow().squad;
                        number(s, f64::from(v))
                    }),
                    Some(f!(|s| {
                        object_of(s, 1, Kind::Creature)?.borrow_mut().squad = int(s, 2) as u8;
                        Ok(0)
                    })),
                )
                .property(
                    "group",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::Creature)?.borrow().group;
                        number(s, f64::from(v))
                    }),
                    Some(f!(|s| {
                        object_of(s, 1, Kind::Creature)?.borrow_mut().group = int(s, 2) as u8;
                        Ok(0)
                    })),
                )
                .property(
                    "o_torso",
                    f!(|s| vector_property(s, Kind::Creature, VectorField::Torso)),
                    Some(f!(|s| set_vector_property(
                        s,
                        Kind::Creature,
                        VectorField::Torso
                    ))),
                );
        }
        Kind::Monster => {
            b = b
                .function(
                    "brain",
                    f!(|s| {
                        let o = object_of(s, 1, Kind::Monster)?;
                        s.push_object(BrainRef {
                            object: o,
                            human: false,
                        })?;
                        Ok(1)
                    }),
                )
                .function("force_set_goodwill", f!(force_set_goodwill))
                .property(
                    "m_smart_terrain_id",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::Monster)?.borrow().smart_terrain_id;
                        number(s, f64::from(v))
                    }),
                    Some(f!(|s| {
                        object_of(s, 1, Kind::Monster)?
                            .borrow_mut()
                            .smart_terrain_id = int(s, 2) as u16;
                        Ok(0)
                    })),
                )
                .function(
                    "smart_terrain_id",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::Monster)?.borrow().smart_terrain_id;
                        number(s, f64::from(v))
                    }),
                )
                .function(
                    "clear_smart_terrain",
                    f!(|s| {
                        object_of(s, 1, Kind::Monster)?
                            .borrow_mut()
                            .smart_terrain_id = 0xFFFF;
                        Ok(0)
                    }),
                )
                .property(
                    "group_id",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::Monster)?.borrow().group_id;
                        number(s, f64::from(v))
                    }),
                    None,
                )
                .function(
                    "kill",
                    f!(|s| {
                        object_of(s, 1, Kind::Monster)?.borrow_mut().health = 0.0;
                        Ok(0)
                    }),
                )
                .function(
                    "has_detector",
                    f!(|s| {
                        object_of(s, 1, Kind::Monster)?;
                        boolean(s, false)
                    }),
                )
                .function(
                    "smart_terrain_task_activate",
                    f!(|s| {
                        object_of(s, 1, Kind::Monster)?.borrow_mut().task_active = true;
                        Ok(0)
                    }),
                )
                .function(
                    "smart_terrain_task_deactivate",
                    f!(|s| {
                        object_of(s, 1, Kind::Monster)?.borrow_mut().task_active = false;
                        Ok(0)
                    }),
                )
                .function(
                    "rank",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::Monster)?.borrow().monster_rank;
                        number(s, f64::from(v))
                    }),
                )
                .function(
                    "travel_speed",
                    f!(|s| {
                        let o = object_of(s, 1, Kind::Monster)?;
                        if let Value::Number(value) = s.value(2) {
                            o.borrow_mut().travel_speed = value as f32;
                            return Ok(0);
                        }
                        let v = o.borrow().travel_speed;
                        number(s, f64::from(v))
                    }),
                )
                .function(
                    "current_level_travel_speed",
                    f!(|s| {
                        let o = object_of(s, 1, Kind::Monster)?;
                        if let Value::Number(value) = s.value(2) {
                            o.borrow_mut().level_travel_speed = value as f32;
                            return Ok(0);
                        }
                        let v = o.borrow().level_travel_speed;
                        number(s, f64::from(v))
                    }),
                );
        }
        Kind::Human => {
            b = b.function(
                "brain",
                f!(|s| {
                    let o = object_of(s, 1, Kind::Human)?;
                    s.push_object(HumanBrainRef(BrainRef {
                        object: o,
                        human: true,
                    }))?;
                    Ok(1)
                }),
            );
        }
        Kind::Group => {
            b = b
                .function(
                    "register_member",
                    f!(|s| {
                        let o = object_of(s, 1, Kind::Group)?;
                        let member = int(s, 2) as u16;
                        match s.core().and_then(|core| core.alife()) {
                            Some(alife) => alife.group_register_member(&o, member),
                            None => {
                                let mut o = o.borrow_mut();
                                if !o.members.contains(&member) {
                                    o.members.push(member);
                                }
                            }
                        }
                        Ok(0)
                    }),
                )
                .function(
                    "unregister_member",
                    f!(|s| {
                        let o = object_of(s, 1, Kind::Group)?;
                        let member = int(s, 2) as u16;
                        match s.core().and_then(|core| core.alife()) {
                            Some(alife) => alife.group_unregister_member(&o, member),
                            None => o.borrow_mut().members.retain(|m| *m != member),
                        }
                        Ok(0)
                    }),
                )
                .function(
                    "commander_id",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::Group)?
                            .borrow()
                            .members
                            .first()
                            .copied()
                            .unwrap_or(0xFFFF);
                        number(s, f64::from(v))
                    }),
                )
                .function("squad_members", f!(squad_members))
                .function(
                    "npc_count",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::Group)?.borrow().members.len();
                        number(s, v as f64)
                    }),
                )
                .function(
                    "add_location_type",
                    f!(|s| {
                        let o = object_of(s, 1, Kind::Group)?;
                        let mask = s.string_lenient(2);
                        add_terrain_masks(&mut o.borrow_mut().terrain, &mask);
                        Ok(0)
                    }),
                )
                .function(
                    "clear_location_types",
                    f!(|s| {
                        object_of(s, 1, Kind::Group)?.borrow_mut().terrain.clear();
                        Ok(0)
                    }),
                )
                .function(
                    "force_change_position",
                    f!(|s| {
                        let o = object_of(s, 1, Kind::Group)?;
                        let position = s.get::<Fvector>(2).map_err(|_| QUIET.to_string())?;
                        o.borrow_mut().position = position;
                        Ok(0)
                    }),
                )
                .function(
                    "force_change_game_vertex_id",
                    f!(|s| {
                        object_of(s, 1, Kind::Group)?.borrow_mut().game_vertex_id =
                            int(s, 2) as u16;
                        Ok(0)
                    }),
                );
        }
        Kind::CustomZone => {
            b = b.function("spawn_artefacts", nothing);
        }
        Kind::SmartCover => {
            b = b
                .function(
                    "description",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::SmartCover)?
                            .borrow()
                            .cover_description
                            .clone();
                        text(s, &v)
                    }),
                )
                .function("set_available_loopholes", f!(set_available_loopholes));
        }
        Kind::Item => {
            b = b
                .function("has_upgrade", f!(|s| {
                    let o = object_of(s, 1, Kind::Item)?;
                    let v = matches!(s.value(2), Value::Str(upgrade) if o.borrow().has_upgrade(&upgrade));
                    boolean(s, v)
                }))
                .function("add_upgrade", f!(|s| {
                    let o = object_of(s, 1, Kind::Item)?;
                    if let Value::Str(upgrade) = s.value(2) {
                        o.borrow_mut().add_upgrade(&upgrade);
                    }
                    Ok(0)
                }));
        }
        Kind::Weapon => {
            b = b
                .function(
                    "clone_addons",
                    f!(|s| {
                        let o = object_of(s, 1, Kind::Weapon)?;
                        if let Ok(other) = object_of(s, 2, Kind::Weapon) {
                            let flags = other.borrow().addon_flags;
                            o.borrow_mut().addon_flags = flags;
                        }
                        Ok(0)
                    }),
                )
                .function(
                    "set_ammo_elapsed",
                    f!(|s| {
                        object_of(s, 1, Kind::Weapon)?.borrow_mut().ammo_elapsed = int(s, 2) as u16;
                        Ok(0)
                    }),
                )
                .function(
                    "get_ammo_elapsed",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::Weapon)?.borrow().ammo_elapsed;
                        number(s, f64::from(v))
                    }),
                )
                .function(
                    "get_ammo_magsize",
                    f!(|s| {
                        let v = object_of(s, 1, Kind::Weapon)?.borrow().magazine_size;
                        number(s, f64::from(v))
                    }),
                );
        }
        _ => {}
    }
    if matches!(kind, Kind::Human | Kind::Trader | Kind::Actor) {
        // `CSE_ALifeTraderAbstract` is the other base of these, so its functions are
        // theirs. A person's rank is the trader's, not the monster's.
        for (name, function) in TRADER_FUNCTIONS {
            b = b.function(name, *function);
        }
    }
    b
}

const TRADER_FUNCTIONS: &[(&str, RustFunction)] = &[
    (
        "community",
        f!(|s| {
            let v = trader(s)?.borrow().trader.community_index;
            if v >= 0
                && let Some((core, alife)) = s.core().and_then(|c| c.alife().map(|a| (c, a)))
            {
                let name = alife.with_communities(core, |t| t.name(v).to_string());
                return text(s, &name);
            }
            number(s, f64::from(v))
        }),
    ),
    (
        "profile_name",
        f!(|s| {
            let v = trader(s)?.borrow().trader.character_profile.clone();
            text(s, &v)
        }),
    ),
    (
        "set_profile_name",
        f!(|s| {
            trader(s)?.borrow_mut().trader.character_profile = s.string_lenient(2);
            Ok(0)
        }),
    ),
    (
        "character_name",
        f!(|s| {
            let v = trader(s)?.borrow().trader.character_name.clone();
            text(s, &v)
        }),
    ),
    (
        "set_character_name",
        f!(|s| {
            trader(s)?.borrow_mut().trader.character_name = s.string_lenient(2);
            Ok(0)
        }),
    ),
    (
        "rank",
        f!(|s| {
            let v = trader(s)?.borrow().trader.rank;
            number(s, f64::from(v))
        }),
    ),
    (
        "set_rank",
        f!(|s| {
            trader(s)?.borrow_mut().trader.rank = int(s, 2);
            Ok(0)
        }),
    ),
    (
        "reputation",
        f!(|s| {
            let v = trader(s)?.borrow().trader.reputation;
            number(s, f64::from(v))
        }),
    ),
    (
        "character_icon",
        f!(|s| {
            let v = trader(s)?.borrow().trader.character_icon.clone();
            text(s, &v)
        }),
    ),
];

/// The sets of virtual functions of xrServer_script_macroses.h.
#[derive(Clone, Copy, PartialEq)]
enum Set {
    Abstract,
    ALife,
    Dynamic,
    Creature,
    Monster,
    Zone,
    Group,
    Item,
}

fn set_of(kind: Kind) -> Set {
    match kind {
        Kind::Abstract => Set::Abstract,
        Kind::ALifeObject => Set::ALife,
        Kind::Creature | Kind::Actor | Kind::Crow => Set::Creature,
        Kind::Monster | Kind::Human | Kind::Stalker | Kind::MonsterBase => Set::Monster,
        Kind::SmartZone
        | Kind::AnomalousZone
        | Kind::ZoneVisual
        | Kind::TorridZone
        | Kind::SmartCover => Set::Zone,
        Kind::Group => Set::Group,
        _ if kind.is(Kind::Item) => Set::Item,
        _ => Set::Dynamic,
    }
}

/// Registers class `K`, built on class `P` (`P` = `K` for on nothing).
fn register_kind<const K: u16, const P: u16>(lua: &mut Lua) -> Result<(), String> {
    let kind = Kind::from_number(K);
    debug_assert_eq!(kind.parent().map_or(K, |p| p as u16), P);
    let set = set_of(kind);
    let mut b = lua
        .class::<Cse<K>>(kind.lua_name())
        .constructor(construct::<K>);
    if P != K {
        b = b.base::<Cse<P>>();
    }
    b = b
        .virtual_function("STATE_Read", state_read::<K>)
        .virtual_function("STATE_Write", state_write::<K>)
        .virtual_function("init", init::<K>);
    if set != Set::Abstract {
        b = b
            .virtual_function("can_switch_online", can_switch_online::<K>)
            .virtual_function("can_switch_offline", can_switch_offline::<K>)
            .virtual_function("interactive", interactive::<K>)
            .virtual_function("used_ai_locations", used_ai_locations::<K>)
            .virtual_function("can_save", can_save::<K>);
    }
    if set != Set::Abstract && set != Set::ALife {
        b = b
            .virtual_function("on_spawn", nothing)
            .virtual_function("on_before_register", nothing)
            .virtual_function("on_register", nothing)
            .virtual_function("on_unregister", on_unregister::<K>)
            .virtual_function("keep_saved_data_anyway", answers_false)
            .virtual_function("switch_online", nothing)
            .virtual_function("switch_offline", nothing);
    }
    match set {
        Set::Creature | Set::Monster => {
            b = b
                .virtual_function("g_team", g_team::<K>)
                .virtual_function("g_squad", g_squad::<K>)
                .virtual_function("g_group", g_group::<K>)
                .virtual_function("on_death", on_death::<K>);
            if set == Set::Monster {
                b = b.virtual_function("update", update::<K>);
            }
        }
        Set::Zone => {
            b = b
                .virtual_function("update", update::<K>)
                .virtual_function("smart_touch", nothing)
                .virtual_function("enabled", answers_false)
                .virtual_function("suitable", answers_zero)
                .virtual_function("register_npc", nothing)
                .virtual_function("unregister_npc", nothing)
                .virtual_function("task", answers_nil)
                .virtual_function("detect_probability", answers_zero);
        }
        Set::Group => {
            b = b
                .virtual_function("update", update::<K>)
                .virtual_function("get_current_task", answers_nil);
        }
        Set::Item => {
            b = b.virtual_function("bfUseful", answers_true);
        }
        Set::Abstract | Set::ALife | Set::Dynamic => {}
    }
    own_members(b).register()
}

fn task_of(stack: &Stack, core: Option<&Core>) -> SmartTerrainTask {
    let mut task = SmartTerrainTask {
        game_vertex_id: 0xFFFF,
        level_vertex_id: 0xFFFF_FFFF,
        task_position: Fvector::default(),
        patrol: String::new(),
        patrol_point: 0,
    };
    match stack.value(2) {
        Value::Str(patrol) => {
            task.patrol = patrol;
            task.patrol_point = f64_to_u32(stack.number_lenient(3));
            let patrols = core.and_then(|core| core.server_config.borrow().patrols.clone());
            if let Some((game_vertex, level_vertex, position)) = patrols
                .as_ref()
                .and_then(|patrols| patrols.get(&task.patrol))
                .and_then(|points| points.get(task.patrol_point as usize))
            {
                task.game_vertex_id = *game_vertex;
                task.level_vertex_id = *level_vertex;
                task.task_position = Fvector::new(position[0], position[1], position[2]);
            }
        }
        _ => {
            task.game_vertex_id = int(stack, 2) as u16;
            task.level_vertex_id = f64_to_u32(stack.number_lenient(3));
        }
    }
    task
}

macro_rules! register {
    ($lua:ident, $kind:ident) => {
        register_kind::<{ Kind::$kind as u16 }, { Kind::$kind as u16 }>($lua)?
    };
    ($lua:ident, $kind:ident, $parent:ident) => {
        register_kind::<{ Kind::$kind as u16 }, { Kind::$parent as u16 }>($lua)?
    };
}

/// Registers the server classes (`ExportServerObjects`, but for `net_packet`).
pub fn register_server(lua: &mut Lua) -> Result<(), String> {
    lua.class::<TorsoRef>("__noolith_torso")
        .base::<Fvector>()
        .property(
            "yaw",
            f!(|s| {
                let v = s.get::<Fvector>(1).map_err(|_| QUIET.to_string())?;
                number(s, f64::from(v.x))
            }),
            Some(f!(|s| {
                let n = s.number_lenient(2) as f32;
                let _ = s.with_mut(1, |v: &mut Fvector| v.x = n);
                Ok(0)
            })),
        )
        .property(
            "pitch",
            f!(|s| {
                let v = s.get::<Fvector>(1).map_err(|_| QUIET.to_string())?;
                number(s, f64::from(v.y))
            }),
            Some(f!(|s| {
                let n = s.number_lenient(2) as f32;
                let _ = s.with_mut(1, |v: &mut Fvector| v.y = n);
                Ok(0)
            })),
        )
        .property(
            "roll",
            f!(|s| {
                let v = s.get::<Fvector>(1).map_err(|_| QUIET.to_string())?;
                number(s, f64::from(v.z))
            }),
            Some(f!(|s| {
                let n = s.number_lenient(2) as f32;
                let _ = s.with_mut(1, |v: &mut Fvector| v.z = n);
                Ok(0)
            })),
        )
        .function("__call", |s| {
            s.push_copy(1);
            Ok(1)
        })
        .register()?;
    let _ = lua.run_str("rawset(_G, '__noolith_torso', nil)");

    lua.class::<BrainRef>("CALifeMonsterBrain")
        .function(
            "can_choose_alife_tasks",
            f!(|s| {
                let (object, human) = s
                    .with(1, |b: &BrainRef| (b.object.clone(), b.human))
                    .map_err(|_| QUIET.to_string())?;
                let value = s.boolean(2);
                let mut object = object.borrow_mut();
                if human {
                    object.human_brain_can_choose_tasks = value;
                } else {
                    object.brain_can_choose_tasks = value;
                }
                Ok(0)
            }),
        )
        .function("update", nothing)
        .register()?;
    lua.class::<HumanBrainRef>("CALifeHumanBrain")
        .base::<BrainRef>()
        .register()?;
    lua.class::<SmartTerrainTask>("CALifeSmartTerrainTask")
        .constructor(|stack| Ok(task_of(stack, stack.core())))
        .function(
            "game_vertex_id",
            f!(|s| {
                let v = s
                    .with(1, |t: &SmartTerrainTask| t.game_vertex_id)
                    .map_err(|_| QUIET.to_string())?;
                number(s, f64::from(v))
            }),
        )
        .function(
            "level_vertex_id",
            f!(|s| {
                let v = s
                    .with(1, |t: &SmartTerrainTask| t.level_vertex_id)
                    .map_err(|_| QUIET.to_string())?;
                number(s, f64::from(v))
            }),
        )
        .function(
            "position",
            f!(|s| {
                let task = s
                    .get::<SmartTerrainTask>(1)
                    .map_err(|_| QUIET.to_string())?;
                // A patrol point's own place, or else the vertex's, once the simulator is there
                // to say.
                let position = match s
                    .core()
                    .filter(|core| task.patrol.is_empty() && core.server_config.borrow().ready)
                {
                    Some(core) => core.vertex_position(task.game_vertex_id, task.level_vertex_id),
                    None => task.task_position,
                };
                s.push_object(position)?;
                Ok(1)
            }),
        )
        .register()?;

    register!(lua, Abstract);
    register!(lua, ALifeObject, Abstract);
    register!(lua, Dynamic, ALifeObject);
    register!(lua, DynamicVisual, Dynamic);
    let mut trader_class = lua.class::<TraderAbstractClass>("cse_alife_trader_abstract");
    for (name, function) in TRADER_FUNCTIONS {
        trader_class = trader_class.function(name, *function);
    }
    trader_class.register()?;
    register!(lua, Creature, DynamicVisual);
    register!(lua, Monster, Creature);
    register!(lua, Human, Monster);
    register!(lua, Stalker, Human);
    register!(lua, MonsterBase, Monster);
    register!(lua, Trader, DynamicVisual);
    register!(lua, Actor, Creature);
    register!(lua, Crow, Creature);
    register!(lua, Restrictor, Dynamic);
    register!(lua, SmartZone, Restrictor);
    register!(lua, LevelChanger, Restrictor);
    register!(lua, CustomZone, Restrictor);
    register!(lua, AnomalousZone, CustomZone);
    register!(lua, ZoneVisual, AnomalousZone);
    register!(lua, TorridZone, CustomZone);
    register!(lua, Group, Dynamic);
    register!(lua, SmartCover, Dynamic);
    register!(lua, Physic, DynamicVisual);
    register!(lua, Lamp, DynamicVisual);
    register!(lua, Helicopter, DynamicVisual);
    register!(lua, Car, DynamicVisual);
    register!(lua, InventoryBox, DynamicVisual);
    register!(lua, Breakable, DynamicVisual);
    register!(lua, Climable, Dynamic);
    register!(lua, Item, DynamicVisual);
    register!(lua, Torch, Item);
    register!(lua, Detector, Torch);
    register!(lua, Artefact, Item);
    register!(lua, Pda, Item);
    register!(lua, Document, Item);
    register!(lua, Grenade, Item);
    register!(lua, Explosive, Item);
    register!(lua, Bolt, Item);
    register!(lua, Outfit, Item);
    register!(lua, Helmet, Item);
    register!(lua, Ammo, Item);
    register!(lua, Weapon, Item);
    register!(lua, Magazined, Weapon);
    register!(lua, MagazinedWGL, Magazined);
    register!(lua, Shotgun, Weapon);
    register!(lua, AutoShotgun, Shotgun);
    Ok(())
}
