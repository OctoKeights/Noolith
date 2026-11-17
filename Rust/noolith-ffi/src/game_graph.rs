//! The game graph (game.graph: the Zone's levels and the A-Life's way points across them)
//! through the C interface (noolith_data::ai_graph's GameGraph), what Unreal's
//! NoolithPopulation.cpp reads each vertex's level from. X-Ray space.

use crate::{guard, NoolithStr};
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
    /// "zaton"
    pub name: NoolithStr,
    /// its section of game_levels.ltx
    pub section: NoolithStr,
    /// where the level lies on the Zone
    pub offset: [f32; 3],
}

/// One vertex: a way point of the A-Life.
#[repr(C)]
pub struct NoolithGameVertex {
    /// on its level (the level's own space)
    pub level_point: [f32; 3],
    /// on the Zone (the level's offset added)
    pub game_point: [f32; 3],
    pub level_id: u8,
    pub level_vertex_id: u32,
    /// the terrain's location types (the simulation's masks)
    pub vertex_types: [u8; 4],
    pub edge_count: u8,
    pub death_point_count: u8,
}

pub type NoolithEachGameLevel =
    Option<unsafe extern "C" fn(user: *mut c_void, level: *const NoolithGameLevel)>;

/// Reads game.graph; null (and why) on bad data.
///
/// # Safety
/// `bytes` as [`NoolithStr::bytes`].
#[no_mangle]
pub unsafe extern "C" fn noolith_game_graph_read(bytes: NoolithStr) -> *mut NoolithGameGraph {
    guard(std::ptr::null_mut(), || {
        Ok(Box::into_raw(Box::new(NoolithGameGraph {
            graph: GameGraph::read(bytes.bytes())?,
        })))
    })
}

/// # Safety
/// `graph` null or a handle from `noolith_game_graph_read`, not used again.
#[no_mangle]
pub unsafe extern "C" fn noolith_game_graph_free(graph: *mut NoolithGameGraph) {
    if !graph.is_null() {
        drop(Box::from_raw(graph));
    }
}

/// # Safety
/// `graph` a live handle or null.
#[no_mangle]
pub unsafe extern "C" fn noolith_game_graph_version(graph: *const NoolithGameGraph) -> u32 {
    guard(0, || Ok(graph.as_ref().map_or(0, |g| g.graph.version())))
}

/// The levels in the order of their ids; each and its text live for the call.
///
/// # Safety
/// `graph` a live handle or null; `each` null or callable with `user`.
#[no_mangle]
pub unsafe extern "C" fn noolith_game_graph_each_level(
    graph: *const NoolithGameGraph,
    each: NoolithEachGameLevel,
    user: *mut c_void,
) {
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

/// # Safety
/// `graph` a live handle or null.
#[no_mangle]
pub unsafe extern "C" fn noolith_game_graph_vertex_count(graph: *const NoolithGameGraph) -> u32 {
    guard(0, || {
        Ok(graph.as_ref().map_or(0, |g| g.graph.vertex_count()))
    })
}

/// A vertex; false if there is no such one.
///
/// # Safety
/// `graph` a live handle; `out` writable.
#[no_mangle]
pub unsafe extern "C" fn noolith_game_graph_vertex(
    graph: *const NoolithGameGraph,
    index: u32,
    out: *mut NoolithGameVertex,
) -> bool {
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
