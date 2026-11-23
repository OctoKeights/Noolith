//! Items lying in the world, as X-Ray's game keeps them for the player. The
//! port of `Converter/NoolithData/src/Game/World.cpp` (OpenXRay xrGame: an
//! inventory item without a parent, `CActor::PickupModeUpdate_COD`'s choice of
//! what to pick up, and the take and drop events).
//!
//! It has the items of each level (placed by level.spawn, or thrown out of the
//! inventory), the ones the player has taken (so that they don't come back with
//! the level), and which one the player looks at. The front end shows the
//! items, and says which ones it can see.

use crate::cpp::f64_to_i32;
use crate::game::actor::Item;
use crate::json::{Json, JsonValue, json_escape, parse_json};
use crate::text::format_g;
use std::collections::{BTreeMap, BTreeSet};

/// An item lying somewhere (X-Ray space, metres).
#[derive(Clone, Debug, PartialEq)]
pub struct WorldItem {
    pub id: u32,
    pub section: String,
    pub position: [f32; 3],
    pub condition: f32,
    /// An ammo box's rounds, or a weapon's magazine (-1 for as the section has it).
    pub ammo: i32,
    pub ammo_type: i32,
    /// Food and medicine (-1 for as the section has it).
    pub portions: i32,
    /// "zaton:1234" for one of level.spawn's (taken ones stay taken), or "" for
    /// dropped ones.
    pub spawn_key: String,
}

impl Default for WorldItem {
    fn default() -> Self {
        WorldItem {
            id: 0,
            section: String::new(),
            position: [0.0; 3],
            condition: 1.0,
            ammo: -1,
            ammo_type: 0,
            portions: -1,
            spawn_key: String::new(),
        }
    }
}

/// Writes a float as a C++ stream at `precision(9)` writes it.
fn g9(v: f32) -> String {
    format_g(f64::from(v), 9)
}

fn number_of(v: &JsonValue) -> f64 {
    match v.value {
        Json::Number(n) => n,
        _ => 0.0,
    }
}

fn write_item(o: &mut String, w: &WorldItem) {
    *o += &format!(
        "{{\"section\": \"{}\", \"position\": [{}, {}, {}], \"condition\": {}, \"ammo\": {}, \"ammoType\": {}, \"portions\": {}}}",
        json_escape(&w.section),
        g9(w.position[0]),
        g9(w.position[1]),
        g9(w.position[2]),
        g9(w.condition),
        w.ammo,
        w.ammo_type,
        w.portions
    );
}

fn read_item(v: &JsonValue) -> WorldItem {
    let mut w = WorldItem {
        section: v.string_or("section", ""),
        ..WorldItem::default()
    };
    if let Some(Json::Array(p)) = v.find("position").map(|p| &p.value) {
        for (i, x) in p.iter().take(3).enumerate() {
            w.position[i] = number_of(x) as f32;
        }
    }
    w.condition = v.number_or("condition", 1.0) as f32;
    w.ammo = f64_to_i32(v.number_or("ammo", -1.0));
    w.ammo_type = f64_to_i32(v.number_or("ammoType", 0.0));
    w.portions = f64_to_i32(v.number_or("portions", -1.0));
    w
}

/// The items of the level being played, and what the player has done with the
/// level's own.
#[derive(Clone, Debug)]
pub struct World {
    level: String,
    items: Vec<WorldItem>,
    /// The spawn keys taken.
    taken: BTreeSet<String>,
    /// Level to the items thrown out there.
    dropped: BTreeMap<String, Vec<WorldItem>>,
    next_id: u32,
}

impl Default for World {
    fn default() -> Self {
        World {
            level: String::new(),
            items: Vec::new(),
            taken: BTreeSet::new(),
            dropped: BTreeMap::new(),
            next_id: 1,
        }
    }
}

