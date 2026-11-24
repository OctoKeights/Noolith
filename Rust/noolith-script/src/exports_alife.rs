//! The A-Life simulator as the scripts see it, the exports of `ScriptALife.cpp`
//! (OpenXRay xrGame/alife_simulator_script.cpp): `alife()` and its
//! `alife_simulator`, and `relation_registry`.

use crate::alife::{ALife, Arg, SpawnPlace};
use crate::engine::Core;
use crate::engine_class::ScriptClass;
use crate::exports::QUIET;
use crate::exports_game::namespace_function;
use crate::exports_server::ServerHandle;
use crate::ffi::*;
use crate::math::Fvector;
use crate::server_objects::*;
use crate::state::{Lua, Stack, Value, push_function};
use noolith_data::cpp::{f64_to_i32, f64_to_u32};
use std::rc::Rc;

/// `alife_simulator`: the engine's one simulator.
pub struct ALifeHandle;

impl ScriptClass for ALifeHandle {}

/// A script the engine called from inside one of its functions failed. What the
/// function's caller gets is not the script's message (see `SCRIPT_ERROR`).
pub(crate) fn script_error(_: String) -> String {
    crate::state::SCRIPT_ERROR.to_string()
}

/// Returns the simulator a method was called on (the object at 1 is the
/// `alife()` handle).
fn simulator(stack: &Stack) -> Result<(&Core, Rc<ALife>), String> {
    if !stack.is::<ALifeHandle>(1) {
        return Err(QUIET.to_string());
    }
    let core = stack.core().ok_or_else(|| QUIET.to_string())?;
    let alife = core.alife().ok_or_else(|| QUIET.to_string())?;
    Ok((core, alife))
}

fn int(stack: &Stack, index: i32) -> i32 {
    f64_to_i32(stack.number_lenient(index))
}

fn id_arg(stack: &Stack, index: i32) -> u16 {
    int(stack, index) as u16
}

/// Pushes a server object for the scripts: its script object, or nil for none.
fn push_object(core: &Core, object: Option<&ServerRef>) -> Result<i32, String> {
    match object {
        Some(object) => core.push_server_object(object),
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        None => unsafe { lua_pushnil(core.state()) },
    }
    Ok(1)
}

fn server_object(stack: &Stack, index: i32) -> Option<ServerRef> {
    stack.with(index, |h: &ServerHandle| h.0.clone()).ok()
}

macro_rules! f {
    ($body:expr_2021) => {
        |s: &mut Stack| -> Result<i32, String> {
            let body: fn(&mut Stack) -> Result<i32, String> = $body;
            crate::exports::quiet(body(s))
        }
    };
}

fn object(stack: &mut Stack) -> Result<i32, String> {
    let (core, alife) = simulator(stack)?;
    let found = match stack.value(2) {
        Value::Str(name) => alife.object_by_name(&name),
        Value::Number(_) => alife.object(id_arg(stack, 2)),
        _ => return Err(QUIET.to_string()),
    };
    push_object(core, found.as_ref())
}

fn create(stack: &mut Stack) -> Result<i32, String> {
    let (core, alife) = simulator(stack)?;
    let Value::Str(section) = stack.value(2) else {
        return Err(QUIET.to_string());
    };
    let position = stack.get::<Fvector>(3).map_err(|_| QUIET.to_string())?;
    let (level_vertex, game_vertex) = (f64_to_u32(stack.number_lenient(4)), id_arg(stack, 5));
    let made = match stack.top() {
        5 => alife.spawn_item(
            core,
            &section,
            SpawnPlace {
                position,
                level_vertex,
                game_vertex,
            },
            0xFFFF,
            true,
        ),
        6 | 7 => {
            let parent = id_arg(stack, 6);
            let registration = stack.top() == 6 || stack.boolean(7);
            if parent != 0xFFFF && alife.object(parent).is_none() {
                None // "! invalid parent id specified"
            } else {
                alife.spawn_item(
                    core,
                    &section,
                    SpawnPlace {
                        position,
                        level_vertex,
                        game_vertex,
                    },
                    parent,
                    registration,
                )
            }
        }
        _ => return Err(QUIET.to_string()),
    };
    push_object(core, made.as_ref())
}

