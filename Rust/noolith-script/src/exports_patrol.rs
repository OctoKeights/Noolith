//! The patrol paths as the scripts see them, the port of `ScriptPatrol.cpp`
//! (OpenXRay xrAICore/Navigation/PatrolPath's `CPatrolPathParams`, exported as
//! "patrol"): a path of all.spawn by name, with its points' positions, names,
//! flags and level and game vertices, and `level.patrol_path_exists`.

use crate::engine::{Core, LogLevel};
use crate::engine_class::ScriptClass;
use crate::exports::{QUIET, quiet};
use crate::exports_game::namespace_function;
use crate::math::{Flags32, Fvector};
use crate::state::{Lua, Stack, Value};
use noolith_data::cpp::{f64_to_i32, f64_to_u32};
use noolith_data::game::all_spawn::{AllSpawn, PatrolPath};
use std::rc::Rc;

impl Core {
    /// Returns the game's all.spawn, once a game is started.
    pub fn spawn(&self) -> Option<Rc<AllSpawn>> {
        self.all_spawn.borrow().clone()
    }
}

/// `CPatrolPathParams`: a path by its name. With none, every answer is the
/// empty one.
pub struct ScriptPatrol {
    spawn: Option<Rc<AllSpawn>>,
    name: String,
}

impl ScriptClass for ScriptPatrol {}

impl ScriptPatrol {
    pub fn name(&self) -> &str {
        &self.name
    }

    fn path(&self) -> Option<&PatrolPath> {
        self.spawn.as_ref()?.patrols().get(&self.name)
    }
}

/// Gives `f` the path of the patrol at 1 and the point the argument at 2 names,
/// if the path has it.
fn point<R>(stack: &Stack, f: impl FnOnce(Option<(&PatrolPath, usize)>) -> R) -> Result<R, String> {
    let index = f64_to_u32(stack.number_lenient(2)) as usize;
    stack
        .with(1, |patrol: &ScriptPatrol| {
            f(patrol
                .path()
                .filter(|path| index < path.points.len())
                .map(|path| (path, index)))
        })
        .map_err(|_| QUIET.to_string())
}

fn number(stack: &mut Stack, value: f64) -> Result<i32, String> {
    stack.push_number(value);
    Ok(1)
}

macro_rules! f {
    ($body:expr_2021) => {
        |s: &mut Stack| -> Result<i32, String> {
            let body: fn(&mut Stack) -> Result<i32, String> = $body;
            quiet(body(s))
        }
    };
}

/// Registers `patrol` and `level.patrol_path_exists` (`ExportPatrol`).
pub fn register_patrol(lua: &mut Lua) -> Result<(), String> {
    lua.class::<ScriptPatrol>("patrol")
        // start: `eStartFirst` .. `eStartNext`; stop: `eRouteStop` and
        // `eRouteContinue`. Both enums' values are the class's, and the later of a name
        // wins, as luabind's do.
        .constant("start", 0.0)
        .constant("nearest", 2.0)
        .constant("custom", 3.0)
        .constant("next", 4.0)
        .constant("stop", 0.0)
        .constant("continue", 1.0)
        .constant("dummy", -1.0)
        .constructor(|stack| {
            // The start, the route, whether it is random and the point it starts at don't
            // matter to a path's own points.
            let name = stack.string_lenient(2);
            let spawn = stack.core().and_then(Core::spawn);
            let patrol = ScriptPatrol { spawn, name };
            if patrol.path().is_none()
                && let Some(core) = stack.core()
            {
                core.log(
                    LogLevel::Error,
                    &format!("There is no patrol path {}", patrol.name),
                );
            }
            Ok(patrol)
        })
        .function(
            "count",
            f!(|s| {
                let n = s
                    .with(1, |p: &ScriptPatrol| {
                        p.path().map_or(0, |path| path.points.len())
                    })
                    .map_err(|_| QUIET.to_string())?;
                number(s, n as f64)
            }),
        )
        .function(
            "level_vertex_id",
            f!(|s| {
                let v = point(s, |at| {
                    at.map_or(0xFFFF_FFFF, |(path, i)| path.points[i].level_vertex)
                })?;
                number(s, f64::from(v))
            }),
        )
        .function(
            "game_vertex_id",
            f!(|s| {
                let v = point(s, |at| {
                    at.map_or(0xFFFF, |(path, i)| path.points[i].game_vertex)
                })?;
                number(s, f64::from(v))
            }),
        )
        .function(
            "point",
            f!(|s| {
                let p = point(s, |at| {
                    at.map_or([0.0; 3], |(path, i)| path.points[i].position)
                })?;
                s.push_object(Fvector::new(p[0], p[1], p[2]))?;
                Ok(1)
            }),
        )
        .function(
            "name",
            f!(|s| {
                let name = point(s, |at| {
                    at.map_or_else(String::new, |(path, i)| path.points[i].name.clone())
                })?;
                s.push(&Value::Str(name));
                Ok(1)
            }),
        )
        .function(
            "index",
            f!(|s| {
                let wanted = s.string_lenient(2);
                let found = s
                    .with(1, |p: &ScriptPatrol| {
                        p.path().and_then(|path| {
                            path.points.iter().position(|point| point.name == wanted)
                        })
                    })
                    .map_err(|_| QUIET.to_string())?;
                number(s, found.map_or(f64::from(0xFFFF_FFFFu32), |i| i as f64))
            }),
        )
        .function(
            "get_nearest",
            f!(|s| {
                let at = s.get::<Fvector>(2).map_err(|_| QUIET.to_string())?;
                let best = s
                    .with(1, |p: &ScriptPatrol| {
                        let mut best = (0xFFFF_FFFFu32, 1e30f32);
                        for (i, point) in p
                            .path()
                            .map_or(&[][..], |path| &path.points[..])
                            .iter()
                            .enumerate()
                        {
                            let (dx, dy, dz) = (
                                point.position[0] - at.x,
                                point.position[1] - at.y,
                                point.position[2] - at.z,
                            );
                            let far = dx * dx + dy * dy + dz * dz;
                            if far < best.1 {
                                best = (i as u32, far);
                            }
                        }
                        best.0
                    })
                    .map_err(|_| QUIET.to_string())?;
                number(s, f64::from(best))
            }),
        )
        .function(
            "flag",
            f!(|s| {
                let bit = f64_to_i32(s.number_lenient(3)) as u8;
                let set = point(s, |at| {
                    at.is_some_and(|(path, i)| bit < 32 && path.points[i].flags & (1 << bit) != 0)
                })?;
                s.push_bool(set);
                Ok(1)
            }),
        )
        .function(
            "flags",
            f!(|s| {
                let flags = point(s, |at| at.map_or(0, |(path, i)| path.points[i].flags))?;
                s.push_object(Flags32(flags))?;
                Ok(1)
            }),
        )
        .function(
            "terminal",
            f!(|s| {
                let terminal = point(s, |at| {
                    at.is_none_or(|(path, i)| {
                        !path.links.iter().any(|link| link.from as usize == i)
                    })
                })?;
                s.push_bool(terminal);
                Ok(1)
            }),
        )
        .register()?;
    namespace_function(lua, "level", "patrol_path_exists", |s| {
        let name = s.string_lenient(1);
        let exists = s
            .core()
            .and_then(Core::spawn)
            .is_some_and(|spawn| spawn.patrols().contains_key(&name));
        s.push_bool(exists);
        Ok(1)
    });
    Ok(())
}
