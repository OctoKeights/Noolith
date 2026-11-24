//! People's inventories for the scripts, the port of `ScriptInventory.cpp`
//! (OpenXRay xrGame: script_game_object_inventory_owner.cpp, `CInventoryOwner`,
//! and the `GE_TRADE` and `GE_OWNERSHIP` events). What someone carries is the
//! simulation's item objects held by them (their children), each a level object
//! for the scripts when one asks for it. The player's own inventory
//! (`noolith_data::game::actor`) and the actor's children are kept as one set,
//! so that what the scripts give or take the player has or loses, and the other
//! way round.
//!
//! The search and trade windows are over these too (the C++ file's `HeldThings`
//! and `TraderThings`), with the tip under the crosshair.

use crate::alife::{Arg, SpawnPlace};
use crate::engine::{Core, LogLevel};
use crate::engine_class::ClassBuilder;
use crate::exports::{QUIET, quiet};
use crate::exports_objects::{ObjectHandle, this};
use crate::exports_planner::core;
use crate::ffi::*;
use crate::game_object::{ObjectRef, ObjectSpawn};
use crate::math::Fvector;
use crate::server_objects::{Kind, ServerObject};
use crate::state::{Stack, Value};
use crate::ui::CorePtr;
use noolith_data::cpp::{clamp_f32, f64_to_i32, f64_to_u32};
use noolith_data::game::actor::Item;
use noolith_data::game::actor::ItemRef;
use noolith_data::game::characters::SpecificCharacter;
use noolith_data::game::items::ItemInfo;
use noolith_data::game::items::{MAX_SLOT_COUNT, NO_SLOT};
use noolith_data::game::trade::{TradeDeal, trade_price};
use noolith_data::game::upgrades::{UpgradeHost, UpgradeManager};
use noolith_data::ini::Ini;
use noolith_data::text::{atof, from_game_bytes};
use noolith_data::ui::actor_menu::{
    ActorMenuExt, SearchPartner, TradePartner, UpgradePartner, UpgradeSlotView,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

const ACTOR: u16 = 0;
const NO_OWNER: u16 = 0xFFFF;

/// The player's items and the actor's item objects, paired.
#[derive(Default)]
pub struct ActorItems {
    /// The player's item to the simulation's object.
    pub(crate) server_of: BTreeMap<u32, u16>,
    /// And back.
    item_of: BTreeMap<u16, u32>,
    /// The actor's objects that the player's inventory can't hold (no such item
    /// section).
    unknown: BTreeSet<u16>,
    syncing: bool,
    /// Marks the scripts put on items: to be dropped by hand (`mark_item_dropped`),
    /// or shown in the hands or on the body (`enable_attachable_item`: a guitar, a
    /// harmonica).
    marked_dropped: BTreeSet<u16>,
    attached: BTreeSet<u16>,
}

impl Core {
    /// Returns the level object of an item someone carries, made when first asked
    /// for (X-Ray's are there while their owner is online), or none if the
    /// simulation has no such object.
    pub fn carried_object(&self, id: u16) -> Option<ObjectRef> {
        if let Some(existing) = self.find_object(id) {
            return Some(existing);
        }
        let item = self.alife()?.object(id)?;
        let spawn = {
            let i = item.borrow();
            ObjectSpawn {
                id,
                name: i.name_replace.clone(),
                section: i.section_name.clone(),
                clsid: i.script_clsid,
                position: [i.position.x, i.position.y, i.position.z],
                ..ObjectSpawn::default()
            }
        };
        self.spawn_object(spawn)
    }

    fn fire_item_callback(&self, name: &str, item: u16) {
        let Some(actor) = self.find_object(ACTOR) else {
            return;
        };
        let callback = self.script_callback_id(name);
        if callback < 0 || !actor.borrow().has_callback(callback) {
            return;
        }
        if let Some(item) = self.carried_object(item) {
            self.object_callback(&actor, callback, &[Arg::GameObject(Some(&item))]);
        }
    }

    /// Returns the items someone carries, in the order they came.
    pub fn carried_items(&self, owner: u16) -> Vec<u16> {
        if owner == ACTOR {
            self.sync_actor_inventory();
        }
        let Some(alife) = self.alife() else {
            return Vec::new();
        };
        let Some(holder) = alife.object(owner) else {
            return Vec::new();
        };
        let children = holder.borrow().children.clone();
        children
            .into_iter()
            .filter(|id| {
                alife
                    .object(*id)
                    .is_some_and(|item| item.borrow().kind.is(Kind::Item))
            })
            .collect()
    }

    /// Returns the player's item that an object of the actor's stands for, or none
    /// for anyone else's.
    pub(crate) fn player_item(&self, item: u16) -> Option<ItemRef> {
        let player = self.game_actor()?;
        let id = *self.actor_items.borrow().item_of.get(&item)?;

        player.borrow().inventory.find(id)
    }

    pub(crate) fn player_item_object(&self, item: Option<ItemRef>) -> Option<ObjectRef> {
        let id = item?.borrow().id;
        let object = *self.actor_items.borrow().server_of.get(&id)?;
        self.carried_object(object)
    }

    /// Server object IDs paired with `game_actor.inventory.all()` in exact order,
    /// saved in `SavedGame` v2 so loaded items re-pair 1-to-1 without duplicating.
    pub fn actor_item_server_ids(&self) -> Vec<u16> {
        self.sync_actor_inventory();
        let Some(player) = self.game_actor() else {
            return Vec::new();
        };
        let map = self.actor_items.borrow();
        player
            .borrow()
            .inventory
            .all()
            .into_iter()
            .map(|item| {
                map.server_of
                    .get(&item.borrow().id)
                    .copied()
                    .unwrap_or(NO_OWNER)
            })
            .collect()
    }

    /// Pairs a loaded `Actor`'s inventory items with `se_actor`'s already-loaded
    /// child `ServerObject`s before `sync_actor_inventory` runs.
    pub fn pair_loaded_actor_inventory(&self, saved_ids: &[u16]) {
        let (Some(simulator), Some(player)) = (self.alife(), self.game_actor()) else {
            return;
        };
        let Some(actor) = simulator.object(ACTOR) else {
            return;
        };
        let all = player.borrow().inventory.all();
        let children: Vec<u16> = actor
            .borrow()
            .children
            .iter()
            .copied()
            .filter(|id| {
                simulator
                    .object(*id)
                    .is_some_and(|obj| obj.borrow().kind.is(Kind::Item))
            })
            .collect();
        let mut items = self.actor_items.borrow_mut();
        items.server_of.clear();
        items.item_of.clear();
        items.unknown.clear();
        let mut used = BTreeSet::new();
        for (idx, item) in all.iter().enumerate() {
            let (item_id, section) = {
                let i = item.borrow();
                (i.id, i.section.clone())
            };
            let exact = saved_ids.get(idx).copied().filter(|&sid| {
                sid != NO_OWNER
                    && !used.contains(&sid)
                    && simulator.object(sid).is_some_and(|obj| {
                        let o = obj.borrow();
                        o.parent_id == ACTOR && o.section_name == section
                    })
            });
            let chosen = exact.or_else(|| {
                children.iter().copied().find(|&cid| {
                    !used.contains(&cid)
                        && simulator
                            .object(cid)
                            .is_some_and(|obj| obj.borrow().section_name == section)
                })
            });
            if let Some(sid) = chosen {
                used.insert(sid);
                items.server_of.insert(item_id, sid);
                items.item_of.insert(sid, item_id);
            }
        }
    }

    /// Makes the player's inventory and the actor's item objects agree. What the
    /// player has that the simulation doesn't know becomes an object, what either
    /// lost the other loses, and what the scripts gave the actor the player gets.
    /// Then the actor's item callbacks run.
    pub fn sync_actor_inventory(&self) {
        let (Some(simulator), Some(player)) = (self.alife(), self.game_actor()) else {
            return;
        };
        let Some(actor) = simulator.object(ACTOR) else {
            return;
        };
        if self.actor_items.borrow().syncing {
            return;
        }
        self.actor_items.borrow_mut().syncing = true;
        let (mut taken, mut lost) = (Vec::new(), Vec::new());

        // What the player has that the simulation doesn't know yet (the new game's
        // supplies, something picked up).
        let all = player.borrow().inventory.all();
        for item in all {
            let (item_id, section, condition, rounds, ammo_type, addons, g_rounds, upgrades) = {
                let i = item.borrow();
                (
                    i.id,
                    i.section.clone(),
                    i.condition,
                    i.ammo,
                    i.ammo_type,
                    i.addons,
                    i.grenade_ammo,
                    i.upgrades.clone(),
                )
            };
            if self.actor_items.borrow().server_of.contains_key(&item_id) {
                continue;
            }
            let (position, level_vertex, game_vertex) = {
                let a = actor.borrow();
                (a.position, a.level_vertex_id, a.game_vertex_id)
            };
            let Some(object) = simulator.spawn_item(
                self,
                &section,
                SpawnPlace {
                    position,
                    level_vertex,
                    game_vertex,
                },
                ACTOR,
                true,
            ) else {
                self.actor_items
                    .borrow_mut()
                    .server_of
                    .insert(item_id, NO_OWNER); // no object for it: not asked again
                continue;
            };
            let object_id = {
                let mut o = object.borrow_mut();
                if o.kind.is(Kind::Item) {
                    o.condition = condition;
                    o.upgrades = upgrades;
                }
                if o.kind.is(Kind::Weapon) {
                    o.ammo_elapsed = rounds.max(0) as u16;
                    o.ammo_type = ammo_type.max(0) as u8;
                    o.addon_flags = addons;
                    o.grenades_elapsed = g_rounds.max(0) as u8;
                }
                if o.kind.is(Kind::Ammo) {
                    o.ammo_left = rounds.max(0) as u16;
                }
                o.id
            };
            let mut items = self.actor_items.borrow_mut();
            items.server_of.insert(item_id, object_id);
            items.item_of.insert(object_id, item_id);
            taken.push(object_id);
        }

        // Pairs both sides of which stay keep the player's live wear and rounds;
        // pairs one side of which is gone are unpaired.
        let pairs = self.actor_items.borrow().server_of.clone();
        for (item_id, object_id) in pairs {
            let item = player.borrow().inventory.find(item_id);
            if object_id == NO_OWNER {
                if item.is_none() {
                    self.actor_items.borrow_mut().server_of.remove(&item_id);
                }
                continue;
            }
            let object = simulator.object(object_id);
            let held = object
                .as_ref()
                .is_some_and(|object| object.borrow().parent_id == ACTOR);
            if let (Some(item), Some(object)) = (&item, object.as_ref().filter(|_| held)) {
                let i = item.borrow();
                let mut o = object.borrow_mut();
                if o.kind.is(Kind::Item) {
                    o.condition = i.condition;
                    o.upgrades = i.upgrades.clone();
                }
                if o.kind.is(Kind::Weapon) {
                    o.ammo_elapsed = i.ammo.max(0) as u16;
                    o.ammo_type = i.ammo_type.max(0) as u8;
                    o.addon_flags = i.addons;
                    o.grenades_elapsed = i.grenade_ammo.max(0) as u8;
                }
                if o.kind.is(Kind::Ammo) {
                    o.ammo_left = i.ammo.max(0) as u16;
                }
                continue;
            }
            if let Some(item) = &item {
                // The scripts took it away: released it, or gave it to someone (who has it
                // now).
                player.borrow_mut().inventory.remove(item);
                if object.is_some() {
                    lost.push(object_id);
                }
            } else if let Some(object) = object.as_ref().filter(|_| held) {
                simulator.release(self, object); // the player used it up or dropped it
            }
            let mut items = self.actor_items.borrow_mut();
            items.server_of.remove(&item_id);
            items.item_of.remove(&object_id);
        }

        // What the scripts gave the actor that the player doesn't have yet.
        let children = actor.borrow().children.clone();
        for id in children {
            let Some(object) = simulator
                .object(id)
                .filter(|object| object.borrow().kind.is(Kind::Item))
            else {
                continue;
            };
            {
                let items = self.actor_items.borrow();
                if items.item_of.contains_key(&id) || items.unknown.contains(&id) {
                    continue;
                }
            }
            let section = object.borrow().section_name.clone();
            let added = player.borrow_mut().inventory.add(&section, true);
            let Some(item) = added else {
                self.actor_items.borrow_mut().unknown.insert(id);
                continue;
            };
            let item_id = {
                let o = object.borrow();
                let mut i = item.borrow_mut();
                i.condition = o.condition;
                i.upgrades = o.upgrades.clone();
                if o.kind.is(Kind::Weapon) {
                    i.ammo = i32::from(o.ammo_elapsed);
                    i.addons = o.addon_flags;
                    i.grenade_ammo = i32::from(o.grenades_elapsed);
                }
                if o.kind.is(Kind::Ammo) && o.ammo_left > 0 {
                    i.ammo = i32::from(o.ammo_left);
                }
                i.id
            };
            if !item.borrow().upgrades.is_empty() {
                player.borrow().refresh_item_upgrades(&item);
            }
            let mut items = self.actor_items.borrow_mut();
            items.server_of.insert(item_id, id);
            items.item_of.insert(id, item_id);
            taken.push(id);
        }
        {
            let mut items = self.actor_items.borrow_mut();
            items.unknown.retain(|id| simulator.object(*id).is_some());
            items.syncing = false;
        }

        // The actor's item callbacks (`CActor`'s `on_item_take` and `on_item_drop`),
        // once the two agree.
        for id in taken {
            self.fire_item_callback("on_item_take", id);
        }
        for id in lost {
            self.fire_item_callback("on_item_drop", id);
        }
    }

    /// Clears attached-item visuals when changing levels, keeping `(item_id, server_id)`
    /// pairings intact so carried items persist across levels.
    pub(crate) fn clear_attached_items(&self) {
        self.actor_items.borrow_mut().attached.clear();
    }

    /// Someone goes offline, and the level objects of what they carry go with them.
    pub fn destroy_item_objects_of(&self, owner: u16) {
        let Some(holder) = self.alife().and_then(|alife| alife.object(owner)) else {
            return;
        };
        let children = holder.borrow().children.clone();
        for id in children {
            self.actor_items.borrow_mut().attached.remove(&id);
            if let Some(item) = self.find_object(id) {
                self.destroy_object(&item);
            }
        }
    }
}

fn q<T>(_: T) -> String {
    QUIET.to_string()
}

fn id_of(object: &ObjectRef) -> Result<u16, String> {
    Ok(object.try_borrow().map_err(q)?.desc.id)
}

fn object_at(stack: &Stack, index: i32) -> Option<ObjectRef> {
    stack.with(index, |h: &ObjectHandle| h.0.clone()).ok()
}

fn push(stack: &mut Stack, object: Option<ObjectRef>) -> Result<i32, String> {
    match object {
        Some(object) => stack.push_object(ObjectHandle(object))?,
        None => stack.push(&Value::Nil),
    }
    Ok(1)
}

fn boolean(stack: &mut Stack, value: bool) -> Result<i32, String> {
    stack.push_bool(value);
    Ok(1)
}

/// Calls the function at `function` with `arguments` values pushed by
/// `push_arguments`, and leaves its one result on the stack above `top`. The
/// error is the Lua error with its traceback.
unsafe fn call_function(
    l: *mut lua_State,
    function: i32,
    arguments: i32,
    push_arguments: &dyn Fn(),
) -> Result<(), String> {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let top = lua_gettop(l);
        lua_pushcclosure(l, crate::engine::traceback, 0);
        lua_pushvalue(l, function);
        push_arguments();
        if lua_pcall(l, arguments, 1, top + 1) != 0 {
            let message = Stack { l }.string_lenient(-1);
            lua_settop(l, top);
            return Err(message);
        }
        lua_remove(l, top + 1);
        Ok(())
    }
}

