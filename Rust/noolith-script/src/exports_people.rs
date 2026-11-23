//! `game_object`'s functions for people and monsters, the port of
//! `ScriptPeople.cpp` (OpenXRay xrGame script_game_object*.cpp): their
//! condition, community and relations, the sound player's bookkeeping, space
//! restrictions, and what a person's scripts ask of its movement, sight,
//! animations and weapon. `add_people` adds them to `game_object`'s class
//! (`exports_objects` makes it).
//!
//! The movement, sight and animation functions keep what the scripts ask for,
//! and answer as if it were done (the states change at once). Walking the
//! paths, turning to look and playing the animations come with the movement and
//! animation managers.

use crate::alife::{Given, Wanted};
use crate::engine::{Core, SoundPlay};
use crate::engine_class::{ClassBuilder, ScriptClass};
use crate::exports::{QUIET, quiet};
use crate::exports_objects::{ObjectHandle, this, this_core};
use crate::ffi::*;
use crate::game_object::{GameObject, ObjectRef, PlayingSound, ScriptAnimation};
use crate::math::Fvector;
use crate::server_objects::{Kind, ServerRef, atoi};
use crate::state::{Lua, Stack, Value};
use noolith_data::cpp::{Mt19937, f64_to_i32, f64_to_u32};
use noolith_data::text::lower;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_int;
use std::rc::Rc;

/// What these exports keep in the engine between calls.
pub struct Kept {
    /// The sound collections by their names (X-Ray's sound collection storage).
    /// Every person adds the same.
    sound_collections: RefCell<BTreeMap<String, Rc<Vec<String>>>>,
    /// The .ogg files of each sound folder, lower-case, listed once.
    sound_folders: RefCell<BTreeMap<String, BTreeSet<String>>>,
    /// The sound player's random numbers.
    random: RefCell<Mt19937>,
}

impl Default for Kept {
    fn default() -> Kept {
        Kept {
            sound_collections: RefCell::default(),
            sound_folders: RefCell::default(),
            random: RefCell::new(Mt19937::new(0x50D)),
        }
    }
}

/// `CSightParams`: where it's asked to look, as `sight_params` gives it back.
#[derive(Clone, Default)]
pub struct SightParams {
    object: Option<ObjectRef>,
    vector: Fvector,
    sight_type: i32,
}

impl ScriptClass for SightParams {}

/// `MonsterHitInfo` (`CBaseMonster`'s hit memory): who hit it last, when and
/// from where.
#[derive(Clone, Default)]
pub struct MonsterHitInfo;

impl ScriptClass for MonsterHitInfo {}

fn int(stack: &Stack, index: i32) -> i32 {
    f64_to_i32(stack.number_lenient(index))
}

fn unsigned(stack: &Stack, index: i32) -> u32 {
    f64_to_u32(stack.number_lenient(index))
}

fn number(stack: &mut Stack, value: f64) -> Result<i32, String> {
    stack.push_number(value);
    Ok(1)
}

fn boolean(stack: &mut Stack, value: bool) -> Result<i32, String> {
    stack.push_bool(value);
    Ok(1)
}

fn text(stack: &mut Stack, value: &str) -> Result<i32, String> {
    stack.push(&Value::Str(value.to_string()));
    Ok(1)
}

fn nothing(_: &mut Stack) -> Result<i32, String> {
    Ok(0)
}

fn nil(stack: &mut Stack) -> Result<i32, String> {
    stack.push(&Value::Nil);
    Ok(1)
}

fn answers_false(stack: &mut Stack) -> Result<i32, String> {
    boolean(stack, false)
}

/// Returns the object given as an argument (none for nil or anything else).
fn object_arg(stack: &Stack, index: i32) -> Option<ObjectRef> {
    stack.with(index, |h: &ObjectHandle| h.0.clone()).ok()
}

fn read<R>(stack: &Stack, f: impl FnOnce(&GameObject) -> R) -> Result<R, String> {
    let object = this(stack)?;
    let object = object.try_borrow().map_err(|_| QUIET.to_string())?;
    Ok(f(&object))
}

fn write(stack: &Stack, f: impl FnOnce(&mut GameObject)) -> Result<i32, String> {
    let object = this(stack)?;
    let mut object = object.try_borrow_mut().map_err(|_| QUIET.to_string())?;
    f(&mut object);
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

/// A flag the scripts read with no argument and set with one.
macro_rules! flag {
    ($($field:ident).+) => {
        f!(|s| {
            if s.top() >= 2 {
                let value = s.boolean(2);
                return write(s, |o| o.$($field).+ = value);
            }
            let value = read(s, |o| o.$($field).+)?;
            boolean(s, value)
        })
    };
}

/// A number of the person's state, read and set.
macro_rules! state {
    (get $field:ident) => {
        f!(|s| {
            let value = read(s, |o| o.person.$field)?;
            number(s, f64::from(value))
        })
    };
    (set $field:ident) => {
        f!(|s| {
            let value = int(s, 2);
            write(s, |o| o.person.$field = value)
        })
    };
}

/// Returns the object's server object, if it is a class built on `kind`.
fn server_of(core: &Core, id: u16, kind: Kind) -> Option<ServerRef> {
    core.alife()?
        .object(id)
        .filter(|server| server.try_borrow().is_ok_and(|s| s.kind.is(kind)))
}

/// Returns the object's server object, if it has a trader's part (a person, a
/// trader or the actor).
fn trader_of(core: &Core, id: u16) -> Option<ServerRef> {
    core.alife()?
        .object(id)
        .filter(|server| server.try_borrow().is_ok_and(|s| s.kind.is_trader()))
}

fn clamp(value: f32, low: f32, high: f32) -> f32 {
    if value < low {
        low
    } else if high < value {
        high
    } else {
        value
    }
}

/// The condition properties (`CEntityAlive`'s `conditions()`). Reading gives
/// the value, and setting changes it by the value given (`ChangeHealth` and the
/// others), kept between 0 and 1. The actor's are the player's own, and a
/// person's or monster's health is its server object's.
#[derive(Clone, Copy)]
enum Condition {
    Health,
    PsyHealth,
    Power,
    Radiation,
    Bleeding,
    Morale,
}

fn q<T>(_: T) -> String {
    QUIET.to_string()
}

fn condition(stack: &mut Stack, which: Condition) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let id = object.try_borrow().map_err(q)?.desc.id;
    let player = core.game_actor().filter(|_| id == 0);
    let value = match (&player, which) {
        (_, Condition::Morale) => object.try_borrow().map_err(q)?.morale,
        (Some(player), Condition::Health) => player.try_borrow().map_err(q)?.condition.health,
        (Some(player), Condition::PsyHealth) => {
            player.try_borrow().map_err(q)?.condition.psy_health
        }
        (Some(player), Condition::Power) => player.try_borrow().map_err(q)?.condition.power,
        (Some(player), Condition::Radiation) => player.try_borrow().map_err(q)?.condition.radiation,
        (Some(player), Condition::Bleeding) => player.try_borrow().map_err(q)?.condition.bleeding,
        (None, Condition::Health) => server_of(core, id, Kind::Creature).map_or(1.0, |creature| {
            creature.try_borrow().map_or(1.0, |c| c.health.max(0.0))
        }),
        (None, Condition::PsyHealth) => object.try_borrow().map_err(q)?.psy_health,
        (None, Condition::Power) => object.try_borrow().map_err(q)?.power,
        (None, Condition::Radiation) => object.try_borrow().map_err(q)?.radiation,
        (None, Condition::Bleeding) => object.try_borrow().map_err(q)?.bleeding,
    };
    number(stack, f64::from(value))
}

