//! The server entities, the port of `ServerObjects.h` and `ServerObjects.cpp`
//! (OpenXRay xrServerEntities: xrServer_Object_Base.cpp, xrServer_Objects.cpp,
//! xrServer_Objects_ALife.cpp, xrServer_Objects_ALife_Monsters.cpp,
//! xrServer_Objects_ALife_Items.cpp and
//! xrServer_Objects_Alife_Smartcovers.cpp): what the simulator keeps of every
//! object of the game, and how each class reads its state from a spawn's
//! packet.
//!
//! The C++ has a class for each. Here there is one `ServerObject` with the
//! fields of all of them, and its class as a `Kind`. What a class does
//! differently is asked with the class it is asked of (`level`): the scripts
//! reach a class's own version of a function by name
//! (`cse_alife_dynamic_object.can_switch_offline(self)`), as C++ does with
//! `Base::function()`.

use crate::factory::make_clsid;
use crate::math::Fvector;
use crate::net_packet::NetPacket;
use noolith_data::ini::{Ini, get_item, item_count};
use noolith_data::text::{atof, strtoul};
use std::cell::RefCell;
use std::rc::Rc;

/// A server object as the simulator and the scripts share it.
pub type ServerRef = Rc<RefCell<ServerObject>>;

/// The classes, each with the name the scripts know it by and the class it is
/// built on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum Kind {
    Abstract,
    ALifeObject,
    Dynamic,
    DynamicVisual,
    Creature,
    Monster,
    Human,
    Stalker,
    MonsterBase,
    Trader,
    Actor,
    Crow,
    Restrictor,
    SmartZone,
    LevelChanger,
    CustomZone,
    AnomalousZone,
    ZoneVisual,
    TorridZone,
    Group,
    SmartCover,
    Physic,
    Lamp,
    Helicopter,
    Car,
    InventoryBox,
    Breakable,
    Climable,
    Item,
    Torch,
    Detector,
    Artefact,
    Pda,
    Document,
    Grenade,
    Explosive,
    Bolt,
    Outfit,
    Helmet,
    Ammo,
    Weapon,
    Magazined,
    MagazinedWGL,
    Shotgun,
    AutoShotgun,
}

/// Every class, with a base before what is built on it (the order they are
/// registered in).
pub const KINDS: [Kind; 45] = [
    Kind::Abstract,
    Kind::ALifeObject,
    Kind::Dynamic,
    Kind::DynamicVisual,
    Kind::Creature,
    Kind::Monster,
    Kind::Human,
    Kind::Stalker,
    Kind::MonsterBase,
    Kind::Trader,
    Kind::Actor,
    Kind::Crow,
    Kind::Restrictor,
    Kind::SmartZone,
    Kind::LevelChanger,
    Kind::CustomZone,
    Kind::AnomalousZone,
    Kind::ZoneVisual,
    Kind::TorridZone,
    Kind::Group,
    Kind::SmartCover,
    Kind::Physic,
    Kind::Lamp,
    Kind::Helicopter,
    Kind::Car,
    Kind::InventoryBox,
    Kind::Breakable,
    Kind::Climable,
    Kind::Item,
    Kind::Torch,
    Kind::Detector,
    Kind::Artefact,
    Kind::Pda,
    Kind::Document,
    Kind::Grenade,
    Kind::Explosive,
    Kind::Bolt,
    Kind::Outfit,
    Kind::Helmet,
    Kind::Ammo,
    Kind::Weapon,
    Kind::Magazined,
    Kind::MagazinedWGL,
    Kind::Shotgun,
    Kind::AutoShotgun,
];

impl Kind {
    pub const fn from_number(number: u16) -> Kind {
        KINDS[number as usize]
    }

    /// Returns the class this one is built on.
    pub const fn parent(self) -> Option<Kind> {
        Some(match self {
            Kind::Abstract => return None,
            Kind::ALifeObject => Kind::Abstract,
            Kind::Dynamic => Kind::ALifeObject,
            Kind::DynamicVisual => Kind::Dynamic,
            Kind::Creature => Kind::DynamicVisual,
            Kind::Monster => Kind::Creature,
            Kind::Human => Kind::Monster,
            Kind::Stalker => Kind::Human,
            Kind::MonsterBase => Kind::Monster,
            Kind::Trader => Kind::DynamicVisual,
            Kind::Actor => Kind::Creature,
            Kind::Crow => Kind::Creature,
            Kind::Restrictor => Kind::Dynamic,
            Kind::SmartZone => Kind::Restrictor,
            Kind::LevelChanger => Kind::Restrictor,
            Kind::CustomZone => Kind::Restrictor,
            Kind::AnomalousZone => Kind::CustomZone,
            Kind::ZoneVisual => Kind::AnomalousZone,
            Kind::TorridZone => Kind::CustomZone,
            Kind::Group => Kind::Dynamic,
            Kind::SmartCover => Kind::Dynamic,
            Kind::Physic
            | Kind::Lamp
            | Kind::Helicopter
            | Kind::Car
            | Kind::InventoryBox
            | Kind::Breakable => Kind::DynamicVisual,
            Kind::Climable => Kind::Dynamic,
            Kind::Item => Kind::DynamicVisual,
            Kind::Torch => Kind::Item,
            Kind::Detector => Kind::Torch,
            Kind::Artefact
            | Kind::Pda
            | Kind::Document
            | Kind::Grenade
            | Kind::Explosive
            | Kind::Bolt
            | Kind::Outfit
            | Kind::Helmet
            | Kind::Ammo
            | Kind::Weapon => Kind::Item,
            Kind::Magazined => Kind::Weapon,
            Kind::MagazinedWGL => Kind::Magazined,
            Kind::Shotgun => Kind::Weapon,
            Kind::AutoShotgun => Kind::Shotgun,
        })
    }

    /// Returns the scripts' name of the class.
    pub const fn lua_name(self) -> &'static str {
        match self {
            Kind::Abstract => "cse_abstract",
            Kind::ALifeObject => "cse_alife_object",
            Kind::Dynamic => "cse_alife_dynamic_object",
            Kind::DynamicVisual => "cse_alife_dynamic_object_visual",
            Kind::Creature => "cse_alife_creature_abstract",
            Kind::Monster => "cse_alife_monster_abstract",
            Kind::Human => "cse_alife_human_abstract",
            Kind::Stalker => "cse_alife_human_stalker",
            Kind::MonsterBase => "cse_alife_monster_base",
            Kind::Trader => "cse_alife_trader",
            Kind::Actor => "cse_alife_creature_actor",
            Kind::Crow => "cse_alife_creature_crow",
            Kind::Restrictor => "cse_alife_space_restrictor",
            Kind::SmartZone => "cse_alife_smart_zone",
            Kind::LevelChanger => "cse_alife_level_changer",
            Kind::CustomZone => "cse_custom_zone",
            Kind::AnomalousZone => "cse_anomalous_zone",
            Kind::ZoneVisual => "cse_zone_visual",
            Kind::TorridZone => "cse_torrid_zone",
            Kind::Group => "cse_alife_online_offline_group",
            Kind::SmartCover => "cse_smart_cover",
            Kind::Physic => "cse_alife_object_physic",
            Kind::Lamp => "cse_alife_object_hanging_lamp",
            Kind::Helicopter => "cse_alife_helicopter",
            Kind::Car => "cse_alife_car",
            Kind::InventoryBox => "cse_alife_inventory_box",
            Kind::Breakable => "cse_alife_object_breakable",
            Kind::Climable => "cse_alife_object_climable",
            Kind::Item => "cse_alife_item",
            Kind::Torch => "cse_alife_item_torch",
            Kind::Detector => "cse_alife_item_detector",
            Kind::Artefact => "cse_alife_item_artefact",
            Kind::Pda => "cse_alife_item_pda",
            Kind::Document => "cse_alife_item_document",
            Kind::Grenade => "cse_alife_item_grenade",
            Kind::Explosive => "cse_alife_item_explosive",
            Kind::Bolt => "cse_alife_item_bolt",
            Kind::Outfit => "cse_alife_item_custom_outfit",
            Kind::Helmet => "cse_alife_item_helmet",
            Kind::Ammo => "cse_alife_item_ammo",
            Kind::Weapon => "cse_alife_item_weapon",
            Kind::Magazined => "cse_alife_item_weapon_magazined",
            Kind::MagazinedWGL => "cse_alife_item_weapon_magazined_w_gl",
            Kind::Shotgun => "cse_alife_item_weapon_shotgun",
            Kind::AutoShotgun => "cse_alife_item_weapon_auto_shotgun",
        }
    }

    /// Returns whether this class is `other` or built on it (C++'s `dynamic_cast`).
    pub fn is(self, other: Kind) -> bool {
        let mut kind = Some(self);
        while let Some(k) = kind {
            if k == other {
                return true;
            }
            kind = k.parent();
        }
        false
    }

    /// Returns whether `CSE_ALifeTraderAbstract` is one of its bases (people,
    /// traders, the actor).
    pub fn is_trader(self) -> bool {
        self.is(Kind::Human) || self.is(Kind::Trader) || self.is(Kind::Actor)
    }
}