/// `iterate_inventory(function, object)`: `function(object, item)` for each
/// item, until one returns true.
fn iterate_inventory(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let (id, name) = (id_of(&this)?, this.borrow().desc.name.clone());
    let l = stack.l;
    for item in core.carried_items(id) {
        let Some(item) = core.carried_object(item) else {
            continue;
        };
        // SAFETY: the state that called this function, live while the function runs.
        unsafe {
            let top = lua_gettop(l);
            let called = call_function(l, 2, 2, &|| {
                lua_pushvalue(l, 3);
                core.push_game_object(&item);
            });
            if let Err(error) = called {
                core.log(
                    LogLevel::Error,
                    &format!("iterate_inventory of {name}: {error}"),
                );
                return Ok(0);
            }
            let stop = lua_type(l, -1) == LUA_TBOOLEAN && lua_toboolean(l, -1) != 0;
            lua_settop(l, top);
            if stop {
                return Ok(0);
            }
        }
    }
    Ok(0)
}

/// `inventory_for_each(function)`: `function(item)` for each item.
fn inventory_for_each(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let (id, name) = (id_of(&this)?, this.borrow().desc.name.clone());
    let l = stack.l;
    for item in core.carried_items(id) {
        let Some(item) = core.carried_object(item) else {
            continue;
        };
        // SAFETY: the state that called this function, live while the function runs.
        unsafe {
            let top = lua_gettop(l);
            let called = call_function(l, 2, 1, &|| core.push_game_object(&item));
            lua_settop(l, top);
            if let Err(error) = called {
                core.log(
                    LogLevel::Error,
                    &format!("inventory_for_each of {name}: {error}"),
                );
                return Ok(0);
            }
        }
    }
    Ok(0)
}

/// `object(section)`: the first item of that section. `object(index)`: the item
/// at that place.
fn carried(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let id = id_of(&this)?;
    let found = match stack.value(2) {
        Value::Number(index) => {
            let (index, items) = (f64_to_i32(index), core.carried_items(id));
            if index >= 0 {
                items.get(index as usize).copied()
            } else {
                None
            }
        }
        Value::Str(section) => {
            let Some(alife) = core.alife() else {
                return push(stack, None);
            };
            core.carried_items(id).into_iter().find(|item| {
                alife
                    .object(*item)
                    .is_some_and(|object| object.borrow().section_name == section)
            })
        }
        Value::Nil => None,
        _ => return Err(QUIET.to_string()),
    };
    let object = found.and_then(|item| core.carried_object(item));
    push(stack, object)
}

/// `transfer_item(item, who)`: it leaves whoever holds it and is `who`'s from
/// then on.
fn transfer_item(stack: &mut Stack) -> Result<i32, String> {
    let core = core(stack)?;
    this(stack)?;
    let (Some(item), Some(who)) = (object_at(stack, 2), object_at(stack, 3)) else {
        core.log(LogLevel::Error, "cannot transfer NULL item");
        return Ok(0);
    };
    let object = core.alife().and_then(|alife| {
        alife
            .object(item.borrow().desc.id)
            .map(|object| (alife, object))
    });
    let Some((alife, object)) = object.filter(|(_, object)| object.borrow().kind.is(Kind::Item))
    else {
        core.log(LogLevel::Error, "Cannot transfer not CInventoryItem item");
        return Ok(0);
    };
    core.sync_actor_inventory();
    alife.move_item(&object, id_of(&who)?);
    core.sync_actor_inventory();
    Ok(0)
}

/// Returns the item object an item of the level is, if it is one. Otherwise the
/// log is told.
fn item_to_drop(
    core: &Core,
    item: Option<&ObjectRef>,
) -> Option<(
    std::rc::Rc<crate::alife::ALife>,
    crate::server_objects::ServerRef,
)> {
    let found = core
        .alife()
        .and_then(|alife| {
            alife
                .object(item?.borrow().desc.id)
                .map(|object| (alife, object))
        })
        .filter(|(_, object)| object.borrow().kind.is(Kind::Item));
    if found.is_none() {
        core.log(
            LogLevel::Error,
            "CScriptGameObject::DropItem non inventory object !!!",
        );
    }
    found
}

/// `drop_item(item)`: it leaves the inventory and lies where its owner stands.
fn drop_item(stack: &mut Stack) -> Result<i32, String> {
    let core = core(stack)?;
    this(stack)?;
    let Some((alife, object)) = item_to_drop(core, object_at(stack, 2).as_ref()) else {
        return Ok(0);
    };
    core.sync_actor_inventory();
    alife.move_item(&object, NO_OWNER);
    core.sync_actor_inventory();
    Ok(0)
}

