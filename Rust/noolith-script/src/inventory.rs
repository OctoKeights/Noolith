//! People's inventories for the scripts (the port of `ScriptInventory.cpp`; OpenXRay xrGame:
//! script_game_object_inventory_owner.cpp, CInventoryOwner, the GE_TRADE and GE_OWNERSHIP
//! events): what someone carries is the simulation's item objects held by them (their
//! children), each a level object for the scripts when one asks for it. The player's own
//! inventory (`noolith_data::game::actor`) and the actor's children are kept as one set, so
//! what the scripts give or take the player has or loses, and the other way round.
//!
//! The search and trade windows over these (the C++ file's HeldThings and TraderThings) come
//! with the game's UI.

use crate::alife::Arg;
use crate::engine::{Core, LogLevel};
use crate::engine_class::ClassBuilder;
use crate::exports::{quiet, QUIET};
use crate::exports_objects::{this, ObjectHandle};
use crate::exports_planner::core;
use crate::ffi::*;
use crate::game_object::{ObjectRef, ObjectSpawn};
use crate::math::Fvector;
use crate::server_objects::Kind;
use crate::state::{Stack, Value};
use noolith_data::cpp::{f64_to_int, f64_to_u32};
use noolith_data::text::clamp_f32;
use noolith_data::game::actor::ItemRef;
use noolith_data::game::items::{NO_SLOT, SLOT_COUNT};
use std::collections::{BTreeMap, BTreeSet};

const ACTOR: u16 = 0;
const NO_OWNER: u16 = 0xFFFF;

/// The player's items and the actor's item objects, paired.
#[derive(Default)]
pub struct ActorItems {
    /// the player's item -> the simulation's object
    server_of: BTreeMap<u32, u16>,
    /// and back
    item_of: BTreeMap<u16, u32>,
    /// the actor's objects the player's inventory can't hold (no such item section)
    unknown: BTreeSet<u16>,
    syncing: bool,
    /// Marks the scripts put on items: to be dropped by hand (mark_item_dropped), shown in the
    /// hands or on the body (enable_attachable_item: a guitar, a harmonica).
    marked_dropped: BTreeSet<u16>,
    attached: BTreeSet<u16>,
}

impl Core {
    /// The level object of an item someone carries, made when first asked for (X-Ray's are
    /// there while their owner is online); none if the simulation has no such object.
    pub fn carried_object(&self, id: u16) -> Option<ObjectRef> {
        if let Some(existing) = self.find_object(id) {
            return Some(existing);
        }
        let item = self.alife()?.object(id)?;
        let spawn = {
            let i = item.borrow();
            ObjectSpawn { id, name: i.name_replace.clone(), section: i.section_name.clone(), clsid: i.script_clsid, position: [i.position.x, i.position.y, i.position.z], ..ObjectSpawn::default() }
        };
        self.spawn_object(spawn)
    }

    fn fire_item_callback(&self, name: &str, item: u16) {
        let Some(actor) = self.find_object(ACTOR) else { return };
        let callback = self.script_callback_id(name);
        if callback < 0 || !actor.borrow().has_callback(callback) {
            return;
        }
        if let Some(item) = self.carried_object(item) {
            self.object_callback(&actor, callback, &[Arg::GameObject(Some(&item))]);
        }
    }

    /// The items someone carries, in the order they came.
    pub fn carried_items(&self, owner: u16) -> Vec<u16> {
        if owner == ACTOR {
            self.sync_actor_inventory();
        }
        let Some(alife) = self.alife() else { return Vec::new() };
        let Some(holder) = alife.object(owner) else { return Vec::new() };
        let children = holder.borrow().children.clone();
        children.into_iter().filter(|id| alife.object(*id).is_some_and(|item| item.borrow().kind.is(Kind::Item))).collect()
    }

    /// The player's item an object of the actor's stands for; none for anyone else's.
    fn player_item(&self, item: u16) -> Option<ItemRef> {
        let player = self.game_actor()?;
        let id = *self.actor_items.borrow().item_of.get(&item)?;
        let found = player.borrow().inventory.find(id);
        found
    }

