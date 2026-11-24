//! The `level` namespace's own functions ported so far, from
//! `ScriptObjects.cpp`'s `ExportObjects` (OpenXRay xrGame/level_script.cpp):
//! the level's name, the game's clock and difficulty, and the map's object
//! spots. The level graph's are in `exports_ai`, and the patrol paths' in
//! `exports_patrol`.

use crate::engine::Core;
use crate::exports_game::namespace_function;
use crate::game_time::split_time;
use crate::math::{Fbox, Fvector};
use crate::state::{Lua, Stack, Value};
use noolith_data::cpp::{f64_to_i32, f64_to_u32};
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
    f64_to_i32(stack.number_lenient(index)) as u16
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
        if let (Some(core), Some(kind)) = (s.core(), kind)
            && let Some(spot) = core
                .map_spots()
                .borrow_mut()
                .get_mut(&id)
                .and_then(|object| object.get_mut(&kind))
        {
            spot.hint = hint.unwrap_or_default();
        }
        Ok(0)
    });
    namespace_function(lua, "level", "get_bounding_volume", |s| {
        let mut bounds = Fbox {
            min: Fvector::new(-512.0, -64.0, -512.0),
            max: Fvector::new(512.0, 128.0, 512.0),
        };
        if let Some(core) = s.core() {
            let level_name = core.level_name();
            if !level_name.is_empty()
                && let Some(graph) = core.graphs().borrow_mut().level(&level_name)
                && graph.vertex_count() > 0
            {
                let mut min = [f32::INFINITY; 3];
                let mut max = [f32::NEG_INFINITY; 3];
                let step = (graph.vertex_count() as usize / 4096).max(1);
                for v in (0..graph.vertex_count()).step_by(step) {
                    let p = graph.position(v);
                    for i in 0..3 {
                        min[i] = min[i].min(p[i]);
                        max[i] = max[i].max(p[i]);
                    }
                }
                bounds.min = Fvector::new(min[0] - 50.0, min[1] - 20.0, min[2] - 50.0);
                bounds.max = Fvector::new(max[0] + 50.0, max[1] + 120.0, max[2] + 50.0);
            }
        }
        s.push_object(bounds)?;
        Ok(1)
    });
    namespace_function(lua, "level", "get_snd_volume", |s| {
        let v = s.core().map_or(1.0, |core| core.host().sound_volume());
        push_number(s, f64::from(v))
    });
    namespace_function(lua, "level", "set_snd_volume", |s| {
        if let Some(core) = s.core() {
            core.host().set_sound_volume(s.number_lenient(1) as f32);
        }
        Ok(0)
    });
    namespace_function(lua, "level", "get_time_factor", |s| {
        let v = s.core().map_or(10.0, |core| core.host().time_factor());
        push_number(s, f64::from(v))
    });
    namespace_function(lua, "level", "set_time_factor", |s| {
        if let Some(core) = s.core() {
            core.host().set_time_factor(s.number_lenient(1) as f32);
        }
        Ok(0)
    });
    namespace_function(lua, "level", "change_game_time", |s| {
        if let Some(core) = s.core() {
            let days = f64_to_u32(s.number_lenient(1));
            let hours = f64_to_u32(s.number_lenient(2));
            let mins = f64_to_u32(s.number_lenient(3));
            core.host().change_game_time(days, hours, mins);
        }
        Ok(0)
    });
    namespace_function(lua, "level", "add_cam_effector", |s| {
        if let (Some(core), Some(file)) = (s.core(), text(s, 1)) {
            let id = f64_to_i32(s.number_lenient(2));
            let looped = s.boolean(3);
            let cb = text(s, 4).unwrap_or_default();
            core.add_cam_effector(id, &file, looped, &cb, false, 0.0);
        }
        Ok(0)
    });
    namespace_function(lua, "level", "add_cam_effector2", |s| {
        if let (Some(core), Some(file)) = (s.core(), text(s, 1)) {
            let id = f64_to_i32(s.number_lenient(2));
            let looped = s.boolean(3);
            let cb = text(s, 4).unwrap_or_default();
            let fov = if s.top() >= 5 {
                s.number_lenient(5) as f32
            } else {
                0.0
            };
            core.add_cam_effector(id, &file, looped, &cb, true, fov);
        }
        Ok(0)
    });
    namespace_function(lua, "level", "remove_cam_effector", |s| {
        if let Some(core) = s.core() {
            core.remove_cam_effector(f64_to_i32(s.number_lenient(1)));
        }
        Ok(0)
    });
    namespace_function(lua, "level", "add_complex_effector", |s| {
        if let (Some(core), Some(section)) = (s.core(), text(s, 1)) {
            let id = f64_to_i32(s.number_lenient(2));
            let factor = if s.top() >= 3 {
                s.number_lenient(3) as f32
            } else {
                1.0
            };
            core.add_complex_effector(&section, id, factor);
        }
        Ok(0)
    });
    namespace_function(lua, "level", "remove_complex_effector", |s| {
        if let Some(core) = s.core() {
            core.remove_complex_effector(f64_to_i32(s.number_lenient(1)));
        }
        Ok(0)
    });
    namespace_function(lua, "level", "set_weather_fx", |s| {
        let ok = match (s.core(), text(s, 1)) {
            (Some(core), Some(name)) => core.host().set_weather_fx(&name, 0.0),
            _ => false,
        };
        s.push_bool(ok);
        Ok(1)
    });
    namespace_function(lua, "level", "start_weather_fx_from_time", |s| {
        let ok = match (s.core(), text(s, 1)) {
            (Some(core), Some(name)) => core
                .host()
                .set_weather_fx(&name, s.number_lenient(2) as f32),
            _ => false,
        };
        s.push_bool(ok);
        Ok(1)
    });
    namespace_function(lua, "level", "stop_weather_fx", |s| {
        if let Some(core) = s.core() {
            core.host().stop_weather_fx();
        }
        Ok(0)
    });
    namespace_function(lua, "level", "get_wfx_time", |s| {
        let v = s.core().map_or(0.0, |core| core.host().wfx_time());
        push_number(s, f64::from(v))
    });
    namespace_function(lua, "level", "rain_factor", |s| {
        let v = s.core().map_or(0.0, |core| core.host().rain_factor());
        push_number(s, f64::from(v))
    });
    // `eGameIDSingle` = 1 (`xrServer_Objects_Abstract.h`).
    namespace_function(lua, "level", "game_id", |s| push_number(s, 1.0));
    namespace_function(lua, "level", "set_surge_phase", |_| Ok(0));
    namespace_function(lua, "level", "set_gameover", |_| Ok(0));
    namespace_function(lua, "level", "spawn_phantom", |_| Ok(0));
    Ok(())
}
