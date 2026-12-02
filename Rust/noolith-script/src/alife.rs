//! The A-Life simulator, the port of `ALife.h` and `ScriptALife.cpp` (OpenXRay
//! xrGame: alife_simulator_script.cpp, alife_simulator_base*.cpp,
//! alife_update_manager.cpp, alife_surge_manager.cpp, alife_switch_manager.cpp
//! and alife_schedule_registry.cpp).
//!
//! It keeps the object registry and makes a new game's objects from all.spawn
//! as X-Ray makes them: each from its class's `STATE_Read` (a script class's
//! own override included), then registered (`on_before_register`,
//! `on_register`). It also keeps the story objects, the info portions, creating
//! and releasing, switching online and offline around the actor, and the
//! scheduler's updates. The server entities themselves are in `server_objects`,
//! and what the scripts see of the simulator is in `exports_alife`.
//!
//! The scripts are called from here (a server class's virtual functions) and
//! call back in (`alife():create` from an `on_register`), so nothing here is
//! held while a script runs: every part is behind its own cell, borrowed for a
//! moment.

use crate::engine::{Core, LogLevel};
use crate::exports_server::ServerHandle;
use crate::factory::{clsid_text, make_clsid};
use crate::ffi::*;
use crate::math::Fvector;
use crate::net_packet::{NetPacket, ScriptPacket};
use crate::server_objects::*;
use crate::state::Stack;
use noolith_data::ai_graph::INVALID_GAME_VERTEX;
use noolith_data::cpp::Mt19937;
use noolith_data::game::all_spawn::AllSpawn;
use noolith_data::game::characters::{CharacterLibrary, Communities, NO_RANK, NO_REPUTATION};
use noolith_data::game::level_walker::LevelWalker;
use noolith_data::ini::get_item;
use noolith_data::text::{atof, from_game_bytes, to_game_bytes};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::c_int;
use std::ops::Bound;
use std::rc::Rc;

/// `CObjectFactory::register_classes`: the engine's own server class for each
/// class id that a game's class registrator leaves to the engine, by the name
/// the scripts know it by.
const ENGINE_SERVER_CLASSES: &[(&str, &str)] = &[
    ("AF_BAST", "cse_alife_item_artefact"),
    ("AF_BDROP", "cse_alife_item_artefact"),
    ("AF_BGRAV", "cse_alife_item_artefact"),
    ("AF_CTA", "cse_alife_item_artefact"),
    ("AF_DUMMY", "cse_alife_item_artefact"),
    ("AF_EBALL", "cse_alife_item_artefact"),
    ("AF_FBALL", "cse_alife_item_artefact"),
    ("AF_GALAN", "cse_alife_item_artefact"),
    ("AF_GRAVI", "cse_alife_item_artefact"),
    ("AF_MBALL", "cse_alife_item_artefact"),
    ("AF_NEEDL", "cse_alife_item_artefact"),
    ("AF_RHAIR", "cse_alife_item_artefact"),
    ("AF_THORN", "cse_alife_item_artefact"),
    ("AF_ZUDA", "cse_alife_item_artefact"),
    ("ARTEFACT", "cse_alife_item_artefact"),
    ("SCRPTART", "cse_alife_item_artefact"),
    ("AI_BLOOD", "cse_alife_monster_base"),
    ("AI_BOAR", "cse_alife_monster_base"),
    ("AI_BURER", "cse_alife_monster_base"),
    ("AI_CAT", "cse_alife_monster_base"),
    ("AI_CONTR", "cse_alife_monster_base"),
    ("AI_DOG_B", "cse_alife_monster_base"),
    ("AI_DOG_P", "cse_alife_monster_base"),
    ("AI_DOG_R", "cse_alife_monster_base"),
    ("AI_FLESH", "cse_alife_monster_base"),
    ("AI_FRACT", "cse_alife_monster_base"),
    ("AI_GIANT", "cse_alife_monster_base"),
    ("AI_HIMER", "cse_alife_monster_base"),
    ("AI_POLTR", "cse_alife_monster_base"),
    ("AI_SNORK", "cse_alife_monster_base"),
    ("AI_TUSH", "cse_alife_monster_base"),
    ("AI_ZOM", "cse_alife_monster_base"),
    ("AI_DOG_F", "cse_alife_monster_base"),
    ("AI_CROW", "cse_alife_creature_crow"),
    ("AI_PHANT", "cse_alife_creature_abstract"),
    ("AI_STL", "cse_alife_human_stalker"),
    ("AI_TRADE", "cse_alife_trader"),
    ("O_ACTOR", "cse_alife_creature_actor"),
    ("AMMO", "cse_alife_item_ammo"),
    ("A_M209", "cse_alife_item_ammo"),
    ("A_OG7B", "cse_alife_item_ammo"),
    ("A_VOG25", "cse_alife_item_ammo"),
    ("C_HLCPTR", "cse_alife_helicopter"),
    ("C_NIVA", "cse_alife_car"),
    ("D_ADVANC", "cse_alife_item_detector"),
    ("D_ELITE", "cse_alife_item_detector"),
    ("D_SCIENT", "cse_alife_item_detector"),
    ("D_SIMDET", "cse_alife_item_detector"),
    ("D_FLARE", "cse_alife_item"),
    ("D_PDA", "cse_alife_item_pda"),
    ("D_TORCH", "cse_alife_item_torch"),
    ("TORCH_S", "cse_alife_item_torch"),
    ("EQU_EXO", "cse_alife_item_custom_outfit"),
    ("EQU_MLTR", "cse_alife_item_custom_outfit"),
    ("EQU_SCIE", "cse_alife_item_custom_outfit"),
    ("EQU_STLK", "cse_alife_item_custom_outfit"),
    ("E_STLK", "cse_alife_item_custom_outfit"),
    ("EQ_BAKPK", "cse_alife_item"),
    ("EQ_HLMET", "cse_alife_item_helmet"),
    ("G_F1", "cse_alife_item_grenade"),
    ("G_RGD5", "cse_alife_item_grenade"),
    ("II_ANTIR", "cse_alife_item"),
    ("II_ATTCH", "cse_alife_item"),
    ("II_BANDG", "cse_alife_item"),
    ("II_BOLT", "cse_alife_item_bolt"),
    ("II_BOTTL", "cse_alife_item"),
    ("II_DOC", "cse_alife_item_document"),
    ("II_EXPLO", "cse_alife_item_explosive"),
    ("II_FOOD", "cse_alife_item"),
    ("II_MEDKI", "cse_alife_item"),
    ("MP_PLBAG", "cse_alife_item"),
    ("LVLCHNGR", "cse_alife_level_changer"),
    ("LVL_CHNG", "cse_alife_level_changer"),
    ("O_BRKBL", "cse_alife_object_breakable"),
    ("O_CLMBL", "cse_alife_object_climable"),
    ("O_HLAMP", "cse_alife_object_hanging_lamp"),
    ("SO_HLAMP", "cse_alife_object_hanging_lamp"),
    ("O_HLDR_E", "cse_alife_dynamic_object_visual"),
    ("SCRPTOBJ", "cse_alife_dynamic_object_visual"),
    ("O_INVBOX", "cse_alife_inventory_box"),
    ("O_PHYSIC", "cse_alife_object_physic"),
    ("P_DSTRBL", "cse_alife_object_physic"),
    ("O_SEARCH", "cse_alife_dynamic_object_visual"),
    ("P_SKELET", "cse_alife_dynamic_object_visual"),
    ("SCRIPTZN", "cse_alife_space_restrictor"),
    ("SPACE_RS", "cse_alife_space_restrictor"),
    ("SPC_RS_S", "cse_alife_space_restrictor"),
    ("Z_TEAMBS", "cse_alife_space_restrictor"),
    ("SMRTZONE", "cse_alife_smart_zone"),
    ("SMRTCOVR", "cse_smart_cover"),
    ("ON_OFF_G", "cse_alife_online_offline_group"),
    ("WP_AK74", "cse_alife_item_weapon_magazined_w_gl"),
    ("WP_GROZA", "cse_alife_item_weapon_magazined_w_gl"),
    ("W_AK74", "cse_alife_item_weapon_magazined_w_gl"),
    ("W_FN2000", "cse_alife_item_weapon_magazined_w_gl"),
    ("W_GROZA", "cse_alife_item_weapon_magazined_w_gl"),
    ("W_WMAGGL", "cse_alife_item_weapon_magazined_w_gl"),
    ("WP_BM16", "cse_alife_item_weapon_shotgun"),
    ("WP_RG6", "cse_alife_item_weapon_shotgun"),
    ("WP_SHOTG", "cse_alife_item_weapon_shotgun"),
    ("W_BM16", "cse_alife_item_weapon_shotgun"),
    ("W_RG6", "cse_alife_item_weapon_shotgun"),
    ("W_SHOTGN", "cse_alife_item_weapon_shotgun"),
    ("WP_ASHTG", "cse_alife_item_weapon_auto_shotgun"),
    ("WP_KNIFE", "cse_alife_item_weapon"),
    ("W_KNIFE", "cse_alife_item_weapon"),
    ("WP_BINOC", "cse_alife_item_weapon_magazined"),
    ("WP_HPSA", "cse_alife_item_weapon_magazined"),
    ("WP_LR300", "cse_alife_item_weapon_magazined"),
    ("WP_PM", "cse_alife_item_weapon_magazined"),
    ("WP_RPG7", "cse_alife_item_weapon_magazined"),
    ("WP_SVD", "cse_alife_item_weapon_magazined"),
    ("WP_SVU", "cse_alife_item_weapon_magazined"),
    ("WP_USP45", "cse_alife_item_weapon_magazined"),
    ("WP_VAL", "cse_alife_item_weapon_magazined"),
    ("WP_VINT", "cse_alife_item_weapon_magazined"),
    ("WP_WALTH", "cse_alife_item_weapon_magazined"),
    ("W_BINOC", "cse_alife_item_weapon_magazined"),
    ("W_FORT", "cse_alife_item_weapon_magazined"),
    ("W_HPSA", "cse_alife_item_weapon_magazined"),
    ("W_LR300", "cse_alife_item_weapon_magazined"),
    ("W_PM", "cse_alife_item_weapon_magazined"),
    ("W_RPG7", "cse_alife_item_weapon_magazined"),
    ("W_SVD", "cse_alife_item_weapon_magazined"),
    ("W_SVU", "cse_alife_item_weapon_magazined"),
    ("W_USP45", "cse_alife_item_weapon_magazined"),
    ("W_VAL", "cse_alife_item_weapon_magazined"),
    ("W_VINT", "cse_alife_item_weapon_magazined"),
    ("W_WALTHR", "cse_alife_item_weapon_magazined"),
    ("W_WMAGAZ", "cse_alife_item_weapon_magazined"),
    ("WP_SCOPE", "cse_alife_item"),
    ("WP_SILEN", "cse_alife_item"),
    ("WP_GLAUN", "cse_alife_item"),
    ("W_GLAUNC", "cse_alife_item"),
    ("W_SCOPE", "cse_alife_item"),
    ("W_SILENC", "cse_alife_item"),
    ("W_STMGUN", "cse_alife_dynamic_object_visual"),
    ("ZS_BFUZZ", "cse_zone_visual"),
    ("Z_AMEBA", "cse_zone_visual"),
    ("Z_BFUZZ", "cse_zone_visual"),
    ("Z_RUSTYH", "cse_zone_visual"),
    ("ZS_GALAN", "cse_anomalous_zone"),
    ("ZS_MBALD", "cse_anomalous_zone"),
    ("ZS_MINCE", "cse_anomalous_zone"),
    ("ZS_NGRAV", "cse_anomalous_zone"),
    ("ZS_RADIO", "cse_anomalous_zone"),
    ("Z_ACIDF", "cse_anomalous_zone"),
    ("Z_CFIRE", "cse_anomalous_zone"),
    ("Z_DEAD", "cse_anomalous_zone"),
    ("Z_GALANT", "cse_anomalous_zone"),
    ("Z_MBALD", "cse_anomalous_zone"),
    ("Z_MINCER", "cse_anomalous_zone"),
    ("Z_NOGRAV", "cse_anomalous_zone"),
    ("Z_RADIO", "cse_anomalous_zone"),
    ("Z_TORRID", "cse_torrid_zone"),
    ("Z_ZONE", "cse_custom_zone"),
];

/// `SPAWN_VERSION` of Call of Pripyat's xrServerEntities.
const SPAWN_VERSION: u16 = 128;

/// `CALifeSimulatorBase::spawn_item`: returns the section with the id, four
/// digits at least.
fn name_with_id(section: &str, id: u16) -> String {
    format!("{section}{id:04}")
}