fn change_condition(stack: &mut Stack, which: Condition) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let change = stack.number_lenient(2) as f32;
    let id = object.try_borrow().map_err(q)?.desc.id;
    let player = core.game_actor().filter(|_| id == 0);
    match (&player, which) {
        (_, Condition::Morale) => {
            let mut o = object.try_borrow_mut().map_err(q)?;
            o.morale = clamp(o.morale + change, 0.0, 1.0);
        }
        (Some(player), Condition::Health) => {
            let c = &mut player.try_borrow_mut().map_err(q)?.condition;
            c.health = clamp(c.health + change, 0.0, 1.0);
        }
        (Some(player), Condition::PsyHealth) => {
            let c = &mut player.try_borrow_mut().map_err(q)?.condition;
            c.psy_health = clamp(c.psy_health + change, 0.0, 1.0);
        }
        (Some(player), Condition::Power) => {
            let c = &mut player.try_borrow_mut().map_err(q)?.condition;
            c.power = clamp(c.power + change, 0.0, c.max_power);
        }
        (Some(player), Condition::Radiation) => {
            let c = &mut player.try_borrow_mut().map_err(q)?.condition;
            c.radiation = clamp(c.radiation + change, 0.0, 1.0);
        }
        // `CEntityCondition::ChangeBleeding` heals the wounds (a negative change). The
        // player's are its own.
        (Some(_), Condition::Bleeding) => {}
        (None, Condition::Health) => {
            if let Some(creature) = server_of(core, id, Kind::Creature)
                && let Ok(mut c) = creature.try_borrow_mut()
            {
                c.health = clamp(c.health.max(0.0) + change, 0.0, 1.0);
            }
        }
        (None, Condition::PsyHealth) => {
            let mut o = object.try_borrow_mut().map_err(q)?;
            o.psy_health = clamp(o.psy_health + change, 0.0, 1.0);
        }
        (None, Condition::Power) => {
            let mut o = object.try_borrow_mut().map_err(q)?;
            o.power = clamp(o.power + change, 0.0, 1.0);
        }
        (None, Condition::Radiation) => {
            let mut o = object.try_borrow_mut().map_err(q)?;
            o.radiation = clamp(o.radiation + change, 0.0, 1.0);
        }
        (None, Condition::Bleeding) => {
            let mut o = object.try_borrow_mut().map_err(q)?;
            o.bleeding = clamp(o.bleeding + change, 0.0, 1.0);
        }
    }
    Ok(0)
}

/// `relation` (`CEntityAlive::tfGetRelationType`; `ALife::ERelationType`:
/// friend 0, neutral 1 and enemy 2). People's are as
/// `RELATION_REGISTRY::GetRelationType` has them, from the general goodwill and
/// game_relations' attitude thresholds. A monster is an enemy to anyone else
/// (monster communities aren't ported), and a friend to one of its own kind.
fn relation(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let Some(who) = object_arg(stack, 2) else {
        return number(stack, -1.0);
    };
    let Some(alife) = core.alife() else {
        return number(stack, 1.0);
    };
    let (from_id, to_id) = (
        object.try_borrow().map_err(q)?.desc.id,
        who.try_borrow().map_err(q)?.desc.id,
    );
    let (from, to) = (alife.object(from_id), alife.object(to_id));
    let person = |server: &Option<ServerRef>| {
        server
            .as_ref()
            .is_some_and(|server| server.try_borrow().is_ok_and(|s| s.kind.is_trader()))
    };
    let relation = if person(&from) && person(&to) {
        let threshold = |line: &str, fallback: i32| {
            core.system_ini()
                .borrow()
                .read_string("game_relations", line)
                .map_or(fallback, atoi)
        };
        let neutral = threshold("attitude_neutal_threshold", -300); // sic, as X-Ray reads it
        let friendly = threshold("attitude_friend_threshold", 1000);
        let attitude = alife.general_goodwill(core, from_id, to_id);
        if attitude < neutral {
            2
        } else if attitude >= friendly {
            0
        } else {
            1
        }
    } else {
        match (&from, &to) {
            (Some(from), Some(to))
                if Rc::ptr_eq(from, to)
                    || from
                        .try_borrow()
                        .ok()
                        .zip(to.try_borrow().ok())
                        .is_some_and(|(a, b)| a.section_name == b.section_name) =>
            {
                0
            }
            _ => 2,
        }
    };
    number(stack, f64::from(relation))
}

/// The NPC sound player (`CSoundPlayer`): `sound_prefix` and `add_sound`. A
/// sound collection is the files `prefix.ogg` and `prefix0.ogg` to
/// `prefix<max_count - 1>.ogg` under `$game_sounds$`, after the player's own
/// prefix, for each of the comma-separated prefixes (`CSoundCollection`).
fn sound_collection(
    core: &Core,
    player_prefix: &str,
    prefixes: &str,
    max_count: u32,
) -> Rc<Vec<String>> {
    let key = format!("{player_prefix}|{prefixes}|{max_count}");
    if let Some(known) = core.people.sound_collections.borrow().get(&key) {
        return known.clone();
    }
    let root = format!("{}/sounds/", core.data_dir());
    // A collection asks for up to max_count + 1 names, and each voice makes its own
    // collections. So the .ogg files of each folder are listed once (lower-case
    // names) and looked up, rather than asking the disk for every name (thousands
    // of times when people come online).
    let exists = |name: &str| {
        let name = lower(&name.replace('\\', "/"));
        let (folder, file) = name
            .rsplit_once('/')
            .map_or(("", name.as_str()), |(folder, file)| (folder, file));
        let mut folders = core.people.sound_folders.borrow_mut();
        let names = folders.entry(folder.to_string()).or_insert_with(|| {
            core.host()
                .list_files(&format!("{root}{folder}"), "*.ogg")
                .iter()
                .map(|file| lower(file))
                .collect()
        });
        names.contains(&format!("{file}.ogg"))
    };
    let mut files = Vec::new();
    for item in prefixes
        .split(',')
        .map(|item| item.trim_matches([' ', '\t']))
        .filter(|item| !item.is_empty())
    {
        let name = format!("{player_prefix}{item}");
        if exists(&name) {
            files.push(name.clone());
        }
        for i in 0..max_count {
            if exists(&format!("{name}{i}")) {
                files.push(format!("{name}{i}"));
            }
        }
    }
    let files = Rc::new(files);
    core.people
        .sound_collections
        .borrow_mut()
        .insert(key, files.clone());
    files
}