fn create_ammo(stack: &mut Stack) -> Result<i32, String> {
    let (core, alife) = simulator(stack)?;
    let Value::Str(section) = stack.value(2) else {
        return Err(QUIET.to_string());
    };
    let position = stack.get::<Fvector>(3).map_err(|_| QUIET.to_string())?;
    let (level_vertex, game_vertex, parent, count) = (
        f64_to_u32(stack.number_lenient(4)),
        id_arg(stack, 5),
        id_arg(stack, 6),
        int(stack, 7),
    );
    let made = if parent != 0xFFFF && alife.object(parent).is_none() {
        None
    } else {
        alife.spawn_item(
            core,
            &section,
            SpawnPlace {
                position,
                level_vertex,
                game_vertex,
            },
            parent,
            true,
        )
    };
    if let Some(ammo) = &made {
        let mut ammo = ammo.borrow_mut();
        if ammo.kind.is(Kind::Ammo) {
            ammo.ammo_left = count.max(0) as u16;
        }
    }
    push_object(core, made.as_ref())
}

fn release(stack: &mut Stack) -> Result<i32, String> {
    let (core, alife) = simulator(stack)?;
    let Some(object) = server_object(stack, 2) else {
        return Ok(0);
    };
    let (id, dynamic) = {
        let o = object.borrow();
        (o.id, o.kind.is(Kind::Dynamic))
    };
    // Only an object the simulator holds.
    if dynamic
        && alife
            .object(id)
            .is_some_and(|held| Rc::ptr_eq(&held, &object))
    {
        alife.release(core, &object);
    }
    Ok(0)
}

fn set_flag(stack: &mut Stack, flag: u32) -> Result<i32, String> {
    let (_, alife) = simulator(stack)?;
    if let Some(object) = alife.object(id_arg(stack, 2)) {
        object.borrow_mut().set_flag(flag, stack.boolean(3));
    }
    Ok(0)
}

fn kill_entity(stack: &mut Stack) -> Result<i32, String> {
    let (core, _) = simulator(stack)?;
    let Some(victim) = server_object(stack, 2) else {
        return Ok(0);
    };
    let killer = server_object(stack, 4);
    {
        let mut v = victim.borrow_mut();
        if !v.kind.is(Kind::Monster) {
            return Ok(0);
        }
        v.health = 0.0;
        if let Some(killer) = killer
            .as_ref()
            .filter(|killer| !Rc::ptr_eq(killer, &victim))
        {
            v.killer_id = killer.borrow().id;
        } else if killer.is_some() {
            v.killer_id = v.id;
        }
    }
    core.virtual_nothing(&victim, "on_death", &[Arg::Object(killer.as_ref())])
        .map_err(script_error)?;
    Ok(0)
}

fn iterate_objects(stack: &mut Stack) -> Result<i32, String> {
    let (core, alife) = simulator(stack)?;
    let l = stack.l;
    for id in alife.ids() {
        if alife.object(id).is_none() {
            continue;
        }
        // SAFETY: the state that called this function, live while the function runs.
        unsafe {
            let top = lua_gettop(l);
            lua_pushcclosure(l, crate::engine::traceback, 0);
            lua_pushvalue(l, 2);
            alife.push_script_object(core, id);
            if lua_pcall(l, 1, 1, top + 1) != 0 {
                lua_settop(l, top);
                return Err(script_error(String::new()));
            }
            // Whatever it gives is taken as a boolean, as luabind's call fails no cast.
            let stop = lua_toboolean(l, -1) != 0;
            lua_settop(l, top);
            if stop {
                break;
            }
        }
    }
    Ok(0)
}