    fn player_item_object(&self, item: Option<ItemRef>) -> Option<ObjectRef> {
        let id = item?.borrow().id;
        let object = *self.actor_items.borrow().server_of.get(&id)?;
        self.carried_object(object)
    }

    /// The player's inventory and the actor's item objects made to agree: what the player has
    /// that the simulation doesn't know becomes an object, what either lost the other loses,
    /// what the scripts gave the actor the player gets. Then the actor's item callbacks.
    pub fn sync_actor_inventory(&self) {
        let (Some(simulator), Some(player)) = (self.alife(), self.game_actor()) else { return };
        let Some(actor) = simulator.object(ACTOR) else { return };
        if self.actor_items.borrow().syncing {
            return;
        }
        self.actor_items.borrow_mut().syncing = true;
        let (mut taken, mut lost) = (Vec::new(), Vec::new());

        // What the player has that the simulation doesn't know yet (the new game's supplies,
        // something picked up).
        let all = player.borrow().inventory.all();
        for item in all {
            let (item_id, section, condition, rounds) = {
                let i = item.borrow();
                (i.id, i.section.clone(), i.condition, i.ammo)
            };
            if self.actor_items.borrow().server_of.contains_key(&item_id) {
                continue;
            }
            let (position, level_vertex, game_vertex) = {
                let a = actor.borrow();
                (a.position, a.level_vertex_id, a.game_vertex_id)
            };
            let Some(object) = simulator.spawn_item(self, &section, position, level_vertex, game_vertex, ACTOR, true) else {
                self.actor_items.borrow_mut().server_of.insert(item_id, NO_OWNER); // no object for it: not asked again
                continue;
            };
            let object_id = {
                let mut o = object.borrow_mut();
                if o.kind.is(Kind::Item) {
                    o.condition = condition;
                }
                if o.kind.is(Kind::Weapon) {
                    o.ammo_elapsed = rounds.max(0) as u16;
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

        // Pairs one side of which is gone.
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
            let held = object.as_ref().is_some_and(|object| object.borrow().parent_id == ACTOR);
            if item.is_some() && held {
                continue;
            }
            if let Some(item) = &item {
                // The scripts took it away: released it, or gave it to someone (who has it now).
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
            let Some(object) = simulator.object(id).filter(|object| object.borrow().kind.is(Kind::Item)) else { continue };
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
                if o.kind.is(Kind::Weapon) {
                    i.ammo = i32::from(o.ammo_elapsed);
                    i.addons = o.addon_flags;
                }
                if o.kind.is(Kind::Ammo) && o.ammo_left > 0 {
                    i.ammo = i32::from(o.ammo_left);
                }
                i.id
            };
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

        // The actor's item callbacks (CActor's on_item_take and on_item_drop), once the two agree.
        for id in taken {
            self.fire_item_callback("on_item_take", id);
        }
        for id in lost {
            self.fire_item_callback("on_item_drop", id);
        }
    }

    /// Someone goes offline: the level objects of what they carry go with them.
    pub fn destroy_item_objects_of(&self, owner: u16) {
        let Some(holder) = self.alife().and_then(|alife| alife.object(owner)) else { return };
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

/// The function at `function` called with `arguments` values pushed by `push_arguments`; its
/// one result is left on the stack above `top`. The error is the Lua error with its traceback.
unsafe fn call_function(l: *mut lua_State, function: i32, arguments: i32, push_arguments: &dyn Fn()) -> Result<(), String> {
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

/// iterate_inventory(function, object): function(object, item) for each item until one returns
/// true.
fn iterate_inventory(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let (id, name) = (id_of(&this)?, this.borrow().desc.name.clone());
    let l = stack.l;
    for item in core.carried_items(id) {
        let Some(item) = core.carried_object(item) else { continue };
        unsafe {
            let top = lua_gettop(l);
            let called = call_function(l, 2, 2, &|| {
                lua_pushvalue(l, 3);
                core.push_game_object(&item);
            });
            if let Err(error) = called {
                core.log(LogLevel::Error, &format!("iterate_inventory of {name}: {error}"));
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

/// inventory_for_each(function): function(item) for each item.
fn inventory_for_each(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let (id, name) = (id_of(&this)?, this.borrow().desc.name.clone());
    let l = stack.l;
    for item in core.carried_items(id) {
        let Some(item) = core.carried_object(item) else { continue };
        unsafe {
            let top = lua_gettop(l);
            let called = call_function(l, 2, 1, &|| core.push_game_object(&item));
            lua_settop(l, top);
            if let Err(error) = called {
                core.log(LogLevel::Error, &format!("inventory_for_each of {name}: {error}"));
                return Ok(0);
            }
        }
    }
    Ok(0)
}

/// object(section): the first item of that section; object(index): the item at that place.
fn carried(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let id = id_of(&this)?;
    let found = match stack.value(2) {
        Value::Number(index) => {
            let (index, items) = (f64_to_int(index), core.carried_items(id));
            if index >= 0 { items.get(index as usize).copied() } else { None }
        }
        Value::Str(section) => {
            let Some(alife) = core.alife() else { return push(stack, None) };
            core.carried_items(id).into_iter().find(|item| alife.object(*item).is_some_and(|object| object.borrow().section_name == section))
        }
        Value::Nil => None,
        _ => return Err(QUIET.to_string()),
    };
    let object = found.and_then(|item| core.carried_object(item));
    push(stack, object)
}

/// transfer_item(item, who): it leaves whoever holds it and is who's from then on.
fn transfer_item(stack: &mut Stack) -> Result<i32, String> {
    let core = core(stack)?;
    this(stack)?;
    let (Some(item), Some(who)) = (object_at(stack, 2), object_at(stack, 3)) else {
        core.log(LogLevel::Error, "cannot transfer NULL item");
        return Ok(0);
    };
    let object = core.alife().and_then(|alife| alife.object(item.borrow().desc.id).map(|object| (alife, object)));
    let Some((alife, object)) = object.filter(|(_, object)| object.borrow().kind.is(Kind::Item)) else {
        core.log(LogLevel::Error, "Cannot transfer not CInventoryItem item");
        return Ok(0);
    };
    core.sync_actor_inventory();
    alife.move_item(&object, id_of(&who)?);
    core.sync_actor_inventory();
    Ok(0)
}

/// The item object an item of the level is, if it is one; else the log is told.
fn item_to_drop(core: &Core, item: Option<&ObjectRef>) -> Option<(std::rc::Rc<crate::alife::ALife>, crate::server_objects::ServerRef)> {
    let found = core.alife().and_then(|alife| alife.object(item?.borrow().desc.id).map(|object| (alife, object))).filter(|(_, object)| object.borrow().kind.is(Kind::Item));
    if found.is_none() {
        core.log(LogLevel::Error, "CScriptGameObject::DropItem non inventory object !!!");
    }
    found
}

/// drop_item(item): it leaves the inventory and lies where its owner stands.
fn drop_item(stack: &mut Stack) -> Result<i32, String> {
    let core = core(stack)?;
    this(stack)?;
    let Some((alife, object)) = item_to_drop(core, object_at(stack, 2).as_ref()) else { return Ok(0) };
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
    let object = core.alife().zip(item).and_then(|(alife, item)| alife.object(item.borrow().desc.id));
    if let Some(object) = object.filter(|object| object.borrow().parent_id == NO_OWNER) {
        object.borrow_mut().position = position;
    }
    Ok(0)
}

/// Whose money it is: the player's own, or a person's or trader's in the simulation.
enum Wallet {
    Player(noolith_data::game::actor::ActorRef),
    Trader(crate::server_objects::ServerRef),
}

fn wallet(core: &Core, who: u16) -> Option<Wallet> {
    if who == ACTOR {
        if let Some(player) = core.game_actor() {
            return Some(Wallet::Player(player));
        }
    }
    core.alife()?.object(who).filter(|object| object.borrow().kind.is_trader()).map(Wallet::Trader)
}

/// transfer_money(amount, who): from the one it's called on to who.
fn transfer_money(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let amount = f64_to_int(stack.number_lenient(2));
    let Some(who) = object_at(stack, 3) else {
        core.log(LogLevel::Error, "cannot transfer money for NULL object");
        return Ok(0);
    };
    let (Some(from), Some(to)) = (wallet(core, id_of(&this)?), wallet(core, id_of(&who)?)) else {
        core.log(LogLevel::Error, "TransferMoney: the object is not an inventory owner");
        return Ok(0);
    };
    let has = match &from {
        Wallet::Player(player) => player.borrow().money,
        Wallet::Trader(trader) => trader.borrow().trader.money as i32,
    };
    if has.wrapping_sub(amount) < 0 {
        core.log(LogLevel::Error, &format!("Character does not have enought money: {}", this.borrow().desc.name));
        return Ok(0);
    }
    match &from {
        Wallet::Player(player) => {
            let mut p = player.borrow_mut();
            p.money = p.money.wrapping_sub(amount);
        }
        Wallet::Trader(trader) => trader.borrow_mut().trader.money = has.wrapping_sub(amount) as u32,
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

/// The player, if the object is the actor and the game has one.
fn player_of(core: &Core, object: &ObjectRef) -> Result<Option<noolith_data::game::actor::ActorRef>, String> {
    Ok(core.game_actor().filter(|_| object.try_borrow().is_ok_and(|o| o.desc.id == ACTOR)))
}

// item_in_slot, active_item, active_slot, activate_slot: the actor's, from the player's
// inventory. (People's slots and the weapon in their hands come with their combat.)
fn item_in_slot(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let Some(player) = player_of(core, &this)? else { return push(stack, None) };
    core.sync_actor_inventory();
    let item = player.borrow().inventory.item_from_slot(f64_to_int(stack.number_lenient(2)));
    let object = core.player_item_object(item);
    push(stack, object)
}

fn active_item(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let Some(player) = player_of(core, &this)? else { return push(stack, None) };
    core.sync_actor_inventory();
    let item = player.borrow().active_item();
    let object = core.player_item_object(item);
    push(stack, object)
}

fn active_slot(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let slot = match player_of(core, &this)? {
        // a person's, as their scripts set it
        None => this.try_borrow().map_err(q)?.person.active_slot,
        Some(player) => {
            let slot = player.borrow().active_slot;
            if slot != NO_SLOT { slot as u32 } else { 0xFFFF_FFFF } // NO_ACTIVE_SLOT
        }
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
            p.active_slot = if slot < SLOT_COUNT as u32 && p.inventory.item_from_slot(slot as i32).is_some() { slot as i32 } else { NO_SLOT };
        }
    }
    Ok(0)
}

// An item's owner (parent), its condition, and eating it.
fn parent(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let owner = core.alife().and_then(|alife| alife.object(this.borrow().desc.id)).map(|object| object.borrow().parent_id).filter(|owner| *owner != NO_OWNER);
    let object = owner.and_then(|owner| core.find_object(owner));
    push(stack, object)
}

fn condition(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let id = id_of(&this)?;
    let value = match core.player_item(id) {
        Some(carried) => carried.borrow().condition,
        None => core.alife().and_then(|alife| alife.object(id)).filter(|object| object.borrow().kind.is(Kind::Item)).map_or(1.0, |item| item.borrow().condition),
    };
    stack.push_number(f64::from(value));
    Ok(1)
}

fn set_condition(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let (id, value) = (id_of(&this)?, clamp_f32(stack.number_lenient(2) as f32, 0.0, 1.0));
    if let Some(item) = core.alife().and_then(|alife| alife.object(id)).filter(|object| object.borrow().kind.is(Kind::Item)) {
        item.borrow_mut().condition = value;
    }
    if let Some(carried) = core.player_item(id) {
        carried.borrow_mut().condition = value;
    }
    Ok(0)
}

fn eat(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let (Some(alife), Some(item)) = (core.alife(), object_at(stack, 2)) else { return Ok(0) };
    let (id, item) = (id_of(&this)?, id_of(&item)?);
    if id == ACTOR {
        core.sync_actor_inventory();
        if let (Some(player), Some(carried)) = (core.game_actor(), core.player_item(item)) {
            player.borrow_mut().use_item(Some(&carried));
        }
        core.sync_actor_inventory();
        return Ok(0);
    }
    // Someone else's is simply gone (its effect on them comes with their condition).
    if let Some(object) = alife.object(item).filter(|object| object.borrow().parent_id == id) {
        alife.release(core, &object);
    }
    Ok(0)
}

macro_rules! f {
    ($body:expr) => {
        |s: &mut Stack| -> Result<i32, String> {
            let body: fn(&mut Stack) -> Result<i32, String> = $body;
            quiet(body(s))
        }
    };
}

/// Adds the inventory's functions to `game_object` (`ExportInventory`).
pub(crate) fn add_inventory(class: ClassBuilder<'_, ObjectHandle>) -> ClassBuilder<'_, ObjectHandle> {
    class
        .function("iterate_inventory", f!(iterate_inventory))
        .function("inventory_for_each", f!(inventory_for_each))
        .function("object", f!(carried))
        .function("object_count", f!(|s| {
            let (core, this) = (core(s)?, this(s)?);
            let count = core.carried_items(id_of(&this)?).len();
            s.push_number(count as f64);
            Ok(1)
        }))
        .function("transfer_item", f!(transfer_item))
        .function("transfer_money", f!(transfer_money))
        .function("drop_item", f!(drop_item))
        .function("drop_item_and_teleport", f!(drop_item_and_teleport))
        .function("item_in_slot", f!(item_in_slot))
        .function("active_item", f!(active_item))
        .function("active_slot", f!(active_slot))
        .function("activate_slot", f!(activate_slot))
        .function("parent", f!(parent))
        .function("condition", f!(condition))
        .function("set_condition", f!(set_condition))
        .function("eat", f!(eat))
        // mark_item_dropped / marked_dropped (CInventoryItem's drop-by-hand flag), and an item's
        // enable_attachable_item / attachable_item_enabled (shown attached to its owner; drawing
        // it comes with the people's animations).
        .function("mark_item_dropped", f!(|s| {
            let core = core(s)?;
            this(s)?;
            if let Some(item) = object_at(s, 2) {
                let id = id_of(&item)?;
                core.actor_items.borrow_mut().marked_dropped.insert(id);
            }
            Ok(0)
        }))
        .function("marked_dropped", f!(|s| {
            let core = core(s)?;
            this(s)?;
            let marked = match object_at(s, 2) {
                Some(item) => core.actor_items.borrow().marked_dropped.contains(&id_of(&item)?),
                None => false,
            };
            boolean(s, marked)
        }))
        .function("enable_attachable_item", f!(|s| {
            let (core, this) = (core(s)?, this(s)?);
            let id = id_of(&this)?;
            if s.boolean(2) {
                core.actor_items.borrow_mut().attached.insert(id);
            } else {
                core.actor_items.borrow_mut().attached.remove(&id);
            }
            Ok(0)
        }))
        .function("attachable_item_enabled", f!(|s| {
            let (core, this) = (core(s)?, this(s)?);
            let enabled = core.actor_items.borrow().attached.contains(&id_of(&this)?);
            boolean(s, enabled)
        }))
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
    // (A person's class is the scripts' own, as in the games: AI_STL_S isn't an engine class.)
    const GLOBALS: &str = "callback = { on_item_take = 5, on_item_drop = 6 } function start_game_callback() end
        class 'se_stalker' (cse_alife_human_stalker) function se_stalker:__init(section) super(section) end
        function make(section, owner) return alife():create(section, vector():set(1, 2, 3), 0, 0, owner).id end";

    /// The actor (0) and two people (1 and 2) on the level.
    fn game() -> (crate::Engine, Rc<RefCell<Vec<String>>>) {
        let (mut engine, log) = engine(&[
            ("configs/system.ltx", SYSTEM),
            ("configs/alife.ltx", "[alife]\n"),
            ("configs/script.ltx", "[common]\nclass_registrators = registrator.register\n"),
            ("scripts/_g.script", GLOBALS),
            ("scripts/registrator.script", "function register(factory) factory:register('vector', '_G.se_stalker', 'AI_STL_S', 'script_stalker') end"),
        ]);
        engine.start();
        assert_eq!(engine.start_game(), Ok(()), "{:?}", log.borrow());
        let made = engine.lua().run_str("local a, b = alife():create('stalker', vector():set(3, 0, 4), 0, 0), alife():create('stalker', vector():set(5, 0, 6), 0, 0) return a and a.id, b and b.id").unwrap();
        assert_eq!(made, vec![Value::Number(1.0), Value::Number(2.0)], "{:?}", log.borrow());
        for (id, name, section) in [(0, "actor", "actor"), (1, "wolf", "stalker"), (2, "fox", "stalker")] {
            engine.spawn_object(ObjectSpawn { id, name: name.into(), section: section.into(), ..ObjectSpawn::default() }).unwrap();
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
        assert_eq!(seen, vec![n(3.0), Value::Bool(true), text("bread"), Value::Bool(true), Value::Nil, Value::Nil, Value::Nil, Value::Nil, n(1.0), n(0.0), Value::Nil]);
        // Each item to a function, until one says stop; a function that fails ends it and is told.
        let seen = run(
            &mut engine,
            "local all, some, with = {}, {}, nil
             wolf:inventory_for_each(function(item) all[#all + 1] = item:section() end)
             wolf:iterate_inventory(function(object, item) with = object some[#some + 1] = item:section() return item:section() == 'bread' end, 'given')
             wolf:iterate_inventory(function(object, item) error('lost count') end, nil)
             return table.concat(all, ' '), table.concat(some, ' '), with",
        );
        assert_eq!(seen, vec![text("medkit bread medkit"), text("medkit bread"), text("given")]);
        assert!(log.borrow().iter().any(|line| line.contains("iterate_inventory of wolf:") && line.contains("lost count")), "{:?}", log.borrow());
        // An item changes hands, is dropped where its owner stands, is eaten.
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
        assert_eq!(seen, vec![n(0.0), n(1.0), n(2.0), Value::Nil, n(65535.0), n(3.0), n(9.0), n(0.0), Value::Nil]);
        // What isn't an item, or isn't there, is told and left.
        run(&mut engine, "wolf:transfer_item(nil, fox) wolf:transfer_item(fox, wolf) wolf:drop_item(fox)");
        for told in ["cannot transfer NULL item", "Cannot transfer not CInventoryItem item", "CScriptGameObject::DropItem non inventory object !!!"] {
            assert!(log.borrow().iter().any(|line| line.contains(told)), "{told}: {:?}", log.borrow());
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
        assert_eq!(seen, vec![n(1.0), n(0.25), n(1.0), n(1.0), Value::Bool(true), Value::Bool(false), Value::Bool(false), Value::Bool(true), Value::Bool(false), Value::Bool(false), n(3.0), n(4294967295.0)]);
        // Money from one to the other; never more than there is; only between those who have any.
        let seen = run(&mut engine, "wolf:give_money(500) wolf:transfer_money(200, fox) fox:transfer_money(900, wolf) wolf:transfer_money(1, nil) return wolf:money(), fox:money()");
        assert_eq!(seen, vec![n(300.0), n(200.0)]);
        for told in ["Character does not have enought money: fox", "cannot transfer money for NULL object"] {
            assert!(log.borrow().iter().any(|line| line.contains(told)), "{told}: {:?}", log.borrow());
        }
    }

    #[test]
    fn the_players_inventory_and_the_actors_items_are_one_set() {
        let (mut engine, _) = game();
        let catalogue = Rc::new(ItemCatalogue::new(Some(Rc::new(engine.system_ini().borrow().clone()))));
        let player = Rc::new(RefCell::new(Actor::default()));
        player.borrow_mut().inventory.set_catalogue(Some(catalogue));
        player.borrow_mut().money = 1000;
        let pistol = player.borrow_mut().inventory.add("wpn_pm", true).unwrap();
        pistol.borrow_mut().ammo = 6;
        pistol.borrow_mut().condition = 0.5;
        player.borrow_mut().inventory.add("medkit", true).unwrap();
        engine.set_game_actor(Some(player.clone()));
        run(&mut engine, "taken, dropped = {}, {} actor:set_callback(callback.on_item_take, function(item) taken[#taken + 1] = item:section() end) actor:set_callback(callback.on_item_drop, function(item) dropped[#dropped + 1] = item:section() end)");

        // What the player has becomes the actor's item objects, with their wear and rounds.
        let seen = run(
            &mut engine,
            "local gun = actor:object('wpn_pm')
             pistol = gun:id()
             return actor:object_count(), table.concat(taken, ' '), gun:condition(), gun:parent():id(),
                 actor:item_in_slot(2):id() == gun:id(), actor:item_in_slot(3), actor:active_slot(), actor:active_item(), wolf:item_in_slot(2), wolf:active_item()",
        );
        assert_eq!(seen, vec![n(2.0), text("wpn_pm medkit"), n(0.5), n(0.0), Value::Bool(true), Value::Nil, n(4294967295.0), Value::Nil, Value::Nil, Value::Nil]);
        let Value::Number(gun) = run(&mut engine, "return pistol")[0] else { panic!("the pistol's object") };
        assert_eq!(engine.alife().unwrap().object(gun as u16).unwrap().borrow().ammo_elapsed, 6);
        // The slot in the hands: one with something in it, else none.
        let seen = run(&mut engine, "actor:activate_slot(2) local held = { actor:active_slot(), actor:active_item():section() } actor:activate_slot(5) return held[1], held[2], actor:active_slot()");
        assert_eq!(seen, vec![n(2.0), text("wpn_pm"), n(4294967295.0)]);

        // What the scripts give the actor the player has; what they take away the player loses.
        let seen = run(
            &mut engine,
            "taken = {} local loaf = make('bread', 0) local got = actor:object('bread'):id() == loaf
             actor:transfer_item(actor:object('medkit'), wolf)
             return got, table.concat(taken, ' '), table.concat(dropped, ' '), actor:object_count(), wolf:object('medkit') ~= nil",
        );
        assert_eq!(seen, vec![Value::Bool(true), text("bread"), text("medkit"), n(2.0), Value::Bool(true)]);
        assert!(player.borrow().inventory.find_section("bread").is_some() && player.borrow().inventory.find_section("medkit").is_none());
        // Eating is the player's: the bread is gone from both, and it did them good.
        player.borrow_mut().condition.health = 0.5;
        let seen = run(&mut engine, "local loaf = actor:object('bread') local id = loaf:id() actor:eat(loaf) return actor:object('bread'), alife():object(id), actor:object_count()");
        assert_eq!(seen, vec![Value::Nil, Value::Nil, n(1.0)]);
        assert!(player.borrow().inventory.find_section("bread").is_none() && player.borrow().condition.health > 0.5);
        // What the player loses on their own side, the actor's object goes with.
        player.borrow_mut().inventory.remove(&pistol);
        engine.core().sync_actor_inventory();
        let seen = run(&mut engine, "return alife():object(pistol), actor:object_count()");
        assert_eq!(seen, vec![Value::Nil, n(0.0)]);
        // The actor's money is the player's.
        run(&mut engine, "actor:transfer_money(400, wolf) wolf:transfer_money(50, actor)");
        assert_eq!(player.borrow().money, 650);
        assert_eq!(run(&mut engine, "return wolf:money()"), vec![n(350.0)]);
    }
}