// `CSE_ALifeObject`'s flags.
pub const USE_SWITCHES: u32 = 1 << 0;
pub const SWITCH_ONLINE: u32 = 1 << 1;
pub const SWITCH_OFFLINE: u32 = 1 << 2;
pub const INTERACTIVE: u32 = 1 << 3;
pub const VISIBLE_FOR_AI: u32 = 1 << 4;
pub const USEFUL_FOR_AI: u32 = 1 << 5;
pub const OFFLINE_NO_MOVE: u32 = 1 << 6;
pub const USED_AI_LOCATIONS: u32 = 1 << 7;
pub const GROUP_BEHAVIOUR: u32 = 1 << 8;
pub const CAN_SAVE: u32 = 1 << 9;
pub const VISIBLE_FOR_MAP: u32 = 1 << 10;
pub const USE_SMART_TERRAINS: u32 = 1 << 11;
pub const CHECK_FOR_SEPARATOR: u32 = 1 << 12;

/// The location types a creature or squad goes through (a game vertex's four
/// numbers; 255 for any).
pub type TerrainMask = [u8; 4];

/// A creature's or squad's way along the game graph while offline.
#[derive(Clone, Debug, Default)]
pub struct GraphMovement {
    pub target_game_vertex: u16,
    pub target_level_vertex: u32,
    pub target_position: Fvector,
    /// The vertices still to go through, the last one where it is now.
    pub path: Vec<u16>,
    /// Metres along the edge it's on.
    pub walked: f32,
    /// Game time.
    pub last_update: u64,
}

/// `CSE_Shape`'s shapes, shared with `noolith_data::game::server_entities`.
pub type Shape = noolith_data::game::server_entities::SpawnShape;

/// `CSE_ALifeTraderAbstract`.
#[derive(Clone, Debug)]
pub struct TraderData {
    pub money: u32,
    pub specific_character: String,
    pub trader_flags: u32,
    pub character_profile: String,
    /// `NO_COMMUNITY_INDEX` until its specific character says.
    pub community_index: i32,
    pub rank: i32,
    pub reputation: i32,
    pub character_name: String,
    pub character_icon: String,
    pub dead_body_can_take: bool,
    pub dead_body_closed: bool,
}

impl Default for TraderData {
    fn default() -> Self {
        TraderData {
            money: 0,
            specific_character: String::new(),
            trader_flags: 0,
            character_profile: String::new(),
            community_index: -1,
            rank: -2147483647,
            reputation: -2147483647,
            character_name: String::new(),
            character_icon: String::new(),
            dead_body_can_take: true,
            dead_body_closed: false,
        }
    }
}

/// `CALifeSmartTerrainTask`: where a smart terrain sends someone.
#[derive(Clone, Debug)]
pub struct SmartTerrainTask {
    pub game_vertex_id: u16,
    pub level_vertex_id: u32,
    pub task_position: Fvector,
    pub patrol: String,
    pub patrol_point: u32,
}

/// A patrol path's points as a task needs them: game vertex, level vertex and
/// position.
pub type PatrolPoints = std::collections::BTreeMap<String, Vec<(u16, u32, [f32; 3])>>;

/// What the server objects' constructors read (`ServerConfig`), set when the
/// simulator is made.
#[derive(Default)]
pub struct ServerConfig {
    /// True once the simulator has been made, and sections are read from
    /// system.ltx.
    pub ready: bool,
    /// The patrol paths of the game's all.spawn.
    pub patrols: Option<Rc<PatrolPoints>>,
}

/// Returns a config's value without the spaces and quotes around it.
pub fn unquote(text: &str) -> String {
    text.trim_matches(|c| c == ' ' || c == '"').to_string()
}