fn clone_weapon(stack: &mut Stack) -> Result<i32, String> {
    let (core, alife) = simulator(stack)?;
    let Some(src) = server_object(stack, 2) else {
        return push_object(core, None);
    };
    let Value::Str(section) = stack.value(3) else {
        return Err(QUIET.to_string());
    };
    let position = stack.get::<Fvector>(4).map_err(|_| QUIET.to_string())?;
    let level_vertex = f64_to_u32(stack.number_lenient(5));
    let game_vertex = id_arg(stack, 6);
    let parent = if stack.top() >= 7 {
        id_arg(stack, 7)
    } else {
        0xFFFF
    };
    let registration = stack.top() < 8 || stack.boolean(8);
    let made = if parent != 0xFFFF && alife.object(parent).is_none() {
        None
    } else {
        alife.spawn_item(
            core,
            &section,
            SpawnPlace {
                position,
                level_vertex,
                game_vertex,
            },
            parent,
            registration,
        )
    };
    if let Some(dst) = &made
        && let (Ok(s), Ok(mut d)) = (src.try_borrow(), dst.try_borrow_mut())
    {
        d.condition = s.condition;
        d.upgrades = s.upgrades.clone();
        d.addon_flags = s.addon_flags;
        d.ammo_type = s.ammo_type;
        d.ammo_elapsed = s.ammo_elapsed;
    }
    push_object(core, made.as_ref())
}

struct AlifeIdIter {
    ids: Vec<u16>,
    cursor: usize,
    with_key: bool,
}

impl ScriptClass for AlifeIdIter {}

fn alife_iter_step(stack: &mut Stack) -> Result<i32, String> {
    let Some(core) = stack.core().and_then(|c| c.weak().upgrade()) else {
        return Ok(0);
    };
    let Some(alife) = core.alife() else {
        return Ok(0);
    };
    loop {
        let next = stack
            .with_mut(1, |it: &mut AlifeIdIter| {
                if it.cursor >= it.ids.len() {
                    None
                } else {
                    let id = it.ids[it.cursor];
                    it.cursor += 1;
                    Some((id, it.with_key))
                }
            })
            .ok()
            .flatten();
        let Some((id, with_key)) = next else {
            stack.push(&Value::Nil);
            return Ok(1);
        };
        if alife.object(id).is_some() {
            if with_key {
                stack.push_number(f64::from(id));
                alife.push_script_object(&core, id);
                return Ok(2);
            }
            alife.push_script_object(&core, id);
            return Ok(1);
        }
    }
}

fn objects_iter(stack: &mut Stack) -> Result<i32, String> {
    let (_, alife) = simulator(stack)?;
    let ids = alife.ids();
    // SAFETY: `stack.l` is live; pushing stateless C iterator closure + state object.
    unsafe { push_function(stack.l, alife_iter_step) };
    stack.push_object(AlifeIdIter {
        ids,
        cursor: 0,
        with_key: true,
    })?;
    Ok(2)
}

fn children_iter(stack: &mut Stack) -> Result<i32, String> {
    let (_, alife) = simulator(stack)?;
    let parent = id_arg(stack, 2);
    let ids = alife
        .object(parent)
        .map_or_else(Vec::new, |obj| obj.borrow().children.clone());
    // SAFETY: `stack.l` is live; pushing iterator closure + state object.
    unsafe { push_function(stack.l, alife_iter_step) };
    stack.push_object(AlifeIdIter {
        ids,
        cursor: 0,
        with_key: false,
    })?;
    Ok(2)
}

fn nothing(_: &mut Stack) -> Result<i32, String> {
    Ok(0)
}

/// Returns the simulator a `relation_registry` function works on.
fn relations(stack: &Stack) -> Option<(&Core, Rc<ALife>)> {
    let core = stack.core()?;
    Some((core, core.alife()?))
}

fn community(core: &Core, alife: &ALife, stack: &Stack, index: i32) -> Option<i32> {
    match stack.value(index) {
        Value::Str(name) => Some(alife.with_communities(core, |table| table.index(&name))),
        _ => None,
    }
}

