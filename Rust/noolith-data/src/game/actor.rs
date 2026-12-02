//! The player as X-Ray's game keeps it. The port of
//! `Converter/NoolithData/src/Game/Actor.cpp` (OpenXRay xrGame).
//!
//! It has the inventory (`CInventory`: the slots, the belt and the ruck, what
//! fits where, the weight), the actor's condition (`CActorCondition` with
//! `CEntityCondition`: health, stamina, radiation, satiety, bleeding, and the
//! boosters of food and medicine, worked out over the game's time), money, the
//! quick slots, and the character's profile (the actor's `specific_character`:
//! name, icon, community, and the supplies a new game starts with). The front
//! end feeds it the player's movement, and draws it through the UI.

use crate::cpp::{clamp_f32, f32_to_i32, f64_to_i32, max_f32, min_f32};
use crate::game::combat::{
    Armor, BoneDamage, ConditionRules, Difficulty, HIT_TYPE_COUNT, Hit, HitEffect, HitType,
    Immunities, Wound, Wounds, compute_hit, difficulty_name,
};
use crate::game::grenade::{GrenadeParams, GrenadeThrow};
use crate::game::items::{
    BOLT_SLOT, DETECTOR_SLOT, GRENADE_SLOT, HELMET_SLOT, INV_SLOT_2, INV_SLOT_3, ItemCatalogue,
    ItemInfo, ItemKind, MAX_SLOT_COUNT, NO_SLOT, OUTFIT_SLOT,
};
use crate::game::upgrades::UpgradeManager;
use crate::game::weapon::{
    ActorAccuracyParams, FireContext, ShooterState, Weapon, WeaponFrame, WeaponParams,
    actor_accuracy,
};
use crate::game::world::WorldItem;
use crate::ini::{Ini, get_item, item_count};
use crate::json::{Json, JsonValue, json_escape, parse_json};
use crate::text::{atof, format_g, strtol};
use crate::ui::xml::parse_xml;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Ruck,
    Belt,
    Slot,
}

/// Reads a game file by its path, or gives `None` when there is no such file.
pub type ConfigReader<'a> = dyn Fn(&str) -> Option<String> + 'a;

/// One item the actor carries (an ammo box with its rounds, a weapon with
/// what's loaded).
#[derive(Clone, Debug)]
pub struct Item {
    pub id: u32,
    pub section: String,
    pub info: Option<Rc<ItemInfo>>,
    pub condition: f32,
    /// An ammo box's rounds, or a weapon's rounds in the magazine.
    pub ammo: i32,
    /// A weapon's loaded ammo (an index in `ammo_classes`).
    pub ammo_type: i32,
    /// The food and medicine left.
    pub portions: i32,
    /// A weapon's attached addons (`CSE_ALifeItemWeapon`'s flags: 1 scope, 2
    /// grenade launcher and 4 silencer).
    pub addons: u8,
    pub grenade_ammo: i32,
    pub grenade_type: i32,
    pub gl_mode: bool,
    pub scope_section: String,
    /// Installed technician upgrades (`CSE_ALifeInventoryItem::m_upgrades`).
    pub upgrades: Vec<String>,
    pub place: Place,
    /// When in a slot.
    pub slot: i32,
}

impl Default for Item {
    fn default() -> Self {
        Item {
            id: 0,
            section: String::new(),
            info: None,
            condition: 1.0,
            ammo: 0,
            ammo_type: 0,
            portions: 1,
            addons: 0,
            grenade_ammo: 0,
            grenade_type: 0,
            gl_mode: false,
            scope_section: String::new(),
            upgrades: Vec::new(),
            place: Place::Ruck,
            slot: NO_SLOT,
        }
    }
}

/// A bolt or grenade thrown from the actor's hand this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct ThrownItem {
    pub section: String,
    pub force: f32,
    pub params: GrenadeParams,
}

/// An item as the inventory hands it out. The C++ gives a plain pointer to an
/// item the inventory owns, which the weapon in hand keeps and changes (its
/// rounds, its wear). Two of them are the same item when they point at the same
/// one (`Rc::ptr_eq`).
pub type ItemRef = Rc<RefCell<Item>>;

/// The actor as the UI is handed it: the C++ windows keep a plain pointer to
/// the game's actor.
pub type ActorRef = Rc<RefCell<Actor>>;

fn trim(s: &str) -> &str {
    s.trim_matches(|c| c == ' ' || c == '\t' || c == '\r' || c == '\n')
}

fn clamp01(v: f32) -> f32 {
    clamp_f32(v, 0.0, 1.0)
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

impl Item {
    pub fn weight(&self) -> f32 {
        let Some(info) = &self.info else {
            return 0.0;
        };
        // `CWeaponAmmo::Weight`: the box's weight shares out over its rounds.
        if info.kind == ItemKind::Ammo {
            return info.weight * self.ammo as f32 / info.box_size.max(1) as f32;
        }
        info.weight
    }

    pub fn cost(&self) -> f32 {
        let Some(info) = &self.info else {
            return 0.0;
        };
        if info.kind == ItemKind::Ammo {
            return info.cost * self.ammo as f32 / info.box_size.max(1) as f32;
        }
        info.cost
    }
}

// ---- Inventory ----

/// `CInventory`: what the actor carries, and where.
pub struct Inventory {
    pub max_belt: i32,
    /// [inventory] `max_weight`.
    pub max_weight: f32,
    catalogue: Option<Rc<ItemCatalogue>>,
    /// In the order taken.
    items: Vec<ItemRef>,
    next_id: u32,
}

impl Default for Inventory {
    fn default() -> Self {
        Inventory::new(None)
    }
}

impl Inventory {
    pub fn new(catalogue: Option<Rc<ItemCatalogue>>) -> Inventory {
        Inventory {
            max_belt: 5,
            max_weight: 50.0,
            catalogue,
            items: Vec::new(),
            next_id: 1,
        }
    }

    pub fn set_catalogue(&mut self, catalogue: Option<Rc<ItemCatalogue>>) {
        self.catalogue = catalogue;
    }

    pub fn catalogue(&self) -> Option<&Rc<ItemCatalogue>> {
        self.catalogue.as_ref()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn count(&self) -> usize {
        self.items.len()
    }

    /// Takes a new item (`CInventory::Take`): into its slot when that's free (and
    /// it's not one for the ruck), or else the ruck.
    pub fn add(&mut self, section: &str, to_slot_if_free: bool) -> Option<ItemRef> {
        let info = self.catalogue.as_ref()?.get(section)?;
        let mut item = Item {
            id: self.next_id,
            section: section.to_string(),
            portions: info.portions,
            ..Item::default()
        };
        self.next_id = self.next_id.wrapping_add(1);
        if info.kind == ItemKind::Ammo {
            item.ammo = info.box_size;
        }
        if info.is_weapon() {
            item.ammo = info.ammo_elapsed.min(info.mag_size);
        }
        item.info = Some(info.clone());
        let item = Rc::new(RefCell::new(item));
        self.items.push(item.clone());
        // `CInventory::Take`: a free slot (an outfit only when it isn't meant for the
        // ruck), or else the ruck.
        let slot_item =
            info.slot != NO_SLOT && (info.kind != ItemKind::Outfit || !info.default_to_ruck);
        if to_slot_if_free && slot_item && self.can_put_in_slot(Some(&item), info.slot) {
            self.to_slot(Some(&item), info.slot);
        }
        Some(item)
    }

    /// Takes ammo: `rounds` rounds in boxes of the section's `box_size`, with the
    /// last box partly full.
    pub fn add_ammo(&mut self, section: &str, mut rounds: i32) {
        let Some(info) = self.catalogue.as_ref().and_then(|c| c.get(section)) else {
            return;
        };
        if info.kind != ItemKind::Ammo {
            return;
        }
        while rounds > 0 {
            let Some(ammo_box) = self.add(section, false) else {
                return;
            };
            let put = rounds.min(info.box_size);
            ammo_box.borrow_mut().ammo = put;
            rounds = rounds.wrapping_sub(put);
        }
    }

    pub fn remove(&mut self, item: &ItemRef) -> bool {
        let Some(at) = self.items.iter().position(|i| Rc::ptr_eq(i, item)) else {
            return false;
        };
        self.items.remove(at);
        true
    }

    pub fn find(&self, id: u32) -> Option<ItemRef> {
        self.items.iter().find(|i| i.borrow().id == id).cloned()
    }

    pub fn find_section(&self, section: &str) -> Option<ItemRef> {
        self.items
            .iter()
            .find(|i| i.borrow().section == section)
            .cloned()
    }

    pub fn item_from_slot(&self, slot: i32) -> Option<ItemRef> {
        self.items
            .iter()
            .find(|i| i.borrow().place == Place::Slot && i.borrow().slot == slot)
            .cloned()
    }

    pub fn ruck(&self) -> Vec<ItemRef> {
        self.items
            .iter()
            .filter(|i| i.borrow().place == Place::Ruck)
            .cloned()
            .collect()
    }

    pub fn belt(&self) -> Vec<ItemRef> {
        self.items
            .iter()
            .filter(|i| i.borrow().place == Place::Belt)
            .cloned()
            .collect()
    }

    pub fn all(&self) -> Vec<ItemRef> {
        self.items.clone()
    }

    pub fn items(&self) -> &[ItemRef] {
        &self.items
    }

    /// Returns whether the outfit of a section leaves room for a helmet
    /// (`helmet_avaliable`, on unless said).
    fn helmet_available(&self, catalogue: &ItemCatalogue, section: &str) -> bool {
        Ini::is_bool(&catalogue.string(section, "helmet_avaliable", "true"))
    }

    /// `CanPutInSlot`.
    pub fn can_put_in_slot(&self, item: Option<&ItemRef>, slot: i32) -> bool {
        let Some(item) = item else {
            return false;
        };
        let item_slot = match &item.borrow().info {
            Some(info) => info.slot,
            None => return false,
        };
        if slot <= NO_SLOT || slot >= MAX_SLOT_COUNT {
            return false;
        }
        if item_slot != slot {
            return false;
        }
        // A helmet doesn't go with an outfit that has its own
        // (`CInventory::CanPutInSlot`).
        if slot == HELMET_SLOT
            && let (Some(catalogue), Some(outfit)) =
                (&self.catalogue, self.item_from_slot(OUTFIT_SLOT))
            && !self.helmet_available(catalogue, &outfit.borrow().section)
        {
            return false;
        }
        match self.item_from_slot(slot) {
            None => true,
            Some(there) => Rc::ptr_eq(&there, item),
        }
    }

    /// `ToSlot`: what was there goes to the ruck.
    pub fn to_slot(&mut self, item: Option<&ItemRef>, slot: i32) -> bool {
        let Some(item) = item else {
            return false;
        };
        if item
            .borrow()
            .info
            .as_ref()
            .is_none_or(|info| info.slot != slot)
        {
            return false;
        }
        if let Some(there) = self.item_from_slot(slot)
            && !Rc::ptr_eq(&there, item)
        {
            self.to_ruck(Some(&there));
        }
        if !self.can_put_in_slot(Some(item), slot) {
            return false;
        }
        item.borrow_mut().place = Place::Slot;
        item.borrow_mut().slot = slot;
        // An outfit with its own helmet takes the helmet off.
        if slot == OUTFIT_SLOT
            && let Some(catalogue) = &self.catalogue
            && !self.helmet_available(catalogue, &item.borrow().section)
            && let Some(helmet) = self.item_from_slot(HELMET_SLOT)
        {
            self.to_ruck(Some(&helmet));
        }
        // A smaller belt (another outfit) puts what doesn't fit into the ruck.
        let belt = self.belt();
        for extra in belt.iter().skip(self.belt_width().max(0) as usize) {
            self.to_ruck(Some(extra));
        }
        true
    }

    /// Returns the belt's size: the outfit's `artefact_count` (Call of Pripyat), at
    /// most `max_belt`.
    pub fn belt_width(&self) -> i32 {
        let count = self
            .item_from_slot(OUTFIT_SLOT)
            .and_then(|outfit| {
                outfit
                    .borrow()
                    .info
                    .as_ref()
                    .map(|info| info.artefact_count)
            })
            .unwrap_or(0);
        // `std::clamp`, as GCC's library makes it.
        count.max(0).min(self.max_belt)
    }

    pub fn can_put_in_belt(&self, item: Option<&ItemRef>) -> bool {
        let Some(item) = item else {
            return false;
        };
        if !item.borrow().info.as_ref().is_some_and(|info| info.belt) {
            return false;
        }
        if item.borrow().place == Place::Belt {
            return true;
        }
        (self.belt().len() as i32) < self.belt_width()
    }

    pub fn to_belt(&mut self, item: Option<&ItemRef>) -> bool {
        if !self.can_put_in_belt(item) {
            return false;
        }
        if let Some(item) = item {
            item.borrow_mut().place = Place::Belt;
            item.borrow_mut().slot = NO_SLOT;
        }
        true
    }

    pub fn to_ruck(&mut self, item: Option<&ItemRef>) -> bool {
        let Some(item) = item else {
            return false;
        };
        let was_outfit = item.borrow().place == Place::Slot && item.borrow().slot == OUTFIT_SLOT;
        item.borrow_mut().place = Place::Ruck;
        item.borrow_mut().slot = NO_SLOT;
        if was_outfit {
            // No outfit, no belt.
            for a in self.belt() {
                if self.belt().len() as i32 > self.belt_width() {
                    a.borrow_mut().place = Place::Ruck;
                }
            }
        }
        true
    }

    pub fn total_weight(&self) -> f32 {
        let mut w = 0.0f32;
        for i in &self.items {
            w += i.borrow().weight();
        }
        w
    }

    fn is_ammo_of(item: &Item, section: &str) -> bool {
        item.section == section
            && item
                .info
                .as_ref()
                .is_some_and(|info| info.kind == ItemKind::Ammo)
    }

    /// Returns all the rounds of an ammo section carried.
    pub fn ammo_count(&self, section: &str) -> i32 {
        let mut n = 0i32;
        for i in &self.items {
            if Self::is_ammo_of(&i.borrow(), section) {
                n = n.wrapping_add(i.borrow().ammo);
            }
        }
        n
    }

    /// Takes rounds of an ammo section out of the boxes (the emptiest first), and
    /// returns how many it got. Boxes with the same rounds go in the order taken,
    /// where the C++ leaves their order to `std::sort`.
    pub fn take_ammo(&mut self, section: &str, rounds: i32) -> i32 {
        let mut boxes: Vec<ItemRef> = self
            .items
            .iter()
            .filter(|i| Self::is_ammo_of(&i.borrow(), section))
            .cloned()
            .collect();
        boxes.sort_by_key(|b| b.borrow().ammo);
        let mut got = 0i32;
        for ammo_box in boxes {
            let take = ammo_box.borrow().ammo.min(rounds.wrapping_sub(got));
            ammo_box.borrow_mut().ammo -= take;
            got = got.wrapping_add(take);
            if ammo_box.borrow().ammo <= 0 {
                self.remove(&ammo_box);
            }
            if got >= rounds {
                break;
            }
        }
        got
    }
}

/// What the player is doing this frame, for the stamina (`mstate_real`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Motion {
    pub moving: bool,
    /// Running. X-Ray's default walk is a run: `accel` unless walk is held.
    pub accelerated: bool,
    pub sprinting: bool,
    /// A jump started this frame.
    pub jumped: bool,
}

/// How fast the artefacts on the belt restore each thing, a second (their
/// `*_restore_speed` lines, added up).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RestoreSpeeds {
    pub health: f32,
    pub radiation: f32,
    pub power: f32,
    pub bleeding: f32,
    pub satiety: f32,
}