/// `add_sound`: returns how many sounds the collection has, or 0 if the
/// internal type has one already.
fn add_sound(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let (prefix, max_count, internal_type) = (
        stack.string_lenient(2),
        unsigned(stack, 3),
        unsigned(stack, 7),
    );
    if object.borrow().sounds.contains_key(&internal_type) {
        return number(stack, 0.0);
    }
    let player_prefix = object.borrow().sound_prefix.clone();
    let collection = sound_collection(core, &player_prefix, &prefix, max_count);
    let count = collection.len();
    object.borrow_mut().sounds.insert(internal_type, collection);
    number(stack, count as f64)
}

/// `play_sound` (`CSoundPlayer::play`): a sound of the collection added under
/// the internal type (that id of it, or else one at random), said after a start
/// delay between the two times (ms). It counts as active until its length and a
/// stop delay have gone by. The sound is said where the head is (X-Ray plays it
/// on bip01_head), and stays there.
fn play_sound(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let internal_type = unsigned(stack, 2);
    let (max_start, min_start, max_stop, min_stop) = (
        unsigned(stack, 3),
        unsigned(stack, 4),
        unsigned(stack, 5),
        unsigned(stack, 6),
    );
    let id = if stack.top() >= 7 { int(stack, 7) } else { -1 };
    let Some(files) = object
        .borrow()
        .sounds
        .get(&internal_type)
        .filter(|files| !files.is_empty())
        .cloned()
    else {
        return Ok(0);
    };
    let between = |low: u32, high: u32| {
        if high > low {
            low + core.people.random.borrow_mut().next_u32() % (high - low)
        } else {
            high
        }
    };
    let index = if id >= 0 && (id as usize) < files.len() {
        id as usize
    } else {
        core.people.random.borrow_mut().next_u32() as usize % files.len()
    };
    let now = core.host().time_global();
    let start = between(min_start, max_start);
    let at = object.borrow().position();
    // About where the head is.
    let play = SoundPlay {
        name: files[index].clone(),
        positioned: true,
        position: [at.x, at.y + 1.7, at.z],
        delay: start as f32 / 1000.0,
        ..SoundPlay::default()
    };
    let handle = core.host().start_sound(&play);
    if handle == 0 {
        return Ok(0);
    }
    let start_time = now.wrapping_add(start);
    let stop_time = start_time
        .wrapping_add(core.host().sound_length(&play.name))
        .wrapping_add(between(min_stop, max_stop));
    object.borrow_mut().playing_sounds.push(PlayingSound {
        handle,
        stop_time,
        start_time,
    });
    Ok(0)
}

/// `active_sound_count([only_playing])`: the sounds it says that aren't over
/// yet. `only_playing` leaves out those still waiting for their start.
fn active_sound_count(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let only_playing = stack.top() >= 2 && stack.boolean(2);
    let now = core.host().time_global();
    let mut o = object.borrow_mut();
    o.playing_sounds.retain(|sound| now < sound.stop_time);
    let count = o
        .playing_sounds
        .iter()
        .filter(|sound| !only_playing || now >= sound.start_time)
        .count();
    drop(o);
    number(stack, count as f64)
}

/// The space restrictions (`CRestrictedObject`, `CSpaceRestrictionManager`):
/// names kept as X-Ray keeps them, comma-separated, each once. Nothing keeps
/// people to them yet, as they don't plan their own paths.
fn restriction_names(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in text
        .split(',')
        .map(|name| name.trim_matches([' ', '\t']))
        .filter(|name| !name.is_empty())
    {
        if !names.iter().any(|have| have == name) {
            names.push(name.to_string());
        }
    }
    names
}

fn change_restrictions(current: &mut String, change: &str, add: bool) {
    let mut names = restriction_names(current);
    for name in restriction_names(change) {
        let at = names.iter().position(|have| *have == name);
        match (add, at) {
            (true, None) => names.push(name),
            (false, Some(at)) => {
                names.remove(at);
            }
            _ => {}
        }
    }
    *current = names.join(",");
}

fn restrictions(stack: &mut Stack, add: bool) -> Result<i32, String> {
    let (out, inside) = (stack.string_lenient(2), stack.string_lenient(3));
    write(stack, |o| {
        change_restrictions(&mut o.out_restrictions, &out, add);
        change_restrictions(&mut o.in_restrictions, &inside, add);
    })
}

impl Core {
    /// Stops what it says.
    pub(crate) fn stop_sounds(&self, object: &GameObject) {
        for sound in &object.playing_sounds {
            self.host().stop_sound(sound.handle, false);
        }
    }

    /// Prepares a person or monster coming onto the level (`PreparePerson`): the
    /// restrictions its server object came with, and the voice of its specific
    /// character.
    pub(crate) fn prepare_person(&self, object: &ObjectRef) {
        let Some(alife) = self.alife() else { return };
        let id = object.borrow().desc.id;
        let Some(server) = alife.object(id) else {
            return;
        };
        // `CRestrictedObject`: the restrictions its server object came with.
        let (is_monster, out, inside, character) = {
            let s = server.borrow();
            (
                s.kind.is(Kind::Monster),
                s.out_space_restrictors.clone(),
                s.in_space_restrictors.clone(),
                if s.kind.is_trader() {
                    s.trader.specific_character.clone()
                } else {
                    String::new()
                },
            )
        };
        if is_monster {
            let mut o = object.borrow_mut();
            o.base_out_restrictions = restriction_names(&out).join(",");
            o.out_restrictions = o.base_out_restrictions.clone();
            o.base_in_restrictions = restriction_names(&inside).join(",");
            o.in_restrictions = o.base_in_restrictions.clone();
        }
        // `CAI_Stalker`'s sounds: the voice of its specific character (`snd_config`,
        // "characters_voice\human_01\stalker\"), which the sound themes' files follow.
        if !character.is_empty()
            && let Some(found) = alife.characters(self).find(&character)
        {
            object.borrow_mut().sound_prefix = found.sound_config.clone();
        }
    }
}

