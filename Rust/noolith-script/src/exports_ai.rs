//! The AI graphs for the scripts, the port of `ScriptExportsAi.cpp` (OpenXRay
//! xrGame/game_graph_script.cpp and level_script.cpp): `game_graph()` with its
//! vertices and levels, the `gg_*` functions, and the level graph's part of
//! `level` (`vertex_position`, `vertex_id` and their kin).

use crate::engine::Core;
use crate::engine_class::ScriptClass;
use crate::exports_game::namespace_function;
use crate::ffi::*;
use crate::math::Fvector;
use crate::state::{Lua, Stack, Value};
use noolith_data::ai_graph::{GameGraph, INVALID_VERTEX, LevelGraph};

/// `CGameGraph` as a handle: the engine's graphs.
pub struct GameGraphRef;

impl ScriptClass for GameGraphRef {}

/// `GameGraph__CVertex`: a vertex of the game graph, by its number (`None` for
/// no vertex).
#[derive(Clone, Copy)]
pub struct GameVertexRef(pub Option<u32>);

impl ScriptClass for GameVertexRef {}

/// `GameGraph__LEVEL_MAP__value_type`: {id, level}.
#[derive(Clone, Copy)]
pub struct LevelEntry(pub u8);

impl ScriptClass for LevelEntry {}

/// `GameGraph__SLevel`.
#[derive(Clone, Copy)]
pub struct LevelRef(pub Option<u8>);

impl ScriptClass for LevelRef {}

impl Core {
    /// Gives the game graph to `f`, read on first use, without holding a borrow
    /// of `AiGraphs` across `f`.
    pub fn with_game_graph<R>(&self, f: impl FnOnce(Option<&GameGraph>) -> R) -> R {
        let graph = self
            .graphs()
            .try_borrow_mut()
            .ok()
            .and_then(|mut graphs| graphs.game_rc());
        f(graph.as_deref())
    }

    /// Gives the graph of the level the objects are on to `f`, without holding
    /// a borrow of `AiGraphs` across `f`.
    pub fn with_level_graph<R>(&self, f: impl FnOnce(Option<&LevelGraph>) -> R) -> R {
        let level = self.level_name();
        if level.is_empty() {
            return f(None);
        }
        let graph = self
            .graphs()
            .try_borrow_mut()
            .ok()
            .and_then(|mut graphs| graphs.level_rc(&level));
        f(graph.as_deref())
    }
}

fn id_arg(stack: &Stack, index: i32) -> u32 {
    (stack.number_lenient(index) as i64) as u32
}

fn vector(v: [f32; 3]) -> Fvector {
    Fvector::new(v[0], v[1], v[2])
}

fn push_number(stack: &mut Stack, value: f64) -> Result<i32, String> {
    stack.push_number(value);
    Ok(1)
}

/// Pushes the entries `levels()` walks, as a table.
fn levels_list(stack: &mut Stack) -> Result<i32, String> {
    let ids: Vec<u8> = stack.core().map_or_else(Vec::new, |core| {
        core.with_game_graph(|graph| {
            graph.map_or_else(Vec::new, |graph| graph.levels().keys().copied().collect())
        })
    });
    // SAFETY: the state that called this function, live while the function runs.
    unsafe { lua_createtable(stack.l, ids.len() as i32, 0) };
    for (i, id) in ids.into_iter().enumerate() {
        stack.push_object(LevelEntry(id))?;
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { lua_rawseti(stack.l, -2, i as i32 + 1) };
    }
    Ok(1)
}

/// `level.vertex_in_direction`: returns the farthest vertex reachable from one,
/// walking a direction up to a distance.
fn vertex_in_direction(g: &LevelGraph, id: u32, direction: Fvector, max_distance: f32) -> u32 {
    if !g.valid_vertex_id(id) {
        return id;
    }
    let len =
        (direction.x * direction.x + direction.y * direction.y + direction.z * direction.z).sqrt();
    if len < 1e-6 || max_distance <= 0.0 {
        return id;
    }
    let (dx, dz) = (direction.x / len, direction.z / len);
    let start = g.position(id);
    // Steps by half a cell along the direction, staying on vertices that link on
    // from the last (`farthest_vertex_in_direction`).
    let mut current = id;
    let step = g.cell_size() * 0.5;
    let mut d = step;
    while d <= max_distance + 1e-3 {
        let pos = g.position(current);
        let probe = [start[0] + dx * d, pos[1], start[2] + dz * d];
        let next = g.vertex_id(&probe);
        if next == INVALID_VERTEX {
            break;
        }
        if next != current {
            if !g.vertices()[current as usize].links.contains(&next) {
                break;
            }
            current = next;
        }
        d += step;
    }
    current
}