// ---- ActorCondition ----

#[derive(Clone, Debug, PartialEq)]
pub struct Booster {
    /// Such as "health_restore", "power_restore", "radiation_restore",
    /// "bleeding_restore" or "max_weight".
    pub kind: String,
    pub value: f32,
    /// The real seconds left.
    pub time: f32,
}

/// `CActorCondition`: the actor's state, changed over the game's time. Values
/// are 0..1.
#[derive(Clone, Debug)]
pub struct ActorCondition {
    pub health: f32,
    pub power: f32,
    pub max_power: f32,
    pub radiation: f32,
    pub satiety: f32,
    /// The wounds' bleeding speed (`CEntityCondition::BleedingSpeed`), kept up to
    /// date.
    pub bleeding: f32,
    pub wounds: Wounds,
    pub psy_health: f32,
    pub alcohol: f32,
    pub boosters: Vec<Booster>,

    // [actor_condition].
    pub satiety_v: f32,
    pub radiation_v: f32,
    pub satiety_power_v: f32,
    pub satiety_health_v: f32,
    pub satiety_critical: f32,
    pub radiation_health_v: f32,
    pub bleeding_v: f32,
    pub health_restore_v: f32,
    pub psy_health_v: f32,
    pub alcohol_v: f32,
    pub jump_power: f32,
    pub jump_weight_power: f32,
    pub overweight_jump_k: f32,
    pub stand_power: f32,
    pub walk_power: f32,
    pub walk_weight_power: f32,
    pub overweight_walk_k: f32,
    pub accel_k: f32,
    pub sprint_k: f32,
    pub power_leak_speed: f32,
    pub limping_begin: f32,
    pub limping_end: f32,
    pub cant_walk_begin: f32,
    pub cant_walk_end: f32,
    pub cant_sprint_begin: f32,
    pub cant_sprint_end: f32,
    pub max_walk_weight: f32,
    pub wound_incarnation_v: f32,
    /// Hits (`condition_sect`: `health_hit_part`, `power_hit_part` and
    /// `min_wound_size`; the immunities of the difficulty).
    pub rules: ConditionRules,
    pub kill_hit_threshold: f32,
    pub last_chance_health: f32,
    pub invulnerable_time: f32,
    pub last_hitter: u32,

    invulnerable_left: f32,
    limping: bool,
    cant_walk: bool,
    cant_sprint: bool,
}

impl Default for ActorCondition {
    fn default() -> Self {
        ActorCondition {
            health: 1.0,
            power: 1.0,
            max_power: 1.0,
            radiation: 0.0,
            satiety: 1.0,
            bleeding: 0.0,
            wounds: Wounds::default(),
            psy_health: 1.0,
            alcohol: 0.0,
            boosters: Vec::new(),
            satiety_v: 0.000_016_2,
            radiation_v: 0.0,
            satiety_power_v: 0.005,
            satiety_health_v: 0.0001,
            satiety_critical: 0.3,
            radiation_health_v: 0.002,
            bleeding_v: 0.002,
            health_restore_v: 0.0001,
            psy_health_v: 0.0,
            alcohol_v: 0.0,
            jump_power: 0.01,
            jump_weight_power: 0.05,
            overweight_jump_k: 5.0,
            stand_power: -0.001,
            walk_power: 0.000_02,
            walk_weight_power: 0.0002,
            overweight_walk_k: 5.0,
            accel_k: 3.0,
            sprint_k: 100.0,
            power_leak_speed: 0.0,
            limping_begin: 0.1,
            limping_end: 0.2,
            cant_walk_begin: 0.01,
            cant_walk_end: 0.1,
            cant_sprint_begin: 0.1,
            cant_sprint_end: 0.3,
            max_walk_weight: 60.0,
            wound_incarnation_v: 0.0,
            rules: ConditionRules::default(),
            kill_hit_threshold: 0.0,
            last_chance_health: 0.0,
            invulnerable_time: 0.0,
            last_hitter: 0xFFFF,
            invulnerable_left: 0.0,
            limping: false,
            cant_walk: false,
            cant_sprint: false,
        }
    }
}

impl ActorCondition {
    /// Reads the actor's [actor_condition] section (the rates).
    pub fn load(&mut self, ini: &ItemCatalogue, s: &str) {
        let f = |line: &str, v: &mut f32| *v = ini.float(s, line, *v);
        f("satiety_v", &mut self.satiety_v);
        f("radiation_v", &mut self.radiation_v);
        f("satiety_power_v", &mut self.satiety_power_v);
        f("satiety_health_v", &mut self.satiety_health_v);
        f("satiety_critical", &mut self.satiety_critical);
        f("radiation_health_v", &mut self.radiation_health_v);
        f("bleeding_v", &mut self.bleeding_v);
        f("health_restore_v", &mut self.health_restore_v);
        f("psy_health_v", &mut self.psy_health_v);
        f("alcohol_v", &mut self.alcohol_v);
        f("jump_power", &mut self.jump_power);
        f("jump_weight_power", &mut self.jump_weight_power);
        f("overweight_jump_k", &mut self.overweight_jump_k);
        f("stand_power", &mut self.stand_power);
        f("walk_power", &mut self.walk_power);
        f("walk_weight_power", &mut self.walk_weight_power);
        f("overweight_walk_k", &mut self.overweight_walk_k);
        f("accel_k", &mut self.accel_k);
        f("sprint_k", &mut self.sprint_k);
        f("max_power_leak_speed", &mut self.power_leak_speed);
        f("limping_power_begin", &mut self.limping_begin);
        f("limping_power_end", &mut self.limping_end);
        f("cant_walk_power_begin", &mut self.cant_walk_begin);
        f("cant_walk_power_end", &mut self.cant_walk_end);
        f("cant_sprint_power_begin", &mut self.cant_sprint_begin);
        f("cant_sprint_power_end", &mut self.cant_sprint_end);
        f("max_walk_weight", &mut self.max_walk_weight);
        f("wound_incarnation_v", &mut self.wound_incarnation_v);
        f("health_hit_part", &mut self.rules.health_hit_part);
        f("power_hit_part", &mut self.rules.power_hit_part);
        f("min_wound_size", &mut self.rules.min_wound_size);
    }

    pub fn boost_value(&self, kind: &str) -> f32 {
        let mut v = 0.0f32;
        for b in &self.boosters {
            if b.kind == kind {
                v += b.value;
            }
        }
        v
    }

    pub fn is_dead(&self) -> bool {
        self.health <= 0.0
    }

    pub fn is_cant_walk(&self) -> bool {
        self.cant_walk
    }

    pub fn is_cant_sprint(&self) -> bool {
        self.cant_sprint
    }

    pub fn is_limping(&self) -> bool {
        self.limping
    }

    /// `CEatableItem::UseBy`: what food or medicine does. The boosters first (one
    /// of a kind at a time: a new one replaces it), then the instant changes.
    pub fn eat(&mut self, item: &ItemInfo) {
        if item.boost_time > 0.0 {
            for (kind, value) in &item.boosts {
                self.boosters.retain(|b| b.kind != *kind);
                self.boosters.push(Booster {
                    kind: kind.clone(),
                    value: *value,
                    time: item.boost_time,
                });
            }
        }
        self.health = clamp01(self.health + item.eat_health);
        self.power = clamp01(self.power + item.eat_power);
        self.satiety = clamp01(self.satiety + item.eat_satiety);
        self.radiation = clamp01(self.radiation + item.eat_radiation);
        self.max_power = clamp01(self.max_power + item.eat_max_power);
        self.alcohol = clamp01(self.alcohol + item.eat_alcohol);
        if item.wounds_heal > 0.0 {
            self.wounds
                // `ChangeBleeding(wounds_heal_perc)`.
                .heal(item.wounds_heal, self.rules.min_wound_size);
        }
        self.bleeding = self.wounds.bleeding_speed();
    }

    /// `CActor::Hit`'s condition part, with the belt's artefacts already taken off
    /// the power: the bone, the outfit and helmet (either may be none), the
    /// immunities and boosters, and the two-hits death.
    pub fn apply_hit(
        &mut self,
        hit: &Hit,
        bones: Option<&BoneDamage>,
        outfit: Option<&mut Armor>,
        helmet: Option<&mut Armor>,
    ) -> HitEffect {
        // The boosters' immunities and protections (`CActorCondition`'s `m_fBoost*`),
        // by hit type.
        let mut r = self.rules;
        let mut boost = |t: HitType, immunity: Option<&str>, protection: Option<&str>| {
            r.boost_immunity[t.index()] = immunity.map_or(0.0, |name| self.boost_value(name));
            r.boost_protection[t.index()] = protection.map_or(0.0, |name| self.boost_value(name));
        };
        boost(HitType::Burn, Some("burn_immunity"), None);
        boost(HitType::LightBurn, Some("burn_immunity"), None);
        boost(HitType::Shock, Some("shock_immunity"), None);
        boost(
            HitType::Radiation,
            Some("radiation_immunity"),
            Some("radiation_protection"),
        );
        boost(
            HitType::Telepatic,
            Some("telepat_immunity"),
            Some("telepat_protection"),
        );
        boost(
            HitType::ChemicalBurn,
            Some("chemburn_immunity"),
            Some("chemburn_protection"),
        );
        boost(HitType::Explosion, Some("explosion_immunity"), None);
        boost(HitType::Strike, Some("strike_immunity"), None);
        boost(HitType::PhysicStrike, Some("strike_immunity"), None);
        boost(HitType::FireWound, Some("fire_wound_immunity"), None);
        boost(HitType::Wound, Some("wound_immunity"), None);

        let alive = !self.is_dead();
        let e = compute_hit(hit, &r, bones, outfit, helmet, alive);
        if !alive {
            return e;
        }
        self.last_hitter = hit.who;
        if e.wound_size > 0.0 {
            self.wounds.add(
                e.wound_size,
                if hit.kind == HitType::Wound2 {
                    HitType::Wound
                } else {
                    hit.kind
                },
                &hit.bone,
            );
        }
        if self.invulnerable_left <= 0.0 {
            // Two hits to die: a killing hit from above the threshold leaves the last
            // chance for a moment.
            if self.kill_hit_threshold > 0.0
                && self.health > self.kill_hit_threshold
                && self.health - e.health < 0.0
            {
                self.health = self.last_chance_health;
                self.invulnerable_left = self.invulnerable_time;
            } else {
                self.health -= e.health;
            }
        }
        self.power -= e.power;
        self.radiation += e.radiation;
        self.psy_health -= e.psy_health;
        self.health = clamp01(self.health);
        self.power = clamp_f32(self.power, 0.0, self.max_power);
        self.radiation = clamp01(self.radiation);
        self.psy_health = clamp01(self.psy_health);
        self.bleeding = self.wounds.bleeding_speed();
        e
    }

