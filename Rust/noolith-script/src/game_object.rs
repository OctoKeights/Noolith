//! The objects of the level, the port of `GameObject.h` and the engine's part
//! of `ScriptObjects.cpp` (OpenXRay xrGame: script_game_object*.cpp,
//! script_binder*.cpp and GameObject.cpp).
//!
//! It has an object and its script binder, an object coming into the level
//! (bound to its section's `script_binding`, then its binder's `reload`,
//! `reinit` and `net_spawn`), its frame, its going, the scripts' callbacks, and
//! the people and monsters the simulator brings onto the level, run by X-Ray's
//! object scheduler. What the scripts see of them is in `exports_objects`.

use crate::alife::{Arg, Given, Wanted};
use crate::engine::{Core, LogLevel};
use crate::ffi::*;
use crate::math::Fvector;
use crate::server_objects::Kind;
use crate::state::Stack;
use noolith_data::ai_graph::{INVALID_GAME_VERTEX, INVALID_VERTEX};
use noolith_data::game::post_process::{
    PostProcessAnimation, PostProcessEffectors, PostProcessInfo,
};
use noolith_data::scheduler::Scheduled;
use noolith_data::text::lower;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::c_int;
use std::rc::Rc;

/// What a level object is when it comes into the level. X-Ray space: metres, x
/// right, y up and z forward.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectSpawn {
    pub id: u16,
    /// Such as "actor" or "zat_stalker_123".
    pub name: String,
    /// Its system.ltx section, such as "actor".
    pub section: String,
    /// Its script clsid.
    pub clsid: i32,
    pub position: [f32; 3],
    pub direction: [f32; 3],
}

impl Default for ObjectSpawn {
    fn default() -> ObjectSpawn {
        ObjectSpawn {
            id: 0,
            name: String::new(),
            section: String::new(),
            clsid: -1,
            position: [0.0; 3],
            direction: [0.0, 0.0, 1.0],
        }
    }
}

/// A callback the scripts set on an object: the function and, for a method, its
/// object (both held in the state's registry).
#[derive(Clone, Copy)]
struct ScriptCallback {
    function: c_int,
    object: Option<c_int>,
}

/// An object of the level as the engine keeps it (`CScriptGameObject` over its
/// `CGameObject`).
pub struct GameObject {
    pub desc: ObjectSpawn,
    /// The script binder (`object_binder`), held in the state's registry.
    binder: Option<c_int>,
    callbacks: BTreeMap<i32, ScriptCallback>,
    pub binder_failed: bool,
    /// A script's action or evaluator stopped with an error.
    pub planner_failed: bool,
    /// `motivation_action_manager`: a person's planner (`CStalkerPlanner`, set up
    /// as it comes into the level), which its scripts' logic is added to.
    pub motivation: Option<Rc<crate::planner::ScriptPlanner>>,
    pub dead: bool,
    /// `CAI_Stalker`'s sniper update rate: the scheduler's shortest interval.
    pub sniper_update_rate: bool,
    /// `invulnerable` (`CCustomMonster`'s): hits do it no harm. It is kept for the
    /// host to read.
    pub invulnerable: bool,
    // The space restrictions (`CRestrictedObject`): names, comma-separated.
    pub base_out_restrictions: String,
    pub base_in_restrictions: String,
    pub out_restrictions: String,
    pub in_restrictions: String,
    pub take_items_enabled: bool,
    pub can_select_weapon: bool,
    pub talk_enabled: bool,
    pub break_talk_allowed: bool,
    pub trade_enabled: bool,
    pub start_dialog: String,
    pub tip_text: String,
    // The conditions of someone who isn't the player.
    pub psy_health: f32,
    pub power: f32,
    pub radiation: f32,
    pub bleeding: f32,
    pub morale: f32,
    pub sympathy: f32,
    /// What a person's scripts ask of its movement, sight, animations and weapon.
    pub person: PersonState,
    // The NPC sound player (`CSoundPlayer`).
    pub sound_prefix: String,
    pub sounds: BTreeMap<u32, Rc<Vec<String>>>,
    pub sound_mask: u32,
    pub playing_sounds: Vec<PlayingSound>,
    pub death_sound_enabled: bool,
    pub world: crate::exports_world::WorldObjectState,
    /// Cached Lua `ObjectHandle` userdata registry ref (`LUA_NOREF` when unset).
    pub(crate) lua_ref: std::cell::Cell<c_int>,
    /// Cached `(position, level_vertex_id, game_vertex_id)`.
    pub(crate) cached_vertices: std::cell::Cell<Option<([f32; 3], u32, u16)>>,
    /// Cached `RestrictorShapes` for `game_object:inside`.
    pub(crate) restrictor_shapes: RefCell<Option<noolith_data::game::shapes::RestrictorShapes>>,
}

/// A script animation still to play
/// (`CStalkerAnimationManager::add_script_animation`).
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptAnimation {
    pub name: String,
    pub hand_usage: bool,
    pub use_movement_controller: bool,
}

/// Target passed to `game_object:set_smart_cover_target`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SmartCoverTarget {
    #[default]
    None,
    Pos(Fvector),
    Obj(u16),
}

/// `CStalkerMovementManager`'s, `CSightManager`'s and `CObjectHandler`'s state
/// as the scripts set it: the states asked for are the states it's in.
#[derive(Clone, Debug, PartialEq)]
pub struct PersonState {
    /// `MonsterSpace::EBodyState`: crouch 0 and stand 1.
    pub body_state: i32,
    /// `EMovementType`: walk 0, run 1 and stand 2.
    pub movement_type: i32,
    /// `EMentalState`: danger 0, free 1 and panic 2.
    pub mental_state: i32,
    /// `MovementManager::EPathType`: game 0, level 1, patrol 2 and none 3.
    pub path_type: i32,
    /// `DetailPathManager::EDetailPathType`.
    pub detail_path_type: i32,
    pub dest_level_vertex: u32,
    pub dest_game_vertex: u16,
    /// `CInventory::m_iActiveSlot` (`NO_ACTIVE_SLOT`).
    pub active_slot: u32,
    pub desired_position: Option<Fvector>,
    pub desired_direction: Option<Fvector>,
    pub patrol_path: String,
    /// `PatrolPathManager`'s start and route types.
    pub patrol_start: i32,
    pub patrol_route: i32,
    pub patrol_random: bool,
    pub movement_enabled: bool,
    /// `SightManager::ESightType`: the current direction.
    pub sight_type: i32,
    pub sight_vector: Fvector,
    pub sight_object: u16,
    pub sight_torso: bool,
    /// `MonsterSpace::EObjectAction`.
    pub item_action: i32,
    pub item_object: u16,
    /// The script animations still to play, with the first playing.
    pub animations: Vec<ScriptAnimation>,
    pub anim_remaining_ms: u32,
    pub current_point_index: u32,
    pub path_completed: bool,
    /// Registry references `(function, optional self_object)` set by `set_enemy_callback`.
    pub enemy_callback: Option<(c_int, Option<c_int>)>,
    /// Object IDs disabled in memory via `enable_memory_object(obj, false)`.
    pub disabled_memories: std::collections::BTreeSet<u16>,
    /// Object IDs made visible via `make_object_visible_somewhen`, mapped to `time_global()`.
    pub forced_visible: std::collections::BTreeMap<u16, u32>,
    pub next_shot_ms: u32,
    pub danger_until_ms: u32,
    pub danger_pos: Fvector,
    pub danger_type: i32,
    pub danger_who: u16,
    // Smart cover and loophole state (`CAI_Stalker` / `stalker_movement_manager_smart_cover`).
    pub dest_smart_cover: Option<String>,
    pub dest_loophole: Option<String>,
    pub in_smart_cover: bool,
    pub use_smart_covers_only: bool,
    pub loophole_direction_distance: f32,
    pub idle_min_time: f32,
    pub idle_max_time: f32,
    pub lookout_min_time: f32,
    pub lookout_max_time: f32,
    pub smart_cover_target: SmartCoverTarget,
    pub smart_cover_target_selector: Option<(c_int, Option<c_int>)>,
    pub smart_cover_substate: u8,
    pub smart_cover_default: bool,
    pub wounded: bool,
}

