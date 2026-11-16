//! The player as X-Ray's game keeps it (the port of `Converter/NoolithData/src/Game/Actor.cpp`;
//! OpenXRay xrGame): the inventory, the actor's condition, money, the quick slots and the
//! character's profile.
//!
//! So far only the piece the weapons need: an item the actor carries. The rest of `Actor.cpp`
//! follows.

use crate::game::items::{ItemInfo, NO_SLOT};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Ruck,
    Belt,
    Slot,
}

/// One item the actor carries (an ammo box with its rounds, a weapon with what's loaded).
#[derive(Clone, Debug)]
pub struct Item {
    pub id: u32,
    pub section: String,
    pub info: Option<Rc<ItemInfo>>,
    pub condition: f32,
    /// an ammo box's rounds; a weapon's rounds in the magazine
    pub ammo: i32,
    /// a weapon's loaded ammo (index in ammo_classes)
    pub ammo_type: i32,
    /// food and medicine left
    pub portions: i32,
    /// a weapon's attached addons (CSE_ALifeItemWeapon's flags: 1 scope, 2 grenade launcher, 4 silencer)
    pub addons: u8,
    pub place: Place,
    /// when in a slot
    pub slot: i32,
}

impl Default for Item {
    fn default() -> Self {
        Item { id: 0, section: String::new(), info: None, condition: 1.0, ammo: 0, ammo_type: 0, portions: 1, addons: 0, place: Place::Ruck, slot: NO_SLOT }
    }
}

/// An item as the inventory hands it out: the C++ gives a plain pointer to an item the
/// inventory owns, which the weapon in hand keeps and changes (its rounds, its wear). Two of
/// them are the same item when they point at the same one (`Rc::ptr_eq`).
pub type ItemRef = Rc<RefCell<Item>>;