/// Registers the graphs' exports (`ExportAi`).
pub fn register_ai(lua: &mut Lua) -> Result<(), String> {
    lua.class::<GameGraphRef>("CGameGraph")
        .function("valid_vertex_id", |s| {
            let id = id_arg(s, 2);
            let valid = s.core().is_some_and(|core| {
                core.with_game_graph(|graph| graph.is_some_and(|graph| graph.valid_vertex_id(id)))
            });
            s.push_bool(valid);
            Ok(1)
        })
        .function("vertex", |s| {
            let id = id_arg(s, 2);
            let valid = s.core().is_some_and(|core| {
                core.with_game_graph(|graph| graph.is_some_and(|graph| graph.valid_vertex_id(id)))
            });
            s.push_object(GameVertexRef(valid.then_some(id)))
                .map(|()| 1)
        })
        .function("vertex_id", |s| {
            let id = s
                .get::<GameVertexRef>(2)
                .ok()
                .and_then(|v| v.0)
                .filter(|_| {
                    s.core()
                        .is_some_and(|core| core.with_game_graph(|graph| graph.is_some()))
                });
            push_number(s, f64::from(id.unwrap_or(0xFFFF_FFFF)))
        })
        .function("accessible", |s| {
            // `accessible(vertex)` is true, and `accessible(vertex, value)` sets nothing.
            if s.top() >= 3 {
                return Ok(0);
            }
            s.push_bool(true);
            Ok(1)
        })
        .register()?;
    fn vertex_of<R>(
        s: &Stack,
        f: impl FnOnce(&noolith_data::ai_graph::GameVertex) -> R,
    ) -> Option<R> {
        let id = s.get::<GameVertexRef>(1).ok()?.0?;
        s.core()?.with_game_graph(|graph| {
            graph
                .and_then(|graph| graph.vertices().get(id as usize))
                .map(f)
        })
    }
    lua.class::<GameVertexRef>("GameGraph__CVertex")
        .function("level_point", |s| {
            let p = vertex_of(s, |v| vector(v.level_point)).unwrap_or_default();
            s.push_object(p).map(|()| 1)
        })
        .function("game_point", |s| {
            let p = vertex_of(s, |v| vector(v.game_point)).unwrap_or_default();
            s.push_object(p).map(|()| 1)
        })
        .function("level_id", |s| {
            let id = vertex_of(s, |v| v.level_id).unwrap_or(0xFF);
            push_number(s, f64::from(id))
        })
        .function("level_vertex_id", |s| {
            let id = vertex_of(s, |v| v.level_vertex_id).unwrap_or(0xFFFF_FFFF);
            push_number(s, f64::from(id))
        })
        .register()?;
    lua.class::<LevelEntry>("GameGraph__LEVEL_MAP__value_type")
        .property(
            "id",
            |s| {
                let id = s.get::<LevelEntry>(1)?.0;
                push_number(s, f64::from(id))
            },
            None,
        )
        .property(
            "level",
            |s| {
                let id = s.get::<LevelEntry>(1)?.0;
                s.push_object(LevelRef(Some(id))).map(|()| 1)
            },
            None,
        )
        .register()?;
    fn level_of<R>(
        s: &Stack,
        f: impl FnOnce(&noolith_data::ai_graph::GameLevel) -> R,
    ) -> Option<R> {
        let id = s.get::<LevelRef>(1).ok()?.0?;
        s.core()?
            .with_game_graph(|graph| graph.and_then(|graph| graph.levels().get(&id)).map(f))
    }
    lua.class::<LevelRef>("GameGraph__SLevel")
        .function("name", |s| {
            let name = level_of(s, |l| l.name.clone()).unwrap_or_default();
            s.push(&Value::Str(name));
            Ok(1)
        })
        .function("section", |s| {
            let section = level_of(s, |l| l.section.clone()).unwrap_or_default();
            s.push(&Value::Str(section));
            Ok(1)
        })
        .function("id", |s| {
            let id = level_of(s, |l| l.id).unwrap_or(0xFF);
            push_number(s, f64::from(id))
        })
        .function("offset", |s| {
            let offset = level_of(s, |l| vector(l.offset)).unwrap_or_default();
            s.push_object(offset).map(|()| 1)
        })
        .register()?;
    lua.register("game_graph", |s| s.push_object(GameGraphRef).map(|()| 1));
    lua.register("gg_vertex_level_id", |s| {
        let id = id_arg(s, 1);
        let level = s
            .core()
            .and_then(|core| {
                core.with_game_graph(|graph| {
                    graph.and_then(|graph| graph.vertices().get(id as usize).map(|v| v.level_id))
                })
            })
            .unwrap_or(0xFF);
        push_number(s, f64::from(level))
    });
    lua.register("gg_levels_count", |s| {
        let count = s.core().map_or(0, |core| {
            core.with_game_graph(|graph| graph.map_or(0, |graph| graph.levels().len()))
        });
        push_number(s, count as f64)
    });
    lua.register("gg_distance", |s| {
        let (a, b) = (id_arg(s, 1), id_arg(s, 2));
        let distance = s.core().map_or(0.0, |core| {
            core.with_game_graph(|graph| {
                match graph.map(|graph| {
                    (
                        graph.vertices().get(a as usize),
                        graph.vertices().get(b as usize),
                    )
                }) {
                    Some((Some(p), Some(q))) => {
                        let (p, q) = (p.game_point, q.game_point);
                        ((p[0] - q[0]) * (p[0] - q[0])
                            + (p[1] - q[1]) * (p[1] - q[1])
                            + (p[2] - q[2]) * (p[2] - q[2]))
                            .sqrt()
                    }
                    _ => 0.0f32,
                }
            })
        });
        push_number(s, f64::from(distance))
    });
    // `levels()`: an iterator function over {id, level} entries. luabind's
    // `return_stl_iterator` makes a closure, and a closure over the entries does
    // the same for a for-in loop.
    lua.register("__noolith_levels", levels_list);
    lua.run_str("local list_of = __noolith_levels __noolith_levels = nil CGameGraph.levels = function(self) local list, i = list_of(self), 0 return function() i = i + 1 return list[i] end end")?;

    namespace_function(lua, "level", "vertex_position", |s| {
        let id = id_arg(s, 1);
        let p = s.core().map_or([0.0; 3], |core| {
            core.with_level_graph(|g| g.map_or([0.0; 3], |g| g.position(id)))
        });
        s.push_object(vector(p)).map(|()| 1)
    });
    namespace_function(lua, "level", "vertex_id", |s| {
        let position = s.get::<Fvector>(1).unwrap_or_default();
        let id = s.core().map_or(INVALID_VERTEX, |core| {
            core.with_level_graph(|g| {
                g.map_or(INVALID_VERTEX, |g| {
                    g.vertex_near(&[position.x, position.y, position.z])
                })
            })
        });
        push_number(s, f64::from(id))
    });
    namespace_function(lua, "level", "valid_vertex_id", |s| {
        let id = id_arg(s, 1);
        let valid = s.core().is_some_and(|core| {
            core.with_level_graph(|g| g.is_some_and(|g| g.valid_vertex_id(id)))
        });
        s.push_bool(valid);
        Ok(1)
    });
    namespace_function(lua, "level", "vertex_count", |s| {
        let count = s.core().map_or(0, |core| {
            core.with_level_graph(|g| g.map_or(0, |g| g.vertex_count()))
        });
        push_number(s, f64::from(count))
    });
    namespace_function(lua, "level", "vertex_in_direction", |s| {
        let id = id_arg(s, 1);
        let direction = s.get::<Fvector>(2).unwrap_or_default();
        let max_distance = s.number_lenient(3) as f32;
        let found = s.core().map_or(id, |core| {
            core.with_level_graph(|g| {
                g.map_or(id, |g| vertex_in_direction(g, id, direction, max_distance))
            })
        });
        push_number(s, f64::from(found))
    });
    Ok(())
}