impl Default for PersonState {
    fn default() -> PersonState {
        PersonState {
            body_state: 1,
            movement_type: 2,
            mental_state: 1,
            path_type: 1,
            detail_path_type: 1,
            dest_level_vertex: 0xFFFF_FFFF,
            dest_game_vertex: 0xFFFF,
            active_slot: 0xFFFF_FFFF,
            desired_position: None,
            desired_direction: None,
            patrol_path: String::new(),
            patrol_start: 0,
            patrol_route: 0,
            patrol_random: false,
            movement_enabled: true,
            sight_type: 0,
            sight_vector: Fvector::default(),
            sight_object: 0xFFFF,
            sight_torso: false,
            item_action: -1,
            item_object: 0xFFFF,
            animations: Vec::new(),
            anim_remaining_ms: 0,
            current_point_index: 0xFFFF_FFFF,
            path_completed: true,
            enemy_callback: None,
            disabled_memories: std::collections::BTreeSet::new(),
            forced_visible: std::collections::BTreeMap::new(),
            next_shot_ms: 0,
            danger_until_ms: 0,
            danger_pos: Fvector::default(),
            danger_type: 1,
            danger_who: 0xFFFF,
            dest_smart_cover: None,
            dest_loophole: None,
            in_smart_cover: false,
            use_smart_covers_only: false,
            loophole_direction_distance: 4.0,
            idle_min_time: 0.0,
            idle_max_time: 0.0,
            lookout_min_time: 0.0,
            lookout_max_time: 0.0,
            smart_cover_target: SmartCoverTarget::None,
            smart_cover_target_selector: None,
            smart_cover_substate: 0,
            smart_cover_default: false,
            wounded: false,
        }
    }
}

/// A sound someone is saying, or is about to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayingSound {
    pub handle: u32,
    pub stop_time: u32,
    pub start_time: u32,
}

/// A level object as the engine and the scripts share it.
pub type ObjectRef = Rc<RefCell<GameObject>>;

impl GameObject {
    pub fn new(desc: ObjectSpawn) -> GameObject {
        GameObject {
            desc,
            binder: None,
            callbacks: BTreeMap::new(),
            binder_failed: false,
            planner_failed: false,
            motivation: None,
            dead: false,
            sniper_update_rate: false,
            invulnerable: false,
            base_out_restrictions: String::new(),
            base_in_restrictions: String::new(),
            out_restrictions: String::new(),
            in_restrictions: String::new(),
            take_items_enabled: true,
            can_select_weapon: true,
            talk_enabled: false,
            break_talk_allowed: true,
            trade_enabled: true,
            start_dialog: String::new(),
            tip_text: String::new(),
            psy_health: 1.0,
            power: 1.0,
            radiation: 0.0,
            bleeding: 0.0,
            morale: 1.0,
            sympathy: 0.0,
            person: PersonState::default(),
            sound_prefix: String::new(),
            sounds: BTreeMap::new(),
            sound_mask: 0,
            playing_sounds: Vec::new(),
            death_sound_enabled: true,
            world: crate::exports_world::WorldObjectState::default(),
            lua_ref: std::cell::Cell::new(LUA_NOREF),
            cached_vertices: std::cell::Cell::new(None),
            restrictor_shapes: RefCell::new(None),
        }
    }

    pub fn position(&self) -> Fvector {
        Fvector::new(
            self.desc.position[0],
            self.desc.position[1],
            self.desc.position[2],
        )
    }

    pub fn direction(&self) -> Fvector {
        Fvector::new(
            self.desc.direction[0],
            self.desc.direction[1],
            self.desc.direction[2],
        )
    }

    pub fn has_binder(&self) -> bool {
        self.binder.is_some()
    }

    pub fn has_callback(&self, kind: i32) -> bool {
        self.callbacks.contains_key(&kind)
    }
}

/// `level.add_pp_effector` and the rest: the post-process effectors the scripts
/// have on, by their ids (`CActorCameraManager`'s pp effectors).
#[derive(Default)]
pub struct PostEffectorStore {
    pub playing: PostProcessEffectors,
    /// By lower-case name. `None` for not there.
    files: BTreeMap<String, Option<Rc<PostProcessAnimation>>>,
    time: f32,
    pub night_vision: bool,
}

impl Core {
    /// Pushes a level object for the scripts (a `game_object`).
    pub fn push_game_object(&self, object: &ObjectRef) {
        let l = self.state();
        if let Ok(o) = object.try_borrow() {
            let r = o.lua_ref.get();
            if r >= 0 {
                // SAFETY: `l` is the engine's Lua state; `r` is owned by `object`.
                unsafe { lua_rawgeti(l, LUA_REGISTRYINDEX, r) };
                return;
            }
        }
        let mut stack = Stack { l };
        if stack
            .push_object(crate::exports_objects::ObjectHandle(object.clone()))
            .is_err()
        {
            // SAFETY: the engine's own Lua state, which lives as long as the engine does.
            unsafe { lua_pushnil(l) };
            return;
        }
        if let Ok(o) = object.try_borrow() {
            // SAFETY: `l` is the engine's Lua state; top holds the newly pushed `ObjectHandle`.
            let r = unsafe {
                lua_pushvalue(l, -1);
                luaL_ref(l, LUA_REGISTRYINDEX)
            };
            o.lua_ref.set(r);
        }
    }

    pub fn find_object(&self, id: u16) -> Option<ObjectRef> {
        self.objects.borrow().get(&id).cloned()
    }

    /// `CScriptGameObject::alive`: not dead on the level, and its server object's
    /// health above nought.
    pub fn object_alive(&self, object: &GameObject) -> bool {
        if object.dead {
            return false;
        }
        let creature = self
            .alife()
            .filter(|_| object.desc.id != 0)
            .and_then(|alife| alife.object(object.desc.id));
        creature.is_none_or(|creature| {
            let c = creature.borrow();
            !c.kind.is(Kind::Creature) || c.health > 0.0
        })
    }

