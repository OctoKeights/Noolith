//! The games' items as X-Ray reads them from system.ltx. The port of
//! `Converter/NoolithData/src/Game/Items.cpp` (OpenXRay
//! xrGame/inventory_item.cpp, eatable_item.cpp, WeaponMagazined.cpp,
//! WeaponAmmo.cpp, CustomOutfit.cpp and Artefact.cpp).
//!
//! It has an item section's inventory icon (`inv_grid_*`), name, weight, cost,
//! base slot, and what it does (a weapon's magazine, an ammo box, food and
//! medicine with its boosters, an outfit's protections, an artefact's effects).

use crate::cpp::f32_to_i32;
use crate::ini::{Ini, get_item, item_count};
use crate::text::strtof;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

// inventory_space.h: the actor's slots (Call of Pripyat's, as OpenXRay numbers
// them).
pub const NO_SLOT: i32 = 0;
pub const KNIFE_SLOT: i32 = 1;
/// Pistol.
pub const INV_SLOT_2: i32 = 2;
/// Rifle.
pub const INV_SLOT_3: i32 = 3;
pub const GRENADE_SLOT: i32 = 4;
pub const BINOCULAR_SLOT: i32 = 5;
pub const BOLT_SLOT: i32 = 6;
pub const OUTFIT_SLOT: i32 = 7;
pub const PDA_SLOT: i32 = 8;
pub const DETECTOR_SLOT: i32 = 9;
pub const TORCH_SLOT: i32 = 10;
pub const ARTEFACT_SLOT: i32 = 11;
pub const HELMET_SLOT: i32 = 12;
pub const SLOT_COUNT: i32 = 13;
/// Extended upper bound when a mod config (`slots_count` in `[inventory]`, e.g.
/// Anomaly) defines additional equipment slots beyond Call of Pripyat's 12.
pub const MAX_SLOT_COUNT: i32 = 17;

/// What kind of thing an item is, from its section's class (clsid).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ItemKind {
    #[default]
    Other,
    Weapon,
    Knife,
    Binocular,
    Grenade,
    Bolt,
    Ammo,
    Outfit,
    Helmet,
    Artefact,
    Eatable,
    Detector,
    Torch,
    Pda,
    Addon,
}

/// An item section's properties, read once, with inherited sections resolved by
/// the ini.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemInfo {
    pub section: String,
    /// Such as "WP_PM", "AMMO_S", "S_FOOD" or "E_STLK".
    pub class_name: String,
    pub kind: ItemKind,
    /// `inv_name` (a string table id).
    pub name: String,
    /// `inv_name_short`.
    pub name_short: String,
    pub description: String,
    // The icon: a rectangle of ui\ui_icon_equipment in 50-texel cells.
    pub grid_x: i32,
    pub grid_y: i32,
    pub grid_width: i32,
    pub grid_height: i32,
    pub weight: f32,
    pub cost: f32,
    /// The base slot ("slot" + 1, as `CInventoryItem::Load` has it).
    pub slot: i32,
    /// True if it can go on the belt.
    pub belt: bool,
    pub quest_item: bool,
    pub using_condition: bool,
    /// An outfit goes on when taken unless this is set.
    pub default_to_ruck: bool,

    // Weapons.
    pub mag_size: i32,
    /// What a new one holds.
    pub ammo_elapsed: i32,
    pub ammo_classes: Vec<String>,
    pub grenade_classes: Vec<String>,
    /// Such as "1, -1".
    pub fire_modes: String,

    // Ammo.
    pub box_size: i32,

    // Food and medicine (`CEatableItem`).
    pub portions: i32,
    pub eat_health: f32,
    pub eat_power: f32,
    pub eat_max_power: f32,
    pub eat_satiety: f32,
    pub eat_radiation: f32,
    pub eat_alcohol: f32,
    pub wounds_heal: f32,
    pub boost_time: f32,
    /// boost_<name> = value (the non-zero ones).
    pub boosts: BTreeMap<String, f32>,
    pub use_sound: String,

    /// Outfits, helmets and artefacts: their protections and restore speeds
    /// (non-zero values by name).
    pub properties: BTreeMap<String, f32>,
    /// `additional_inventory_weight2` (Call of Pripyat's) or `_weight`.
    pub additional_weight: f32,
    pub artefact_count: i32,
    pub power_loss: f32,
}

