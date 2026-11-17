//! The game graph through the C interface (`noolith_data::ai_graph`'s
//! `GameGraph`). game.graph holds the Zone's levels and the A-Life's way points
//! across them, and Unreal's NoolithPopulation.cpp reads each vertex's level
//! from it. X-Ray space.

use crate::{NoolithStr, guard};
use noolith_data::ai_graph::GameGraph;
use noolith_data::text::to_game_bytes;
use std::ffi::c_void;

/// A game graph.
pub struct NoolithGameGraph {
    graph: GameGraph,
}

/// One of the graph's levels.
#[repr(C)]
pub struct NoolithGameLevel {
    pub id: u8,
    /// Its name, such as "zaton".
    pub name: NoolithStr,
    /// Its section of game_levels.ltx.
    pub section: NoolithStr,
    /// Where the level lies on the Zone.
    pub offset: [f32; 3],
}

/// One vertex: a way point of the A-Life.
#[repr(C)]
pub struct NoolithGameVertex {
    /// On its level, in the level's own space.
    pub level_point: [f32; 3],
    /// On the Zone, with the level's offset added.
    pub game_point: [f32; 3],
    pub level_id: u8,
    pub level_vertex_id: u32,
    /// The terrain's location types (the simulation's masks).
    pub vertex_types: [u8; 4],
    pub edge_count: u8,
    pub death_point_count: u8,
}

pub type NoolithEachGameLevel =
    Option<unsafe extern "C" fn(user: *mut c_void, level: *const NoolithGameLevel)>;

/// Reads game.graph. Returns null, with the reason, on bad data.
///
/// # Safety
/// `bytes` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_graph_read(bytes: NoolithStr) -> *mut NoolithGameGraph {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            Ok(Box::into_raw(Box::new(NoolithGameGraph {
                graph: GameGraph::read(bytes.bytes())?,
            })))
        })
    }
}

/// # Safety
/// `graph` null or a handle from `noolith_game_graph_read`, not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_graph_free(graph: *mut NoolithGameGraph) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !graph.is_null() {
            drop(Box::from_raw(graph));
        }
    }
}

/// # Safety
/// `graph` a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_graph_version(graph: *const NoolithGameGraph) -> u32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { guard(0, || Ok(graph.as_ref().map_or(0, |g| g.graph.version()))) }
}

/// Gives the levels to `each` in the order of their ids. Each one and its text
/// live for the call.
///
/// # Safety
/// `graph` is a live handle or null; `each` is null or callable with `user`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_graph_each_level(
    graph: *const NoolithGameGraph,
    each: NoolithEachGameLevel,
    user: *mut c_void,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            let (Some(graph), Some(each)) = (graph.as_ref(), each) else {
                return Ok(());
            };
            for level in graph.graph.levels().values() {
                let (name, section) = (to_game_bytes(&level.name), to_game_bytes(&level.section));
                let out = NoolithGameLevel {
                    id: level.id,
                    name: NoolithStr::of(&name),
                    section: NoolithStr::of(&section),
                    offset: level.offset,
                };
                each(user, &out);
            }
            Ok(())
        })
    }
}

/// # Safety
/// `graph` a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_graph_vertex_count(graph: *const NoolithGameGraph) -> u32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            Ok(graph.as_ref().map_or(0, |g| g.graph.vertex_count()))
        })
    }
}

/// Gives a vertex. Returns false if there is no such vertex.
///
/// # Safety
/// `graph` is a live handle; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_graph_vertex(
    graph: *const NoolithGameGraph,
    index: u32,
    out: *mut NoolithGameVertex,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let graph = graph.as_ref().ok_or("no game graph")?;
            let out = out.as_mut().ok_or("nowhere to put the vertex")?;
            let Some(v) = graph.graph.vertices().get(index as usize) else {
                return Ok(false);
            };
            *out = NoolithGameVertex {
                level_point: v.level_point,
                game_point: v.game_point,
                level_id: v.level_id,
                level_vertex_id: v.level_vertex_id,
                vertex_types: v.vertex_types,
                edge_count: v.edge_count,
                death_point_count: v.death_point_count,
            };
            Ok(true)
        })
    }
}