    /// Runs a frame: `dt` seconds of the game's clock (the time factor applied) and
    /// `real_dt` seconds of real time (the boosters run in it), with the load
    /// carried against the most it can.
    pub fn update(
        &mut self,
        dt: f32,
        real_dt: f32,
        motion: &Motion,
        weight: f32,
        max_weight: f32,
        restore: &RestoreSpeeds,
    ) {
        self.invulnerable_left = max_f32(0.0, self.invulnerable_left - real_dt);
        if self.is_dead() || dt <= 0.0 {
            return;
        }
        let load = if max_weight > 0.0 {
            weight / max_weight
        } else {
            0.0
        };

        // Stamina: walking costs, and standing gives (`ConditionWalk`,
        // `ConditionStand`, `ConditionJump`).
        if motion.moving {
            let mut p = self.walk_power
                + self.walk_weight_power
                    * load
                    * (if load > 1.0 {
                        self.overweight_walk_k
                    } else {
                        1.0
                    });
            p *= dt
                * (if motion.accelerated {
                    if motion.sprinting {
                        self.sprint_k
                    } else {
                        self.accel_k
                    }
                } else {
                    1.0
                });
            self.power -= p;
        } else {
            self.power -= self.stand_power * dt;
        }
        if motion.jumped {
            self.power -= self.jump_power
                + self.jump_weight_power
                    * load
                    * (if load > 1.0 {
                        self.overweight_jump_k
                    } else {
                        1.0
                    });
        }
        let k_max_power = 1.0
            + min_f32(weight, max_weight) / max_f32(max_weight, 0.001)
            + max_f32(0.0, (weight - max_weight) / 10.0);
        self.max_power = clamp01(self.max_power - self.power_leak_speed * dt * k_max_power);

        // Satiety (`UpdateSatiety`): hunger comes slowly, and fed, health and stamina
        // come back.
        if self.satiety > 0.0 {
            self.satiety = clamp01(self.satiety - self.satiety_v * dt + restore.satiety * dt);
        }
        let satiety_k = (self.satiety - self.satiety_critical)
            / (if self.satiety >= self.satiety_critical {
                1.0 - self.satiety_critical
            } else {
                self.satiety_critical
            });
        let mut delta_health = self.satiety_health_v * satiety_k * dt;
        self.power += self.satiety_power_v * self.satiety * dt;

        // The boosters and the artefacts' restore speeds
        // (`CActorCondition::BoostParameters` adds them to the rates).
        delta_health +=
            (self.health_restore_v + self.boost_value("health_restore") + restore.health) * dt;
        self.power += (self.boost_value("power_restore") + restore.power) * dt;
        self.radiation -= (self.boost_value("radiation_restore") + restore.radiation) * dt;
        // Wounds and radiation (`UpdateHealth`, `UpdateRadiation`): the wounds bleed,
        // then close a little (`wound_incarnation_v`, the `bleeding_restore` booster,
        // the artefacts' `bleeding_restore_speed`).
        self.bleeding = self.wounds.bleeding_speed();
        delta_health -= self.bleeding * self.bleeding_v * dt;
        self.wounds.heal(
            (self.wound_incarnation_v + self.boost_value("bleeding_restore") + restore.bleeding)
                * dt,
            self.rules.min_wound_size,
        );
        self.bleeding = self.wounds.bleeding_speed();
        if self.radiation > 0.0 {
            self.radiation -= self.radiation_v * dt;
            delta_health -= self.radiation_health_v * self.radiation * dt;
        }
        self.psy_health = clamp01(self.psy_health + self.psy_health_v * dt);
        self.alcohol = clamp01(self.alcohol + self.alcohol_v * dt);

        self.health = clamp01(self.health + delta_health);
        self.radiation = clamp01(self.radiation);
        self.power = clamp_f32(self.power, 0.0, self.max_power);

        self.boosters.retain_mut(|b| {
            b.time -= real_dt;
            b.time.is_nan() || b.time > 0.0
        });

        if self.power < self.cant_walk_begin {
            self.cant_walk = true;
        } else if self.power > self.cant_walk_end {
            self.cant_walk = false;
        }
        if self.power < self.cant_sprint_begin {
            self.cant_sprint = true;
        } else if self.power > self.cant_sprint_end {
            self.cant_sprint = false;
        }
        if self.power < self.limping_begin {
            self.limping = true;
        } else if self.power > self.limping_end {
            self.limping = false;
        }
    }
}

// ---- Actor ----

#[derive(Default)]
struct WornArmor {
    section: String,
    armor: Armor,
}

/// Called when an item was used, dropped or reloaded ("use", "drop", "reload",
/// "take"), for the sounds, the hands and the world's copy.
pub type ItemEvent = Box<dyn FnMut(&Item, &str)>;

/// The actor: profile, inventory, condition and money.
pub struct Actor {
    /// The string table id.
    pub name: String,
    pub icon: String,
    pub community: String,
    pub rank: i32,
    pub reputation: i32,
    pub money: i32,
    pub inventory: Inventory,
    pub condition: ActorCondition,
    /// The four quick slots: item sections (Call of Pripyat keeps sections, not
    /// items).
    pub quick_slots: [String; 4],
    /// The slot in the hands (kWPN_1..6 choose it), or `NO_SLOT`.
    pub active_slot: i32,
    /// Whether the left-hand detector (`DETECTOR_SLOT`) is currently held out.
    pub detector_active: bool,
    /// Where the player is in X-Ray space (metres), with the heading (radians), for
    /// the maps.
    pub position: [f32; 3],
    pub heading: f32,
    pub level: String,
    /// The weapon in hand (its state follows the active slot).
    pub weapon: Weapon,
    pub accuracy: ActorAccuracyParams,
    /// The actor's damage section (`actor_damage`).
    pub damage: BoneDamage,
    pub on_item_event: Option<ItemEvent>,
    /// Dead: the condition's health ran out this frame.
    pub just_died: bool,

    catalogue_ref: Option<Rc<ItemCatalogue>>,
    difficulty: Difficulty,
    hit_probability: f32,
    reload_pending: bool,
    outfit_armor: WornArmor,
    helmet_armor: WornArmor,
    missile_throw: Option<(String, GrenadeThrow)>,
    thrown_items: Vec<ThrownItem>,
    just_thrown: bool,
}

impl Default for Actor {
    fn default() -> Self {
        Actor {
            name: "st_actor_name".to_string(),
            icon: "ui_inGame2_Hero".to_string(),
            community: "actor".to_string(),
            rank: 0,
            reputation: 0,
            money: 0,
            inventory: Inventory::default(),
            condition: ActorCondition::default(),
            quick_slots: Default::default(),
            active_slot: NO_SLOT,
            detector_active: false,
            position: [0.0; 3],
            heading: 0.0,
            level: String::new(),
            weapon: Weapon::default(),
            accuracy: ActorAccuracyParams::default(),
            damage: BoneDamage::default(),
            on_item_event: None,
            just_died: false,
            catalogue_ref: None,
            difficulty: Difficulty::Stalker,
            hit_probability: 1.0,
            reload_pending: false,
            outfit_armor: WornArmor::default(),
            helmet_armor: WornArmor::default(),
            missile_throw: None,
            thrown_items: Vec::new(),
            just_thrown: false,
        }
    }
}

impl Actor {
    fn the_catalogue(&self) -> Option<Rc<ItemCatalogue>> {
        self.catalogue_ref
            .clone()
            .or_else(|| self.inventory.catalogue().cloned())
    }

    fn raise(&mut self, item: &ItemRef, what: &str) {
        if let Some(handler) = &mut self.on_item_event {
            handler(&item.borrow(), what);
        }
    }

    pub fn active_item(&self) -> Option<ItemRef> {
        if self.active_slot != NO_SLOT {
            self.inventory.item_from_slot(self.active_slot)
        } else {
            None
        }
    }

    pub fn reloading(&self) -> bool {
        self.reload_pending
    }

    pub fn difficulty(&self) -> Difficulty {
        self.difficulty
    }

    /// `hit_probability_<difficulty>`: returns how likely a bullet at the actor
    /// really hits.
    pub fn hit_probability(&self) -> f32 {
        self.hit_probability
    }

    /// Makes a new game's actor (`CSE_ALifeTraderAbstract` with the actor's
    /// `specific_character`): the condition rates and inventory limits from
    /// system.ltx's actor and [inventory], and the profile and supplies from
    /// configs/gameplay's character descriptions (`read_config` reads a file of
    /// configs).
    pub fn new_game(
        &mut self,
        catalogue: &Rc<ItemCatalogue>,
        read_config: Option<&ConfigReader<'_>>,
    ) {
        self.inventory.clear();
        self.inventory.set_catalogue(Some(catalogue.clone()));
        self.condition = ActorCondition::default();
        self.quick_slots = Default::default();
        self.inventory.max_belt = f32_to_i32(catalogue.float("inventory", "max_belt", 5.0));
        self.inventory.max_weight = catalogue.float("inventory", "max_weight", 50.0);
        let condition_section = catalogue.string("actor", "condition_sect", "actor_condition");
        self.condition.load(catalogue, &condition_section);
        self.catalogue_ref = Some(catalogue.clone());
        if let Some(ini) = catalogue.ini() {
            self.accuracy.load(ini, "actor");
            self.damage
                .load(ini, &catalogue.string("actor", "damage", "actor_damage"));
        }
        self.set_difficulty(self.difficulty);
        self.weapon.bind(None, None, None);
        self.reload_pending = false;
        self.detector_active = false;
        self.missile_throw = None;
        self.thrown_items.clear();
        self.just_thrown = false;
        self.outfit_armor = WornArmor::default();
        self.helmet_armor = WornArmor::default();
        self.money = f32_to_i32(catalogue.float("actor", "money", 0.0));

        let supplies = self.read_specific_character(read_config);
        self.spawn_supplies(&supplies);
        if self.inventory.item_from_slot(BOLT_SLOT).is_none() && catalogue.get("bolt").is_some() {
            self.inventory.add("bolt", true);
        }
        self.fill_quick_slots();
    }

    /// Drains any bolts or grenades thrown since the last call.
    pub fn take_thrown_items(&mut self) -> Vec<ThrownItem> {
        std::mem::take(&mut self.thrown_items)
    }

    /// Recomputes `item.info` with `item.upgrades` applied via `UpgradeManager`.
    pub fn refresh_item_upgrades(&self, item: &ItemRef) {
        let Some(cat) = self.the_catalogue() else {
            return;
        };
        let Some(ini) = cat.ini() else {
            return;
        };
        let (section, upgrades) = {
            let i = item.borrow();
            (i.section.clone(), i.upgrades.clone())
        };
        let Some(base) = cat.get(&section) else {
            return;
        };
        if upgrades.is_empty() {
            item.borrow_mut().info = Some(base);
            return;
        }
        let mut mgr = UpgradeManager::new(ini.clone());
        let updated = mgr.apply_to_info(&base, &upgrades);
        item.borrow_mut().info = Some(Rc::new(updated));
    }

