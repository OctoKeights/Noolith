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
use crate::game_object::{GameObject, ObjectRef, PlayingSound, ScriptAnimation, SmartCoverTarget};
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
    /// Cached `(neutral_threshold, friend_threshold)` from `[game_relations]`.
    relation_thresholds: std::cell::Cell<Option<(i32, i32)>>,
}

impl Default for Kept {
    fn default() -> Kept {
        Kept {
            sound_collections: RefCell::default(),
            sound_folders: RefCell::default(),
            random: RefCell::new(Mt19937::new(0x50D)),
            relation_thresholds: std::cell::Cell::new(None),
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
pub struct MonsterHitInfo {
    pub who: Option<ObjectRef>,
    pub time: u32,
    pub direction: Fvector,
}

impl ScriptClass for MonsterHitInfo {}

/// `CDangerObject` (`danger_object`).
#[derive(Clone, Default)]
pub struct ScriptDangerObject {
    pub object: Option<ObjectRef>,
    pub dependent: Option<ObjectRef>,
    pub position: Fvector,
    pub time: u32,
    pub danger_type: i32,
    pub perceive_type: i32,
}

impl ScriptClass for ScriptDangerObject {}

/// Shared memory record backing `visible_memory_object`, `sound_memory_object`,
/// and `hit_memory_object`.
#[derive(Clone, Default)]
pub struct ScriptMemoryObject {
    pub object: Option<ObjectRef>,
    pub object_pos: Fvector,
    pub self_pos: Fvector,
    pub level_time: u32,
    pub last_level_time: u32,
    pub amount: f32,
    pub direction: Fvector,
    pub bone_index: i32,
    pub sound_type: i32,
}

impl ScriptClass for ScriptMemoryObject {}

#[derive(Clone, Default)]
pub struct VisibleMemoryObject(pub ScriptMemoryObject);
impl ScriptClass for VisibleMemoryObject {}

#[derive(Clone, Default)]
pub struct SoundMemoryObject(pub ScriptMemoryObject);
impl ScriptClass for SoundMemoryObject {}

#[derive(Clone, Default)]
pub struct HitMemoryObject(pub ScriptMemoryObject);
impl ScriptClass for HitMemoryObject {}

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
    let (from_id, to_id) = (
        object.try_borrow().map_err(q)?.desc.id,
        who.try_borrow().map_err(q)?.desc.id,
    );
    number(stack, f64::from(core.relation_type(from_id, to_id)))
}

impl Core {
    /// Returns X-Ray's relation type (`0` friend, `1` neutral, `2` enemy) from
    /// `from_id` toward `to_id`.
    pub fn relation_type(&self, from_id: u16, to_id: u16) -> i32 {
        let Some(alife) = self.alife() else {
            return 1;
        };
        let (from, to) = (alife.object(from_id), alife.object(to_id));
        let person = |server: &Option<ServerRef>| {
            server
                .as_ref()
                .is_some_and(|server| server.try_borrow().is_ok_and(|s| s.kind.is_trader()))
        };
        if person(&from) && person(&to) {
            let (neutral, friendly) = match self.people.relation_thresholds.get() {
                Some(pair) => pair,
                None => {
                    let sys = self.system_ini();
                    let sys = sys.borrow();
                    let n = sys
                        .read_string("game_relations", "attitude_neutal_threshold")
                        .map_or(-300, atoi); // sic, as X-Ray reads it
                    let f = sys
                        .read_string("game_relations", "attitude_friend_threshold")
                        .map_or(1000, atoi);
                    self.people.relation_thresholds.set(Some((n, f)));
                    (n, f)
                }
            };
            let attitude = alife.general_goodwill(self, from_id, to_id);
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
        }
    }

    /// Returns whether `viewer` currently perceives `target` visually (`see`).
    pub fn can_see(&self, viewer: &GameObject, target: &GameObject) -> bool {
        if viewer.desc.id == target.desc.id
            || !viewer.world.visual_memory_enabled
            || !self.object_alive(viewer)
        {
            return false;
        }
        if target.dead || (target.desc.id == 0 && !self.object_alive(target)) {
            return false;
        }
        if let Some(alife) = self.alife()
            && let Some(srv) = alife.object(target.desc.id)
            && srv
                .try_borrow()
                .is_ok_and(|s| s.kind.is(Kind::Creature) && s.health <= 0.0)
        {
            return false;
        }
        let now = self.host().time_global();
        let max_range = if viewer.world.sniper_fire_mode {
            120.0
        } else {
            80.0
        };
        let delta = target.position() - viewer.position();
        let dist = delta.magnitude();
        if dist > max_range {
            return false;
        }
        if viewer
            .person
            .forced_visible
            .get(&target.desc.id)
            .is_some_and(|&t| now.wrapping_sub(t) < 15_000)
        {
            return true;
        }
        if viewer.world.last_hit_who == target.desc.id
            && viewer.world.last_hit_time != 0
            && now.wrapping_sub(viewer.world.last_hit_time) < 20_000
        {
            return true;
        }
        if target.world.invisible {
            return false;
        }
        if dist <= 2.2 {
            return true;
        }
        let mut forward = viewer.direction();
        forward.y = 0.0;
        let mut to_target = delta;
        to_target.y = 0.0;
        if forward.square_magnitude() < 1e-6 || to_target.square_magnitude() < 1e-6 {
            return true;
        }
        forward.normalize().dotproduct(to_target.normalize()) >= -0.15
    }

    /// Returns whether `object` currently has a non-expired `danger_object`.
    pub fn has_active_danger(&self, object: &ObjectRef) -> bool {
        let now = self.host().time_global();
        let Ok(o) = object.try_borrow() else {
            return false;
        };
        o.person.danger_who != 0xFFFF
            && now < o.person.danger_until_ms
            && self.find_object(o.person.danger_who).is_some()
    }

    /// Checks relation, `enable_memory_object`, `actor_ignore`, and any script
    /// `enemy_callback` (`xr_combat_ignore`) between `viewer_ref` and `target_ref`.
    pub fn is_valid_enemy(&self, viewer_ref: &ObjectRef, target_ref: &ObjectRef) -> bool {
        let (viewer_id, target_id, enemy_cb) = {
            let (Ok(v), Ok(t)) = (viewer_ref.try_borrow(), target_ref.try_borrow()) else {
                return false;
            };
            if v.desc.id == t.desc.id
                || !self.object_alive(&v)
                || !self.object_alive(&t)
                || v.person.disabled_memories.contains(&t.desc.id)
                || (t.desc.id == 0 && v.world.actor_ignore)
            {
                return false;
            }
            (v.desc.id, t.desc.id, v.person.enemy_callback)
        };
        if self.relation_type(viewer_id, target_id) != 2 {
            return false;
        }
        let Some((fn_ref, obj_ref)) = enemy_cb else {
            return true;
        };
        let l = self.state();
        // SAFETY: `l` is the engine's Lua state; `fn_ref` and `obj_ref` are live registry refs.
        unsafe {
            let top = lua_gettop(l);
            self.push_traceback(l);
            lua_rawgeti(l, LUA_REGISTRYINDEX, fn_ref);
            let mut argc = 2;
            if let Some(obj_ref) = obj_ref {
                lua_rawgeti(l, LUA_REGISTRYINDEX, obj_ref);
                argc += 1;
            }
            self.push_game_object(viewer_ref);
            self.push_game_object(target_ref);
            let allowed = if lua_pcall(l, argc, 1, top + 1) != 0 {
                let err = Stack { l }.string_lenient(-1);
                self.log(
                    crate::engine::LogLevel::Error,
                    &format!("enemy_callback of {viewer_id}: {err}"),
                );
                false
            } else {
                lua_toboolean(l, -1) != 0
            };
            lua_settop(l, top);
            allowed
        }
    }

    /// Returns the closest valid perceived enemy of `viewer_ref` (`best_enemy` /
    /// `get_enemy`).
    pub fn best_enemy_of(&self, viewer_ref: &ObjectRef) -> Option<ObjectRef> {
        let now = self.host().time_global();
        let (viewer_id, viewer_pos, max_range_sq) = {
            let Ok(v) = viewer_ref.try_borrow() else {
                return None;
            };
            if v.desc.id == 0 || !self.object_alive(&v) {
                return None;
            }
            let max_r = if v.world.sniper_fire_mode {
                120.0f32
            } else {
                80.0f32
            };
            (v.desc.id, v.position(), max_r * max_r)
        };
        let alife = self.alife()?;
        let mut candidates: Vec<(f32, ObjectRef)> = Vec::new();
        {
            let objects = self.objects.borrow();
            for (&cand_id, cand_ref) in objects.iter() {
                if cand_id == viewer_id {
                    continue;
                }
                let is_creature = cand_id == 0
                    || alife.object(cand_id).is_some_and(|s| {
                        s.try_borrow().is_ok_and(|srv| srv.kind.is(Kind::Creature))
                    });
                if !is_creature {
                    continue;
                }
                let (Ok(v), Ok(c)) = (viewer_ref.try_borrow(), cand_ref.try_borrow()) else {
                    continue;
                };
                if c.dead || v.person.disabled_memories.contains(&cand_id) {
                    continue;
                }
                let delta = c.position() - viewer_pos;
                let dist_sq = delta.square_magnitude();
                let hit_recent = v.world.last_hit_who == cand_id
                    && v.world.last_hit_time != 0
                    && now.wrapping_sub(v.world.last_hit_time) < 30_000;
                let forced_recent = v
                    .person
                    .forced_visible
                    .get(&cand_id)
                    .is_some_and(|&t| now.wrapping_sub(t) < 15_000);
                if !hit_recent && !forced_recent && dist_sq > max_range_sq {
                    continue;
                }
                if !self.object_alive(&c) {
                    continue;
                }
                if !hit_recent && !forced_recent && !self.can_see(&v, &c) {
                    continue;
                }
                drop((v, c));
                if self.relation_type(viewer_id, cand_id) == 2 {
                    candidates.push((dist_sq.sqrt(), cand_ref.clone()));
                }
            }
        }
        candidates.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        candidates
            .into_iter()
            .map(|(_, cand)| cand)
            .find(|cand| self.is_valid_enemy(viewer_ref, cand))
    }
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

/// Lua iterator closure over a 1-indexed array stored in upvalue 1, with the
/// current index in upvalue 2.
unsafe extern "C-unwind" fn step_memory_iter(l: *mut lua_State) -> c_int {
    // SAFETY: `l` is a live Lua state; upvalue 1 is a table and upvalue 2 a number.
    unsafe {
        let next = f64_to_i32(lua_tonumber(l, lua_upvalueindex(2))).wrapping_add(1);
        lua_pushnumber(l, f64::from(next));
        lua_replace(l, lua_upvalueindex(2));
        lua_rawgeti(l, lua_upvalueindex(1), next);
        if lua_isnil(l, -1) { 0 } else { 1 }
    }
}

fn push_memory_iter<T: ScriptClass>(stack: &mut Stack, items: Vec<T>) -> Result<i32, String> {
    let l = stack.l;
    // SAFETY: `l` is the live Lua state for this native call.
    unsafe { lua_createtable(l, items.len() as c_int, 0) };
    for (i, item) in items.into_iter().enumerate() {
        stack.push_object(item)?;
        // SAFETY: the table created above sits directly beneath the pushed userdata.
        unsafe { lua_rawseti(l, -2, i as c_int + 1) };
    }
    // SAFETY: pushing index `0` and closing over `(table, 0)`.
    unsafe {
        lua_pushnumber(l, 0.0);
        lua_pushcclosure(l, step_memory_iter, 2);
    }
    Ok(1)
}

fn memory_visible_objects(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let now = core.host().time_global();
    let (viewer_id, self_pos) = {
        let o = object.try_borrow().map_err(q)?;
        (o.desc.id, o.position())
    };
    let Some(alife) = core.alife() else {
        return push_memory_iter::<VisibleMemoryObject>(stack, Vec::new());
    };
    let online: Vec<(u16, ObjectRef)> = core
        .objects
        .borrow()
        .iter()
        .map(|(id, o)| (*id, o.clone()))
        .collect();
    let mut out = Vec::new();
    for (id, cand) in online {
        if id == viewer_id {
            continue;
        }
        let is_creature = id == 0
            || alife
                .object(id)
                .is_some_and(|s| s.try_borrow().is_ok_and(|srv| srv.kind.is(Kind::Creature)));
        if !is_creature {
            continue;
        }
        if let (Ok(v), Ok(c)) = (object.try_borrow(), cand.try_borrow())
            && !v.person.disabled_memories.contains(&id)
            && core.can_see(&v, &c)
        {
            out.push(VisibleMemoryObject(ScriptMemoryObject {
                object: Some(cand.clone()),
                object_pos: c.position(),
                self_pos,
                level_time: now,
                last_level_time: now,
                ..ScriptMemoryObject::default()
            }));
        }
    }
    push_memory_iter(stack, out)
}

fn memory_sound_objects(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let now = core.host().time_global();
    let (who_id, pos, self_pos, active) = {
        let o = object.try_borrow().map_err(q)?;
        (
            o.person.danger_who,
            o.person.danger_pos,
            o.position(),
            o.person.danger_who != 0xFFFF
                && now < o.person.danger_until_ms
                && !o.person.disabled_memories.contains(&o.person.danger_who),
        )
    };
    let mut out = Vec::new();
    if active && let Some(who) = core.find_object(who_id) {
        out.push(SoundMemoryObject(ScriptMemoryObject {
            object: Some(who),
            object_pos: pos,
            self_pos,
            level_time: now,
            last_level_time: now,
            amount: 1.0,
            ..ScriptMemoryObject::default()
        }));
    }
    push_memory_iter(stack, out)
}

fn memory_hit_objects(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let (who_id, hit_time, hit_dir, self_pos, disabled) = {
        let o = object.try_borrow().map_err(q)?;
        (
            o.world.last_hit_who,
            o.world.last_hit_time,
            o.world.last_hit_dir,
            o.position(),
            o.person.disabled_memories.contains(&o.world.last_hit_who),
        )
    };
    let mut out = Vec::new();
    if who_id != 0xFFFF
        && !disabled
        && let Some(who) = core.find_object(who_id)
    {
        let obj_pos = who
            .try_borrow()
            .map_or_else(|_| Fvector::default(), |w| w.position());
        out.push(HitMemoryObject(ScriptMemoryObject {
            object: Some(who),
            object_pos: obj_pos,
            self_pos,
            level_time: hit_time,
            last_level_time: hit_time,
            amount: 0.25,
            direction: hit_dir,
            ..ScriptMemoryObject::default()
        }));
    }
    push_memory_iter(stack, out)
}

/// `CMemoryManager::memory_position`: last known position of `target` (by value).
fn memory_position(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let pos = match object_arg(stack, 2) {
        Some(target) => {
            let target_id = target.try_borrow().map_err(q)?.desc.id;
            let o = object.try_borrow().map_err(q)?;
            let t = target.try_borrow().map_err(q)?;
            if core.can_see(&o, &t) || o.world.last_hit_who == target_id {
                t.position()
            } else if o.person.danger_who == target_id {
                o.person.danger_pos
            } else {
                t.position()
            }
        }
        None => Fvector::default(),
    };
    stack.push_object(pos)?;
    Ok(1)
}

/// `CMemoryManager::memory_time`: `time_global` (ms) when `target` was last perceived.
fn memory_time(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let now = core.host().time_global();
    let time = match object_arg(stack, 2) {
        Some(target) => {
            let target_id = target.try_borrow().map_err(q)?.desc.id;
            let o = object.try_borrow().map_err(q)?;
            let t = target.try_borrow().map_err(q)?;
            if o.person.disabled_memories.contains(&target_id) {
                0
            } else if core.can_see(&o, &t) {
                now
            } else if o.world.last_hit_who == target_id {
                o.world.last_hit_time
            } else if o.person.danger_who == target_id && now < o.person.danger_until_ms {
                o.person.danger_until_ms.saturating_sub(20_000)
            } else {
                0
            }
        }
        None => 0,
    };
    number(stack, f64::from(time))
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
    .function(
        "set_character_community",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let id = object.borrow().desc.id;
            let comm = s.string_lenient(2);
            if let Some(alife) = core.alife() {
                let index = alife.with_communities(core, |table| table.index(&comm));
                if index >= 0
                    && let Some(trader) = trader_of(core, id)
                {
                    trader.borrow_mut().trader.community_index = index;
                }
                if id == 0
                    && let Some(player) = core.game_actor()
                {
                    player.borrow_mut().community = comm;
                }
                if s.top() >= 4
                    && let Some(creature) = server_of(core, id, Kind::Creature)
                {
                    let mut c = creature.borrow_mut();
                    c.squad = int(s, 3) as u8;
                    c.group = int(s, 4) as u8;
                }
            }
            Ok(0)
        }),
    )
    .function(
        "character_reputation",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let id = object.borrow().desc.id;
            let rep = trader_of(core, id).map_or(0, |t| t.borrow().trader.reputation);
            number(s, f64::from(rep))
        }),
    )
    .function(
        "change_character_reputation",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let id = object.borrow().desc.id;
            if let Some(trader) = trader_of(core, id) {
                let mut t = trader.borrow_mut();
                t.trader.reputation = t.trader.reputation.wrapping_add(int(s, 2));
            }
            Ok(0)
        }),
    )
    .function(
        "character_name",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let id = object.borrow().desc.id;
            let name = trader_of(core, id)
                .map_or_else(String::new, |t| t.borrow().trader.character_name.clone());
            text(s, &name)
        }),
    )
    .function(
        "character_icon",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let id = object.borrow().desc.id;
            let icon = trader_of(core, id)
                .map_or_else(String::new, |t| t.borrow().trader.character_icon.clone());
            text(s, &icon)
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
    .function(
        "get_monster_hit_info",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let (who_id, time, direction) = {
                let o = object.try_borrow().map_err(q)?;
                (
                    o.world.last_hit_who,
                    o.world.last_hit_time,
                    o.world.last_hit_dir,
                )
            };
            let who = (who_id != 0xFFFF)
                .then(|| core.find_object(who_id))
                .flatten();
            s.push_object(MonsterHitInfo {
                who,
                time,
                direction,
            })?;
            Ok(1)
        }),
    )
    .function("spawn_ini", f!(spawn_ini))
    .function("relation", f!(relation))
    .function("set_relation", f!(set_relation))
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
    .function(
        "see",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let Some(target) = object_arg(s, 2) else {
                return boolean(s, false);
            };
            if Rc::ptr_eq(&object, &target) {
                return boolean(s, false);
            }
            let (Ok(v), Ok(t)) = (object.try_borrow(), target.try_borrow()) else {
                return boolean(s, false);
            };
            boolean(s, core.can_see(&v, &t))
        }),
    )
    .function("critically_wounded", answers_false)
    .function(
        "set_enemy_callback",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let l = s.l;
            // SAFETY: `l` is the live Lua state of this call.
            let next = unsafe {
                if s.top() >= 2 && lua_isfunction(l, 2) {
                    lua_pushvalue(l, 2);
                    let fn_ref = luaL_ref(l, LUA_REGISTRYINDEX);
                    let obj_ref = if s.top() >= 3 && !lua_isnil(l, 3) && lua_type(l, 3) != -1 {
                        lua_pushvalue(l, 3);
                        Some(luaL_ref(l, LUA_REGISTRYINDEX))
                    } else {
                        None
                    };
                    Some((fn_ref, obj_ref))
                } else {
                    None
                }
            };
            let prev = object
                .try_borrow_mut()
                .map_err(q)?
                .person
                .enemy_callback
                .replace_or_clear(next);
            if let Some((fn_ref, obj_ref)) = prev {
                let l = core.state();
                // SAFETY: releasing previous registry refs owned by `object`.
                unsafe {
                    luaL_unref(l, LUA_REGISTRYINDEX, fn_ref);
                    if let Some(obj_ref) = obj_ref {
                        luaL_unref(l, LUA_REGISTRYINDEX, obj_ref);
                    }
                }
            }
            Ok(0)
        }),
    )
    .function(
        "who_hit_name",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let who_id = object.try_borrow().map_err(q)?.world.last_hit_who;
            match (who_id != 0xFFFF)
                .then(|| core.find_object(who_id))
                .flatten()
            {
                Some(who) => text(s, &who.try_borrow().map_err(q)?.desc.name),
                None => nil(s),
            }
        }),
    )
    .function(
        "who_hit_section_name",
        f!(|s| {
            let (core, object) = this_core(s)?;
            let who_id = object.try_borrow().map_err(q)?.world.last_hit_who;
            match (who_id != 0xFFFF)
                .then(|| core.find_object(who_id))
                .flatten()
            {
                Some(who) => text(s, &who.try_borrow().map_err(q)?.desc.section),
                None => nil(s),
            }
        }),
    )
    .function("set_patrol_extrapolate_callback", nothing)
    .function(
        "apply_loophole_direction_distance",
        f!(|s| {
            if s.top() >= 2 {
                let d = s.number_lenient(2) as f32;
                write(s, |o| o.person.loophole_direction_distance = d)
            } else {
                let v = read(s, |o| o.person.loophole_direction_distance)?;
                number(s, f64::from(v))
            }
        }),
    )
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
    .function("memory_visible_objects", f!(memory_visible_objects))
    .function("memory_sound_objects", f!(memory_sound_objects))
    .function("memory_hit_objects", f!(memory_hit_objects))
    .function("memory_position", f!(memory_position))
    .function("memory_time", f!(memory_time))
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
            let (core, object) = this_core(s)?;
            let vertex = unsigned(s, 2);
            let valid =
                vertex != 0xFFFF_FFFF && level_graph_has(core, |g| g.valid_vertex_id(vertex));
            let current = {
                let o = object.try_borrow().map_err(q)?;
                core.object_level_vertex(&o)
            };
            let mut o = object.try_borrow_mut().map_err(q)?;
            o.person.dest_level_vertex = vertex;
            o.person.path_completed = !valid || current == vertex;
            Ok(0)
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
            let (core, object) = this_core(s)?;
            let (path, start, route, random) =
                (s.string_lenient(2), int(s, 3), int(s, 4), s.boolean(5));
            let exists = !path.is_empty()
                && core
                    .spawn()
                    .is_some_and(|sp| sp.patrols().contains_key(&path));
            let mut o = object.try_borrow_mut().map_err(q)?;
            o.person.patrol_path = path;
            o.person.patrol_start = start;
            o.person.patrol_route = route;
            o.person.patrol_random = random;
            o.person.path_completed = !exists;
            Ok(0)
        }),
    )
    .function(
        "patrol",
        f!(|s| {
            let v = read(s, |o| o.person.patrol_path.clone())?;
            text(s, &v)
        }),
    )
    .function(
        "get_current_point_index",
        f!(|s| {
            let v = read(s, |o| o.person.current_point_index)?;
            number(s, f64::from(v))
        }),
    )
    .function(
        "path_completed",
        f!(|s| {
            let done = read(s, |o| o.person.path_completed)?;
            boolean(s, done)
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
    .function(
        "best_enemy",
        f!(|s| {
            let (core, object) = this_core(s)?;
            match core.best_enemy_of(&object) {
                Some(enemy) => {
                    s.push_object(ObjectHandle(enemy))?;
                    Ok(1)
                }
                None => nil(s),
            }
        }),
    )
    .function(
        "best_danger",
        f!(|s| {
            let (core, object) = this_core(s)?;
            if !core.has_active_danger(&object) {
                return nil(s);
            }
            let (who_id, position, danger_type, until_ms) = {
                let o = object.try_borrow().map_err(q)?;
                (
                    o.person.danger_who,
                    o.person.danger_pos,
                    o.person.danger_type,
                    o.person.danger_until_ms,
                )
            };
            let Some(who) = core.find_object(who_id) else {
                return nil(s);
            };
            let perceive_type = match danger_type {
                4 => 0,     // visual (corpse)
                2 | 5 => 2, // hit
                _ => 1,     // sound
            };
            s.push_object(ScriptDangerObject {
                object: Some(who.clone()),
                dependent: Some(who),
                position,
                time: until_ms.wrapping_sub(20_000),
                danger_type,
                perceive_type,
            })?;
            Ok(1)
        }),
    )
    .function(
        "in_smart_cover",
        f!(|s| {
            let v = read(s, |o| o.person.in_smart_cover)?;
            boolean(s, v)
        }),
    )
    .function(
        "use_smart_covers_only",
        f!(|s| if s.top() >= 2 {
            let v = s.boolean(2);
            write(s, |o| o.person.use_smart_covers_only = v)
        } else {
            let v = read(s, |o| o.person.use_smart_covers_only)?;
            boolean(s, v)
        }),
    )
    .function("set_dest_smart_cover", f!(set_dest_smart_cover))
    .function("get_dest_smart_cover", f!(get_dest_smart_cover))
    .function(
        "get_dest_smart_cover_name",
        f!(|s| {
            let name = read(s, |o| o.person.dest_smart_cover.clone().unwrap_or_default())?;
            text(s, &name)
        }),
    )
    .function(
        "set_dest_loophole",
        f!(|s| {
            let hole = (s.top() >= 2 && !matches!(s.value(2), Value::Nil))
                .then(|| s.string_lenient(2))
                .filter(|h| !h.is_empty());
            write(s, |o| o.person.dest_loophole = hole)
        }),
    )
    .function("idle_min_time", f!(|s| cover_time(s, 0)))
    .function("idle_max_time", f!(|s| cover_time(s, 1)))
    .function("lookout_min_time", f!(|s| cover_time(s, 2)))
    .function("lookout_max_time", f!(|s| cover_time(s, 3)))
    .function("set_smart_cover_target", f!(set_smart_cover_target))
    .function(
        "set_smart_cover_target_selector",
        f!(set_smart_cover_target_selector),
    )
    .function(
        "set_smart_cover_target_idle",
        f!(|s| write(s, |o| o.person.smart_cover_substate = 0)),
    )
    .function(
        "set_smart_cover_target_lookout",
        f!(|s| write(s, |o| o.person.smart_cover_substate = 1)),
    )
    .function(
        "set_smart_cover_target_fire",
        f!(|s| write(s, |o| o.person.smart_cover_substate = 2)),
    )
    .function(
        "set_smart_cover_target_fire_no_lookout",
        f!(|s| write(s, |o| o.person.smart_cover_substate = 3)),
    )
    .function(
        "set_smart_cover_target_default",
        f!(|s| {
            let v = s.boolean(2);
            write(s, |o| o.person.smart_cover_default = v)
        }),
    )
    .function("suitable_smart_cover", f!(suitable_smart_cover))
    .function(
        "in_current_loophole_fov",
        f!(|s| current_loophole_check(s, true)),
    )
    .function(
        "in_current_loophole_range",
        f!(|s| current_loophole_check(s, false)),
    )
    .function("in_loophole_fov", f!(|s| named_loophole_check(s, true)))
    .function("in_loophole_range", f!(|s| named_loophole_check(s, false)))
    .function(
        "wounded",
        f!(|s| {
            if s.top() >= 2 {
                let v = s.boolean(2);
                write(s, |o| o.person.wounded = v)
            } else {
                boolean(s, read(s, |o| o.person.wounded)?)
            }
        }),
    )
}

fn set_relation(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let Some(target) = object_arg(stack, 3) else {
        return Ok(0);
    };
    let Some(alife) = core.alife() else {
        return Ok(0);
    };
    let (from, to) = (
        object.try_borrow().map_err(q)?.desc.id,
        target.try_borrow().map_err(q)?.desc.id,
    );
    // `ALife::ERelationType`: `friend = 0`, `neutral = 1`, `enemy = 2`.
    let wanted = match int(stack, 2) {
        0 => 5000,
        1 => 0,
        2 => -5000,
        other => other,
    };
    let community = alife.community_of(from);
    let relation = alife.with_communities(core, |table| {
        table.relation(community, alife.community_of(to))
    });
    alife.set_goodwill(
        core,
        from,
        to,
        wanted
            .wrapping_sub(alife.community_goodwill(community, to))
            .wrapping_sub(relation),
    );
    Ok(0)
}

fn find_smart_cover_object(core: &Core, name: &str) -> Option<ObjectRef> {
    if name.is_empty() {
        return None;
    }
    core.objects
        .borrow()
        .values()
        .find(|obj| obj.try_borrow().is_ok_and(|o| o.desc.name == name))
        .cloned()
}

fn set_dest_smart_cover(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let next = (stack.top() >= 2 && !matches!(stack.value(2), Value::Nil))
        .then(|| stack.string_lenient(2))
        .filter(|n| !n.is_empty());
    let cover_pos = next
        .as_deref()
        .and_then(|name| find_smart_cover_object(core, name))
        .and_then(|cov| cov.try_borrow().ok().map(|c| c.position()));
    let mut o = object.try_borrow_mut().map_err(q)?;
    match next {
        Some(name) => {
            let near = cover_pos.is_some_and(|cp| o.position().distance_to_xz(cp) <= 1.5);
            if o.person.dest_smart_cover.as_deref() != Some(name.as_str()) {
                o.person.dest_smart_cover = Some(name);
                o.person.in_smart_cover = near;
                o.person.path_completed = near;
            }
        }
        None => {
            o.person.dest_smart_cover = None;
            o.person.in_smart_cover = false;
        }
    }
    Ok(0)
}

fn get_dest_smart_cover(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let name = object
        .try_borrow()
        .map_err(q)?
        .person
        .dest_smart_cover
        .clone();
    match name.and_then(|n| find_smart_cover_object(core, &n)) {
        Some(cov) => {
            stack.push_object(ObjectHandle(cov))?;
            Ok(1)
        }
        None => nil(stack),
    }
}

fn cover_time(stack: &mut Stack, which: u8) -> Result<i32, String> {
    if stack.top() >= 2 {
        let v = stack.number_lenient(2) as f32;
        return write(stack, |o| match which {
            0 => o.person.idle_min_time = v,
            1 => o.person.idle_max_time = v,
            2 => o.person.lookout_min_time = v,
            _ => o.person.lookout_max_time = v,
        });
    }
    let v = read(stack, |o| match which {
        0 => o.person.idle_min_time,
        1 => o.person.idle_max_time,
        2 => o.person.lookout_min_time,
        _ => o.person.lookout_max_time,
    })?;
    number(stack, f64::from(v))
}

fn set_smart_cover_target(stack: &mut Stack) -> Result<i32, String> {
    let target = if stack.top() < 2 || matches!(stack.value(2), Value::Nil) {
        SmartCoverTarget::None
    } else if let Ok(pos) = stack.get::<Fvector>(2) {
        SmartCoverTarget::Pos(pos)
    } else if let Some(obj) = object_arg(stack, 2) {
        SmartCoverTarget::Obj(obj.try_borrow().map_err(q)?.desc.id)
    } else {
        SmartCoverTarget::None
    };
    write(stack, |o| o.person.smart_cover_target = target)
}

fn set_smart_cover_target_selector(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let l = stack.l;
    // SAFETY: `l` is the live Lua state of this call.
    let next = unsafe {
        if stack.top() >= 2 && lua_isfunction(l, 2) {
            lua_pushvalue(l, 2);
            let fn_ref = luaL_ref(l, LUA_REGISTRYINDEX);
            let obj_ref = if stack.top() >= 3 && !lua_isnil(l, 3) && lua_type(l, 3) != -1 {
                lua_pushvalue(l, 3);
                Some(luaL_ref(l, LUA_REGISTRYINDEX))
            } else {
                None
            };
            Some((fn_ref, obj_ref))
        } else {
            None
        }
    };
    let prev = object
        .try_borrow_mut()
        .map_err(q)?
        .person
        .smart_cover_target_selector
        .replace_or_clear(next);
    if let Some((fn_ref, obj_ref)) = prev {
        let l = core.state();
        // SAFETY: releasing previous registry refs owned by `object`.
        unsafe {
            luaL_unref(l, LUA_REGISTRYINDEX, fn_ref);
            if let Some(obj_ref) = obj_ref {
                luaL_unref(l, LUA_REGISTRYINDEX, obj_ref);
            }
        }
    }
    Ok(0)
}

fn suitable_smart_cover(stack: &mut Stack) -> Result<i32, String> {
    let (core, _) = this_core(stack)?;
    let Some(cov) = object_arg(stack, 2) else {
        return boolean(stack, false);
    };
    let id = cov.try_borrow().map_err(q)?.desc.id;
    let is_cover = core
        .alife()
        .and_then(|al| al.object(id))
        .is_some_and(|so| so.borrow().kind.is(Kind::SmartCover));
    boolean(stack, is_cover)
}

fn loophole_matches(core: &Core, cover_name: &str, pos: Fvector, check_fov: bool) -> bool {
    let Some(cov) = find_smart_cover_object(core, cover_name) else {
        return false;
    };
    let (cp, dir) = {
        let Ok(c) = cov.try_borrow() else {
            return false;
        };
        (c.position(), c.direction())
    };
    let dx = pos.x - cp.x;
    let dz = pos.z - cp.z;
    let dist_sq = dx * dx + dz * dz;
    if !check_fov {
        return dist_sq <= 90.0 * 90.0;
    }
    if dist_sq < 1e-4 {
        return true;
    }
    let f_len = (dir.x * dir.x + dir.z * dir.z).sqrt();
    if f_len < 1e-4 {
        return dist_sq <= 90.0 * 90.0;
    }
    let dist = dist_sq.sqrt();
    dist <= 90.0 && ((dx * dir.x + dz * dir.z) / (dist * f_len)) >= -0.35
}

fn current_loophole_check(stack: &mut Stack, check_fov: bool) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let Ok(pos) = stack.get::<Fvector>(2) else {
        return boolean(stack, false);
    };
    let cover = object
        .try_borrow()
        .map_err(q)?
        .person
        .dest_smart_cover
        .clone();
    let ok = cover
        .as_deref()
        .is_some_and(|name| loophole_matches(core, name, pos, check_fov));
    boolean(stack, ok)
}

fn named_loophole_check(stack: &mut Stack, check_fov: bool) -> Result<i32, String> {
    let (core, _) = this_core(stack)?;
    let cover_name = stack.string_lenient(2);
    let Ok(pos) = stack.get::<Fvector>(4) else {
        return boolean(stack, false);
    };
    boolean(stack, loophole_matches(core, &cover_name, pos, check_fov))
}

fn character_rank(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let id = object.borrow().desc.id;
    let rank = trader_of(core, id).map_or(0, |trader| trader.borrow().trader.rank);
    number(stack, f64::from(rank))
}

trait OptionReplaceOrClearExt<T> {
    fn replace_or_clear(&mut self, next: Option<T>) -> Option<T>;
}

impl<T> OptionReplaceOrClearExt<T> for Option<T> {
    fn replace_or_clear(&mut self, next: Option<T>) -> Option<T> {
        std::mem::replace(self, next)
    }
}

macro_rules! register_memory_class {
    ($lua:expr_2021, $ty:ty, $name:literal) => {
        $lua.class::<$ty>($name)
            .property(
                "level_time",
                f!(|s| {
                    let v = s.with(1, |m: &$ty| m.0.level_time).map_err(q)?;
                    number(s, f64::from(v))
                }),
                None,
            )
            .property(
                "last_level_time",
                f!(|s| {
                    let v = s.with(1, |m: &$ty| m.0.last_level_time).map_err(q)?;
                    number(s, f64::from(v))
                }),
                None,
            )
            .property(
                "object_info",
                f!(|s| {
                    let p = s.with(1, |m: &$ty| m.0.object_pos).map_err(q)?;
                    s.push_object(p)?;
                    Ok(1)
                }),
                None,
            )
            .property(
                "self_info",
                f!(|s| {
                    let p = s.with(1, |m: &$ty| m.0.self_pos).map_err(q)?;
                    s.push_object(p)?;
                    Ok(1)
                }),
                None,
            )
            .function(
                "object",
                f!(|s| {
                    let obj = s.with(1, |m: &$ty| m.0.object.clone()).map_err(q)?;
                    match obj {
                        Some(obj) => s.push_object(ObjectHandle(obj))?,
                        None => s.push(&Value::Nil),
                    }
                    Ok(1)
                }),
            )
    };
}

/// Registers the people's own classes: `CSightParams`, `MonsterHitInfo`,
/// `danger_object`, and the memory object classes.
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
        .property(
            "who",
            f!(|s| {
                let who = s.with(1, |h: &MonsterHitInfo| h.who.clone()).map_err(q)?;
                match who {
                    Some(who) => s.push_object(ObjectHandle(who))?,
                    None => s.push(&Value::Nil),
                }
                Ok(1)
            }),
            None,
        )
        .property(
            "time",
            f!(|s| {
                let t = s.with(1, |h: &MonsterHitInfo| h.time).map_err(q)?;
                number(s, f64::from(t))
            }),
            None,
        )
        .property(
            "direction",
            f!(|s| {
                let d = s.with(1, |h: &MonsterHitInfo| h.direction).map_err(q)?;
                s.push_object(d)?;
                Ok(1)
            }),
            None,
        )
        .register()?;
    lua.class::<ScriptDangerObject>("danger_object")
        .constant("bullet_ricochet", 0.0)
        .constant("attack_sound", 1.0)
        .constant("entity_attacked", 2.0)
        .constant("entity_death", 3.0)
        .constant("entity_corpse", 4.0)
        .constant("attacked", 5.0)
        .constant("grenade", 6.0)
        .constant("enemy_sound", 7.0)
        .constant("visual", 0.0)
        .constant("sound", 1.0)
        .constant("hit", 2.0)
        .function(
            "type",
            f!(|s| {
                let t = s
                    .with(1, |d: &ScriptDangerObject| d.danger_type)
                    .map_err(q)?;
                number(s, f64::from(t))
            }),
        )
        .function(
            "perceive_type",
            f!(|s| {
                let t = s
                    .with(1, |d: &ScriptDangerObject| d.perceive_type)
                    .map_err(q)?;
                number(s, f64::from(t))
            }),
        )
        .function(
            "time",
            f!(|s| {
                let t = s.with(1, |d: &ScriptDangerObject| d.time).map_err(q)?;
                number(s, f64::from(t))
            }),
        )
        .function(
            "position",
            f!(|s| {
                let p = s.with(1, |d: &ScriptDangerObject| d.position).map_err(q)?;
                s.push_object(p)?;
                Ok(1)
            }),
        )
        .function(
            "object",
            f!(|s| {
                let obj = s
                    .with(1, |d: &ScriptDangerObject| d.object.clone())
                    .map_err(q)?;
                match obj {
                    Some(obj) => s.push_object(ObjectHandle(obj))?,
                    None => s.push(&Value::Nil),
                }
                Ok(1)
            }),
        )
        .function(
            "dependent_object",
            f!(|s| {
                let obj = s
                    .with(1, |d: &ScriptDangerObject| d.dependent.clone())
                    .map_err(q)?;
                match obj {
                    Some(obj) => s.push_object(ObjectHandle(obj))?,
                    None => s.push(&Value::Nil),
                }
                Ok(1)
            }),
        )
        .function(
            "__eq",
            f!(|s| {
                let a = s
                    .with(1, |d: &ScriptDangerObject| {
                        (
                            d.danger_type,
                            d.object
                                .as_ref()
                                .and_then(|o| o.try_borrow().ok().map(|x| x.desc.id)),
                        )
                    })
                    .map_err(q)?;
                let b = s
                    .with(2, |d: &ScriptDangerObject| {
                        (
                            d.danger_type,
                            d.object
                                .as_ref()
                                .and_then(|o| o.try_borrow().ok().map(|x| x.desc.id)),
                        )
                    })
                    .map_err(q)?;
                boolean(s, a == b)
            }),
        )
        .register()?;
    register_memory_class!(lua, VisibleMemoryObject, "visible_memory_object").register()?;
    register_memory_class!(lua, SoundMemoryObject, "sound_memory_object")
        .property(
            "power",
            f!(|s| {
                let v = s.with(1, |m: &SoundMemoryObject| m.0.amount).map_err(q)?;
                number(s, f64::from(v))
            }),
            None,
        )
        .function(
            "type",
            f!(|s| {
                let v = s
                    .with(1, |m: &SoundMemoryObject| m.0.sound_type)
                    .map_err(q)?;
                number(s, f64::from(v))
            }),
        )
        .register()?;
    register_memory_class!(lua, HitMemoryObject, "hit_memory_object")
        .property(
            "amount",
            f!(|s| {
                let v = s.with(1, |m: &HitMemoryObject| m.0.amount).map_err(q)?;
                number(s, f64::from(v))
            }),
            None,
        )
        .property(
            "bone_index",
            f!(|s| {
                let v = s.with(1, |m: &HitMemoryObject| m.0.bone_index).map_err(q)?;
                number(s, f64::from(v))
            }),
            None,
        )
        .property(
            "direction",
            f!(|s| {
                let d = s.with(1, |m: &HitMemoryObject| m.0.direction).map_err(q)?;
                s.push_object(d)?;
                Ok(1)
            }),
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
                position: [3.0, 0.0, 4.0],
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

    #[test]
    fn perception_enemy_callbacks_and_memories_work() {
        let mut engine = game();
        // Move the actor in front of the dog (which stands at (3, 0, 4) facing +Z).
        let seen = run(
            &mut engine,
            "actor:set_actor_position(vector():set(3, 0, 12))
             local vis = 0
             for m in dog:memory_visible_objects() do
                 if m:object():id() == 0 then vis = vis + 1 end
             end
             local be1 = dog:best_enemy() and dog:best_enemy():id() or -1
             dog:set_enemy_callback(function(o, e) return false end)
             local be2 = dog:best_enemy()
             dog:set_enemy_callback()
             dog:enable_memory_object(actor, false)
             local be3 = dog:best_enemy()
             dog:enable_memory_object(actor, true)
             local h = hit()
             h.power = 0.1
             h.draftsman = actor
             dog:hit(h)
             local hits = 0
             for m in dog:memory_hit_objects() do
                 if m:object():id() == 0 then hits = hits + 1 end
             end
             return dog:see(actor), vis, be1, be2, be3, dog:who_hit_name(), dog:get_monster_hit_info().who:id(), hits",
        );
        assert_eq!(
            seen,
            vec![
                Value::Bool(true),
                Value::Number(1.0),
                Value::Number(0.0),
                Value::Nil,
                Value::Nil,
                Value::Str("actor".into()),
                Value::Number(0.0),
                Value::Number(1.0),
            ]
        );
    }

    #[test]
    fn clear_sky_smart_covers_torso_and_faction_war_work() {
        let (mut engine, log) = engine(&[
            (
                "configs/system.ltx",
                "[actor]\nclass = O_ACTOR\n[stalker]\nclass = AI_STL\n[smart_cover]\nclass = SMRTCOVR\n[game_relations]\nattitude_neutal_threshold = -400\nattitude_friend_threshold = 500\ncommunities = actor, 0, stalker, 1, csky, 2, bandit, 3\n",
            ),
            ("configs/alife.ltx", "[alife]\n"),
            (
                "scripts/_g.script",
                "function start_game_callback() end\n\
                 pda = {\n\
                     fill_faction_state = function(st)\n\
                         st.name = 'Name_' .. st.faction_id\n\
                         st.icon_big = st.faction_id .. '_big'\n\
                         st.member_count = 12\n\
                         st.resource = 40\n\
                         st.power = st.faction_id == 'csky' and 90 or 50\n\
                         st.war_state1 = 'stage_1'\n\
                         st.actor_goodwill = 750\n\
                     end,\n\
                     get_max_member_count = function() return 20 end,\n\
                     get_max_resource = function() return 80 end,\n\
                     get_max_power = function() return 100 end,\n\
                     get_stat = function(i) return 'stat_' .. tostring(i) end,\n\
                 }\n",
            ),
        ]);
        engine.start();
        assert_eq!(engine.start_game(), Ok(()), "{:?}", log.borrow());
        engine
            .lua()
            .run_str(
                "local st = alife():create('stalker', vector():set(3, 0, 4), 0, 0)\n\
                 st:o_torso().yaw = 1.25\n\
                 local cov = alife():create('smart_cover', vector():set(3, 0, 4.5), 0, 0)",
            )
            .unwrap();
        for (id, name, sec, pos) in [
            (0u16, "actor", "actor", [0.0, 0.0, 0.0]),
            (1u16, "npc1", "stalker", [3.0, 0.0, 4.0]),
            (2u16, "cov1", "smart_cover", [3.0, 0.0, 4.5]),
        ] {
            engine
                .spawn_object(ObjectSpawn {
                    id,
                    name: name.into(),
                    section: sec.into(),
                    position: pos,
                    direction: [0.0, 0.0, 1.0],
                    ..ObjectSpawn::default()
                })
                .unwrap();
        }
        let res = engine
            .lua()
            .run_str(
                "local actor = level.object_by_id(0)\n\
                 local npc = level.object_by_id(1)\n\
                 local cov = level.object_by_id(2)\n\
                 local se_npc = alife():object(1)\n\
                 npc:set_relation(2, actor)\n\
                 local rel_enemy = npc:relation(actor)\n\
                 npc:set_relation(0, actor)\n\
                 local rel_friend = npc:relation(actor)\n\
                 npc:use_smart_covers_only(true)\n\
                 npc:idle_min_time(1.5)\n\
                 npc:lookout_max_time(3.5)\n\
                 npc:set_dest_smart_cover('cov1')\n\
                 npc:set_dest_loophole('lh_1')\n\
                 npc:set_smart_cover_target_fire()\n\
                 npc:set_smart_cover_target(vector():set(3, 0, 20))\n\
                 return math.floor(se_npc:o_torso().x * 100 + 0.5), rel_enemy, rel_friend, \
                        npc:in_smart_cover(), npc:get_dest_smart_cover_name(), \
                        npc:suitable_smart_cover(cov), \
                        npc:in_current_loophole_fov(vector():set(3, 0, 20)), \
                        npc:idle_min_time(), npc:lookout_max_time()",
            )
            .unwrap();
        assert_eq!(
            res,
            vec![
                Value::Number(125.0),
                Value::Number(2.0),
                Value::Number(0.0),
                Value::Bool(true),
                Value::Str("cov1".into()),
                Value::Bool(true),
                Value::Bool(true),
                Value::Number(1.5),
                Value::Number(3.5),
            ]
        );
        let fw = engine.core().query_faction_war().expect("faction war view");
        assert_eq!(fw.max_power, 100.0);
        assert_eq!(fw.ranking_factions.first().unwrap().faction_id, "csky");
        assert_eq!(fw.stats[3], "stat_3");
    }
}