fn drop_item_and_teleport(stack: &mut Stack) -> Result<i32, String> {
    let core = core(stack)?;
    this(stack)?;
    let item = object_at(stack, 2);
    let position = stack.get::<Fvector>(3).map_err(q)?;
    if let Some((alife, object)) = item_to_drop(core, item.as_ref()) {
        core.sync_actor_inventory();
        alife.move_item(&object, NO_OWNER);
        core.sync_actor_inventory();
    }
    let object = core
        .alife()
        .zip(item)
        .and_then(|(alife, item)| alife.object(item.borrow().desc.id));
    if let Some(object) = object.filter(|object| object.borrow().parent_id == NO_OWNER) {
        object.borrow_mut().position = position;
    }
    Ok(0)
}

/// Whose money it is: the player's own, or a person's or trader's in the
/// simulation.
enum Wallet {
    Player(noolith_data::game::actor::ActorRef),
    Trader(crate::server_objects::ServerRef),
}

fn wallet(core: &Core, who: u16) -> Option<Wallet> {
    if who == ACTOR
        && let Some(player) = core.game_actor()
    {
        return Some(Wallet::Player(player));
    }
    core.alife()?
        .object(who)
        .filter(|object| object.borrow().kind.is_trader())
        .map(Wallet::Trader)
}

/// `transfer_money(amount, who)`: from the one it's called on to `who`.
fn transfer_money(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let amount = f64_to_i32(stack.number_lenient(2));
    let Some(who) = object_at(stack, 3) else {
        core.log(LogLevel::Error, "cannot transfer money for NULL object");
        return Ok(0);
    };
    let (Some(from), Some(to)) = (wallet(core, id_of(&this)?), wallet(core, id_of(&who)?)) else {
        core.log(
            LogLevel::Error,
            "TransferMoney: the object is not an inventory owner",
        );
        return Ok(0);
    };
    let has = match &from {
        Wallet::Player(player) => player.borrow().money,
        Wallet::Trader(trader) => trader.borrow().trader.money as i32,
    };
    if has.wrapping_sub(amount) < 0 {
        core.log(
            LogLevel::Error,
            &format!(
                "Character does not have enought money: {}",
                this.borrow().desc.name
            ),
        );
        return Ok(0);
    }
    match &from {
        Wallet::Player(player) => {
            let mut p = player.borrow_mut();
            p.money = p.money.wrapping_sub(amount);
        }
        Wallet::Trader(trader) => {
            trader.borrow_mut().trader.money = has.wrapping_sub(amount) as u32
        }
    }
    match &to {
        Wallet::Player(player) => {
            let mut p = player.borrow_mut();
            p.money = p.money.wrapping_add(amount);
        }
        Wallet::Trader(trader) => {
            let mut t = trader.borrow_mut();
            t.trader.money = (t.trader.money as i32).wrapping_add(amount) as u32;
        }
    }
    Ok(0)
}

/// Returns the player, if the object is the actor and the game has one.
fn player_of(
    core: &Core,
    object: &ObjectRef,
) -> Result<Option<noolith_data::game::actor::ActorRef>, String> {
    Ok(core
        .game_actor()
        .filter(|_| object.try_borrow().is_ok_and(|o| o.desc.id == ACTOR)))
}

// `item_in_slot`, `active_item`, `active_slot` and `activate_slot`: the
// actor's, from the player's inventory. People's slots and the weapon in their
// hands come with their combat.
fn item_in_slot(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let Some(player) = player_of(core, &this)? else {
        return push(stack, None);
    };
    core.sync_actor_inventory();
    let item = player
        .borrow()
        .inventory
        .item_from_slot(f64_to_i32(stack.number_lenient(2)));
    let object = core.player_item_object(item);
    push(stack, object)
}

fn active_item(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let Some(player) = player_of(core, &this)? else {
        return push(stack, None);
    };
    core.sync_actor_inventory();
    let item = player.borrow().active_item();
    let object = core.player_item_object(item);
    push(stack, object)
}

fn active_detector(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let Some(player) = player_of(core, &this)? else {
        return push(stack, None);
    };
    core.sync_actor_inventory();
    let item = {
        let p = player.borrow();
        if p.detector_active {
            p.inventory
                .item_from_slot(noolith_data::game::items::DETECTOR_SLOT)
        } else {
            None
        }
    };
    let object = core.player_item_object(item);
    push(stack, object)
}

fn active_slot(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let slot = match player_of(core, &this)? {
        // A person's, as their scripts set it.
        None => this.try_borrow().map_err(q)?.person.active_slot,
        // `NO_SLOT` is 0 in 1-based slot numbering (`bind_stalker:save` writes `u8`,
        // and CoP `xr_effects.disable_ui` compares `active_slot() ~= 0`).
        Some(player) => player.borrow().active_slot.max(0) as u32,
    };
    stack.push_number(f64::from(slot));
    Ok(1)
}

fn activate_slot(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let slot = f64_to_u32(stack.number_lenient(2));
    match player_of(core, &this)? {
        None => this.try_borrow_mut().map_err(q)?.person.active_slot = slot,
        Some(player) => {
            let mut p = player.borrow_mut();
            p.active_slot = if slot < MAX_SLOT_COUNT as u32
                && p.inventory.item_from_slot(slot as i32).is_some()
            {
                slot as i32
            } else {
                NO_SLOT
            };
        }
    }
    Ok(0)
}

fn make_item_active(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let Some(item) = object_at(stack, 2) else {
        return Ok(0);
    };
    let item_id = id_of(&item)?;
    if let Some(player) = player_of(core, &this)? {
        core.sync_actor_inventory();
        if let Some(carried) = core.player_item(item_id) {
            let slot = carried
                .borrow()
                .info
                .as_ref()
                .map_or(NO_SLOT, |info| info.slot);
            if slot > NO_SLOT && slot < MAX_SLOT_COUNT {
                let mut p = player.borrow_mut();
                let _ = p.inventory.to_slot(Some(&carried), slot);
                p.active_slot = slot;
            }
        }
        core.sync_actor_inventory();
    }
    Ok(0)
}

fn iterate_inventory_box(stack: &mut Stack) -> Result<i32, String> {
    iterate_inventory(stack)
}

fn is_inv_box_empty(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let empty = core.carried_items(id_of(&this)?).is_empty();
    boolean(stack, empty)
}

// An item's owner (parent), its condition, and eating it.
fn parent(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let owner = core
        .alife()
        .and_then(|alife| alife.object(this.borrow().desc.id))
        .map(|object| object.borrow().parent_id)
        .filter(|owner| *owner != NO_OWNER);
    let object = owner.and_then(|owner| core.find_object(owner));
    push(stack, object)
}

fn condition(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let id = id_of(&this)?;
    let value = match core.player_item(id) {
        Some(carried) => carried.borrow().condition,
        None => core
            .alife()
            .and_then(|alife| alife.object(id))
            .filter(|object| object.borrow().kind.is(Kind::Item))
            .map_or(1.0, |item| item.borrow().condition),
    };
    stack.push_number(f64::from(value));
    Ok(1)
}

fn set_condition(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let (id, value) = (
        id_of(&this)?,
        clamp_f32(stack.number_lenient(2) as f32, 0.0, 1.0),
    );
    if let Some(item) = core
        .alife()
        .and_then(|alife| alife.object(id))
        .filter(|object| object.borrow().kind.is(Kind::Item))
    {
        item.borrow_mut().condition = value;
    }
    if let Some(carried) = core.player_item(id) {
        carried.borrow_mut().condition = value;
    }
    Ok(0)
}

fn eat(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let (Some(alife), Some(item)) = (core.alife(), object_at(stack, 2)) else {
        return Ok(0);
    };
    let (id, item) = (id_of(&this)?, id_of(&item)?);
    if id == ACTOR {
        core.sync_actor_inventory();
        core.notify_actor_used_server_item(item);
        if let (Some(player), Some(carried)) = (core.game_actor(), core.player_item(item)) {
            player.borrow_mut().use_item(Some(&carried));
        }
        core.sync_actor_inventory();
        return Ok(0);
    }
    // Someone else's is simply gone. Its effect on them comes with their condition.
    if let Some(object) = alife
        .object(item)
        .filter(|object| object.borrow().parent_id == id)
    {
        alife.release(core, &object);
    }
    Ok(0)
}

macro_rules! f {
    ($body:expr_2021) => {
        |s: &mut Stack| -> Result<i32, String> {
            let body: fn(&mut Stack) -> Result<i32, String> = $body;
            quiet(body(s))
        }
    };
}

/// Adds the inventory's functions to `game_object` (`ExportInventory`).
pub(crate) fn add_inventory(
    class: ClassBuilder<'_, ObjectHandle>,
) -> ClassBuilder<'_, ObjectHandle> {
    class
        .function("iterate_inventory", f!(iterate_inventory))
        .function("iterate_inventory_box", f!(iterate_inventory_box))
        .function("is_inv_box_empty", f!(is_inv_box_empty))
        .function("inventory_for_each", f!(inventory_for_each))
        .function("object", f!(carried))
        .function(
            "object_count",
            f!(|s| {
                let (core, this) = (core(s)?, this(s)?);
                let count = core.carried_items(id_of(&this)?).len();
                s.push_number(count as f64);
                Ok(1)
            }),
        )
        .function("transfer_item", f!(transfer_item))
        .function("transfer_money", f!(transfer_money))
        .function("drop_item", f!(drop_item))
        .function("drop_item_and_teleport", f!(drop_item_and_teleport))
        .function("item_in_slot", f!(item_in_slot))
        .function("active_item", f!(active_item))
        .function("active_detector", f!(active_detector))
        .function("active_slot", f!(active_slot))
        .function("activate_slot", f!(activate_slot))
        .function("make_item_active", f!(make_item_active))
        .function("parent", f!(parent))
        .function("condition", f!(condition))
        .function("set_condition", f!(set_condition))
        .function("eat", f!(eat))
        // `mark_item_dropped` and `marked_dropped` (`CInventoryItem`'s drop-by-hand
        // flag), and an item's `enable_attachable_item` and `attachable_item_enabled`
        // (shown attached to its owner; drawing it comes with the people's animations).
        .function(
            "mark_item_dropped",
            f!(|s| {
                let core = core(s)?;
                this(s)?;
                if let Some(item) = object_at(s, 2) {
                    let id = id_of(&item)?;
                    core.actor_items.borrow_mut().marked_dropped.insert(id);
                }
                Ok(0)
            }),
        )
        .function(
            "marked_dropped",
            f!(|s| {
                let core = core(s)?;
                this(s)?;
                let marked = match object_at(s, 2) {
                    Some(item) => core
                        .actor_items
                        .borrow()
                        .marked_dropped
                        .contains(&id_of(&item)?),
                    None => false,
                };
                boolean(s, marked)
            }),
        )
        .function(
            "enable_attachable_item",
            f!(|s| {
                let (core, this) = (core(s)?, this(s)?);
                let id = id_of(&this)?;
                if s.boolean(2) {
                    core.actor_items.borrow_mut().attached.insert(id);
                } else {
                    core.actor_items.borrow_mut().attached.remove(&id);
                }
                Ok(0)
            }),
        )
        .function(
            "attachable_item_enabled",
            f!(|s| {
                let (core, this) = (core(s)?, this(s)?);
                let enabled = core.actor_items.borrow().attached.contains(&id_of(&this)?);
                boolean(s, enabled)
            }),
        )
}