impl Default for ItemInfo {
    fn default() -> Self {
        ItemInfo {
            section: String::new(),
            class_name: String::new(),
            kind: ItemKind::Other,
            name: String::new(),
            name_short: String::new(),
            description: String::new(),
            grid_x: 0,
            grid_y: 0,
            grid_width: 1,
            grid_height: 1,
            weight: 0.0,
            cost: 0.0,
            slot: NO_SLOT,
            belt: false,
            quest_item: false,
            using_condition: false,
            default_to_ruck: true,
            mag_size: 0,
            ammo_elapsed: 0,
            ammo_classes: Vec::new(),
            grenade_classes: Vec::new(),
            fire_modes: String::new(),
            box_size: 1,
            portions: 1,
            eat_health: 0.0,
            eat_power: 0.0,
            eat_max_power: 0.0,
            eat_satiety: 0.0,
            eat_radiation: 0.0,
            eat_alcohol: 0.0,
            wounds_heal: 0.0,
            boost_time: 0.0,
            boosts: BTreeMap::new(),
            use_sound: String::new(),
            properties: BTreeMap::new(),
            additional_weight: 0.0,
            artefact_count: 0,
            power_loss: 0.0,
        }
    }
}

impl ItemInfo {
    pub fn is_weapon(&self) -> bool {
        self.kind == ItemKind::Weapon || self.kind == ItemKind::Knife
    }

    /// Returns a property's value (properties or boosts), or 0 when it is missing.
    pub fn property(&self, name: &str) -> f32 {
        self.properties
            .get(name)
            .or_else(|| self.boosts.get(name))
            .copied()
            .unwrap_or(0.0)
    }
}

/// Returns a number from a config's text, or the default when the text has
/// none.
fn to_float(s: &str, default_value: f32) -> f32 {
    let (v, used) = strtof(s);
    if used == 0 { default_value } else { v }
}

fn split_list(list: &str) -> Vec<String> {
    (0..item_count(list, ','))
        .map(|i| get_item(list, i, ','))
        .filter(|item| !item.is_empty())
        .collect()
}

/// Returns the kind for an X-Ray class name ("WP_AK74" is a weapon).
pub fn item_kind_of_class(c: &str) -> ItemKind {
    if c == "WP_KNIFE" {
        return ItemKind::Knife;
    }
    if c == "WP_BINOC" {
        return ItemKind::Binocular;
    }
    if c == "WP_SCOPE" || c == "WP_SILEN" || c == "WP_GLAUN" {
        return ItemKind::Addon;
    }
    if c.starts_with("WP_") || c.starts_with("W_") {
        return ItemKind::Weapon;
    }
    if c.starts_with("G_") {
        return ItemKind::Grenade;
    }
    if c == "II_BOLT" {
        return ItemKind::Bolt;
    }
    if matches!(c, "AMMO_S" | "AMMO" | "S_VOG25" | "S_OG7B" | "S_M209") {
        return ItemKind::Ammo;
    }
    if matches!(c, "E_STLK" | "EQU_STLK" | "E_SCIENT" | "E_EXO") {
        return ItemKind::Outfit;
    }
    if c == "E_HLMET" {
        return ItemKind::Helmet;
    }
    if c == "ARTEFACT" || c == "SCRPTART" || c.starts_with("AF_") {
        return ItemKind::Artefact;
    }
    if matches!(
        c,
        "S_FOOD" | "II_FOOD" | "II_BOTTL" | "II_MEDKI" | "II_ANTIR" | "II_BANDG" | "II_EATBL"
    ) {
        return ItemKind::Eatable;
    }
    if c.starts_with("DET_") || c == "D_SIMDET" || c == "D_DET" {
        return ItemKind::Detector;
    }
    if c == "TORCH_S" || c == "D_TORCH" {
        return ItemKind::Torch;
    }
    if c == "D_PDA" || c == "S_PDA" {
        return ItemKind::Pda;
    }
    ItemKind::Other
}