    /// Reads the actor's `specific_character` (gameplay\character_desc_general.xml
    /// in all three games): the profile, and returns the supplies it starts with.
    fn read_specific_character(&mut self, read_config: Option<&ConfigReader<'_>>) -> String {
        let mut supplies = String::new();
        for file in [
            "gameplay/character_desc_general.xml",
            "gameplay/character_desc_escape.xml",
        ] {
            let Some(text) = read_config.and_then(|read| read(file)) else {
                continue;
            };
            let Some(root) = parse_xml(&text) else {
                continue;
            };
            let actor = root.children.iter().find(|node| {
                node.name == "specific_character" && node.attribute("id") == Some("actor")
            });
            if let Some(node) = actor {
                if let Some(n) = node.child("name", 0) {
                    self.name = n.text.clone();
                }
                if let Some(n) = node.child("icon", 0) {
                    self.icon = n.text.clone();
                }
                if let Some(n) = node.child("community", 0) {
                    self.community = n.text.clone();
                }
                if let Some(n) = node.child("rank", 0) {
                    self.rank = strtol(&n.text).0;
                }
                if let Some(n) = node.child("reputation", 0) {
                    self.reputation = strtol(&n.text).0;
                }
                if let Some(min) = node.child("money", 0).and_then(|n| n.attribute("min")) {
                    self.money = strtol(min).0;
                }
                if let Some(n) = node.child("supplies", 0) {
                    supplies = n.text.clone();
                }
            }
            if !supplies.is_empty() {
                break;
            }
        }
        supplies
    }