    fn resolve_object_vertices(&self, object: &GameObject) -> (u32, u16) {
        let pos = object.desc.position;
        if let Some((cached_pos, lv, gv)) = object.cached_vertices.get()
            && cached_pos == pos
        {
            return (lv, gv);
        }
        let level = self.level_name();
        if level.is_empty() {
            return (INVALID_VERTEX, INVALID_GAME_VERTEX);
        }
        let mut graphs = self.graphs().borrow_mut();
        let lv = graphs
            .level(&level)
            .map_or(INVALID_VERTEX, |graph| graph.vertex_near(&pos));
        let gv = graphs.game_vertex_at(&level, &pos);
        object.cached_vertices.set(Some((pos, lv, gv)));
        (lv, gv)
    }

    pub fn object_level_vertex(&self, object: &GameObject) -> u32 {
        self.resolve_object_vertices(object).0
    }

    pub fn object_game_vertex(&self, object: &GameObject) -> u16 {
        self.resolve_object_vertices(object).1
    }

    /// `game_object:bind_object`: the binder at `index` of the stack is the
    /// object's from now on.
    pub(crate) fn bind_object(&self, object: &ObjectRef, index: c_int) {
        let l = self.state();
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        let binder = unsafe {
            lua_pushvalue(l, index);
            luaL_ref(l, LUA_REGISTRYINDEX)
        };
        if let Some(old) = object.borrow_mut().binder.replace(binder) {
            // SAFETY: the engine's own state, and a reference it took in that state's
            // registry.
            unsafe { luaL_unref(l, LUA_REGISTRYINDEX, old) };
        }
    }