/// `spawn_ini`: the object's custom data as an `ini_file` (its server object's
/// `spawn_ini`).
fn spawn_ini(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let id = object.borrow().desc.id;
    let Some(server) = core.alife().and_then(|alife| alife.object(id)) else {
        return nil(stack);
    };
    match core
        .call_virtual(&server, "spawn_ini", &[], Wanted::Kept)
        .map_err(crate::exports_alife::script_error)?
    {
        // SAFETY: the state that called this function, and a reference kept in its
        // registry.
        Given::Kept(kept) => unsafe {
            lua_rawgeti(stack.l, LUA_REGISTRYINDEX, kept);
            luaL_unref(stack.l, LUA_REGISTRYINDEX, kept);
            Ok(1)
        },
        _ => nil(stack),
    }
}

fn goodwill(stack: &mut Stack, change: Option<bool>) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let id = object.borrow().desc.id;
    let alife = core.alife();
    match change {
        // `goodwill(who)`: this one's personal goodwill toward the other.
        None => {
            let value = match (&alife, object_arg(stack, 2)) {
                (Some(alife), Some(who)) => alife.goodwill(id, who.borrow().desc.id),
                _ => 0,
            };
            number(stack, f64::from(value))
        }
        // `set_goodwill(goodwill, who)` and `change_goodwill(delta, who)`.
        Some(relative) => {
            if let (Some(alife), Some(who)) = (&alife, object_arg(stack, 3)) {
                let (who, value) = (who.borrow().desc.id, int(stack, 2));
                alife.set_goodwill(
                    core,
                    id,
                    who,
                    if relative {
                        alife.goodwill(id, who).wrapping_add(value)
                    } else {
                        value
                    },
                );
            }
            Ok(0)
        }
    }
}

fn community_goodwill(stack: &mut Stack, change: Option<bool>) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let id = object.borrow().desc.id;
    let found = match (core.alife(), stack.value(2)) {
        (Some(alife), Value::Str(community)) => {
            let index = alife.with_communities(core, |table| table.index(&community));
            Some((alife, index))
        }
        _ => None,
    };
    match change {
        None => {
            let value = found.map_or(0, |(alife, index)| alife.community_goodwill(index, id));
            number(stack, f64::from(value))
        }
        Some(relative) => {
            if let Some((alife, index)) = found {
                let value = int(stack, 3);
                alife.set_community_goodwill(
                    core,
                    index,
                    id,
                    if relative {
                        alife.community_goodwill(index, id).wrapping_add(value)
                    } else {
                        value
                    },
                );
            }
            Ok(0)
        }
    }
}

/// `CEntity`'s team, squad and group (the server object's).
fn team_number(stack: &mut Stack, which: u8) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let id = object.borrow().desc.id;
    let value = server_of(core, id, Kind::Creature).map_or(0, |creature| {
        let c = creature.borrow();
        [c.team, c.squad, c.group][which as usize]
    });
    number(stack, f64::from(value))
}

/// Money (`CInventoryOwner::get_money`): the player's own for the actor, and a
/// person's from its server object. `give_money` adds to it.
fn money(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let id = object.borrow().desc.id;
    let value = match core.game_actor().filter(|_| id == 0) {
        Some(player) => player.borrow().money,
        None => trader_of(core, id).map_or(0, |trader| trader.borrow().trader.money as i32),
    };
    number(stack, f64::from(value))
}

fn give_money(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let (id, amount) = (object.borrow().desc.id, int(stack, 2));
    match core.game_actor().filter(|_| id == 0) {
        Some(player) => {
            let mut player = player.borrow_mut();
            player.money = player.money.wrapping_add(amount);
        }
        None => {
            if let Some(trader) = trader_of(core, id) {
                let mut t = trader.borrow_mut();
                t.trader.money = (t.trader.money as i32).wrapping_add(amount).max(0) as u32;
            }
        }
    }
    Ok(0)
}

/// The memory's objects (`memory_visible_objects`, `memory_sound_objects` and
/// `memory_hit_objects`). For loops over them find none, since nothing is seen,
/// heard or felt yet.
unsafe extern "C-unwind" fn no_more_memories(_: *mut lua_State) -> c_int {
    0
}

fn no_memories(stack: &mut Stack) -> Result<i32, String> {
    // SAFETY: the state that called this function, live while the function runs.
    unsafe { lua_pushcclosure(stack.l, no_more_memories, 0) };
    Ok(1)
}

fn level_graph_has(
    core: &Core,
    f: impl FnOnce(&noolith_data::ai_graph::LevelGraph) -> bool,
) -> bool {
    let level = core.level_name();
    !level.is_empty() && core.graphs().borrow_mut().level(&level).is_some_and(f)
}

/// `accessible` (`CRestrictedObject`): a position or level vertex on the level
/// graph. Nothing keeps people out of their restrictors yet, so any cell of the
/// graph is.
fn accessible(stack: &mut Stack) -> Result<i32, String> {
    let (core, _) = this_core(stack)?;
    let found = match stack.value(2) {
        Value::Number(_) => {
            let vertex = unsigned(stack, 2);
            level_graph_has(core, |graph| graph.valid_vertex_id(vertex))
        }
        _ => {
            let p = stack.get::<Fvector>(2).map_err(|_| QUIET.to_string())?;
            level_graph_has(core, |graph| {
                graph.valid_vertex_id(graph.vertex_id(&[p.x, p.y, p.z]))
            })
        }
    };
    boolean(stack, found)
}

/// `accessible_nearest`: the vertex nearest the position, and where it is
/// (`out_value`).
fn accessible_nearest(stack: &mut Stack) -> Result<i32, String> {
    let (core, _) = this_core(stack)?;
    let position = stack.get::<Fvector>(2).map_err(|_| QUIET.to_string())?;
    let level = core.level_name();
    let found = if level.is_empty() {
        None
    } else {
        core.graphs().borrow_mut().level(&level).map(|graph| {
            let vertex = graph.vertex_near(&[position.x, position.y, position.z]);
            let place = if graph.valid_vertex_id(vertex) {
                let p = graph.position(vertex);
                Fvector::new(p[0], p[1], p[2])
            } else {
                position
            };
            (vertex, place)
        })
    };
    let (vertex, place) = found.unwrap_or((0xFFFF_FFFF, position));
    stack.push_number(f64::from(vertex));
    stack.push_object(place)?;
    Ok(2)
}