impl World {
    fn new_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        id
    }

    /// Stores the level's items into its saved list.
    fn store(&mut self) {
        if self.level.is_empty() {
            return;
        }
        let keep: Vec<WorldItem> = self
            .items
            .iter()
            .filter(|w| w.spawn_key.is_empty())
            .cloned()
            .collect();
        self.dropped.insert(self.level.clone(), keep);
    }

    /// Sets the level being played: its dropped items come back, and its taken ones
    /// stay taken.
    pub fn set_level(&mut self, new_level: &str) {
        self.store();
        self.items.clear();
        self.level = new_level.to_string();
        if let Some(list) = self.dropped.get(new_level).cloned() {
            for mut w in list {
                w.id = self.new_id();
                self.items.push(w);
            }
        }
    }

    pub fn level(&self) -> &str {
        &self.level
    }

    /// Adds one of the level's own items (level.spawn), unless the player took it
    /// before. Returns its id, or 0 if it was taken.
    pub fn add_spawned(&mut self, item: &WorldItem) -> u32 {
        if !item.spawn_key.is_empty() && self.taken.contains(&item.spawn_key) {
            return 0;
        }
        // The same level item twice (the level built again): the one there is kept.
        if !item.spawn_key.is_empty()
            && let Some(w) = self.items.iter().find(|w| w.spawn_key == item.spawn_key)
        {
            return w.id;
        }
        let mut w = item.clone();
        w.id = self.new_id();
        self.items.push(w);
        self.items[self.items.len() - 1].id
    }

    /// Adds an item thrown out of the inventory, at a place. Returns its id.
    pub fn add_dropped(&mut self, item: &Item, position: &[f32; 3]) -> u32 {
        let id = self.new_id();
        self.items.push(WorldItem {
            id,
            section: item.section.clone(),
            position: *position,
            condition: item.condition,
            ammo: item.ammo,
            ammo_type: item.ammo_type,
            portions: item.portions,
            spawn_key: String::new(),
        });
        id
    }

    /// Adds a new item of a section (an artefact an anomaly threw out), as its
    /// section has it. Returns its id.
    pub fn add_new(&mut self, section: &str, position: &[f32; 3]) -> u32 {
        let id = self.new_id();
        self.items.push(WorldItem {
            id,
            section: section.to_string(),
            position: *position,
            ..WorldItem::default()
        });
        id
    }

    /// Takes an item: off the level, and a level item is remembered as taken.
    pub fn take(&mut self, id: u32) -> bool {
        let Some(at) = self.items.iter().position(|w| w.id == id) else {
            return false;
        };
        let w = self.items.remove(at);
        if !w.spawn_key.is_empty() && !w.spawn_key.starts_with("alife:") {
            self.taken.insert(w.spawn_key);
        }
        true
    }

    /// Removes a transient item by `spawn_key` without marking it permanently taken.
    pub fn remove_by_spawn_key(&mut self, key: &str) -> Option<u32> {
        let at = self.items.iter().position(|w| w.spawn_key == key)?;
        Some(self.items.remove(at).id)
    }

    /// Sets where an item is now (it fell or rolled).
    pub fn move_item(&mut self, id: u32, position: &[f32; 3]) {
        for w in &mut self.items {
            if w.id == id {
                w.position = *position;
            }
        }
    }

    pub fn find(&self, id: u32) -> Option<&WorldItem> {
        self.items.iter().find(|w| w.id == id)
    }

    /// Returns the items on the level being played.
    pub fn items(&self) -> &[WorldItem] {
        &self.items
    }

    /// `CActor::PickupModeUpdate_COD`: the item the player can pick up, if any. It
    /// is within 2 m of the actor, with its centre within a metre of the view's
    /// line, the nearest to that line, and one the front end can see (`visible`:
    /// nothing in the way). Returns its id, or 0 if there is none.
    pub fn pickup_candidate(
        &self,
        actor: &[f32; 3],
        eye: &[f32; 3],
        direction: &[f32; 3],
        visible: Option<&dyn Fn(&WorldItem) -> bool>,
    ) -> u32 {
        let mut best = 1000.0f32;
        let mut nearest: Option<&WorldItem> = None;
        for w in &self.items {
            let a = &w.position;
            let mut d2 = 0.0f32;
            for i in 0..3 {
                d2 += (a[i] - actor[i]) * (a[i] - actor[i]);
            }
            if d2 > 4.0 {
                continue; // more than 2 m from the actor
            }
            // The point of the view's line nearest the item: how far the item is off it.
            let mut along = 0.0f32;
            for i in 0..3 {
                along += (a[i] - eye[i]) * direction[i];
            }
            let mut off = 0.0f32;
            for i in 0..3 {
                let b = eye[i] + direction[i] * along;
                off += (b - a[i]) * (b - a[i]);
            }
            if off > 1.0 || along < 0.0 {
                continue;
            }
            if off < best {
                best = off;
                nearest = Some(w);
            }
        }
        match (nearest, visible) {
            (Some(w), Some(visible)) if !visible(w) => 0,
            (Some(w), _) => w.id,
            (None, _) => 0,
        }
    }

    /// Returns the parts a saved game keeps (JSON object text).
    pub fn to_json(&self) -> String {
        let mut o = String::from("{\"taken\": [");
        let mut first = true;
        for t in &self.taken {
            o += &format!("{}\"{}\"", if first { "" } else { ", " }, json_escape(t));
            first = false;
        }
        o += "],\n    \"dropped\": {";
        // The level being played: its items as they are now.
        let mut all = self.dropped.clone();
        if !self.level.is_empty() {
            all.insert(
                self.level.clone(),
                self.items
                    .iter()
                    .filter(|w| w.spawn_key.is_empty())
                    .cloned()
                    .collect(),
            );
        }
        first = true;
        for (level, list) in &all {
            if list.is_empty() {
                continue;
            }
            o += &format!(
                "{}\"{}\": [",
                if first { "" } else { ", " },
                json_escape(level)
            );
            for (i, w) in list.iter().enumerate() {
                if i != 0 {
                    o += ", ";
                }
                write_item(&mut o, w);
            }
            o += "]";
            first = false;
        }
        o += "}}";
        o
    }

    /// Reads the items back from a saved game's text. Returns false, with nothing
    /// changed, if it isn't an object.
    pub fn from_json(&mut self, json: &str) -> bool {
        let Some(root) = parse_json(json).filter(JsonValue::is_object) else {
            return false;
        };
        self.clear();
        if let Some(Json::Array(taken)) = root.find("taken").map(|t| &t.value) {
            for v in taken {
                self.taken.insert(v.text().to_string());
            }
        }
        if let Some(Json::Object(levels)) = root.find("dropped").map(|d| &d.value) {
            for (name, value) in levels {
                if let Json::Array(list) = &value.value {
                    for v in list {
                        self.dropped
                            .entry(name.clone())
                            .or_default()
                            .push(read_item(v));
                    }
                }
            }
        }
        true
    }

    pub fn clear(&mut self) {
        self.level.clear();
        self.items.clear();
        self.taken.clear();
        self.dropped.clear();
    }
}