// ---- The search and trade windows ----

/// Returns an item someone holds as the library's item for a window (the C++'s
/// shown maps): an object's item, kept the same while it is shown, with its
/// condition and rounds as they are.
fn item_for(object: &ServerObject, kept: Option<ItemRef>, info: &Rc<ItemInfo>, id: u16) -> ItemRef {
    let item = kept.unwrap_or_else(|| {
        Rc::new(RefCell::new(Item {
            id: 0x8000_0000 | u32::from(id),
            section: object.section_name.clone(),
            info: Some(info.clone()),
            ..Item::default()
        }))
    });
    {
        let mut i = item.borrow_mut();
        i.condition = object.condition;
        i.upgrades = object.upgrades.clone();
        if object.kind.is(Kind::Weapon) {
            i.ammo = i32::from(object.ammo_elapsed);
            i.addons = object.addon_flags;
        }
        if object.kind.is(Kind::Ammo) {
            i.ammo = i32::from(object.ammo_left);
        }
    }
    item
}

/// A body's or a box's things for the search window (the C++'s `HeldThings`):
/// the simulation's item objects they hold, shown as items of the library, and
/// moved between them and the actor as `move_item_from_to` does.
pub(crate) struct HeldThings {
    core: CorePtr,
    owner: u16,
    /// `deadbody_can_take_status`, or a box's `can_take`.
    can_take: bool,
    person: bool,
    name: String,
    community: String,
    icon: String,
    /// By the item object's id.
    shown: RefCell<BTreeMap<u16, ItemRef>>,
}

impl SearchPartner for HeldThings {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn community(&self) -> String {
        self.community.clone()
    }
    fn icon(&self) -> String {
        self.icon.clone()
    }
    fn person(&self) -> bool {
        self.person
    }

    fn items(&self) -> Vec<ItemRef> {
        // The items they hold now. The ones shown before stay the same items.
        let Some(core) = self.core.upgrade() else {
            return Vec::new();
        };
        let catalogue = core
            .game_actor()
            .and_then(|player| player.borrow().inventory.catalogue().cloned());
        let (Some(alife), Some(catalogue)) = (core.alife(), catalogue) else {
            self.shown.borrow_mut().clear();
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut now = BTreeMap::new();
        let mut shown = std::mem::take(&mut *self.shown.borrow_mut());
        for id in core.carried_items(self.owner) {
            let Some(object) = alife.object(id) else {
                continue;
            };
            let object = object.borrow();
            // What has no place in an inventory's grid isn't shown
            // (`CInventory::AddAvailableItems` leaves out what can't be taken).
            let Some(info) = catalogue.get(&object.section_name) else {
                continue;
            };
            let item = item_for(&object, shown.remove(&id), &info, id);
            out.push(item.clone());
            now.insert(id, item);
        }
        *self.shown.borrow_mut() = now;
        out
    }

    fn take(&self, item: &ItemRef) {
        let Some(core) = self.core.upgrade() else {
            return;
        };
        let found = self
            .shown
            .borrow()
            .iter()
            .find(|(_, held)| Rc::ptr_eq(held, item))
            .map(|(id, _)| *id);
        let Some(id) = found else { return };
        if let Some((alife, object)) = core
            .alife()
            .and_then(|alife| alife.object(id).map(|object| (alife, object)))
        {
            core.sync_actor_inventory();
            alife.move_item(&object, ACTOR);
            core.sync_actor_inventory();
            if !self.person {
                let take_box_cb = core.script_callback_id("take_item_from_box");
                if take_box_cb >= 0
                    && let Some(actor_obj) = core.find_object(ACTOR)
                    && actor_obj.borrow().has_callback(take_box_cb)
                {
                    let box_obj = core.find_object(self.owner);
                    let item_obj = core.carried_object(id);
                    core.object_callback(
                        &actor_obj,
                        take_box_cb,
                        &[
                            crate::alife::Arg::GameObject(box_obj.as_ref()),
                            crate::alife::Arg::GameObject(item_obj.as_ref()),
                        ],
                    );
                }
            }
        }
    }

    fn give(&self, item: &ItemRef) -> bool {
        let Some(core) = self.core.upgrade() else {
            return false;
        };
        let Some(alife) = core.alife().filter(|_| self.can_take) else {
            return false;
        };
        core.sync_actor_inventory();
        let paired = core
            .actor_items
            .borrow()
            .server_of
            .get(&item.borrow().id)
            .copied()
            .filter(|id| *id != NO_OWNER);
        let Some(object) = paired.and_then(|id| alife.object(id)) else {
            return false;
        };
        alife.move_item(&object, self.owner);
        core.sync_actor_inventory();
        true
    }
}

/// A trader for the trade window (the C++'s `TraderThings`): the item objects
/// they hold and sell, shown as the library's items, and their money. Prices
/// are as `CTrade::GetItemPrice` works them out from their trading terms, the
/// attitude to the actor and the scripts' discounts, and the deal is as
/// `CTrade::TransferItem` makes it.
pub(crate) struct TraderThings {
    core: CorePtr,
    owner: u16,
    name: String,
    community: String,
    icon: String,
    infinite_money: bool,
    max_weight: f32,
    /// By the item object's id: offered, and held but not offered.
    shown: RefCell<BTreeMap<u16, ItemRef>>,
    hidden: RefCell<BTreeMap<u16, ItemRef>>,
    carried: Cell<f32>,
    buy_discount: Cell<f32>,
    sell_discount: Cell<f32>,
}

impl TraderThings {
    /// `can_trade` of the item's section (`FCanTrade`), and not a quest item.
    fn can_trade(&self, info: &ItemInfo) -> bool {
        if info.quest_item {
            return false;
        }
        let Some(core) = self.core.upgrade() else {
            return false;
        };
        let system = core.system_ini();
        let system = system.borrow();
        system
            .read_string(&info.section, "can_trade")
            .is_none_or(Ini::is_bool)
    }

    /// `trade_manager.get_buy_discount` and `get_sell_discount` (the games'
    /// scripts; 1 where there's none).
    fn read_discounts(&self) {
        let Some(core) = self.core.upgrade() else {
            return;
        };
        let read = |function: &str| {
            let code = format!(
                "if trade_manager and trade_manager.{function} then return trade_manager.{function}({}) end return 1",
                self.owner
            );
            match core.run_string(&code) {
                Ok(results) if !results.is_empty() => atof(&results[0]) as f32,
                _ => 1.0,
            }
        };
        self.buy_discount.set(read("get_buy_discount"));
        self.sell_discount.set(read("get_sell_discount"));
    }
}

impl TradePartner for TraderThings {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn community(&self) -> String {
        self.community.clone()
    }
    fn icon(&self) -> String {
        self.icon.clone()
    }

    fn items(&self) -> Vec<ItemRef> {
        let Some(core) = self.core.upgrade() else {
            return Vec::new();
        };
        let catalogue = core
            .game_actor()
            .and_then(|player| player.borrow().inventory.catalogue().cloned());
        let mut out = Vec::new();
        let mut shown = std::mem::take(&mut *self.shown.borrow_mut());
        let mut hidden = std::mem::take(&mut *self.hidden.borrow_mut());
        let (mut offered_now, mut held_now) = (BTreeMap::new(), BTreeMap::new());
        let mut carried = 0.0f32;
        if let (Some(alife), Some(catalogue)) = (core.alife(), catalogue) {
            for id in core.carried_items(self.owner) {
                let Some(object) = alife.object(id) else {
                    continue;
                };
                let object = object.borrow();
                let Some(info) = catalogue.get(&object.section_name) else {
                    continue;
                };
                let kept = shown.remove(&id).or_else(|| hidden.remove(&id));
                let item = item_for(&object, kept, &info, id);
                carried += item.borrow().weight();
                // `CInventoryItem::CanTrade` for theirs: they sell its kind
                // (`AllowItemToTrade`), and it can be traded and isn't a quest item.
                // `show_condition` hides the rest of what they hold.
                let offered = core.with_trade_terms(self.owner, |terms| {
                    terms.enabled(TradeDeal::Sell, &info.section) && terms.shown(&info.section)
                }) && self.can_trade(&info);
                if offered {
                    out.push(item.clone());
                    offered_now.insert(id, item);
                } else {
                    held_now.insert(id, item);
                }
            }
        }
        self.carried.set(carried);
        *self.shown.borrow_mut() = offered_now;
        *self.hidden.borrow_mut() = held_now;
        out
    }

    fn money(&self) -> i32 {
        let Some(core) = self.core.upgrade() else {
            return -1;
        };
        let trader = core
            .alife()
            .and_then(|alife| alife.object(self.owner))
            .filter(|object| object.borrow().kind.is_trader());
        match trader {
            Some(trader) if !self.infinite_money => trader.borrow().trader.money as i32,
            _ => -1,
        }
    }

    fn price(&self, item: &ItemRef, they_buy: bool) -> i32 {
        let Some(core) = self.core.upgrade() else {
            return 0;
        };
        let Some(alife) = core.alife() else { return 0 };
        let i = item.borrow();
        if i.info.is_none() {
            return 0;
        }
        let deal = if they_buy {
            TradeDeal::Buy
        } else {
            TradeDeal::Sell
        };
        let attitude = alife.general_goodwill(&core, self.owner, ACTOR);
        let discount = if they_buy {
            self.buy_discount.get()
        } else {
            self.sell_discount.get()
        };
        core.with_trade_terms(self.owner, |terms| {
            trade_price(
                terms,
                deal,
                &i.section,
                i.cost(),
                i.condition,
                attitude,
                discount,
            )
        })
    }