fn number(stack: &mut Stack, value: f64) -> Result<i32, String> {
    stack.push_number(value);
    Ok(1)
}

/// Registers `alife_simulator`, `alife()` and `relation_registry`
/// (`ExportALife`).
pub fn register_alife(lua: &mut Lua) -> Result<(), String> {
    lua.class::<AlifeIdIter>("__noolith_alife_iter")
        .register()?;
    lua.class::<ALifeHandle>("alife_simulator")
        .function(
            "actor",
            f!(|s| {
                let (core, alife) = simulator(s)?;
                push_object(core, alife.actor().as_ref())
            }),
        )
        .function("object", f!(object))
        .function(
            "story_object",
            f!(|s| {
                let (core, alife) = simulator(s)?;
                push_object(
                    core,
                    alife.story_object(f64_to_u32(s.number_lenient(2))).as_ref(),
                )
            }),
        )
        .function(
            "spawn_id",
            f!(|s| {
                let (_, alife) = simulator(s)?;
                let id = alife.spawn_id_of(f64_to_u32(s.number_lenient(2)));
                number(s, f64::from(id))
            }),
        )
        .function(
            "valid_object_id",
            f!(|s| {
                simulator(s)?;
                let valid = id_arg(s, 2) != 0xFFFF;
                s.push_bool(valid);
                Ok(1)
            }),
        )
        .function(
            "has_info",
            f!(|s| {
                let (_, alife) = simulator(s)?;
                let has = alife.has_info(id_arg(s, 2), &s.string_lenient(3));
                s.push_bool(has);
                Ok(1)
            }),
        )
        .function(
            "dont_has_info",
            f!(|s| {
                let (_, alife) = simulator(s)?;
                let has = alife.has_info(id_arg(s, 2), &s.string_lenient(3));
                s.push_bool(!has);
                Ok(1)
            }),
        )
        .function("create", f!(create))
        .function("create_ammo", f!(create_ammo))
        .function("clone_weapon", f!(clone_weapon))
        .function(
            "register",
            f!(|s| {
                simulator(s)?;
                if s.top() >= 2 {
                    s.push_copy(2);
                    Ok(1)
                } else {
                    Ok(0)
                }
            }),
        )
        .function("release", f!(release))
        .function("objects", f!(objects_iter))
        .function("children", f!(children_iter))
        .function("set_switch_online", f!(|s| set_flag(s, SWITCH_ONLINE)))
        .function("set_switch_offline", f!(|s| set_flag(s, SWITCH_OFFLINE)))
        .function("set_interactive", f!(|s| set_flag(s, INTERACTIVE)))
        .function(
            "teleport_object",
            f!(|s| {
                let (_, alife) = simulator(s)?;
                // Supports both `(id, gvid, lvid, pos)` and Anomaly's `(id, pos, lvid, gvid)`.
                let (gvid, lvid, position) = if let Ok(pos) = s.get::<Fvector>(3) {
                    (id_arg(s, 5), f64_to_u32(s.number_lenient(4)), pos)
                } else {
                    let pos = s.get::<Fvector>(5).map_err(|_| QUIET.to_string())?;
                    (id_arg(s, 3), f64_to_u32(s.number_lenient(4)), pos)
                };
                if let Some(object) = alife.object(id_arg(s, 2)) {
                    let mut o = object.borrow_mut();
                    o.game_vertex_id = gvid;
                    o.level_vertex_id = lvid;
                    o.position = position;
                }
                Ok(0)
            }),
        )
        .function("kill_entity", f!(kill_entity))
        .function("add_in_restriction", nothing)
        .function("add_out_restriction", nothing)
        .function("remove_in_restriction", nothing)
        .function("remove_out_restriction", nothing)
        .function("remove_all_restrictions", nothing)
        .function(
            "set_objects_per_update",
            f!(|s| {
                let (_, alife) = simulator(s)?;
                alife.set_objects_per_update(f64_to_u32(s.number_lenient(2)));
                Ok(0)
            }),
        )
        .function("set_process_time", nothing)
        .function("iterate_objects", f!(iterate_objects))
        .function(
            "switch_distance",
            f!(|s| {
                let (_, alife) = simulator(s)?;
                if let Value::Number(distance) = s.value(2) {
                    alife.set_switch_distance(distance as f32);
                    return Ok(0);
                }
                number(s, f64::from(alife.switch_distance()))
            }),
        )
        .function(
            "set_switch_distance",
            f!(|s| {
                let (_, alife) = simulator(s)?;
                alife.set_switch_distance(s.number_lenient(2) as f32);
                Ok(0)
            }),
        )
        .function(
            "level_name",
            f!(|s| {
                let (core, alife) = simulator(s)?;
                let name = alife.level_name(core, int(s, 2));
                s.push(&Value::Str(name));
                Ok(1)
            }),
        )
        .function(
            "level_id",
            f!(|s| {
                let (core, alife) = simulator(s)?;
                let id = if s.top() < 2 || matches!(s.value(2), Value::Nil) {
                    alife
                        .actor()
                        .map(|a| alife.level_of_vertex(core, a.borrow().game_vertex_id))
                        .filter(|&id| id != 0xFF)
                        .unwrap_or_else(|| alife.level_id(core, &core.level_name()))
                } else {
                    alife.level_id(core, &s.string_lenient(2))
                };
                number(s, f64::from(id))
            }),
        )
        .register()?;
    lua.register("alife", |s| {
        if s.core().is_some_and(|core| core.alife().is_some()) {
            s.push_object(ALifeHandle)?;
        } else {
            s.push(&Value::Nil);
        }
        Ok(1)
    });

    namespace_function(lua, "relation_registry", "community_goodwill", |s| {
        let value = relations(s)
            .and_then(|(core, alife)| {
                Some(alife.community_goodwill(community(core, &alife, s, 1)?, id_arg(s, 2)))
            })
            .unwrap_or(0);
        number(s, f64::from(value))
    });
    namespace_function(lua, "relation_registry", "set_community_goodwill", |s| {
        if let Some((core, alife)) = relations(s)
            && let Some(index) = community(core, &alife, s, 1)
        {
            alife.set_community_goodwill(core, index, id_arg(s, 2), int(s, 3));
        }
        Ok(0)
    });
    namespace_function(lua, "relation_registry", "change_community_goodwill", |s| {
        if let Some((core, alife)) = relations(s)
            && let Some(index) = community(core, &alife, s, 1)
        {
            let to = id_arg(s, 2);
            alife.set_community_goodwill(
                core,
                index,
                to,
                alife.community_goodwill(index, to).wrapping_add(int(s, 3)),
            );
        }
        Ok(0)
    });
    namespace_function(lua, "relation_registry", "community_relation", |s| {
        let value = relations(s)
            .and_then(|(core, alife)| {
                let (from, to) = (
                    community(core, &alife, s, 1)?,
                    community(core, &alife, s, 2)?,
                );
                Some(alife.with_communities(core, |table| table.relation(from, to)))
            })
            .unwrap_or(0);
        number(s, f64::from(value))
    });
    namespace_function(lua, "relation_registry", "set_community_relation", |s| {
        if let Some((core, alife)) = relations(s)
            && let (Some(from), Some(to)) =
                (community(core, &alife, s, 1), community(core, &alife, s, 2))
        {
            let value = int(s, 3);
            alife.with_communities(core, |table| table.set_relation(from, to, value));
        }
        Ok(0)
    });
    namespace_function(
        lua,
        "relation_registry",
        "get_general_goodwill_between",
        |s| {
            let value = relations(s).map_or(0, |(core, alife)| {
                alife.general_goodwill(core, id_arg(s, 1), id_arg(s, 2))
            });
            number(s, f64::from(value))
        },
    );
    Ok(())
}