/// `CSightManager`: where it's asked to look (`set_sight`'s forms).
fn set_sight(stack: &mut Stack) -> Result<i32, String> {
    let object = this(stack)?;
    let top = stack.top();
    if let Value::Number(_) = stack.value(2) {
        let sight_type = int(stack, 2);
        let vector = stack.get::<Fvector>(3).ok();
        let mut o = object.borrow_mut();
        match (stack.value(3), stack.value(4)) {
            // (type, torso, path).
            (Value::Bool(torso), _) => {
                o.person.sight_type = sight_type;
                o.person.sight_object = 0xFFFF;
                o.person.sight_torso = torso;
            }
            // (type, vector, torso).
            (_, Value::Bool(torso)) => {
                let Some(vector) = vector else {
                    return Err(QUIET.to_string());
                };
                o.person.sight_type = sight_type;
                o.person.sight_object = 0xFFFF;
                o.person.sight_vector = vector;
                o.person.sight_torso = torso;
            }
            // (type, vector or nil[, delay]).
            _ => {
                o.person.sight_type = sight_type;
                o.person.sight_object = 0xFFFF;
                if let Some(vector) = vector {
                    o.person.sight_vector = vector;
                }
            }
        }
        return Ok(0);
    }
    // (object[, torso[, fire[, pitch]]]).
    let target = object_arg(stack, 2).map(|target| target.borrow().desc.id);
    let mut o = object.borrow_mut();
    o.person.sight_type = 4; // eSightTypeObject
    o.person.sight_object = target.unwrap_or(0xFFFF);
    if top >= 3 {
        o.person.sight_torso = stack.boolean(3);
    }
    if top >= 4 && stack.boolean(4) {
        o.person.sight_type = 9; // eSightTypeFireObject
    }
    Ok(0)
}

fn sight_params(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let params = {
        let o = object.borrow();
        SightParams {
            object: if o.person.sight_object != 0xFFFF {
                core.find_object(o.person.sight_object)
            } else {
                None
            },
            vector: o.person.sight_vector,
            sight_type: o.person.sight_type,
        }
    };
    stack.push_object(params)?;
    Ok(1)
}

/// The script animations (`CStalkerAnimationManager::add_script_animation`),
/// queued for the model to play, with the first one playing. None play yet, so
/// they wait.
fn add_animation(stack: &mut Stack) -> Result<i32, String> {
    let (name, hand_usage) = (stack.string_lenient(2), stack.boolean(3));
    // (name, hand_usage, use_movement_controller), or (name, hand_usage, position,
    // rotation, local) for at a place, without the movement controller.
    let use_movement_controller = matches!(stack.value(4), Value::Bool(true));
    write(stack, |o| {
        o.person.animations.push(ScriptAnimation {
            name,
            hand_usage,
            use_movement_controller,
        })
    })
}

/// `CObjectHandler`: what it's asked to do with an item. People have no
/// inventory yet: no weapon, and nothing in their hands.
fn set_item(stack: &mut Stack) -> Result<i32, String> {
    let action = int(stack, 2);
    let item = object_arg(stack, 3).map(|item| item.borrow().desc.id);
    write(stack, |o| {
        o.person.item_action = action;
        o.person.item_object = item.unwrap_or(0xFFFF);
    })
}