    fn buys(&self, item: &ItemRef) -> bool {
        let Some(core) = self.core.upgrade() else {
            return false;
        };
        let i = item.borrow();
        let Some(info) = i.info.clone() else {
            return false;
        };
        self.can_trade(&info)
            && core.with_trade_terms(self.owner, |terms| {
                terms.enabled(TradeDeal::Buy, &i.section)
            })
            && i.condition >= core.trader_buy_condition_factor(self.owner)
    }

    fn weight(&self) -> f32 {
        self.carried.get()
    }

    fn max_weight(&self) -> f32 {
        self.max_weight
    }

    fn perform(
        &self,
        from_actor: &[ItemRef],
        to_actor: &[ItemRef],
        actor_gets: i32,
        actor_pays: i32,
    ) {
        let Some(core) = self.core.upgrade() else {
            return;
        };
        let (Some(alife), Some(player)) = (core.alife(), core.game_actor()) else {
            return;
        };
        let Some(trader) = alife
            .object(self.owner)
            .filter(|object| object.borrow().kind.is_trader())
        else {
            return;
        };
        core.sync_actor_inventory();
        // What each thing goes for, and the objects, before anything moves: (object,
        // price, to the trader).
        let mut moves: Vec<(u16, i32, bool)> = Vec::new();
        for item in from_actor {
            let paired = core
                .actor_items
                .borrow()
                .server_of
                .get(&item.borrow().id)
                .copied()
                .filter(|id| *id != NO_OWNER);
            if let Some(object) = paired {
                moves.push((object, self.price(item, true), true));
            }
        }
        for item in to_actor {
            let held: Vec<u16> = self
                .shown
                .borrow()
                .iter()
                .filter(|(_, held)| Rc::ptr_eq(held, item))
                .map(|(id, _)| *id)
                .collect();
            for id in held {
                moves.push((id, self.price(item, false), false));
            }
        }
        for &(object, _, to_trader) in &moves {
            if let Some(object) = alife.object(object) {
                alife.move_item(&object, if to_trader { self.owner } else { ACTOR });
            }
        }
        // `CTrade::TransferItem`'s money. Someone with money without end never has less
        // (`set_money`).
        player.borrow_mut().money += actor_gets - actor_pays;
        {
            let mut t = trader.borrow_mut();
            let theirs = i64::from(t.trader.money) - i64::from(actor_gets) + i64::from(actor_pays);
            if !self.infinite_money || theirs > i64::from(t.trader.money) {
                t.trader.money = theirs.max(0) as u32;
            }
        }
        core.sync_actor_inventory();
        // The actor's trade callback for each thing (`eTradeSellBuyItem`: the item,
        // whether the actor sold it, the money and the trader).
        if let Some(actor) = core.find_object(ACTOR) {
            let callback = core.script_callback_id("trade_sell_buy_item");
            if callback >= 0 && actor.borrow().has_callback(callback) {
                let partner = core.find_object(self.owner);
                for &(object, price, to_trader) in &moves {
                    if let Some(item) = core.carried_object(object) {
                        core.object_callback(
                            &actor,
                            callback,
                            &[
                                Arg::GameObject(Some(&item)),
                                Arg::Bool(to_trader),
                                Arg::Number(f64::from(price)),
                                Arg::GameObject(partner.as_ref()),
                            ],
                        );
                    }
                }
            }
        }
        self.read_discounts();
    }
}

/// Calls a Lua functor in `core`'s VM with `args` and converts the single return value.
fn call_upgrade_lua<R>(
    core: &Core,
    functor: &str,
    args: &[Arg<'_>],
    read: impl FnOnce(*mut lua_State) -> R,
) -> Option<R> {
    if functor.is_empty() {
        return None;
    }
    let l = core.state();
    // SAFETY: `l` is `core`'s live Lua state, balanced via `lua_settop(l, top)`.
    unsafe {
        let top = lua_gettop(l);
        lua_pushcclosure(l, crate::engine::traceback, 0);
        if !core.function_object(functor, LUA_TFUNCTION) {
            lua_settop(l, top);
            return None;
        }
        for arg in args {
            core.push_argument(arg);
        }
        if lua_pcall(l, args.len() as i32, 1, top + 1) != 0 {
            let msg = Stack { l }.string_lenient(-1);
            lua_settop(l, top);
            core.log(LogLevel::Error, &format!("upgrade {functor}: {msg}"));
            return None;
        }
        let out = read(l);
        lua_settop(l, top);
        Some(out)
    }
}

fn lua_top_string(l: *mut lua_State) -> String {
    // SAFETY: caller holds `l` inside `call_upgrade_lua` with 1 result on top.
    unsafe {
        if lua_type(l, -1) != LUA_TSTRING {
            return String::new();
        }
        let mut len = 0usize;
        let ptr = lua_tolstring(l, -1, &mut len);
        if ptr.is_null() {
            String::new()
        } else {
            from_game_bytes(std::slice::from_raw_parts(ptr.cast::<u8>(), len))
        }
    }
}

/// Technician partner (`mmUpgrade`) backed by `UpgradeManager` and CoP's
/// `inventory_upgrades` Lua functors.
pub(crate) struct MechanicThings {
    core: CorePtr,
    owner: u16,
    mechanic: String,
    name: String,
    community: String,
    icon: String,
    manager: RefCell<UpgradeManager>,
}

impl MechanicThings {
    fn prepare_victim(&self, core: &Core) {
        let partner = core.find_object(self.owner);
        let _ = call_upgrade_lua(
            core,
            "inventory_upgrades.need_victim",
            &[Arg::GameObject(partner.as_ref())],
            |_| (),
        );
    }
}

impl UpgradePartner for MechanicThings {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn community(&self) -> String {
        self.community.clone()
    }

    fn icon(&self) -> String {
        self.icon.clone()
    }

    fn can_upgrade(&self, item: &ItemRef) -> bool {
        let Some(core) = self.core.upgrade() else {
            return false;
        };
        let section = item.borrow().section.clone();
        if self.manager.borrow_mut().scheme(&section).is_empty() {
            return false;
        }
        self.prepare_victim(&core);
        call_upgrade_lua(
            &core,
            "inventory_upgrades.can_upgrade_item",
            &[Arg::Text(&section), Arg::Text(&self.mechanic)],
            // SAFETY: `l` has the functor return on top.
            |l| unsafe { lua_toboolean(l, -1) != 0 },
        )
        .unwrap_or(true)
    }

    fn can_repair(&self, item: &ItemRef) -> (bool, String) {
        let Some(core) = self.core.upgrade() else {
            return (false, String::new());
        };
        let (section, cond) = {
            let i = item.borrow();
            (i.section.clone(), i.condition)
        };
        if cond >= 0.99 {
            return (false, String::new());
        }
        self.prepare_victim(&core);
        let _ = call_upgrade_lua(
            &core,
            "inventory_upgrades.can_upgrade_item",
            &[Arg::Text(&section), Arg::Text(&self.mechanic)],
            |_| (),
        );
        let can = call_upgrade_lua(
            &core,
            "inventory_upgrades.can_repair_item",
            &[
                Arg::Text(&section),
                Arg::Number(f64::from(cond)),
                Arg::Text(&self.mechanic),
            ],
            // SAFETY: `l` has the functor return on top.
            |l| unsafe { lua_toboolean(l, -1) != 0 },
        )
        .unwrap_or(false);
        let question = call_upgrade_lua(
            &core,
            "inventory_upgrades.question_repair_item",
            &[
                Arg::Text(&section),
                Arg::Number(f64::from(cond)),
                Arg::Bool(can),
                Arg::Text(&self.mechanic),
            ],
            lua_top_string,
        )
        .unwrap_or_default();
        (can, question)
    }

    fn repair(&self, item: &ItemRef) -> bool {
        let Some(core) = self.core.upgrade() else {
            return false;
        };
        let (can, _) = self.can_repair(item);
        if !can {
            return false;
        }
        let (section, cond) = {
            let i = item.borrow();
            (i.section.clone(), i.condition)
        };
        let _ = call_upgrade_lua(
            &core,
            "inventory_upgrades.effect_repair_item",
            &[Arg::Text(&section), Arg::Number(f64::from(cond))],
            |_| (),
        );
        item.borrow_mut().condition = 1.0;
        core.sync_actor_inventory();
        true
    }

    fn scheme_of(&self, item: &ItemRef) -> String {
        let section = item.borrow().section.clone();
        self.manager.borrow_mut().scheme(&section)
    }

    fn upgrades_of(&self, item: &ItemRef) -> Vec<UpgradeSlotView> {
        if self.core.upgrade().is_none() || !self.can_upgrade(item) {
            return Vec::new();
        }
        let (section, mut installed) = {
            let i = item.borrow();
            (i.section.clone(), i.upgrades.clone())
        };
        let mut mgr = self.manager.borrow_mut();
        mgr.init_install(&section, &mut installed);
        let list: Vec<_> = mgr.upgrades_of(&section).into_iter().cloned().collect();
        if !mgr.clear_sky_rules {
            for u in &list {
                mgr.make_known(&u.id);
            }
        }
        let mut out = Vec::with_capacity(list.len());
        for u in list {
            let state = mgr.can_install(&section, &installed, &u.id, false);
            let prereq = mgr.prerequisites(&u.id);
            out.push(UpgradeSlotView {
                id: u.id,
                name: u.name,
                description: u.description,
                icon: u.icon,
                prereq,
                scheme_x: u.scheme_x,
                scheme_y: u.scheme_y,
                state,
            });
        }
        out
    }

    fn install_upgrade(&self, item: &ItemRef, upgrade_id: &str) -> bool {
        let Some(core) = self.core.upgrade() else {
            return false;
        };
        if !self.can_upgrade(item) {
            return false;
        }
        let (section, mut installed) = {
            let i = item.borrow();
            (i.section.clone(), i.upgrades.clone())
        };
        let ok = {
            let mut mgr = self.manager.borrow_mut();
            mgr.init_install(&section, &mut installed);
            if !mgr.clear_sky_rules {
                let ids: Vec<String> = mgr
                    .upgrades_of(&section)
                    .into_iter()
                    .map(|u| u.id.clone())
                    .collect();
                for id in &ids {
                    mgr.make_known(id);
                }
            }
            mgr.install(&section, &mut installed, upgrade_id, false)
        };
        if !ok {
            return false;
        }
        item.borrow_mut().upgrades = installed;
        if let Some(player) = core.game_actor() {
            player.borrow().refresh_item_upgrades(item);
        }
        core.sync_actor_inventory();
        true
    }
}

impl Core {
    /// Returns a person's name, community and portrait for a window, translated if
    /// the UI is up.
    fn character_of(&self, id: u16) -> (String, String, String, Option<SpecificCharacter>) {
        let Some(alife) = self.alife() else {
            return Default::default();
        };
        let Some(person) = alife
            .object(id)
            .filter(|object| object.borrow().kind.is_trader())
        else {
            return Default::default();
        };
        let (name, icon, specific) = {
            let p = person.borrow();
            (
                p.trader.character_name.clone(),
                p.trader.character_icon.clone(),
                p.trader.specific_character.clone(),
            )
        };
        let name = if self.ui.borrow().is_some() {
            self.ui_context().borrow().strings.translate(&name)
        } else {
            name
        };
        let community = alife.community_of(id);
        let community = if community >= 0 {
            alife.with_communities(self, |table| table.name(community).to_string())
        } else {
            String::new()
        };
        let character = alife.characters(self).find(&specific).cloned();
        let icon = if icon.is_empty() {
            character
                .as_ref()
                .map(|c| c.icon.clone())
                .unwrap_or_default()
        } else {
            icon
        };
        (name, community, icon, character)
    }

    /// Starts trading with a person, as the talk window's Trade button does
    /// (`CUIGameSP::StartTrade`). Returns false if they don't trade.
    pub fn start_trade(&self, partner_id: u16) -> bool {
        let Some(alife) = self.alife() else {
            return false;
        };
        let Some(object) = alife.object(partner_id).filter(|_| partner_id != ACTOR) else {
            return false;
        };
        let (person, dead, section, exact_trader) = {
            let o = object.borrow();
            (
                o.kind.is_trader(),
                o.kind.is(Kind::Creature) && !o.alive(),
                o.section_name.clone(),
                o.kind == Kind::Trader,
            )
        };
        // `CInventoryOwner::IsTradeEnabled` (the scripts' `enable_trade`), and alive.
        let disabled = self
            .find_object(partner_id)
            .is_some_and(|level| !level.borrow().trade_enabled);
        if !person || self.game_actor().is_none() || dead || disabled {
            return false;
        }
        self.stop_trade();
        self.stop_search();
        self.stop_upgrade();
        let (name, community, icon, character) = self.character_of(partner_id);
        // `CInventoryOwner::Load`: the section's `inv_max_weight`, or else the
        // inventory's. A trader's `max_item_mass` counts in tonnes
        // (`CAI_Trader::Load`).
        let max_weight = {
            let system = self.system_ini();
            let system = system.borrow();
            let number = |section: &str, line: &str, fallback: f32| {
                system
                    .read_string(section, line)
                    .map_or(fallback, |text| atof(text) as f32)
            };
            let mut weight = number("inventory", "max_weight", 50.0);
            weight = number(&section, "inv_max_weight", weight);
            if exact_trader && system.read_string(&section, "max_item_mass").is_some() {
                weight = number(&section, "max_item_mass", 0.0) * 1000.0;
            }
            weight
        };
        let trader = Rc::new(TraderThings {
            core: CorePtr::new(self),
            owner: partner_id,
            name,
            community,
            icon,
            infinite_money: character.is_some_and(|c| c.money_infinite),
            max_weight,
            shown: RefCell::default(),
            hidden: RefCell::default(),
            carried: Cell::new(0.0),
            buy_discount: Cell::new(1.0),
            sell_discount: Cell::new(1.0),
        });
        trader.read_discounts();
        *self.ui_state.trade.borrow_mut() = Some(trader.clone());
        if self.is_game_ui_active() {
            let game = self.game_ui();
            // `DeInitTradeMode`: the talk under it looks at its questions again, as what
            // was traded may open some.
            let core = CorePtr::new(self);
            *game.on_trade_closed.borrow_mut() = Some(Rc::new(move || {
                let Some(core) = core.upgrade() else { return };
                core.ui_state.trade.borrow_mut().take();
                core.set_actor_menu_mode(0);
                if core.talk_active() {
                    core.talk_need_update_questions();
                }
            }));
            game.show_trade(Some(trader));
        }
        self.set_actor_menu_mode(2);
        true
    }

    pub fn stop_trade(&self) {
        if self.ui_state.trade.borrow().is_none() {
            return;
        }
        if self.has_game_ui() {
            let game = self.game_ui();
            if game.is_trade_shown() {
                game.show_inventory(false);
            }
            if let Some(menu) = game.get_actor_menu() {
                menu.set_trade(None);
            }
        }
        self.ui_state.trade.borrow_mut().take();
        self.set_actor_menu_mode(0);
    }

    /// Returns the trader of the trade on, if one is.
    pub fn trade(&self) -> Option<Rc<dyn TradePartner>> {
        self.ui_state
            .trade
            .borrow()
            .clone()
            .map(|t| t as Rc<dyn TradePartner>)
    }

    /// Returns true if `partner_id` has `<mechanic_mode>1</mechanic_mode>` in its
    /// specific character profile.
    pub fn is_mechanic(&self, partner_id: u16) -> bool {
        self.alife()
            .and_then(|alife| {
                let character = alife
                    .object(partner_id)
                    .filter(|object| object.borrow().kind.is_trader())
                    .map(|trader| trader.borrow().trader.specific_character.clone())
                    .filter(|character| !character.is_empty())?;
                alife
                    .characters(self)
                    .find(&character)
                    .map(|c| c.mechanic_mode)
            })
            .unwrap_or(false)
    }

    /// Starts technician upgrade/repair mode (`CUIGameSP::StartUpgrade`).
    pub fn start_upgrade(&self, partner_id: u16) -> bool {
        let Some(alife) = self.alife() else {
            return false;
        };
        let Some(object) = alife.object(partner_id).filter(|_| partner_id != ACTOR) else {
            return false;
        };
        let (person, dead, specific, profile, obj_name) = {
            let o = object.borrow();
            (
                o.kind.is_trader(),
                o.kind.is(Kind::Creature) && !o.alive(),
                o.trader.specific_character.clone(),
                o.trader.character_profile.clone(),
                o.name_replace.clone(),
            )
        };
        if !person || self.game_actor().is_none() || dead {
            return false;
        }
        self.stop_trade();
        self.stop_search();
        self.stop_upgrade();
        let (name, community, icon, _) = self.character_of(partner_id);
        let cs_upgrade_rules = !self.host().file_exists(&format!(
            "{}/misc/stalkers_upgrade_info.ltx",
            self.config_dir()
        )) && self.host().file_exists(&format!(
            "{}/misc/stalkers_upgarde_info.ltx",
            self.config_dir()
        ));
        let upgr_ini = self.open_config(if cs_upgrade_rules {
            "misc/stalkers_upgarde_info.ltx"
        } else {
            "misc/stalkers_upgrade_info.ltx"
        });
        let mechanic = [specific.as_str(), profile.as_str(), obj_name.as_str()]
            .into_iter()
            .find(|s| !s.is_empty() && upgr_ini.section_exist(s))
            .unwrap_or(specific.as_str())
            .to_owned();

        let system = Rc::new(self.system_ini().borrow().clone());
        let mut manager = UpgradeManager::new(system);
        manager.clear_sky_rules = cs_upgrade_rules;
        let c_pre = CorePtr::new(self);
        let c_eff = CorePtr::new(self);
        let c_req = CorePtr::new(self);
        manager.host = UpgradeHost {
            precondition: Some(Box::new(move |functor, param, section| {
                let Some(core) = c_pre.upgrade() else {
                    return 0;
                };
                call_upgrade_lua(
                    &core,
                    functor,
                    &[Arg::Text(param), Arg::Text(section)],
                    // SAFETY: `l` has the functor return on top.
                    |l| unsafe { f64_to_i32(lua_tonumber(l, -1)) },
                )
                .unwrap_or(0)
            })),
            effect: Some(Box::new(move |functor, param, section, loading| {
                let Some(core) = c_eff.upgrade() else {
                    return;
                };
                let _ = call_upgrade_lua(
                    &core,
                    functor,
                    &[
                        Arg::Text(param),
                        Arg::Text(section),
                        Arg::Number(if loading { 1.0 } else { 0.0 }),
                    ],
                    |_| (),
                );
            })),
            prerequisites: Some(Box::new(move |functor, param, section| {
                let Some(core) = c_req.upgrade() else {
                    return String::new();
                };
                call_upgrade_lua(
                    &core,
                    functor,
                    &[Arg::Text(param), Arg::Text(section)],
                    lua_top_string,
                )
                .unwrap_or_default()
            })),
        };

        let partner = Rc::new(MechanicThings {
            core: CorePtr::new(self),
            owner: partner_id,
            mechanic,
            name,
            community,
            icon,
            manager: RefCell::new(manager),
        });
        partner.prepare_victim(self);
        *self.ui_state.upgrade.borrow_mut() = Some(partner.clone());
        if self.is_game_ui_active() {
            let game = self.game_ui();
            let core = CorePtr::new(self);
            *game.on_upgrade_closed.borrow_mut() = Some(Rc::new(move || {
                let Some(core) = core.upgrade() else { return };
                core.ui_state.upgrade.borrow_mut().take();
                core.set_actor_menu_mode(0);
                if core.talk_active() {
                    core.talk_need_update_questions();
                }
            }));
            game.show_upgrade(Some(partner));
        }
        self.set_actor_menu_mode(3);
        true
    }

    pub fn stop_upgrade(&self) {
        if self.ui_state.upgrade.borrow().is_none() {
            return;
        }
        if self.has_game_ui() {
            let game = self.game_ui();
            if game.is_upgrade_shown() {
                game.show_inventory(false);
            }
            if let Some(menu) = game.get_actor_menu() {
                menu.set_upgrade(None);
            }
        }
        self.ui_state.upgrade.borrow_mut().take();
        self.set_actor_menu_mode(0);
    }

    /// Returns the active technician upgrade partner, if one is open.
    pub fn upgrade(&self) -> Option<Rc<dyn UpgradePartner>> {
        self.ui_state
            .upgrade
            .borrow()
            .clone()
            .map(|u| u as Rc<dyn UpgradePartner>)
    }

    /// Returns what the HUD says under the crosshair for an object
    /// (`CActor::shedule_Update`): the usable object's tip text first, then by what
    /// it is.
    pub fn use_tip_of(&self, id: u16) -> String {
        let Some(object) = self
            .alife()
            .and_then(|alife| alife.object(id))
            .filter(|_| id != ACTOR)
        else {
            return String::new();
        };
        let level = self.find_object(id);
        let level_tip = level
            .as_ref()
            .map(|level| level.borrow().tip_text.clone())
            .filter(|tip| !tip.is_empty());
        let o = object.borrow();
        if o.kind.is(Kind::InventoryBox) {
            return level_tip.unwrap_or_else(|| o.tip_text.clone());
        }
        if let Some(tip) = level_tip {
            return tip;
        }
        if !o.kind.is(Kind::Creature) {
            return String::new();
        }
        let person = o.kind.is_trader();
        if o.alive() {
            let talks = level.is_some_and(|level| level.borrow().talk_enabled);
            return if person && talks {
                "character_use".to_string()
            } else {
                String::new()
            };
        }
        if person {
            // A closed body's "dont_use" has no string.
            return if o.trader.dead_body_closed {
                String::new()
            } else {
                "dead_character_use".to_string()
            };
        }
        String::new()
    }

    /// Searches a body or a box, as the use key does (`CActor::ActorUse`,
    /// `CUIGameSP::StartCarBody`). Returns false if there's nothing to search.
    pub fn start_search(&self, partner_id: u16) -> bool {
        let Some(alife) = self.alife() else {
            return false;
        };
        let Some(object) = alife.object(partner_id).filter(|_| partner_id != ACTOR) else {
            return false;
        };
        if self.game_actor().is_none() {
            return false;
        }
        let (person, dead, is_box, closed, can_take) = {
            let o = object.borrow();
            let person = o.kind.is_trader();
            let is_box = o.kind.is(Kind::InventoryBox);
            (
                person,
                o.kind.is(Kind::Creature) && !o.alive(),
                is_box,
                if is_box {
                    o.closed
                } else {
                    person && o.trader.dead_body_closed
                },
                if is_box {
                    o.can_take
                } else {
                    !person || o.trader.dead_body_can_take
                },
            )
        };
        // A box, or someone dead, unless closed (`nonscript_usable` / `deadbody_closed_status`).
        if (!is_box && !dead) || closed {
            return false;
        }
        self.stop_search();
        let (name, community, icon) = if person {
            let (name, community, icon, _) = self.character_of(partner_id);
            // `CUIActorMenu::InitDeadBodySearchMode`: what a dead person knew, the actor
            // knows now (not a monster's).
            if let Some(known) = alife.known_infos(partner_id) {
                for info in known {
                    self.transfer_info_portion(ACTOR, &info, true);
                    alife.disable_info(partner_id, &info);
                }
            }
            (name, community, icon)
        } else {
            Default::default()
        };
        let things = Rc::new(HeldThings {
            core: CorePtr::new(self),
            owner: partner_id,
            can_take,
            person,
            name,
            community,
            icon,
            shown: RefCell::default(),
        });
        *self.ui_state.search.borrow_mut() = Some(things.clone());
        if self.is_game_ui_active() {
            let game = self.game_ui();
            let core = CorePtr::new(self);
            *game.on_search_closed.borrow_mut() = Some(Rc::new(move || {
                if let Some(core) = core.upgrade() {
                    core.ui_state.search.borrow_mut().take();
                    core.set_actor_menu_mode(0);
                }
            }));
            game.show_search(Some(things));
        }
        self.set_actor_menu_mode(4);
        true
    }

    pub fn stop_search(&self) {
        if self.ui_state.search.borrow().is_none() {
            return;
        }
        if self.has_game_ui() {
            let game = self.game_ui();
            if game.is_search_shown() {
                game.show_inventory(false);
            }
            if let Some(menu) = game.get_actor_menu() {
                menu.set_search(None);
            }
        }
        self.ui_state.search.borrow_mut().take();
        self.set_actor_menu_mode(0);
    }

    /// Returns what is being searched, if anything is.
    pub fn search(&self) -> Option<Rc<dyn SearchPartner>> {
        self.ui_state
            .search
            .borrow()
            .clone()
            .map(|s| s as Rc<dyn SearchPartner>)
    }

    /// Fires `callback.use_object(item, actor)` on the actor's `game_object` before
    /// an inventory consumable (`drug_anabiotic`, etc.) is eaten and released.
    pub fn notify_actor_used_player_item(&self, player_item_id: u32) {
        self.sync_actor_inventory();
        let server_id = self
            .actor_items
            .borrow()
            .server_of
            .get(&player_item_id)
            .copied();
        if let Some(sid) = server_id.filter(|&sid| sid != NO_OWNER) {
            self.notify_actor_used_server_item(sid);
        }
    }

    pub fn notify_actor_used_server_item(&self, server_id: u16) {
        let Some(actor_obj) = self.find_object(ACTOR) else {
            return;
        };
        let Some(item_obj) = self.carried_object(server_id) else {
            return;
        };
        let callback = self.script_callback_id("use_object");
        if callback < 0
            || !actor_obj
                .try_borrow()
                .is_ok_and(|o| o.has_callback(callback))
        {
            return;
        }
        self.object_callback(
            &actor_obj,
            callback,
            &[
                Arg::GameObject(Some(&item_obj)),
                Arg::GameObject(Some(&actor_obj)),
            ],
        );
    }

    /// Fires an object's `callback.use_object(object, actor)` when the player
    /// presses the use key on a scripted prop, door or bed (`CGameObject::use`).
    /// Returns `true` if the object had a `use_object` callback to run.
    pub fn use_object(&self, partner_id: u16) -> bool {
        if partner_id == ACTOR || partner_id == 0xFFFF {
            return false;
        }
        let (Some(object), actor) = (self.find_object(partner_id), self.find_object(ACTOR)) else {
            return false;
        };
        let callback = self.script_callback_id("use_object");
        if callback < 0 || !object.try_borrow().is_ok_and(|o| o.has_callback(callback)) {
            return false;
        }
        self.object_callback(
            &object,
            callback,
            &[
                Arg::GameObject(Some(&object)),
                Arg::GameObject(actor.as_ref()),
            ],
        );
        true
    }

    /// Online non-creature objects on the level that can be searched or used
    /// (`InventoryBox` stashes, and props with a `use_object` callback or use
    /// tip), with their positions in X-Ray metres.
    pub fn usable_level_objects(&self) -> Vec<(u16, [f32; 3])> {
        let Some(alife) = self.alife() else {
            return Vec::new();
        };
        let use_cb = self.script_callback_id("use_object");
        let Ok(objects) = self.objects.try_borrow() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (&id, level_obj) in objects.iter() {
            if id == ACTOR {
                continue;
            }
            let Some(server_obj) = alife.object(id) else {
                continue;
            };
            let Ok(so) = server_obj.try_borrow() else {
                continue;
            };
            if so.kind.is(Kind::Creature) || so.parent_id != NO_OWNER {
                continue;
            }
            let is_box = so.kind.is(Kind::InventoryBox) && !so.closed;
            let Ok(lo) = level_obj.try_borrow() else {
                continue;
            };
            let scripted = !lo.tip_text.is_empty() || (use_cb >= 0 && lo.has_callback(use_cb));
            if is_box || scripted {
                let p = lo.position();
                out.push((id, [p.x, p.y, p.z]));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use crate::engine::tests::engine;
    use crate::game_object::ObjectSpawn;
    use crate::state::Value;
    use noolith_data::game::actor::Actor;
    use noolith_data::game::items::ItemCatalogue;
    use std::cell::RefCell;
    use std::rc::Rc;

    const SYSTEM: &str = "[actor]\nclass = O_ACTOR\n[stalker]\nclass = AI_STL_S\n\
        [item]\ninv_grid_x = 1\ninv_grid_y = 1\ninv_weight = 0.5\ncost = 100\n\
        [medkit]:item\nclass = II_MEDKI\neat_health = 0.5\n\
        [bread]:item\nclass = II_FOOD\neat_health = 0.1\n\
        [ammo_9x18]:item\nclass = AMMO\nbox_size = 20\n\
        [wpn_pm]:item\nclass = WP_PM\nslot = 1\nammo_mag_size = 8\nammo_class = ammo_9x18\n";
    // A person's class is the scripts' own, as in the games: `AI_STL_S` isn't an
    // engine class.
    const GLOBALS: &str = "callback = { on_item_take = 5, on_item_drop = 6 } function start_game_callback() end
        class 'se_stalker' (cse_alife_human_stalker) function se_stalker:__init(section) super(section) end
        function make(section, owner) return alife():create(section, vector():set(1, 2, 3), 0, 0, owner).id end";

    /// Makes the actor (0) and two people (1 and 2) on the level.
    fn game() -> (crate::Engine, Rc<RefCell<Vec<String>>>) {
        let (mut engine, log) = engine(&[
            ("configs/system.ltx", SYSTEM),
            ("configs/alife.ltx", "[alife]\n"),
            (
                "configs/script.ltx",
                "[common]\nclass_registrators = registrator.register\n",
            ),
            ("scripts/_g.script", GLOBALS),
            (
                "scripts/registrator.script",
                "function register(factory) factory:register('vector', '_G.se_stalker', 'AI_STL_S', 'script_stalker') end",
            ),
        ]);
        engine.start();
        assert_eq!(engine.start_game(), Ok(()), "{:?}", log.borrow());
        let made = engine.lua().run_str("local a, b = alife():create('stalker', vector():set(3, 0, 4), 0, 0), alife():create('stalker', vector():set(5, 0, 6), 0, 0) return a and a.id, b and b.id").unwrap();
        assert_eq!(
            made,
            vec![Value::Number(1.0), Value::Number(2.0)],
            "{:?}",
            log.borrow()
        );
        for (id, name, section) in [
            (0, "actor", "actor"),
            (1, "wolf", "stalker"),
            (2, "fox", "stalker"),
        ] {
            engine
                .spawn_object(ObjectSpawn {
                    id,
                    name: name.into(),
                    section: section.into(),
                    ..ObjectSpawn::default()
                })
                .unwrap();
        }
        (engine, log)
    }

    fn run(engine: &mut crate::Engine, code: &str) -> Vec<Value> {
        engine.lua().run_str(&format!("local actor, wolf, fox = level.object_by_id(0), level.object_by_id(1), level.object_by_id(2) {code}")).unwrap()
    }

    fn n(value: f64) -> Value {
        Value::Number(value)
    }

    fn text(value: &str) -> Value {
        Value::Str(value.to_string())
    }

    #[test]
    fn what_someone_carries_is_their_item_objects() {
        let (mut engine, log) = game();
        let seen = run(
            &mut engine,
            "first, loaf, second = make('medkit', 1), make('bread', 1), make('medkit', 1)
             return wolf:object_count(), wolf:object('medkit'):id() == first, wolf:object(1):section(), wolf:object(2):id() == second, wolf:object(3), wolf:object(-1),
                 wolf:object('nothing'), wolf:object(nil), wolf:object('bread'):parent():id(), fox:object_count(), wolf:parent()",
        );
        assert_eq!(
            seen,
            vec![
                n(3.0),
                Value::Bool(true),
                text("bread"),
                Value::Bool(true),
                Value::Nil,
                Value::Nil,
                Value::Nil,
                Value::Nil,
                n(1.0),
                n(0.0),
                Value::Nil
            ]
        );
        // Each item goes to a function until one says stop. A function that fails ends
        // it, and is told.
        let seen = run(
            &mut engine,
            "local all, some, with = {}, {}, nil
             wolf:inventory_for_each(function(item) all[#all + 1] = item:section() end)
             wolf:iterate_inventory(function(object, item) with = object some[#some + 1] = item:section() return item:section() == 'bread' end, 'given')
             wolf:iterate_inventory(function(object, item) error('lost count') end, nil)
             return table.concat(all, ' '), table.concat(some, ' '), with",
        );
        assert_eq!(
            seen,
            vec![
                text("medkit bread medkit"),
                text("medkit bread"),
                text("given")
            ]
        );
        assert!(
            log.borrow()
                .iter()
                .any(|line| line.contains("iterate_inventory of wolf:")
                    && line.contains("lost count")),
            "{:?}",
            log.borrow()
        );
        // An item changes hands, is dropped where its owner stands, and is eaten.
        let seen = run(
            &mut engine,
            "wolf:transfer_item(wolf:object('bread'), fox)
             local bread = fox:object('bread')
             wolf:drop_item(wolf:object(0))
             local dropped = level.object_by_id(first)
             wolf:drop_item_and_teleport(wolf:object(0), vector():set(7, 8, 9))
             local counts = { wolf:object_count(), fox:object_count(), bread:parent():id() }
             fox:eat(bread)
             return counts[1], counts[2], counts[3], dropped:parent(), alife():object(first).parent_id, alife():object(first).position.x,
                 alife():object(second).position.z, fox:object_count(), alife():object(loaf)",
        );
        assert_eq!(
            seen,
            vec![
                n(0.0),
                n(1.0),
                n(2.0),
                Value::Nil,
                n(65535.0),
                n(3.0),
                n(9.0),
                n(0.0),
                Value::Nil
            ]
        );
        // What isn't an item, or isn't there, is told and left.
        run(
            &mut engine,
            "wolf:transfer_item(nil, fox) wolf:transfer_item(fox, wolf) wolf:drop_item(fox)",
        );
        for told in [
            "cannot transfer NULL item",
            "Cannot transfer not CInventoryItem item",
            "CScriptGameObject::DropItem non inventory object !!!",
        ] {
            assert!(
                log.borrow().iter().any(|line| line.contains(told)),
                "{told}: {:?}",
                log.borrow()
            );
        }
    }

    #[test]
    fn an_items_condition_its_marks_and_the_money() {
        let (mut engine, log) = game();
        let seen = run(
            &mut engine,
            "local item = level.object_by_id(make('medkit', 1)) or wolf:object(0)
             local before = item:condition()
             item:set_condition(0.25)
             local set = item:condition()
             item:set_condition(7)
             wolf:mark_item_dropped(item)
             item:enable_attachable_item(true)
             local marks = { wolf:marked_dropped(item), wolf:marked_dropped(fox), wolf:marked_dropped(nil), item:attachable_item_enabled(), fox:attachable_item_enabled() }
             item:enable_attachable_item(false)
             wolf:activate_slot(3)
             return before, set, item:condition(), wolf:condition(), marks[1], marks[2], marks[3], marks[4], marks[5], item:attachable_item_enabled(), wolf:active_slot(), fox:active_slot()",
        );
        assert_eq!(
            seen,
            vec![
                n(1.0),
                n(0.25),
                n(1.0),
                n(1.0),
                Value::Bool(true),
                Value::Bool(false),
                Value::Bool(false),
                Value::Bool(true),
                Value::Bool(false),
                Value::Bool(false),
                n(3.0),
                n(4294967295.0)
            ]
        );
        // Money goes from one to the other: never more than there is, and only between
        // those who have any.
        let seen = run(
            &mut engine,
            "wolf:give_money(500) wolf:transfer_money(200, fox) fox:transfer_money(900, wolf) wolf:transfer_money(1, nil) return wolf:money(), fox:money()",
        );
        assert_eq!(seen, vec![n(300.0), n(200.0)]);
        for told in [
            "Character does not have enought money: fox",
            "cannot transfer money for NULL object",
        ] {
            assert!(
                log.borrow().iter().any(|line| line.contains(told)),
                "{told}: {:?}",
                log.borrow()
            );
        }
    }

    #[test]
    fn the_players_inventory_and_the_actors_items_are_one_set() {
        let (mut engine, _) = game();
        let catalogue = Rc::new(ItemCatalogue::new(Some(Rc::new(
            engine.system_ini().borrow().clone(),
        ))));
        let player = Rc::new(RefCell::new(Actor::default()));
        player.borrow_mut().inventory.set_catalogue(Some(catalogue));
        player.borrow_mut().money = 1000;
        let pistol = player.borrow_mut().inventory.add("wpn_pm", true).unwrap();
        pistol.borrow_mut().ammo = 6;
        pistol.borrow_mut().condition = 0.5;
        player.borrow_mut().inventory.add("medkit", true).unwrap();
        engine.set_game_actor(Some(player.clone()));
        run(
            &mut engine,
            "taken, dropped = {}, {} actor:set_callback(callback.on_item_take, function(item) taken[#taken + 1] = item:section() end) actor:set_callback(callback.on_item_drop, function(item) dropped[#dropped + 1] = item:section() end)",
        );

        // What the player has becomes the actor's item objects, with their wear and
        // rounds.
        let seen = run(
            &mut engine,
            "local gun = actor:object('wpn_pm')
             pistol = gun:id()
             return actor:object_count(), table.concat(taken, ' '), gun:condition(), gun:parent():id(),
                 actor:item_in_slot(2):id() == gun:id(), actor:item_in_slot(3), actor:active_slot(), actor:active_item(), wolf:item_in_slot(2), wolf:active_item()",
        );
        assert_eq!(
            seen,
            vec![
                n(2.0),
                text("wpn_pm medkit"),
                n(0.5),
                n(0.0),
                Value::Bool(true),
                Value::Nil,
                n(0.0),
                Value::Nil,
                Value::Nil,
                Value::Nil
            ]
        );
        let Value::Number(gun) = run(&mut engine, "return pistol")[0] else {
            panic!("the pistol's object")
        };
        assert_eq!(
            engine
                .alife()
                .unwrap()
                .object(gun as u16)
                .unwrap()
                .borrow()
                .ammo_elapsed,
            6
        );
        // The slot in the hands: one with something in it, or else none.
        let seen = run(
            &mut engine,
            "actor:activate_slot(2) local held = { actor:active_slot(), actor:active_item():section() } actor:activate_slot(5) return held[1], held[2], actor:active_slot()",
        );
        assert_eq!(seen, vec![n(2.0), text("wpn_pm"), n(0.0)]);

        // What the scripts give the actor the player has, and what they take away the
        // player loses.
        let seen = run(
            &mut engine,
            "taken = {} local loaf = make('bread', 0) local got = actor:object('bread'):id() == loaf
             actor:transfer_item(actor:object('medkit'), wolf)
             return got, table.concat(taken, ' '), table.concat(dropped, ' '), actor:object_count(), wolf:object('medkit') ~= nil",
        );
        assert_eq!(
            seen,
            vec![
                Value::Bool(true),
                text("bread"),
                text("medkit"),
                n(2.0),
                Value::Bool(true)
            ]
        );
        assert!(
            player.borrow().inventory.find_section("bread").is_some()
                && player.borrow().inventory.find_section("medkit").is_none()
        );
        // Eating is the player's: the bread is gone from both, and it did them good.
        player.borrow_mut().condition.health = 0.5;
        let seen = run(
            &mut engine,
            "local loaf = actor:object('bread') local id = loaf:id() actor:eat(loaf) return actor:object('bread'), alife():object(id), actor:object_count()",
        );
        assert_eq!(seen, vec![Value::Nil, Value::Nil, n(1.0)]);
        assert!(
            player.borrow().inventory.find_section("bread").is_none()
                && player.borrow().condition.health > 0.5
        );
        // Rounds fired and wear accrued on the player's side reach the server object.
        {
            let mut p = pistol.borrow_mut();
            p.ammo = 3;
            p.condition = 0.25;
            p.addons = 5;
        }
        engine.core().sync_actor_inventory();
        {
            let server = engine.alife().unwrap().object(gun as u16).unwrap();
            let o = server.borrow();
            assert_eq!((o.ammo_elapsed, o.condition, o.addon_flags), (3, 0.25, 5));
        }
        // What the player loses on their own side, the actor's object goes with.
        player.borrow_mut().inventory.remove(&pistol);
        engine.core().sync_actor_inventory();
        let seen = run(
            &mut engine,
            "return alife():object(pistol), actor:object_count()",
        );
        assert_eq!(seen, vec![Value::Nil, n(0.0)]);
        // The actor's money is the player's.
        run(
            &mut engine,
            "actor:transfer_money(400, wolf) wolf:transfer_money(50, actor)",
        );
        assert_eq!(player.borrow().money, 650);
        assert_eq!(run(&mut engine, "return wolf:money()"), vec![n(350.0)]);
    }
}