    /// Lets go of the binder and the callbacks.
    fn clear_binder(&self, object: &ObjectRef) {
        self.clear_world_state(object);
        let (binder, lua_ref, callbacks, enemy_cb, cover_cb) = {
            let mut o = object.borrow_mut();
            (
                o.binder.take(),
                o.lua_ref.replace(LUA_NOREF),
                std::mem::take(&mut o.callbacks),
                o.person.enemy_callback.take(),
                o.person.smart_cover_target_selector.take(),
            )
        };
        let l = self.state();
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            if let Some(binder) = binder {
                luaL_unref(l, LUA_REGISTRYINDEX, binder);
            }
            if lua_ref >= 0 {
                luaL_unref(l, LUA_REGISTRYINDEX, lua_ref);
            }
            for callback in callbacks.values() {
                luaL_unref(l, LUA_REGISTRYINDEX, callback.function);
                if let Some(object) = callback.object {
                    luaL_unref(l, LUA_REGISTRYINDEX, object);
                }
            }
            for cb in [enemy_cb, cover_cb].into_iter().flatten() {
                luaL_unref(l, LUA_REGISTRYINDEX, cb.0);
                if let Some(obj_ref) = cb.1 {
                    luaL_unref(l, LUA_REGISTRYINDEX, obj_ref);
                }
            }
        }
    }

    /// Records a hit on `victim_id` in memory, alerts nearby online stalkers to
    /// danger, and fires `callback.hit` on the victim's `game_object` if online.
    pub fn notify_creature_hit(
        &self,
        victim_id: u16,
        power: f32,
        direction: [f32; 3],
        who_id: u16,
    ) {
        let now = self.host().time_global();
        let dir = Fvector::new(direction[0], direction[1], direction[2]);
        let Some(victim) = self.find_object(victim_id) else {
            return;
        };
        let victim_pos = {
            let Ok(mut v) = victim.try_borrow_mut() else {
                return;
            };
            v.world.last_hit_who = who_id;
            v.world.last_hit_time = now;
            v.world.last_hit_dir = dir;
            if who_id != 0xFFFF {
                v.person.danger_who = who_id;
                v.person.danger_type = 5; // danger_object.attacked
                v.person.danger_until_ms = now.wrapping_add(30_000);
                v.person.forced_visible.insert(who_id, now);
            }
            v.position()
        };
        let who_obj = (who_id != 0xFFFF)
            .then(|| self.find_object(who_id))
            .flatten();
        let attacker_pos = who_obj
            .as_ref()
            .and_then(|w| w.try_borrow().ok().map(|o| o.position()))
            .unwrap_or(victim_pos);
        if who_id != 0xFFFF {
            if let Ok(mut v) = victim.try_borrow_mut() {
                v.person.danger_pos = attacker_pos;
            }
            let online: Vec<ObjectRef> = self.objects.borrow().values().cloned().collect();
            for other in online {
                if let Ok(mut o) = other.try_borrow_mut()
                    && o.desc.id != 0
                    && o.desc.id != victim_id
                    && o.desc.id != who_id
                    && !o.dead
                    && o.position().distance_to(victim_pos) <= 45.0
                {
                    o.person.danger_who = who_id;
                    o.person.danger_pos = attacker_pos;
                    o.person.danger_type = 2; // danger_object.entity_attacked
                    o.person.danger_until_ms = now.wrapping_add(20_000);
                }
            }
        }
        let hit_cb = self.script_callback_id("hit");
        if hit_cb >= 0 && victim.try_borrow().is_ok_and(|o| o.has_callback(hit_cb)) {
            let push_dir = || {
                let _ = Stack { l: self.state() }.push_object(dir);
            };
            self.object_callback(
                &victim,
                hit_cb,
                &[
                    Arg::GameObject(Some(&victim)),
                    Arg::Number(f64::from(power)),
                    Arg::Push(&push_dir),
                    Arg::GameObject(who_obj.as_ref()),
                    Arg::Number(0.0),
                ],
            );
        }
    }

    /// `game_object:set_callback`: the function at `function` of the stack
    /// (anything else takes the callback off) and, for a method, its object at
    /// `this` (0 or nil for none).
    pub(crate) fn set_callback(&self, object: &ObjectRef, kind: i32, function: c_int, this: c_int) {
        let l = self.state();
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        let new = unsafe {
            if function != 0 && lua_isfunction(l, function) {
                lua_pushvalue(l, function);
                let function = luaL_ref(l, LUA_REGISTRYINDEX);
                let object = if this != 0 && !lua_isnil(l, this) && lua_type(l, this) != -1 {
                    lua_pushvalue(l, this);
                    Some(luaL_ref(l, LUA_REGISTRYINDEX))
                } else {
                    None
                };
                Some(ScriptCallback { function, object })
            } else {
                None
            }
        };
        let old = {
            let mut o = object.borrow_mut();
            match new {
                Some(new) => o.callbacks.insert(kind, new),
                None => o.callbacks.remove(&kind),
            }
        };
        if let Some(old) = old {
            // SAFETY: the engine's own state, and a reference it took in that state's
            // registry.
            unsafe {
                luaL_unref(l, LUA_REGISTRYINDEX, old.function);
                if let Some(object) = old.object {
                    luaL_unref(l, LUA_REGISTRYINDEX, object);
                }
            }
        }
    }

    /// Calls an object's callback of a kind, if the scripts set one. An error is
    /// logged.
    pub fn object_callback(&self, object: &ObjectRef, kind: i32, arguments: &[Arg]) {
        // Copies, as the callback may well set or take off callbacks itself.
        let Some(callback) = object.borrow().callbacks.get(&kind).copied() else {
            return;
        };
        let l = self.state();
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        let failed = unsafe {
            let top = lua_gettop(l);
            self.push_traceback(l);
            lua_rawgeti(l, LUA_REGISTRYINDEX, callback.function);
            let mut count = arguments.len() as c_int;
            if let Some(this) = callback.object {
                lua_rawgeti(l, LUA_REGISTRYINDEX, this);
                count += 1;
            }
            for argument in arguments {
                self.push_argument(argument);
            }
            let failed = if lua_pcall(l, count, 0, top + 1) != 0 {
                Some(Stack { l }.string_lenient(-1))
            } else {
                None
            };
            lua_settop(l, top);
            failed
        };
        if let Some(error) = failed {
            self.log(
                LogLevel::Error,
                &format!(
                    "The callback {kind} of {}: {error}",
                    object.borrow().desc.name
                ),
            );
        }
    }

    /// Returns a value of the scripts' callback table (`callback.death`), in the
    /// game's own numbering, or -1 if there is none.
    pub fn script_callback_id(&self, name: &str) -> i32 {
        let l = self.state();
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let top = lua_gettop(l);
            lua_getglobal(l, c"callback".as_ptr());
            let kind = lua_type(l, -1);
            let mut id = -1;
            if kind == LUA_TTABLE || kind == LUA_TUSERDATA {
                // The table is the engine's class, so reading a name it hasn't got is an error.
                lua_pushcclosure(l, protected_field, 0);
                lua_pushvalue(l, -2);
                let bytes = noolith_data::text::to_game_bytes(name);
                lua_pushlstring(l, bytes.as_ptr().cast(), bytes.len());
                if lua_pcall(l, 2, 1, 0) == 0 && lua_type(l, -1) == LUA_TNUMBER {
                    id = noolith_data::cpp::f64_to_i32(lua_tonumber(l, -1));
                }
            }
            lua_settop(l, top);
            id
        }
    }

    /// Calls a member of the object's binder by name (the script's version or the
    /// engine's).
    fn call_binder(
        &self,
        object: &ObjectRef,
        name: &str,
        arguments: &[Arg],
        wanted: Wanted,
    ) -> Result<Given, String> {
        let Some(binder) = object.borrow().binder else {
            return Ok(Given::Nothing);
        };
        self.call_member(
            // SAFETY: the engine's own state, and a reference kept in that state's
            // registry.
            &|| unsafe { lua_rawgeti(self.state(), LUA_REGISTRYINDEX, binder) },
            name,
            arguments,
            wanted,
        )
    }

    /// An object comes into the level. `CScriptBinder` binds it to its section's
    /// `script_binding` (the actor's is `bind_stalker.actor_init`), then its
    /// binder's `reload`, `reinit` and `net_spawn` run. Returns `None` if its id is
    /// taken (the object there stays) or its script refused to spawn it (it's
    /// destroyed then, as X-Ray does).
    pub fn spawn_object(&self, spawn: ObjectSpawn) -> Option<ObjectRef> {
        // An id that's taken stops X-Ray. Here the object that has it stays, and this
        // one doesn't come in.
        if let Some(existing) = self.find_object(spawn.id) {
            self.log(
                LogLevel::Error,
                &format!(
                    "Object {} can't come in: its id {} is {}'s",
                    spawn.name,
                    spawn.id,
                    existing.borrow().desc.name
                ),
            );
            return None;
        }
        let (id, name, section) = (spawn.id, spawn.name.clone(), spawn.section.clone());
        let object = Rc::new(RefCell::new(GameObject::new(spawn)));
        self.objects.borrow_mut().insert(id, object.clone());
        self.prepare_person(&object);
        // `CAI_Stalker::reload`: a person's brain is set up first, and its binder's
        // `reinit` adds to it.
        if self.is_stalker_section(&section) {
            match self.stalker_planner(&object) {
                Ok(planner) => object.borrow_mut().motivation = Some(planner),
                Err(error) => self.log(
                    LogLevel::Error,
                    &format!("The logic of {name} stopped: {error}"),
                ),
            }
        }
        let register_scheduled = |object: &ObjectRef| {
            if id != 0 {
                let o = object.borrow();
                if o.has_binder() || o.motivation.is_some() {
                    self.level_scheduler
                        .borrow_mut()
                        .register(u32::from(id), self.host().time_global());
                }
            }
        };
        // `CScriptBinder::reload`: the section's `script_binding` function, called with
        // the object.
        let Some(binding) = self
            .system_ini()
            .borrow()
            .read_string(&section, "script_binding")
            .map(str::to_string)
        else {
            register_scheduled(&object);
            return Some(object);
        };
        let l = self.state();
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let top = lua_gettop(l);
            lua_pushcclosure(l, crate::engine::traceback, 0);
            if !self.function_object(&binding, LUA_TFUNCTION) {
                self.log(
                    LogLevel::Error,
                    &format!("Cannot find the script binding {binding} of {name}"),
                );
                lua_settop(l, top);
                register_scheduled(&object);
                return Some(object);
            }
            self.push_game_object(&object);
            if lua_pcall(l, 1, 0, top + 1) != 0 {
                let error = Stack { l }.string_lenient(-1);
                self.log(LogLevel::Error, &error);
                lua_settop(l, top);
                register_scheduled(&object);
                return Some(object);
            }
            lua_settop(l, top);
        }
        // Then `reload(section)`, `reinit()` and `net_spawn()`, as
        // `CGameObject::net_Spawn` calls them.
        if !object.borrow().has_binder() {
            register_scheduled(&object);
            return Some(object);
        }
        register_scheduled(&object);
        let spawned = (|| -> Result<bool, String> {
            self.call_binder(&object, "reload", &[Arg::Text(&section)], Wanted::Nothing)?;
            self.call_binder(&object, "reinit", &[], Wanted::Nothing)?;
            // `net_spawn` gets the object's server object (the actor's `se_actor`), as from
            // the simulator. Saved binder bytes (`object_binder:load`) restore before
            // `net_spawn` runs.
            let server = self.alife().and_then(|alife| alife.object(id));
            if let Some(server_ref) = &server {
                let bytes = server_ref.borrow().script_data.clone();
                if !bytes.is_empty() {
                    let keep = id != 0
                        && matches!(
                            self.virtual_bool(server_ref, "keep_saved_data_anyway"),
                            Ok(true)
                        );
                    if !keep {
                        server_ref.borrow_mut().script_data.clear();
                    }
                    let reader = crate::net_packet::ScriptPacket(Rc::new(RefCell::new(
                        crate::net_packet::NetPacket::new(bytes),
                    )));
                    self.call_binder(&object, "load", &[Arg::Packet(&reader)], Wanted::Nothing)?;
                }
            }
            match self.call_binder(
                &object,
                "net_spawn",
                &[Arg::Object(server.as_ref())],
                Wanted::Bool,
            )? {
                Given::Bool(spawned) => Ok(spawned),
                _ => Ok(true),
            }
        })();
        let spawned = spawned.unwrap_or_else(|error| {
            self.log(LogLevel::Error, &format!("The script of {name}: {error}"));
            object.borrow_mut().binder_failed = true;
            true
        });
        if !spawned {
            // `CLevel::g_sv_Spawn`: an object that refuses to spawn is destroyed (its
            // `net_destroy` first).
            self.log(
                LogLevel::Warning,
                &format!("The script of {name} refused to spawn it."),
            );
            self.destroy_object(&object);
            return None;
        }
        Some(object)
    }

    /// Runs the binder's update. An error stops the object's script for good.
    fn binder_update(&self, object: &ObjectRef, delta_ms: u32) {
        if !object.borrow().has_binder() || object.borrow().binder_failed {
            return;
        }
        if let Err(error) = self.call_binder(
            object,
            "update",
            &[Arg::Number(f64::from(delta_ms))],
            Wanted::Nothing,
        ) {
            self.log(
                LogLevel::Error,
                &format!(
                    "The script of {} stopped: {error}",
                    object.borrow().desc.name
                ),
            );
            // X-Ray would stop here. The level goes on without it.
            object.borrow_mut().binder_failed = true;
        }
    }

    /// Runs a frame of the object (its binder's update, X-Ray's `shedule_Update`).
    /// `delta_ms` is the frame's, so that the scripts' timers and `time_global()`
    /// agree.
    pub fn update_object(
        &self,
        object: &ObjectRef,
        delta_ms: u32,
        position: [f32; 3],
        direction: [f32; 3],
    ) {
        let id = {
            let mut o = object.borrow_mut();
            o.desc.position = position;
            o.desc.direction = direction;
            o.desc.id
        };
        if let Some(server) = self.alife().and_then(|alife| alife.object(id)) {
            server.borrow_mut().position = Fvector::new(position[0], position[1], position[2]);
        }
        self.binder_update(object, delta_ms);
        if id == 0 && self.alife().is_none() {
            self.update_cam_effectors((delta_ms as f32 / 1000.0).clamp(0.0, 0.25));
        }
    }

    /// Runs `object_binder:save` on an online object and returns the written
    /// packet bytes without mutating its server object, or empty when the
    /// object has no save-relevant binder.
    pub fn binder_save_bytes(&self, object: &ObjectRef) -> Vec<u8> {
        let (id, has_binder, failed, name) = {
            let o = object.borrow();
            (
                o.desc.id,
                o.has_binder(),
                o.binder_failed,
                o.desc.name.clone(),
            )
        };
        if !has_binder || failed {
            return Vec::new();
        }
        if id != 0
            && !matches!(
                self.call_binder(object, "net_save_relevant", &[], Wanted::Bool),
                Ok(Given::Bool(true))
            )
        {
            return Vec::new();
        }
        // CoP's `bind_stalker.script:443` compares `reader:r_u8() == true` when
        // loading `disable_input_time`, so temporarily stash & clear it while
        // `actor_binder:save` runs to keep `set_save_marker` byte-exact.
        if id == 0 {
            let _ = self.run_string(
                "if db and db.storage and db.storage[0] then \
                    __noolith_saved_dit = db.storage[0].disable_input_time \
                    db.storage[0].disable_input_time = nil \
                end",
            );
        }
        let packet = crate::net_packet::ScriptPacket(Rc::new(RefCell::new(
            crate::net_packet::NetPacket::default(),
        )));
        let result = self.call_binder(object, "save", &[Arg::Packet(&packet)], Wanted::Nothing);
        if id == 0 {
            let _ = self.run_string(
                "if db and db.storage and db.storage[0] and __noolith_saved_dit ~= nil then \
                    db.storage[0].disable_input_time = __noolith_saved_dit \
                    __noolith_saved_dit = nil \
                end",
            );
        }
        match result {
            Ok(_) => packet.0.borrow().data.clone(),
            Err(error) => {
                self.log(
                    LogLevel::Error,
                    &format!("Saving the script of {name}: {error}"),
                );
                Vec::new()
            }
        }
    }

    /// Writes an online object's `object_binder:save` packet onto its server object.
    /// During full game saves (`for_full_save == true`), saves whenever `id == 0`
    /// (`actor_binder`) or `net_save_relevant()` returns true. During offline switches
    /// or level transitions (`for_full_save == false`), non-actor objects keep saved
    /// client data only when `keep_saved_data_anyway()` returns true (restrictors,
    /// physics objects, lamps, helicopters), while stalkers and monsters clear stale
    /// client bytes and rely on `db.offline_objects`.
    pub fn save_binder_data(&self, object: &ObjectRef, for_full_save: bool) {
        let (id, has_binder, failed) = {
            let o = object.borrow();
            (o.desc.id, o.has_binder(), o.binder_failed)
        };
        let Some(server) = self.alife().and_then(|alife| alife.object(id)) else {
            return;
        };
        if !has_binder || failed {
            return;
        }
        let relevant = if id == 0 {
            true
        } else {
            matches!(
                self.call_binder(object, "net_save_relevant", &[], Wanted::Bool),
                Ok(Given::Bool(true))
            ) && (for_full_save
                || matches!(
                    self.virtual_bool(&server, "keep_saved_data_anyway"),
                    Ok(true)
                ))
        };
        if !relevant {
            if !for_full_save && id != 0 {
                server.borrow_mut().script_data.clear();
            }
            return;
        }
        server.borrow_mut().script_data = self.binder_save_bytes(object);
    }

    /// The object goes: its binder's `net_destroy` (where the scripts forget it),
    /// then the object.
    pub fn destroy_object(&self, object: &ObjectRef) {
        let (id, has_binder, failed, name) = {
            let o = object.borrow();
            (
                o.desc.id,
                o.has_binder(),
                o.binder_failed,
                o.desc.name.clone(),
            )
        };
        if has_binder {
            // Even after an error stopped the script: `net_destroy` is where the scripts
            // let go of the object (`db.actor`, `db.storage`), which is about to be gone.
            if let Err(error) = self.call_binder(object, "net_destroy", &[], Wanted::Nothing) {
                // A script stopped already may well fail here too. Its first error is in the
                // log.
                self.log(
                    if failed {
                        LogLevel::Detail
                    } else {
                        LogLevel::Error
                    },
                    &format!("The script of {name}: {error}"),
                );
            }
        }
        // `CGameObject::net_Destroy`: `shedule_unregister`.
        self.level_scheduler.borrow_mut().unregister(u32::from(id));
        self.stop_sounds(&object.borrow()); // what it says goes with it
        object.borrow_mut().playing_sounds.clear();
        let held = self
            .objects
            .borrow()
            .get(&id)
            .is_some_and(|held| Rc::ptr_eq(held, object));
        if held {
            self.objects.borrow_mut().remove(&id);
        }
        self.clear_binder(object);
        // Its planner goes with it, and so do the scripts' actions and evaluators it
        // adopted.
        let planner = object.borrow_mut().motivation.take();
        if let Some(planner) = planner {
            planner.clear(self);
        }
    }

    pub fn destroy_all_objects(&self) {
        // The actor goes last (id 0), so that the people's `net_destroy` still finds it
        // (`db.actor`).
        loop {
            let Some(last) = self.objects.borrow().values().next_back().cloned() else {
                break;
            };
            self.destroy_object(&last);
        }
    }

    /// Returns whether the object has a script that is running: bound, and stopped
    /// by no error.
    pub fn object_running(&self, object: &GameObject) -> bool {
        object.has_binder() && !object.binder_failed
    }

    /// The simulation released an object. Its level object, if there is one, goes
    /// at the frame's end.
    pub fn level_object_gone(&self, id: u16) {
        self.pending_level_objects.borrow_mut().push((id, false));
    }

    /// Runs the people's and monsters' level objects: the ones that came online or
    /// went offline this frame, then the frame of those on the level.
    pub(crate) fn update_level_objects(&self, delta_ms: u32) {
        let Some(alife) = self.alife() else { return };
        // X-Ray's client objects for the people and monsters the simulator switched
        // online (`CAI_Stalker` and the monsters, from their server objects), bound to
        // their scripts as any object coming into the level is, and gone again as they
        // switch offline. They are made after the simulator's frame, so that what their
        // scripts do (`net_spawn`, `net_destroy`) doesn't change it while it switches.
        let pending = std::mem::take(&mut *self.pending_level_objects.borrow_mut());
        // X-Ray's heading: the direction (-sin h, 0, cos h) is where it faces.
        let facing = |heading: f32| [-heading.sin(), 0.0, heading.cos()];
        for (id, online) in pending {
            let existing = self.find_object(id);
            let server = alife.object(id);
            match (online, existing, server) {
                (true, None, Some(server)) if server.borrow().online => {
                    let (spawn, children, is_creature) = {
                        let s = server.borrow();
                        let is_creature = s.kind.is(Kind::Creature);
                        (
                            ObjectSpawn {
                                id,
                                name: s.name_replace.clone(),
                                section: s.section_name.clone(),
                                clsid: s.script_clsid,
                                position: [s.position.x, s.position.y, s.position.z],
                                direction: if is_creature {
                                    facing(s.torso.x)
                                } else {
                                    facing(s.angle.y)
                                },
                            },
                            s.children.clone(),
                            is_creature,
                        )
                    };
                    if self.spawn_object(spawn).is_some() && is_creature {
                        for child_id in children {
                            if let Some(child) = alife.object(child_id) {
                                let is_story = {
                                    let c = child.borrow();
                                    c.story_id != 0xFFFF_FFFF
                                        || c.custom_data.contains("[story_object]")
                                        || self
                                            .system_ini()
                                            .borrow()
                                            .read_string(&c.section_name, "story_id")
                                            .is_some_and(|s| !s.is_empty())
                                };
                                if is_story {
                                    let _ = self.carried_object(child_id);
                                }
                            }
                        }
                    }
                }
                (false, Some(existing), _) => {
                    self.save_binder_data(&existing, false);
                    self.destroy_item_objects_of(id);
                    self.destroy_object(&existing);
                }
                _ => {}
            }
        }
        // Every frame (`UpdateCL`): they are where the simulator walked them.
        let objects: Vec<(u16, ObjectRef)> = self
            .objects
            .borrow()
            .iter()
            .map(|(id, object)| (*id, object.clone()))
            .collect();
        for (id, object) in &objects {
            // The actor's frame is its host's.
            let Some(server) = alife.object(*id).filter(|_| *id != 0) else {
                continue;
            };
            let s = server.borrow();
            let mut o = object.borrow_mut();
            o.desc.position = [s.position.x, s.position.y, s.position.z];
            if s.kind.is(Kind::Creature) {
                o.desc.direction = facing(s.torso.x);
            }
        }
        // Their scripts and thinking, as X-Ray's object scheduler runs them
        // (`CSheduler::Update`): not every frame, but from every 100 ms for a person or
        // monster at the camera to every 625 ms from 200 m away, the longest overdue
        // first, for as long as the frame's time allows.
        let frame = self.host().frame();
        let step_ms = if frame.delta_ms > 0 {
            frame.delta_ms
        } else {
            delta_ms
        };
        self.update_world_objects(step_ms);
        let camera = Fvector::new(
            frame.camera_position[0],
            frame.camera_position[1],
            frame.camera_position[2],
        );
        let mut query = |id: u32, scheduled: &mut Scheduled| {
            // `CGameObject::shedule_Needed`.
            let Some(object) = self.find_object(id as u16) else {
                return false;
            };
            let o = object.borrow();
            // `CCustomMonster::net_Spawn`: `shedule.t_min` = 100 and `t_max` = 250.
            // Distant anomalies and space restrictors use a 250 ms floor so 800+
            // level zones don't flood `CSheduler` every 30 ms, while zones near the
            // camera (`<= 18 m`) tick at 50 ms for instant trigger response.
            let dist = o.position().distance_to(camera);
            if let Some(server) = alife.object(o.desc.id) {
                let s = server.borrow();
                if s.kind.is(Kind::Creature) {
                    scheduled.t_min = 100;
                    scheduled.t_max = 250;
                } else if s.kind.is(Kind::CustomZone) || s.kind.is(Kind::Restrictor) {
                    scheduled.t_min = if dist <= 18.0 { 50 } else { 250 };
                    scheduled.t_max = 1000;
                }
            }
            // `CGameObject::shedule_Scale`: the distance to the camera over 200 m.
            // `CAI_Stalker`'s is 0 while its scripts ask for the sniper's update rate.
            scheduled.scale = if o.sniper_update_rate {
                0.0
            } else {
                dist / 200.0
            };
            true
        };
        self.level_scheduler
            .borrow_mut()
            .begin_step(self.host().time_global());
        loop {
            let due = self.level_scheduler.borrow_mut().next_due(&mut query);
            let Some((id, dt)) = due else { break };
            self.scheduled_update(id as u16, dt);
        }
        self.level_scheduler.borrow_mut().end_step();
    }

    /// An online person's or monster's turn in the scheduler:
    /// `CGameObject::shedule_Update` (its binder's update).
    pub(crate) fn scheduled_update(&self, id: u16, dt: u32) {
        let Some(object) = self.find_object(id) else {
            return;
        };
        if self.alife().and_then(|alife| alife.object(id)).is_none() {
            return;
        }
        self.binder_update(&object, dt);
        // Its own update may have taken it off the level.
        let planner = {
            let o = object.borrow();
            let here = self
                .find_object(id)
                .is_some_and(|found| Rc::ptr_eq(&found, &object));
            if here && !o.planner_failed && self.object_running(&o) {
                o.motivation.clone()
            } else {
                None
            }
        };
        let Some(planner) = planner else { return };
        if let Err(error) = planner.update(self) {
            let name = object.borrow().desc.name.clone();
            self.log(
                LogLevel::Error,
                &format!("The logic of {name} stopped: {error}"),
            );
            // X-Ray would stop here. The level goes on without it.
            object.borrow_mut().planner_failed = true;
        }
    }

    /// `CEntity::Die`: the object's death callback (`callback.death`) with its
    /// killer, before the server hears of it. From then on it's dead to the
    /// scripts.
    pub(crate) fn level_object_died(&self, id: u16, killer: u16) {
        let Some(object) = self.find_object(id).filter(|object| !object.borrow().dead) else {
            return;
        };
        object.borrow_mut().dead = true;
        let death = self.script_callback_id("death");
        if death < 0 || !object.borrow().has_callback(death) {
            return;
        }
        let who = if killer == 0xFFFF {
            None
        } else {
            self.find_object(killer)
        };
        self.object_callback(
            &object,
            death,
            &[
                Arg::GameObject(Some(&object)),
                Arg::GameObject(who.as_ref()),
            ],
        );
    }

    // ---- The HUD's switches ----

    /// `level.show_indicators()` and `hide_indicators()`: the HUD's indicators.
    pub fn set_hud_visible(&self, visible: bool) {
        self.hud_visible.set(visible);
    }

    pub fn hud_visible(&self) -> bool {
        self.hud_visible.get()
    }

    /// `level.show_weapon()`: whether the weapon in the hands is drawn.
    pub fn set_weapon_shown(&self, shown: bool) {
        self.weapon_shown.set(shown);
    }

    pub fn weapon_shown(&self) -> bool {
        self.weapon_shown.get()
    }

    /// The actor's `hide_weapon` and `restore_weapon`: each hide blocks the weapon
    /// until a restore takes it back (a no-weapon zone, a cutscene).
    pub fn block_weapon(&self, block: bool) {
        let blocks = self.weapon_blocks.get();
        self.weapon_blocks.set(if block {
            blocks + 1
        } else {
            (blocks - 1).max(0)
        });
    }

    pub fn weapon_blocked(&self) -> bool {
        self.weapon_blocks.get() > 0
    }

    // ---- The post-process effectors ----

    /// `level.add_pp_effector`: $game_anims$\<file>. X-Ray looks in the level's
    /// folder first, and none of the games has one there. Returns false if the file
    /// can't be read.
    pub fn add_post_effector(&self, id: i32, file: &str, cyclic: bool) -> bool {
        let key = lower(&file.replace('\\', "/"));
        let known = self.post_effectors.borrow().files.get(&key).cloned();
        let animation = known.unwrap_or_else(|| {
            let animation = self
                .host()
                .read_file(&format!("{}/anims/{key}", self.data_dir()))
                .and_then(|bytes| {
                    let mut animation = PostProcessAnimation::default();
                    animation.load(&bytes).then(|| Rc::new(animation))
                });
            if animation.is_none() {
                self.log(
                    LogLevel::Warning,
                    &format!("The post-process effector {file} can't be read"),
                );
            }
            self.post_effectors
                .borrow_mut()
                .files
                .insert(key, animation.clone());
            animation
        });
        let Some(animation) = animation else {
            return false;
        };
        self.post_effectors
            .borrow_mut()
            .playing
            .add(id, Some(animation), cyclic);
        true
    }

    /// `CTorch::SwitchNightVision`: the worn helmet's night vision, or else the
    /// outfit's (`nightvision_sect`, whose `pp_eff_name` is the effector). Without
    /// one, the key does nothing. Returns true if it switched.
    pub fn switch_night_vision(&self) -> bool {
        const NIGHT_VISION_EFFECTOR: i32 = 55; // effNightvision
        if self.post_effectors.borrow().night_vision {
            let mut effectors = self.post_effectors.borrow_mut();
            effectors.night_vision = false;
            effectors.playing.stop(NIGHT_VISION_EFFECTOR, 100000.0); // RemoveEffector: off at once
            return true;
        }
        let Some(actor) = self.game_actor() else {
            return false;
        };
        let file = {
            let actor = actor.borrow();
            let Some(ini) = actor
                .inventory
                .catalogue()
                .and_then(|catalogue| catalogue.ini().cloned())
            else {
                return false;
            };
            if actor.condition.is_dead() {
                return false;
            }
            let mut section = String::new();
            for item in actor.inventory.all() {
                let item = item.borrow();
                let Some(kind) = item.info.as_ref().map(|info| info.kind) else {
                    continue;
                };
                let worn = item.place == noolith_data::game::actor::Place::Slot
                    && matches!(
                        kind,
                        noolith_data::game::items::ItemKind::Helmet
                            | noolith_data::game::items::ItemKind::Outfit
                    );
                if !worn {
                    continue;
                }
                if let Some(vision) = ini
                    .read_string(&item.section, "nightvision_sect")
                    .filter(|vision| !vision.is_empty())
                    && (section.is_empty() || kind == noolith_data::game::items::ItemKind::Helmet)
                {
                    section = vision.to_string();
                }
            }
            if section.is_empty() {
                return false;
            }
            let Some(file) = ini.read_string(&section, "pp_eff_name") else {
                return false;
            };
            file.to_string()
        };
        if !self.add_post_effector(NIGHT_VISION_EFFECTOR, &file, true) {
            return false;
        }
        self.post_effectors.borrow_mut().night_vision = true;
        true
    }

    /// Returns how many effectors are playing.
    pub fn post_effectors_playing(&self) -> usize {
        self.post_effectors.borrow().playing.count()
    }

    /// Runs a frame of the effectors, and returns what the front end applies to the
    /// picture.
    pub fn update_post_effectors(&self, delta_seconds: f32) -> PostProcessInfo {
        let mut effectors = self.post_effectors.borrow_mut();
        effectors.time += delta_seconds;
        let time = effectors.time;
        effectors.playing.update(time, delta_seconds).clone()
    }
}