/// Adds a person's and a monster's functions to `game_object` (`ExportPeople`).
pub(crate) fn add_people(b: ClassBuilder<'_, ObjectHandle>) -> ClassBuilder<'_, ObjectHandle> {
    b.property(
        "health",
        f!(|s| condition(s, Condition::Health)),
        Some(f!(|s| change_condition(s, Condition::Health))),
    )
    .property(
        "psy_health",
        f!(|s| condition(s, Condition::PsyHealth)),
        Some(f!(|s| change_condition(s, Condition::PsyHealth))),
    )
    .property(
        "power",
        f!(|s| condition(s, Condition::Power)),
        Some(f!(|s| change_condition(s, Condition::Power))),
    )
    .property(
        "radiation",
        f!(|s| condition(s, Condition::Radiation)),
        Some(f!(|s| change_condition(s, Condition::Radiation))),
    )
    .property(
        "bleeding",
        f!(|s| condition(s, Condition::Bleeding)),
        Some(f!(|s| change_condition(s, Condition::Bleeding))),
    )
    .property(
        "morale",
        f!(|s| condition(s, Condition::Morale)),
        Some(f!(|s| change_condition(s, Condition::Morale))),
    )
    // `character_community` (`CInventoryOwner::CharacterInfo().Community()`): its
    // community's name.
    .function(
        "character_community",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let id = object.borrow().desc.id;
            let name = core.alife().map_or_else(String::new, |alife| {
                let index = alife.community_of(id);
                if index < 0 {
                    String::new()
                } else {
                    alife.with_communities(core, |table| table.name(index).to_string())
                }
            });
            text(s, &name)
        }),
    )
    // `character_rank` and `rank` (`CInventoryOwner::Rank`,
    // `CAI_Stalker::GetRank`): a person's rank, its server object's, and 0 for
    // anything else, as X-Ray gives.
    .function("character_rank", f!(character_rank))
    .function("rank", f!(character_rank))
    .function(
        "set_character_rank",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let id = object.borrow().desc.id;
            if let Some(trader) = trader_of(core, id) {
                trader.borrow_mut().trader.rank = int(s, 2);
            }
            Ok(0)
        }),
    )
    // `get_monster_hit_info`: hits on monsters aren't kept yet, so it says nobody
    // has hit it (who nil, time 0), as for a monster never hit.
    .function(
        "get_monster_hit_info",
        f!(|s| {
            this(s)?;
            s.push_object(MonsterHitInfo)?;
            Ok(1)
        }),
    )
    .function("spawn_ini", f!(spawn_ini))
    .function("relation", f!(relation))
    .function("invulnerable", flag!(invulnerable))
    // `set_npc_position`: where it stands now (on the level graph's ground).
    .function(
        "set_npc_position",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let position = s.get::<Fvector>(2).map_err(|_| QUIET.to_string())?;
            let id = object.borrow().desc.id;
            if let Some(alife) = core.alife() {
                alife.teleport(core, id, position);
            }
            object.borrow_mut().desc.position = [position.x, position.y, position.z];
            Ok(0)
        }),
    )
    // What isn't ported yet answers as X-Ray does with nothing going on: no sight
    // (it sees nothing), no wounds and no talk. The callbacks for enemies and
    // patrol points are kept for when they are.
    .function("see", answers_false)
    .function("critically_wounded", answers_false)
    .function("set_enemy_callback", nothing)
    .function("set_patrol_extrapolate_callback", nothing)
    .function("apply_loophole_direction_distance", nothing)
    .function("debug_planner", nothing)
    .function(
        "motivation_action_manager",
        f!(crate::exports_planner::motivation_action_manager),
    )
    .function(
        "sound_prefix",
        f!(|s| {
            if s.top() >= 2 {
                let prefix = s.string_lenient(2);
                return write(s, |o| o.sound_prefix = prefix);
            }
            let prefix = read(s, |o| o.sound_prefix.clone())?;
            text(s, &prefix)
        }),
    )
    // `sniper_update_rate` (`CAI_Stalker`): the scheduler updates it at its
    // shortest interval, however far away it is.
    .function("sniper_update_rate", flag!(sniper_update_rate))
    .function("add_sound", f!(add_sound))
    .function("add_combat_sound", f!(add_sound))
    .function(
        "remove_sound",
        f!(|s| {
            let kind = unsigned(s, 2);
            write(s, |o| {
                o.sounds.remove(&kind);
            })
        }),
    )
    // `set_sound_mask`: -1 silences everything it says (the scripts' reset of a
    // sound theme).
    .function(
        "set_sound_mask",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let mask = unsigned(s, 2);
            let mut o = object.borrow_mut();
            o.sound_mask = mask;
            if mask == 0xFFFF_FFFF {
                core.stop_sounds(&o);
                o.playing_sounds.clear();
            }
            Ok(0)
        }),
    )
    .function("active_sound_count", f!(active_sound_count))
    .function("play_sound", f!(play_sound))
    .function("death_sound_enabled", flag!(death_sound_enabled))
    .function(
        "out_restrictions",
        f!(|s| {
            let v = read(s, |o| o.out_restrictions.clone())?;
            text(s, &v)
        }),
    )
    .function(
        "in_restrictions",
        f!(|s| {
            let v = read(s, |o| o.in_restrictions.clone())?;
            text(s, &v)
        }),
    )
    .function(
        "base_out_restrictions",
        f!(|s| {
            let v = read(s, |o| o.base_out_restrictions.clone())?;
            text(s, &v)
        }),
    )
    .function(
        "base_in_restrictions",
        f!(|s| {
            let v = read(s, |o| o.base_in_restrictions.clone())?;
            text(s, &v)
        }),
    )
    .function("add_restrictions", f!(|s| restrictions(s, true)))
    .function("remove_restrictions", f!(|s| restrictions(s, false)))
    // `CRestrictedObject::remove_all_restrictions`: back to the base ones.
    .function(
        "remove_all_restrictions",
        f!(|s| write(s, |o| {
            o.out_restrictions = o.base_out_restrictions.clone();
            o.in_restrictions = o.base_in_restrictions.clone();
        })),
    )
    // `general_goodwill` (`RELATION_REGISTRY`'s): this one's goodwill toward the
    // other.
    .function(
        "general_goodwill",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let value = match (core.alife(), object_arg(s, 2)) {
                (Some(alife), Some(who)) => {
                    alife.general_goodwill(core, object.borrow().desc.id, who.borrow().desc.id)
                }
                _ => 0,
            };
            number(s, f64::from(value))
        }),
    )
    .function("goodwill", f!(|s| goodwill(s, None)))
    .function("set_goodwill", f!(|s| goodwill(s, Some(false))))
    .function("change_goodwill", f!(|s| goodwill(s, Some(true))))
    // `reset_goodwill` (Clear Sky Enhanced Edition, for the dead:
    // `RELATION_REGISTRY::ClearRelations`).
    .function(
        "reset_goodwill",
        f!(|s| {
            let (core, object) = this_core(s)?;
            if let Some(alife) = core.alife() {
                alife.clear_relations(object.borrow().desc.id);
            }
            Ok(0)
        }),
    )
    // `community_goodwill` and its kin: the community's goodwill toward this one.
    .function("community_goodwill", f!(|s| community_goodwill(s, None)))
    .function(
        "set_community_goodwill",
        f!(|s| community_goodwill(s, Some(false))),
    )
    .function(
        "change_community_goodwill",
        f!(|s| community_goodwill(s, Some(true))),
    )
    .function(
        "sympathy",
        f!(|s| {
            let v = read(s, |o| o.sympathy)?;
            number(s, f64::from(v))
        }),
    )
    .function(
        "set_sympathy",
        f!(|s| {
            let v = s.number_lenient(2) as f32;
            write(s, |o| o.sympathy = v)
        }),
    )
    .function("take_items_enabled", flag!(take_items_enabled))
    .function("can_select_weapon", flag!(can_select_weapon))
    .function("team", f!(|s| team_number(s, 0)))
    .function("squad", f!(|s| team_number(s, 1)))
    .function("group", f!(|s| team_number(s, 2)))
    .function(
        "change_team",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let id = object.borrow().desc.id;
            if let Some(creature) = server_of(core, id, Kind::Creature) {
                let mut c = creature.borrow_mut();
                c.team = int(s, 2) as u8;
                c.squad = int(s, 3) as u8;
                c.group = int(s, 4) as u8;
            }
            Ok(0)
        }),
    )
    // `info_add` and `info_clear`: the debug text over its head, shown by X-Ray's
    // debug builds only.
    .function("info_add", nothing)
    .function("info_clear", nothing)
    .function("money", f!(money))
    .function("give_money", f!(give_money))
    // `get_visual_name`: its model (the server object's).
    .function(
        "get_visual_name",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let id = object.borrow().desc.id;
            let name = server_of(core, id, Kind::Creature).map_or_else(String::new, |creature| {
                creature.borrow().visual_name.clone()
            });
            text(s, &name)
        }),
    )
    // Talking and trading (`CInventoryOwner`, `CAI_Trader`): the flags and dialogs
    // the scripts set.
    .function(
        "is_talk_enabled",
        f!(|s| {
            let v = read(s, |o| o.talk_enabled)?;
            boolean(s, v)
        }),
    )
    .function("enable_talk", f!(|s| write(s, |o| o.talk_enabled = true)))
    .function("disable_talk", f!(|s| write(s, |o| o.talk_enabled = false)))
    .function(
        "allow_break_talk_dialog",
        f!(|s| {
            let value = s.boolean(2);
            write(s, |o| o.break_talk_allowed = value)
        }),
    )
    .function("enable_trade", f!(|s| write(s, |o| o.trade_enabled = true)))
    .function(
        "disable_trade",
        f!(|s| write(s, |o| o.trade_enabled = false)),
    )
    .function(
        "is_trade_enabled",
        f!(|s| {
            let v = read(s, |o| o.trade_enabled)?;
            boolean(s, v)
        }),
    )
    .function(
        "set_start_dialog",
        f!(|s| {
            let dialog = s.string_lenient(2);
            write(s, |o| o.start_dialog = dialog)
        }),
    )
    .function(
        "restore_default_start_dialog",
        f!(|s| write(s, |o| o.start_dialog.clear())),
    )
    .function(
        "set_tip_text",
        f!(|s| {
            let tip = s.string_lenient(2);
            write(s, |o| o.tip_text = tip)
        }),
    )
    .function(
        "set_tip_text_default",
        f!(|s| write(s, |o| o.tip_text.clear())),
    )
    .function("memory_visible_objects", f!(no_memories))
    .function("memory_sound_objects", f!(no_memories))
    .function("memory_hit_objects", f!(no_memories))
    // `CStalkerMovementManager`'s script functions: the states asked for are the
    // states it's in.
    .function("set_body_state", state!(set body_state))
    .function("set_movement_type", state!(set movement_type))
    .function("set_mental_state", state!(set mental_state))
    .function("body_state", state!(get body_state))
    .function("target_body_state", state!(get body_state))
    .function("movement_type", state!(get movement_type))
    .function("target_movement_type", state!(get movement_type))
    .function("mental_state", state!(get mental_state))
    .function("target_mental_state", state!(get mental_state))
    .function("set_path_type", state!(set path_type))
    .function("path_type", state!(get path_type))
    .function("set_detail_path_type", state!(set detail_path_type))
    .function("detail_path_type", state!(get detail_path_type))
    .function(
        "set_dest_level_vertex_id",
        f!(|s| {
            let vertex = unsigned(s, 2);
            write(s, |o| o.person.dest_level_vertex = vertex)
        }),
    )
    .function(
        "level_vertex_id_dest",
        f!(|s| {
            let v = read(s, |o| o.person.dest_level_vertex)?;
            number(s, f64::from(v))
        }),
    )
    // (): none; (position or nil): there, or none.
    .function(
        "set_desired_position",
        f!(|s| {
            let position = s.get::<Fvector>(2).ok();
            write(s, |o| o.person.desired_position = position)
        }),
    )
    .function(
        "set_desired_direction",
        f!(|s| {
            let direction = s.get::<Fvector>(2).ok();
            write(s, |o| o.person.desired_direction = direction)
        }),
    )
    .function(
        "set_patrol_path",
        f!(|s| {
            let (path, start, route, random) =
                (s.string_lenient(2), int(s, 3), int(s, 4), s.boolean(5));
            write(s, |o| {
                o.person.patrol_path = path;
                o.person.patrol_start = start;
                o.person.patrol_route = route;
                o.person.patrol_random = random;
            })
        }),
    )
    .function(
        "patrol",
        f!(|s| {
            let v = read(s, |o| o.person.patrol_path.clone())?;
            text(s, &v)
        }),
    )
    // `path_completed`: no path is walked by the scripts' wishes yet, so none is
    // ever under way.
    .function(
        "path_completed",
        f!(|s| {
            this(s)?;
            boolean(s, true)
        }),
    )
    .function("patrol_path_make_inactual", nothing)
    .function("inactualize_patrol_path", nothing)
    .function(
        "set_dest_game_vertex_id",
        f!(|s| {
            let vertex = int(s, 2) as u16;
            write(s, |o| o.person.dest_game_vertex = vertex)
        }),
    )
    // `is_there_items_to_pickup`: no items are seen yet (`CAI_Stalker`'s
    // `m_item_manager` has none).
    .function("is_there_items_to_pickup", answers_false)
    .function("movement_enabled", flag!(person.movement_enabled))
    .function("is_body_turning", answers_false)
    .function("set_movement_selection_type", nothing)
    // `special_danger_move()` is false, and `special_danger_move(value)` is kept
    // nowhere.
    .function(
        "special_danger_move",
        f!(|s| if s.top() >= 2 {
            Ok(0)
        } else {
            boolean(s, false)
        }),
    )
    .function("group_throw_time_interval", nothing)
    .function("accessible", f!(accessible))
    .function("accessible_nearest", f!(accessible_nearest))
    .function("set_sight", f!(set_sight))
    .function("sight_params", f!(sight_params))
    .function("add_animation", f!(add_animation))
    .function(
        "clear_animations",
        f!(|s| write(s, |o| o.person.animations.clear())),
    )
    .function(
        "animation_count",
        f!(|s| {
            let v = read(s, |o| o.person.animations.len())?;
            number(s, v as f64)
        }),
    )
    .function("set_item", f!(set_item))
    .function(
        "best_weapon",
        f!(|s| {
            this(s)?;
            nil(s)
        }),
    )
    .function("weapon_strapped", answers_false)
    .function(
        "weapon_unstrapped",
        f!(|s| {
            this(s)?;
            boolean(s, true)
        }),
    )
    .function("is_weapon_going_to_be_strapped", answers_false)
    // No memory or sight yet: no enemy, danger or smart cover.
    .function(
        "best_enemy",
        f!(|s| {
            this(s)?;
            nil(s)
        }),
    )
    .function(
        "best_danger",
        f!(|s| {
            this(s)?;
            nil(s)
        }),
    )
    .function("in_smart_cover", answers_false)
    // `use_smart_covers_only()` is false, and `use_smart_covers_only(value)` is
    // kept nowhere.
    .function(
        "use_smart_covers_only",
        f!(|s| if s.top() >= 2 {
            Ok(0)
        } else {
            boolean(s, false)
        }),
    )
}