    /// `spawn_supplies`: "[spawn] \n section [= count[, cond=x, ...]] \n ..." (with
    /// the \n written out).
    fn spawn_supplies(&mut self, supplies: &str) {
        let text = supplies.replace("\\n", "\n");
        for line in text.split('\n') {
            let line = trim(line.split(';').next().unwrap_or(""));
            if line.is_empty() || line.starts_with('[') {
                continue;
            }
            let (section, value) = match line.split_once('=') {
                Some((section, value)) => (trim(section), trim(value)),
                None => (line, ""),
            };
            let mut count = 1;
            let mut cond = 1.0f32;
            if !value.is_empty() {
                for k in 0..item_count(value, ',') {
                    let part = get_item(value, k, ',');
                    if let Some(rest) = part.strip_prefix("cond=") {
                        cond = atof(rest) as f32;
                    } else if part.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                        count = strtol(&part).0.max(1);
                    }
                }
            }
            for _ in 0..count {
                if let Some(item) = self.inventory.add(section, true) {
                    item.borrow_mut().condition = cond;
                }
            }
        }
    }

    /// The quick slots start with the first medicine and food carried, as a new
    /// game shows them.
    fn fill_quick_slots(&mut self) {
        let mut q = 0;
        for i in self.inventory.all() {
            let i = i.borrow();
            if i.info
                .as_ref()
                .is_some_and(|info| info.kind == ItemKind::Eatable)
                && q < 4
                && !self.quick_slots.contains(&i.section)
            {
                self.quick_slots[q] = i.section.clone();
                q += 1;
            }
        }
    }

    /// Returns the most the actor carries before overweight: `max_walk_weight`,
    /// with the outfit's and artefacts' additions.
    pub fn max_carry_weight(&self) -> f32 {
        let mut w = self.condition.max_walk_weight + self.condition.boost_value("max_weight");
        if let Some(info) = self
            .inventory
            .item_from_slot(OUTFIT_SLOT)
            .and_then(|outfit| outfit.borrow().info.clone())
        {
            w += info.additional_weight;
        }
        for a in self.inventory.belt() {
            if let Some(info) = &a.borrow().info {
                w += info.additional_weight;
            }
        }
        w
    }

    /// Returns the sum of a property over the belt's artefacts.
    pub fn belt_property(&self, property: &str) -> f32 {
        let mut v = 0.0f32;
        for a in self.inventory.belt() {
            if let Some(info) = &a.borrow().info {
                v += info.property(property);
            }
        }
        v
    }

    /// Runs a frame of the condition.
    pub fn update(&mut self, game_seconds: f32, real_seconds: f32, motion: &Motion) {
        let was_dead = self.condition.is_dead();
        let weight = self.inventory.total_weight();
        let max_weight = self.max_carry_weight();
        let restore = RestoreSpeeds {
            health: self.belt_property("health_restore_speed"),
            radiation: self.belt_property("radiation_restore_speed"),
            power: self.belt_property("power_restore_speed"),
            bleeding: self.belt_property("bleeding_restore_speed"),
            satiety: self.belt_property("satiety_restore_speed"),
        };
        self.condition.update(
            game_seconds,
            real_seconds,
            motion,
            weight,
            max_weight,
            &restore,
        );
        self.just_died = !was_dead && self.condition.is_dead();
    }

    /// Sets the game's difficulty: the actor's immunities, hit probability and
    /// two-hits death (`CActor::OnDifficultyChanged`).
    pub fn set_difficulty(&mut self, d: Difficulty) {
        self.difficulty = d;
        let Some(c) = self.the_catalogue() else {
            return;
        };
        let Some(ini) = c.ini() else {
            return;
        };
        let diff = difficulty_name(d);
        self.condition.rules.immunities = Immunities::default();
        let imm = format!("actor_immunities_{diff}");
        if ini.section_exist(&imm) {
            self.condition.rules.immunities.load(ini, &imm, false);
        } else if let Some(section) = ini.read_string("actor", "immunities_sect") {
            self.condition.rules.immunities.load(ini, section, false);
        }
        self.hit_probability = c.float("actor", &format!("hit_probability_{diff}"), 1.0);
        let thd = format!("actor_thd_{diff}");
        self.condition.kill_hit_threshold = c.float(&thd, "killing_hit_treshold", 0.0);
        self.condition.last_chance_health = c.float(&thd, "last_chance_health", 0.0);
        self.condition.invulnerable_time = c.float(&thd, "invulnerable_time", 0.0) / 1000.0;
    }

    /// Makes the armour worn in a slot ready for a hit, read once for its section,
    /// at the item's condition. Returns false if nothing is worn there.
    fn ready_armor(&mut self, slot: i32) -> bool {
        let worn = self.inventory.item_from_slot(slot);
        let c = self.the_catalogue();
        let (Some(worn), Some(c)) = (worn, c) else {
            return false;
        };
        let Some(ini) = c.ini() else {
            return false;
        };
        let worn = worn.borrow();
        let a = if slot == OUTFIT_SLOT {
            &mut self.outfit_armor
        } else {
            &mut self.helmet_armor
        };
        if a.section != worn.section {
            a.section = worn.section.clone();
            a.armor.load(ini, &worn.section);
        }
        a.armor.condition = worn.condition;
        true
    }

    /// `CActor::Hit`: the belt's artefacts take their part, then the outfit, the
    /// helmet, the bone and the immunities. The outfit and helmet wear. Returns
    /// what it did to the condition.
    pub fn take_hit(&mut self, input: &Hit) -> HitEffect {
        let mut hit = input.clone();
        // `HitArtefactsOnBelt`: each artefact's absorption of the hit type comes off
        // the power.
        let immunity = match hit.kind {
            HitType::Burn | HitType::LightBurn => Some("burn_immunity"),
            HitType::Shock => Some("shock_immunity"),
            HitType::ChemicalBurn => Some("chemical_burn_immunity"),
            HitType::Radiation => Some("radiation_immunity"),
            HitType::Telepatic => Some("telepatic_immunity"),
            HitType::Wound | HitType::Wound2 => Some("wound_immunity"),
            HitType::FireWound => Some("fire_wound_immunity"),
            HitType::Strike => Some("strike_immunity"),
            HitType::Explosion => Some("explosion_immunity"),
            _ => None,
        };
        if let Some(immunity) = immunity {
            hit.power = max_f32(0.0, hit.power - self.belt_property(immunity));
        }
        hit.add_wound = true;
        let has_outfit = self.ready_armor(OUTFIT_SLOT);
        let has_helmet = self.ready_armor(HELMET_SLOT);
        let was_dead = self.condition.is_dead();
        let outfit = if has_outfit {
            Some(&mut self.outfit_armor.armor)
        } else {
            None
        };
        let helmet = if has_helmet {
            Some(&mut self.helmet_armor.armor)
        } else {
            None
        };
        let e = self
            .condition
            .apply_hit(&hit, Some(&self.damage), outfit, helmet);
        // The armour wore, so back into the items.
        if has_outfit && let Some(o) = self.inventory.item_from_slot(OUTFIT_SLOT) {
            o.borrow_mut().condition = self.outfit_armor.armor.condition;
        }
        if has_helmet && let Some(h) = self.inventory.item_from_slot(HELMET_SLOT) {
            h.borrow_mut().condition = self.helmet_armor.armor.condition;
        }
        if !was_dead && self.condition.is_dead() {
            self.just_died = true;
        }
        e
    }

    /// Runs a frame of the weapon in hand: binds the active slot's item, and gives
    /// the actor's accuracy for what it's doing and the shots. `ready` says the
    /// hands aren't drawing, holstering or reloading.
    pub fn update_weapon(
        &mut self,
        dt: f32,
        eye: &[f32; 3],
        direction: &[f32; 3],
        state: &ShooterState,
        ready: bool,
        time: f32,
    ) -> WeaponFrame {
        let active = self.active_item();
        let c = self.the_catalogue();
        let params = match (&active, c.as_ref().and_then(|c| c.ini())) {
            (Some(active), Some(ini)) => WeaponParams::get(ini, &active.borrow().section),
            _ => None,
        };
        let ctx = FireContext {
            origin: *eye,
            direction: *direction,
            owner_accuracy: actor_accuracy(&self.accuracy, params.as_deref(), state),
            difficulty: self.difficulty,
            actor: true,
            ready: ready && !self.reload_pending && !self.condition.is_dead(),
            time,
            who: 0,
            weapon_id: active.as_ref().map_or(0xFFFF, |active| active.borrow().id),
        };
        self.weapon
            .bind(if params.is_some() { active } else { None }, params, c);
        if let Some((_, throw)) = &mut self.missile_throw {
            throw.hold(dt);
        }
        if self.inventory.item_from_slot(DETECTOR_SLOT).is_none() {
            self.detector_active = false;
        }
        let mut frame = self.weapon.update(dt, &ctx);
        if self.just_thrown {
            self.just_thrown = false;
            frame.swing = true;
        }
        frame
    }

    /// Picks an item up off the ground, with its rounds, condition and portions.
    /// Returns false if it can't be carried.
    pub fn take_world_item(&mut self, w: &WorldItem) -> bool {
        let Some(info) = self.the_catalogue().and_then(|c| c.get(&w.section)) else {
            return false;
        };
        if self.condition.is_dead() {
            return false;
        }
        if info.kind == ItemKind::Ammo {
            // An ammo box's rounds join the boxes carried.
            self.inventory
                .add_ammo(&w.section, if w.ammo >= 0 { w.ammo } else { info.box_size });
            return true;
        }
        let Some(item) = self.inventory.add(&w.section, true) else {
            return false;
        };
        {
            let mut item = item.borrow_mut();
            item.condition = w.condition;
            if w.ammo >= 0 {
                item.ammo = w.ammo;
            }
            item.ammo_type = w.ammo_type;
            if w.portions >= 0 {
                item.portions = w.portions;
            }
        }
        self.raise(&item, "take");
        true
    }

    fn weapon_info(item: &ItemRef) -> Option<Rc<ItemInfo>> {
        item.borrow().info.clone().filter(|info| {
            info.kind == ItemKind::Weapon
                && (!info.ammo_classes.is_empty() || !info.grenade_classes.is_empty())
        })
    }

    /// kWPN_RELOAD: starts reloading the weapon in hand when it has room and
    /// there's ammo for it (or it's jammed). The hands play the reload (the
    /// "reload" event), and `finish_reload` loads it when they're done.
    pub fn start_reload(&mut self) -> bool {
        if self.reload_pending {
            return false;
        }
        let Some(w) = self.active_item() else {
            return false;
        };
        let Some(info) = Self::weapon_info(&w) else {
            return false;
        };
        if w.borrow().gl_mode {
            if w.borrow().grenade_ammo >= 1 {
                return false;
            }
            let have_grenade = info
                .grenade_classes
                .iter()
                .any(|g| self.inventory.ammo_count(g) > 0);
            if !have_grenade {
                return false;
            }
            self.reload_pending = true;
            self.raise(&w, "reload");
            return true;
        }
        // Room in the magazine (or jammed), and ammo of a kind it takes.
        let jammed = self
            .weapon
            .bound_item()
            .is_some_and(|bound| Rc::ptr_eq(bound, &w))
            && self.weapon.is_misfire();
        let mut have_ammo = false;
        for a in &info.ammo_classes {
            have_ammo = have_ammo || self.inventory.ammo_count(a) > 0;
        }
        if !have_ammo && !jammed {
            return false;
        }
        if w.borrow().ammo >= info.mag_size && !jammed {
            return false;
        }
        self.reload_pending = true;
        self.raise(&w, "reload");
        true
    }

    pub fn finish_reload(&mut self) {
        if !self.reload_pending {
            return;
        }
        self.reload_pending = false;
        let Some(w) = self.active_item() else {
            return;
        };
        self.weapon.clear_misfire();
        // `Reload` raises the "reload" event too, and the hands are already done with
        // it.
        let handler = self.on_item_event.take();
        self.reload(Some(&w));
        self.on_item_event = handler;
    }

    /// Uses an item (eats food, takes medicine): a portion goes, and the item goes
    /// when none are left. Returns true if it was used.
    pub fn use_item(&mut self, item: Option<&ItemRef>) -> bool {
        let Some(item) = item else {
            return false;
        };
        let Some(info) = item
            .borrow()
            .info
            .clone()
            .filter(|info| info.kind == ItemKind::Eatable)
        else {
            return false;
        };
        if self.condition.is_dead() {
            return false;
        }
        self.condition.eat(&info);
        self.raise(item, "use");
        let left = item.borrow().portions.wrapping_sub(1);
        item.borrow_mut().portions = left;
        if left <= 0 {
            self.inventory.remove(item);
        }
        true
    }

    /// Returns the quick slot's item (the one of its section with the fewest
    /// portions left, as Call of Pripyat picks), or none.
    pub fn quick_slot_item(&self, index: i32) -> Option<ItemRef> {
        if !(0..4).contains(&index) || self.quick_slots[index as usize].is_empty() {
            return None;
        }
        let mut best: Option<ItemRef> = None;
        for i in self.inventory.all() {
            if i.borrow().section == self.quick_slots[index as usize]
                && best
                    .as_ref()
                    .is_none_or(|best| i.borrow().portions < best.borrow().portions)
            {
                best = Some(i);
            }
        }
        best
    }

    /// kWPN_N: the slot's item goes into the hands, or out of them when it's there
    /// already.
    pub fn select_slot(&mut self, slot: i32) {
        self.missile_throw = None;
        if slot == self.active_slot || self.inventory.item_from_slot(slot).is_none() {
            self.active_slot = NO_SLOT;
        } else {
            self.active_slot = slot;
            if slot == INV_SLOT_3 {
                self.detector_active = false;
            }
        }
    }

    fn active_missile_params(&self) -> Option<(ItemRef, GrenadeParams)> {
        if self.active_slot != GRENADE_SLOT && self.active_slot != BOLT_SLOT {
            return None;
        }
        let item = self.active_item()?;
        let ini = self.the_catalogue()?.ini().cloned()?;
        let section = item.borrow().section.clone();
        let params = GrenadeParams::load(&ini, &section)?;
        Some((item, params))
    }

    fn finish_missile_throw(&mut self, item: &ItemRef, params: GrenadeParams, force: f32) {
        let section = item.borrow().section.clone();
        let is_grenade = item
            .borrow()
            .info
            .as_ref()
            .is_some_and(|info| info.kind == ItemKind::Grenade);
        self.thrown_items.push(ThrownItem {
            section: section.clone(),
            force,
            params,
        });
        self.just_thrown = true;
        if is_grenade {
            self.raise(item, "drop");
            self.inventory.remove(item);
            let next = self
                .inventory
                .ruck()
                .into_iter()
                .find(|i| i.borrow().section == section)
                .or_else(|| {
                    self.inventory.ruck().into_iter().find(|i| {
                        i.borrow()
                            .info
                            .as_ref()
                            .is_some_and(|info| info.kind == ItemKind::Grenade)
                    })
                });
            if let Some(next) = next {
                self.inventory.to_slot(Some(&next), GRENADE_SLOT);
            } else {
                self.active_slot = NO_SLOT;
            }
        }
    }

    /// The weapon's keys by their bind names (`CActor::IR_OnKeyboardPress` and
    /// `IR_OnKeyboardRelease`): kWPN_FIRE and kWPN_ZOOM work held (the zoom key is
    /// a knife's second blow), kWPN_1..6 (knife, pistol, rifle, grenade,
    /// binoculars and bolt), kDETECTOR, kWPN_RELOAD and the fire modes when pressed.
    /// Returns false if the action isn't one of them, or is one that only a press
    /// does and this is its release.
    pub fn weapon_key(&mut self, action: &str, down: bool) -> bool {
        if let Some((item, params)) = self.active_missile_params() {
            match action {
                "wpn_fire" => {
                    if down && !self.condition.is_dead() {
                        let mut throw = GrenadeThrow::new(&params);
                        throw.start(true);
                        let force = throw.release();
                        self.missile_throw = None;
                        self.finish_missile_throw(&item, params, force);
                    }
                    return true;
                }
                "wpn_zoom" => {
                    if down && !self.condition.is_dead() {
                        let mut throw = GrenadeThrow::new(&params);
                        if throw.start(false) {
                            self.missile_throw = Some((item.borrow().section.clone(), throw));
                        }
                    } else if let Some((_, mut throw)) = self.missile_throw.take()
                        && throw.active()
                    {
                        let force = throw.release();
                        self.finish_missile_throw(&item, params, force);
                    }
                    return true;
                }
                _ => {}
            }
        }
        match action {
            "wpn_fire" => self.weapon.set_trigger(down),
            "wpn_zoom" => {
                if self.weapon.params().is_some_and(|p| p.knife) {
                    self.weapon.set_trigger2(down);
                } else {
                    self.weapon.set_zoomed(down);
                }
            }
            _ if !down => return false,
            "detector" => {
                if self.inventory.item_from_slot(DETECTOR_SLOT).is_some() {
                    self.detector_active = !self.detector_active;
                    if self.detector_active && self.active_slot == INV_SLOT_3 {
                        if self.inventory.item_from_slot(INV_SLOT_2).is_some() {
                            self.active_slot = INV_SLOT_2;
                        } else if self.inventory.item_from_slot(BOLT_SLOT).is_some() {
                            self.active_slot = BOLT_SLOT;
                        } else {
                            self.active_slot = NO_SLOT;
                        }
                    }
                }
            }
            "wpn_reload" => {
                self.start_reload();
            }
            "wpn_func" => {
                if !self.reload_pending {
                    self.weapon.toggle_gl_mode();
                }
            }
            "wpn_next" => {
                self.cycle_ammo_type();
            }
            "wpn_firemode_next" => {
                self.weapon.next_fire_mode();
            }
            "wpn_firemode_prev" => {
                self.weapon.prev_fire_mode();
            }
            _ => {
                let bytes = action.as_bytes();
                if !(action.starts_with("wpn_")
                    && bytes.len() == 5
                    && (b'1'..=b'6').contains(&bytes[4]))
                {
                    return false;
                }
                self.select_slot(i32::from(bytes[4] - b'0'));
            }
        }
        true
    }

    /// Lets go of the weapon's trigger and zoom (X-Ray's `IR_OnDeactivate`:
    /// something else takes the keys).
    pub fn release_weapon(&mut self) {
        self.missile_throw = None;
        self.weapon.set_trigger(false);
        self.weapon.set_trigger2(false);
        self.weapon.set_zoomed(false);
    }

    /// quick_use_N: uses the quick slot's item.
    pub fn use_quick_slot(&mut self, index: i32) -> bool {
        let item = self.quick_slot_item(index);
        self.use_item(item.as_ref())
    }

    /// Drops an item. It's gone from the inventory, and the front end may place it
    /// in the world.
    pub fn drop_item(&mut self, item: Option<&ItemRef>) -> bool {
        let Some(item) = item else {
            return false;
        };
        if item
            .borrow()
            .info
            .as_ref()
            .is_some_and(|info| info.quest_item)
        {
            return false;
        }
        self.raise(item, "drop");
        self.inventory.remove(item)
    }

    /// Loads a weapon from the ammo carried (its current type, or else any it
    /// takes). Returns true if any went in.
    pub fn reload(&mut self, gun: Option<&ItemRef>) -> bool {
        let Some(gun) = gun else {
            return false;
        };
        let Some(info) = Self::weapon_info(gun) else {
            return false;
        };
        if gun.borrow().gl_mode && !info.grenade_classes.is_empty() {
            if gun.borrow().grenade_ammo >= 1 {
                return false;
            }
            let classes = &info.grenade_classes;
            let mut kind = gun.borrow().grenade_type.clamp(0, classes.len() as i32 - 1);
            if self.inventory.ammo_count(&classes[kind as usize]) == 0 {
                for (i, class) in classes.iter().enumerate() {
                    if self.inventory.ammo_count(class) > 0 {
                        kind = i as i32;
                        break;
                    }
                }
            }
            let got = self.inventory.take_ammo(&classes[kind as usize], 1);
            if got <= 0 {
                return false;
            }
            gun.borrow_mut().grenade_type = kind;
            gun.borrow_mut().grenade_ammo += got;
            self.raise(gun, "reload");
            return true;
        }
        if info.ammo_classes.is_empty() {
            return false;
        }
        let room = info.mag_size.wrapping_sub(gun.borrow().ammo);
        if room <= 0 {
            return false;
        }
        let classes = &info.ammo_classes;
        let mut kind = gun.borrow().ammo_type.max(0).min(classes.len() as i32 - 1);
        if self.inventory.ammo_count(&classes[kind as usize]) == 0 {
            for (i, class) in classes.iter().enumerate() {
                if self.inventory.ammo_count(class) > 0 {
                    // Another type: what's in the magazine comes out first.
                    if gun.borrow().ammo > 0 {
                        self.unload_magazine(gun, &info);
                    }
                    kind = i as i32;
                    break;
                }
            }
        }
        let want = info.mag_size.wrapping_sub(gun.borrow().ammo);
        let got = self.inventory.take_ammo(&classes[kind as usize], want);
        if got <= 0 {
            return false;
        }
        gun.borrow_mut().ammo_type = kind;
        gun.borrow_mut().ammo += got;
        self.raise(gun, "reload");
        true
    }

    fn unload_magazine(&mut self, gun: &ItemRef, info: &ItemInfo) -> bool {
        if info.ammo_classes.is_empty() {
            return false;
        }
        let (ammo, ammo_type) = (gun.borrow().ammo, gun.borrow().ammo_type);
        if ammo <= 0 {
            return false;
        }
        let kind = ammo_type.max(0).min(info.ammo_classes.len() as i32 - 1);
        self.inventory
            .add_ammo(&info.ammo_classes[kind as usize], ammo);
        gun.borrow_mut().ammo = 0;
        true
    }

    fn unload_grenade(&mut self, gun: &ItemRef, info: &ItemInfo) -> bool {
        if info.grenade_classes.is_empty() {
            return false;
        }
        let (ammo, g_type) = (gun.borrow().grenade_ammo, gun.borrow().grenade_type);
        if ammo <= 0 {
            return false;
        }
        let kind = g_type.clamp(0, info.grenade_classes.len() as i32 - 1);
        self.inventory
            .add_ammo(&info.grenade_classes[kind as usize], ammo);
        gun.borrow_mut().grenade_ammo = 0;
        true
    }

    /// Unloads a weapon's magazine (and/or under-barrel grenade) into ammo boxes.
    pub fn unload(&mut self, gun: Option<&ItemRef>) -> bool {
        let Some(gun) = gun else {
            return false;
        };
        let Some(info) = Self::weapon_info(gun) else {
            return false;
        };
        let mag = self.unload_magazine(gun, &info);
        let gl = self.unload_grenade(gun, &info);
        mag || gl
    }

    /// `kWPN_NEXT`: switches to the next carried ammo or grenade type and reloads.
    pub fn cycle_ammo_type(&mut self) -> bool {
        if self.reload_pending {
            return false;
        }
        let Some(gun) = self.active_item() else {
            return false;
        };
        let Some(info) = Self::weapon_info(&gun) else {
            return false;
        };
        let gl = gun.borrow().gl_mode;
        let classes = if gl {
            &info.grenade_classes
        } else {
            &info.ammo_classes
        };
        if classes.len() < 2 {
            return false;
        }
        let cur = if gl {
            gun.borrow().grenade_type
        } else {
            gun.borrow().ammo_type
        }
        .clamp(0, classes.len() as i32 - 1) as usize;
        for step in 1..classes.len() {
            let next = (cur + step) % classes.len();
            if self.inventory.ammo_count(&classes[next]) > 0 {
                if gl {
                    self.unload_grenade(&gun, &info);
                    gun.borrow_mut().grenade_type = next as i32;
                } else {
                    self.unload_magazine(&gun, &info);
                    gun.borrow_mut().ammo_type = next as i32;
                }
                return self.start_reload();
            }
        }
        false
    }

    /// Returns the addon flag (`1` scope, `2` launcher, `4` silencer) if `addon`
    /// can be mounted onto `weapon` (`CWeapon::CanAttach`).
    pub fn addon_flag_for(&self, weapon: &ItemRef, addon: &ItemRef) -> Option<u8> {
        let ini = self.the_catalogue()?.ini().cloned()?;
        let (w_sec, cur_addons) = {
            let w = weapon.borrow();
            (w.section.clone(), w.addons)
        };
        let params = WeaponParams::get(&ini, &w_sec)?;
        let a_sec = addon.borrow().section.clone();
        if params.scope_status == 2
            && cur_addons & 1 == 0
            && params.scopes.iter().any(|s| s.item == a_sec)
        {
            return Some(1);
        }
        if params.grenade_launcher_status == 2
            && cur_addons & 2 == 0
            && params.grenade_launcher_name == a_sec
        {
            return Some(2);
        }
        if params.silencer_status == 2 && cur_addons & 4 == 0 && params.silencer_name == a_sec {
            return Some(4);
        }
        None
    }

    /// Mounts `addon` onto `weapon`, consuming the addon item from inventory.
    pub fn attach_addon(&mut self, weapon: &ItemRef, addon: &ItemRef) -> bool {
        let Some(flag) = self.addon_flag_for(weapon, addon) else {
            return false;
        };
        let a_sec = addon.borrow().section.clone();
        {
            let mut w = weapon.borrow_mut();
            w.addons |= flag;
            if flag == 1 {
                w.scope_section = a_sec;
            }
        }
        self.inventory.remove(addon);
        true
    }

    /// Detaches an addon (`1` scope, `2` launcher, `4` silencer) from `weapon`
    /// back into the actor's backpack.
    pub fn detach_addon(&mut self, weapon: &ItemRef, flag: u8) -> bool {
        let Some(ini) = self.the_catalogue().and_then(|c| c.ini().cloned()) else {
            return false;
        };
        let (w_sec, addons, scope_sec) = {
            let w = weapon.borrow();
            (w.section.clone(), w.addons, w.scope_section.clone())
        };
        if addons & flag == 0 {
            return false;
        }
        let Some(params) = WeaponParams::get(&ini, &w_sec) else {
            return false;
        };
        let spawn_sec = match flag {
            1 if params.scope_status == 2 => {
                if !scope_sec.is_empty() {
                    scope_sec
                } else {
                    params
                        .scopes
                        .first()
                        .map_or_else(String::new, |s| s.item.clone())
                }
            }
            2 if params.grenade_launcher_status == 2 => params.grenade_launcher_name.clone(),
            4 if params.silencer_status == 2 => params.silencer_name.clone(),
            _ => String::new(),
        };
        if spawn_sec.is_empty() {
            return false;
        }
        if flag == 2 {
            if let Some(info) = Self::weapon_info(weapon) {
                self.unload_grenade(weapon, &info);
            }
            weapon.borrow_mut().gl_mode = false;
        }
        {
            let mut w = weapon.borrow_mut();
            w.addons &= !flag;
            if flag == 1 {
                w.scope_section.clear();
            }
        }
        self.inventory.add(&spawn_sec, true);
        true
    }

    /// Returns the parts a saved game keeps (JSON object text).
    pub fn to_json(&self) -> String {
        let c = &self.condition;
        let det_part = if self.detector_active {
            ", \"detectorActive\": true"
        } else {
            ""
        };
        let mut o = format!(
            "{{\"money\": {}, \"activeSlot\": {}{det_part}, \"health\": {}, \"power\": {}, \"maxPower\": {}, \"radiation\": {}, \"satiety\": {}, \"bleeding\": {}, \"psyHealth\": {}, \"alcohol\": {},\n    \"wounds\": [",
            self.money,
            self.active_slot,
            g9(c.health),
            g9(c.power),
            g9(c.max_power),
            g9(c.radiation),
            g9(c.satiety),
            g9(c.bleeding),
            g9(c.psy_health),
            g9(c.alcohol)
        );
        for (i, w) in c.wounds.list.iter().enumerate() {
            o += &format!(
                "{}{{\"bone\": \"{}\", \"size\": [",
                if i != 0 { ", " } else { "" },
                json_escape(&w.bone)
            );
            for (t, size) in w.size.iter().enumerate() {
                o += &format!("{}{}", if t != 0 { ", " } else { "" }, g9(*size));
            }
            o += "]}";
        }
        o += "],\n    \"boosters\": [";
        for (i, b) in c.boosters.iter().enumerate() {
            o += &format!(
                "{}{{\"type\": \"{}\", \"value\": {}, \"time\": {}}}",
                if i != 0 { ", " } else { "" },
                json_escape(&b.kind),
                g9(b.value),
                g9(b.time)
            );
        }
        o += "],\n    \"quickSlots\": [";
        for (i, q) in self.quick_slots.iter().enumerate() {
            o += &format!("{}\"{}\"", if i != 0 { ", " } else { "" }, json_escape(q));
        }
        o += "],\n    \"items\": [";
        let mut first = true;
        for i in self.inventory.all() {
            let i = i.borrow();
            let mut addons_part = if i.addons != 0 {
                format!(", \"addons\": {}", i.addons)
            } else {
                String::new()
            };
            if i.grenade_ammo != 0 {
                addons_part += &format!(", \"grenadeAmmo\": {}", i.grenade_ammo);
            }
            if i.grenade_type != 0 {
                addons_part += &format!(", \"grenadeType\": {}", i.grenade_type);
            }
            if i.gl_mode {
                addons_part += ", \"glMode\": true";
            }
            if !i.scope_section.is_empty() {
                addons_part +=
                    &format!(", \"scopeSection\": \"{}\"", json_escape(&i.scope_section));
            }
            let upgrades_part = if !i.upgrades.is_empty() {
                let mut u_str = String::from(", \"upgrades\": [");
                for (ui, up) in i.upgrades.iter().enumerate() {
                    if ui != 0 {
                        u_str += ", ";
                    }
                    u_str += &format!("\"{}\"", json_escape(up));
                }
                u_str += "]";
                u_str
            } else {
                String::new()
            };
            o += &format!(
                "{}{{\"section\": \"{}\", \"condition\": {}, \"ammo\": {}, \"ammoType\": {}, \"portions\": {}, \"place\": \"{}\", \"slot\": {}{}{}}}",
                if first { "\n      " } else { ",\n      " },
                json_escape(&i.section),
                g9(i.condition),
                i.ammo,
                i.ammo_type,
                i.portions,
                match i.place {
                    Place::Slot => "slot",
                    Place::Belt => "belt",
                    Place::Ruck => "ruck",
                },
                i.slot,
                addons_part,
                upgrades_part
            );
            first = false;
        }
        o += "]}";
        o
    }

    /// Reads the actor back from a saved game's text. Returns false, with nothing
    /// changed, if it isn't an object.
    pub fn from_json(&mut self, json: &str, catalogue: &Rc<ItemCatalogue>) -> bool {
        let Some(root) = parse_json(json).filter(JsonValue::is_object) else {
            return false;
        };
        self.inventory.clear();
        self.inventory.set_catalogue(Some(catalogue.clone()));
        self.money = f64_to_i32(root.number_or("money", f64::from(self.money)));
        self.active_slot = f64_to_i32(root.number_or("activeSlot", f64::from(NO_SLOT)));
        self.detector_active = matches!(
            root.find("detectorActive").map(|v| &v.value),
            Some(Json::Bool(true))
        );
        let c = &mut self.condition;
        c.health = root.number_or("health", 1.0) as f32;
        c.power = root.number_or("power", 1.0) as f32;
        c.max_power = root.number_or("maxPower", 1.0) as f32;
        c.radiation = root.number_or("radiation", 0.0) as f32;
        c.satiety = root.number_or("satiety", 1.0) as f32;
        c.bleeding = root.number_or("bleeding", 0.0) as f32;
        c.psy_health = root.number_or("psyHealth", 1.0) as f32;
        c.alcohol = root.number_or("alcohol", 0.0) as f32;
        c.wounds.clear();
        if let Some(Json::Array(wounds)) = root.find("wounds").map(|w| &w.value) {
            for v in wounds {
                let mut wound = Wound {
                    bone: v.string_or("bone", ""),
                    ..Wound::default()
                };
                if let Some(Json::Array(sizes)) = v.find("size").map(|s| &s.value) {
                    for (t, size) in sizes.iter().take(HIT_TYPE_COUNT).enumerate() {
                        wound.size[t] = number_of(size) as f32;
                    }
                }
                c.wounds.list.push(wound);
            }
        } else if c.bleeding > 0.0 {
            // Saves from before the wounds: one wound of the bleeding's size.
            let mut wound = Wound::default();
            wound.size[HitType::FireWound.index()] = c.bleeding;
            c.wounds.list.push(wound);
        }
        c.bleeding = c.wounds.bleeding_speed();
        c.boosters.clear();
        if let Some(Json::Array(boosters)) = root.find("boosters").map(|b| &b.value) {
            for v in boosters {
                c.boosters.push(Booster {
                    kind: v.string_or("type", ""),
                    value: v.number_or("value", 0.0) as f32,
                    time: v.number_or("time", 0.0) as f32,
                });
            }
        }
        self.quick_slots = Default::default();
        if let Some(Json::Array(slots)) = root.find("quickSlots").map(|q| &q.value) {
            for (i, q) in slots.iter().take(4).enumerate() {
                self.quick_slots[i] = q.text().to_string();
            }
        }
        let mut belt: Vec<ItemRef> = Vec::new();
        if let Some(Json::Array(list)) = root.find("items").map(|l| &l.value) {
            for v in list {
                let Some(item) = self.inventory.add(&v.string_or("section", ""), false) else {
                    continue;
                };
                {
                    let mut i = item.borrow_mut();
                    i.condition = v.number_or("condition", 1.0) as f32;
                    i.ammo = f64_to_i32(v.number_or("ammo", f64::from(i.ammo)));
                    i.ammo_type = f64_to_i32(v.number_or("ammoType", 0.0));
                    i.portions = f64_to_i32(v.number_or("portions", f64::from(i.portions)));
                    i.addons = f64_to_i32(v.number_or("addons", f64::from(i.addons))) as u8;
                    i.grenade_ammo = f64_to_i32(v.number_or("grenadeAmmo", 0.0));
                    i.grenade_type = f64_to_i32(v.number_or("grenadeType", 0.0));
                    i.gl_mode =
                        matches!(v.find("glMode").map(|m| &m.value), Some(Json::Bool(true)));
                    i.scope_section = v.string_or("scopeSection", "");
                    if let Some(Json::Array(ups)) = v.find("upgrades").map(|u| &u.value) {
                        i.upgrades = ups
                            .iter()
                            .map(|u| u.text().to_string())
                            .filter(|u| !u.is_empty())
                            .collect();
                    }
                }
                if !item.borrow().upgrades.is_empty() {
                    self.refresh_item_upgrades(&item);
                }
                let place = v.string_or("place", "ruck");
                if place == "slot" {
                    self.inventory
                        .to_slot(Some(&item), f64_to_i32(v.number_or("slot", 0.0)));
                } else if place == "belt" {
                    belt.push(item);
                }
            }
        }
        // After the outfit, which makes the belt.
        for item in belt {
            self.inventory.to_belt(Some(&item));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::combat::seed_game_random;
    use crate::game::items::INV_SLOT_2;
    use crate::game::world::World;
    use crate::ini::NoFiles;
    use std::cell::Cell;

    fn catalogue_of(ltx: &str) -> (Rc<Ini>, Rc<ItemCatalogue>) {
        let ini = Rc::new(Ini::parse(ltx, "", &NoFiles));
        (ini.clone(), Rc::new(ItemCatalogue::new(Some(ini))))
    }

    /// The C++ `TestActor`.
    #[test]
    fn actor() {
        let (_, catalogue) = catalogue_of(concat!(
            "[inventory]\nmax_belt = 5\n[actor]\nmoney = 100\n[actor_condition]\nsatiety_v = 0.01\nmax_walk_weight = 60\n",
            "[medkit]\nclass = S_FOOD\ninv_grid_x = 6\ninv_grid_y = 14\ninv_weight = 0.1\ncost = 250\nboost_time = 10\nboost_health_restore = 0.01\n",
            "[wpn_pm]\nclass = WP_PM\ninv_grid_x = 4\ninv_grid_y = 26\nslot = 1\nammo_mag_size = 8\nammo_elapsed = 8\nammo_class = ammo_9x18\ninv_weight = 0.5\n",
            "[ammo_9x18]\nclass = AMMO_S\ninv_grid_x = 11\ninv_grid_y = 12\nbox_size = 50\ninv_weight = 0.2\n",
            "[outfit]\nclass = E_STLK\ninv_grid_x = 6\ninv_grid_y = 15\ninv_grid_width = 2\ninv_grid_height = 3\nslot = 6\nartefact_count = 2\n",
            "default_to_ruck = false\n[af]\nclass = ARTEFACT\ninv_grid_x = 1\ninv_grid_y = 1\nhealth_restore_speed = 0.001\n",
        ));
        let mut actor = Actor::default();
        actor.new_game(&catalogue, None);
        assert_eq!(actor.money, 100);
        let pm = actor.inventory.add("wpn_pm", true).expect("a pistol");
        actor.inventory.add_ammo("ammo_9x18", 60);
        let outfit = actor.inventory.add("outfit", true).expect("an outfit");
        let af = actor.inventory.add("af", true).expect("an artefact");
        assert!(
            pm.borrow().place == Place::Slot
                && pm.borrow().slot == INV_SLOT_2
                && pm.borrow().ammo == 8,
            "a pistol goes in its slot, loaded"
        );
        assert!(
            outfit.borrow().slot == OUTFIT_SLOT && actor.inventory.belt_width() == 2,
            "the outfit goes on, its belt has room for two"
        );
        assert!(
            actor.inventory.to_belt(Some(&af)) && af.borrow().place == Place::Belt,
            "an artefact on the belt"
        );
        assert!(
            actor.inventory.ammo_count("ammo_9x18") == 60 && actor.inventory.ruck().len() == 2,
            "60 rounds in two boxes"
        );
        assert!(
            actor.unload(Some(&pm))
                && pm.borrow().ammo == 0
                && actor.inventory.ammo_count("ammo_9x18") == 68,
            "unloading puts the rounds in boxes"
        );
        assert!(
            actor.reload(Some(&pm))
                && pm.borrow().ammo == 8
                && actor.inventory.ammo_count("ammo_9x18") == 60,
            "reloading from the boxes"
        );
        actor.inventory.to_ruck(Some(&outfit));
        assert!(af.borrow().place == Place::Ruck, "no outfit, no belt");
        actor.condition.health = 0.5;
        actor.inventory.add("medkit", true);
        actor.quick_slots[0] = "medkit".to_string();
        assert!(
            actor.use_quick_slot(0) && actor.inventory.find_section("medkit").is_none(),
            "a quick slot's medkit is used up"
        );
        let still = Motion::default();
        for _ in 0..100 {
            actor.update(1.0, 0.1, &still); // 10 s of real time at a time factor of 10
        }
        assert!(
            actor.condition.health > 0.95 && actor.condition.boosters.is_empty(),
            "the medkit heals over its time, then stops"
        );
        assert!(
            actor.condition.satiety < 1.0,
            "hunger grows with the game's time"
        );
        let mut copy = Actor::default();
        assert!(
            copy.from_json(&actor.to_json(), &catalogue)
                && copy.inventory.count() == actor.inventory.count()
                && copy.money == actor.money
                && copy.inventory.item_from_slot(INV_SLOT_2).is_some(),
            "saved and read back"
        );
        assert_eq!(copy.to_json(), actor.to_json());
    }

    /// The actor's part of the C++ `TestCombat` (the hands' part is with the
    /// HUD's).
    #[test]
    fn the_actor_shoots_and_is_shot() {
        seed_game_random(12345);
        let (ini, catalogue) = catalogue_of(concat!(
            "[inventory]\nmax_belt = 5\nmax_weight = 50\n",
            "[bullet_manager]\ngravity_const = 9.81\nair_resistance_k = 1\nmin_bullet_speed = 3\ncollision_energy_min = 0.8\ncollision_energy_max = 0.6\nhit_probability_max_dist = 3\n",
            "[actor]\nmoney = 0\ncondition_sect = actor_condition\ndamage = actor_damage\nhit_probability_gd_stalker = 0.5\n",
            "disp_base = 2.0\ndisp_aim = 0.0\ndisp_vel_factor = 2.0\ndisp_accel_factor = 0.0\ndisp_crouch_factor = -0.5\ndisp_crouch_no_acc_factor = -0.5\n",
            "[actor_condition]\nhealth_hit_part = 1.0\npower_hit_part = 0.1\nmin_wound_size = 0.0256\nbleeding_v = 0.002\nwound_incarnation_v = 0.0003\n",
            "[actor_damage]\ndefault = 1.0, -1, 1.0\nbip01_head = 1.0, 0, 1.0\nbip01_l_finger0 = 0.0, 4, 0.0\n",
            "[actor_immunities_gd_stalker]\nburn_immunity = 0.7\nstrike_immunity = 0.5\nshock_immunity = 0.7\nwound_immunity = 0.15\nradiation_immunity = 0.7\n",
            "telepatic_immunity = 0.7\nchemical_burn_immunity = 0.7\nexplosion_immunity = 0.15\nfire_wound_immunity = 0.5\n",
            "[actor_thd_gd_stalker]\nkilling_hit_treshold = 0.2\nlast_chance_health = 0.1\ninvulnerable_time = 500\n",
            "[outfit_bones]\nhit_fraction_actor = 0.1\ndefault = 0, 0.05, 0\nbip01_head = 0, 0.0, 0\n",
            "[stalker_outfit]\nclass = E_STLK\ninv_grid_x = 0\nslot = 6\nburn_protection = 0.1\nstrike_protection = 0.2\nshock_protection = 0.1\nwound_protection = 0.3\n",
            "radiation_protection = 0.1\ntelepatic_protection = 0\nchemical_burn_protection = 0.1\nexplosion_protection = 0.2\nhit_fraction_actor = 0.1\n",
            "bones_koeff_protection = outfit_bones\npower_loss = 0.5\nimmunities_sect = outfit_immunities\n",
            "[outfit_immunities]\nburn_immunity = 0.01\nstrike_immunity = 0.01\nshock_immunity = 0.01\nwound_immunity = 0.01\nradiation_immunity = 0.01\n",
            "telepatic_immunity = 0.01\nchemical_burn_immunity = 0.01\nexplosion_immunity = 0.01\nfire_wound_immunity = 0.01\n",
            "[ammo_545]\nclass = AMMO_S\ninv_grid_x = 0\nbox_size = 60\nk_dist = 1\nk_disp = 1\nk_hit = 1\nk_impulse = 1\nk_ap = 0.45\nimpair = 1\nbuck_shot = 1\ntracer = on\nwm_size = 0.05\nk_air_resistance = 1.6\n",
            "[wpn_ak]\nclass = WP_AK74\ninv_grid_x = 0\nslot = 2\nhud = wpn_ak_hud\nhit_power = 0.31, 0.32, 0.33, 0.34\nhit_impulse = 100\nfire_distance = 200\n",
            "bullet_speed = 550\nrpm = 600\nammo_mag_size = 30\nammo_elapsed = 30\nfire_modes = 1, -1\nammo_class = ammo_545\nfire_dispersion_base = 0.33\n",
            "fire_dispersion_condition_factor = 15\nmisfire_start_condition = 0.6\nmisfire_end_condition = 0.1\nmisfire_start_prob = 0.003\nmisfire_end_prob = 0.043\n",
            "condition_shot_dec = 0.001\ncondition_queue_shot_dec = 0.0012\ncam_return = 0\ncam_relax_speed = 10\ncam_dispersion = 1.0\ncam_dispersion_inc = 0.5\n",
            "cam_dispersion_frac = 1.0\ncam_max_angle = 50\ncam_max_angle_horz = 5\ncam_step_angle_horz = 0.35\nzoom_cam_dispersion = 0.9\n",
            "PDM_disp_base = 0.5\nsnd_shoot = weapons\\ak74_shot\nsnd_empty = weapons\\gen_empty, 0.5\nzoom_enabled = true\n",
        ));
        let ak = WeaponParams::get(&ini, "wpn_ak").expect("a weapon");
        let mut actor = Actor::default();
        actor.new_game(&catalogue, None);
        let rifle = actor.inventory.add("wpn_ak", true).expect("a rifle");
        actor.inventory.add_ammo("ammo_545", 120);
        rifle.borrow_mut().ammo = 30;
        let slot = rifle.borrow().slot;
        actor.select_slot(slot);
        let (eye, fwd) = ([0.0f32, 1.6, 0.0], [0.0f32, 0.0, 1.0]);
        let still = ShooterState::default();
        let mut f = actor.update_weapon(0.016, &eye, &fwd, &still, true, 0.0);
        assert!(
            actor.weapon.params().is_some_and(|p| Rc::ptr_eq(p, &ak))
                && actor.weapon.fire_mode() == -1
                && f.shots.is_empty(),
            "the rifle in hand, automatic"
        );
        actor.weapon.set_trigger(true);
        let mut shots = 0;
        for i in 0..60 {
            shots += actor
                .update_weapon(1.0 / 60.0, &eye, &fwd, &still, true, i as f32 / 60.0)
                .shots
                .len() as i32;
        }
        actor.weapon.set_trigger(false);
        actor.update_weapon(0.2, &eye, &fwd, &still, true, 1.2);
        assert!(
            (9..=11).contains(&shots) && rifle.borrow().ammo == 30 - shots,
            "600 rpm is ten a second"
        );
        // Empty: a click, then the reload loads it from the boxes when the hands are
        // done.
        rifle.borrow_mut().ammo = 0;
        actor.weapon.set_trigger(true);
        f = actor.update_weapon(0.2, &eye, &fwd, &still, true, 3.0);
        actor.weapon.set_trigger(false);
        assert!(
            f.empty_click && f.want_reload && f.shots.is_empty(),
            "empty, it clicks"
        );
        let reload_event = Rc::new(Cell::new(false));
        let seen = reload_event.clone();
        actor.on_item_event = Some(Box::new(move |_, what| {
            seen.set(seen.get() || what == "reload")
        }));
        assert!(
            actor.start_reload()
                && reload_event.get()
                && actor.reloading()
                && rifle.borrow().ammo == 0,
            "reloading starts the hands' reload"
        );
        actor.weapon.set_trigger(true);
        f = actor.update_weapon(0.2, &eye, &fwd, &still, true, 3.5);
        actor.weapon.set_trigger(false);
        assert!(
            f.shots.is_empty() && !f.empty_click,
            "no shooting while reloading"
        );
        actor.finish_reload();
        assert!(
            !actor.reloading() && rifle.borrow().ammo == 30,
            "loaded when the reload is done"
        );
        // The actor's accuracy: running spreads the shots.
        let running = ShooterState {
            velocity: 5.0,
            ..ShooterState::default()
        };
        assert!(
            actor_accuracy(&actor.accuracy, Some(&ak), &running)
                > actor_accuracy(&actor.accuracy, Some(&ak), &still)
                && (actor_accuracy(&actor.accuracy, Some(&ak), &still)
                    - std::f32::consts::PI / 180.0)
                    .abs()
                    < 1e-4,
            "the actor's spread (half of disp_base standing still, more running)"
        );

        // The actor hit: stalker difficulty (fire wound immunity 0.5), and the two-hits
        // death.
        actor.set_difficulty(Difficulty::Stalker);
        assert!(
            actor.hit_probability() == 0.5 && actor.condition.kill_hit_threshold == 0.2,
            "the difficulty's hit probability and two-hits death"
        );
        let mut shot_at_actor = Hit {
            kind: HitType::FireWound,
            power: 0.4,
            armor_piercing: 0.45,
            bone: "bip01_spine".to_string(),
            ..Hit::default()
        };
        actor.condition.health = 1.0;
        actor.take_hit(&shot_at_actor);
        assert!(
            (actor.condition.health - 0.8).abs() < 1e-4 && actor.condition.bleeding > 0.0,
            "a bullet takes health and opens a wound"
        );
        shot_at_actor.power = 4.0;
        actor.take_hit(&shot_at_actor);
        assert!(
            (actor.condition.health - 0.1).abs() < 1e-4 && !actor.condition.is_dead(),
            "a killing hit leaves the last chance"
        );
        actor.take_hit(&shot_at_actor);
        assert!(
            (actor.condition.health - 0.1).abs() < 1e-4,
            "invulnerable for a moment"
        );
        actor.update(0.6, 0.6, &Motion::default());
        actor.take_hit(&shot_at_actor);
        assert!(
            actor.condition.is_dead() && actor.just_died,
            "then the next one kills"
        );
        // The outfit protects.
        let mut armoured = Actor::default();
        armoured.new_game(&catalogue, None);
        let worn = armoured
            .inventory
            .add("stalker_outfit", true)
            .expect("an outfit");
        armoured.inventory.to_slot(Some(&worn), OUTFIT_SLOT);
        let weak = Hit {
            power: 0.4,
            armor_piercing: 0.01,
            ..shot_at_actor.clone()
        };
        armoured.take_hit(&weak);
        assert!(
            (armoured.condition.health - (1.0 - 0.4 * 0.1 * 0.5)).abs() < 1e-4
                && armoured.condition.wounds.is_empty()
                && worn.borrow().condition < 1.0,
            "the outfit stops a weak bullet, no wound, it wears"
        );
        let saved = actor.to_json();
        let mut restored = Actor::default();
        assert!(
            restored.from_json(&saved, &catalogue)
                && restored.condition.wounds.list.len() == actor.condition.wounds.list.len(),
            "wounds saved"
        );
    }

    /// The C++ `TestWorldItems`.
    #[test]
    fn world_items() {
        let (_, catalogue) = catalogue_of(concat!(
            "[inventory]\nmax_belt = 5\n[actor]\nmoney = 0\n",
            "[medkit]\nclass = S_FOOD\ninv_grid_x = 6\ninv_grid_y = 14\nportions = 1\n",
            "[ammo_9x18]\nclass = AMMO_S\ninv_grid_x = 11\ninv_grid_y = 12\nbox_size = 50\n",
            "[wpn_pm]\nclass = WP_PM\ninv_grid_x = 4\ninv_grid_y = 26\nslot = 1\nammo_mag_size = 8\nammo_elapsed = 8\nammo_class = ammo_9x18\nrpm = 300\n",
        ));
        let mut world = World::default();
        world.set_level("zaton");
        let medkit = WorldItem {
            section: "medkit".to_string(),
            position: [0.0, 0.1, 1.5],
            spawn_key: "zaton:5".to_string(),
            ..WorldItem::default()
        };
        let id = world.add_spawned(&medkit);
        let mut far = medkit.clone();
        far.spawn_key = "zaton:6".to_string();
        far.position[2] = 5.0;
        world.add_spawned(&far);
        let (actor_pos, eye) = ([0.0f32; 3], [0.0f32, 1.6, 0.0]);
        let mut down = [0.0f32, -1.5, 1.5];
        let l = (down[1] * down[1] + down[2] * down[2]).sqrt();
        down[1] /= l;
        down[2] /= l;
        let up = [0.0f32, 1.0, 0.0];
        assert!(
            id != 0 && world.pickup_candidate(&actor_pos, &eye, &down, None) == id,
            "the medkit at the feet is the one to pick up"
        );
        assert!(
            world.pickup_candidate(&actor_pos, &eye, &up, None) == 0,
            "not when looking away"
        );
        assert!(
            world.pickup_candidate(&actor_pos, &eye, &down, Some(&|_| false)) == 0,
            "not when something's in the way"
        );
        let mut actor = Actor::default();
        actor.new_game(&catalogue, None);
        let before = actor.inventory.count();
        let found = world.find(id).cloned().expect("the medkit");
        assert!(
            actor.take_world_item(&found)
                && world.take(id)
                && actor.inventory.count() == before + 1,
            "taken into the inventory"
        );
        assert!(
            world.add_spawned(&medkit) == 0,
            "a taken level item doesn't come back"
        );
        let ammo_box = WorldItem {
            section: "ammo_9x18".to_string(),
            ammo: 17,
            ..WorldItem::default()
        };
        assert!(
            actor.take_world_item(&ammo_box) && actor.inventory.ammo_count("ammo_9x18") == 17,
            "an ammo box's rounds"
        );
        let pistol = actor.inventory.add("wpn_pm", true).expect("a pistol");
        pistol.borrow_mut().ammo = 3;
        pistol.borrow_mut().condition = 0.6;
        world.add_dropped(&pistol.borrow(), &[1.0, 0.0, 2.0]);
        world.set_level("jupiter");
        assert!(world.items().is_empty(), "another level's items");
        world.set_level("zaton");
        let back = world.items().iter().find(|w| w.section == "wpn_pm");
        assert!(
            back.is_some_and(|b| b.ammo == 3 && b.condition == 0.6 && b.position[2] == 2.0),
            "a dropped pistol stays where it fell, as it was"
        );
        let mut restored = World::default();
        assert!(restored.from_json(&world.to_json()), "saved");
        restored.set_level("zaton");
        assert!(
            restored.items().len() == 1 && restored.add_spawned(&medkit) == 0,
            "read back (the dropped pistol, the taken medkit)"
        );
    }

    #[test]
    fn the_weapons_keys() {
        let (_, catalogue) = catalogue_of(concat!(
            "[inventory]\nmax_belt = 5\n[actor]\n[actor_condition]\n",
            "[wpn_pm]\nclass = WP_PM\ninv_grid_x = 4\ninv_grid_y = 26\nslot = 1\nammo_mag_size = 8\nammo_elapsed = 8\nammo_class = ammo_9x18\n",
            "[ammo_9x18]\nclass = AMMO_S\ninv_grid_x = 11\ninv_grid_y = 12\nbox_size = 50\n",
        ));
        let mut actor = Actor::default();
        actor.new_game(&catalogue, None);
        let pm = actor.inventory.add("wpn_pm", true).expect("a pistol");
        actor.inventory.add_ammo("ammo_9x18", 20);
        assert!(
            actor.weapon_key("wpn_2", true) && actor.active_slot == INV_SLOT_2,
            "kWPN_2 takes the pistol out"
        );
        assert!(
            !actor.weapon_key("wpn_2", false) && actor.active_slot == INV_SLOT_2,
            "its release does nothing"
        );
        assert!(
            actor.weapon_key("wpn_fire", true) && actor.weapon.trigger_down(),
            "the trigger is held"
        );
        assert!(
            actor.weapon_key("wpn_fire", false) && !actor.weapon.trigger_down(),
            "and let go"
        );
        assert!(
            actor.weapon_key("wpn_reload", true) && !actor.reloading(),
            "a full magazine isn't reloaded"
        );
        pm.borrow_mut().ammo = 2;
        assert!(
            actor.weapon_key("wpn_reload", true) && actor.reloading(),
            "kWPN_RELOAD starts the reload"
        );
        assert!(
            actor.weapon_key("wpn_2", true) && actor.active_slot == NO_SLOT,
            "kWPN_2 again puts it away"
        );
        assert!(
            actor.weapon_key("wpn_zoom", true)
                && actor.weapon_key("wpn_firemode_next", true)
                && actor.weapon_key("wpn_firemode_prev", true),
            "the zoom and the fire modes are the weapon's keys"
        );
        assert!(
            !actor.weapon_key("inventory", true)
                && !actor.weapon_key("wpn_7", true)
                && !actor.weapon_key("wpn_10", true),
            "other keys aren't"
        );
    }

    #[test]
    fn bolts_grenades_detectors_and_upgrades() {
        let (_, catalogue) = catalogue_of(concat!(
            "[inventory]\nmax_belt = 5\n[actor]\n[actor_condition]\n",
            "[bolt]\nclass = II_BOLT\ninv_grid_x = 0\ninv_grid_y = 0\nslot = 5\nforce_min = 10\nforce_const = 20\nforce_max = 20\nforce_grow_speed = 10\ndestroy_time = 10000\n",
            "[grenade_f1]\nclass = G_F1_S\ninv_grid_x = 1\ninv_grid_y = 0\nslot = 3\nforce_min = 10\nforce_const = 25\nforce_max = 30\nforce_grow_speed = 20\ndestroy_time = 2500\nblast = 3\nblast_r = 5\n",
            "[detector_simple]\nclass = DET_SIMP\ninv_grid_x = 2\ninv_grid_y = 0\nslot = 8\naf_radius = 30\naf_vis_radius = 3\n",
            "[wpn_ak74]\nclass = WP_AK74\ninv_grid_x = 3\ninv_grid_y = 0\nslot = 2\nammo_mag_size = 30\nammo_elapsed = 30\nammo_class = ammo_545\n",
            "[ammo_545]\nclass = AMMO_S\ninv_grid_x = 4\ninv_grid_y = 0\nbox_size = 30\n",
            "[wpn_pm]\nclass = WP_PM\ninv_grid_x = 5\ninv_grid_y = 0\nslot = 1\nammo_mag_size = 8\nammo_elapsed = 8\nammo_class = ammo_9x18\nupgrades = up_gr_pm\n",
            "[ammo_9x18]\nclass = AMMO_S\ninv_grid_x = 6\ninv_grid_y = 0\nbox_size = 16\n",
            "[up_gr_pm]\nelements = up_pm_mag\n",
            "[up_pm_mag]\nsection = up_sect_pm_mag\nproperty = prop_ammo_size\nprecondition_functor = a\nprecondition_parameter = b\neffect_functor = a\neffect_parameter = b\nprereq_functor = a\nprereq_tooltip_functor = a\nprereq_params = b\nname = st_up\ndescription = st_desc\nicon = ui_up\n",
            "[up_sect_pm_mag]\ncost = 200\nvalue = +4\nammo_mag_size = +4\n",
        ));
        let mut actor = Actor::default();
        actor.new_game(&catalogue, None);
        assert!(
            actor.inventory.item_from_slot(BOLT_SLOT).is_some(),
            "new_game provides an infinite bolt in BOLT_SLOT"
        );
        assert!(
            actor.weapon_key("wpn_6", true) && actor.active_slot == BOLT_SLOT,
            "kWPN_6 selects the bolt"
        );
        assert!(actor.weapon_key("wpn_fire", true));
        let thrown = actor.take_thrown_items();
        assert_eq!(thrown.len(), 1);
        assert_eq!(thrown[0].section, "bolt");
        assert!((thrown[0].force - 20.0).abs() < 1e-4);
        assert!(
            actor.inventory.item_from_slot(BOLT_SLOT).is_some(),
            "throwing a bolt does not consume it"
        );

        actor.inventory.add("grenade_f1", true);
        actor.inventory.add("grenade_f1", true);
        assert!(actor.weapon_key("wpn_4", true) && actor.active_slot == GRENADE_SLOT);
        assert!(actor.weapon_key("wpn_zoom", true));
        let _ = actor.update_weapon(
            0.5,
            &[0.0, 1.7, 0.0],
            &[0.0, 0.0, 1.0],
            &ShooterState::default(),
            true,
            0.5,
        );
        assert!(actor.weapon_key("wpn_zoom", false));
        let thrown = actor.take_thrown_items();
        assert_eq!(thrown.len(), 1);
        assert_eq!(thrown[0].section, "grenade_f1");
        assert!(
            thrown[0].force > 15.0,
            "holding zoom wound up throw force ({})",
            thrown[0].force
        );
        assert_eq!(
            actor.active_slot, GRENADE_SLOT,
            "second grenade from ruck auto-equipped into GRENADE_SLOT"
        );
        assert!(actor.weapon_key("wpn_fire", true));
        assert_eq!(actor.take_thrown_items().len(), 1);
        assert_eq!(
            actor.active_slot, NO_SLOT,
            "last grenade thrown leaves hands empty"
        );

        let pm = actor.inventory.add("wpn_pm", true).expect("pistol");
        actor.inventory.add("wpn_ak74", true);
        actor.inventory.add("detector_simple", true);
        assert!(actor.weapon_key("wpn_3", true) && actor.active_slot == INV_SLOT_3);
        assert!(actor.weapon_key("detector", true) && actor.detector_active);
        assert_eq!(
            actor.active_slot, INV_SLOT_2,
            "activating detector holsters two-handed rifle for pistol"
        );

        pm.borrow_mut().upgrades.push("up_pm_mag".to_string());
        actor.refresh_item_upgrades(&pm);
        assert_eq!(
            pm.borrow().info.as_ref().map(|i| i.mag_size),
            Some(12),
            "upgrade increased pistol mag_size from 8 to 12"
        );

        let saved = actor.to_json();
        let mut restored = Actor::default();
        assert!(restored.from_json(&saved, &catalogue));
        assert!(restored.detector_active);
        let restored_pm = restored
            .inventory
            .item_from_slot(INV_SLOT_2)
            .expect("restored pistol");
        assert_eq!(restored_pm.borrow().upgrades, vec!["up_pm_mag".to_string()]);
        assert_eq!(
            restored_pm.borrow().info.as_ref().map(|i| i.mag_size),
            Some(12)
        );
    }
}