/// `table[name]` for a protected call.
unsafe extern "C-unwind" fn protected_field(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_gettable(l, 1);
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::engine;
    use crate::state::Value;

    const SYSTEM: &str = "[actor]\nclass = O_ACTOR\nscript_binding = binder.init\n[box]\nclass = O_INVBOX\nscript_binding = binder.init\n[shy]\nclass = O_INVBOX\nscript_binding = binder.shy\n[plain]\nclass = O_INVBOX\n[lost]\nclass = O_INVBOX\nscript_binding = binder.nowhere\n";
    const BINDER: &str = "log = {}
        local function note(text) log[#log + 1] = text end
        class 'my_binder' (object_binder)
        function my_binder:__init(object) super(object) end
        function my_binder:reload(section) object_binder.reload(self, section) note('reload ' .. section) end
        function my_binder:reinit() object_binder.reinit(self) note('reinit ' .. self.object:name()) end
        function my_binder:net_spawn(server) note('spawn ' .. type(server)) return object_binder.net_spawn(self, server) end
        function my_binder:update(delta) note('update ' .. delta) if self.object:name() == 'breaks' then error('broken') end end
        function my_binder:net_destroy() note('destroy ' .. self.object:name()) end
        class 'shy_binder' (object_binder)
        function shy_binder:__init(object) super(object) end
        function shy_binder:net_spawn(server) return false end
        function shy_binder:net_destroy() note('shy destroyed') end
        function init(object) object:bind_object(my_binder(object)) end
        function shy(object) object:bind_object(shy_binder(object)) end";

    fn game() -> (crate::Engine, Rc<RefCell<Vec<String>>>) {
        let (mut engine, log) = engine(&[
            ("configs/system.ltx", SYSTEM),
            ("configs/alife.ltx", "[alife]\n"),
            (
                "scripts/_g.script",
                "callback = { death = 8, use = 9 } function start_game_callback() end",
            ),
            ("scripts/binder.script", BINDER),
        ]);
        engine.start();
        assert_eq!(engine.start_game(), Ok(()), "{:?}", log.borrow());
        (engine, log)
    }

    fn spawn(id: u16, name: &str, section: &str) -> ObjectSpawn {
        ObjectSpawn {
            id,
            name: name.to_string(),
            section: section.to_string(),
            position: [1.0, 2.0, 3.0],
            ..ObjectSpawn::default()
        }
    }

    fn script_log(engine: &mut crate::Engine) -> String {
        match &engine
            .lua()
            .run_str("return table.concat(binder.log, '; ')")
            .unwrap()[0]
        {
            Value::Str(text) => text.clone(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_object_comes_in_bound_to_its_script_and_goes() {
        let (mut engine, log) = game();
        let actor = engine.spawn_object(spawn(0, "actor", "actor")).unwrap();
        assert!(actor.borrow().has_binder() && engine.object_running(&actor.borrow()));
        // The actor's server object is what its `net_spawn` gets.
        assert_eq!(
            script_log(&mut engine),
            "reload actor; reinit actor; spawn userdata"
        );
        engine.update_object(&actor, 33, [4.0, 5.0, 6.0], [1.0, 0.0, 0.0]);
        assert_eq!(
            engine.alife().unwrap().actor().unwrap().borrow().position,
            Fvector::new(4.0, 5.0, 6.0)
        );
        let seen = engine.lua().run_str("local o = level.object_by_id(0) return o:id(), o:name(), o:section(), o:position().y, o:direction().x, o:alive(), level.object_by_id(7), o:story_id()").unwrap();
        assert_eq!(
            seen,
            vec![
                Value::Number(0.0),
                Value::Str("actor".into()),
                Value::Str("actor".into()),
                Value::Number(5.0),
                Value::Number(1.0),
                Value::Bool(true),
                Value::Nil,
                Value::Number(4294967295.0)
            ]
        );
        // An id that is taken stays its holder's.
        assert!(engine.spawn_object(spawn(0, "again", "actor")).is_none());
        // One without a binding, and one whose binding isn't there, come in unbound.
        assert!(
            !engine
                .spawn_object(spawn(5, "plain", "plain"))
                .unwrap()
                .borrow()
                .has_binder()
        );
        assert!(
            !engine
                .spawn_object(spawn(6, "lost", "lost"))
                .unwrap()
                .borrow()
                .has_binder()
        );
        engine.destroy_all_objects();
        assert!(engine.find_object(0).is_none() && engine.objects.borrow().is_empty());
        assert_eq!(
            script_log(&mut engine),
            "reload actor; reinit actor; spawn userdata; update 33; destroy actor"
        );
        let errors: Vec<String> = log
            .borrow()
            .iter()
            .filter(|line| line.starts_with("Error"))
            .cloned()
            .collect();
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(
            errors[0].contains("can't come in: its id 0 is actor's")
                && errors[1].contains("Cannot find the script binding binder.nowhere of lost")
        );
    }

    #[test]
    fn a_script_may_refuse_an_object_or_stop_with_an_error() {
        let (mut engine, log) = game();
        // Refused: destroyed at once, with its `net_destroy` first.
        assert!(engine.spawn_object(spawn(3, "shy", "shy")).is_none());
        assert!(engine.find_object(3).is_none());
        let broken = engine.spawn_object(spawn(4, "breaks", "box")).unwrap();
        engine.update_object(&broken, 10, [0.0; 3], [0.0, 0.0, 1.0]);
        assert!(broken.borrow().binder_failed && !engine.object_running(&broken.borrow()));
        // Stopped for good: no more updates, but its `net_destroy` still runs.
        engine.update_object(&broken, 10, [0.0; 3], [0.0, 0.0, 1.0]);
        engine.destroy_object(&broken);
        assert_eq!(
            script_log(&mut engine),
            "shy destroyed; reload box; reinit breaks; spawn nil; update 10; destroy breaks"
        );
        assert!(log.borrow().iter().any(|line| line.starts_with("Warning")
            && line.contains("The script of shy refused to spawn it.")));
        assert!(log.borrow().iter().any(|line| line.starts_with("Error")
            && line.contains("The script of breaks stopped:")
            && line.contains("broken")));
    }

    #[test]
    fn the_scripts_callbacks_are_called() {
        let (mut engine, log) = game();
        let actor = engine.spawn_object(spawn(0, "actor", "actor")).unwrap();
        engine
            .lua()
            .run_str(
                "local o = level.object_by_id(0)
                 seen = {}
                 local keeper = { name = 'keeper' }
                 function keeper:died(victim, who) seen[#seen + 1] = self.name .. ' ' .. victim:name() .. ' ' .. who:name() end
                 o:set_callback(callback.death, keeper.died, keeper)
                 o:set_callback(callback.use, function(a, b) seen[#seen + 1] = 'used ' .. a .. ' ' .. tostring(b) error('oops') end)
                 o:hide_weapon()",
            )
            .unwrap();
        assert!(
            engine.weapon_blocked()
                && engine.script_callback_id("death") == 8
                && engine.script_callback_id("no_such") == -1
        );
        engine.object_callback(&actor, 9, &[Arg::Number(5.0), Arg::Bool(true)]);
        // The actor dies: its death callback runs once, and the simulator hears of it
        // too.
        engine.alife_died(0, 0xFFFF);
        engine.alife_died(0, 0xFFFF);
        let seen = engine
            .lua()
            .run_str("return seen[1], seen[2], #seen, level.object_by_id(0):alive()")
            .unwrap();
        // Nobody else hit it, so its killer is itself, as X-Ray's hits always have an
        // initiator.
        assert_eq!(
            seen,
            vec![
                Value::Str("used 5 true".into()),
                Value::Str("keeper actor actor".into()),
                Value::Number(2.0),
                Value::Bool(false)
            ]
        );
        assert!(log.borrow().iter().any(|line| line.starts_with("Error")
            && line.contains("The callback 9 of actor:")
            && line.contains("oops")));
        // Taken off: nothing is called.
        engine.lua().run_str("level.object_by_id(0):set_callback(callback.use) level.object_by_id(0):restore_weapon()").unwrap();
        engine.object_callback(&actor, 9, &[]);
        assert!(!actor.borrow().has_callback(9) && !engine.weapon_blocked());
    }
}