fn distance(a: Fvector, b: Fvector) -> f32 {
    let (dx, dy, dz) = (a.x - b.x, a.y - b.y, a.z - b.z);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// What a script's function is given by the engine.
pub enum Arg<'a> {
    /// A server object (a null pointer for nil).
    Object(Option<&'a ServerRef>),
    Packet(&'a ScriptPacket),
    Number(f64),
    Text(&'a str),
    Bool(bool),
    /// An object of the level (a null pointer for nil).
    GameObject(Option<&'a crate::game_object::ObjectRef>),
    /// A value the engine holds in the state's registry.
    Ref(c_int),
    /// Whatever the function pushes (one value).
    Push(&'a dyn Fn()),
    Nil,
}

/// What a virtual function is asked for.
#[derive(Clone, Copy, PartialEq)]
pub enum Wanted {
    Nothing,
    Bool,
    Number,
    Task,
    /// Whatever it gives, held in the state's registry for the caller to push and
    /// then let go.
    Kept,
}

/// What a virtual function gave.
pub enum Given {
    Nothing,
    Bool(bool),
    Number(f64),
    Task(Option<SmartTerrainTask>),
    Kept(c_int),
}

impl Core {
    /// Calls a server object's function by name on its script object, which finds
    /// the script's own version or the engine's. This is luabind's `call_member`,
    /// which every virtual function of the C++ classes goes through. The error is
    /// the Lua error with its traceback.
    pub fn call_virtual(
        &self,
        object: &ServerRef,
        name: &str,
        arguments: &[Arg],
        wanted: Wanted,
    ) -> Result<Given, String> {
        self.call_member(&|| self.push_server_object(object), name, arguments, wanted)
            .map_err(|error| {
                if error.is_empty() {
                    format!(
                        "the scripts no longer hold the server object {}",
                        object.borrow().name_replace
                    )
                } else {
                    error
                }
            })
    }

    /// Pushes what the engine gives a script's function.
    pub(crate) fn push_argument(&self, argument: &Arg) {
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let l = self.state();
            match argument {
                Arg::Object(Some(object)) => self.push_server_object(object),
                Arg::Object(None) | Arg::GameObject(None) | Arg::Nil => lua_pushnil(l),
                Arg::Packet(packet) => {
                    let mut stack = Stack { l };
                    if stack.push_object(ScriptPacket(packet.0.clone())).is_err() {
                        lua_pushnil(l);
                    }
                }
                Arg::Number(n) => lua_pushnumber(l, *n),
                Arg::Text(text) => crate::engine::push_text(l, text),
                Arg::Bool(value) => lua_pushboolean(l, c_int::from(*value)),
                Arg::GameObject(Some(object)) => self.push_game_object(object),
                Arg::Ref(reference) => lua_rawgeti(l, LUA_REGISTRYINDEX, *reference),
                Arg::Push(push) => push(),
            }
        }
    }

    /// `object:name(arguments)` for the script object that `push` pushes (luabind's
    /// `call_member`). The error is the Lua error with its traceback, or empty if
    /// there is no object.
    pub fn call_member(
        &self,
        push: &dyn Fn(),
        name: &str,
        arguments: &[Arg],
        wanted: Wanted,
    ) -> Result<Given, String> {
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let l = self.state();
            let top = lua_gettop(l);
            self.push_traceback(l);
            let handler = lua_gettop(l);
            let cm_ref = self.call_member_ref.get();
            if cm_ref >= 0 {
                lua_rawgeti(l, LUA_REGISTRYINDEX, cm_ref);
            } else {
                let code = b"local object, name = ... return object[name](object, select(3, ...))";
                if luaL_loadbuffer(
                    l,
                    code.as_ptr().cast(),
                    code.len(),
                    c"=call_member".as_ptr(),
                ) != 0
                {
                    lua_settop(l, top);
                    return Err("the member call didn't compile".to_string());
                }
                lua_pushvalue(l, -1);
                self.call_member_ref.set(luaL_ref(l, LUA_REGISTRYINDEX));
            }
            push();
            if lua_isnil(l, -1) {
                lua_settop(l, top);
                return Err(String::new());
            }
            crate::engine::push_text(l, name);
            for argument in arguments {
                self.push_argument(argument);
            }
            let results = if wanted == Wanted::Nothing { 0 } else { 1 };
            if lua_pcall(l, 2 + arguments.len() as c_int, results, handler) != 0 {
                let mut length = 0usize;
                let message = lua_tolstring(l, -1, &mut length);
                let message = if message.is_null() {
                    String::new()
                } else {
                    from_game_bytes(std::slice::from_raw_parts(message.cast::<u8>(), length))
                };
                lua_settop(l, top);
                return Err(message);
            }
            let given = match wanted {
                Wanted::Nothing => Ok(Given::Nothing),
                // This luabind's `call_member` takes what it is given without a cast failing:
                // anything but false and nil is true, what is not a number is 0, and what is
                // not a task is none. Its `cast_error` is for
                // `XRAY_SCRIPTS_NO_BACKWARDS_COMPATIBILITY` only.
                Wanted::Bool => Ok(Given::Bool(lua_toboolean(l, -1) != 0)),
                Wanted::Number => Ok(Given::Number(lua_tonumber(l, -1))),
                Wanted::Kept => Ok(Given::Kept(luaL_ref(l, LUA_REGISTRYINDEX))),
                Wanted::Task => Ok(Given::Task(
                    Stack { l }.get::<SmartTerrainTask>(lua_gettop(l)).ok(),
                )),
            };
            lua_settop(l, top);
            given
        }
    }

    pub fn virtual_nothing(
        &self,
        object: &ServerRef,
        name: &str,
        arguments: &[Arg],
    ) -> Result<(), String> {
        self.call_virtual(object, name, arguments, Wanted::Nothing)
            .map(|_| ())
    }

    pub fn virtual_bool(&self, object: &ServerRef, name: &str) -> Result<bool, String> {
        match self.call_virtual(object, name, &[], Wanted::Bool)? {
            Given::Bool(value) => Ok(value),
            _ => Ok(false),
        }
    }

    pub fn virtual_task(
        &self,
        object: &ServerRef,
        name: &str,
        arguments: &[Arg],
    ) -> Result<Option<SmartTerrainTask>, String> {
        match self.call_virtual(object, name, arguments, Wanted::Task)? {
            Given::Task(task) => Ok(task),
            _ => Ok(None),
        }
    }

    /// Returns the simulator of the game being played.
    pub fn alife(&self) -> Option<Rc<ALife>> {
        self.alife.borrow().clone()
    }
}

/// Where an object is made: its position, level vertex and game vertex.
#[derive(Clone, Copy, Debug)]
pub struct SpawnPlace {
    pub position: Fvector,
    pub level_vertex: u32,
    pub game_vertex: u16,
}

/// A person or monster that came onto the level or left it, for the host to
/// show.
#[derive(Clone, Debug, PartialEq)]
pub struct ALifeSwitch {
    pub id: u16,
    pub online: bool,
    pub name: String,
    pub section: String,
    /// Its model, such as "actors\\stalker_neutral\\stalker_neutral_2_mask".
    pub visual: String,
    /// X-Ray space.
    pub position: [f32; 3],
    /// Its torso's yaw in radians.
    pub heading: f32,
    pub alive: bool,
    /// Its health in the simulation (0 to 1; 0 or less for dead).
    pub health: f32,
    /// True for a person (a trader too), false for a monster.
    pub stalker: bool,
    pub squad: u16,
    /// Its place in the squad (0 for the commander).
    pub squad_index: i32,
}

/// Where an online person or monster is this frame, walking the level.
#[derive(Clone, Debug, PartialEq)]
pub struct OnlinePose {
    pub id: u16,
    pub position: Fvector,
    /// X-Ray's yaw in radians.
    pub heading: f32,
    /// 0 standing, 1 walking and 2 running.
    pub movement: u8,
    pub crouch: bool,
    pub invisible: bool,
    pub anim: String,
}

struct Entry {
    /// The script object, held in the state's registry.
    script: c_int,
    object: ServerRef,
}

struct OnlineCreature {
    walker: LevelWalker,
    placed: bool,
    running: bool,
    crouch: bool,
    invisible: bool,
    heading: f32,
    anim: String,
    patrol_name: String,
    patrol_point: usize,
    patrol_arrived: bool,
    /// `online_clock`.
    next_think: u32,
    next_attack: u32,
    attack_anim_until: u32,
    target_vertex: u32,
    walk_speed: f32,
    run_speed: f32,
}

impl Default for OnlineCreature {
    fn default() -> OnlineCreature {
        OnlineCreature {
            walker: LevelWalker::default(),
            placed: false,
            running: false,
            crouch: false,
            invisible: false,
            heading: 0.0,
            anim: String::new(),
            patrol_name: String::new(),
            patrol_point: 0,
            patrol_arrived: false,
            next_think: 0,
            next_attack: 0,
            attack_anim_until: 0,
            target_vertex: 0xFFFF_FFFF,
            walk_speed: 1.1,
            run_speed: 3.0,
        }
    }
}

/// `alife_simulator` (`CALifeSimulator`).
pub struct ALife {
    objects: RefCell<BTreeMap<u16, Entry>>,
    /// Object name (`name_replace`) to id for `O(1)` `object_by_name`.
    by_name: RefCell<std::collections::HashMap<String, u16>>,
    /// Story id to object.
    stories: RefCell<BTreeMap<u32, u16>>,
    /// Spawn story id to spawn id.
    spawn_stories: RefCell<BTreeMap<u32, u16>>,
    infos: RefCell<BTreeMap<u16, Vec<String>>>,
    info_sets: RefCell<std::collections::HashMap<u16, std::collections::HashSet<String>>>,
    used_ids: RefCell<Vec<bool>>,
    switch_distance: Cell<f32>,
    switch_factor: f32,
    /// alife.ltx's `time_factor` (`normal_time_factor`).
    time_factor: f32,
    objects_per_update: Cell<u32>,
    schedule_cursor: Cell<u16>,
    switch_cursor: Cell<usize>,
    tasks_accum_ms: Cell<u32>,
    switchables: RefCell<Vec<u16>>,
    switchables_dirty: Cell<bool>,
    /// Whether a section's `script_binding` is the trigger zones'
    /// (`bind_restrictor`).
    script_zone_sections: RefCell<BTreeMap<String, bool>>,
    online_creatures: RefCell<BTreeMap<u16, OnlineCreature>>,
    online_clock: Cell<u32>,
    can_register: Cell<bool>,
    spawned: Cell<bool>,
    characters: RefCell<Option<Rc<CharacterLibrary>>>,
    communities: RefCell<Option<Communities>>,
    taken_characters: RefCell<BTreeMap<String, i32>>,
    personal_goodwill: RefCell<BTreeMap<(u16, u16), i32>>,
    community_goodwill: RefCell<BTreeMap<(i32, u16), i32>>,
    personal_limits: Cell<[i32; 2]>,
    community_limits: Cell<[i32; 2]>,
    random_state: Cell<u32>,
    script_version: Cell<u16>,
}

/// Serialized server entity record inside a `SavedGame` v2 snapshot.
#[derive(Clone, Debug)]
pub struct SavedServerObject {
    pub id: u16,
    pub parent_id: u16,
    pub phantom_id: u16,
    pub script_version: u16,
    pub spawn_id: u16,
    pub respawn_time: u16,
    pub spawn_flags: u16,
    pub rp: u8,
    pub position: Fvector,
    pub angle: Fvector,
    pub torso: Fvector,
    pub section_name: String,
    pub name_replace: String,
    pub client_data: Vec<u8>,
    pub state: Vec<u8>,
    pub update: Vec<u8>,
    pub script_data: Vec<u8>,
}

impl ALife {
    /// Makes the simulator with nothing in it. The server objects' constructors
    /// read the configs from now on.
    pub fn new(core: &Core) -> ALife {
        let alife = core.open_config("alife.ltx");
        let number = |line: &str| alife.read_string("alife", line).map(atof);
        let mut used_ids = vec![false; 0x10000];
        used_ids[0xFFFF] = true;
        core.server_config.borrow_mut().ready = true;
        ALife {
            objects: RefCell::new(BTreeMap::new()),
            by_name: RefCell::new(std::collections::HashMap::new()),
            stories: RefCell::new(BTreeMap::new()),
            spawn_stories: RefCell::new(BTreeMap::new()),
            infos: RefCell::new(BTreeMap::new()),
            info_sets: RefCell::new(std::collections::HashMap::new()),
            used_ids: RefCell::new(used_ids),
            switch_distance: Cell::new(number("switch_distance").map_or(150.0, |v| v as f32)),
            switch_factor: number("switch_factor").map_or(0.1, |v| v as f32),
            time_factor: number("time_factor").map_or(10.0, |v| (v as f32).max(0.001)),
            objects_per_update: Cell::new(
                alife
                    .read_string("alife", "objects_per_update")
                    .map_or(10, |v| atoi(v).max(1) as u32),
            ),
            schedule_cursor: Cell::new(0),
            switch_cursor: Cell::new(0),
            tasks_accum_ms: Cell::new(200),
            switchables: RefCell::new(Vec::new()),
            switchables_dirty: Cell::new(true),
            script_zone_sections: RefCell::new(BTreeMap::new()),
            online_creatures: RefCell::new(BTreeMap::new()),
            online_clock: Cell::new(0),
            can_register: Cell::new(true),
            spawned: Cell::new(false),
            characters: RefCell::new(None),
            communities: RefCell::new(None),
            taken_characters: RefCell::new(BTreeMap::new()),
            personal_goodwill: RefCell::new(BTreeMap::new()),
            community_goodwill: RefCell::new(BTreeMap::new()),
            personal_limits: Cell::new([-3000, 1000]),
            community_limits: Cell::new([-3000, 1000]),
            random_state: Cell::new(0x1234567),
            script_version: Cell::new(12),
        }
    }

    /// Lets go of the script objects. The simulator is being replaced, and its
    /// objects go without their scripts being called.
    pub fn forget(&self, core: &Core) {
        self.by_name.borrow_mut().clear();
        let objects = std::mem::take(&mut *self.objects.borrow_mut());
        for entry in objects.values() {
            // SAFETY: the engine's own state, and a reference it took in that state's
            // registry.
            unsafe { luaL_unref(core.state(), LUA_REGISTRYINDEX, entry.script) };
        }
        core.server_config.borrow_mut().patrols = None;
    }

    /// The simulator's own random numbers (a linear congruential generator).
    fn random(&self) -> u32 {
        let state = self
            .random_state
            .get()
            .wrapping_mul(1664525)
            .wrapping_add(1013904223);
        self.random_state.set(state);
        state
    }

    fn random_below(&self, n: i32) -> i32 {
        let state = self.random();
        if n > 0 {
            ((state >> 8) % n as u32) as i32
        } else {
            0
        }
    }

    /// `xrServer::PerformIDgen`: returns the lowest free id.
    fn new_id(&self) -> u16 {
        let mut used = self.used_ids.borrow_mut();
        for id in 0..0xFFFFusize {
            if !used[id] {
                used[id] = true;
                return id as u16;
            }
        }
        0xFFFF
    }

    fn free_id(&self, id: u16) {
        if id != 0xFFFF {
            self.used_ids.borrow_mut()[id as usize] = false;
        }
    }

    pub fn object(&self, id: u16) -> Option<ServerRef> {
        self.objects
            .borrow()
            .get(&id)
            .map(|entry| entry.object.clone())
    }

    pub fn actor(&self) -> Option<ServerRef> {
        self.object(0)
    }

    pub fn object_by_name(&self, name: &str) -> Option<ServerRef> {
        if let Some(&id) = self.by_name.borrow().get(name)
            && let Some(obj) = self.object(id)
            && obj.borrow().name_replace == name
        {
            return Some(obj);
        }
        let found = self
            .objects
            .borrow()
            .values()
            .find(|entry| entry.object.borrow().name_replace == name)
            .map(|entry| entry.object.clone());
        if let Some(ref obj) = found {
            self.by_name
                .borrow_mut()
                .insert(name.to_string(), obj.borrow().id);
        }
        found
    }

    pub fn story_object(&self, story_id: u32) -> Option<ServerRef> {
        let id = *self.stories.borrow().get(&story_id)?;
        self.object(id)
    }

    pub fn spawn_id_of(&self, spawn_story_id: u32) -> u16 {
        self.spawn_stories
            .borrow()
            .get(&spawn_story_id)
            .copied()
            .unwrap_or(0xFFFF)
    }

    /// Pushes the object as the scripts hold it (its script class instance), or nil
    /// if there is none.
    pub fn push_script_object(&self, core: &Core, id: u16) {
        let script = self.objects.borrow().get(&id).map(|entry| entry.script);
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            match script {
                Some(script) => lua_rawgeti(core.state(), LUA_REGISTRYINDEX, script),
                None => lua_pushnil(core.state()),
            }
        }
    }

    pub fn ids(&self) -> Vec<u16> {
        self.objects.borrow().keys().copied().collect()
    }

    pub fn object_count(&self) -> usize {
        self.objects.borrow().len()
    }

    pub fn has_spawn(&self) -> bool {
        self.spawned.get()
    }

    pub fn switch_distance(&self) -> f32 {
        self.switch_distance.get()
    }

    pub fn set_switch_distance(&self, distance: f32) {
        self.switch_distance.set(distance);
    }

    pub fn set_objects_per_update(&self, count: u32) {
        self.objects_per_update.set(count.max(1));
    }

    /// `F_entity_Create`: makes a server object of the section's class (its script
    /// server class, or else the engine's own), not registered. Returns its script
    /// object's reference and the object, or `None` if the section has no class the
    /// simulator knows.
    fn create_entity(&self, core: &Core, section: &str) -> Option<(c_int, ServerRef)> {
        // `CObjectFactory::server_object`: the script server class registered for the
        // section's class, or else the engine's class for it.
        let Some(class_text) = core
            .system_ini()
            .borrow()
            .read_string(section, "class")
            .map(str::to_string)
        else {
            core.log(
                LogLevel::Error,
                &format!("alife: no class for section {section}"),
            );
            return None;
        };
        let clsid = make_clsid(&class_text);
        let l = core.state();
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let top = lua_gettop(l);
            lua_pushcclosure(l, crate::engine::traceback, 0);
            let handler = lua_gettop(l);
            let mut class_name = String::new();
            match core
                .factory()
                .find(clsid)
                .filter(|item| item.script)
                .and_then(|item| {
                    item.server
                        .clone()
                        .map(|server| (server, item.server_class.clone()))
                }) {
                Some((server, name)) => {
                    lua_rawgeti(l, LUA_REGISTRYINDEX, server.0);
                    class_name = name;
                }
                None => {
                    let text = clsid_text(clsid);
                    match ENGINE_SERVER_CLASSES.iter().find(|(id, _)| *id == text) {
                        Some((_, class)) => {
                            let global = std::ffi::CString::new(*class).unwrap_or_default();
                            lua_getglobal(l, global.as_ptr());
                            class_name = class.to_string();
                        }
                        None => lua_pushnil(l),
                    }
                }
            }
            if lua_isnil(l, -1) {
                lua_settop(l, top);
                core.report_missing(&format!("server class of {class_text}"));
                return None;
            }
            let bytes = to_game_bytes(section);
            // As a C string: up to the first zero.
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            lua_pushlstring(l, bytes.as_ptr().cast(), end);
            if lua_pcall(l, 1, 1, handler) != 0 {
                let mut length = 0usize;
                let message = lua_tolstring(l, -1, &mut length);
                let message = if message.is_null() {
                    String::new()
                } else {
                    from_game_bytes(std::slice::from_raw_parts(message.cast::<u8>(), length))
                };
                lua_settop(l, top);
                core.log(
                    LogLevel::Error,
                    &format!("alife: {class_name}({section}): {message}"),
                );
                return None;
            }
            let object = Stack { l }
                .with(-1, |handle: &ServerHandle| handle.0.clone())
                .ok()
                .filter(|object| object.borrow().kind.is(Kind::Dynamic));
            let Some(object) = object else {
                lua_settop(l, top);
                core.log(
                    LogLevel::Error,
                    &format!("alife: {class_name} isn't a cse_alife_dynamic_object"),
                );
                return None;
            };
            {
                let mut o = object.borrow_mut();
                o.script_clsid = core.factory().script_clsid(clsid);
                o.class_id = clsid;
                o.in_simulator = true;
            }
            let script = luaL_ref(l, LUA_REGISTRYINDEX);
            lua_settop(l, top);
            Some((script, object))
        }
    }

    fn adopt(&self, core: &Core, script: c_int, object: &ServerRef) {
        let (id, name_replace) = {
            let o = object.borrow();
            (o.id, o.name_replace.clone())
        };
        if !name_replace.is_empty() {
            self.by_name.borrow_mut().insert(name_replace, id);
        }
        if let Some(old) = self.objects.borrow_mut().insert(
            id,
            Entry {
                script,
                object: object.clone(),
            },
        ) {
            // SAFETY: the engine's own state, and a reference it took in that state's
            // registry.
            unsafe { luaL_unref(core.state(), LUA_REGISTRYINDEX, old.script) };
        }
        if id != 0xFFFF {
            self.used_ids.borrow_mut()[id as usize] = true;
        }
    }

    /// Makes a server object of the section's class with an id and name, in the
    /// registry (the actor's when there's no all.spawn).
    pub fn create(
        &self,
        core: &Core,
        section: &str,
        id: u16,
        name_replace: &str,
    ) -> Option<ServerRef> {
        let (script, object) = self.create_entity(core, section)?;
        {
            let mut o = object.borrow_mut();
            o.id = id;
            o.name_replace = name_replace.to_string();
            o.version = SPAWN_VERSION;
            o.script_version = self.script_version.get();
        }
        self.adopt(core, script, &object);
        Some(object)
    }

    /// Sets the object's level and game vertices from its position on the current
    /// level, when it has none yet.
    pub fn place_on_graphs(&self, core: &Core, object: &ServerRef) {
        let level_name = core.level_name();
        if object.borrow().game_vertex_id != INVALID_GAME_VERTEX || level_name.is_empty() {
            return;
        }
        let p = object.borrow().position;
        let position = [p.x, p.y, p.z];
        let mut graphs = core.graphs().borrow_mut();
        let level_vertex = graphs
            .level(&level_name)
            .map(|level| level.vertex_near(&position));
        let game_vertex = graphs.game_vertex_at(&level_name, &position);
        let mut o = object.borrow_mut();
        if let Some(level_vertex) = level_vertex {
            o.level_vertex_id = level_vertex;
        }
        o.game_vertex_id = game_vertex;
    }

    /// `CScriptGameObject::set_npc_position`: puts an online person or monster down
    /// at a point of the level (on the level graph's ground), and starts its walk
    /// again from there.
    pub fn teleport(&self, core: &Core, id: u16, position: Fvector) {
        let Some(object) = self.object(id) else {
            return;
        };
        object.borrow_mut().position = position;
        let level_name = core.level_name();
        if level_name.is_empty() {
            return;
        }
        let mut graphs = core.graphs().borrow_mut();
        let (Some(graph), cross) = graphs.level_and_cross(&level_name) else {
            return;
        };
        let at = [position.x, position.y, position.z];
        let vertex = graph.vertex_near(&at);
        if graph.valid_vertex_id(vertex) {
            let mut o = object.borrow_mut();
            o.level_vertex_id = vertex;
            if let Some(game_vertex) = cross
                .map(|cross| cross.vertex(vertex).game_vertex)
                .filter(|gv| *gv != INVALID_GAME_VERTEX)
            {
                o.game_vertex_id = game_vertex;
            }
        }
        let mut creatures = self.online_creatures.borrow_mut();
        let Some(creature) = creatures.get_mut(&id).filter(|creature| creature.placed) else {
            return; // placed where the server object is when it first walks
        };
        let heading = {
            let o = object.borrow();
            if o.kind.is(Kind::Creature) {
                o.torso.x
            } else {
                0.0
            }
        };
        creature.walker.place(graph, &at, heading);
        creature.target_vertex = 0xFFFF_FFFF;
        creature.next_think = self.online_clock.get();
        let placed = *creature.walker.position();
        object.borrow_mut().position = Fvector::new(placed[0], placed[1], placed[2]);
    }

    /// `CGameGraph`'s levels: returns a level's name by its id ("" if there is
    /// none).
    pub fn level_name(&self, core: &Core, level_id: i32) -> String {
        if !(0..256).contains(&level_id) {
            return String::new();
        }
        core.with_game_graph(|graph| {
            graph
                .and_then(|graph| graph.level_by_id(level_id as u8))
                .map_or_else(String::new, |level| level.name.clone())
        })
    }

    /// Returns the id of a level's name (0xFF if there is none).
    pub fn level_id(&self, core: &Core, name: &str) -> i32 {
        core.with_game_graph(|graph| {
            graph
                .and_then(|graph| graph.find_level(name))
                .map_or(0xFF, |level| i32::from(level.id))
        })
    }

    /// Returns the level of a game vertex (0xFF if there is none).
    pub fn level_of_vertex(&self, core: &Core, game_vertex: u16) -> i32 {
        core.with_game_graph(|graph| match graph {
            Some(graph) if u32::from(game_vertex) < graph.vertex_count() => {
                i32::from(graph.vertices()[game_vertex as usize].level_id)
            }
            _ => 0xFF,
        })
    }

    /// `CALifeSimulatorBase::register_object`: `on_before_register`, the
    /// registries, then `on_register` (unless a new game is being made).
    pub fn register_object(&self, core: &Core, object: &ServerRef) -> Result<(), String> {
        object.borrow_mut().in_simulator = true;
        self.switchables_dirty.set(true);
        if object.borrow().kind.is_trader() {
            self.resolve_specific_character(core, object);
        }
        core.virtual_nothing(object, "on_before_register", &[])?;
        let (id, story_id, parent_id) = {
            let o = object.borrow();
            (o.id, o.story_id, o.parent_id)
        };
        if story_id != 0xFFFF_FFFF {
            self.stories.borrow_mut().insert(story_id, id);
        }
        if parent_id != 0xFFFF
            && let Some(parent) = self.object(parent_id)
        {
            let mut parent = parent.borrow_mut();
            if !parent.children.contains(&id) {
                parent.children.push(id);
            }
        }
        if self.can_register.get() {
            core.virtual_nothing(object, "on_register", &[])?;
        }
        Ok(())
    }

    /// `register_object`, then `on_spawn` (the actor's when there's no all.spawn).
    pub fn register(&self, core: &Core, object: &ServerRef) -> bool {
        self.place_on_graphs(core, object);
        match self
            .register_object(core, object)
            .and_then(|()| core.virtual_nothing(object, "on_spawn", &[]))
        {
            Ok(()) => true,
            Err(error) => {
                core.log(
                    LogLevel::Error,
                    &format!(
                        "The server object {}: {error}",
                        object.borrow().name_replace
                    ),
                );
                false
            }
        }
    }

    /// `CALifeUpdateManager::new_game`: the objects of all.spawn spawned and
    /// registered, then each one's `on_register`. Returns an error if no object
    /// could be made.
    pub fn new_game(&self, core: &Core, spawn: &AllSpawn) -> Result<(), String> {
        // The actor's id is kept for it, the spawns are made and registered without
        // `on_register`, then each object's `on_register` runs.
        self.used_ids.borrow_mut()[0] = true;
        let mut random = Mt19937::new(0x5EED);
        let spawn_ids = spawn.new_game_spawns(&mut |n| random.uniform_f32(0.0, n));
        // Patrol points for the smart terrains' tasks.
        let patrols: PatrolPoints = spawn
            .patrols()
            .iter()
            .map(|(name, path)| {
                (
                    name.clone(),
                    path.points
                        .iter()
                        .map(|p| (p.game_vertex, p.level_vertex, p.position))
                        .collect(),
                )
            })
            .collect();
        core.server_config.borrow_mut().patrols = Some(Rc::new(patrols));
        if let Some(first) = spawn_ids.first().and_then(|&id| spawn.find(id)) {
            self.script_version.set(first.entity.script_version);
        }

        self.can_register.set(false);
        let (mut made, mut failed) = (0, 0);
        for spawn_id in spawn_ids {
            let Some(s) = spawn.find(spawn_id) else {
                continue;
            };
            let e = &s.entity;
            let Some((script, object)) = self.create_entity(core, &e.section) else {
                failed += 1;
                continue;
            };
            // `CSE_Abstract::Spawn_Read`.
            {
                let mut o = object.borrow_mut();
                o.section_name = e.section.clone();
                o.name_replace = e.name.clone();
                o.rp = e.rp;
                o.position = Fvector::new(e.position[0], e.position[1], e.position[2]);
                o.angle = Fvector::new(e.angles[0], e.angles[1], e.angles[2]);
                o.respawn_time = e.respawn_time;
                o.parent_id = e.parent;
                o.phantom_id = e.phantom;
                o.spawn_flags = e.flags;
                o.version = e.version;
                o.script_version = e.script_version;
                o.client_data = e.client_data.clone();
                o.spawn_id = s.id;
            }
            let state = ScriptPacket(Rc::new(RefCell::new(NetPacket::new(e.state.clone()))));
            let mut read = core.virtual_nothing(
                &object,
                "STATE_Read",
                &[
                    Arg::Packet(&state),
                    Arg::Number(f64::from((e.state.len() + 2) as u16)),
                ],
            );
            if read.is_ok() && !e.update.is_empty() {
                // `UPDATE_Read` isn't one of the functions the scripts override.
                let mut update = NetPacket::new(e.update.clone());
                match object.try_borrow_mut() {
                    Ok(mut o) => {
                        let kind = o.kind;
                        o.update_read(kind, &mut update);
                    }
                    Err(_) => read = Err("the object is in use".to_string()),
                }
            }
            if let Err(error) = read {
                core.log(
                    LogLevel::Error,
                    &format!("alife: {} ({}): {error}", e.name, e.section),
                );
                // SAFETY: the engine's own state, and a reference it took in that state's
                // registry.
                unsafe { luaL_unref(core.state(), LUA_REGISTRYINDEX, script) };
                failed += 1;
                continue;
            }
            let spawn_story_id = object.borrow().spawn_story_id;
            if spawn_story_id != 0xFFFF_FFFF {
                self.spawn_stories.borrow_mut().insert(spawn_story_id, s.id);
            }
            let id = if object.borrow().kind.is(Kind::Actor) && self.object(0).is_none() {
                0
            } else {
                self.new_id()
            };
            object.borrow_mut().id = id;
            self.adopt(core, script, &object);
            if let Err(error) = self
                .register_object(core, &object)
                .and_then(|()| self.spawn_supplies(core, &object))
            {
                core.log(
                    LogLevel::Error,
                    &format!("alife: registering {}: {error}", e.name),
                );
            }
            made += 1;
        }
        self.can_register.set(true);

        for id in self.ids() {
            if let Some(object) = self.object(id)
                && let Err(error) = core.virtual_nothing(&object, "on_register", &[])
            {
                core.log(
                    LogLevel::Error,
                    &format!(
                        "The server object {}: {error}",
                        object.borrow().name_replace
                    ),
                );
            }
        }
        self.spawned.set(made > 0);
        let left_out = if failed != 0 {
            format!(" ({failed} left out)")
        } else {
            String::new()
        };
        core.log(
            LogLevel::Info,
            &format!(
                "alife: a new game with {} objects{left_out}",
                self.object_count()
            ),
        );
        if made > 0 {
            Ok(())
        } else {
            Err("no object of all.spawn could be made".to_string())
        }
    }

    /// `CSE_ALifeObject::spawn_supplies(ini_string)`: "[spawn]" lines such as
    /// "section = count, scope, silencer, launcher, prob=0.5, cond=0.8".
    pub fn spawn_supplies_from(
        &self,
        core: &Core,
        object: &ServerRef,
        ini_text: &str,
    ) -> Result<(), String> {
        if ini_text.is_empty() || !ini_text.contains("spawn") {
            return Ok(());
        }
        let ini = core.parse_config(ini_text);
        if !ini.section_exist("spawn") {
            return Ok(());
        }
        let owner = object.borrow().id;
        for k in 0..ini.line_count("spawn") as i32 {
            let Some(line) = ini.read_line("spawn", k) else {
                continue;
            };
            if line.name.is_empty() || !core.system_ini().borrow().section_exist(&line.name) {
                continue;
            }
            let value = line.value.as_str();
            let count = atoi(&get_item(value, 0, ',')).max(1);
            let after = |what: &str, fallback: f32| {
                value
                    .find(what)
                    .map_or(fallback, |at| atof(&value[at + what.len()..]) as f32)
            };
            let (probability, condition) = (after("prob=", 1.0), after("cond=", 1.0));
            let (scope, silencer, launcher) = (
                value.contains("scope"),
                value.contains("silencer"),
                value.contains("launcher"),
            );
            for _ in 0..count {
                if ((self.random() >> 8) & 0xFFFF) as f32 / 65536.0 >= probability {
                    continue;
                }
                // The owner may be gone by now only if a script released it from an item's
                // `on_register`.
                let Some(holder) = self.object(owner) else {
                    return Ok(());
                };
                let (position, level_vertex, game_vertex) = {
                    let h = holder.borrow();
                    (h.position, h.level_vertex_id, h.game_vertex_id)
                };
                if let Some(item) = self.spawn_item(
                    core,
                    &line.name,
                    SpawnPlace {
                        position,
                        level_vertex,
                        game_vertex,
                    },
                    owner,
                    true,
                ) {
                    let mut item = item.borrow_mut();
                    if item.kind.is(Kind::Weapon) {
                        // `eWeaponAddonScope` 1, `eWeaponAddonGrenadeLauncher` 2 and
                        // `eWeaponAddonSilencer` 4. X-Ray sets them only on weapons the addon
                        // attaches to, and a fixed or missing one ignores the flag.
                        item.addon_flags =
                            u8::from(scope) | (u8::from(launcher) << 1) | (u8::from(silencer) << 2);
                    }
                    if item.kind.is(Kind::Item) {
                        item.condition = condition;
                    }
                }
            }
        }
        Ok(())
    }

    /// An item changes hands (`GE_TRADE_SELL`, `GE_TRADE_BUY` and
    /// `GE_OWNERSHIP_REJECT`): out of its owner's children and into the new
    /// owner's. 0xFFFF is nobody's, lying where its owner stood.
    pub fn move_item(&self, item: &ServerRef, new_parent: u16) {
        let (id, old_parent) = {
            let i = item.borrow();
            (i.id, i.parent_id)
        };
        if old_parent == new_parent {
            return;
        }
        if let Some(old) = self.object(old_parent).filter(|_| old_parent != 0xFFFF) {
            let mut old = old.borrow_mut();
            old.children.retain(|child| *child != id);
            let mut i = item.borrow_mut();
            i.position = old.position;
            i.level_vertex_id = old.level_vertex_id;
            i.game_vertex_id = old.game_vertex_id;
        }
        item.borrow_mut().parent_id = 0xFFFF;
        if let Some(owner) = self.object(new_parent).filter(|_| new_parent != 0xFFFF) {
            let mut owner = owner.borrow_mut();
            owner.children.push(id);
            let mut i = item.borrow_mut();
            i.parent_id = new_parent;
            i.position = owner.position;
            i.level_vertex_id = owner.level_vertex_id;
            i.game_vertex_id = owner.game_vertex_id;
        }
        self.switchables_dirty.set(true);
    }

    /// `spawn_supplies`: what a new object starts with, as its children. A person's
    /// or trader's PDA and their character's supplies come first (unless their
    /// spawn data forbids them), then the [spawn] items of the object's own spawn
    /// data. The actor's are the player's own.
    pub fn spawn_supplies(&self, core: &Core, object: &ServerRef) -> Result<(), String> {
        let (owner, is_trader, character, position, level_vertex, game_vertex, own_supplies) = {
            let o = object.borrow();
            (
                o.id,
                o.kind.is_trader(),
                o.trader.specific_character.clone(),
                o.position,
                o.level_vertex_id,
                o.game_vertex_id,
                !o.custom_data.contains("dont_spawn_character_supplies"),
            )
        };
        if owner == 0 {
            return Ok(());
        }
        if is_trader {
            // `CSE_ALifeTraderAbstract::spawn_supplies`: their PDA, then their character's
            // supplies.
            if core.system_ini().borrow().section_exist("device_pda")
                && let Some(pda) = self.spawn_item(
                    core,
                    "device_pda",
                    SpawnPlace {
                        position,
                        level_vertex,
                        game_vertex,
                    },
                    owner,
                    true,
                )
            {
                let mut pda = pda.borrow_mut();
                if pda.kind.is(Kind::Pda) {
                    pda.original_owner = owner;
                    pda.pda_character = character.clone();
                }
            }
            if !character.is_empty() && own_supplies {
                let supplies = self
                    .characters(core)
                    .find(&character)
                    .map(|description| description.supplies.clone());
                if let Some(supplies) = supplies {
                    self.spawn_supplies_from(core, object, &supplies)?;
                }
            }
        }
        if let Some(still) = self.object(owner) {
            let custom_data = still.borrow().custom_data.clone();
            self.spawn_supplies_from(core, &still, &custom_data)?;
        }
        Ok(())
    }

    /// `CALifeSimulatorBase::spawn_item`: `alife():create(section, position, level
    /// vertex, game vertex[, parent])`.
    pub fn spawn_item(
        &self,
        core: &Core,
        section: &str,
        place: SpawnPlace,
        parent: u16,
        registration: bool,
    ) -> Option<ServerRef> {
        let SpawnPlace {
            position,
            level_vertex,
            game_vertex,
        } = place;
        let (script, object) = self.create_entity(core, section)?;
        {
            let mut o = object.borrow_mut();
            o.section_name = section.to_string();
            o.rp = 0xFF;
            o.id = self.new_id();
            o.parent_id = parent;
            o.phantom_id = 0xFFFF;
            o.position = position;
            o.version = SPAWN_VERSION;
            o.script_version = self.script_version.get();
            o.name_replace = name_with_id(section, o.id);
            // Weapons come with a full magazine.
            if o.kind.is(Kind::Weapon) {
                o.ammo_elapsed = o.magazine_size;
            }
            o.level_vertex_id = level_vertex;
            o.game_vertex_id = game_vertex;
            o.spawn_id = 0xFFFF;
        }
        if let Some(owner) = self.object(parent).filter(|_| parent != 0xFFFF) {
            let owner = owner.borrow();
            let mut o = object.borrow_mut();
            o.position = owner.position;
            o.level_vertex_id = owner.level_vertex_id;
            o.game_vertex_id = owner.game_vertex_id;
        }
        self.adopt(core, script, &object);
        let registered = if registration {
            self.register_object(core, &object)
        } else {
            Ok(())
        };
        if let Err(error) = registered
            .and_then(|()| self.spawn_supplies(core, &object))
            .and_then(|()| core.virtual_nothing(&object, "on_spawn", &[]))
        {
            core.log(
                LogLevel::Error,
                &format!("alife: creating {}: {error}", object.borrow().name_replace),
            );
        }
        Some(object)
    }

    /// `CALifeSimulatorBase::release`: `on_unregister`, then out of the registries,
    /// with its children.
    pub fn release(&self, core: &Core, object: &ServerRef) {
        let (id, children) = {
            let o = object.borrow();
            (o.id, o.children.clone())
        };
        // Its children (what it carries) go with it.
        for child in children {
            if let Some(child) = self.object(child) {
                self.release(core, &child);
            }
        }
        if let Err(error) = core.virtual_nothing(object, "on_unregister", &[]) {
            core.log(
                LogLevel::Error,
                &format!("alife: releasing {}: {error}", object.borrow().name_replace),
            );
        }
        if object.borrow().online {
            self.notify(core, object, false);
        }
        core.level_object_gone(id); // an item's level object, if the scripts had asked for one
        let (story_id, parent_id, name_replace) = {
            let o = object.borrow();
            (o.story_id, o.parent_id, o.name_replace.clone())
        };
        if !name_replace.is_empty() {
            let mut by_name = self.by_name.borrow_mut();
            if by_name.get(&name_replace) == Some(&id) {
                by_name.remove(&name_replace);
            }
        }
        if story_id != 0xFFFF_FFFF {
            self.stories.borrow_mut().remove(&story_id);
        }
        if parent_id != 0xFFFF
            && let Some(parent) = self.object(parent_id)
        {
            parent.borrow_mut().children.retain(|child| *child != id);
        }
        let entry = self.objects.borrow_mut().remove(&id);
        if let Some(entry) = entry {
            // SAFETY: the engine's own state, and a reference it took in that state's
            // registry.
            unsafe { luaL_unref(core.state(), LUA_REGISTRYINDEX, entry.script) };
        }
        self.free_id(id);
        self.switchables_dirty.set(true);
    }

    /// A squad's member came or went
    /// (`cse_alife_online_offline_group:register_member` and `unregister_member`).
    pub fn on_group_member(&self, group_id: u16, member: u16, added: bool) {
        if let Some(monster) = self.object(member) {
            let mut monster = monster.borrow_mut();
            if monster.kind.is(Kind::Monster) {
                monster.group_id = if added { group_id } else { 0xFFFF };
            }
        }
        self.switchables_dirty.set(true);
    }

    /// `CSE_ALifeOnlineOfflineGroup::register_member`.
    pub fn group_register_member(&self, group: &ServerRef, member: u16) {
        {
            let mut g = group.borrow_mut();
            if g.members.contains(&member) {
                return;
            }
            g.members.push(member);
            if !g.in_simulator {
                return;
            }
        }
        let (group_id, first_member) = {
            let g = group.borrow();
            (g.id, g.members.len() == 1)
        };
        self.on_group_member(group_id, member, true);
        // The first member gives the squad its place and pace.
        if first_member
            && let Some(first) = self
                .object(member)
                .filter(|first| !Rc::ptr_eq(first, group))
        {
            let first = first.borrow();
            if first.kind.is(Kind::Monster) {
                let mut g = group.borrow_mut();
                g.position = first.position;
                g.level_vertex_id = first.level_vertex_id;
                g.game_vertex_id = first.game_vertex_id;
                g.going_speed = first.travel_speed;
                g.level_going_speed = first.level_travel_speed;
            }
        }
    }

    /// `CSE_ALifeOnlineOfflineGroup::unregister_member`.
    pub fn group_unregister_member(&self, group: &ServerRef, member: u16) {
        let (group_id, in_simulator) = {
            let mut g = group.borrow_mut();
            g.members.retain(|m| *m != member);
            (g.id, g.in_simulator)
        };
        if in_simulator {
            self.on_group_member(group_id, member, false);
        }
    }

    /// `CALifeScheduleRegistry::add` and `need_update`: the smart terrains always,
    /// the squads while they're offline (an online squad is updated by its
    /// commander's binder), and the creatures while they're alive and offline
    /// (online ones run on the level).
    fn schedulable(&self, object: &ServerObject) -> bool {
        if object.kind.is(Kind::SmartZone) {
            true
        } else if object.kind.is(Kind::Group) {
            !object.online
        } else if object.kind.is(Kind::Monster) {
            object.direct_control
                && !object.online
                && object.group_id == 0xFFFF
                && object.health > 0.001
        } else {
            false
        }
    }

    /// Marks the cached switchable candidate list dirty (e.g. after changing levels).
    pub fn mark_switchables_dirty(&self) {
        self.switchables_dirty.set(true);
    }

    /// Switches all online non-actor objects offline when leaving the current level.
    pub fn switch_all_offline_for_level_change(&self, core: &Core) {
        let groups: Vec<ServerRef> = self
            .objects
            .borrow()
            .values()
            .filter_map(|e| {
                let o = e.object.borrow();
                (o.id != 0 && o.online && o.parent_id == 0xFFFF && o.kind.is(Kind::Group))
                    .then(|| e.object.clone())
            })
            .collect();
        for group in groups {
            let _ = self.switch_offline(core, &group);
        }
        let remaining: Vec<ServerRef> = self
            .objects
            .borrow()
            .values()
            .filter_map(|e| {
                let o = e.object.borrow();
                (o.id != 0 && o.online).then(|| e.object.clone())
            })
            .collect();
        for object in remaining {
            object.borrow_mut().online = false;
            let _ = core.virtual_nothing(&object, "switch_offline", &[]);
        }
        self.online_creatures.borrow_mut().clear();
        self.switchables_dirty.set(true);
    }

    /// Rebuilds the cached list of objects that switch by themselves (people and
    /// monsters out of squads, squads, and scripted level objects) when dirty.
    fn ensure_switchables(&self, core: &Core) {
        if self.switchables_dirty.replace(false) {
            let candidates: Vec<(u16, ServerRef)> = self
                .objects
                .borrow()
                .iter()
                .map(|(id, entry)| (*id, entry.object.clone()))
                .collect();
            let mut switchables = Vec::new();
            for (id, object) in candidates {
                let (parent_id, kind, group_id) = {
                    let o = object.borrow();
                    (o.parent_id, o.kind, o.group_id)
                };
                if id == 0 || parent_id != 0xFFFF {
                    continue;
                }
                if kind.is(Kind::Group) {
                    switchables.push(id);
                } else if kind.is(Kind::Creature) {
                    if !kind.is(Kind::Monster) || group_id == 0xFFFF {
                        switchables.push(id);
                    }
                } else if self.is_level_object(core, &object.borrow()) {
                    switchables.push(id);
                }
            }
            *self.switchables.borrow_mut() = switchables;
            self.switch_cursor.set(0);
        }
    }

    /// Returns whether this is a trigger zone the scripts run: a plain space
    /// restrictor bound to `bind_restrictor`.
    pub fn is_script_zone(&self, core: &Core, object: &ServerObject) -> bool {
        if !object.kind.is(Kind::Restrictor)
            || object.kind.is(Kind::SmartZone)
            || object.kind.is(Kind::LevelChanger)
            || object.kind.is(Kind::CustomZone)
        {
            return false;
        }
        core.system_ini()
            .borrow()
            .read_string(&object.section_name, "script_binding")
            == Some("bind_restrictor.bind")
    }

    /// Returns whether a non-creature dynamic object on the current level gets
    /// a `game_object` when online: scripted zones, anomaly fields, campfires,
    /// level changers, stash boxes, helicopters, smart covers, story-ID objects,
    /// and scripted physics props/doors.
    pub fn is_level_object(&self, core: &Core, object: &ServerObject) -> bool {
        if !object.kind.is(Kind::Dynamic)
            || object.kind.is(Kind::Creature)
            || object.kind.is(Kind::Group)
            || object.kind.is(Kind::SmartZone)
        {
            return false;
        }
        if object.kind.is(Kind::LevelChanger)
            || object.kind.is(Kind::InventoryBox)
            || object.kind.is(Kind::Helicopter)
            || object.story_id != 0xFFFF_FFFF
            || object.custom_data.contains("[story_object]")
        {
            return true;
        }
        let section_flag = self
            .script_zone_sections
            .borrow()
            .get(&object.section_name)
            .copied();
        let has_binding_or_story = section_flag.unwrap_or_else(|| {
            let sys = core.system_ini();
            let sys = sys.borrow();
            let relevant = sys
                .read_string(&object.section_name, "script_binding")
                .is_some_and(|b| !b.is_empty())
                || sys
                    .read_string(&object.section_name, "story_id")
                    .is_some_and(|s| !s.is_empty());
            self.script_zone_sections
                .borrow_mut()
                .insert(object.section_name.clone(), relevant);
            relevant
        });
        if !has_binding_or_story {
            return false;
        }
        // Plain static props (`physic_object` / `physic_destroyable_object`) with empty
        // `custom_data` exit `bind_physic_object.init` immediately without binding.
        if (object.kind == Kind::Physic || object.kind == Kind::Breakable)
            && object.custom_data.trim().is_empty()
            && !object.section_name.contains("door")
            && !object.section_name.contains("projector")
            && !object.section_name.contains("search_light")
        {
            let is_generic_phys = core
                .system_ini()
                .borrow()
                .read_string(&object.section_name, "script_binding")
                == Some("bind_physic_object.init");
            if is_generic_phys {
                return false;
            }
        }
        true
    }

    /// An object came onto the level or left it: the online creatures hear of it,
    /// then the host.
    fn notify(&self, core: &Core, object: &ServerRef, online: bool) {
        {
            let o = object.borrow();
            if o.kind.is(Kind::Monster) {
                if online && o.health > 0.0 {
                    self.online_creatures.borrow_mut().entry(o.id).or_default();
                } else {
                    self.online_creatures.borrow_mut().remove(&o.id);
                }
            }
        }
        core.on_alife_switch(self, object, online);
    }

    /// Returns where a creature's logic sends it: its smart terrain's task for it,
    /// or else its squad's.
    fn task_of(&self, core: &Core, monster: &ServerRef) -> Option<SmartTerrainTask> {
        // The scripts keep a creature's smart terrain in their own field (`se_stalker`
        // and `se_monster`'s `m_smart_terrain_id`). The engine's own is for the
        // creatures that choose by themselves.
        let (id, mut smart_id, group_id) = {
            let m = monster.borrow();
            (m.id, m.smart_terrain_id, m.group_id)
        };
        let found = (|| -> Result<Option<SmartTerrainTask>, String> {
            if smart_id == 0xFFFF {
                // The engine's own field is a property of the class, so a script's own field of
                // that name is found before it.
                // SAFETY: the engine's own Lua state, which lives as long as the engine does.
                unsafe {
                    let l = core.state();
                    let top = lua_gettop(l);
                    self.push_script_object(core, id);
                    if !lua_isnil(l, -1) {
                        lua_pushstring(l, c"m_smart_terrain_id".as_ptr());
                        lua_pushcclosure(l, protected_index, 0);
                        lua_pushvalue(l, -3);
                        lua_pushvalue(l, -3);
                        if lua_pcall(l, 2, 1, 0) != 0 {
                            let message = Stack { l }.string_lenient(-1);
                            lua_settop(l, top);
                            return Err(message);
                        }
                        if lua_type(l, -1) == LUA_TNUMBER {
                            smart_id = noolith_data::cpp::f64_to_i32(lua_tonumber(l, -1)) as u16;
                        }
                    }
                    lua_settop(l, top);
                }
            }
            if smart_id != 0xFFFF
                && let Some(smart) = self.object(smart_id)
                && let Some(task) =
                    core.virtual_task(&smart, "task", &[Arg::Object(Some(monster))])?
            {
                return Ok(Some(task));
            }
            if group_id != 0xFFFF
                && let Some(squad) = self.object(group_id)
            {
                return core.virtual_task(&squad, "get_current_task", &[]);
            }
            Ok(None)
        })();
        // An error means a creature its smart terrain doesn't know (yet), and it stays.
        found.unwrap_or(None)
    }

    /// Drives online people and monsters on the level: stalker movement schemes
    /// (`patrol_path`, `level_path`, `stand`, `crouch`, `sight`), queued
    /// `ScriptAnimation` completion, stalker gunfire, scripted monster
    /// `entity_action` / `mob_home` plans, bloodsucker invisibility, and hostile
    /// monster chase & melee attacks, falling back to smart-terrain job tasks.
    fn update_online(&self, core: &Core, delta_ms: u32) {
        let level_name = core.level_name();
        if level_name.is_empty() || self.online_creatures.borrow().is_empty() {
            return;
        }
        if core.graphs().borrow_mut().level(&level_name).is_none() {
            return;
        }
        let level = self.level_id(core, &level_name);
        let clock = self.online_clock.get().wrapping_add(delta_ms);
        self.online_clock.set(clock);
        let now_global = core.host().time_global();
        let spawn = core.spawn();
        let (talk_active, _, talk_partner) = core.talk_state();
        let mut paths_left = 4i32; // A* searches a frame
        let ids: Vec<u16> = self.online_creatures.borrow().keys().copied().collect();
        let mut obstacles: Vec<noolith_data::game::level_walker::WalkerObstacle> =
            Vec::with_capacity(ids.len() + 1);
        if let Some(actor) = self.actor()
            && actor.borrow().health > 0.0
            && self.level_of_vertex(core, actor.borrow().game_vertex_id) == level
        {
            let p = actor.borrow().position;
            obstacles.push(noolith_data::game::level_walker::WalkerObstacle {
                id: 0,
                pos: [p.x, p.y, p.z],
                radius: 0.42,
                anchored: true,
            });
        }
        {
            let creatures = self.online_creatures.borrow();
            for (&cid, oc) in creatures.iter() {
                if !oc.placed {
                    continue;
                }
                let Some(srv) = self.object(cid) else {
                    continue;
                };
                let srv = srv.borrow();
                if srv.health <= 0.0 {
                    continue;
                }
                let sec = srv.section_name.as_str();
                let radius = if !srv.kind.is_trader()
                    && (sec.contains("boar")
                        || sec.contains("flesh")
                        || sec.contains("chimera")
                        || sec.contains("gigant"))
                {
                    0.55
                } else {
                    0.35
                };
                let anchored = (talk_active && talk_partner == cid)
                    || (!oc.walker.moving() && !oc.anim.is_empty());
                obstacles.push(noolith_data::game::level_walker::WalkerObstacle {
                    id: cid,
                    pos: *oc.walker.position(),
                    radius,
                    anchored,
                });
            }
        }
        for id in ids {
            let Some(monster) = self.object(id).filter(|monster| {
                let m = monster.borrow();
                m.kind.is(Kind::Monster) && m.health > 0.0
            }) else {
                continue;
            };
            let is_stalker = monster.borrow().kind.is_trader();
            let game_obj = core.find_object(id);

            // Coming onto the level, and whether it is time to think.
            let think = {
                let mut graphs = core.graphs().borrow_mut();
                let Some(graph) = graphs.level(&level_name) else {
                    return;
                };
                let mut creatures = self.online_creatures.borrow_mut();
                let Some(c) = creatures.get_mut(&id) else {
                    continue;
                };
                if !c.placed {
                    c.placed = true;
                    c.next_think = clock.wrapping_add(u32::from(id % 16) * 60);
                    let m = monster.borrow();
                    let mut at = m.position;
                    if let Some(group) = self.object(m.group_id).filter(|_| m.group_id != 0xFFFF) {
                        let group = group.borrow();
                        if group.kind.is(Kind::Group) {
                            let index = group
                                .members
                                .iter()
                                .position(|member| *member == id)
                                .unwrap_or(0) as i32;
                            if index > 0 {
                                let angle =
                                    index as f32 * 2.39996 + f32::from(group.id % 100) * 0.0628;
                                let radius = 1.2 + 0.4 * (index / 6) as f32;
                                let spread = Fvector::new(
                                    at.x + angle.cos() * radius,
                                    at.y,
                                    at.z + angle.sin() * radius,
                                );
                                if graph.valid_vertex_id(graph.vertex_id(&[
                                    spread.x,
                                    spread.y + 1.0,
                                    spread.z,
                                ])) {
                                    at = spread;
                                }
                            }
                        }
                    }
                    c.heading = m.torso.x;
                    c.walker.place(graph, &[at.x, at.y, at.z], m.torso.x);
                    let system = core.system_ini();
                    let system = system.borrow();
                    let number = |section: &str, line: &str, out: &mut f32| {
                        if let Some(f) = system
                            .read_string(section, line)
                            .map(|v| atof(v) as f32)
                            .filter(|f| *f > 0.0)
                        {
                            *out = f;
                        }
                    };
                    match system.read_string(&m.section_name, "movement_speeds") {
                        Some(speeds) => {
                            let section = get_item(speeds, 0, ',');
                            number(&section, "free_stand_walk_forward", &mut c.walk_speed);
                            number(&section, "free_stand_run_forward", &mut c.run_speed);
                        }
                        None => {
                            number(&m.section_name, "Velocity_WalkFwdNormal", &mut c.walk_speed);
                            number(&m.section_name, "Velocity_RunFwdNormal", &mut c.run_speed);
                        }
                    }
                }
                let think = clock >= c.next_think && paths_left > 0;
                if think {
                    c.next_think = clock.wrapping_add(1500);
                }
                think
            };

            // Perception / enemy lookup outside graph & creature borrows.
            let enemy_info: Option<(u16, Fvector)> = if !is_stalker {
                let scripted = game_obj
                    .as_ref()
                    .and_then(|go| go.try_borrow().ok().map(|o| o.world.script_controlled))
                    .unwrap_or(false);
                if scripted {
                    None
                } else {
                    game_obj
                        .as_ref()
                        .and_then(|go| core.best_enemy_of(go))
                        .and_then(|e| e.try_borrow().ok().map(|o| (o.desc.id, o.position())))
                }
            } else {
                None
            };

            let mut fire_script_anim = false;
            let mut fire_waypoint: Option<(i32, u32)> = None;
            let mut fire_cover_selector: Option<(c_int, Option<c_int>)> = None;
            let mut stalker_fire_target: Option<(u16, Fvector)> = None;
            let mut monster_melee_target: Option<(u16, Fvector)> = None;
            let mut want_smart_task = false;

            let smart_cover_goal: Option<(Fvector, u32)> = if is_stalker {
                game_obj
                    .as_ref()
                    .and_then(|go| go.try_borrow().ok()?.person.dest_smart_cover.clone())
                    .and_then(|name| {
                        let cov_id = core.objects.borrow().values().find_map(|obj| {
                            let o = obj.try_borrow().ok()?;
                            (o.desc.name == name).then_some(o.desc.id)
                        })?;
                        let sc = self.object(cov_id)?;
                        let s = sc.borrow();
                        Some((s.position, s.level_vertex_id))
                    })
            } else {
                None
            };

            if is_stalker
                && let Some(go) = &game_obj
                && let Ok(mut o) = go.try_borrow_mut()
            {
                if !o.person.animations.is_empty() {
                    if o.person.anim_remaining_ms == 0 {
                        o.person.anim_remaining_ms = 1100;
                    }
                    if delta_ms >= o.person.anim_remaining_ms {
                        o.person.animations.remove(0);
                        o.person.anim_remaining_ms = if o.person.animations.is_empty() {
                            0
                        } else {
                            1100
                        };
                        fire_script_anim = true;
                    } else {
                        o.person.anim_remaining_ms -= delta_ms;
                    }
                }
                if o.person.item_action == 6 && clock >= o.person.next_shot_ms {
                    o.person.next_shot_ms = clock.wrapping_add(380);
                    let sight_id = o.person.sight_object;
                    let sight_vec = o.person.sight_vector;
                    let self_pos = o.position();
                    drop(o);
                    if sight_id != 0xFFFF
                        && let Some(target) = core.find_object(sight_id)
                        && let Ok(t) = target.try_borrow()
                    {
                        stalker_fire_target = Some((sight_id, t.position()));
                    } else if sight_vec.square_magnitude() > 1e-4 {
                        stalker_fire_target =
                            Some((0xFFFF, self_pos.mad(sight_vec.normalize_safe(), 25.0)));
                    }
                } else if o.person.in_smart_cover
                    && matches!(o.person.smart_cover_substate, 2 | 3)
                    && clock >= o.person.next_shot_ms
                {
                    o.person.next_shot_ms = clock.wrapping_add(850);
                    let target = o.person.smart_cover_target;
                    drop(o);
                    match target {
                        crate::game_object::SmartCoverTarget::Obj(tid) => {
                            if let Some(t) = core.find_object(tid)
                                && let Ok(tb) = t.try_borrow()
                            {
                                stalker_fire_target = Some((tid, tb.position()));
                            }
                        }
                        crate::game_object::SmartCoverTarget::Pos(tp) => {
                            stalker_fire_target = Some((0xFFFF, tp));
                        }
                        crate::game_object::SmartCoverTarget::None => {}
                    }
                }
            }

            // Look up any sight target position before borrowing `online_creatures`.
            let sight_target_pos: Option<Fvector> = game_obj.as_ref().and_then(|go| {
                let o = go.try_borrow().ok()?;
                if talk_active && talk_partner == id {
                    return core
                        .find_object(0)
                        .and_then(|a| a.try_borrow().ok().map(|x| x.position()));
                }
                if o.person.sight_object != 0xFFFF {
                    return core
                        .find_object(o.person.sight_object)
                        .and_then(|t| t.try_borrow().ok().map(|x| x.position()));
                }
                if matches!(o.person.sight_type, 2 | 5 | 10)
                    && o.person.sight_vector.square_magnitude() > 1e-4
                {
                    return Some(o.position() + o.person.sight_vector);
                }
                if o.person.sight_type == 3 && o.person.sight_vector.square_magnitude() > 1e-4 {
                    return Some(o.person.sight_vector);
                }
                o.person
                    .desired_direction
                    .and_then(|dir| (dir.square_magnitude() > 1e-4).then(|| o.position() + dir))
            });

            {
                let mut graphs = core.graphs().borrow_mut();
                let Some(graph) = graphs.level(&level_name) else {
                    return;
                };
                let mut creatures = self.online_creatures.borrow_mut();
                let Some(c) = creatures.get_mut(&id) else {
                    continue;
                };
                let here = *c.walker.position();
                let here_v = Fvector::new(here[0], here[1], here[2]);

                if is_stalker {
                    if let Some(go) = &game_obj
                        && let Ok(mut o) = go.try_borrow_mut()
                    {
                        c.crouch = o.person.body_state == 0;
                        c.invisible = false;
                        c.anim = o
                            .person
                            .animations
                            .first()
                            .map(|a| a.name.clone())
                            .unwrap_or_default();
                        let talking_here = talk_active && talk_partner == id;
                        if talking_here || !o.person.movement_enabled || o.person.movement_type == 2
                        {
                            if c.walker.moving() {
                                c.walker.place(graph, &here, c.heading);
                            }
                            c.running = false;
                            o.person.path_completed = true;
                            if let Some((cp, _)) = smart_cover_goal
                                && ((cp.x - here[0]).powi(2) + (cp.z - here[2]).powi(2)).sqrt()
                                    <= 1.5
                            {
                                o.person.in_smart_cover = true;
                                if think {
                                    fire_cover_selector = o.person.smart_cover_target_selector;
                                }
                            }
                        } else if let Some((cp, cvid)) = smart_cover_goal {
                            let far = ((cp.x - here[0]).powi(2) + (cp.z - here[2]).powi(2)).sqrt();
                            if far <= 1.5 {
                                if c.walker.moving() {
                                    c.walker.place(graph, &here, c.heading);
                                }
                                c.running = false;
                                o.person.in_smart_cover = true;
                                o.person.path_completed = true;
                                if think {
                                    fire_cover_selector = o.person.smart_cover_target_selector;
                                }
                            } else {
                                o.person.in_smart_cover = false;
                                o.person.path_completed = false;
                                c.running = o.person.movement_type == 1;
                                let p = [cp.x, cp.y, cp.z];
                                let target = if graph.valid_vertex_id(cvid) {
                                    cvid
                                } else {
                                    graph.vertex_near(&p)
                                };
                                if paths_left > 0
                                    && (target != c.target_vertex || !c.walker.moving())
                                {
                                    paths_left -= 1;
                                    c.target_vertex = target;
                                    let _ = c.walker.go_to(graph, target, &p, 60000);
                                }
                            }
                        } else if o.person.path_type == 2
                            && !o.person.patrol_path.is_empty()
                            && let Some(path) = spawn
                                .as_ref()
                                .and_then(|sp| sp.patrols().get(&o.person.patrol_path))
                            && !path.points.is_empty()
                        {
                            c.running = o.person.movement_type == 1;
                            if c.patrol_name != o.person.patrol_path {
                                c.patrol_name = o.person.patrol_path.clone();
                                c.patrol_point = if matches!(o.person.patrol_start, 2 | 4) {
                                    path.points
                                        .iter()
                                        .enumerate()
                                        .min_by(|(_, a), (_, b)| {
                                            let da = (a.position[0] - here[0]).powi(2)
                                                + (a.position[2] - here[2]).powi(2);
                                            let db = (b.position[0] - here[0]).powi(2)
                                                + (b.position[2] - here[2]).powi(2);
                                            da.total_cmp(&db)
                                        })
                                        .map_or(0, |(idx, _)| idx)
                                } else {
                                    0
                                };
                                c.patrol_arrived = false;
                                c.target_vertex = 0xFFFF_FFFF;
                            }
                            let idx = c.patrol_point.min(path.points.len() - 1);
                            o.person.current_point_index = idx as u32;
                            let pt = &path.points[idx];
                            let far = ((pt.position[0] - here[0]).powi(2)
                                + (pt.position[2] - here[2]).powi(2))
                            .sqrt();
                            if far <= 0.85 {
                                if !c.patrol_arrived {
                                    c.patrol_arrived = true;
                                    fire_waypoint = Some((o.person.movement_type, idx as u32));
                                    let next_idx = path
                                        .links
                                        .iter()
                                        .find(|l| l.from as usize == idx)
                                        .map(|l| l.to as usize)
                                        .or_else(|| {
                                            (o.person.patrol_route == 1 && path.points.len() > 1)
                                                .then_some((idx + 1) % path.points.len())
                                        });
                                    if let Some(next_idx) =
                                        next_idx.filter(|&n| n < path.points.len() && n != idx)
                                    {
                                        c.patrol_point = next_idx;
                                        c.patrol_arrived = false;
                                        c.target_vertex = 0xFFFF_FFFF;
                                        o.person.current_point_index = next_idx as u32;
                                        o.person.path_completed = false;
                                    } else {
                                        o.person.path_completed = true;
                                    }
                                }
                            } else {
                                o.person.path_completed = false;
                                let target = if graph.valid_vertex_id(pt.level_vertex) {
                                    pt.level_vertex
                                } else {
                                    graph.vertex_near(&pt.position)
                                };
                                if paths_left > 0
                                    && (target != c.target_vertex || !c.walker.moving())
                                {
                                    paths_left -= 1;
                                    c.target_vertex = target;
                                    let _ = c.walker.go_to(graph, target, &pt.position, 60000);
                                }
                            }
                        } else if o.person.dest_level_vertex != 0xFFFF_FFFF
                            && graph.valid_vertex_id(o.person.dest_level_vertex)
                        {
                            c.running = o.person.movement_type == 1;
                            let target = o.person.dest_level_vertex;
                            let p = match o.person.desired_position {
                                Some(dp) => [dp.x, dp.y, dp.z],
                                None => graph.position(target),
                            };
                            let far = ((p[0] - here[0]).powi(2) + (p[2] - here[2]).powi(2)).sqrt();
                            if far <= 0.85 {
                                o.person.path_completed = true;
                            } else {
                                o.person.path_completed = false;
                                if paths_left > 0
                                    && (target != c.target_vertex || !c.walker.moving())
                                {
                                    paths_left -= 1;
                                    c.target_vertex = target;
                                    let _ = c.walker.go_to(graph, target, &p, 60000);
                                }
                            }
                        } else {
                            want_smart_task = think;
                        }
                    } else {
                        want_smart_task = think;
                    }
                } else if let Some(go) = &game_obj
                    && let Ok(mut o) = go.try_borrow_mut()
                {
                    c.crouch = false;
                    let is_bloodsucker = o.desc.section.contains("bloodsucker");
                    if o.world.script_controlled && !o.world.monster_actions.is_empty() {
                        c.invisible = o.world.invisible;
                        let mut finished = false;
                        let mut move_done = true;
                        if let Some(act) = o.world.monster_actions.first().cloned() {
                            if let Some(anim) = &act.animation {
                                c.anim = if !anim.anim_name.is_empty() {
                                    anim.anim_name.clone()
                                } else {
                                    match anim.anim_type {
                                        1 => "sit_idle_0",
                                        2 => "lie_idle_0",
                                        3 => "eat_0",
                                        4 => "sleep_0",
                                        5 => "turn_left_0",
                                        6 => "danger_0",
                                        7 => "stand_attack_0",
                                        _ => "stand_idle_0",
                                    }
                                    .to_string()
                                };
                            }
                            if let Some(watch) = &act.watch {
                                let look_delta = if watch.target_id != 0xFFFF {
                                    self.objects
                                        .borrow()
                                        .get(&watch.target_id)
                                        .and_then(|t| {
                                            t.object.try_borrow().ok().map(|to| to.position)
                                        })
                                        .map(|tp| (tp.x - here[0], tp.z - here[2]))
                                } else if watch.sight_type == 3 {
                                    Some((watch.direction.x - here[0], watch.direction.z - here[2]))
                                } else {
                                    Some((watch.direction.x, watch.direction.z))
                                };
                                if let Some((dx, dz)) = look_delta
                                    && dx * dx + dz * dz > 1e-4
                                {
                                    c.heading = (-dx).atan2(dz);
                                }
                            }
                            if let Some(mv) = &act.movement {
                                c.running = matches!(mv.move_type, 1 | 2 | 7);
                                if !mv.patrol_path.is_empty()
                                    && let Some(path) = spawn
                                        .as_ref()
                                        .and_then(|sp| sp.patrols().get(&mv.patrol_path))
                                    && !path.points.is_empty()
                                {
                                    if c.patrol_name != mv.patrol_path {
                                        c.patrol_name = mv.patrol_path.clone();
                                        c.patrol_point = 0;
                                        c.patrol_arrived = false;
                                        c.target_vertex = 0xFFFF_FFFF;
                                    }
                                    let idx = c.patrol_point.min(path.points.len() - 1);
                                    o.person.current_point_index = idx as u32;
                                    let pt = &path.points[idx];
                                    let far = ((pt.position[0] - here[0]).powi(2)
                                        + (pt.position[2] - here[2]).powi(2))
                                    .sqrt();
                                    if far <= 1.0 {
                                        if !c.patrol_arrived {
                                            c.patrol_arrived = true;
                                            fire_waypoint = Some((mv.move_type, idx as u32));
                                            let next_idx = path
                                                .links
                                                .iter()
                                                .find(|l| l.from as usize == idx)
                                                .map(|l| l.to as usize);
                                            if let Some(next_idx) =
                                                next_idx.filter(|&n| n < path.points.len())
                                            {
                                                c.patrol_point = next_idx;
                                                c.patrol_arrived = false;
                                                c.target_vertex = 0xFFFF_FFFF;
                                                move_done = false;
                                            }
                                        }
                                    } else {
                                        move_done = false;
                                        let target = if graph.valid_vertex_id(pt.level_vertex) {
                                            pt.level_vertex
                                        } else {
                                            graph.vertex_near(&pt.position)
                                        };
                                        if paths_left > 0
                                            && (target != c.target_vertex || !c.walker.moving())
                                        {
                                            paths_left -= 1;
                                            c.target_vertex = target;
                                            let _ =
                                                c.walker.go_to(graph, target, &pt.position, 60000);
                                        }
                                    }
                                } else if let Some(dp) = mv.dest_position {
                                    let p = [dp.x, dp.y, dp.z];
                                    let far = ((p[0] - here[0]).powi(2) + (p[2] - here[2]).powi(2))
                                        .sqrt();
                                    if far > 1.0 {
                                        move_done = false;
                                        let target = graph.vertex_near(&p);
                                        if paths_left > 0
                                            && (target != c.target_vertex || !c.walker.moving())
                                        {
                                            paths_left -= 1;
                                            c.target_vertex = target;
                                            let _ = c.walker.go_to(graph, target, &p, 60000);
                                        }
                                    }
                                }
                            }
                            let elapsed = now_global.wrapping_sub(act.started_ms) as f64;
                            finished = match &act.condition {
                                Some(cond) if cond.flags & 64 != 0 => elapsed >= cond.duration_ms,
                                Some(cond) if cond.flags & 1 != 0 => move_done,
                                Some(cond) => elapsed >= cond.duration_ms.max(900.0),
                                None => move_done && elapsed >= 600.0,
                            };
                        }
                        if finished {
                            o.world.monster_actions.remove(0);
                        }
                    } else if let Some((enemy_id, enemy_pos)) = enemy_info {
                        let dist = here_v.distance_to(enemy_pos);
                        let max_chase = o
                            .world
                            .home
                            .as_ref()
                            .map_or(38.0, |h| h.max_radius.max(25.0));
                        if dist <= max_chase {
                            if is_bloodsucker && !o.world.manual_invisibility {
                                o.world.invisible = dist > 3.2;
                            }
                            c.invisible = o.world.invisible;
                            if dist <= 2.3 {
                                if c.walker.moving() {
                                    c.walker.place(graph, &here, c.heading);
                                }
                                let dx = enemy_pos.x - here[0];
                                let dz = enemy_pos.z - here[2];
                                if dx * dx + dz * dz > 1e-4 {
                                    c.heading = (-dx).atan2(dz);
                                }
                                if clock >= c.next_attack {
                                    c.next_attack = clock.wrapping_add(1400);
                                    c.attack_anim_until = clock.wrapping_add(650);
                                    monster_melee_target = Some((enemy_id, enemy_pos));
                                }
                            } else {
                                c.running = true;
                                let p = [enemy_pos.x, enemy_pos.y, enemy_pos.z];
                                let target = graph.vertex_near(&p);
                                if paths_left > 0
                                    && (target != c.target_vertex || !c.walker.moving())
                                {
                                    paths_left -= 1;
                                    c.target_vertex = target;
                                    let _ = c.walker.go_to(graph, target, &p, 40000);
                                }
                            }
                        } else {
                            if is_bloodsucker && !o.world.manual_invisibility {
                                o.world.invisible = false;
                            }
                            c.invisible = o.world.invisible;
                            want_smart_task = think;
                        }
                        c.anim = if clock < c.attack_anim_until {
                            "@attack".to_string()
                        } else if !o.world.override_animation.is_empty() {
                            o.world.override_animation.clone()
                        } else {
                            String::new()
                        };
                    } else {
                        if is_bloodsucker && !o.world.manual_invisibility {
                            o.world.invisible = false;
                        }
                        c.invisible = o.world.invisible;
                        c.anim = if !o.world.override_animation.is_empty() {
                            o.world.override_animation.clone()
                        } else {
                            String::new()
                        };
                        if let Some(home) = &o.world.home {
                            if think {
                                let home_pt = if let Some(vid) = home
                                    .path
                                    .strip_prefix("vertex_")
                                    .and_then(|v| v.parse::<u32>().ok())
                                {
                                    graph
                                        .valid_vertex_id(vid)
                                        .then(|| (vid, graph.position(vid)))
                                } else {
                                    spawn
                                        .as_ref()
                                        .and_then(|sp| sp.patrols().get(&home.path))
                                        .filter(|p| !p.points.is_empty())
                                        .map(|p| {
                                            let idx = ((clock / 3000) as usize + usize::from(id))
                                                % p.points.len();
                                            let pt = &p.points[idx];
                                            (pt.level_vertex, pt.position)
                                        })
                                };
                                if let Some((hvid, hp)) = home_pt {
                                    let far = ((hp[0] - here[0]).powi(2)
                                        + (hp[2] - here[2]).powi(2))
                                    .sqrt();
                                    let target = if graph.valid_vertex_id(hvid) {
                                        hvid
                                    } else {
                                        graph.vertex_near(&hp)
                                    };
                                    if far > 2.0 && paths_left > 0 && !c.walker.moving() {
                                        paths_left -= 1;
                                        c.running = far > home.middle_radius.max(12.0);
                                        c.target_vertex = target;
                                        let _ = c.walker.go_to(graph, target, &hp, 40000);
                                    }
                                }
                            }
                        } else {
                            want_smart_task = think;
                        }
                    }
                } else {
                    want_smart_task = think;
                }
            }

            let task = if want_smart_task {
                self.task_of(core, &monster)
            } else {
                None
            };
            let task = task
                .filter(|task| self.level_of_vertex(core, task.game_vertex_id) == level)
                .map(|task| {
                    let position = if task.patrol.is_empty() {
                        core.vertex_position(task.game_vertex_id, task.level_vertex_id)
                    } else {
                        task.task_position
                    };
                    (task.level_vertex_id, position)
                });

            {
                let mut graphs = core.graphs().borrow_mut();
                let (Some(graph), cross) = graphs.level_and_cross(&level_name) else {
                    return;
                };
                let mut creatures = self.online_creatures.borrow_mut();
                let Some(c) = creatures.get_mut(&id) else {
                    continue;
                };
                if let Some((task_vertex, p)) = task {
                    let here = *c.walker.position();
                    let (dx, dz) = (p.x - here[0], p.z - here[2]);
                    let far = (dx * dx + dz * dz).sqrt();
                    let target = if graph.valid_vertex_id(task_vertex) {
                        task_vertex
                    } else {
                        graph.vertex_near(&[p.x, p.y, p.z])
                    };
                    if far > 1.0
                        && paths_left > 0
                        && (target != c.target_vertex || !c.walker.moving())
                    {
                        paths_left -= 1;
                        c.target_vertex = target;
                        c.running = far > 40.0;
                        if !c.walker.go_to(graph, target, &[p.x, p.y, p.z], 60000) {
                            c.next_think = clock.wrapping_add(10000);
                        }
                    }
                }
                let dt_s = delta_ms as f32 / 1000.0;
                let base_speed = if c.running { c.run_speed } else { c.walk_speed };
                let speed = if c.crouch {
                    base_speed * 0.65
                } else {
                    base_speed
                };
                let last_vertex = c.walker.vertex();
                let self_anchored = (talk_active && talk_partner == id)
                    || game_obj.as_ref().is_some_and(|go| {
                        go.try_borrow().is_ok_and(|o| {
                            is_stalker
                                && (!o.person.movement_enabled || o.person.movement_type == 2)
                        })
                    });
                let self_radius = obstacles
                    .iter()
                    .find(|o| o.id == id)
                    .map_or(0.35, |o| o.radius);
                c.walker.update_steered(
                    graph,
                    dt_s,
                    speed,
                    4.0,
                    id,
                    self_radius,
                    self_anchored,
                    &obstacles,
                );
                if let Some(slot) = obstacles.iter_mut().find(|o| o.id == id) {
                    slot.pos = *c.walker.position();
                    slot.anchored = self_anchored;
                }
                let p = *c.walker.position();
                if c.walker.moving() && sight_target_pos.is_none() {
                    c.heading = c.walker.heading();
                } else if let Some(look_at) = sight_target_pos {
                    let (dx, dz) = (look_at.x - p[0], look_at.z - p[2]);
                    if dx * dx + dz * dz > 1e-4 {
                        let desired = (-dx).atan2(dz);
                        let mut diff = (desired - c.heading + std::f32::consts::PI)
                            .rem_euclid(std::f32::consts::TAU)
                            - std::f32::consts::PI;
                        let max_turn = 4.5 * dt_s;
                        diff = diff.clamp(-max_turn, max_turn);
                        c.heading += diff;
                    }
                }
                let mut m = monster.borrow_mut();
                m.position = Fvector::new(p[0], p[1], p[2]);
                m.torso.x = c.heading;
                if c.walker.vertex() != last_vertex && graph.valid_vertex_id(c.walker.vertex()) {
                    m.level_vertex_id = c.walker.vertex();
                    if let Some(game_vertex) = cross
                        .map(|cross| cross.vertex(c.walker.vertex()).game_vertex)
                        .filter(|gv| *gv != INVALID_GAME_VERTEX)
                    {
                        m.game_vertex_id = game_vertex;
                    }
                }
            }

            // Fire deferred callbacks & combat actions now that all graph/creature borrows are dropped.
            if let Some(go) = &game_obj {
                if fire_script_anim {
                    let cb = core.script_callback_id("script_animation");
                    if cb >= 0 && go.try_borrow().is_ok_and(|o| o.has_callback(cb)) {
                        core.object_callback(go, cb, &[Arg::GameObject(Some(go)), Arg::Bool(true)]);
                    }
                }
                if let Some((action_type, pt_idx)) = fire_waypoint {
                    let cb = core.script_callback_id("patrol_path_in_point");
                    if cb >= 0 && go.try_borrow().is_ok_and(|o| o.has_callback(cb)) {
                        core.object_callback(
                            go,
                            cb,
                            &[
                                Arg::GameObject(Some(go)),
                                Arg::Number(f64::from(action_type)),
                                Arg::Number(f64::from(pt_idx)),
                            ],
                        );
                    }
                }
                if let Some((fn_ref, obj_ref)) = fire_cover_selector {
                    let l = core.state();
                    // SAFETY: `l` is the engine's live Lua state; registry refs belong to `go`.
                    unsafe {
                        let top = lua_gettop(l);
                        lua_pushcclosure(l, crate::engine::traceback, 0);
                        lua_rawgeti(l, LUA_REGISTRYINDEX, fn_ref);
                        let nargs = if let Some(obj_ref) = obj_ref {
                            lua_rawgeti(l, LUA_REGISTRYINDEX, obj_ref);
                            core.push_game_object(go);
                            2
                        } else {
                            core.push_game_object(go);
                            1
                        };
                        if lua_pcall(l, nargs, 0, top + 1) != 0 {
                            let msg = Stack { l }.string_lenient(-1);
                            core.log(
                                LogLevel::Error,
                                &format!("smart_cover_target_selector: {msg}"),
                            );
                        }
                        lua_settop(l, top);
                    }
                }
            }
            if let Some((target_id, target_pos)) = stalker_fire_target {
                self.fire_stalker_shot(core, id, monster.borrow().position, target_id, target_pos);
            }
            if let Some((target_id, target_pos)) = monster_melee_target {
                let (m_pos, section) = {
                    let m = monster.borrow();
                    (m.position, m.section_name.clone())
                };
                self.apply_monster_melee(core, id, m_pos, &section, target_id, target_pos);
            }
        }
    }

    fn fire_stalker_shot(
        &self,
        core: &Core,
        shooter_id: u16,
        shooter_pos: Fvector,
        target_id: u16,
        target_pos: Fvector,
    ) {
        let mut wpn_section = "wpn_ak74u".to_string();
        let mut wpn_id: u32 = 0xFFFF;
        if let Some(holder) = self.object(shooter_id) {
            for child_id in holder.borrow().children.clone() {
                if let Some(child) = self.object(child_id) {
                    let c = child.borrow();
                    if c.kind.is(Kind::Weapon) {
                        wpn_section = c.section_name.clone();
                        wpn_id = u32::from(child_id);
                        if !wpn_section.contains("pm") && !wpn_section.contains("pb") {
                            break;
                        }
                    }
                }
            }
        }
        let (power, impulse, speed, max_distance, snd_shoot) = {
            let sys = core.system_ini();
            let sys = sys.borrow();
            let num = |line: &str, fallback: f32| {
                sys.read_string(&wpn_section, line)
                    .map(|v| atof(&get_item(v, 0, ',')) as f32)
                    .filter(|f| *f > 0.0)
                    .unwrap_or(fallback)
            };
            let snd = sys
                .read_string(&wpn_section, "snd_shoot")
                .map(|v| get_item(v, 0, ','))
                .unwrap_or_default();
            (
                num("hit_power", 0.22).clamp(0.10, 0.45),
                num("hit_impulse", 60.0),
                num("bullet_speed", 550.0).max(320.0),
                num("fire_distance", 200.0).max(150.0),
                snd,
            )
        };
        let origin = [shooter_pos.x, shooter_pos.y + 1.45, shooter_pos.z];
        let aim = [
            target_pos.x - origin[0],
            (target_pos.y + 1.1) - origin[1],
            target_pos.z - origin[2],
        ];
        let dist = (aim[0] * aim[0] + aim[1] * aim[1] + aim[2] * aim[2]).sqrt();
        if dist < 0.05 {
            return;
        }
        let aim_dir = [aim[0] / dist, aim[1] / dist, aim[2] / dist];
        let sniper = core
            .find_object(shooter_id)
            .and_then(|o| o.try_borrow().ok().map(|x| x.world.sniper_fire_mode))
            .unwrap_or(false);
        let dir = noolith_data::game::weapon::random_direction(
            &aim_dir,
            if sniper { 0.012 } else { 0.04 },
        );
        if !snd_shoot.is_empty() {
            let _ = core.host().start_sound(&crate::engine::SoundPlay {
                name: snd_shoot,
                positioned: true,
                position: origin,
                volume: 1.0,
                ..crate::engine::SoundPlay::default()
            });
        }
        let shot = noolith_data::game::weapon::Shot {
            origin,
            direction: dir,
            speed,
            power,
            impulse,
            max_distance,
            armor_piercing: 0.35,
            pierce: 1.0,
            air_resistance: 1.0,
            kind: noolith_data::game::combat::HitType::FireWound,
            tracer: true,
            ricochet: true,
            who: u32::from(shooter_id),
            weapon: wpn_id,
            ..noolith_data::game::weapon::Shot::default()
        };
        if core.external_ballistics() {
            core.npc_shots.borrow_mut().push((shot, shooter_id));
            return;
        }
        // Headless fallback for script harness & unit tests.
        let hit_chance = (1.0 - (dist / 90.0) * 0.55).clamp(0.2, 0.85);
        let roll = (self.random() % 1000) as f32 / 1000.0;
        if target_id == 0xFFFF || roll > hit_chance {
            return;
        }
        if target_id == 0 {
            let hit = noolith_data::game::combat::Hit {
                kind: noolith_data::game::combat::HitType::FireWound,
                power: power * 0.4,
                impulse: shot.impulse,
                armor_piercing: shot.armor_piercing,
                direction: dir,
                who: u32::from(shooter_id),
                weapon: wpn_id,
                ..noolith_data::game::combat::Hit::default()
            };
            if let Some(player) = core.game_actor() {
                player.borrow_mut().take_hit(&hit);
            }
            core.pending_actor_hits.borrow_mut().push(hit);
        } else {
            self.damage_online_creature(core, target_id, power * 0.5, dir, shooter_id);
        }
    }

    fn apply_monster_melee(
        &self,
        core: &Core,
        attacker_id: u16,
        attacker_pos: Fvector,
        section: &str,
        target_id: u16,
        target_pos: Fvector,
    ) {
        let power = core
            .system_ini()
            .borrow()
            .read_string(section, "hit_power")
            .map(|v| (atof(v) as f32).clamp(0.08, 0.45))
            .unwrap_or(0.18);
        let delta = (target_pos - attacker_pos).normalize_safe();
        let dir = [delta.x, delta.y, delta.z];
        if target_id == 0 {
            let hit = noolith_data::game::combat::Hit {
                kind: noolith_data::game::combat::HitType::Wound,
                power,
                impulse: 80.0,
                direction: dir,
                who: u32::from(attacker_id),
                ..noolith_data::game::combat::Hit::default()
            };
            if !core.external_ballistics()
                && let Some(player) = core.game_actor()
            {
                player.borrow_mut().take_hit(&hit);
            }
            core.pending_actor_hits.borrow_mut().push(hit);
        } else {
            self.damage_online_creature(core, target_id, power, dir, attacker_id);
        }
    }

    fn damage_online_creature(
        &self,
        core: &Core,
        victim_id: u16,
        power: f32,
        dir: [f32; 3],
        who_id: u16,
    ) {
        let invulnerable = core
            .find_object(victim_id)
            .and_then(|o| o.try_borrow().ok().map(|x| x.invulnerable))
            .unwrap_or(false);
        core.notify_creature_hit(victim_id, power, dir, who_id);
        if invulnerable || power <= 0.0 {
            return;
        }
        let Some(server) = self.object(victim_id) else {
            return;
        };
        let next = server.borrow().health - power;
        if next <= 0.0 {
            if let Some(go) = core.find_object(victim_id)
                && let Ok(mut o) = go.try_borrow_mut()
            {
                o.world.death_time_ms = core.host().time_global();
            }
            core.alife_died(victim_id, who_id);
        } else {
            self.set_health(victim_id, next);
        }
    }

    /// Returns the online people and monsters where they are this frame.
    pub fn online_poses(&self) -> Vec<OnlinePose> {
        self.online_creatures
            .borrow()
            .iter()
            .filter(|(_, c)| c.placed)
            .map(|(id, c)| {
                let p = c.walker.position();
                OnlinePose {
                    id: *id,
                    position: Fvector::new(p[0], p[1], p[2]),
                    heading: c.heading,
                    movement: if c.walker.moving() {
                        if c.running { 2 } else { 1 }
                    } else {
                        0
                    },
                    crouch: c.crouch,
                    invisible: c.invisible,
                    anim: c.anim.clone(),
                }
            })
            .collect()
    }

    /// `CSE_ALifeDynamicObject::switch_online` (`add_online`). A squad's
    /// `switch_online` brings its members.
    fn switch_online(&self, core: &Core, object: &ServerRef) -> Result<(), String> {
        object.borrow_mut().online = true;
        core.virtual_nothing(object, "switch_online", &[])?;
        self.notify(core, object, true);
        let members = {
            let o = object.borrow();
            if o.kind.is(Kind::Group) {
                o.members.clone()
            } else {
                Vec::new()
            }
        };
        for id in members {
            if let Some(member) = self.object(id).filter(|member| !member.borrow().online) {
                member.borrow_mut().online = true;
                self.notify(core, &member, true);
            }
        }
        Ok(())
    }

    /// `CSE_ALifeOnlineOfflineGroup::switch_offline`: the squad goes where its
    /// first member is, and its members off the level.
    fn switch_offline(&self, core: &Core, object: &ServerRef) -> Result<(), String> {
        let members = {
            let o = object.borrow();
            if o.kind.is(Kind::Group) {
                o.members.clone()
            } else {
                Vec::new()
            }
        };
        if let Some(first) = members
            .first()
            .and_then(|first| self.object(*first))
            .filter(|first| !Rc::ptr_eq(first, object))
        {
            let first = first.borrow();
            let mut group = object.borrow_mut();
            group.position = first.position;
            group.level_vertex_id = first.level_vertex_id;
            group.game_vertex_id = first.game_vertex_id;
        }
        for id in members {
            if let Some(member) = self.object(id).filter(|member| member.borrow().online) {
                member.borrow_mut().online = false;
                self.notify(core, &member, false);
            }
        }
        object.borrow_mut().online = false;
        core.virtual_nothing(object, "switch_offline", &[])?;
        self.notify(core, object, false);
        Ok(())
    }

    /// `CALifeSwitchManager::try_switch_online` and `try_switch_offline`
    /// (`CSE_ALifeDynamicObject`'s and `CSE_ALifeOnlineOfflineGroup`'s): online
    /// within the online distance and offline past the offline distance, with the
    /// switch factor's margin between them. A squad goes by the nearest of its
    /// members.
    fn try_switch(
        &self,
        core: &Core,
        object: &ServerRef,
        actor: Fvector,
        actor_level: i32,
    ) -> Result<(), String> {
        let online_distance = self.switch_distance.get() * (1.0 - self.switch_factor);
        let offline_distance = self.switch_distance.get() * (1.0 + self.switch_factor);
        let near = |o: &ServerObject, far: f32| {
            actor_level != 0xFF
                && self.level_of_vertex(core, o.game_vertex_id) == actor_level
                && distance(o.position, actor) <= far
        };
        let any_near = |far: f32| {
            let o = object.borrow();
            if o.kind.is(Kind::Group) {
                o.members.iter().any(|id| {
                    self.object(*id).is_some_and(|member| {
                        if Rc::ptr_eq(&member, object) {
                            near(&o, far)
                        } else {
                            near(&member.borrow(), far)
                        }
                    })
                })
            } else {
                near(&o, far)
            }
        };
        let (is_empty_group, is_level_obj, online) = {
            let o = object.borrow();
            (
                o.kind.is(Kind::Group) && o.members.is_empty(),
                !o.kind.is(Kind::Creature) && !o.kind.is(Kind::Group),
                o.online,
            )
        };
        if is_empty_group {
            return Ok(());
        }
        if !online {
            // Only what's on the actor's level is in the level registry, so X-Ray asks
            // nothing else: the level first, then the object's script (otherwise a Lua call
            // for every person and monster).
            if !any_near(1e30) || !core.virtual_bool(object, "can_switch_online")? {
                return Ok(());
            }
            if !is_level_obj
                && core.virtual_bool(object, "can_switch_offline")?
                && !any_near(online_distance)
            {
                return Ok(());
            }
            self.switch_online(core, object)
        } else {
            if !core.virtual_bool(object, "can_switch_offline")? {
                return Ok(());
            }
            if core.virtual_bool(object, "can_switch_online")?
                && (any_near(offline_distance) || (is_level_obj && any_near(1e30)))
            {
                return Ok(());
            }
            self.switch_offline(core, object)
        }
    }

    /// Runs one frame of the simulator. Objects switch online and offline around
    /// the actor (a squad with all its members), and the scheduler calls `update`
    /// on the next few of the smart terrains, the offline squads and the offline
    /// creatures.
    pub fn update(&self, core: &Core, delta_ms: u32) {
        let Some(actor) = self.actor() else { return };
        let level_name = core.level_name();
        if !level_name.is_empty() {
            let game_vertex = actor.borrow().game_vertex_id;
            if game_vertex == 0xFFFF
                || self.level_of_vertex(core, game_vertex) != self.level_id(core, &level_name)
            {
                actor.borrow_mut().game_vertex_id = 0xFFFF;
                self.place_on_graphs(core, &actor);
            }
        }
        let actor_level = self.level_of_vertex(core, actor.borrow().game_vertex_id);
        // `update_switch`: slice online/offline switch evaluation across frames
        // (sweeping all objects during level-load warm-up or small worlds) so 900+
        // online level objects don't run 1,800 Lua `can_switch_*` calls every frame.
        self.ensure_switchables(core);
        let switch_batch: Vec<u16> = {
            let list = self.switchables.borrow();
            let len = list.len();
            let budget = if self.objects_per_update.get() >= 512 || len <= 64 {
                len
            } else {
                (self.objects_per_update.get() as usize * 6).clamp(48, 96)
            };
            if budget >= len {
                self.switch_cursor.set(0);
                list.clone()
            } else {
                let mut out = Vec::with_capacity(budget);
                let mut idx = self.switch_cursor.get() % len;
                for _ in 0..len {
                    let id = list[idx];
                    idx = (idx + 1) % len;
                    let relevant = self.object(id).is_some_and(|obj| {
                        let o = obj.borrow();
                        o.parent_id == 0xFFFF
                            && (o.online
                                || o.kind.is(Kind::Group)
                                || (actor_level != 0xFF
                                    && self.level_of_vertex(core, o.game_vertex_id) == actor_level))
                    });
                    if relevant {
                        out.push(id);
                        if out.len() >= budget {
                            break;
                        }
                    }
                }
                self.switch_cursor.set(idx);
                out
            }
        };
        for id in switch_batch {
            let Some(object) = self
                .object(id)
                .filter(|object| object.borrow().parent_id == 0xFFFF)
            else {
                continue;
            };
            let actor_position = actor.borrow().position;
            if let Err(error) = self.try_switch(core, &object, actor_position, actor_level) {
                core.log(
                    LogLevel::Error,
                    &format!("alife: switching {}: {error}", object.borrow().name_replace),
                );
            }
        }
        // The online people and monsters walk.
        self.update_online(core, delta_ms);
        // The scheduler: the next few, round and round.
        let total = self.object_count();
        let mut done = 0;
        for _ in 0..total {
            if done >= self.objects_per_update.get() {
                break;
            }
            let cursor = self.schedule_cursor.get();
            let (object, next) = {
                let objects = self.objects.borrow();
                let Some((id, entry)) = objects
                    .range(cursor..)
                    .next()
                    .or_else(|| objects.iter().next())
                else {
                    break;
                };
                let next = objects
                    .range((Bound::Excluded(*id), Bound::Unbounded))
                    .next()
                    .map_or(0, |(next, _)| *next);
                (entry.object.clone(), next)
            };
            self.schedule_cursor.set(next);
            if !self.schedulable(&object.borrow()) {
                continue;
            }
            done += 1;
            if let Err(error) = core.virtual_nothing(&object, "update", &[]) {
                core.log(
                    LogLevel::Error,
                    &format!("alife: {}:update: {error}", object.borrow().name_replace),
                );
            }
        }
    }

    /// One on the level was hurt, or healed: its health goes back to the
    /// simulation, as X-Ray's online object writes its `fHealth` to its server
    /// one. The dead stay dead (`died` is how one dies).
    pub fn set_health(&self, id: u16, health: f32) {
        if let Some(creature) = self.object(id) {
            let mut c = creature.borrow_mut();
            if c.kind.is(Kind::Creature) && c.health > 0.0 {
                c.health = health.clamp(0.001, 1.0);
            }
        }
    }

    /// `CALifeSimulatorBase::on_death`: a creature died on the level (`killer` is
    /// 0xFFFF for none). Its `on_death` runs (the scripts' `se_stalker:on_death`,
    /// so its smart terrain and squad hear of it), then it leaves its squad.
    pub fn died(&self, core: &Core, id: u16, killer: u16) {
        let Some(creature) = self.object(id).filter(|creature| {
            let c = creature.borrow();
            c.kind.is(Kind::Creature) && c.health > 0.0
        }) else {
            return;
        };
        creature.borrow_mut().killer_id = killer;
        let killer = if killer == 0xFFFF {
            None
        } else {
            self.object(killer)
        };
        if let Err(error) =
            core.virtual_nothing(&creature, "on_death", &[Arg::Object(killer.as_ref())])
        {
            core.log(
                LogLevel::Error,
                &format!(
                    "alife: {}:on_death: {error}",
                    creature.borrow().name_replace
                ),
            );
        }
        let group_id = {
            let mut c = creature.borrow_mut();
            if c.health > 0.0 {
                c.health = -1.0; // (a script's on_death that left out its base class's)
            }
            if c.kind.is(Kind::Monster) {
                c.group_id
            } else {
                0xFFFF
            }
        };
        // A body stays where it fell.
        self.online_creatures.borrow_mut().remove(&id);
        // `CSE_ALifeOnlineOfflineGroup::notify_on_member_death`, unless the scripts
        // took it out already.
        if let Some(group) = self
            .object(group_id)
            .filter(|group| group_id != 0xFFFF && group.borrow().kind.is(Kind::Group))
        {
            self.group_unregister_member(&group, id);
        }
        self.switchables_dirty.set(true);
    }

    /// Returns the game's clock (ms since 1 January of year 1).
    pub fn game_time(&self, core: &Core) -> u64 {
        core.host().game_time()
    }

    /// `CALifeMonsterDetailPathManager::target` and `update`: moves an offline
    /// creature or squad along the game graph to the task (with none, it stays),
    /// through the vertices its terrain masks allow, at its going speed (the
    /// current level's on the actor's level) in real time.
    pub fn move_offline(
        &self,
        core: &Core,
        object: &ServerRef,
        task: Option<&SmartTerrainTask>,
        going_speed: f32,
        level_going_speed: f32,
    ) {
        let Some(task) = task else { return };
        // A task's place is asked of the graphs before they are held here.
        let task_position = if task.patrol.is_empty() {
            core.vertex_position(task.game_vertex_id, task.level_vertex_id)
        } else {
            task.task_position
        };
        let now = self.game_time(core);
        let current_level = self.level_id(core, &core.level_name());
        let mut graphs = core.graphs().borrow_mut();
        let Some(graph) = graphs.game() else { return };
        let mut o = object.borrow_mut();
        if !graph.valid_vertex_id(u32::from(task.game_vertex_id))
            || !graph.valid_vertex_id(u32::from(o.game_vertex_id))
        {
            return; // ePathTypeNoPath
        }
        // `target`.
        o.movement.target_game_vertex = task.game_vertex_id;
        o.movement.target_level_vertex = task.level_vertex_id;
        o.movement.target_position = task_position;
        // `update`: the game time gone by since the last one (none the first time).
        if now <= o.movement.last_update {
            return;
        }
        let delta = now - o.movement.last_update;
        let first = o.movement.last_update == 0;
        o.movement.last_update = now;
        if first {
            return;
        }
        // `completed`.
        if o.movement.target_game_vertex == o.game_vertex_id
            && o.movement.target_level_vertex == o.level_vertex_id
        {
            return;
        }
        // `actual`, or else `actualize`: the path through the vertices its masks allow.
        if o.movement.path.first() != Some(&o.movement.target_game_vertex) {
            o.movement.path.clear();
            let terrain = o.terrain.clone();
            let accessible = |vertex: u32| {
                let types = graph.vertices()[vertex as usize].vertex_types;
                terrain
                    .iter()
                    .any(|mask| (0..4).all(|i| mask[i] == 255 || mask[i] == types[i]))
            };
            let found = graph.find_path_through(
                u32::from(o.game_vertex_id),
                u32::from(o.movement.target_game_vertex),
                Some(&accessible),
            );
            if found.is_empty() {
                return;
            }
            o.movement.path = found.iter().rev().map(|vertex| *vertex as u16).collect();
            if o.movement.path.len() > 1 {
                o.movement.walked = 0.0;
            }
        }
        // `follow_path`.
        if o.movement.path.last() != Some(&o.game_vertex_id) {
            o.movement.path.clear(); // make_inactual: it was moved
            return;
        }
        if o.movement.path.len() == 1 {
            o.movement.walked = 0.0;
            o.level_vertex_id = o.movement.target_level_vertex;
            o.position = o.movement.target_position;
            return;
        }
        let level_of = |vertex: u16| {
            if u32::from(vertex) < graph.vertex_count() {
                i32::from(graph.vertices()[vertex as usize].level_id)
            } else {
                0xFF
            }
        };
        let mut seconds = delta as f32 / 1000.0;
        while o.movement.path.len() > 1 {
            let speed = (if level_of(o.game_vertex_id) == current_level {
                level_going_speed
            } else {
                going_speed
            })
            .max(0.01);
            let mut far = seconds / self.time_factor * speed;
            let next = o.movement.path[o.movement.path.len() - 2];
            let between = graph.edge_distance(u32::from(o.game_vertex_id), u32::from(next));
            if between < 0.0 {
                o.movement.path.clear();
                return;
            }
            if between > far + o.movement.walked {
                o.movement.walked += far;
                return;
            }
            far += o.movement.walked - between;
            seconds = far * self.time_factor / speed;
            o.movement.walked = 0.0;
            o.movement.path.pop();
            // `CALifeGraphRegistry::change`: at the next vertex, on its level point.
            let v = &graph.vertices()[next as usize];
            o.game_vertex_id = next;
            o.position = Fvector::new(v.level_point[0], v.level_point[1], v.level_point[2]);
            o.level_vertex_id = v.level_vertex_id;
        }
    }

    /// `CSE_ALifeMonsterAbstract::update` (`CALifeMonsterBrain::update`): its smart
    /// terrain's task, or else nowhere (`default_behaviour`).
    pub fn monster_update(&self, core: &Core, monster: &ServerRef) -> Result<(), String> {
        if !core.virtual_bool(monster, "interactive")? || !monster.borrow().in_simulator {
            return Ok(());
        }
        let (smart_id, travel_speed, level_travel_speed) = {
            let m = monster.borrow();
            (m.smart_terrain_id, m.travel_speed, m.level_travel_speed)
        };
        let mut task = None;
        if smart_id != 0xFFFF
            && let Some(smart) = self.object(smart_id)
        {
            task = core.virtual_task(&smart, "task", &[Arg::Object(Some(monster))])?;
        }
        self.move_offline(
            core,
            monster,
            task.as_ref(),
            travel_speed,
            level_travel_speed,
        );
        Ok(())
    }

    /// `CSE_ALifeOnlineOfflineGroup::update`.
    pub fn group_update(&self, core: &Core, group: &ServerRef) -> Result<(), String> {
        let (in_simulator, online, members) = {
            let g = group.borrow();
            (g.in_simulator, g.online, g.members.clone())
        };
        if !in_simulator {
            return Ok(());
        }
        let place = |from: &ServerRef, to: &ServerRef| {
            if Rc::ptr_eq(from, to) {
                return;
            }
            let from = from.borrow();
            let mut to = to.borrow_mut();
            to.position = from.position;
            to.level_vertex_id = from.level_vertex_id;
            to.game_vertex_id = from.game_vertex_id;
        };
        // Online, the squad is where its commander is.
        if online && let Some(commander) = members.first().and_then(|first| self.object(*first)) {
            place(&commander, group);
        }
        if online || members.is_empty() {
            return Ok(()); // bfActive
        }
        let task = core.virtual_task(group, "get_current_task", &[])?;
        let (going_speed, level_going_speed) = {
            let g = group.borrow();
            (g.going_speed, g.level_going_speed)
        };
        self.move_offline(core, group, task.as_ref(), going_speed, level_going_speed);
        for id in members {
            if let Some(member) = self.object(id) {
                place(group, &member);
            }
        }
        Ok(())
    }

    // ---- Info portions ----

    /// Returns whether an object knows an info portion. The actor's say what has
    /// happened in the game.
    pub fn has_info(&self, id: u16, info: &str) -> bool {
        self.info_sets
            .borrow()
            .get(&id)
            .is_some_and(|set| set.contains(info))
    }

    pub fn give_info(&self, id: u16, info: &str) {
        let inserted = self
            .info_sets
            .borrow_mut()
            .entry(id)
            .or_default()
            .insert(info.to_string());
        if inserted {
            self.infos
                .borrow_mut()
                .entry(id)
                .or_default()
                .push(info.to_string());
        }
    }

    pub fn disable_info(&self, id: u16, info: &str) {
        if self
            .info_sets
            .borrow_mut()
            .get_mut(&id)
            .is_some_and(|set| set.remove(info))
            && let Some(infos) = self.infos.borrow_mut().get_mut(&id)
        {
            infos.retain(|i| i != info);
        }
    }

    /// Returns the ones it knows, in the order it came to know them.
    pub fn known_infos(&self, id: u16) -> Option<Vec<String>> {
        self.infos.borrow().get(&id).cloned()
    }

    // ---- Characters and relations ----

    /// Returns the specific characters, read when first needed.
    pub fn characters(&self, core: &Core) -> Rc<CharacterLibrary> {
        if let Some(have) = self.characters.borrow().clone() {
            return have;
        }
        let mut library = CharacterLibrary::default();
        let read = |file: &str| {
            core.host()
                .read_file(&format!(
                    "{}/{}",
                    core.config_dir(),
                    file.replace('\\', "/")
                ))
                .map(|bytes| from_game_bytes(&bytes))
        };
        library.load(&core.system_ini().borrow(), &read);
        let library = Rc::new(library);
        *self.characters.borrow_mut() = Some(library.clone());
        library
    }

    /// Gives the communities and their relations to `f`, read when first needed.
    pub fn with_communities<R>(&self, core: &Core, f: impl FnOnce(&mut Communities) -> R) -> R {
        if self.communities.try_borrow().is_ok_and(|c| c.is_none()) {
            let mut table = Communities::default();
            let system = core.system_ini();
            let system = system.borrow();
            table.load(&system);
            let limits = |line: &str, cell: &Cell<[i32; 2]>| {
                if let Some(v) = system.read_string("action_points", line) {
                    cell.set([atoi(&get_item(v, 0, ',')), atoi(&get_item(v, 1, ','))]);
                }
            };
            limits("personal_goodwill_limits", &self.personal_limits);
            limits("community_goodwill_limits", &self.community_limits);
            drop(system);
            if let Ok(mut slot) = self.communities.try_borrow_mut() {
                slot.get_or_insert(table);
            }
        }
        if let Ok(mut communities) = self.communities.try_borrow_mut()
            && let Some(table) = communities.as_mut()
        {
            return f(table);
        }
        let mut fallback = Communities::default();
        fallback.load(&core.system_ini().borrow());
        f(&mut fallback)
    }

    /// `CSE_ALifeTraderAbstract::specific_character`: a trader without one gets its
    /// profile's, and with it its model, community, rank, reputation, icon and
    /// name.
    pub fn resolve_specific_character(&self, core: &Core, object: &ServerRef) {
        let profile = {
            let o = object.borrow();
            if !o.trader.specific_character.is_empty() {
                return;
            }
            o.trader.character_profile.clone()
        };
        let library = self.characters(core);
        let taken = |c: &str| self.taken_characters.borrow().contains_key(c);
        let random = |n: i32| self.random_below(n);
        let id = library.pick(&profile, Some(&taken), Some(&random));
        let Some(c) = (if id.is_empty() {
            None
        } else {
            library.find(&id)
        }) else {
            return;
        };
        // `CSE_ALifeTraderAbstract::set_specific_character`.
        *self
            .taken_characters
            .borrow_mut()
            .entry(id.clone())
            .or_insert(0) += 1;
        let community = self.with_communities(core, |table| table.index(&c.community));
        let mut name = c.name.clone();
        // `GENERATE_NAME_<set>`: a first and a last name of the set's, picked at random
        // from the string table's `name_<set>_<n>` and `lname_<set>_<n>`. system.ltx's
        // [stalker_names_<set>] says how many there are.
        const GENERATE: &str = "GENERATE_NAME_";
        if let Some(at) = c.name.find(GENERATE) {
            let subset = &c.name[at + GENERATE.len()..];
            let section = format!("stalker_names_{subset}");
            let counts = {
                let system = core.system_ini();
                let system = system.borrow();
                system
                    .read_string(&section, "name_cnt")
                    .map(atoi)
                    .zip(system.read_string(&section, "last_name_cnt").map(atoi))
            };
            if let Some((names, last_names)) = counts {
                let first = format!("name_{subset}_{}", self.random_below(names));
                let last = format!("lname_{subset}_{}", self.random_below(last_names));
                let ui = core.ui_context();
                let strings = &ui.borrow().strings;
                name = format!("{} {}", strings.translate(&first), strings.translate(&last));
            }
        }
        let mut o = object.borrow_mut();
        o.trader.specific_character = id;
        if o.kind.is(Kind::DynamicVisual) && !c.visual.is_empty() {
            o.visual_name = c.visual.clone();
        }
        if o.trader.community_index == -1 {
            o.trader.community_index = community;
            if o.kind.is(Kind::Creature) {
                o.team = community.max(0) as u8;
            }
        }
        if o.trader.rank == NO_RANK {
            o.trader.rank = c.rank;
        }
        if o.trader.reputation == NO_REPUTATION {
            o.trader.reputation = c.reputation;
        }
        o.trader.character_icon = c.icon.clone();
        o.trader.character_name = name;
    }

    /// `RELATION_REGISTRY`: returns personal goodwill, from `from` to `to`.
    pub fn goodwill(&self, from: u16, to: u16) -> i32 {
        self.personal_goodwill
            .borrow()
            .get(&(from, to))
            .copied()
            .unwrap_or(0)
    }

    pub fn set_goodwill(&self, core: &Core, from: u16, to: u16, goodwill: i32) {
        self.with_communities(core, |_| ());
        let [low, high] = self.personal_limits.get();
        self.personal_goodwill
            .borrow_mut()
            .insert((from, to), clamp(goodwill, low, high));
    }

    /// `RELATION_REGISTRY::ClearRelations`: forgets this one's personal goodwill
    /// toward everyone.
    pub fn clear_relations(&self, from: u16) {
        self.personal_goodwill
            .borrow_mut()
            .retain(|(f, _), _| *f != from);
    }

    /// Returns a community's goodwill toward someone.
    pub fn community_goodwill(&self, community: i32, to: u16) -> i32 {
        self.community_goodwill
            .borrow()
            .get(&(community, to))
            .copied()
            .unwrap_or(0)
    }

    pub fn set_community_goodwill(&self, core: &Core, community: i32, to: u16, goodwill: i32) {
        self.with_communities(core, |_| ());
        let [low, high] = self.community_limits.get();
        self.community_goodwill
            .borrow_mut()
            .insert((community, to), clamp(goodwill, low, high));
    }

    pub fn community_of(&self, id: u16) -> i32 {
        self.object(id).map_or(-1, |object| {
            let o = object.borrow();
            if o.kind.is_trader() {
                o.trader.community_index
            } else {
                -1
            }
        })
    }

    /// `g_get_general_goodwill_between`: personal goodwill, plus the community's
    /// toward the other, plus community to community.
    pub fn general_goodwill(&self, core: &Core, from: u16, to: u16) -> i32 {
        let (from_community, to_community) = (self.community_of(from), self.community_of(to));
        if from_community == -1
            && !self
                .object(from)
                .is_some_and(|object| object.borrow().kind.is_trader())
        {
            return 0;
        }
        self.goodwill(from, to)
            + self.community_goodwill(from_community, to)
            + self.with_communities(core, |table| table.relation(from_community, to_community))
    }

    pub fn script_version(&self) -> u16 {
        self.script_version.get()
    }

    pub fn set_script_version(&self, version: u16) {
        self.script_version.set(version);
    }

    pub fn random_state(&self) -> u32 {
        self.random_state.get()
    }

    pub fn set_random_state(&self, state: u32) {
        self.random_state.set(state);
    }

    /// Captures all saveable server entities with their `STATE_Write`,
    /// `UPDATE_Write`, and client `object_binder:save` packets.
    pub fn capture_objects(&self, core: &Core) -> Vec<SavedServerObject> {
        let level_name = core.level_name();
        for (&id, gobj) in core.objects.borrow().iter() {
            let Some(sobj) = self.object(id) else {
                continue;
            };
            let pos = gobj.borrow().desc.position;
            sobj.borrow_mut().position = Fvector::new(pos[0], pos[1], pos[2]);
            if id == 0 && !level_name.is_empty() {
                let mut graphs = core.graphs().borrow_mut();
                let (lvid, gvid) = match graphs.level_and_cross(&level_name) {
                    (Some(graph), cross) => {
                        let lv = graph.vertex_near(&pos);
                        let gv = cross
                            .filter(|_| graph.valid_vertex_id(lv))
                            .map(|c| c.vertex(lv).game_vertex)
                            .filter(|&gv| gv != INVALID_GAME_VERTEX);
                        (graph.valid_vertex_id(lv).then_some(lv), gv)
                    }
                    _ => (None, None),
                };
                let mut o = sobj.borrow_mut();
                if let Some(lv) = lvid {
                    o.level_vertex_id = lv;
                }
                if let Some(gv) = gvid {
                    o.game_vertex_id = gv;
                }
            }
        }

        let mut out = Vec::new();
        for id in self.ids() {
            let Some(object) = self.object(id) else {
                continue;
            };
            let (can_save, kind) = {
                let o = object.borrow();
                (o.can_save(o.kind), o.kind)
            };
            if !can_save {
                continue;
            }
            object.borrow_mut().version = SPAWN_VERSION;
            let state_pkt = ScriptPacket(Rc::new(RefCell::new(NetPacket::default())));
            if let Err(error) =
                core.virtual_nothing(&object, "STATE_Write", &[Arg::Packet(&state_pkt)])
            {
                core.log(
                    LogLevel::Error,
                    &format!(
                        "alife save STATE_Write {}: {error}",
                        object.borrow().name_replace
                    ),
                );
            }
            let mut update_pkt = NetPacket::default();
            object.borrow().update_write(kind, &mut update_pkt);
            let script_data = match core.find_object(id) {
                Some(gobj) => core.binder_save_bytes(&gobj),
                None => object.borrow().script_data.clone(),
            };
            let o = object.borrow();
            out.push(SavedServerObject {
                id: o.id,
                parent_id: o.parent_id,
                phantom_id: o.phantom_id,
                script_version: o.script_version,
                spawn_id: o.spawn_id,
                respawn_time: o.respawn_time,
                spawn_flags: o.spawn_flags,
                rp: o.rp,
                position: o.position,
                angle: o.angle,
                torso: o.torso,
                section_name: o.section_name.clone(),
                name_replace: o.name_replace.clone(),
                client_data: o.client_data.clone(),
                state: state_pkt.0.borrow().data.clone(),
                update: update_pkt.data,
                script_data,
            });
        }
        out
    }

    /// Reconstructs all saved server entities into this simulator without
    /// spawning new-game supplies or triggering `fill_start_position`.
    pub fn load_objects(&self, core: &Core, saved: &[SavedServerObject]) -> Result<(), String> {
        self.used_ids.borrow_mut()[0] = true;
        self.can_register.set(false);

        let mut created: Vec<(&SavedServerObject, ServerRef)> = Vec::with_capacity(saved.len());
        for entry in saved {
            let Some((script, object)) = self.create_entity(core, &entry.section_name) else {
                continue;
            };
            {
                let mut o = object.borrow_mut();
                o.id = entry.id;
                o.section_name = entry.section_name.clone();
                o.name_replace = entry.name_replace.clone();
                o.rp = entry.rp;
                o.position = entry.position;
                o.angle = entry.angle;
                o.torso = entry.torso;
                o.respawn_time = entry.respawn_time;
                o.parent_id = entry.parent_id;
                o.phantom_id = entry.phantom_id;
                o.spawn_flags = entry.spawn_flags;
                o.version = SPAWN_VERSION;
                o.script_version = entry.script_version;
                o.client_data = entry.client_data.clone();
                o.spawn_id = entry.spawn_id;
                o.script_data = entry.script_data.clone();
            }
            self.adopt(core, script, &object);
            created.push((entry, object));
        }

        let phase_of = |kind: Kind| -> u8 {
            if kind.is(Kind::SmartCover) {
                0
            } else if kind.is(Kind::SmartZone) {
                1
            } else if !kind.is(Kind::Group) {
                2
            } else {
                3
            }
        };

        for phase in 0..=3u8 {
            for (entry, object) in &created {
                let kind = object.borrow().kind;
                if phase_of(kind) != phase {
                    continue;
                }
                let state =
                    ScriptPacket(Rc::new(RefCell::new(NetPacket::new(entry.state.clone()))));
                let mut read = core.virtual_nothing(
                    object,
                    "STATE_Read",
                    &[
                        Arg::Packet(&state),
                        Arg::Number(f64::from((entry.state.len() + 2) as u16)),
                    ],
                );
                if read.is_ok() && !entry.update.is_empty() {
                    let mut update = NetPacket::new(entry.update.clone());
                    match object.try_borrow_mut() {
                        Ok(mut o) => {
                            let k = o.kind;
                            o.update_read(k, &mut update);
                        }
                        Err(_) => read = Err("the object is in use".to_string()),
                    }
                }
                {
                    let mut o = object.borrow_mut();
                    o.id = entry.id;
                    if !o.kind.is(Kind::Creature) {
                        o.torso = entry.torso;
                    }
                }
                if let Err(error) = read {
                    core.log(
                        LogLevel::Error,
                        &format!(
                            "alife load {} ({}): {error}",
                            entry.name_replace, entry.section_name
                        ),
                    );
                    continue;
                }
                if let Err(error) = self.register_object(core, object) {
                    core.log(
                        LogLevel::Error,
                        &format!("alife load registering {}: {error}", entry.name_replace),
                    );
                }
                let spawn_story = object.borrow().spawn_story_id;
                if spawn_story != 0xFFFF_FFFF && entry.spawn_id != 0xFFFF {
                    self.spawn_stories
                        .borrow_mut()
                        .insert(spawn_story, entry.spawn_id);
                }
            }
        }

        self.can_register.set(true);
        for phase in 0..=3u8 {
            for (_, object) in &created {
                if phase_of(object.borrow().kind) != phase {
                    continue;
                }
                if let Err(error) = core.virtual_nothing(object, "on_register", &[]) {
                    core.log(
                        LogLevel::Error,
                        &format!(
                            "The server object {}: {error}",
                            object.borrow().name_replace
                        ),
                    );
                }
            }
        }
        self.spawned.set(!created.is_empty());
        Ok(())
    }
}

/// `std::clamp`. The low limit wins when the limits cross, as it does there.
fn clamp(value: i32, low: i32, high: i32) -> i32 {
    if value < low {
        low
    } else if high < value {
        high
    } else {
        value
    }
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

fn hex_to_bytes(hex: &str) -> Vec<u8> {
    let nibble = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    let raw = hex.as_bytes();
    let mut out = Vec::with_capacity(raw.len() / 2);
    let mut i = 0;
    while i + 1 < raw.len() {
        if let (Some(hi), Some(lo)) = (nibble(raw[i]), nibble(raw[i + 1])) {
            out.push((hi << 4) | lo);
        }
        i += 2;
    }
    out
}

/// `object[name]` for a protected call.
unsafe extern "C-unwind" fn protected_index(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_gettable(l, 1);
        1
    }
}

impl Core {
    /// Tells what the simulator says of an object that came onto the level or left
    /// it: its level object to make or drop, and for the people and monsters, what
    /// the host shows.
    fn on_alife_switch(&self, simulator: &ALife, object: &ServerRef, online: bool) {
        let o = object.borrow();
        let creature = o.kind.is(Kind::Creature);
        let creature_or_trader = creature || o.kind.is(Kind::Trader);
        if o.id != 0 && !creature_or_trader && simulator.is_level_object(self, &o) {
            // A level object only, with nothing to show.
            self.pending_level_objects.borrow_mut().push((o.id, online));
            return;
        }
        if !creature_or_trader || o.id == 0 {
            return;
        }
        self.pending_level_objects.borrow_mut().push((o.id, online));
        let mut s = ALifeSwitch {
            id: o.id,
            online,
            name: o.name_replace.clone(),
            section: o.section_name.clone(),
            visual: o.visual_name.clone(),
            position: [o.position.x, o.position.y, o.position.z],
            heading: if creature { o.torso.x } else { o.angle.y },
            alive: !creature || o.health > 0.0,
            health: if creature { o.health } else { 1.0 },
            stalker: o.kind.is_trader(),
            squad: 0xFFFF,
            squad_index: 0,
        };
        if o.kind.is(Kind::Monster) && o.group_id != 0xFFFF {
            s.squad = o.group_id;
            if let Some(group) = simulator.object(o.group_id) {
                let group = group.borrow();
                if group.kind.is(Kind::Group) {
                    s.squad_index = group
                        .members
                        .iter()
                        .position(|member| *member == o.id)
                        .unwrap_or(0) as i32;
                }
            }
        }
        self.alife_switches.borrow_mut().push(s);
    }

    /// `CALifeSimulator`: the simulator exists before the scripts'
    /// `start_game_callback`, then a new game's objects come in from all.spawn (or,
    /// without one, the actor on its own). The error is the callback's, and the
    /// game is started all the same.
    pub fn start_game(&self) -> Result<(), String> {
        if let Some(old) = self.alife.borrow_mut().take() {
            old.forget(self);
        }
        *self.all_spawn.borrow_mut() = None;
        self.map_spots.borrow_mut().clear();
        self.actor_statistics.borrow_mut().clear();
        self.ranking.borrow_mut().clear();
        self.unlocked_articles.borrow_mut().clear();
        let simulator = Rc::new(ALife::new(self));
        *self.alife.borrow_mut() = Some(simulator.clone());

        let callback = self
            .open_config("alife.ltx")
            .read_string("alife", "start_game_callback")
            .map_or_else(|| "_G.start_game_callback".to_string(), str::to_string);
        let called = self.call_function(&callback);

        if let Some(bytes) = self
            .host()
            .read_file(&format!("{}/spawns/all.spawn", self.data_dir()))
        {
            let mut spawn = AllSpawn::default();
            if spawn.read(&bytes) {
                let spawn = Rc::new(spawn);
                *self.all_spawn.borrow_mut() = Some(spawn.clone());
                if let Err(error) = simulator.new_game(self, &spawn) {
                    self.log(LogLevel::Warning, &format!("all.spawn: {error}"));
                }
            }
        }
        if simulator.actor().is_none()
            && let Some(actor) = simulator.create(self, "actor", 0, "actor")
        {
            simulator.register(self, &actor);
        }
        self.alife_switches.borrow_mut().clear();
        self.pending_level_objects.borrow_mut().clear();
        called
    }

    /// Serializes the complete script engine and A-Life state for `SavedGame` v2.
    pub fn save_engine_json(&self) -> String {
        use noolith_data::json::json_escape;
        use noolith_data::text::format_g;

        let Some(alife) = self.alife() else {
            return String::new();
        };
        let actor_servers = self.actor_item_server_ids();
        let objects = alife.capture_objects(self);

        let mut o = String::from("{\n");
        o += &format!("    \"scriptVersion\": {},\n", alife.script_version());
        o += &format!(
            "    \"switchDistance\": {},\n",
            format_g(f64::from(alife.switch_distance()), 9)
        );
        o += &format!("    \"randomState\": {},\n", alife.random_state());
        o += &format!("    \"torchOn\": {},\n", self.host().torch_enabled());
        o += &format!(
            "    \"nightVision\": {},\n",
            self.post_effectors
                .try_borrow()
                .is_ok_and(|post| post.night_vision)
        );
        o += &format!(
            "    \"soundVolume\": {},\n",
            format_g(f64::from(self.host().sound_volume()), 9)
        );
        o += &format!(
            "    \"timeFactor\": {},\n",
            format_g(f64::from(self.host().time_factor()), 9)
        );

        o += "    \"actorItemServers\": [";
        for (i, id) in actor_servers.iter().enumerate() {
            if i != 0 {
                o += ", ";
            }
            o += &id.to_string();
        }
        o += "],\n";

        o += "    \"infos\": [";
        for (i, (holder, list)) in alife.infos.borrow().iter().enumerate() {
            if i != 0 {
                o += ", ";
            }
            o += &format!("{{\"id\": {holder}, \"items\": [");
            for (j, info) in list.iter().enumerate() {
                if j != 0 {
                    o += ", ";
                }
                o += &format!("\"{}\"", json_escape(info));
            }
            o += "]}";
        }
        o += "],\n";

        o += "    \"personalGoodwill\": [";
        for (i, ((from, to), val)) in alife.personal_goodwill.borrow().iter().enumerate() {
            if i != 0 {
                o += ", ";
            }
            o += &format!("[{from}, {to}, {val}]");
        }
        o += "],\n";

        o += "    \"communityGoodwill\": [";
        for (i, ((comm, to), val)) in alife.community_goodwill.borrow().iter().enumerate() {
            if i != 0 {
                o += ", ";
            }
            o += &format!("[{comm}, {to}, {val}]");
        }
        o += "],\n";

        o += &format!("    \"tasks\": {},\n", self.tasks().to_json());
        o += &format!("    \"news\": {},\n", self.news().borrow().to_json());

        o += "    \"mapSpots\": [";
        let mut first_spot = true;
        for (id, kinds) in self.map_spots.borrow().iter() {
            for (kind, spot) in kinds {
                if !spot.serializable || spot.count == 0 {
                    continue;
                }
                if !first_spot {
                    o += ", ";
                }
                first_spot = false;
                o += &format!(
                    "{{\"id\": {id}, \"kind\": \"{}\", \"hint\": \"{}\", \"count\": {}}}",
                    json_escape(kind),
                    json_escape(&spot.hint),
                    spot.count
                );
            }
        }
        o += "],\n";

        o += "    \"statistics\": [";
        for (i, (sec, details)) in self.actor_statistics.borrow().iter().enumerate() {
            if i != 0 {
                o += ", ";
            }
            o += &format!("{{\"section\": \"{}\", \"details\": [", json_escape(sec));
            for (j, (det, (cnt, pts))) in details.iter().enumerate() {
                if j != 0 {
                    o += ", ";
                }
                o += &format!(
                    "{{\"key\": \"{}\", \"count\": {cnt}, \"points\": {pts}}}",
                    json_escape(det)
                );
            }
            o += "]}";
        }
        o += "],\n";

        o += "    \"ranking\": [";
        for (i, id) in self.ranking.borrow().iter().enumerate() {
            if i != 0 {
                o += ", ";
            }
            o += &id.to_string();
        }
        o += "],\n";

        o += "    \"articles\": [";
        for (i, id) in self.unlocked_articles.borrow().iter().enumerate() {
            if i != 0 {
                o += ", ";
            }
            o += &format!("\"{}\"", json_escape(id));
        }
        o += "],\n";

        o += "    \"objects\": [\n";
        for (i, obj) in objects.iter().enumerate() {
            let comma = if i + 1 < objects.len() { "," } else { "" };
            o += &format!(
                "      {{\"id\": {}, \"parent\": {}, \"phantom\": {}, \"sv\": {}, \"spawnId\": {}, \"respawn\": {}, \"sflags\": {}, \"rp\": {}, \"pos\": [{}, {}, {}], \"ang\": [{}, {}, {}], \"torso\": [{}, {}, {}], \"sec\": \"{}\", \"name\": \"{}\", \"client\": \"{}\", \"state\": \"{}\", \"update\": \"{}\", \"script\": \"{}\"}}{}\n",
                obj.id,
                obj.parent_id,
                obj.phantom_id,
                obj.script_version,
                obj.spawn_id,
                obj.respawn_time,
                obj.spawn_flags,
                obj.rp,
                format_g(f64::from(obj.position.x), 9),
                format_g(f64::from(obj.position.y), 9),
                format_g(f64::from(obj.position.z), 9),
                format_g(f64::from(obj.angle.x), 9),
                format_g(f64::from(obj.angle.y), 9),
                format_g(f64::from(obj.angle.z), 9),
                format_g(f64::from(obj.torso.x), 9),
                format_g(f64::from(obj.torso.y), 9),
                format_g(f64::from(obj.torso.z), 9),
                json_escape(&obj.section_name),
                json_escape(&obj.name_replace),
                bytes_to_hex(&obj.client_data),
                bytes_to_hex(&obj.state),
                bytes_to_hex(&obj.update),
                bytes_to_hex(&obj.script_data),
                comma
            );
        }
        o += "    ]\n  }";
        o
    }

    /// Starts the simulator and restores all saved server objects, tasks, news,
    /// info portions, goodwill, map spots, and binder packets from `SavedGame` v2.
    pub fn load_saved_game(&self, engine_json: &str) -> Result<(), String> {
        use noolith_data::cpp::{f64_to_i32, f64_to_u32};
        use noolith_data::json::{Json, parse_json};

        let root = parse_json(engine_json)
            .filter(|v| v.is_object())
            .ok_or_else(|| "invalid engine save JSON".to_string())?;

        self.destroy_all_objects();
        if let Some(old) = self.alife.borrow_mut().take() {
            old.forget(self);
        }
        *self.all_spawn.borrow_mut() = None;
        self.map_spots.borrow_mut().clear();
        self.actor_statistics.borrow_mut().clear();
        self.ranking.borrow_mut().clear();
        self.unlocked_articles.borrow_mut().clear();
        *self.actor_items.borrow_mut() = Default::default();

        let simulator = Rc::new(ALife::new(self));
        simulator.set_script_version(f64_to_i32(root.number_or("scriptVersion", 12.0)) as u16);
        simulator.set_switch_distance(
            root.number_or("switchDistance", f64::from(simulator.switch_distance())) as f32,
        );
        simulator.set_random_state(f64_to_u32(
            root.number_or("randomState", f64::from(simulator.random_state())),
        ));
        *self.alife.borrow_mut() = Some(simulator.clone());

        if let Some(bytes) = self
            .host()
            .read_file(&format!("{}/spawns/all.spawn", self.data_dir()))
        {
            let mut spawn = AllSpawn::default();
            if spawn.read(&bytes) {
                let patrols: PatrolPoints = spawn
                    .patrols()
                    .iter()
                    .map(|(name, path)| {
                        (
                            name.clone(),
                            path.points
                                .iter()
                                .map(|p| (p.game_vertex, p.level_vertex, p.position))
                                .collect(),
                        )
                    })
                    .collect();
                self.server_config.borrow_mut().patrols = Some(Rc::new(patrols));
                *self.all_spawn.borrow_mut() = Some(Rc::new(spawn));
            }
        }

        if let Some(Json::Array(infos)) = root.find("infos").map(|v| &v.value) {
            let mut map = simulator.infos.borrow_mut();
            let mut sets = simulator.info_sets.borrow_mut();
            for entry in infos {
                let holder = f64_to_i32(entry.number_or("id", 0.0)) as u16;
                if let Some(Json::Array(items)) = entry.find("items").map(|v| &v.value) {
                    let list: Vec<String> = items.iter().map(|v| v.text().to_string()).collect();
                    sets.insert(holder, list.iter().cloned().collect());
                    map.insert(holder, list);
                }
            }
        }
        if let Some(Json::Array(pgw)) = root.find("personalGoodwill").map(|v| &v.value) {
            let mut map = simulator.personal_goodwill.borrow_mut();
            for pair in pgw {
                let vals = pair.array();
                if vals.len() == 3
                    && let (Json::Number(a), Json::Number(b), Json::Number(v)) =
                        (&vals[0].value, &vals[1].value, &vals[2].value)
                {
                    map.insert(
                        (f64_to_i32(*a) as u16, f64_to_i32(*b) as u16),
                        f64_to_i32(*v),
                    );
                }
            }
        }
        if let Some(Json::Array(cgw)) = root.find("communityGoodwill").map(|v| &v.value) {
            let mut map = simulator.community_goodwill.borrow_mut();
            for pair in cgw {
                let vals = pair.array();
                if vals.len() == 3
                    && let (Json::Number(a), Json::Number(b), Json::Number(v)) =
                        (&vals[0].value, &vals[1].value, &vals[2].value)
                {
                    map.insert((f64_to_i32(*a), f64_to_i32(*b) as u16), f64_to_i32(*v));
                }
            }
        }

        if let Some(tasks_val) = root.find("tasks").filter(|v| v.is_object())
            && let Some(sub) = engine_json.get(tasks_val.span.clone())
        {
            let _ = self.tasks().from_json(sub);
        }
        if let Some(news_val) = root.find("news").filter(|v| v.is_object())
            && let Some(sub) = engine_json.get(news_val.span.clone())
        {
            let _ = self.news().borrow_mut().from_json(sub);
        }
        if let Some(Json::Array(spots)) = root.find("mapSpots").map(|v| &v.value) {
            let mut map = self.map_spots.borrow_mut();
            for item in spots {
                let id = f64_to_i32(item.number_or("id", 0.0)) as u16;
                let kind = item.string_or("kind", "");
                let count = f64_to_i32(item.number_or("count", 1.0)) as u16;
                if !kind.is_empty() && count > 0 {
                    map.entry(id).or_default().insert(
                        kind,
                        crate::exports_level::MapSpot {
                            hint: item.string_or("hint", ""),
                            count,
                            serializable: true,
                        },
                    );
                }
            }
        }
        if let Some(Json::Array(stats)) = root.find("statistics").map(|v| &v.value) {
            let mut map = self.actor_statistics.borrow_mut();
            for sec_item in stats {
                let sec = sec_item.string_or("section", "");
                let mut inner = BTreeMap::new();
                if let Some(Json::Array(details)) = sec_item.find("details").map(|v| &v.value) {
                    for det in details {
                        inner.insert(
                            det.string_or("key", ""),
                            (
                                f64_to_i32(det.number_or("count", 0.0)),
                                f64_to_i32(det.number_or("points", 0.0)),
                            ),
                        );
                    }
                }
                if !sec.is_empty() {
                    map.insert(sec, inner);
                }
            }
        }
        if let Some(Json::Array(ranks)) = root.find("ranking").map(|v| &v.value) {
            let mut set = self.ranking.borrow_mut();
            for item in ranks {
                if let Json::Number(n) = item.value {
                    set.insert(f64_to_i32(n) as u16);
                }
            }
        }
        if let Some(Json::Array(arts)) = root.find("articles").map(|v| &v.value) {
            let mut list = self.unlocked_articles.borrow_mut();
            for item in arts {
                let id = item.text();
                if !id.is_empty() && !list.iter().any(|x| x == id) {
                    list.push(id.to_string());
                }
            }
        }
        self.host()
            .set_torch_enabled(root.bool_or("torchOn", false));
        if let Ok(mut post) = self.post_effectors.try_borrow_mut() {
            post.night_vision = root.bool_or("nightVision", false);
        }
        self.host()
            .set_sound_volume(root.number_or("soundVolume", 1.0) as f32);
        self.host()
            .set_time_factor(root.number_or("timeFactor", 10.0) as f32);

        let callback = self
            .open_config("alife.ltx")
            .read_string("alife", "start_game_callback")
            .map_or_else(|| "_G.start_game_callback".to_string(), str::to_string);
        let called = self.call_function(&callback);

        let read_vec3 = |node: &noolith_data::json::JsonValue, key: &str| -> Fvector {
            if let Some(Json::Array(vals)) = node.find(key).map(|v| &v.value)
                && vals.len() == 3
                && let (Json::Number(x), Json::Number(y), Json::Number(z)) =
                    (&vals[0].value, &vals[1].value, &vals[2].value)
            {
                return Fvector::new(*x as f32, *y as f32, *z as f32);
            }
            Fvector::default()
        };

        let mut saved_objects = Vec::new();
        if let Some(Json::Array(arr)) = root.find("objects").map(|v| &v.value) {
            saved_objects.reserve(arr.len());
            for item in arr {
                saved_objects.push(SavedServerObject {
                    id: f64_to_i32(item.number_or("id", 65535.0)) as u16,
                    parent_id: f64_to_i32(item.number_or("parent", 65535.0)) as u16,
                    phantom_id: f64_to_i32(item.number_or("phantom", 65535.0)) as u16,
                    script_version: f64_to_i32(item.number_or("sv", 12.0)) as u16,
                    spawn_id: f64_to_i32(item.number_or("spawnId", 65535.0)) as u16,
                    respawn_time: f64_to_i32(item.number_or("respawn", 0.0)) as u16,
                    spawn_flags: f64_to_i32(item.number_or("sflags", 0.0)) as u16,
                    rp: f64_to_i32(item.number_or("rp", 254.0)) as u8,
                    position: read_vec3(item, "pos"),
                    angle: read_vec3(item, "ang"),
                    torso: read_vec3(item, "torso"),
                    section_name: item.string_or("sec", ""),
                    name_replace: item.string_or("name", ""),
                    client_data: hex_to_bytes(&item.string_or("client", "")),
                    state: hex_to_bytes(&item.string_or("state", "")),
                    update: hex_to_bytes(&item.string_or("update", "")),
                    script_data: hex_to_bytes(&item.string_or("script", "")),
                });
            }
        }
        simulator.load_objects(self, &saved_objects)?;

        let mut actor_servers = Vec::new();
        if let Some(Json::Array(arr)) = root.find("actorItemServers").map(|v| &v.value) {
            for item in arr {
                if let Json::Number(n) = item.value {
                    actor_servers.push(f64_to_i32(n) as u16);
                }
            }
        }
        self.pair_loaded_actor_inventory(&actor_servers);

        self.alife_switches.borrow_mut().clear();
        self.pending_level_objects.borrow_mut().clear();
        called
    }

    /// Re-pairs loaded `Actor` inventory items using the `actorItemServers`
    /// array inside `engine_json`.
    pub fn pair_loaded_actor_inventory_from_json(&self, engine_json: &str) {
        use noolith_data::cpp::f64_to_i32;
        use noolith_data::json::{Json, parse_json};

        let mut actor_servers = Vec::new();
        if let Some(root) = parse_json(engine_json).filter(|v| v.is_object())
            && let Some(Json::Array(arr)) = root.find("actorItemServers").map(|v| &v.value)
        {
            for item in arr {
                if let Json::Number(n) = item.value {
                    actor_servers.push(f64_to_i32(n) as u16);
                }
            }
        }
        self.pair_loaded_actor_inventory(&actor_servers);
    }

    /// Runs a frame of the simulator.
    pub fn update_alife(&self, delta_ms: u32) {
        if let Some(simulator) = self.alife() {
            simulator.update(self, delta_ms);
            self.sync_actor_inventory();
            self.update_level_objects(delta_ms);
            let accum = simulator.tasks_accum_ms.get().saturating_add(delta_ms);
            if accum >= 200 {
                simulator.tasks_accum_ms.set(0);
                self.update_tasks();
            } else {
                simulator.tasks_accum_ms.set(accum);
            }
            self.update_news();
        }
    }

    pub fn has_alife(&self) -> bool {
        self.alife().is_some_and(|simulator| simulator.has_spawn())
    }

    /// Returns the simulator in a line, for the log.
    pub fn describe_alife(&self) -> String {
        let Some(alife) = self.alife() else {
            return "no game started".to_string();
        };
        let (mut squads, mut creatures, mut online, mut smarts) = (0, 0, 0, 0);
        let objects: Vec<ServerRef> = alife
            .ids()
            .into_iter()
            .filter_map(|id| alife.object(id))
            .collect();
        for object in &objects {
            let o = object.borrow();
            if o.kind.is(Kind::Group) {
                squads += 1;
            } else if o.kind.is(Kind::SmartZone) {
                smarts += 1;
            } else if o.id != 0 && o.kind.is(Kind::Creature) {
                creatures += 1;
                online += usize::from(o.online);
            }
        }
        let actor = alife.actor();
        let level = actor.as_ref().map_or_else(String::new, |actor| {
            alife.level_name(
                self,
                alife.level_of_vertex(self, actor.borrow().game_vertex_id),
            )
        });
        let mut text = format!(
            "{} objects: {squads} squads, {creatures} people and monsters ({online} online), {smarts} smart terrains; the actor on {}",
            alife.object_count(),
            if level.is_empty() { "no level" } else { &level }
        );
        let Some(actor) = actor else { return text };
        // Where the actor is, and the nearest person or monster on its level, which
        // switching online goes by.
        let (actor_position, actor_vertex) = {
            let a = actor.borrow();
            (a.position, a.game_vertex_id)
        };
        text += &format!(
            " at ({:.1}, {:.1}, {:.1}), game vertex {}",
            actor_position.x, actor_position.y, actor_position.z, actor_vertex
        );
        let actor_level = alife.level_of_vertex(self, actor_vertex);
        let mut nearest: Option<(ServerRef, f32)> = None;
        let mut on_level = 0;
        for object in &objects {
            let o = object.borrow();
            if o.id == 0
                || !o.kind.is(Kind::Creature)
                || alife.level_of_vertex(self, o.game_vertex_id) != actor_level
            {
                continue;
            }
            on_level += 1;
            let far = distance(o.position, actor_position);
            if nearest
                .as_ref()
                .is_none_or(|(_, nearest_far)| far < *nearest_far)
            {
                nearest = Some((object.clone(), far));
            }
        }
        text += &format!("; {on_level} people and monsters on its level");
        if let Some((nearest, far)) = nearest {
            let can_switch_online = self
                .virtual_bool(&nearest, "can_switch_online")
                .unwrap_or(false);
            let n = nearest.borrow();
            text += &format!(
                ", the nearest {far:.0} m away (switch distance {:.0} m): {} at ({:.1}, {:.1}, {:.1}){}{}{}",
                alife.switch_distance(),
                n.name_replace,
                n.position.x,
                n.position.y,
                n.position.z,
                if n.online { " (online)" } else { "" },
                if can_switch_online {
                    ""
                } else {
                    " (can't switch online)"
                },
                if n.parent_id != 0xFFFF { " (held)" } else { "" }
            );
        }
        text
    }

    /// A person or monster died on the level. X-Ray always has a hit's initiator:
    /// the victim itself when nobody else hit it (bleeding, radiation, a fall). The
    /// scripts' death callbacks and `on_death` count on one.
    pub fn alife_died(&self, id: u16, killer: u16) {
        let killer = if killer == 0xFFFF { id } else { killer };
        self.level_object_died(id, killer);
        if let Some(simulator) = self.alife() {
            simulator.died(self, id, killer);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::engine::tests::engine;
    use crate::state::Value;

    /// A game of an actor, an item class and a squad class, with a script class
    /// over the item's.
    const SYSTEM: &str = "[actor]\nclass = O_ACTOR\n[bread]\nclass = II_FOOD\n[rifle]\nclass = WP_AK74\nammo_mag_size = 30\n[squad]\nclass = ON_OFF_G\n[dog]\nclass = SM_DOG_S\n[nothing]\n";
    const SCRIPTS: &str = "log = {}
        function start_game_callback() log[#log + 1] = 'callback ' .. type(alife()) end
        class 'se_dog' (cse_alife_monster_base)
        function se_dog:__init(section) super(section) end
        function se_dog:on_register() cse_alife_monster_base.on_register(self) log[#log + 1] = 'registered ' .. self:name() end
        function se_dog:on_unregister() cse_alife_monster_base.on_unregister(self) log[#log + 1] = 'unregistered ' .. self:name() end
        function se_dog:can_switch_online() return self.allowed == true end";

    fn game() -> crate::Engine {
        let (mut engine, log) = engine(&[
            ("configs/system.ltx", SYSTEM),
            (
                "configs/alife.ltx",
                "[alife]\nswitch_distance = 100\nobjects_per_update = 3\n",
            ),
            ("scripts/_g.script", SCRIPTS),
        ]);
        engine.start();
        assert_eq!(engine.start_game(), Ok(()), "{:?}", log.borrow());
        engine
    }

    fn run(engine: &mut crate::Engine, code: &str) -> Vec<Value> {
        engine.lua().run_str(code).unwrap()
    }

    #[test]
    fn a_game_without_a_spawn_has_its_actor() {
        let mut engine = game();
        let alife = engine.alife().unwrap();
        assert!(
            !alife.has_spawn() && alife.object_count() == 1 && alife.switch_distance() == 100.0
        );
        let actor = alife.actor().unwrap();
        assert_eq!(
            (
                actor.borrow().id,
                actor.borrow().name_replace.as_str(),
                actor.borrow().version
            ),
            (0, "actor", 128)
        );
        // The simulator was there for the scripts' callback, and the actor is the
        // scripts' too.
        assert_eq!(
            run(
                &mut engine,
                "return log[1], alife():actor():name(), rawequal(alife():actor(), alife():object(0)), alife():object(1)"
            ),
            vec![
                Value::Str("callback userdata".into()),
                Value::Str("actor".into()),
                Value::Bool(true),
                Value::Nil
            ]
        );
        assert_eq!(
            engine.describe_alife(),
            "1 objects: 0 squads, 0 people and monsters (0 online), 0 smart terrains; the actor on no level at (0.0, 0.0, 0.0), game vertex 65535; 0 people and monsters on its level"
        );
    }

    #[test]
    fn objects_are_created_and_released_with_what_they_carry() {
        let mut engine = game();
        let made = run(
            &mut engine,
            "local a = alife()
             local rifle = a:create('rifle', vector():set(1, 2, 3), 10, 20)
             local bread = a:create('bread', vector(), 0, 0, rifle.id)
             local ammo = a:create_ammo('bread', vector(), 0, 0, rifle.id, 7)
             return rifle.id, rifle:name(), rifle:get_ammo_elapsed(), bread.id, bread.parent_id, bread.position.x, bread.m_game_vertex_id, a:create('bread', vector(), 0, 0, 500), a:create('nothing', vector(), 0, 0), a:create('no_such_section', vector(), 0, 0)",
        );
        // The lowest free ids are used, a weapon comes loaded, and what is carried is
        // where its owner is.
        assert_eq!(
            made,
            vec![
                Value::Number(1.0),
                Value::Str("rifle0001".into()),
                Value::Number(30.0),
                Value::Number(2.0),
                Value::Number(1.0),
                Value::Number(1.0),
                Value::Number(20.0),
                Value::Nil,
                Value::Nil,
                Value::Nil
            ]
        );
        let alife = engine.alife().unwrap();
        assert_eq!(
            (
                alife.object_count(),
                alife.object(1).unwrap().borrow().children.clone()
            ),
            (4, vec![2, 3])
        );
        // Released with its children, and the ids are free again.
        assert_eq!(
            run(
                &mut engine,
                "local a = alife() a:release(a:object(1), true) return a:object(1), a:object(2), a:create('bread', vector(), 0, 0).id"
            ),
            vec![Value::Nil, Value::Nil, Value::Number(1.0)]
        );
        assert_eq!(alife.object_count(), 2);
    }

    #[test]
    fn the_engine_reaches_a_script_classes_own_functions() {
        let (mut engine, log) = engine(&[
            ("configs/system.ltx", SYSTEM),
            ("configs/alife.ltx", "[alife]\n"),
            (
                "configs/script.ltx",
                "[common]\nclass_registrators = registrator.register\n",
            ),
            ("scripts/_g.script", SCRIPTS),
            (
                "scripts/registrator.script",
                "function register(factory) factory:register('vector', '_G.se_dog', 'SM_DOG_S', 'dog_s') end",
            ),
        ]);
        engine.start();
        assert_eq!(engine.start_game(), Ok(()), "{:?}", log.borrow());
        let made = run(
            &mut engine,
            "local a = alife()
             local squad = a:create('squad', vector():set(5, 0, 5), 1, 2)
             local dog = a:create('dog', vector():set(9, 0, 9), 3, 4)
             squad:register_member(dog.id)
             local members = {}
             for member in squad:squad_members() do members[#members + 1] = member.id .. tostring(rawequal(member.object, dog)) end
             return dog.id, dog.group_id, squad:commander_id(), squad.position.x, table.concat(members), log[2], dog:clsid() == clsid.dog_s, dog:can_switch_online()",
        );
        assert_eq!(
            made,
            vec![
                Value::Number(2.0),
                Value::Number(1.0),
                Value::Number(2.0),
                Value::Number(9.0),
                Value::Str("2true".into()),
                Value::Str("registered dog0002".into()),
                Value::Bool(true),
                Value::Bool(false)
            ]
        );
        // A death is told to the object (the engine's own `on_death` under the script
        // class) and takes it out of its squad. Once it is released, the script's
        // `on_unregister` runs.
        engine.alife_died(2, 0xFFFF);
        let alife = engine.alife().unwrap();
        let dog = alife.object(2).unwrap();
        assert_eq!(
            (
                dog.borrow().health,
                dog.borrow().killer_id,
                dog.borrow().group_id,
                alife.object(1).unwrap().borrow().members.len()
            ),
            (-1.0, 2, 0xFFFF, 0)
        );
        assert_eq!(
            run(
                &mut engine,
                "alife():release(alife():object(2)) return log[#log], alife():object(2)"
            ),
            vec![Value::Str("unregistered dog0002".into()), Value::Nil]
        );
        // The scheduler and the switches run with nothing to do.
        engine.update_alife(33);
        assert!(
            log.borrow().iter().all(|line| !line.starts_with("Error")),
            "{:?}",
            log.borrow()
        );
    }

    #[test]
    fn infos_and_goodwill_are_kept() {
        let engine = game();
        let alife = engine.alife().unwrap();
        alife.give_info(0, "met_someone");
        alife.give_info(0, "met_someone");
        assert!(
            alife.has_info(0, "met_someone")
                && !alife.has_info(1, "met_someone")
                && alife.known_infos(0).unwrap().len() == 1
        );
        alife.disable_info(0, "met_someone");
        assert!(!alife.has_info(0, "met_someone"));
        alife.set_goodwill(&engine, 3, 0, 5000);
        alife.set_goodwill(&engine, 3, 4, -9000);
        assert_eq!(
            (
                alife.goodwill(3, 0),
                alife.goodwill(3, 4),
                alife.goodwill(0, 3)
            ),
            (1000, -3000, 0)
        );
        alife.clear_relations(3);
        assert_eq!(alife.goodwill(3, 0), 0);
    }
}
