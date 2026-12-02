//! The objects of the level as the scripts see them, the exports of
//! `ScriptObjects.cpp` (OpenXRay xrGame: script_game_object_script*.cpp,
//! script_binder_object_script.cpp and level_script.cpp).
//!
//! They are `game_object` (its own functions; a person's, the inventory's and
//! the rest come with their parts), `object_binder` for the scripts' binders to
//! build on, `device()`, and the level's functions that work on the objects,
//! the HUD, the weather and the post-process effectors.

use crate::engine::{Core, LogLevel};
use crate::engine_class::ScriptClass;
use crate::exports::{QUIET, quiet};
use crate::exports_game::namespace_function;
use crate::ffi::*;
use crate::game_object::{GameObject, ObjectRef};
use crate::math::Fvector;
use crate::server_objects::Kind;
use crate::state::{Lua, Stack, Value};
use noolith_data::cpp::f64_to_i32;
use noolith_data::game::shapes::RestrictorShapes;

/// `game_object`: an object of the level.
pub struct ObjectHandle(pub ObjectRef);

impl ScriptClass for ObjectHandle {}

/// `object_binder` (`CScriptBinderObject`): what a script's binder is built on.
pub struct Binder {
    object: Option<ObjectRef>,
}

impl ScriptClass for Binder {}

/// `render_device` (`CRenderDevice` as the scripts read it).
pub struct RenderDevice;

impl ScriptClass for RenderDevice {}

/// Returns the object a method was called on. Anything else makes the call
/// quiet.
pub(crate) fn this(stack: &Stack) -> Result<ObjectRef, String> {
    stack
        .with(1, |h: &ObjectHandle| h.0.clone())
        .map_err(|_| QUIET.to_string())
}