/// C's `atoi`.
pub fn atoi(text: &str) -> i32 {
    let text = text.trim_start_matches(|c: char| c == ' ' || ('\t'..='\r').contains(&c));
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let mut value: i64 = 0;
    for b in digits.bytes().take_while(u8::is_ascii_digit) {
        value = (value * 10 + i64::from(b - b'0')).min(1 << 40);
    }
    let value = if negative { -value } else { value };
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// `setup_location_types_line`: whole groups of four. Nothing at all is a mask
/// that takes anything.
pub fn add_terrain_masks(masks: &mut Vec<TerrainMask>, line: &str) {
    let n = item_count(line, ',') / 4 * 4;
    if n == 0 {
        masks.push([255; 4]);
        return;
    }
    let mut i = 0;
    while i < n {
        let mut mask = [0u8; 4];
        for (j, m) in mask.iter_mut().enumerate() {
            *m = atoi(&get_item(line, i + j as u32, ',')) as u8;
        }
        masks.push(mask);
        i += 4;
    }
}

fn read_ids(p: &mut NetPacket) -> Vec<u16> {
    let count = p.r_u32();
    let mut out = Vec::new();
    let mut i = 0;
    while i < count && !p.failed {
        out.push(p.r_u16());
        i += 1;
    }
    out
}

fn write_ids(p: &mut NetPacket, ids: &[u16]) {
    p.w_u32(ids.len() as u32);
    for &id in ids {
        p.w_u16(id);
    }
}

/// A server object: the fields of every class. Those a class doesn't have keep
/// their defaults.
#[derive(Clone, Debug)]
pub struct ServerObject {
    pub kind: Kind,
    // `CSE_Abstract`.
    pub id: u16,
    pub parent_id: u16,
    pub phantom_id: u16,
    pub script_version: u16,
    /// `m_wVersion`: the packet's.
    pub version: u16,
    pub spawn_id: u16,
    pub respawn_time: u16,
    pub spawn_flags: u16,
    pub rp: u8,
    pub position: Fvector,
    pub angle: Fvector,
    pub section_name: String,
    pub name_replace: String,
    /// `m_ini_string`.
    pub custom_data: String,
    pub client_data: Vec<u8>,
    pub script_clsid: i32,
    pub class_id: u64,
    /// True when the spawn ini the scripts were given is of older custom data.
    pub spawn_ini_stale: bool,
    // `CSE_ALifeObject`.
    pub online: bool,
    pub game_vertex_id: u16,
    pub distance: f32,
    pub direct_control: bool,
    pub level_vertex_id: u32,
    pub flags: u32,
    pub story_id: u32,
    pub spawn_story_id: u32,
    /// True when the simulator made it (the C++ object's pointer to its simulator).
    pub in_simulator: bool,
    // `CSE_ALifeDynamicObject`.
    pub switch_time: u64,
    pub switch_counter: u32,
    pub children: Vec<u16>,
    // `CSE_Visual`, and the visual zones' own.
    pub visual_name: String,
    pub startup_animation: String,
    pub visual_flags: u8,
    // `CSE_PHSkeleton`.
    pub skeleton_flags: u8,
    pub skeleton_source_id: u16,
    // `CSE_Shape`.
    pub shapes: Vec<Shape>,
    // `CSE_ALifeCreatureAbstract`. The health is the lamps', cars' and breakables'
    // too.
    pub team: u8,
    pub squad: u8,
    pub group: u8,
    pub health: f32,
    pub dynamic_out_restrictions: Vec<u16>,
    pub dynamic_in_restrictions: Vec<u16>,
    pub killer_id: u16,
    pub game_death_time: u64,
    /// `o_torso`: yaw, pitch and roll as x, y and z.
    pub torso: Fvector,
    pub trader: TraderData,
    // `CSE_ALifeMonsterAbstract`. The terrain and movement are the squads' too.
    pub out_space_restrictors: String,
    pub in_space_restrictors: String,
    pub smart_terrain_id: u16,
    pub task_reached: bool,
    pub task_active: bool,
    pub next_graph_id: u16,
    pub prev_graph_id: u16,
    pub distance_from_point: f32,
    pub distance_to_point: f32,
    pub group_id: u16,
    pub travel_speed: f32,
    pub level_travel_speed: f32,
    pub monster_rank: i32,
    pub terrain: Vec<TerrainMask>,
    pub movement: GraphMovement,
    pub brain_can_choose_tasks: bool,
    pub human_brain_can_choose_tasks: bool,
    pub start_dialog: String,
    pub spec_object_id: u16,
    pub holder_id: u16,
    // `CSE_ALifeSpaceRestrictor` and the zones.
    pub restrictor_type: u8,
    pub changer_next_graph_id: u16,
    pub changer_next_node_id: u32,
    pub changer_next_position: Fvector,
    pub changer_next_angles: Fvector,
    pub level_to_change: String,
    pub level_point_to_change: String,
    pub silent_mode: bool,
    pub max_power: f32,
    pub owner_id: u32,
    pub enabled_time: u32,
    pub disabled_time: u32,
    pub start_time_shift: u32,
    pub offline_interactive_radius: f32,
    pub artefact_spawn_count: u16,
    pub artefact_position_offset: u32,
    pub attack_animation: String,
    /// The torrid zones' and the helicopters'.
    pub motion_name: String,
    // `CSE_ALifeOnlineOfflineGroup`.
    pub members: Vec<u16>,
    pub going_speed: f32,
    pub level_going_speed: f32,
    // `CSE_SmartCover`.
    pub cover_description: String,
    pub hold_position_time: f32,
    pub enter_min_enemy_distance: f32,
    pub exit_min_enemy_distance: f32,
    pub is_combat_cover: bool,
    pub can_fire: bool,
    pub available_loopholes: Vec<(String, bool)>,
    // The level's objects.
    pub physic_type: u32,
    pub mass: f32,
    pub fixed_bones: String,
    pub color: u32,
    pub brightness: f32,
    pub range: f32,
    pub color_animator: String,
    pub lamp_flags: u16,
    pub engine_sound: String,
    pub can_take: bool,
    pub closed: bool,
    pub tip_text: String,
    pub material: String,
    // The items.
    pub condition: f32,
    pub upgrades: Vec<String>,
    pub ammo_current: u16,
    pub ammo_elapsed: u16,
    pub magazine_size: u16,
    pub weapon_state: u8,
    pub addon_flags: u8,
    pub ammo_type: u8,
    pub grenades_elapsed: u8,
    pub ammo_left: u16,
    pub original_owner: u16,
    pub pda_character: String,
    pub info_portion: String,
    pub document: String,
    /// Saved client `object_binder:save` packet bytes across offline/level switches.
    pub script_data: Vec<u8>,
}

impl ServerObject {
    /// The constructors of the class and of what it is built on. `system` is
    /// system.ltx once the simulator is made, and `read_config` reads a config
    /// file's text.
    pub fn new(
        kind: Kind,
        section: &str,
        system: Option<&Ini>,
        read_config: &dyn Fn(&str) -> Option<String>,
    ) -> ServerObject {
        let mut o = ServerObject {
            kind,
            id: 0xFFFF,
            parent_id: 0xFFFF,
            phantom_id: 0xFFFF,
            script_version: 0,
            version: 0,
            spawn_id: 0xFFFF,
            respawn_time: 0,
            spawn_flags: 0,
            rp: 0xFE,
            position: Fvector::default(),
            angle: Fvector::default(),
            section_name: section.to_string(),
            name_replace: String::new(),
            custom_data: String::new(),
            client_data: Vec::new(),
            script_clsid: -1,
            class_id: 0,
            spawn_ini_stale: false,
            online: false,
            game_vertex_id: 0xFFFF,
            distance: 0.0,
            direct_control: true,
            level_vertex_id: 0xFFFF_FFFF,
            flags: !OFFLINE_NO_MOVE,
            story_id: 0xFFFF_FFFF,
            spawn_story_id: 0xFFFF_FFFF,
            in_simulator: false,
            switch_time: 0,
            switch_counter: 0xFFFF_FFFF,
            children: Vec::new(),
            visual_name: String::new(),
            startup_animation: String::new(),
            visual_flags: 0,
            skeleton_flags: 0,
            skeleton_source_id: 0xFFFF,
            shapes: Vec::new(),
            team: 0,
            squad: 0,
            group: 0,
            health: 1.0,
            dynamic_out_restrictions: Vec::new(),
            dynamic_in_restrictions: Vec::new(),
            killer_id: 0xFFFF,
            game_death_time: 0,
            torso: Fvector::default(),
            trader: TraderData::default(),
            out_space_restrictors: String::new(),
            in_space_restrictors: String::new(),
            smart_terrain_id: 0xFFFF,
            task_reached: false,
            task_active: false,
            next_graph_id: 0xFFFF,
            prev_graph_id: 0xFFFF,
            distance_from_point: 0.0,
            distance_to_point: 0.0,
            group_id: 0xFFFF,
            travel_speed: 1.0,
            level_travel_speed: 1.0,
            monster_rank: 0,
            terrain: Vec::new(),
            movement: GraphMovement {
                target_game_vertex: 0xFFFF,
                target_level_vertex: 0xFFFF_FFFF,
                ..GraphMovement::default()
            },
            brain_can_choose_tasks: true,
            human_brain_can_choose_tasks: true,
            start_dialog: String::new(),
            spec_object_id: 0xFFFF,
            holder_id: 0xFFFF,
            restrictor_type: 3, // eRestrictorTypeNone
            changer_next_graph_id: 0xFFFF,
            changer_next_node_id: 0xFFFF_FFFF,
            changer_next_position: Fvector::default(),
            changer_next_angles: Fvector::default(),
            level_to_change: String::new(),
            level_point_to_change: String::new(),
            silent_mode: false,
            max_power: 0.0,
            owner_id: 0xFFFF_FFFF,
            enabled_time: 0,
            disabled_time: 0,
            start_time_shift: 0,
            offline_interactive_radius: 30.0,
            artefact_spawn_count: 32,
            artefact_position_offset: 0,
            attack_animation: String::new(),
            motion_name: String::new(),
            members: Vec::new(),
            going_speed: 1.0,
            level_going_speed: 1.0,
            cover_description: String::new(),
            hold_position_time: 0.0,
            enter_min_enemy_distance: 0.0,
            exit_min_enemy_distance: 0.0,
            is_combat_cover: false,
            can_fire: false,
            available_loopholes: Vec::new(),
            physic_type: 0,
            mass: 10.0,
            fixed_bones: String::new(),
            color: 0xFFFF_FFFF,
            brightness: 1.0,
            range: 10.0,
            color_animator: String::new(),
            lamp_flags: 0,
            engine_sound: String::new(),
            can_take: true,
            closed: false,
            tip_text: "inventory_box_use".to_string(),
            material: String::new(),
            condition: 1.0,
            upgrades: Vec::new(),
            ammo_current: 0,
            ammo_elapsed: 0,
            magazine_size: 0,
            weapon_state: 0,
            addon_flags: 0,
            ammo_type: 0,
            grenades_elapsed: 0,
            ammo_left: 0,
            original_owner: 0xFFFF,
            pda_character: String::new(),
            info_portion: String::new(),
            document: String::new(),
            script_data: Vec::new(),
        };
        let line = |name: &str| system.and_then(|ini| ini.read_string(section, name));

        // `CSE_Abstract`.
        if let Some(class) = line("class") {
            o.class_id = make_clsid(&unquote(class));
        }
        // The section's `custom_data` file is the object's own until its spawn says
        // otherwise.
        if let Some(file) = line("custom_data")
            && let Some(text) = read_config(&unquote(file))
        {
            o.custom_data = text;
        }
        if !kind.is(Kind::ALifeObject) {
            // `CSE_Abstract` has no flags, and the field's default is `CSE_ALifeObject`'s.
            return o;
        }
        if kind.is(Kind::DynamicVisual)
            && let Some(visual) = line("visual")
        {
            o.visual_name = unquote(visual);
        }
        if kind.is(Kind::Monster) {
            // `CSE_ALifeMonsterAbstract`'s constructor.
            if let Some(rank) = line("rank") {
                o.monster_rank = atoi(rank);
            }
            if let Some(speed) = line("going_speed") {
                o.travel_speed = atof(speed) as f32;
                o.level_travel_speed = o.travel_speed;
            }
            if let Some(speed) = line("current_level_going_speed") {
                o.level_travel_speed = atof(speed) as f32;
            }
            if let Some(terrain) = line("terrain") {
                // `setup_location_types`: a section of masks, or else the masks themselves.
                let name = unquote(terrain);
                match system
                    .and_then(|ini| ini.find_section(&name))
                    .filter(|masks| !masks.data.is_empty())
                {
                    Some(masks) => {
                        // `setup_location_types_section`: the lines' names, of four numbers each.
                        for item in &masks.data {
                            if item_count(&item.name, ',') == 4 {
                                add_terrain_masks(&mut o.terrain, &item.name);
                            }
                        }
                        if o.terrain.is_empty() {
                            o.terrain.push([255; 4]);
                        }
                    }
                    None => add_terrain_masks(&mut o.terrain, &name),
                }
            }
        }
        if kind.is(Kind::Actor) {
            o.flags &= !SWITCH_OFFLINE;
        }
        if kind.is_trader() {
            // `CSE_ALifeTraderAbstract`'s part of the constructor.
            if let Some(money) = line("money") {
                o.trader.money = strtoul(money);
            }
            o.trader.character_profile =
                line("character_profile").map_or_else(|| "default".to_string(), unquote);
        }
        if kind.is(Kind::Restrictor) || kind.is(Kind::Bolt) {
            o.flags &= !(USE_SWITCHES | SWITCH_OFFLINE);
        }
        if kind.is(Kind::Weapon)
            && let Some(size) = line("ammo_mag_size")
        {
            o.magazine_size = atoi(size) as u16;
        }
        if kind.is(Kind::Ammo)
            && let Some(size) = line("box_size")
        {
            o.ammo_left = atoi(size) as u16;
        }
        o
    }

    pub fn set_flag(&mut self, flag: u32, value: bool) {
        self.flags = if value {
            self.flags | flag
        } else {
            self.flags & !flag
        };
    }

    // ---- What the classes answer differently ----

    pub fn used_ai_locations(&self, level: Kind) -> bool {
        if [
            Kind::Crow,
            Kind::Restrictor,
            Kind::SmartCover,
            Kind::Helicopter,
            Kind::Car,
            Kind::Climable,
            Kind::Bolt,
        ]
        .iter()
        .any(|k| level.is(*k))
        {
            false
        } else if level.is(Kind::ALifeObject) {
            self.flags & USED_AI_LOCATIONS != 0
        } else {
            true
        }
    }

    pub fn can_save(&self, level: Kind) -> bool {
        if level.is(Kind::Bolt) {
            false
        } else if level.is(Kind::ALifeObject) {
            self.flags & CAN_SAVE != 0
        } else {
            true
        }
    }

    pub fn can_switch_online(&self, level: Kind) -> bool {
        if level.is(Kind::Actor) || !level.is(Kind::ALifeObject) {
            true
        } else {
            self.flags & SWITCH_ONLINE != 0
        }
    }

    pub fn can_switch_offline(&self, level: Kind) -> bool {
        if [
            Kind::Actor,
            Kind::Restrictor,
            Kind::Physic,
            Kind::Lamp,
            Kind::Helicopter,
            Kind::Breakable,
            Kind::Climable,
        ]
        .iter()
        .any(|k| level.is(*k))
        {
            false
        } else if level.is(Kind::Creature) {
            self.flags & SWITCH_OFFLINE != 0 && self.health > 0.0
        } else if level.is(Kind::ALifeObject) {
            self.flags & SWITCH_OFFLINE != 0
        } else {
            true
        }
    }

    pub fn interactive(&self, level: Kind) -> bool {
        !level.is(Kind::ALifeObject) || self.flags & INTERACTIVE != 0
    }

    pub fn g_team(&self, level: Kind) -> u8 {
        if level.is(Kind::Creature) {
            self.team
        } else {
            0
        }
    }

    pub fn g_squad(&self, level: Kind) -> u8 {
        if level.is(Kind::Creature) {
            self.squad
        } else {
            0
        }
    }

    pub fn g_group(&self, level: Kind) -> u8 {
        if level.is(Kind::Creature) {
            self.group
        } else {
            0
        }
    }

    /// `CSE_ALifeCreatureAbstract::on_death`. The classes below it do nothing.
    pub fn on_death(&mut self, level: Kind, game_time: u64) {
        if level.is(Kind::Creature) {
            self.game_death_time = game_time;
            self.health = -1.0;
        }
    }

    pub fn alive(&self) -> bool {
        self.health > 0.0
    }

    pub fn has_upgrade(&self, upgrade: &str) -> bool {
        self.upgrades.iter().any(|u| u == upgrade)
    }

    pub fn add_upgrade(&mut self, upgrade: &str) {
        if !self.has_upgrade(upgrade) {
            self.upgrades.push(upgrade.to_string());
        }
    }

    // ---- Reading ----

    /// `CSE_Visual::visual_read`.
    fn read_visual(&mut self, p: &mut NetPacket) {
        self.visual_name = p.r_string_z();
        if self.version > 103 {
            self.visual_flags = p.r_u8();
        }
    }

    /// `CSE_PHSkeleton::STATE_Read`.
    fn read_skeleton(&mut self, p: &mut NetPacket) {
        self.startup_animation = p.r_string_z();
        self.skeleton_flags = p.r_u8();
        self.skeleton_source_id = p.r_u16();
        if self.skeleton_flags & (1 << 2) != 0 {
            // `flSavedData`: `SPHBonesData::net_Load`.
            p.r_u64();
            p.r_u16();
            p.r_vec3();
            p.r_vec3();
            let bones = p.r_u16();
            p.r_skip(bones as usize * 8);
        }
    }

    /// `CSE_Shape::cform_read` via `noolith_data::game::server_entities::read_shapes_packet`.
    fn read_shapes(&mut self, p: &mut NetPacket) {
        self.shapes.clear();
        if let Some(shapes) = p.read_with(noolith_data::game::server_entities::read_shapes_packet) {
            self.shapes = shapes;
        }
    }

    /// `CSE_ALifeTraderAbstract::STATE_Read`.
    fn read_trader(&mut self, p: &mut NetPacket) {
        let version = self.version;
        if version > 19 {
            if version < 108 {
                p.r_u32();
            }
            if version < 36 {
                read_ids(p);
            }
            if version > 62 {
                self.trader.money = p.r_u32();
            }
            if version > 75 && version < 98 {
                p.r_s32();
            } else if version >= 98 {
                self.trader.specific_character = p.r_string_z();
            }
            if version > 77 {
                self.trader.trader_flags = p.r_u32();
            }
            if version > 81 && version < 96 {
                p.r_s32();
            } else if version > 95 {
                self.trader.character_profile = p.r_string_z();
            }
            if version > 85 {
                self.trader.community_index = p.r_s32();
            }
            if version > 86 {
                self.trader.rank = p.r_s32();
                self.trader.reputation = p.r_s32();
            }
            if version > 104 {
                self.trader.character_name = p.r_string_z();
            }
        }
        if version > 124 {
            self.trader.dead_body_can_take = p.r_u8() == 1;
            self.trader.dead_body_closed = p.r_u8() == 1;
        }
    }

    /// `STATE_Read` as the class `level` has it: its own, or else that of what it
    /// is built on.
    pub fn state_read(&mut self, level: Kind, p: &mut NetPacket) {
        let version = self.version;
        match level {
            Kind::Abstract => {}
            Kind::ALifeObject => {
                use noolith_data::game::server_entities::{
                    AlifeObjectState, read_alife_object_state,
                };
                let mut state = AlifeObjectState {
                    graph_id: self.game_vertex_id,
                    distance: self.distance,
                    direct_control: self.direct_control,
                    node_id: self.level_vertex_id,
                    flags: self.flags,
                    custom_data: self.custom_data.clone(),
                    story_id: self.story_id,
                    spawn_story_id: self.spawn_story_id,
                };
                p.read_with(|r| read_alife_object_state(r, version, &mut state));
                self.game_vertex_id = state.graph_id;
                self.distance = state.distance;
                self.direct_control = state.direct_control;
                self.level_vertex_id = state.node_id;
                self.flags = state.flags;
                if version > 57 {
                    self.custom_data = state.custom_data;
                    self.spawn_ini_stale = true;
                }
                self.story_id = state.story_id;
                self.spawn_story_id = state.spawn_story_id;
            }
            Kind::DynamicVisual => {
                self.state_read(Kind::Dynamic, p);
                if version > 31 {
                    self.read_visual(p);
                }
            }
            Kind::Creature => {
                self.state_read(Kind::DynamicVisual, p);
                self.team = p.r_u8();
                self.squad = p.r_u8();
                self.group = p.r_u8();
                if version > 18 {
                    self.health = p.r_float();
                }
                if version < 115 {
                    self.health /= 100.0;
                }
                if version < 32 {
                    self.read_visual(p);
                }
                if version > 87 {
                    self.dynamic_out_restrictions = read_ids(p);
                    self.dynamic_in_restrictions = read_ids(p);
                }
                if version > 94 {
                    self.killer_id = p.r_u16();
                }
                self.torso.y = self.angle.x; // pitch
                self.torso.x = self.angle.y; // yaw
                if version > 115 {
                    self.game_death_time = p.r_u64();
                }
            }
            Kind::Monster => {
                self.state_read(Kind::Creature, p);
                if version > 72 {
                    self.out_space_restrictors = p.r_string_z();
                    if version > 73 {
                        self.in_space_restrictors = p.r_string_z();
                    }
                }
                if version > 111 {
                    self.smart_terrain_id = p.r_u16();
                }
                if version > 113 {
                    self.task_reached = p.r_u8() != 0;
                }
            }
            Kind::Human => {
                self.read_trader(p);
                self.state_read(Kind::Monster, p);
                // `CALifeHumanBrain::on_state_read` reads nothing from version 110.
                if (110..112).contains(&version) {
                    self.smart_terrain_id = p.r_u16();
                }
            }
            Kind::Stalker => {
                self.state_read(Kind::Human, p);
                if version > 67 {
                    self.read_skeleton(p);
                }
                if version > 90 && version < 111 {
                    p.r_u8();
                }
            }
            Kind::Trader => {
                self.state_read(Kind::DynamicVisual, p);
                self.read_trader(p);
                if version > 35 && version < 118 {
                    p.r_u32();
                }
                if version > 29 && version < 118 {
                    let n = p.r_u32();
                    let mut i = 0;
                    while i < n && !p.failed {
                        p.r_string_z();
                        p.r_u32();
                        let m = p.r_u32();
                        let mut j = 0;
                        while j < m && !p.failed {
                            p.r_string_z();
                            p.r_u32();
                            p.r_u32();
                            j += 1;
                        }
                        i += 1;
                    }
                }
                if version > 30 && version < 118 {
                    let n = p.r_u32();
                    let mut i = 0;
                    while i < n && !p.failed {
                        p.r_string_z();
                        p.r_u32();
                        p.r_float();
                        p.r_float();
                        i += 1;
                    }
                }
            }
            Kind::MonsterBase => {
                self.state_read(Kind::Monster, p);
                if version >= 68 {
                    self.read_skeleton(p);
                }
                if version >= 109 {
                    self.spec_object_id = p.r_u16();
                }
            }
            Kind::Actor => {
                self.state_read(Kind::Creature, p);
                self.read_trader(p);
                if version < 32 {
                    self.read_visual(p);
                }
                if version > 91 {
                    self.read_skeleton(p);
                }
                if version > 88 {
                    self.holder_id = p.r_u16();
                }
            }
            Kind::Restrictor => {
                self.state_read(Kind::Dynamic, p);
                self.shapes.clear();
                let mut shapes = Vec::new();
                let mut restrictor_type = self.restrictor_type;
                p.read_with(|r| {
                    noolith_data::game::server_entities::read_restrictor_state(
                        r,
                        version,
                        true,
                        &mut shapes,
                        &mut restrictor_type,
                    )
                });
                self.shapes = shapes;
                self.restrictor_type = restrictor_type;
            }
            Kind::LevelChanger => {
                use noolith_data::game::server_entities::{
                    LevelChangerState, read_level_changer_tail,
                };
                self.state_read(Kind::Restrictor, p);
                let mut state = LevelChangerState {
                    next_graph_id: self.changer_next_graph_id,
                    next_node_id: self.changer_next_node_id,
                    next_position: [
                        self.changer_next_position.x,
                        self.changer_next_position.y,
                        self.changer_next_position.z,
                    ],
                    next_angles: [
                        self.changer_next_angles.x,
                        self.changer_next_angles.y,
                        self.changer_next_angles.z,
                    ],
                    level: self.level_to_change.clone(),
                    point: self.level_point_to_change.clone(),
                    silent_mode: self.silent_mode,
                };
                p.read_with(|r| read_level_changer_tail(r, version, &mut state));
                self.changer_next_graph_id = state.next_graph_id;
                self.changer_next_node_id = state.next_node_id;
                self.changer_next_position = Fvector::new(
                    state.next_position[0],
                    state.next_position[1],
                    state.next_position[2],
                );
                self.changer_next_angles = Fvector::new(
                    state.next_angles[0],
                    state.next_angles[1],
                    state.next_angles[2],
                );
                self.level_to_change = state.level;
                self.level_point_to_change = state.point;
                self.silent_mode = state.silent_mode;
            }
            Kind::CustomZone => {
                use noolith_data::game::server_entities::{ZoneSpawnState, read_custom_zone_state};
                self.state_read(Kind::Restrictor, p);
                let mut zone = ZoneSpawnState {
                    max_power: self.max_power,
                    owner_id: self.owner_id,
                    enabled_time: self.enabled_time,
                    disabled_time: self.disabled_time,
                    start_time_shift: self.start_time_shift,
                    ..ZoneSpawnState::default()
                };
                p.read_with(|r| read_custom_zone_state(r, version, &mut zone));
                self.max_power = zone.max_power;
                self.owner_id = zone.owner_id;
                self.enabled_time = zone.enabled_time;
                self.disabled_time = zone.disabled_time;
                self.start_time_shift = zone.start_time_shift;
            }
            Kind::AnomalousZone => {
                use noolith_data::game::server_entities::{
                    ZoneSpawnState, read_anomalous_zone_state,
                };
                self.state_read(Kind::CustomZone, p);
                let mut zone = ZoneSpawnState {
                    offline_radius: self.offline_interactive_radius,
                    artefact_spawn_count: self.artefact_spawn_count,
                    artefact_position_offset: self.artefact_position_offset,
                    ..ZoneSpawnState::default()
                };
                p.read_with(|r| read_anomalous_zone_state(r, version, &mut zone));
                self.offline_interactive_radius = zone.offline_radius;
                self.artefact_spawn_count = zone.artefact_spawn_count;
                self.artefact_position_offset = zone.artefact_position_offset;
            }
            Kind::ZoneVisual => {
                use noolith_data::game::server_entities::{ZoneSpawnState, read_zone_visual_state};
                self.state_read(Kind::AnomalousZone, p);
                let mut zone = ZoneSpawnState {
                    visual: self.visual_name.clone(),
                    visual_flags: self.visual_flags,
                    startup_animation: self.startup_animation.clone(),
                    attack_animation: self.attack_animation.clone(),
                    ..ZoneSpawnState::default()
                };
                p.read_with(|r| read_zone_visual_state(r, version, &mut zone));
                self.visual_name = zone.visual;
                self.visual_flags = zone.visual_flags;
                self.startup_animation = zone.startup_animation;
                self.attack_animation = zone.attack_animation;
            }
            Kind::TorridZone => {
                use noolith_data::game::server_entities::{ZoneSpawnState, read_torrid_zone_state};
                self.state_read(Kind::CustomZone, p);
                let mut zone = ZoneSpawnState::default();
                p.read_with(|r| -> Result<(), noolith_data::chunks::ReadError> {
                    read_torrid_zone_state(r, &mut zone);
                    Ok(())
                });
                self.motion_name = zone.motion;
            }
            Kind::Group => {
                self.state_read(Kind::Dynamic, p);
                self.members = read_ids(p);
            }
            Kind::SmartCover => {
                self.state_read(Kind::Dynamic, p);
                self.read_shapes(p);
                self.cover_description = p.r_string_z();
                self.hold_position_time = p.r_float();
                if version >= 120 {
                    self.enter_min_enemy_distance = p.r_float();
                    self.exit_min_enemy_distance = p.r_float();
                }
                if version >= 122 {
                    self.is_combat_cover = p.r_u8() != 0;
                }
                if version >= 128 {
                    self.can_fire = p.r_u8() != 0;
                } else {
                    self.can_fire = self.is_combat_cover;
                }
            }
            Kind::Physic => {
                if version >= 14 {
                    if version >= 16 {
                        self.state_read(Kind::DynamicVisual, p);
                        if version < 32 {
                            self.read_visual(p);
                        }
                    } else {
                        self.state_read(Kind::ALifeObject, p);
                        self.read_visual(p);
                    }
                }
                if version >= 64 {
                    self.read_skeleton(p);
                }
                self.physic_type = p.r_u32();
                self.mass = p.r_float();
                if version > 9 {
                    self.fixed_bones = p.r_string_z();
                }
                if version < 65 && version > 28 {
                    self.startup_animation = p.r_string_z();
                }
                if version < 64 {
                    if version > 39 {
                        self.skeleton_flags = p.r_u8();
                    }
                    if version > 56 {
                        self.skeleton_source_id = p.r_u16();
                    }
                }
            }
            Kind::Lamp => {
                if version > 20 {
                    self.state_read(Kind::DynamicVisual, p);
                }
                if version >= 69 {
                    self.read_skeleton(p);
                }
                if version < 32 {
                    self.read_visual(p);
                }
                if version < 49 {
                    return; // the editor's old lamps: not in the games' spawns
                }
                self.color = p.r_u32();
                self.brightness = p.r_float();
                self.color_animator = p.r_string_z();
                self.range = p.r_float();
                self.lamp_flags = p.r_u16();
                self.startup_animation = p.r_string_z();
                self.fixed_bones = p.r_string_z();
                self.health = p.r_float();
                if version > 55 {
                    p.r_float(); // virtual size
                    p.r_float(); // ambient radius
                    p.r_float(); // ambient power
                    p.r_string_z(); // ambient texture
                    p.r_string_z(); // light texture
                    p.r_string_z(); // main bone
                    p.r_float(); // spot cone angle
                    p.r_string_z(); // glow texture
                    p.r_float(); // glow radius
                }
                if version > 96 {
                    p.r_string_z(); // ambient bone
                }
                if version > 118 {
                    p.r_float();
                    p.r_float();
                    p.r_float();
                }
            }
            Kind::Helicopter => {
                self.state_read(Kind::DynamicVisual, p);
                self.motion_name = p.r_string_z();
                if version >= 69 {
                    self.read_skeleton(p);
                }
                self.startup_animation = p.r_string_z();
                self.engine_sound = p.r_string_z();
            }
            Kind::Car => {
                self.state_read(Kind::DynamicVisual, p);
                if version > 65 {
                    self.read_skeleton(p);
                }
                if version > 52 && version < 55 {
                    p.r_float();
                }
                if version > 92 {
                    self.health = p.r_float();
                }
                if self.health > 1.0 {
                    self.health /= 100.0;
                }
            }
            Kind::InventoryBox => {
                self.state_read(Kind::DynamicVisual, p);
                if version > 124 {
                    self.can_take = p.r_u8() == 1;
                    self.closed = p.r_u8() == 1;
                    self.tip_text = p.r_string_z();
                }
            }
            Kind::Breakable => {
                self.state_read(Kind::DynamicVisual, p);
                self.health = p.r_float();
            }
            Kind::Climable => {
                if version >= 99 {
                    self.state_read(Kind::Dynamic, p);
                }
                self.read_shapes(p);
                if version > 126 {
                    self.material = p.r_string_z();
                }
            }
            Kind::Item => {
                self.state_read(Kind::DynamicVisual, p);
                // `CSE_ALifeInventoryItem::STATE_Read`.
                if version > 52 {
                    self.condition = p.r_float();
                }
                if version > 123 {
                    self.upgrades.clear();
                    let n = p.r_u32();
                    let mut i = 0;
                    while i < n && !p.failed {
                        self.upgrades.push(p.r_string_z());
                        i += 1;
                    }
                }
            }
            Kind::Weapon => {
                self.state_read(Kind::Item, p);
                self.ammo_current = p.r_u16();
                self.ammo_elapsed = p.r_u16();
                self.weapon_state = p.r_u8();
                if version > 40 {
                    self.addon_flags = p.r_u8();
                }
                if version > 46 {
                    self.ammo_type = p.r_u8();
                }
                if version > 122 {
                    self.grenades_elapsed = p.r_u8();
                }
            }
            Kind::Ammo => {
                self.state_read(Kind::Item, p);
                self.ammo_left = p.r_u16();
            }
            Kind::Pda => {
                self.state_read(Kind::Item, p);
                if version > 58 {
                    self.original_owner = p.r_u16();
                }
                if version > 89 {
                    if version < 98 {
                        p.r_s32();
                        p.r_s32();
                    } else {
                        self.pda_character = p.r_string_z();
                        self.info_portion = p.r_string_z();
                    }
                }
            }
            Kind::Document => {
                self.state_read(Kind::Item, p);
                if version < 98 {
                    p.r_u16();
                } else {
                    self.document = p.r_string_z();
                }
            }
            Kind::Torch => {
                if version > 20 {
                    self.state_read(Kind::Item, p);
                }
            }
            // The classes without a `STATE_Read` of their own.
            Kind::Dynamic
            | Kind::Crow
            | Kind::SmartZone
            | Kind::Detector
            | Kind::Artefact
            | Kind::Grenade
            | Kind::Explosive
            | Kind::Bolt
            | Kind::Outfit
            | Kind::Helmet
            | Kind::Magazined
            | Kind::MagazinedWGL
            | Kind::Shotgun
            | Kind::AutoShotgun => {
                if let Some(parent) = level.parent() {
                    self.state_read(parent, p);
                }
            }
        }
    }

    fn write_visual(&self, p: &mut NetPacket) {
        p.w_string_z(&self.visual_name);
        p.w_u8(self.visual_flags);
    }

    fn write_skeleton(&self, p: &mut NetPacket) {
        p.w_string_z(&self.startup_animation);
        p.w_u8(self.skeleton_flags & !(1 << 2));
        p.w_u16(self.skeleton_source_id);
    }

    fn write_shapes(&self, p: &mut NetPacket) {
        use noolith_data::game::server_entities::SpawnShapeType;
        let count = self.shapes.len().min(255);
        p.w_u8(count as u8);
        for s in &self.shapes[..count] {
            match s.kind {
                SpawnShapeType::Sphere => {
                    p.w_u8(0);
                    for &f in &s.sphere {
                        p.w_float(f);
                    }
                }
                SpawnShapeType::Box => {
                    p.w_u8(1);
                    for &f in &s.box_matrix {
                        p.w_float(f);
                    }
                }
            }
        }
    }

    fn write_trader(&self, p: &mut NetPacket) {
        p.w_u32(self.trader.money);
        p.w_string_z(&self.trader.specific_character);
        p.w_u32(self.trader.trader_flags);
        p.w_string_z(&self.trader.character_profile);
        p.w_s32(self.trader.community_index);
        p.w_s32(self.trader.rank);
        p.w_s32(self.trader.reputation);
        p.w_string_z(&self.trader.character_name);
        p.w_u8(u8::from(self.trader.dead_body_can_take));
        p.w_u8(u8::from(self.trader.dead_body_closed));
    }

    fn state_write_alife_object(&self, p: &mut NetPacket) {
        p.w_u16(self.game_vertex_id);
        p.w_float(self.distance);
        p.w_u32(u32::from(self.direct_control));
        p.w_u32(self.level_vertex_id);
        p.w_u32(self.flags);
        p.w_string_z(&self.custom_data);
        p.w_u32(self.story_id);
        p.w_u32(self.spawn_story_id);
    }

    /// `STATE_Write` as the class `level` writes it (at `SPAWN_VERSION` = 128;
    /// unspawned `version == 0` objects write `CSE_ALifeObject` only, matching
    /// C++ `ScriptCore` parity tests).
    pub fn state_write(&self, level: Kind, p: &mut NetPacket) {
        if self.version == 0 {
            if level.is(Kind::ALifeObject) {
                self.state_write_alife_object(p);
            }
            return;
        }
        match level {
            Kind::Abstract => {}
            Kind::ALifeObject => {
                self.state_write_alife_object(p);
            }
            Kind::DynamicVisual => {
                self.state_write(Kind::Dynamic, p);
                self.write_visual(p);
            }
            Kind::Creature => {
                self.state_write(Kind::DynamicVisual, p);
                p.w_u8(self.team);
                p.w_u8(self.squad);
                p.w_u8(self.group);
                p.w_float(self.health);
                write_ids(p, &self.dynamic_out_restrictions);
                write_ids(p, &self.dynamic_in_restrictions);
                p.w_u16(self.killer_id);
                p.w_u64(self.game_death_time);
            }
            Kind::Monster => {
                self.state_write(Kind::Creature, p);
                p.w_string_z(&self.out_space_restrictors);
                p.w_string_z(&self.in_space_restrictors);
                p.w_u16(self.smart_terrain_id);
                p.w_u8(u8::from(self.task_reached));
            }
            Kind::Human => {
                self.write_trader(p);
                self.state_write(Kind::Monster, p);
            }
            Kind::Stalker => {
                self.state_write(Kind::Human, p);
                self.write_skeleton(p);
            }
            Kind::Trader => {
                self.state_write(Kind::DynamicVisual, p);
                self.write_trader(p);
            }
            Kind::MonsterBase => {
                self.state_write(Kind::Monster, p);
                self.write_skeleton(p);
                p.w_u16(self.spec_object_id);
            }
            Kind::Actor => {
                self.state_write(Kind::Creature, p);
                self.write_trader(p);
                self.write_skeleton(p);
                p.w_u16(self.holder_id);
            }
            Kind::Restrictor => {
                self.state_write(Kind::Dynamic, p);
                self.write_shapes(p);
                p.w_u8(self.restrictor_type);
            }
            Kind::LevelChanger => {
                self.state_write(Kind::Restrictor, p);
                p.w_u16(self.changer_next_graph_id);
                p.w_u32(self.changer_next_node_id);
                p.w_vec3(self.changer_next_position);
                p.w_vec3(self.changer_next_angles);
                p.w_string_z(&self.level_to_change);
                p.w_string_z(&self.level_point_to_change);
                p.w_u8(u8::from(self.silent_mode));
            }
            Kind::CustomZone => {
                self.state_write(Kind::Restrictor, p);
                p.w_float(self.max_power);
                p.w_u32(self.owner_id);
                p.w_u32(self.enabled_time);
                p.w_u32(self.disabled_time);
                p.w_u32(self.start_time_shift);
            }
            Kind::AnomalousZone => {
                self.state_write(Kind::CustomZone, p);
                p.w_float(self.offline_interactive_radius);
                p.w_u16(self.artefact_spawn_count);
                p.w_u32(self.artefact_position_offset);
            }
            Kind::ZoneVisual => {
                self.state_write(Kind::AnomalousZone, p);
                p.w_string_z(&self.visual_name);
                p.w_u8(self.visual_flags);
                p.w_string_z(&self.startup_animation);
                p.w_string_z(&self.attack_animation);
            }
            Kind::TorridZone => {
                self.state_write(Kind::CustomZone, p);
                p.w_string_z(&self.motion_name);
            }
            Kind::Group => {
                self.state_write(Kind::Dynamic, p);
                write_ids(p, &self.members);
            }
            Kind::SmartCover => {
                self.state_write(Kind::Dynamic, p);
                self.write_shapes(p);
                p.w_string_z(&self.cover_description);
                p.w_float(self.hold_position_time);
                p.w_float(self.enter_min_enemy_distance);
                p.w_float(self.exit_min_enemy_distance);
                p.w_u8(u8::from(self.is_combat_cover));
                p.w_u8(u8::from(self.can_fire));
            }
            Kind::Physic => {
                self.state_write(Kind::DynamicVisual, p);
                self.write_skeleton(p);
                p.w_u32(self.physic_type);
                p.w_float(self.mass);
                p.w_string_z(&self.fixed_bones);
            }
            Kind::Lamp => {
                self.state_write(Kind::DynamicVisual, p);
                self.write_skeleton(p);
                p.w_u32(self.color);
                p.w_float(self.brightness);
                p.w_string_z(&self.color_animator);
                p.w_float(self.range);
                p.w_u16(self.lamp_flags);
                p.w_string_z(&self.startup_animation);
                p.w_string_z(&self.fixed_bones);
                p.w_float(self.health);
                p.w_float(0.1);
                p.w_float(1.0);
                p.w_float(0.0);
                p.w_string_z("");
                p.w_string_z("");
                p.w_string_z("");
                p.w_float(1.0);
                p.w_string_z("");
                p.w_float(0.5);
                p.w_string_z("");
                p.w_float(0.0);
                p.w_float(0.0);
                p.w_float(0.0);
            }
            Kind::Helicopter => {
                self.state_write(Kind::DynamicVisual, p);
                p.w_string_z(&self.motion_name);
                self.write_skeleton(p);
                p.w_string_z(&self.startup_animation);
                p.w_string_z(&self.engine_sound);
            }
            Kind::Car => {
                self.state_write(Kind::DynamicVisual, p);
                self.write_skeleton(p);
                p.w_float(self.health);
            }
            Kind::InventoryBox => {
                self.state_write(Kind::DynamicVisual, p);
                p.w_u8(u8::from(self.can_take));
                p.w_u8(u8::from(self.closed));
                p.w_string_z(&self.tip_text);
            }
            Kind::Breakable => {
                self.state_write(Kind::DynamicVisual, p);
                p.w_float(self.health);
            }
            Kind::Climable => {
                self.state_write(Kind::Dynamic, p);
                self.write_shapes(p);
                p.w_string_z(&self.material);
            }
            Kind::Item => {
                self.state_write(Kind::DynamicVisual, p);
                p.w_float(self.condition);
                p.w_u32(self.upgrades.len() as u32);
                for u in &self.upgrades {
                    p.w_string_z(u);
                }
            }
            Kind::Weapon => {
                self.state_write(Kind::Item, p);
                p.w_u16(self.ammo_current);
                p.w_u16(self.ammo_elapsed);
                p.w_u8(self.weapon_state);
                p.w_u8(self.addon_flags);
                p.w_u8(self.ammo_type);
                p.w_u8(self.grenades_elapsed);
            }
            Kind::Ammo => {
                self.state_write(Kind::Item, p);
                p.w_u16(self.ammo_left);
            }
            Kind::Pda => {
                self.state_write(Kind::Item, p);
                p.w_u16(self.original_owner);
                p.w_string_z(&self.pda_character);
                p.w_string_z(&self.info_portion);
            }
            Kind::Document => {
                self.state_write(Kind::Item, p);
                p.w_string_z(&self.document);
            }
            Kind::Torch => {
                self.state_write(Kind::Item, p);
            }
            Kind::Dynamic
            | Kind::Crow
            | Kind::SmartZone
            | Kind::Detector
            | Kind::Artefact
            | Kind::Grenade
            | Kind::Explosive
            | Kind::Bolt
            | Kind::Outfit
            | Kind::Helmet
            | Kind::Magazined
            | Kind::MagazinedWGL
            | Kind::Shotgun
            | Kind::AutoShotgun => {
                if let Some(parent) = level.parent() {
                    self.state_write(parent, p);
                }
            }
        }
    }

    /// `UPDATE_Read` as the class `level` has it.
    pub fn update_read(&mut self, level: Kind, p: &mut NetPacket) {
        if level.is(Kind::Creature) {
            self.health = p.r_float();
            p.r_u32(); // timestamp
            p.r_u8(); // flags
            self.position = p.r_vec3();
            p.r_float(); // model yaw
            self.torso.x = p.r_float();
            self.torso.y = p.r_float();
            self.torso.z = p.r_float();
            self.team = p.r_u8();
            self.squad = p.r_u8();
            self.group = p.r_u8();
        }
        if level.is(Kind::Monster) {
            self.next_graph_id = p.r_u16();
            self.prev_graph_id = p.r_u16();
            self.distance_from_point = p.r_float();
            self.distance_to_point = p.r_float();
        }
        if level.is(Kind::Human) && self.version < 110 {
            p.r_u32();
            p.r_u32();
            p.r_u32();
        }
        if level.is(Kind::Stalker) {
            self.start_dialog = p.r_string_z();
        }
        // The actor's rest, its movement and physics state, is the online actor's own.
    }

    /// `UPDATE_Write` as the class `level` has it.
    pub fn update_write(&self, level: Kind, p: &mut NetPacket) {
        if level.is(Kind::Creature) {
            p.w_float(self.health);
            p.w_u32(0);
            p.w_u8(0);
            p.w_vec3(self.position);
            p.w_float(self.torso.x);
            p.w_float(self.torso.x);
            p.w_float(self.torso.y);
            p.w_float(self.torso.z);
            p.w_u8(self.team);
            p.w_u8(self.squad);
            p.w_u8(self.group);
        }
        if level.is(Kind::Monster) {
            p.w_u16(self.next_graph_id);
            p.w_u16(self.prev_graph_id);
            p.w_float(self.distance_from_point);
            p.w_float(self.distance_to_point);
        }
        if level.is(Kind::Stalker) {
            p.w_string_z(&self.start_dialog);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(kind: Kind) -> ServerObject {
        ServerObject::new(kind, "section", None, &|_| None)
    }

    #[test]
    fn the_classes_are_built_on_each_other() {
        for (i, kind) in KINDS.iter().enumerate() {
            assert_eq!(*kind as usize, i);
            // A base comes before what is built on it.
            assert!(kind.parent().is_none_or(|p| (p as usize) < i), "{kind:?}");
        }
        assert!(
            Kind::AutoShotgun.is(Kind::Item)
                && Kind::AutoShotgun.is(Kind::Abstract)
                && !Kind::AutoShotgun.is(Kind::Magazined)
        );
        assert!(
            Kind::Stalker.is_trader() && Kind::Actor.is_trader() && !Kind::MonsterBase.is_trader()
        );
    }

    #[test]
    fn each_class_answers_as_its_own() {
        let mut stalker = object(Kind::Stalker);
        assert!(stalker.can_switch_offline(Kind::Stalker));
        stalker.health = 0.0;
        // A dead creature stays. Asked as a plain object, its flag says it may go.
        assert!(
            !stalker.can_switch_offline(Kind::Stalker)
                && stalker.can_switch_offline(Kind::DynamicVisual)
        );
        let actor = object(Kind::Actor);
        assert!(
            actor.can_switch_online(Kind::Actor)
                && !actor.can_switch_offline(Kind::Actor)
                && actor.flags & SWITCH_OFFLINE == 0
        );
        let zone = object(Kind::AnomalousZone);
        assert!(
            !zone.used_ai_locations(Kind::AnomalousZone)
                && zone.used_ai_locations(Kind::Dynamic)
                && zone.flags & USE_SWITCHES == 0
        );
        assert!(
            !object(Kind::Bolt).can_save(Kind::Bolt) && object(Kind::Item).can_save(Kind::Item)
        );
    }

    #[test]
    fn a_state_written_is_read_back() {
        let mut item = object(Kind::Ammo);
        item.version = 128;
        item.game_vertex_id = 12;
        item.level_vertex_id = 3456;
        item.custom_data = "[spawn]\nx = 1".to_string();
        item.story_id = 77;
        item.visual_name = "ammo.ogf".to_string();
        item.condition = 0.5;
        item.add_upgrade("up_a");
        item.ammo_left = 30;
        let mut p = NetPacket::default();
        item.state_write(Kind::Ammo, &mut p);
        let mut read = object(Kind::Ammo);
        read.version = 128;
        read.state_read(Kind::Ammo, &mut p);
        assert!(!p.failed && p.r_eof());
        assert_eq!(
            (
                read.game_vertex_id,
                read.level_vertex_id,
                read.story_id,
                read.ammo_left
            ),
            (12, 3456, 77, 30)
        );
        assert_eq!(
            (
                read.custom_data.as_str(),
                read.visual_name.as_str(),
                read.condition
            ),
            ("[spawn]\nx = 1", "ammo.ogf", 0.5)
        );
        assert!(read.has_upgrade("up_a") && read.spawn_ini_stale);

        // Round-trip every server class's `state_write`/`state_read` and `update_write`/`update_read` at version 128.
        for &kind in &KINDS {
            let mut src = object(kind);
            src.version = 128;
            src.game_vertex_id = 42;
            src.level_vertex_id = 999;
            src.health = 0.75;
            src.position = Fvector::new(10.0, 2.5, -30.0);
            src.torso = Fvector::new(1.25, -0.2, 0.0);
            src.trader.money = 1234;
            src.trader.character_name = "Test".to_string();
            src.members = vec![2, 5];
            src.shapes.push(Shape {
                kind: noolith_data::game::server_entities::SpawnShapeType::Sphere,
                sphere: [1.0, 2.0, 3.0, 4.0],
                box_matrix: [0.0; 12],
            });
            src.start_dialog = "hello_dialog".to_string();
            let mut sp = NetPacket::default();
            src.state_write(kind, &mut sp);
            let mut dst = object(kind);
            dst.version = 128;
            dst.state_read(kind, &mut sp);
            assert!(
                !sp.failed && sp.r_eof(),
                "state round-trip failed for {kind:?}"
            );

            let mut up = NetPacket::default();
            src.update_write(kind, &mut up);
            dst.update_read(kind, &mut up);
            assert!(
                !up.failed && up.r_eof(),
                "update round-trip failed for {kind:?}"
            );
            if kind.is(Kind::Stalker) {
                assert_eq!(dst.trader.money, 1234);
                assert_eq!(dst.start_dialog, "hello_dialog");
                assert_eq!(dst.torso.x, 1.25);
            }
        }
    }

    #[test]
    fn terrain_masks_come_in_fours() {
        let mut masks = Vec::new();
        add_terrain_masks(&mut masks, "1,2,3,4,5,6,7,8,9");
        assert_eq!(masks, vec![[1, 2, 3, 4], [5, 6, 7, 8]]);
        masks.clear();
        add_terrain_masks(&mut masks, "1,2");
        assert_eq!(masks, vec![[255; 4]]);
        assert_eq!((atoi(" 12abc"), atoi("-7"), atoi("x")), (12, -7, 0));
    }
}