/// What an outfit, a helmet or an artefact can have: protections, restore
/// speeds and immunities.
const PROPERTIES: [&str; 25] = [
    "burn_protection",
    "shock_protection",
    "radiation_protection",
    "chemical_burn_protection",
    "telepatic_protection",
    "strike_protection",
    "explosion_protection",
    "wound_protection",
    "fire_wound_protection",
    "health_restore_speed",
    "radiation_restore_speed",
    "satiety_restore_speed",
    "power_restore_speed",
    "bleeding_restore_speed",
    "additional_inventory_weight",
    "additional_inventory_weight2",
    "burn_immunity",
    "shock_immunity",
    "radiation_immunity",
    "telepatic_immunity",
    "chemical_burn_immunity",
    "strike_immunity",
    "explosion_immunity",
    "wound_immunity",
    "fire_wound_immunity",
];

/// The items of a game's system.ltx, read on first use.
#[derive(Default)]
pub struct ItemCatalogue {
    ini: Option<Rc<Ini>>,
    /// `None` for not an item.
    items: RefCell<BTreeMap<String, Option<Rc<ItemInfo>>>>,
}

impl ItemCatalogue {
    pub fn new(system_ini: Option<Rc<Ini>>) -> ItemCatalogue {
        ItemCatalogue {
            ini: system_ini,
            items: RefCell::new(BTreeMap::new()),
        }
    }

    pub fn set_ini(&mut self, system_ini: Option<Rc<Ini>>) {
        self.ini = system_ini;
    }

    pub fn ini(&self) -> Option<&Rc<Ini>> {
        self.ini.as_ref()
    }

    /// Reads a number of any section (the ini's), with a default.
    pub fn float(&self, section: &str, line: &str, default_value: f32) -> f32 {
        self.ini
            .as_ref()
            .and_then(|ini| ini.read_string(section, line))
            .map_or(default_value, |v| to_float(v, default_value))
    }

    /// Reads a value of any section (the ini's), with a default.
    pub fn string(&self, section: &str, line: &str, default_value: &str) -> String {
        self.ini
            .as_ref()
            .and_then(|ini| ini.read_string(section, line))
            .unwrap_or(default_value)
            .to_string()
    }

    /// Returns the item for a section, or `None` when the section isn't an
    /// inventory item.
    pub fn get(&self, section: &str) -> Option<Rc<ItemInfo>> {
        if let Some(known) = self.items.borrow().get(section) {
            return known.clone();
        }
        let info = self.read(section).map(Rc::new);
        self.items
            .borrow_mut()
            .insert(section.to_string(), info.clone());
        info
    }

