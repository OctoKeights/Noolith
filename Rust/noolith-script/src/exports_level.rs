//! The `level` namespace's own functions ported so far, from
//! `ScriptObjects.cpp`'s `ExportObjects` (OpenXRay xrGame/level_script.cpp):
//! the level's name, the game's clock and difficulty, and the map's object
//! spots. The level graph's are in `exports_ai`, and the patrol paths' in
//! `exports_patrol`.

use crate::engine::Core;
use crate::exports_game::namespace_function;
use crate::game_time::split_time;
use crate::state::{Lua, Stack, Value};
use noolith_data::cpp::f64_to_int;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// A spot on the map (`CMapManager`'s location): its hint, and how many times
/// it was added (`map_has_object_spot`'s count).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapSpot {
    pub hint: String,
    pub count: u16,
    pub serializable: bool,
}

/// The map's object spots, by object id and spot type.
pub type MapSpots = BTreeMap<u16, BTreeMap<String, MapSpot>>;

impl Core {
    /// Returns the map's object spots (`level.map_add_object_spot` and the rest).
    pub fn map_spots(&self) -> &RefCell<MapSpots> {
        &self.map_spots
    }
}

fn game_time(stack: &Stack) -> u64 {
    stack.core().map_or(0, |core| core.host().game_time())
}

fn id_arg(stack: &Stack, index: i32) -> u16 {
    f64_to_int(stack.number_lenient(index)) as u16
}

/// Returns a `const char*` argument: nothing where no string was given (a null
/// pointer).
fn text(stack: &Stack, index: i32) -> Option<String> {
    matches!(stack.value(index), Value::Str(_) | Value::Number(_))
        .then(|| stack.string_lenient(index))
}

fn add_map_spot(stack: &mut Stack, serializable: bool) -> Result<i32, String> {
    let (id, kind, hint) = (id_arg(stack, 1), text(stack, 2), text(stack, 3));
    if let (Some(core), Some(kind)) = (stack.core(), kind) {
        let mut spots = core.map_spots().borrow_mut();
        let spot = spots.entry(id).or_default().entry(kind).or_default();
        spot.count = spot.count.wrapping_add(1);
        spot.hint = hint.unwrap_or_default();
        spot.serializable = spot.serializable || serializable;
    }
    Ok(0)
}

fn push_number(stack: &mut Stack, value: f64) -> Result<i32, String> {
    stack.push_number(value);
    Ok(1)
}

/// Registers the level's own functions.
pub fn register_level(lua: &mut Lua) -> Result<(), String> {
    namespace_function(lua, "level", "name", |s| {
        let name = s.core().map_or_else(String::new, Core::level_name);
        s.push(&Value::Str(name));
        Ok(1)
    });
    namespace_function(lua, "level", "present", |s| {
        let present = s.core().is_some_and(|core| !core.level_name().is_empty());
        s.push_bool(present);
        Ok(1)
    });
    // The day of the month (level_script.cpp's `split_time`).
    namespace_function(lua, "level", "get_time_days", |s| {
        let day = split_time(game_time(s)).2;
        push_number(s, f64::from(day))
    });
    namespace_function(lua, "level", "get_time_hours", |s| {
        let hours = (game_time(s) / 3_600_000) % 24;
        push_number(s, hours as f64)
    });
    namespace_function(lua, "level", "get_time_minutes", |s| {
        let minutes = (game_time(s) / 60_000) % 60;
        push_number(s, minutes as f64)
    });
    namespace_function(lua, "level", "get_game_difficulty", |s| {
        let difficulty = s.core().map_or(1, Core::game_difficulty);
        push_number(s, f64::from(difficulty))
    });
    // The map's object spots (`CMapManager`): `AddMapLocation` adds a reference to
    // a spot already there, `RemoveMapLocation` takes one away, and
    // `HasMapLocation` is the count.
    namespace_function(lua, "level", "map_add_object_spot", |s| {
        add_map_spot(s, false)
    });
    namespace_function(lua, "level", "map_add_object_spot_ser", |s| {
        add_map_spot(s, true)
    });
    namespace_function(lua, "level", "map_remove_object_spot", |s| {
        let (id, kind) = (id_arg(s, 1), text(s, 2));
        if let (Some(core), Some(kind)) = (s.core(), kind) {
            let mut spots = core.map_spots().borrow_mut();
            if let Some(object) = spots.get_mut(&id) {
                if let Some(spot) = object.get_mut(&kind) {
                    spot.count = spot.count.wrapping_sub(1);
                    if spot.count == 0 {
                        object.remove(&kind);
                    }
                }
                if object.is_empty() {
                    spots.remove(&id);
                }
            }
        }
        Ok(0)
    });
    namespace_function(lua, "level", "map_has_object_spot", |s| {
        let (id, kind) = (id_arg(s, 1), text(s, 2));
        let count = match (s.core(), kind) {
            (Some(core), Some(kind)) => core
                .map_spots()
                .borrow()
                .get(&id)
                .and_then(|object| object.get(&kind))
                .map_or(0, |spot| spot.count),
            _ => 0,
        };
        push_number(s, f64::from(count))
    });
    namespace_function(lua, "level", "map_change_spot_hint", |s| {
        let (id, kind, hint) = (id_arg(s, 1), text(s, 2), text(s, 3));
        if let (Some(core), Some(kind)) = (s.core(), kind) {
            if let Some(spot) = core
                .map_spots()
                .borrow_mut()
                .get_mut(&id)
                .and_then(|object| object.get_mut(&kind))
            {
                spot.hint = hint.unwrap_or_default();
            }
        }
        Ok(0)
    });
    Ok(())
}