fn character_rank(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let id = object.borrow().desc.id;
    let rank = trader_of(core, id).map_or(0, |trader| trader.borrow().trader.rank);
    number(stack, f64::from(rank))
}

/// Registers the people's own classes: `CSightParams` and `MonsterHitInfo`.
pub fn register_people(lua: &mut Lua) -> Result<(), String> {
    lua.class::<SightParams>("CSightParams")
        .constructor(|_| Ok(SightParams::default()))
        .property(
            "m_object",
            f!(|s| {
                let object = s
                    .with(1, |p: &SightParams| p.object.clone())
                    .map_err(|_| QUIET.to_string())?;
                match object {
                    Some(object) => s.push_object(ObjectHandle(object))?,
                    None => s.push(&Value::Nil),
                }
                Ok(1)
            }),
            None,
        )
        .property(
            "m_vector",
            f!(|s| {
                let v = s
                    .with(1, |p: &SightParams| p.vector)
                    .map_err(|_| QUIET.to_string())?;
                s.push_object(v)?;
                Ok(1)
            }),
            None,
        )
        .property(
            "m_sight_type",
            f!(|s| {
                let v = s
                    .with(1, |p: &SightParams| p.sight_type)
                    .map_err(|_| QUIET.to_string())?;
                number(s, f64::from(v))
            }),
            None,
        )
        .register()?;
    lua.class::<MonsterHitInfo>("MonsterHitInfo")
        .property("who", nil, None)
        .property("time", |s| number(s, 0.0), None)
        .property(
            "direction",
            |s| {
                s.push_object(Fvector::default())?;
                Ok(1)
            },
            None,
        )
        .register()
}