    fn read(&self, section: &str) -> Option<ItemInfo> {
        let ini = self.ini.as_ref()?;
        if !ini.section_exist(section) || !ini.line_exist(section, "inv_grid_x") {
            return None;
        }
        let int =
            |line: &str, default_value: f32| f32_to_i32(self.float(section, line, default_value));
        let mut i = ItemInfo {
            section: section.to_string(),
            class_name: self.string(section, "class", ""),
            ..ItemInfo::default()
        };
        i.kind = item_kind_of_class(&i.class_name);
        i.name = self.string(section, "inv_name", section);
        i.name_short = self.string(section, "inv_name_short", &i.name);
        i.description = self.string(section, "description", "");
        i.grid_x = int("inv_grid_x", 0.0);
        i.grid_y = int("inv_grid_y", 0.0);
        i.grid_width = int("inv_grid_width", 1.0).max(1);
        i.grid_height = int("inv_grid_height", 1.0).max(1);
        i.weight = self.float(section, "inv_weight", 0.0);
        i.cost = self.float(section, "cost", 0.0);
        // `CInventoryItem::Load`: "slot" counts from 0, and the slots from 1.
        if ini.line_exist(section, "slot") {
            let slot_limit = if ini.line_exist("inventory", "slots_count") {
                (f32_to_i32(self.float("inventory", "slots_count", 12.0)) + 1)
                    .clamp(SLOT_COUNT, MAX_SLOT_COUNT)
            } else if ini.line_exist("inventory", "slot_persistent_13") {
                MAX_SLOT_COUNT
            } else {
                SLOT_COUNT
            };
            let s = int("slot", -1.0);
            i.slot = if s >= 0 && s + 1 < slot_limit {
                s + 1
            } else {
                NO_SLOT
            };
        }
        i.belt =
            Ini::is_bool(&self.string(section, "belt", "false")) || i.kind == ItemKind::Artefact;
        i.quest_item = Ini::is_bool(&self.string(section, "quest_item", "false"));
        i.default_to_ruck = Ini::is_bool(&self.string(section, "default_to_ruck", "true"));
        i.using_condition = matches!(
            i.kind,
            ItemKind::Weapon | ItemKind::Knife | ItemKind::Outfit | ItemKind::Helmet
        ) || Ini::is_bool(&self.string(section, "use_condition", "false"));

        match i.kind {
            ItemKind::Weapon => {
                i.mag_size = int("ammo_mag_size", 0.0);
                i.ammo_elapsed = int("ammo_elapsed", i.mag_size as f32);
                i.ammo_classes = split_list(&self.string(section, "ammo_class", ""));
                i.grenade_classes = split_list(&self.string(section, "grenade_class", ""));
                i.fire_modes = self.string(section, "fire_modes", "1");
            }
            ItemKind::Ammo => i.box_size = int("box_size", 1.0).max(1),
            ItemKind::Eatable => {
                let portions = int("eat_portions_num", 1.0).max(1);
                i.portions = int("max_uses", portions as f32).max(1);
                i.eat_health = self.float(section, "eat_health", 0.0);
                i.eat_power = self.float(section, "eat_power", 0.0);
                i.eat_max_power = self.float(section, "eat_max_power", 0.0);
                i.eat_satiety = self.float(section, "eat_satiety", 0.0);
                i.eat_radiation = self.float(section, "eat_radiation", 0.0);
                i.eat_alcohol = self.float(section, "eat_alcohol", 0.0);
                i.wounds_heal = self.float(section, "wounds_heal_perc", 0.0);
                i.boost_time = self.float(section, "boost_time", 0.0);
                i.use_sound = self.string(section, "use_sound", "");
                if let Some(s) = ini.find_section(section) {
                    for line in &s.data {
                        if let Some(boost) = line
                            .name
                            .strip_prefix("boost_")
                            .filter(|_| line.name != "boost_time")
                        {
                            let v = to_float(&line.value, 0.0);
                            if v != 0.0 {
                                i.boosts.insert(boost.to_string(), v);
                            }
                        }
                    }
                }
            }
            ItemKind::Outfit | ItemKind::Helmet | ItemKind::Artefact => {
                for p in PROPERTIES {
                    let v = self.float(section, p, 0.0);
                    if v != 0.0 {
                        i.properties.insert(p.to_string(), v);
                    }
                }
                // An artefact's hit immunities are in its `hit_absorbation_sect`.
                let absorb = self.string(section, "hit_absorbation_sect", "");
                if !absorb.is_empty() {
                    for p in PROPERTIES {
                        let v = self.float(&absorb, p, 0.0);
                        if v != 0.0 {
                            i.properties.insert(p.to_string(), v);
                        }
                    }
                }
                i.additional_weight = self.float(
                    section,
                    "additional_inventory_weight2",
                    self.float(section, "additional_inventory_weight", 0.0),
                );
                i.artefact_count = int("artefact_count", 0.0);
                i.power_loss = self.float(section, "power_loss", 0.0);
            }
            _ => {}
        }
        Some(i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::NoFiles;

    #[test]
    fn kinds() {
        assert_eq!(item_kind_of_class("WP_AK74"), ItemKind::Weapon);
        assert_eq!(item_kind_of_class("WP_KNIFE"), ItemKind::Knife);
        assert_eq!(item_kind_of_class("WP_SILEN"), ItemKind::Addon);
        assert_eq!(item_kind_of_class("G_F1"), ItemKind::Grenade);
        assert_eq!(item_kind_of_class("AF_MEDUZA"), ItemKind::Artefact);
        assert_eq!(item_kind_of_class("II_BANDG"), ItemKind::Eatable);
        assert_eq!(item_kind_of_class("DET_ELIT"), ItemKind::Detector);
        assert_eq!(item_kind_of_class("O_PHYS_S"), ItemKind::Other);
    }

    #[test]
    fn items_of_a_config() {
        let text = "[base]\ninv_grid_x = 2\ninv_grid_y = 3\ninv_weight = 0.5\ncost = 100\n\
            [wpn_pm]:base\nclass = WP_PM\ninv_name = st_pm\nslot = 1\nammo_mag_size = 8\nammo_class = ammo_9x18_fmj, ,ammo_9x18_pmm\ninv_grid_width = 2.9\n\
            [ammo_9x18_fmj]:base\nclass = AMMO_S\nbox_size = 0\nslot = 12\n\
            [medkit]:base\nclass = II_MEDKI\neat_health = 0.5\nboost_time = 3\nboost_health_restore = 0.02\nboost_power_restore = 0\nbelt = true\nquest_item = on\n\
            [af_x]:base\nclass = ARTEFACT\nhit_absorbation_sect = af_x_absorb\nradiation_restore_speed = 0.001\nadditional_inventory_weight = 5\n\
            [af_x_absorb]\nburn_immunity = 0.2\n\
            [stalker_outfit]:base\nclass = E_STLK\nburn_protection = 0.3\ndefault_to_ruck = false\nadditional_inventory_weight2 = 10\nadditional_inventory_weight = 4\n\
            [not_an_item]\nclass = O_PHYS_S\n";
        let catalogue = ItemCatalogue::new(Some(Rc::new(Ini::parse(text, "", &NoFiles))));
        assert!(catalogue.get("not_an_item").is_none() && catalogue.get("nowhere").is_none());

        let pm = catalogue.get("wpn_pm").unwrap();
        assert!(
            pm.kind == ItemKind::Weapon
                && pm.is_weapon()
                && pm.class_name == "WP_PM"
                && pm.name == "st_pm"
                && pm.name_short == "st_pm"
        );
        assert!(
            (pm.grid_x, pm.grid_y, pm.grid_width, pm.grid_height) == (2, 3, 2, 1)
                && pm.weight == 0.5
                && pm.cost == 100.0
        );
        assert!(
            pm.slot == INV_SLOT_2
                && pm.mag_size == 8
                && pm.ammo_elapsed == 8
                && pm.ammo_classes == ["ammo_9x18_fmj", "ammo_9x18_pmm"]
                && pm.fire_modes == "1"
                && pm.using_condition
        );
        // The same one the second time.
        assert!(Rc::ptr_eq(&pm, &catalogue.get("wpn_pm").unwrap()));

        let ammo = catalogue.get("ammo_9x18_fmj").unwrap();
        assert!(
            ammo.kind == ItemKind::Ammo
                && ammo.box_size == 1
                && ammo.slot == NO_SLOT
                && ammo.name == "ammo_9x18_fmj"
                && !ammo.using_condition
        );

        let medkit = catalogue.get("medkit").unwrap();
        assert!(
            medkit.kind == ItemKind::Eatable
                && medkit.eat_health == 0.5
                && medkit.boost_time == 3.0
                && medkit.belt
                && medkit.quest_item
                && medkit.portions == 1
        );
        assert!(
            medkit.boosts.len() == 1
                && medkit.property("health_restore") == 0.02
                && medkit.property("nothing") == 0.0
        );

        let artefact = catalogue.get("af_x").unwrap();
        assert!(
            artefact.belt
                && artefact.property("burn_immunity") == 0.2
                && artefact.property("radiation_restore_speed") == 0.001
                && artefact.additional_weight == 5.0
        );
        let outfit = catalogue.get("stalker_outfit").unwrap();
        assert!(
            outfit.kind == ItemKind::Outfit
                && !outfit.default_to_ruck
                && outfit.additional_weight == 10.0
                && outfit.property("burn_protection") == 0.3
                && outfit.using_condition
        );

        assert_eq!(catalogue.float("wpn_pm", "cost", 1.0), 100.0);
        assert_eq!(catalogue.float("wpn_pm", "class", 1.5), 1.5);
        assert_eq!(catalogue.string("wpn_pm", "nothing", "x"), "x");
        let none = ItemCatalogue::default();
        assert!(
            none.get("wpn_pm").is_none()
                && none.float("a", "b", 2.0) == 2.0
                && none.string("a", "b", "c") == "c"
        );
    }
}