/// Returns the object a method was called on, with the engine.
pub(crate) fn this_core(stack: &Stack) -> Result<(&Core, ObjectRef), String> {
    let object = this(stack)?;
    Ok((stack.core().ok_or_else(|| QUIET.to_string())?, object))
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

fn vector(stack: &mut Stack, value: Fvector) -> Result<i32, String> {
    stack.push_object(value)?;
    Ok(1)
}

fn nothing(_: &mut Stack) -> Result<i32, String> {
    Ok(0)
}

macro_rules! f {
    ($body:expr_2021) => {
        |s: &mut Stack| -> Result<i32, String> {
            let body: fn(&mut Stack) -> Result<i32, String> = $body;
            quiet(body(s))
        }
    };
}

/// `CScriptGameObject::inside`: whether a space restrictor's shapes hold the
/// point (a sphere of radius epsilon about it), as `CSpaceRestrictor::inside`
/// tests it.
fn inside(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let point = stack.get::<Fvector>(2).map_err(|_| QUIET.to_string())?;
    let epsilon = if stack.top() >= 3 {
        stack.number_lenient(3) as f32
    } else {
        0.001
    };
    let (id, name) = {
        let o = object.try_borrow().map_err(|_| QUIET.to_string())?;
        (o.desc.id, o.desc.name.clone())
    };
    let server = core
        .alife()
        .and_then(|alife| alife.object(id))
        .filter(|server| {
            server.try_borrow().is_ok_and(|s| {
                s.kind.is(Kind::Restrictor)
                    || s.kind.is(Kind::SmartCover)
                    || s.kind.is(Kind::Climable)
            })
        });
    let Some(server) = server else {
        core.log(
            LogLevel::Error,
            &format!("inside: {name} is not a space restrictor"),
        );
        return boolean(stack, false);
    };
    let held = {
        let obj_ref = object.try_borrow().map_err(|_| QUIET.to_string())?;
        let mut cache = obj_ref.restrictor_shapes.borrow_mut();
        let shapes = match cache.as_mut() {
            Some(shapes) => shapes,
            None => {
                let s = server.try_borrow().map_err(|_| QUIET.to_string())?;
                let mut built = RestrictorShapes::default();
                built.set_transform(
                    &[s.position.x, s.position.y, s.position.z],
                    &[s.angle.x, s.angle.y, s.angle.z],
                );
                for shape in &s.shapes {
                    if shape.kind == noolith_data::game::server_entities::SpawnShapeType::Sphere {
                        built.add_sphere(
                            &[shape.sphere[0], shape.sphere[1], shape.sphere[2]],
                            shape.sphere[3],
                        );
                    } else {
                        built.add_box(&shape.box_matrix);
                    }
                }
                cache.insert(built)
            }
        };
        shapes.inside(&[point.x, point.y, point.z], epsilon)
    };
    boolean(stack, held)
}

/// `CGameObject::Center`: the middle of the object's model. The models aren't
/// known here, so a person's (and the actor's) is taken as 0.9 above their feet
/// and a monster's as 0.5. Anything else is at its position.
fn center(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let (id, mut center) = {
        let o = object.try_borrow().map_err(|_| QUIET.to_string())?;
        (o.desc.id, o.position())
    };
    if let Some(server) = core.alife().and_then(|alife| alife.object(id))
        && let Ok(s) = server.try_borrow()
    {
        if s.kind.is_trader() {
            center.y += 0.9;
        } else if s.kind.is(Kind::Monster) {
            center.y += 0.5;
        }
    }
    vector(stack, center)
}

fn read<R>(stack: &Stack, f: impl FnOnce(&GameObject) -> R) -> Result<R, String> {
    let object = this(stack)?;
    let object = object.try_borrow().map_err(|_| QUIET.to_string())?;
    Ok(f(&object))
}

fn frame(stack: &Stack) -> crate::engine::FrameInfo {
    stack
        .core()
        .map_or_else(Default::default, |core| core.host().frame())
}

/// Registers `game_object`, `object_binder`, `render_device` with `device()`,
/// and the level's functions (`ExportObjects`, without the parts of the other
/// sources).
pub fn register_objects(lua: &mut Lua) -> Result<(), String> {
    crate::exports_people::register_people(lua)?;
    crate::exports_world::register_world(lua)?;
    let game_object = lua
        .class::<ObjectHandle>("game_object")
        .function(
            "id",
            f!(|s| {
                let v = read(s, |o| o.desc.id)?;
                number(s, f64::from(v))
            }),
        )
        .function(
            "name",
            f!(|s| {
                let v = read(s, |o| o.desc.name.clone())?;
                text(s, &v)
            }),
        )
        .function(
            "section",
            f!(|s| {
                let v = read(s, |o| o.desc.section.clone())?;
                text(s, &v)
            }),
        )
        .function(
            "story_id",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let id = object.try_borrow().map_err(|_| QUIET.to_string())?.desc.id;
                let story = core
                    .alife()
                    .and_then(|alife| alife.object(id))
                    .and_then(|server| server.try_borrow().ok().map(|o| o.story_id))
                    .unwrap_or(0xFFFF_FFFF);
                number(s, f64::from(story))
            }),
        )
        .function(
            "clsid",
            f!(|s| {
                let v = read(s, |o| o.desc.clsid)?;
                number(s, f64::from(v))
            }),
        )
        .function(
            "alive",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let o = object.try_borrow().map_err(|_| QUIET.to_string())?;
                let v = core.object_alive(&o);
                boolean(s, v)
            }),
        )
        .function(
            "position",
            f!(|s| {
                let v = read(s, GameObject::position)?;
                vector(s, v)
            }),
        )
        .function(
            "direction",
            f!(|s| {
                let v = read(s, GameObject::direction)?;
                vector(s, v)
            }),
        )
        .function(
            "level_vertex_id",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let o = object.try_borrow().map_err(|_| QUIET.to_string())?;
                let v = core.object_level_vertex(&o);
                number(s, f64::from(v))
            }),
        )
        .function(
            "game_vertex_id",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let o = object.try_borrow().map_err(|_| QUIET.to_string())?;
                let v = core.object_game_vertex(&o);
                number(s, f64::from(v))
            }),
        )
        .function(
            "bind_object",
            f!(|s| {
                let (core, object) = this_core(s)?;
                // The binder is the object's from now on (luabind's `adopt`).
                if s.is::<Binder>(2) {
                    core.bind_object(&object, 2);
                }
                Ok(0)
            }),
        )
        // `set_callback`'s three forms: (type) takes the callback off, and (type,
        // function[, object]) sets it.
        .function(
            "set_callback",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let kind = int(s, 2);
                let top = s.top();
                core.set_callback(
                    &object,
                    kind,
                    if top >= 3 { 3 } else { 0 },
                    if top >= 4 { 4 } else { 0 },
                );
                Ok(0)
            }),
        )
        .function(
            "has_info",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let id = object.try_borrow().map_err(|_| QUIET.to_string())?.desc.id;
                let has = core
                    .alife()
                    .is_some_and(|alife| alife.has_info(id, &s.string_lenient(2)));
                boolean(s, has)
            }),
        )
        .function(
            "dont_has_info",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let id = object.try_borrow().map_err(|_| QUIET.to_string())?.desc.id;
                let has = core
                    .alife()
                    .is_some_and(|alife| alife.has_info(id, &s.string_lenient(2)));
                boolean(s, !has)
            }),
        )
        .function("center", f!(center))
        .function(
            "hide_weapon",
            f!(|s| {
                let (core, _) = this_core(s)?;
                core.block_weapon(true);
                Ok(0)
            }),
        )
        .function(
            "restore_weapon",
            f!(|s| {
                let (core, _) = this_core(s)?;
                core.block_weapon(false);
                Ok(0)
            }),
        )
        .function("inside", f!(inside));
    // A person's and a monster's functions (ScriptPeople.cpp).
    let game_object = crate::exports_people::add_people(game_object);
    // What they carry (ScriptInventory.cpp).
    let game_object = crate::inventory::add_inventory(game_object);
    // Talking and the info portions (ScriptDialogs.cpp).
    let game_object = crate::dialogs::add_dialogs(game_object);
    // The tasks and the news (ScriptTasks.cpp, ScriptNews.cpp).
    let game_object = crate::tasks::add_tasks(game_object);
    // World entities, physics, lamps, helicopters, hits & monster actions.
    let game_object = crate::exports_world::add_world(game_object);
    // Anomaly `cast_*`, belt/ruck/ammo/uses, and actor condition methods.
    let game_object = crate::exports_anomaly::add_game_object(game_object);
    // A trader's terms and stock (ScriptTrade.cpp).
    crate::trade::add_trade(game_object).register()?;

    lua.class::<Binder>("object_binder")
        .constructor(|stack| {
            Ok(Binder {
                object: stack.with(2, |h: &ObjectHandle| h.0.clone()).ok(),
            })
        })
        .property(
            "object",
            f!(|s| {
                let object = s
                    .with(1, |b: &Binder| b.object.clone())
                    .map_err(|_| QUIET.to_string())?;
                match object {
                    Some(object) => s.push_object(ObjectHandle(object))?,
                    None => s.push(&Value::Nil),
                }
                Ok(1)
            }),
            Some(f!(|s| {
                let object = s.with(2, |h: &ObjectHandle| h.0.clone()).ok();
                s.with_mut(1, |b: &mut Binder| b.object = object)
                    .map_err(|_| QUIET.to_string())?;
                Ok(0)
            })),
        )
        .virtual_function("reinit", nothing)
        .virtual_function("reload", nothing)
        .virtual_function("net_spawn", |s| boolean(s, true))
        .virtual_function("net_destroy", nothing)
        .virtual_function("update", nothing)
        .virtual_function("net_save_relevant", |s| boolean(s, false))
        .virtual_function("save", nothing)
        .virtual_function("load", nothing)
        .virtual_function("net_Relcase", nothing)
        .register()?;

    lua.class::<RenderDevice>("render_device")
        .property(
            "frame",
            |s| {
                let v = frame(s).frame;
                number(s, f64::from(v))
            },
            None,
        )
        .property(
            "time_delta",
            |s| {
                let v = frame(s).delta_ms;
                number(s, f64::from(v))
            },
            None,
        )
        .property(
            "f_time_delta",
            |s| {
                let v = frame(s).delta_seconds;
                number(s, f64::from(v))
            },
            None,
        )
        .property("precache_frame", |s| number(s, 0.0), None)
        .property(
            "width",
            |s| {
                let v = frame(s).width;
                number(s, f64::from(v))
            },
            None,
        )
        .property(
            "height",
            |s| {
                let v = frame(s).height;
                number(s, f64::from(v))
            },
            None,
        )
        .property(
            "fov",
            |s| {
                let v = frame(s).fov;
                number(s, f64::from(v))
            },
            None,
        )
        // `fASPECT`: height over width (`CCameraManager::Update`).
        .property(
            "aspect_ratio",
            |s| {
                let f = frame(s);
                let v = if f.width != 0 {
                    f.height as f32 / f.width as f32
                } else {
                    1.0
                };
                number(s, f64::from(v))
            },
            None,
        )
        .property(
            "cam_pos",
            |s| {
                let v = frame(s).camera_position;
                vector(s, Fvector::new(v[0], v[1], v[2]))
            },
            None,
        )
        .property(
            "cam_dir",
            |s| {
                let v = frame(s).camera_direction;
                vector(s, Fvector::new(v[0], v[1], v[2]))
            },
            None,
        )
        .property(
            "cam_top",
            |s| {
                let v = frame(s).camera_top;
                vector(s, Fvector::new(v[0], v[1], v[2]))
            },
            None,
        )
        .property(
            "cam_right",
            |s| {
                let v = frame(s).camera_right;
                vector(s, Fvector::new(v[0], v[1], v[2]))
            },
            None,
        )
        .function("is_paused", |s| {
            let paused = s.core().is_some_and(|core| core.host().is_paused());
            boolean(s, paused)
        })
        .function("pause", |s| {
            if let Some(core) = s.core() {
                core.host().set_paused(s.boolean(2));
            }
            Ok(0)
        })
        .function("time_global", |s| {
            let v = s.core().map_or(0, |core| core.host().time_global());
            number(s, f64::from(v))
        })
        .register()?;
    lua.register("device", |s| {
        if let Some((l, cached)) = s.core().map(|c| (c.state(), c.device_ref.get())) {
            if cached >= 0 {
                // SAFETY: `l` is the engine's Lua state; `device_ref` is owned by `Core`.
                unsafe { lua_rawgeti(l, LUA_REGISTRYINDEX, cached) };
                return Ok(1);
            }
            s.push_object(RenderDevice)?;
            if let Some(core) = s.core() {
                // SAFETY: `l` is the engine's Lua state; top holds the pushed `RenderDevice`.
                let r = unsafe {
                    lua_pushvalue(l, -1);
                    luaL_ref(l, LUA_REGISTRYINDEX)
                };
                core.device_ref.set(r);
            }
            return Ok(1);
        }
        s.push_object(RenderDevice)?;
        Ok(1)
    });

    namespace_function(lua, "level", "object_by_id", |s| {
        let Some(core) = s.core() else {
            s.push(&Value::Nil);
            return Ok(1);
        };
        match core.find_object(int(s, 1) as u16) {
            Some(object) => core.push_game_object(&object),
            None => s.push(&Value::Nil),
        }
        Ok(1)
    });
    // The HUD's indicators (`CUIGameCustom::ShowGameIndicators` and
    // `HideGameIndicators`).
    namespace_function(lua, "level", "show_indicators", |s| {
        if let Some(core) = s.core() {
            core.set_hud_visible(true);
        }
        Ok(0)
    });
    namespace_function(lua, "level", "hide_indicators", |s| {
        if let Some(core) = s.core() {
            core.set_hud_visible(false);
        }
        Ok(0)
    });
    namespace_function(lua, "level", "hide_indicators_safe", |s| {
        if let Some(core) = s.core() {
            core.set_hud_visible(false);
        }
        Ok(0)
    });
    namespace_function(lua, "level", "show_weapon", |s| {
        if let Some(core) = s.core() {
            core.set_weapon_shown(s.boolean(1));
        }
        Ok(0)
    });
    // The player's controls (level_script's `enable_input` and `disable_input`:
    // `g_bDisableAllInput`).
    namespace_function(lua, "level", "enable_input", |s| {
        if let Some(core) = s.core() {
            core.host().set_input_enabled(true);
        }
        Ok(0)
    });
    namespace_function(lua, "level", "disable_input", |s| {
        if let Some(core) = s.core() {
            core.host().set_input_enabled(false);
        }
        Ok(0)
    });
    // The weather (`CEnvironment::SetWeather`: by name, at once when forced,
    // otherwise blended on).
    namespace_function(lua, "level", "set_weather", |s| {
        let name = s.string_lenient(1);
        if let Some(core) = s.core()
            && !core.host().set_weather(&name, s.boolean(2))
        {
            core.log(
                LogLevel::Warning,
                &format!("level.set_weather: no weather {name} in this game"),
            );
        }
        Ok(0)
    });
    namespace_function(lua, "level", "get_weather", |s| {
        let name = s
            .core()
            .map_or_else(String::new, |core| core.host().weather_name());
        text(s, &name)
    });
    namespace_function(lua, "level", "get_weather_current", |s| {
        let name = s
            .core()
            .map_or_else(String::new, |core| core.host().weather_name());
        text(s, &name)
    });
    namespace_function(lua, "level", "is_wfx_playing", |s| {
        let playing = s.core().is_some_and(|core| core.host().is_wfx_playing());
        boolean(s, playing)
    });
    namespace_function(lua, "level", "add_pp_effector", |s| {
        if let (Some(core), Value::Str(file)) = (s.core(), s.value(1)) {
            let (id, cyclic) = (int(s, 2), s.boolean(3));
            core.add_post_effector(id, &file, cyclic);
            core.host().post_process_effector(id, &file, cyclic);
        }
        Ok(0)
    });
    namespace_function(lua, "level", "remove_pp_effector", |s| {
        // `CPostprocessAnimator::Stop(1)`: it fades out over a second.
        if let Some(core) = s.core() {
            let id = int(s, 1);
            let stopped = core
                .post_effectors
                .try_borrow_mut()
                .is_ok_and(|mut e| e.playing.stop(id, 1.0));
            if stopped {
                core.host().post_process_effector(id, "", false);
            }
        }
        Ok(0)
    });
    // (id, factor, speed) moves towards the factor at a speed, and (id, factor)
    // sets it at once.
    namespace_function(lua, "level", "set_pp_effector_factor", |s| {
        if let Some(core) = s.core()
            && let Ok(mut effectors) = core.post_effectors.try_borrow_mut()
        {
            let (id, factor) = (int(s, 1), s.number_lenient(2) as f32);
            if s.top() >= 3 {
                effectors
                    .playing
                    .set_desired_factor(id, factor, s.number_lenient(3) as f32);
            } else {
                effectors.playing.set_current_factor(id, factor);
            }
        }
        Ok(0)
    });
    Ok(())
}