#[cfg(test)]
mod tests {
    use crate::engine::tests::engine;
    use crate::game_object::ObjectSpawn;
    use crate::state::Value;

    const SYSTEM: &str = "[actor]\nclass = O_ACTOR\n[dog]\nclass = AI_DOG_R\n[game_relations]\nattitude_neutal_threshold = -400\nattitude_friend_threshold = 500\n";

    fn game() -> crate::Engine {
        let (mut engine, log) = engine(&[
            ("configs/system.ltx", SYSTEM),
            ("configs/alife.ltx", "[alife]\n"),
            ("scripts/_g.script", "function start_game_callback() end"),
        ]);
        engine.start();
        assert_eq!(engine.start_game(), Ok(()), "{:?}", log.borrow());
        engine.lua().run_str("local dog = alife():create('dog', vector():set(3, 0, 4), 0, 0) dog.team = 5 dog.squad = 6 dog.group = 7").unwrap();
        engine
            .spawn_object(ObjectSpawn {
                id: 0,
                name: "actor".into(),
                section: "actor".into(),
                ..ObjectSpawn::default()
            })
            .unwrap();
        engine
            .spawn_object(ObjectSpawn {
                id: 1,
                name: "dog".into(),
                section: "dog".into(),
                ..ObjectSpawn::default()
            })
            .unwrap();
        engine
    }

    fn run(engine: &mut crate::Engine, code: &str) -> Vec<Value> {
        engine
            .lua()
            .run_str(&format!(
                "local actor, dog = level.object_by_id(0), level.object_by_id(1) {code}"
            ))
            .unwrap()
    }

    fn numbers(values: Vec<Value>) -> Vec<f64> {
        values
            .into_iter()
            .map(|v| {
                if let Value::Number(n) = v {
                    (n * 1000.0).round() / 1000.0
                } else {
                    f64::NAN
                }
            })
            .collect()
    }

    #[test]
    fn the_conditions_change_by_what_is_given() {
        let mut engine = game();
        // A monster's health is its server object's, and the rest are the level
        // object's own.
        assert_eq!(
            numbers(run(
                &mut engine,
                "dog.health = -0.25 dog.psy_health = -0.5 dog.radiation = 0.3 dog.morale = -2 dog.power = 5 return dog.health, dog.psy_health, dog.radiation, dog.morale, dog.power, dog.bleeding"
            )),
            vec![0.75, 0.5, 0.3, 0.0, 1.0, 0.0]
        );
        assert_eq!(
            engine.alife().unwrap().object(1).unwrap().borrow().health,
            0.75
        );
        // Without a player, the actor's are its object's too, and its health is its
        // server object's.
        assert_eq!(
            numbers(run(
                &mut engine,
                "actor.health = -0.5 return actor.health, dog:team(), dog:squad(), dog:group(), actor:money(), dog:rank()"
            )),
            vec![0.5, 5.0, 6.0, 7.0, 0.0, 0.0]
        );
        run(&mut engine, "dog:change_team(1, 2, 3)");
        let dog = engine.alife().unwrap().object(1).unwrap();
        assert_eq!(
            (dog.borrow().team, dog.borrow().squad, dog.borrow().group),
            (1, 2, 3)
        );
    }

    #[test]
    fn what_the_scripts_ask_of_a_person_is_kept() {
        let mut engine = game();
        let seen = run(
            &mut engine,
            "dog:add_restrictions('a, b,a', 'c') dog:add_restrictions('d', '') dog:remove_restrictions('b', 'x')
             dog:set_body_state(0) dog:set_movement_type(1) dog:set_patrol_path('walk', 2, 1, true)
             dog:set_sight(3, vector():set(1, 2, 3), 0) dog:add_animation('idle', true, false) dog:add_animation('wave', false, true)
             dog:set_desired_position(vector():set(9, 9, 9)) dog:set_desired_position()
             dog:invulnerable(true) dog:enable_talk() dog:set_start_dialog('hello')
             local sight = dog:sight_params()
             return dog:out_restrictions(), dog:in_restrictions(), dog:body_state(), dog:target_movement_type(), dog:mental_state(), dog:patrol(), sight.m_sight_type, sight.m_vector.z, sight.m_object,
                 dog:animation_count(), dog:invulnerable(), dog:is_talk_enabled(), dog:path_completed(), dog:best_enemy(), dog:relation(actor), dog:relation(dog), dog:relation(nil)",
        );
        assert_eq!(
            seen,
            vec![
                Value::Str("a,d".into()),
                Value::Str("c".into()),
                Value::Number(0.0),
                Value::Number(1.0),
                Value::Number(1.0),
                Value::Str("walk".into()),
                Value::Number(3.0),
                Value::Number(3.0),
                Value::Nil,
                Value::Number(2.0),
                Value::Bool(true),
                Value::Bool(true),
                Value::Bool(true),
                Value::Nil,
                Value::Number(2.0),
                Value::Number(0.0),
                Value::Number(-1.0),
            ]
        );
        // Looking at an object, back to the base restrictions, and no memories to walk.
        let seen = run(
            &mut engine,
            "dog:set_sight(actor, true, true) dog:remove_all_restrictions() local n = 0 for _ in dog:memory_visible_objects() do n = n + 1 end local s = dog:sight_params() return s.m_sight_type, s.m_object:id(), dog:out_restrictions(), n",
        );
        assert_eq!(
            seen,
            vec![
                Value::Number(9.0),
                Value::Number(0.0),
                Value::Str(String::new()),
                Value::Number(0.0)
            ]
        );
        let dog = engine.find_object(1).unwrap();
        assert!(
            dog.borrow().person.desired_position.is_none()
                && dog.borrow().start_dialog == "hello"
                && dog.borrow().person.sight_torso
        );
    }

    #[test]
    fn goodwill_is_between_two_and_a_sound_set_is_its_files() {
        let mut engine = game();
        assert_eq!(
            numbers(run(
                &mut engine,
                "dog:set_goodwill(300, actor) dog:change_goodwill(-50, actor) return dog:goodwill(actor), actor:goodwill(dog), dog:general_goodwill(actor), dog:community_goodwill('stalker')"
            )),
            vec![250.0, 0.0, 0.0, 0.0]
        );
        // There are no sound files in this game, so the collection is empty, and added
        // once.
        assert_eq!(
            numbers(run(
                &mut engine,
                "dog:sound_prefix('monsters\\\\dog\\\\') local n = dog:add_sound('bark_', 4, 0, 1, 1, 7) dog:play_sound(7) return n, dog:add_sound('bark_', 4, 0, 1, 1, 7), dog:active_sound_count(), #dog:sound_prefix()"
            )),
            vec![0.0, 0.0, 0.0, 13.0]
        );
    }
}
