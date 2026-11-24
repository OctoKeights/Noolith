//! The Rust half of the parity check: prints what the Rust port makes of a game
//! file in the same form as the C++ tool
//! (`Converter/Tests/NoolithParityDump.cpp`), so that the two outputs can be
//! compared byte for byte. `Rust/parity.sh` runs both over a converted game.
//!
//! It is run as `noolith-parity <dump> <argument>...`, with these dumps:
//!
//! ```text
//! ini <file.ltx>
//!     every section and line of an ini loaded from that file
//! archive <file.db>
//!     an archive's header and file table, and every file read: the CRC of what
//!     came out and whether it's the table's
//! text <file>
//!     a text file through the encodings (to UTF-8, to Windows-1251 and back)
//!     and the converter's minimal ltx reader
//! json <file.json>
//!     the JSON reader's tree for the file
//! console <file>
//!     the console after a file of commands (a user.ltx): the variables that
//!     changed, in order, and every variable as each of its readers gives it
//! scheduler <seed>
//!     the object scheduler's updates over 400 frames of a made-up level
//!     (objects registering, leaving, removing each other, updates taking time)
//! save <file>
//!     a saved game read and written again
//! lanims <lanims.xr>
//!     the light animations: their keys, and colours at times
//! gamemtl <gamemtl.xr>
//!     the game materials, their pairs and the pair table
//! senv <senvironment.xr>
//!     the sound environments and their reverb settings
//! sndenv <level.snd_env> <senvironment.xr>
//!     a level's sound environment geometry: the preset under 4000 points
//! oggs <install>
//!     the X-Ray parameters of every .ogg of an install
//! sounds <install>
//!     every .ogg of an install decoded: channels, sample rate, how many
//!     samples and their CRC
//! levelspawn <level.spawn>
//!     a level's spawn objects
//! psstatic <level.ps_static>
//!     a level's static particles
//! allspawn <all.spawn>
//!     the spawn graph's packets and the patrol paths
//! mesh <seed>
//!     a made-up mesh through tangents, appending, merging and the .nmesh and
//!     .glb writers
//! shaders <file>
//!     how each shader named in a file (one a line) blends
//! ogf <file.ogf>
//!     a model: what it is, its mesh as .nmesh, its bones' physics
//! motions <file>
//!     the motions of an .omf or .ogf, and their .nanim
//! details <level.details>
//!     the detail objects, every slot and the grass the game would put in it
//! dds <file.dds>
//!     a texture: what it is, its mips, the CRC of its pixels and of its .ntex,
//!     the role its path gives it
//! thm <file.thm>
//!     a texture's parameters
//! texture <seed>
//!     made-up DDS and THM files (every layout, cube maps, volumes, cut-off and
//!     broken ones) through the same
//! enhance <file.dds>
//!     a texture through the enhancer with the usual settings: what comes out,
//!     and what its .ntex decodes to
//! enhancer <seed>
//!     made-up images of every format through the enhancer with the settings
//!     varied (and a made-up graphics card), and their .ntex, whole and
//!     damaged, decoded
//! vfs <install>
//!     what the install is, its archives in mount order, and every file of its
//!     virtual file system: where it comes from and the CRC of what reading it
//!     gives
//! texconv <seed>
//!     a made-up install (loose .dds, .thm and textures.ltx files) through the
//!     texture conversion: everything, some of it again on top, without the
//!     enhancer, and onto an index that is already there. The report, every
//!     file written and the index each time
//! textures <install>
//!     an install's textures converted: the same
//! level <seed>
//!     a made-up install with a made-up level (vertex buffers of every layout,
//!     visuals of every kind, trees, sliding windows, collision, lights, and
//!     faults in each) read and written: what was read, every file written, and
//!     level.json
//! levels <install>
//!     every level of an install read and written: the same, without the text
//!     of level.json
//! levelai <level.ai>
//!     a level's AI graph: its vertices, and what it answers to made-up
//!     questions (the vertex at a position and near it, heights, distances,
//!     ways between vertices)
//! gct <level.gct>
//!     a level's cross table
//! gamegraph <file>
//!     the game graph (game.graph, or chunk 4 of an all.spawn): levels,
//!     vertices, edges, death points, cross tables, and ways between vertices
//! aigraphs <folder>
//!     the graphs of a converted game's folder as the game asks for them: each
//!     level's graph, cross table and id, and the game vertex at made-up
//!     positions
//! aigraph <seed>
//!     made-up level graphs of every version, cross tables and a game graph,
//!     whole and damaged, through all of the above
//! weathers <folder>
//!     a game folder's weathers: every weather's hours, the blend through a day
//!     and a half of each, the dynamic weather's chances, the ambient sets, the
//!     game clock
//! weather <seed>
//!     times, directions and the sun at made-up moments, and a made-up config
//!     folder (Call of Pripyat's style or the older games') through the above
//! planner <seed>
//!     a made-up action planner (properties, some of them changing or failing,
//!     actions with their costs) through thirty steps: updates, the world and
//!     the goal changing, actions and evaluators added and removed. The plan,
//!     what runs, and everything asked on the way
//! particles <particles.xr>
//!     a particle library: every effect and group as read, and each played for
//!     36 frames of uneven length (moved, stopped, some started again) over a
//!     floor to collide with: a CRC over every particle of every frame
//! particle <seed>
//!     hashes, colours and noise, then a made-up particles.xr (actions of every
//!     kind over domains of every kind, groups with children, faults) through
//!     the same
//! video <file>
//!     a video (.ogm): its picture through a play, at times out of order and
//!     with an alpha, whole and damaged
//! particlesgpu <particles.xr>
//!     the records the graphics card simulates a library from: its tables, a
//!     player built for every group and effect (some freed on the way),
//!     commands, and a made-up piece of level with rays into it
//! particlegpu <seed>
//!     ranges taken and given back, pool sizes, then the same for a made-up
//!     particles.xr
//! convert <seed>
//!     a made-up install (textures, models, skeletons with their physics,
//!     motions, a level, text in both encodings, files to copy, and faults in
//!     each) converted: everything, some steps for some files on top, a level
//!     by name, into an empty folder, onto manifests of every kind, and after
//!     the install changes. Each time the report, every file written, the
//!     indexes, the manifest and what it is taken for
//! conversion <install>
//!     an install converted but for its textures and levels, then a few
//!     textures and one level: the same
//! items <folder>
//!     a game folder's system.ltx: every section that is an item, with all it
//!     is read as
//! trades <folder>
//!     a game folder's trade lists (trade*.ltx): every section as a trader's
//!     buying, selling and showing terms, and prices at made-up attitudes and
//!     wear
//! upgrades <folder>
//!     a game folder's upgradable items: each one's tree, then upgrades
//!     installed one after another under both games' rules, with what they add
//!     to its settings
//! detectors <folder>
//!     a game folder's detectors and artefacts, and each detector carried for
//!     40 frames among the artefacts
//! item|trade|upgrade|detector <seed>
//!     the same over made-up configs
//! combats <folder>
//!     a game folder's immunities, bone damage scales, bone armour, outfits and
//!     everything alive: each as read, then put through made-up hits and the
//!     game's time (with the game's random numbers from a seed)
//! combat <seed>
//!     the same over a made-up config
//! zones <spawn file>
//!     every object of a spawn file: its state as an A-Life object with its
//!     shapes, and as a zone of each of the four server classes
//! zone <seed>
//!     six made-up states, each written as its classes write it for a packet
//!     version on one side of a change of the format (or cut short, or noise),
//!     read the same way
//! walks <level.ai>
//!     ten walks on a level's graph: from a vertex to one some links away (or
//!     anywhere), the way found and its corners, then step by step at a made-up
//!     speed
//! walk <seed>
//!     the same on a made-up grid of cells (holes, links missing, the ground at
//!     several heights)
//! shape <seed>
//!     a made-up restrictor (placed and turned, spheres, boxes scaled, sheared
//!     and flat) and 384 points with a tolerance: which are inside
//! news <seed>
//!     the actor's news through 40 made-up steps: added, added later, the clock
//!     going on, taken by the HUD, cleared
//! xml <file.xml>
//!     an XML file as the UI reads it: its tree, what a reader answers about
//!     it, and (under a configs folder) loaded as the game does, with its
//!     includes, narrow and wide
//! xmltext <seed>
//!     made-up XML (attributes of every form, entities, comments, CDATA, things
//!     left open) through the same
//! anomalies <folder>
//!     a game folder's anomalies: each zone section's settings, then the zone
//!     set up from a made-up spawn and run for 90 frames with made-up objects
//!     moving in and out of it (hits, pulls, lifts, effects, artefacts), and
//!     what the front end asks of it (lights, effector, power)
//! anomaly <seed>
//!     the same over made-up zone sections (every class, values of every shape,
//!     lines left out, no shapes)
//! weapons <folder>
//!     a game folder's weapons: the ballistics, the actor's accuracy, every
//!     cartridge and every weapon as read, then each weapon in hand for 50
//!     frames (the trigger, fire modes, aiming, jams, the magazine) with its
//!     shots, wear, spread and recoil, and some of its bullets flown and
//!     stopped by made-up surfaces
//! weapon <seed>
//!     the same over made-up cartridges, scopes and weapons
//! actors <folder>
//!     a game folder's actor: a new game (the settings, the character and its
//!     supplies), then 150 made-up doings (items taken, moved, used, dropped,
//!     reloading, shooting, hits, time going by, saved and read back)
//! actor <seed>
//!     the same over a made-up game and character
//! world <seed>
//!     a world's items through 80 made-up doings (levels, items placed,
//!     dropped, taken, moved, the one to pick up, saved and read back)
//! grenades <folder>
//!     a game folder's grenades: each as read, its throw wound up and let go,
//!     its blast on things around it and its fragments
//! grenade <seed>
//!     the same over made-up grenades
//! huds <folder>
//!     a game folder's hands: their model and anchors, every item's hud
//!     section, then the hands through 200 made-up doings and 150 more
//!     following an actor
//! hud <seed>
//!     the same over made-up hud sections and items
//! characters <folder>
//!     a game folder's characters and profiles as read, who each profile's
//!     choice falls on, the communities and their relations
//! character <seed>
//!     the same over made-up character files
//! dialogs <folder>
//!     a game folder's info portions and dialogs as read (the phrases from the
//!     file or the init function), then made-up talks with scripts that answer
//!     by what they are asked: who opens, what can be asked, what is said
//! dialog <seed>
//!     the same over made-up info portion and dialog files
//! tasks <folder>
//!     a game folder's task definitions as read (none in Call of Pripyat), then
//!     tasks given, set, moved on the map and updated among made-up info
//!     portions, functions and times, with everything the host is asked and
//!     told
//! task <seed>
//!     the same over a made-up task file
//! uicores <folder>
//!     a game folder's UI resources at three screen sizes: the fonts with their
//!     glyph tables and some texts' widths, every texture description, every
//!     string of the language translated, the colours, and made-up scissors and
//!     quads
//! uicore <seed>
//!     the same over made-up files
//! bindings <folder>
//!     the keys and actions by every name, a game folder's default_controls.ltx
//!     as bound, and 120 made-up bind and unbind console lines
//! binding <seed>
//!     the same over a made-up default_controls.ltx
//! window <seed>
//!     a made-up tree of windows, statics, buttons and check buttons through
//!     150 made-up doings (the mouse, keys, time, captures, options, windows
//!     moved): every message, each frame's quads and each window's state
//! control <seed>
//!     one of each control made from a made-up layout (scroll bars and view,
//!     frames, progress bar, tabs, list, edit and combo boxes, track bar,
//!     check, statics, buttons), then 220 made-up doings: every message, each
//!     frame's quads, the tree and each control's state
//! layouts <folder>
//!     a game folder's UI layouts: every node under each file's root and under
//!     those nodes, made into each of fifteen kinds of control, with the tree
//!     it came to and what it draws
//! uidialog <seed>
//!     two holders, a dialog, a script dialog with callbacks and hooks and two
//!     message boxes from made-up templates, through 160 made-up doings
//! messageboxes <folder>
//!     every template of a game folder's message_box.xml as a dialog: its tree,
//!     what it draws, and Enter and Escape pressed on it
//! keybindings <folder>
//!     the Controls tab's list of a game folder (its ui_mm_opt.xml,
//!     ui_keybinding.xml and default bindings), then 150 made-up doings: keys
//!     clicked and pressed, saved, undone
//! keybinding <seed>
//!     the same over made-up files
//! dragdrops <folder>
//!     the inventory lists of a game folder's layouts
//! dragdrop <seed>
//!     the same over made-up layouts
//! messageswnds <folder>
//!     the HUD's message list of a game folder
//! messageswnd <seed>
//!     the same over made-up files
//! mainhuds <folder>
//!     the HUD of a game folder over its actor
//! mainhud <seed>
//!     the same over a made-up layout and game
//! talkwnds <folder>
//!     the talk window of a game folder over talks of its dialogs
//! talkwnd <seed>
//!     the same over a made-up layout and made-up dialogs
//! mainmenus <folder>
//!     the main menu's sliding list of a game folder
//! mainmenu <seed>
//!     the same over a made-up layout
//! sequences <folder>
//!     every sequence of a game folder's game_tutorials.xml
//! sequence <seed>
//!     the same over made-up sequences
//! pdas <folder>
//!     the PDA of a game folder over a made-up actor
//! pda <seed>
//!     the same over made-up layouts and maps
//! actormenus <folder>
//!     the inventory of a game folder over its items, with a body, a box and a
//!     trader made up
//! actormenu <seed>
//!     the same over made-up layouts and a made-up game
//! gameuis <folder>
//!     the in-game UI of a game folder over its items, through made-up doings
//! gameui <seed>
//!     the same over made-up layouts and a made-up game
//! ppe <file.ppe>
//!     a post-process effector: its curves at times before, through and past
//!     its length, whether it loads cut short, and effectors playing it for 40
//!     frames
//! envelope <seed>
//!     a made-up envelope (keys of every shape, every way of going on before
//!     and after them) at 121 times, and a made-up .ppe through the same
//! ```

#![forbid(unsafe_code)]

use noolith_data::action_planner::{
    ActionBehaviour, ActionPlanner, PlannerAction, PlannerEvaluator, WorldProperty, WorldState,
};
use noolith_data::ai_graph::{AiGraphs, CrossTable, GameGraph, INVALID_VERTEX, LevelGraph};
use noolith_data::animation::{read_motions, write_nanim};
use noolith_data::archive::Archive;
use noolith_data::chunks::ByteReader;
use noolith_data::compression::crc32;
use noolith_data::console::Console;
use noolith_data::console::ConsoleToken;
use noolith_data::conversion::{
    ConversionOptions, DataState, STEP_ALL, STEP_ANIMATIONS, STEP_COPY, STEP_LEVELS, STEP_MODELS,
    STEP_PHYSICS, STEP_TEXT, STEP_TEXTURES, convert_install, converted_from, read_data_status,
};
use noolith_data::details::DetailData;
use noolith_data::game::actor::ActorRef;
use noolith_data::game::actor::{Actor, Item, ItemRef, Motion};
use noolith_data::game::all_spawn::AllSpawn;
use noolith_data::game::anomaly::{
    Zone, ZoneFrame, ZoneKind, ZoneObject, ZoneSettings, zone_kind_of,
};
use noolith_data::game::characters::{CharacterLibrary, Communities};
use noolith_data::game::combat::{
    Armor, ArmorFormula, BoneDamage, BoneProtections, DIFFICULTY_COUNT, Difficulty,
    EntityCondition, HIT_TYPE_COUNT, Hit, HitType, Immunities, bone_armor_hit,
    difficulty_from_name, difficulty_name, hit_type_from_name, hit_type_name, random_float,
    random_int, seed_game_random,
};
use noolith_data::game::detector::{
    ArtefactVisibility, DetectedArtefact, Detector, DetectorParams, read_artefact_detection,
};
use noolith_data::game::dialog::{Answer as TalkAnswer, Question as TalkQuestion};
use noolith_data::game::dialog::{
    DialogData, DialogHost, DialogLibrary, DialogScript, InfoPortionLibrary, NO_GOODWILL, Talk,
    TalkSignal, TalkSignals,
};
use noolith_data::game::grenade::{
    GrenadeParams, GrenadeThrow, grenade_blast, grenade_fragments, grenade_velocity,
};
use noolith_data::game::items::NO_SLOT;
use noolith_data::game::items::{ItemCatalogue, ItemKind};
use noolith_data::game::level_walker::LevelWalker;
use noolith_data::game::news::{GameNews, GameNewsType, NewsLog};
use noolith_data::game::player_hud::{HudItemDesc, PlayerHud};
use noolith_data::game::post_process::{
    Envelope, PostProcessAnimation, PostProcessEffectors, PostProcessInfo,
};
use noolith_data::game::server_entities::{
    AlifeObjectState, ShapeError, SpawnShape, SpawnShapeType, ZoneEntity, ZoneSpawnState,
    read_alife_object_state, read_shapes, read_zone_spawn_state,
};
use noolith_data::game::shapes::RestrictorShapes;
use noolith_data::game::tasks::{
    GameTask, NO_TASK_OBJECT, TaskHost, TaskManager, TaskObjective, TaskRef, TaskState, TaskType,
};
use noolith_data::game::trade::{NO_TRADE_GOODWILL, TradeDeal, TradeParameters, trade_price};
use noolith_data::game::upgrades::{Upgrade, UpgradeManager};
use noolith_data::game::weapon::{
    ActorAccuracyParams, BallisticsConfig, Bullet, CameraRecoil, CartridgeParams, FireContext,
    ShooterState, Shot, Weapon, WeaponFrame, WeaponParams, actor_accuracy,
};
use noolith_data::game::world::{World, WorldItem};
use noolith_data::game_materials::{GameMaterial, GameMaterialLibrary};
use noolith_data::ini::{NoFiles, get_item, item_count};
use noolith_data::json::{Json, JsonValue, json_escape, parse_json, read_text_file};
use noolith_data::level::{list_levels, read_level, write_level};
use noolith_data::level_spawn::{read_level_spawn, read_static_particles};
use noolith_data::light_animations::LightAnimationLibrary;
use noolith_data::ltx::Ltx;
use noolith_data::mesh::{
    Mesh, MeshBone, MeshMaterial, NMESH_FLAG_VERTEX_COLOR, NmeshSection, NmeshSkin, NmeshVertex,
    blend_mode_from_shader, compute_bounds, compute_tangents, shader_blend_from_shader, write_glb,
    write_nmesh,
};
use noolith_data::ogf::{read_ogf, read_ogf_physics};
use noolith_data::particles::{
    PAction, PVec, ParticleLibrary, ParticlePlayer, ParticleRandom, particle_child_seed,
    particle_color, particle_fractal_sum3, particle_hash, particle_item_seed,
    particle_noise_gradients, particle_noise_permutation, particle_noise3,
};
use noolith_data::particles_gpu::{
    ParticleAllocators, ParticleCollisionRegion, ParticleCollisionTables, ParticlePlayerLayout,
    RangeAllocator, append_collision_region, build_particle_player, build_particle_tables,
    free_particle_player, pack_particle_command, particle_pool_size, region_ray_pick,
};
use noolith_data::paths::{lexically_relative, path_from_utf8, path_to_utf8};
use noolith_data::saved_game::SavedGame;
use noolith_data::scheduler::{ObjectScheduler, Scheduled};
use noolith_data::sound::{decode_ogg, read_ogg_params};
use noolith_data::sound_environment::{
    SoundEnvironmentGeometry, SoundEnvironmentLibrary, to_reverb,
};
use noolith_data::text::{
    atof, cp1251_to_utf8, format_g, from_game_bytes, is_valid_utf8, lower, to_game_bytes, to_utf8,
    utf8_to_cp1251,
};
use noolith_data::texture::{
    NTEX_VERSION, NtexMip, PixelFormat, TextureImage, TextureKind, TextureRole, guess_texture_role,
    is_srgb_role, mip_data_size, read_dds, read_thm, write_ntex,
};
use noolith_data::texture_conversion::{TextureConversionOptions, convert_textures};
use noolith_data::texture_enhance::{
    GpuTextureJob, GpuTextureResult, TextureEnhanceOptions, decode_ntex, enhance_texture,
};
use noolith_data::ui::actor_menu::{ActorMenu, ActorMenuExt, SearchPartner, TradePartner};
use noolith_data::ui::controls::*;
use noolith_data::ui::core::UiRef;
use noolith_data::ui::core::load_ui;
use noolith_data::ui::core::{
    Context as UiContext, DrawQuad, FileSystem as UiFileSystem, Rect as UiRect, StringTable,
    Vec2 as UiVec2, color_a, color_b, color_g, color_r, disk_file_system,
};
use noolith_data::ui::dialog::DialogWnd;
use noolith_data::ui::dialog::{
    DialogExt, DialogHolder, MessageBoxEx, MessageBoxExt, ScriptWnd, ScriptWndExt,
    current_dialog_holder, dialog_construct, dialog_on_destroy, dialog_on_keyboard_action,
    dialog_show, set_current_dialog_holder,
};
use noolith_data::ui::drag_drop::{
    CellItemData, CellItemExt, DragDropListExt, Vec2i, cell_item_construct, cell_item_draw,
    cell_item_on_destroy, cell_item_on_mouse_action, cell_item_update, drag_item, drag_target,
    draw_drag_item, end_drag, update_drag,
};
use noolith_data::ui::game::GameUi;
use noolith_data::ui::hud::{Hud, HudExt};
use noolith_data::ui::input::{
    KeyBindings, all_keys, key_code_from_name, key_display_name, key_name_from_code,
};
use noolith_data::ui::key_binding::{EditKeyBindExt, KeyBinding, KeyBindingExt, SharedBindings};
use noolith_data::ui::main_menu::{MMShniaga, MainMenu, MenuGameState, PageId, ShniagaExt};
use noolith_data::ui::messages::{MessagesWnd, MessagesWndExt};
use noolith_data::ui::pda::{MapSpot, MapWndExt, PdaWnd, PdaWndExt, TaskView};
use noolith_data::ui::sequencer::Sequencer;
use noolith_data::ui::talk::TalkRef;
use noolith_data::ui::talk::{TalkSession, TalkWnd, TalkWndExt};
use noolith_data::ui::window::StaticData;
use noolith_data::ui::window::{
    Alignment, Button, Button3t, Button3tExt, ButtonExt, CheckButton, CheckButtonExt, PlainWindow,
    S_HIGHLIGHTED, Static, StaticExt, TextAlign, VTextAlign, Window, WindowBase, WindowExt, Wnd,
    WndCallback, data as window_data, make as make_window, msg as ui_msg, options_is_group_changed,
    options_save_backup_values, options_save_values, options_send_message_to_group,
    options_set_current_values, options_undo_group, window_destroy, window_send_message,
    with_text_of,
};
use noolith_data::ui::xml::{XmlNode, XmlReader, correct_xml_name, parse_xml};
use noolith_data::ui::xml_init;
use noolith_data::video::TheoraVideo;
use noolith_data::weather::{
    WeatherConfigs, WeatherCycle, WeatherKey, WeatherMix, WeatherVec3, direction_from_hp,
    dynamic_sun_direction, parse_game_time, pick_dynamic_weather, weather_hour_changed,
    weather_time_weight,
};
use noolith_data::{Ini, Vfs, VfsSource, identify_install};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

fn escape(text: &str, out: &mut Vec<u8>) {
    for b in to_game_bytes(text) {
        match b {
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\\' => out.extend_from_slice(b"\\\\"),
            _ => out.push(b),
        }
    }
}

fn dump_ini(path: &str) -> Vec<u8> {
    let ini = Ini::load_file(path);
    let mut out = Vec::new();
    out.extend_from_slice(format!("sections {}\n", ini.section_count()).as_bytes());
    for section in ini.sections() {
        out.push(b'[');
        escape(&section.name, &mut out);
        out.extend_from_slice(format!("] {}\n", section.data.len()).as_bytes());
        for item in &section.data {
            escape(&item.name, &mut out);
            if item.has_value {
                out.push(b'=');
                escape(&item.value, &mut out);
            }
            out.push(b'\n');
        }
    }
    out
}

fn dump_archive(path: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let Ok(archive) = Archive::open(std::path::Path::new(path)) else {
        out.extend_from_slice(b"cannot be opened\n");
        return out;
    };
    out.extend_from_slice(format!("encoding {}\n", archive.encoding().as_str()).as_bytes());
    out.extend_from_slice(b"header ");
    escape(archive.header_text(), &mut out);
    out.extend_from_slice(b"\nentry_point ");
    escape(archive.entry_point(), &mut out);
    out.extend_from_slice(format!("\nauto_load {}\n", archive.auto_load() as u8).as_bytes());
    out.extend_from_slice(format!("entries {}\n", archive.entries().len()).as_bytes());
    for entry in archive.entries() {
        escape(&entry.name, &mut out);
        out.extend_from_slice(
            format!(
                "\t{}\t{}\t{:08x}\t{}\t",
                entry.size_real, entry.size_compressed, entry.crc, entry.offset
            )
            .as_bytes(),
        );
        match archive.read(entry) {
            Ok(read) => out.extend_from_slice(
                format!("{:08x} {}\n", crc32(&read.data), u8::from(read.crc_matches)).as_bytes(),
            ),
            Err(_) => out.extend_from_slice(b"unreadable\n"),
        }
    }
    out
}

/// A Unicode string's bytes, escaped as the C++ escapes its UTF-8.
fn escape_utf8(text: &str, out: &mut Vec<u8>) {
    for &b in text.as_bytes() {
        match b {
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\\' => out.extend_from_slice(b"\\\\"),
            _ => out.push(b),
        }
    }
}

fn dump_text(path: &str) -> Vec<u8> {
    let raw = std::fs::read(path).unwrap_or_default();
    let utf8 = to_utf8(&raw);
    let cp1251 = utf8_to_cp1251(utf8.as_bytes());
    let mut out = Vec::new();
    out.extend_from_slice(format!("valid {}\n", is_valid_utf8(&raw) as u8).as_bytes());
    out.extend_from_slice(
        format!("utf8 {} {:08x}\n", utf8.len(), crc32(utf8.as_bytes())).as_bytes(),
    );
    out.extend_from_slice(format!("cp1251 {} {:08x}\n", cp1251.len(), crc32(&cp1251)).as_bytes());
    out.extend_from_slice(
        format!("back {:08x}\n", crc32(cp1251_to_utf8(&cp1251).as_bytes())).as_bytes(),
    );
    out.extend_from_slice(
        format!("escaped {:08x}\n", crc32(json_escape(&utf8).as_bytes())).as_bytes(),
    );
    let ltx = Ltx::new(&utf8);
    out.extend_from_slice(format!("sections {}\n", ltx.sections().len()).as_bytes());
    for (name, section) in ltx.sections() {
        out.push(b'[');
        escape_utf8(name, &mut out);
        out.extend_from_slice(format!("] {}\n", section.len()).as_bytes());
        for (key, value) in section {
            escape_utf8(key, &mut out);
            out.push(b'=');
            escape_utf8(value, &mut out);
            out.push(b'\n');
        }
    }
    out
}

fn dump_json_value(value: &JsonValue, depth: usize, out: &mut Vec<u8>) {
    out.extend(std::iter::repeat_n(b' ', depth));
    out.extend_from_slice(format!("{}-{} ", value.span.start, value.span.end).as_bytes());
    match &value.value {
        Json::Null => out.extend_from_slice(b"null\n"),
        Json::Bool(boolean) => out.extend_from_slice(if *boolean { b"true\n" } else { b"false\n" }),
        Json::Number(number) => {
            out.extend_from_slice(format!("number {:016x}\n", number.to_bits()).as_bytes())
        }
        Json::String(text) => {
            out.extend_from_slice(b"string ");
            escape_utf8(text, out);
            out.push(b'\n');
        }
        Json::Array(items) => {
            out.extend_from_slice(format!("array {}\n", items.len()).as_bytes());
            for item in items {
                dump_json_value(item, depth + 1, out);
            }
        }
        Json::Object(members) => {
            out.extend_from_slice(format!("object {}\n", members.len()).as_bytes());
            for (name, member) in members {
                out.extend(std::iter::repeat_n(b' ', depth + 1));
                escape_utf8(name, out);
                out.extend_from_slice(b":\n");
                dump_json_value(member, depth + 2, out);
            }
        }
    }
}

fn dump_json(path: &str) -> Vec<u8> {
    let Some(root) = parse_json(&read_text_file(Path::new(path))) else {
        return b"not JSON\n".to_vec();
    };
    let mut out = Vec::new();
    dump_json_value(&root, 0, &mut out);
    out
}

fn dump_console(path: &str) -> Vec<u8> {
    let mut console = Console::new();
    let changed = Rc::new(RefCell::new(String::new()));
    let log = changed.clone();
    console.on_changed = Some(Box::new(move |name| {
        *log.borrow_mut() += &format!("changed {name}\n")
    }));
    console.load_text(&read_text_file(Path::new(path)));
    let mut out = changed.borrow().clone();
    out += &console.save_text();
    let g = |value: f32| format_g(f64::from(value), 6);
    for (name, variable) in console.variables() {
        let (f, fmin, fmax) = console.float_range(name);
        let (i, imin, imax) = console.int_range(name);
        out += &format!(
            "{name} {} {} {} {} {i} {imin} {imax} {} {}\n",
            variable.kind as i32,
            g(f),
            g(fmin),
            g(fmax),
            console.get_bool(name) as u8,
            console.get_token_id(name)
        );
    }
    out.into_bytes()
}

fn dump_scheduler(seed: &str) -> Vec<u8> {
    let mut state: u32 = seed.parse().unwrap_or(0);
    let mut next = move || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state >> 8
    };
    let kinds: Vec<Scheduled> = (0..40)
        .map(|_| {
            let t_min = 20 + next() % 200;
            let t_max = 100 + next() % 2000;
            Scheduled {
                t_min,
                t_max,
                scale: (next() % 1000) as f32 / 400.0,
            }
        })
        .collect();
    let mut alive = vec![true; 40];
    let mut scheduler = ObjectScheduler::new();
    let fake_clock = Rc::new(Cell::new(0.0f64));
    let clock = fake_clock.clone();
    scheduler.clock = Some(Box::new(move || clock.get()));
    for id in 0..40 {
        scheduler.register(id, 0);
    }
    let mut out = String::new();
    for frame in 1..=400u32 {
        let time = frame * 16;
        scheduler.begin_step(time);
        loop {
            let due = scheduler.next_due(&mut |id, scheduled| {
                if !alive[id as usize] {
                    return false;
                }
                *scheduled = kinds[(id % 40) as usize];
                true
            });
            let Some((id, dt)) = due else { break };
            out += &format!("{time} {id} {dt}\n");
            fake_clock.set(fake_clock.get() + f64::from(next() % 5) * 0.75);
            match next() % 16 {
                0 => scheduler.unregister(id),
                1 => scheduler.unregister((id + 1) % alive.len() as u32),
                2 => {
                    alive.push(true);
                    scheduler.register(alive.len() as u32 - 1, time);
                }
                3 => {
                    let other = (id as usize + 7) % alive.len();
                    alive[other] = false;
                }
                _ => {}
            }
        }
        let updated = scheduler.end_step();
        out += &format!(
            "frame {time}: {updated} updated, {} queued, load {:08x}\n",
            scheduler.count(),
            scheduler.load().to_bits()
        );
    }
    out.into_bytes()
}

fn dump_save(path: &str) -> Vec<u8> {
    let mut save = SavedGame::default();
    if !save.read(Path::new(path)) {
        return b"not a saved game\n".to_vec();
    }
    save.to_json().into_bytes()
}

/// A float as its bits, so the two programs agree to the last one.
fn bits(value: f32) -> String {
    format!("{:08x}", value.to_bits())
}

fn dump_lanims(path: &str) -> Vec<u8> {
    let mut library = LightAnimationLibrary::default();
    if !library.load(&std::fs::read(path).unwrap_or_default()) {
        return b"not light animations\n".to_vec();
    }
    let mut out = format!("items {}\n", library.items().len()).into_bytes();
    for item in library.items() {
        escape(&item.name, &mut out);
        out.extend_from_slice(
            format!(
                " {} {} {}\n",
                bits(item.fps),
                item.frame_count,
                item.keys.len()
            )
            .as_bytes(),
        );
        for (frame, color) in &item.keys {
            out.extend_from_slice(format!(" {frame} {color:08x}\n").as_bytes());
        }
        out.extend_from_slice(b" at");
        for step in -2..40 {
            out.extend_from_slice(
                format!(" {:08x}", item.calculate(step as f32 * 0.37)).as_bytes(),
            );
        }
        let rgba = item.color(1.5);
        out.extend_from_slice(
            format!(
                "\n color {} {} {} {}\n",
                bits(rgba[0]),
                bits(rgba[1]),
                bits(rgba[2]),
                bits(rgba[3])
            )
            .as_bytes(),
        );
    }
    out
}

fn dump_game_materials(path: &str) -> Vec<u8> {
    let mut library = GameMaterialLibrary::default();
    let mut out = Vec::new();
    if let Err(error) = library.load(&std::fs::read(path).unwrap_or_default()) {
        out.extend_from_slice(format!("error {error}\n").as_bytes());
    }
    let index = |found: Option<usize>| {
        found
            .map(|i| i.to_string())
            .unwrap_or_else(|| "-1".to_string())
    };
    out.extend_from_slice(format!("materials {}\n", library.materials().len()).as_bytes());
    for m in library.materials() {
        out.extend_from_slice(format!("{} ", m.id).as_bytes());
        escape(&m.name, &mut out);
        out.extend_from_slice(format!(" {:08x}", m.flags).as_bytes());
        for f in [
            m.friction,
            m.damping,
            m.flotation,
            m.sound_occlusion,
            m.shoot_factor,
            m.bounce_damage_factor,
            m.vis_transparency,
            m.injurious_speed,
            m.density_factor,
        ] {
            out.extend_from_slice(format!(" {}", bits(f)).as_bytes());
        }
        out.extend_from_slice(
            format!(
                " {} {}\n",
                index(library.index_of(&m.name)),
                index(library.index_of_id(m.id))
            )
            .as_bytes(),
        );
    }
    out.extend_from_slice(format!("pairs {}\n", library.pairs().len()).as_bytes());
    for p in library.pairs() {
        out.extend_from_slice(format!("{} {}\n", p.mtl0, p.mtl1).as_bytes());
        for list in [
            &p.step_sounds,
            &p.breaking_sounds,
            &p.collide_sounds,
            &p.collide_particles,
            &p.collide_marks,
        ] {
            out.extend_from_slice(format!(" {}:", list.len()).as_bytes());
            for item in list {
                out.push(b' ');
                escape(item, &mut out);
            }
            out.push(b'\n');
        }
    }
    let count = library.materials().len();
    for a in 0..count {
        out.extend_from_slice(b"table");
        for b in 0..count {
            match library.pair(a, b) {
                Some(pair) => out.extend_from_slice(
                    format!(
                        " {}",
                        library
                            .pairs()
                            .iter()
                            .position(|other| std::ptr::eq(other, pair))
                            .unwrap_or(0)
                    )
                    .as_bytes(),
                ),
                None => out.extend_from_slice(b" -"),
            }
        }
        out.push(b'\n');
    }
    out
}

fn dump_sound_environments(path: &str) -> Vec<u8> {
    let mut library = SoundEnvironmentLibrary::default();
    let mut out = Vec::new();
    if let Err(error) = library.load(&std::fs::read(path).unwrap_or_default()) {
        out.extend_from_slice(format!("error {error}\n").as_bytes());
    }
    out.extend_from_slice(format!("environments {}\n", library.environments().len()).as_bytes());
    for e in library.environments() {
        escape(&e.name, &mut out);
        out.extend_from_slice(
            format!(
                " {}",
                library.index_of(&e.name).map(|i| i as i64).unwrap_or(-1)
            )
            .as_bytes(),
        );
        for f in [
            e.room,
            e.room_hf,
            e.room_rolloff_factor,
            e.decay_time,
            e.decay_hf_ratio,
            e.reflections,
            e.reflections_delay,
            e.reverb,
            e.reverb_delay,
            e.environment_size,
            e.environment_diffusion,
            e.air_absorption_hf,
        ] {
            out.extend_from_slice(format!(" {}", bits(f)).as_bytes());
        }
        let r = to_reverb(e);
        out.extend_from_slice(format!("\n reverb {}", r.silent as u8).as_bytes());
        for f in [
            r.density,
            r.diffusion,
            r.gain,
            r.gain_hf,
            r.decay_time,
            r.decay_hf_ratio,
            r.reflections_gain,
            r.reflections_delay,
            r.late_gain,
            r.late_delay,
            r.air_absorption_gain_hf,
            r.room_rolloff_factor,
        ] {
            out.extend_from_slice(format!(" {}", bits(f)).as_bytes());
        }
        out.push(b'\n');
    }
    out
}

fn dump_sound_environment_geometry(path: &str, library_path: &str) -> Vec<u8> {
    let mut library = SoundEnvironmentLibrary::default();
    let mut geometry = SoundEnvironmentGeometry::default();
    let mut out = String::new();
    let loaded = library
        .load(&std::fs::read(library_path).unwrap_or_default())
        .and_then(|_| geometry.load(&std::fs::read(path).unwrap_or_default(), &library));
    if let Err(error) = loaded {
        out += &format!("error {error}\n");
    }
    out += &format!(
        "triangles {}{}\n",
        geometry.triangle_count(),
        if geometry.is_empty() { " empty" } else { "" }
    );
    // Points over a box of -50..250 m around the origin, from a fixed sequence.
    let mut state = 12345u32;
    let mut next = move || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) as f32 / 16_777_216.0
    };
    for i in 0..4000 {
        let p = [
            next() * 30000.0 - 5000.0,
            next() * 30000.0 - 5000.0,
            next() * 6000.0 - 1000.0,
        ];
        out += &geometry
            .query(p)
            .map(|index| index as i64)
            .unwrap_or(-1)
            .to_string();
        out.push(if i % 40 == 39 { '\n' } else { ' ' });
    }
    out.into_bytes()
}

fn dump_ogg_params(folder: &str) -> Vec<u8> {
    let Some(install) = identify_install(Path::new(folder)) else {
        return b"not an install\n".to_vec();
    };
    let mut out = Vec::new();
    let Ok(vfs) = Vfs::new(&install) else {
        return b"no game data\n".to_vec();
    };
    for (path, file) in vfs.files() {
        if !path.ends_with(".ogg") {
            continue;
        }
        let Ok(data) = vfs.read(file) else {
            return b"no game data\n".to_vec();
        };
        let params = read_ogg_params(&data);
        escape(path, &mut out);
        out.extend_from_slice(
            format!(
                " {} {} {} {} {} {}\n",
                params.from_file as u8,
                bits(params.min_dist),
                bits(params.max_dist),
                bits(params.base_volume),
                params.game_type,
                bits(params.max_ai_dist)
            )
            .as_bytes(),
        );
    }
    out
}

fn dump_sounds(folder: &str) -> Vec<u8> {
    let Some(install) = identify_install(Path::new(folder)) else {
        return b"not an install\n".to_vec();
    };
    let mut out = Vec::new();
    let Ok(vfs) = Vfs::new(&install) else {
        return b"no game data\n".to_vec();
    };
    for (path, file) in vfs.files() {
        if !path.ends_with(".ogg") {
            continue;
        }
        let Ok(data) = vfs.read(file) else {
            out.extend_from_slice(b"no game data\n");
            return out;
        };
        escape(path, &mut out);
        match decode_ogg(&data) {
            Ok(sound) => {
                let bytes: Vec<u8> = sound
                    .samples
                    .iter()
                    .flat_map(|sample| sample.to_le_bytes())
                    .collect();
                out.extend_from_slice(
                    format!(
                        " {} {} {}:{:08x}\n",
                        sound.channels,
                        sound.sample_rate,
                        sound.samples.len(),
                        crc32(&bytes)
                    )
                    .as_bytes(),
                );
            }
            Err(error) => out.extend_from_slice(format!(" error {error}\n").as_bytes()),
        }
    }
    out
}

fn crc_of(data: &[u8]) -> String {
    format!("{}:{:08x}", data.len(), crc32(data))
}

fn dump_level_spawn(path: &str) -> Vec<u8> {
    let objects = read_level_spawn(&std::fs::read(path).unwrap_or_default());
    let mut out = format!("objects {}\n", objects.len()).into_bytes();
    for o in &objects {
        escape(&o.section, &mut out);
        out.push(b' ');
        escape(&o.name, &mut out);
        out.extend_from_slice(format!(" {} {} {}", o.version, o.id, o.parent).as_bytes());
        for f in o.position.iter().chain(&o.angles) {
            out.extend_from_slice(format!(" {}", bits(*f)).as_bytes());
        }
        out.extend_from_slice(b"\n ");
        for f in o.transform {
            out.extend_from_slice(format!(" {}", bits(f)).as_bytes());
        }
        out.extend_from_slice(
            format!("\n  state {} strings {}", crc_of(&o.state), o.strings.len()).as_bytes(),
        );
        for text in &o.strings {
            out.extend_from_slice(b" |");
            escape(text, &mut out);
        }
        out.push(b'\n');
    }
    out
}

fn dump_static_particles(path: &str) -> Vec<u8> {
    let particles = read_static_particles(&std::fs::read(path).unwrap_or_default());
    let mut out = format!("particles {}\n", particles.len()).into_bytes();
    for p in &particles {
        escape(&p.effect, &mut out);
        for f in p.transform {
            out.extend_from_slice(format!(" {}", bits(f)).as_bytes());
        }
        out.push(b'\n');
    }
    out
}

fn dump_all_spawn(path: &str) -> Vec<u8> {
    let mut spawn = AllSpawn::default();
    if !spawn.read(&std::fs::read(path).unwrap_or_default()) {
        return b"not a spawn file\n".to_vec();
    }
    let h = spawn.header();
    let mut out = format!(
        "version {} spawns {} levels {} guids {} {}\n",
        h.version,
        h.spawn_count,
        h.level_count,
        crc_of(&h.guid),
        crc_of(&h.graph_guid)
    )
    .into_bytes();
    out.extend_from_slice(
        format!(
            "graph {} artefacts {}\nspawns {}\n",
            crc_of(spawn.game_graph()),
            crc_of(spawn.artefact_spawns()),
            spawn.spawns().len()
        )
        .as_bytes(),
    );
    for s in spawn.spawns() {
        let e = &s.entity;
        out.extend_from_slice(format!("{} ", s.id).as_bytes());
        escape(&e.section, &mut out);
        out.push(b' ');
        escape(&e.name, &mut out);
        for v in [
            u32::from(e.game_id),
            u32::from(e.rp),
            u32::from(e.respawn_time),
            u32::from(e.id),
            u32::from(e.parent),
            u32::from(e.phantom),
            u32::from(e.flags),
            u32::from(e.version),
            u32::from(e.game_type),
            u32::from(e.script_version),
            u32::from(e.spawn_id),
        ] {
            out.extend_from_slice(format!(" {v}").as_bytes());
        }
        for f in e.position.iter().chain(&e.angles) {
            out.extend_from_slice(format!(" {}", bits(*f)).as_bytes());
        }
        let found = spawn.find(s.id).is_some_and(|found| std::ptr::eq(found, s));
        out.extend_from_slice(
            format!(
                " {} {} {} {}",
                crc_of(&e.client_data),
                crc_of(&e.state),
                crc_of(&e.update),
                found as u8
            )
            .as_bytes(),
        );
        for child in &s.children {
            out.extend_from_slice(format!(" {}*{}", child.0, bits(child.1)).as_bytes());
        }
        out.push(b'\n');
    }
    out.extend_from_slice(b"roots");
    for id in spawn.roots() {
        out.extend_from_slice(format!(" {id}").as_bytes());
    }
    let mut state = 4242u32;
    let mut random = |sum: f32| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        sum * ((state >> 8) as f32 / 16_777_216.0)
    };
    out.extend_from_slice(b"\nnew game");
    for id in spawn.new_game_spawns(&mut random) {
        out.extend_from_slice(format!(" {id}").as_bytes());
    }
    out.extend_from_slice(format!("\npatrols {}\n", spawn.patrols().len()).as_bytes());
    for (name, p) in spawn.patrols() {
        escape(name, &mut out);
        out.extend_from_slice(format!(" {} {}\n", p.points.len(), p.links.len()).as_bytes());
        for point in &p.points {
            out.push(b' ');
            escape(&point.name, &mut out);
            out.extend_from_slice(
                format!(
                    " {} {} {} {} {} {}\n",
                    bits(point.position[0]),
                    bits(point.position[1]),
                    bits(point.position[2]),
                    point.flags,
                    point.level_vertex,
                    point.game_vertex
                )
                .as_bytes(),
            );
        }
        for link in &p.links {
            out.extend_from_slice(
                format!("  {}>{} {}\n", link.from, link.to, bits(link.weight)).as_bytes(),
            );
        }
    }
    out
}

fn dump_mesh(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(
            state
                .get()
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223),
        );
        state.get() >> 8
    };
    let unit = || (next() % 2001) as f32 / 1000.0 - 1.0;
    let shaders = [
        "models\\model",
        "def_shaders\\def_aref",
        "glass",
        "effects\\glow",
        "mod\\thing",
    ];
    let make = |skinned: bool| {
        let mut mesh = Mesh::default();
        let vertices = 3 + next() % 40;
        for _ in 0..vertices {
            let mut v = NmeshVertex::default();
            for value in &mut v.position {
                *value = unit() * 500.0;
            }
            let n = [unit(), unit(), unit()];
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            v.normal = if length > 0.001 {
                n.map(|c| c / length)
            } else {
                [0.0, 0.0, 1.0]
            };
            v.uv0 = [unit() * 4.0, unit() * 4.0];
            v.uv1 = v.uv0;
            for value in &mut v.color {
                *value = next() as u8;
            }
            mesh.vertices.push(v);
            if skinned {
                mesh.skin.push(NmeshSkin {
                    bones: [(next() % 8) as u16, 1, 0, 0],
                    weights: [200, 55, 0, 0],
                });
            }
        }
        let sections = 1 + next() % 3;
        for _ in 0..sections {
            let first = mesh.indices.len() as u32;
            let triangles = 1 + next() % 12;
            for _ in 0..triangles * 3 {
                mesh.indices.push(next() % vertices);
            }
            let shader = shaders[(next() % 5) as usize];
            let textures = format!("textures/t{},levels/x/lmap#1", next() % 3);
            let material = MeshMaterial {
                shader: shader.to_string(),
                textures,
                blend: blend_mode_from_shader(shader),
                flags: next() % 2,
            };
            let material_index = mesh.add_material(&material);
            mesh.sections.push(NmeshSection {
                first_index: first,
                index_count: triangles * 3,
                material_index,
            });
        }
        if skinned {
            mesh.bones.push(MeshBone {
                name: "root".to_string(),
                position: [0.0, 5.0, 0.0],
                ..MeshBone::default()
            });
        }
        mesh.flags = if next() % 2 != 0 {
            NMESH_FLAG_VERTEX_COLOR
        } else {
            0
        };
        mesh
    };
    let mut mesh = make(false);
    let mut out = String::new();
    let mut report = |what: &str, m: &Mesh| {
        let (min, max) = compute_bounds(m);
        out += &format!(
            "{what} {} {} {} {} nmesh {} glb {} bounds {} {}\n",
            m.vertices.len(),
            m.triangle_count(),
            m.sections.len(),
            m.materials.len(),
            crc_of(&write_nmesh(m)),
            crc_of(&write_glb(m)),
            bits(min[0]),
            bits(max[2])
        );
    };
    report("made", &mesh);
    compute_tangents(&mut mesh);
    report("tangents", &mesh);
    mesh.append(&make(false));
    mesh.append(&make(true));
    mesh.append(&make(false));
    report("appended", &mesh);
    mesh.merge_sections();
    compute_tangents(&mut mesh);
    report("merged", &mesh);
    report("empty", &Mesh::default());
    out.into_bytes()
}

fn dump_shaders(path: &str) -> Vec<u8> {
    let text = from_game_bytes(&std::fs::read(path).unwrap_or_default());
    let mut out = Vec::new();
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    for name in lines {
        let blend = shader_blend_from_shader(name);
        escape(name, &mut out);
        out.extend_from_slice(format!(" {} {}\n", blend.blend as u32, blend.flags).as_bytes());
    }
    out
}

/// The part of a path the game would know a texture by: from its "textures" or
/// "levels" folder.
fn texture_game_path(path: &str) -> &str {
    match path.rfind("/textures/").or_else(|| path.rfind("/levels/")) {
        Some(at) => &path[at + 1..],
        None => path,
    }
}

fn dump_texture_image(file: &[u8], game_path: &str, out: &mut Vec<u8>) {
    let image = match read_dds(file) {
        Ok(image) => image,
        Err(error) => {
            out.extend_from_slice(b"error ");
            escape(&error.to_string(), out);
            out.push(b'\n');
            return;
        }
    };
    out.extend_from_slice(
        format!(
            "{} {} {} {} {} {} {} {} ",
            image.format.name(),
            image.kind.name(),
            image.width,
            image.height,
            image.depth,
            image.faces,
            image.mips.len(),
            image.has_alpha as u8
        )
        .as_bytes(),
    );
    escape(&image.source_format, out);
    out.extend_from_slice(format!(" {}:{:08x}\n", image.data.len(), crc32(&image.data)).as_bytes());
    for mip in &image.mips {
        out.extend_from_slice(
            format!(
                " {} {} {} {}\n",
                mip.width, mip.height, mip.depth, mip.data_size
            )
            .as_bytes(),
        );
    }
    let role = guess_texture_role(game_path, None, image.kind);
    let ntex = write_ntex(&image, role);
    out.extend_from_slice(
        format!(
            " role {} {} ntex {}:{:08x}\n",
            role.name(),
            is_srgb_role(role) as u8,
            ntex.len(),
            crc32(&ntex)
        )
        .as_bytes(),
    );
}

fn dump_texture_params(file: &[u8], game_path: &str, out: &mut Vec<u8>) {
    let Some(params) = read_thm(file) else {
        out.extend_from_slice(b"not a thm\n");
        return;
    };
    out.extend_from_slice(
        format!(
            "type {} bump ",
            params
                .thm_type
                .map_or("none".to_string(), |kind| kind.to_string())
        )
        .as_bytes(),
    );
    escape(&params.bump_name, out);
    out.extend_from_slice(b" detail ");
    escape(&params.detail_name, out);
    out.extend_from_slice(format!(" {} usage ", bits(params.detail_scale)).as_bytes());
    escape(&params.detail_usage, out);
    out.extend_from_slice(
        format!(
            " material {}",
            params.material.map_or("none".to_string(), bits)
        )
        .as_bytes(),
    );
    out.extend_from_slice(
        format!(
            " role {}\n",
            guess_texture_role(game_path, Some(&params), TextureKind::Texture2D).name()
        )
        .as_bytes(),
    );
}

fn dump_dds(path: &str) -> Vec<u8> {
    let mut out = Vec::new();
    dump_texture_image(
        &std::fs::read(path).unwrap_or_default(),
        texture_game_path(path),
        &mut out,
    );
    out
}

fn dump_thm(path: &str) -> Vec<u8> {
    let mut out = Vec::new();
    dump_texture_params(
        &std::fs::read(path).unwrap_or_default(),
        texture_game_path(path),
        &mut out,
    );
    out
}

fn dump_texture(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(
            state
                .get()
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223),
        );
        state.get() >> 8
    };
    let names = [
        "textures\\wood\\wood_board1.dds",
        "textures\\wood\\wood_board1_bump.dds",
        "textures\\wood\\wood_board1_bump#.dds",
        "levels\\zaton\\lmap#1_1.dds",
        "levels/zaton/terrain/terrain_zaton_mask.dds",
        "Textures\\Sky\\sky_9_cube.dds",
        "textures\\ui\\ui_common.dds",
        "textures\\intro\\intro_back",
        "textures\\detail\\detail_grnd_grass.dds",
        "textures\\water\\water_normal.dds",
        "textures\\act\\act_nmap_face.dds",
        "textures\\prop\\prop_bumper.dds",
        "textures\\map\\map_lm.dds",
        "textures\\a.b\\thing",
        "thing.dds",
        "",
    ];
    let sizes = [1u32, 2, 3, 4, 5, 8, 16, 17, 32, 1, 4, 8, 16, 0, 20000, 64];
    let depths = [0u32, 1, 2, 4, 5, 1, 0, 9];
    let mip_counts = [0u32, 1, 2, 3, 5, 9, 40, 4];
    let codes: [&[u8; 4]; 13] = [
        b"DXT1", b"DXT2", b"DXT3", b"DXT4", b"DXT5", b"ATI1", b"BC4U", b"ATI2", b"BC5U", b"ABCD",
        b"DX10", b"DX10", b"DX10",
    ];
    let formats = [
        71u32, 72, 74, 75, 77, 78, 80, 81, 83, 84, 98, 99, 28, 29, 87, 91, 61, 10, 2, 95,
    ];
    // The legacy layouts: flags, bits, and the masks for red, green, blue and
    // alpha.
    let legacy: [[u32; 6]; 13] = [
        [0x41, 32, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000],
        [0x40, 32, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0],
        [0x41, 32, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0],
        [0x41, 32, 0x0000_00FF, 0x0000_FF00, 0x00FF_0000, 0xFF00_0000],
        [0x40, 32, 0x0000_00FF, 0x0000_FF00, 0x00FF_0000, 0],
        [0x40, 24, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0],
        [0x40, 16, 0xF800, 0x07E0, 0x001F, 0],
        [0x41, 16, 0x7C00, 0x03E0, 0x001F, 0x8000],
        [0x41, 16, 0x0F00, 0x00F0, 0x000F, 0xF000],
        [0x20001, 16, 0xFF, 0, 0, 0xFF00],
        [0x20000, 8, 0xFF, 0, 0, 0],
        [0x2, 8, 0, 0, 0, 0xFF],
        [0x40, 8, 0xE0, 0x1C, 0x03, 0],
    ];
    let caps = [0u32, 0, 0, 0x200, 0x20_0000, 0x20_0200, 0, 0x200];
    let put = |f: &mut Vec<u8>, o: usize, v: u32| f[o..o + 4].copy_from_slice(&v.to_le_bytes());

    let mut out = Vec::new();
    for _ in 0..30 {
        let mut f = vec![0u8; 128];
        f[..4].copy_from_slice(b"DDS ");
        put(&mut f, 4, if next() % 20 == 0 { 100 } else { 124 });
        put(
            &mut f,
            8,
            0x1007 | if next() % 4 != 0 { 0x20000 } else { 0 },
        );
        put(&mut f, 12, sizes[(next() % 16) as usize]);
        put(&mut f, 16, sizes[(next() % 16) as usize]);
        put(&mut f, 24, depths[(next() % 8) as usize]);
        put(&mut f, 28, mip_counts[(next() % 8) as usize]);
        put(&mut f, 76, 32);
        let layout = (next() % 28) as usize;
        if layout < 13 {
            put(&mut f, 80, 0x4);
            f[84..88].copy_from_slice(codes[layout]);
            if layout >= 10 {
                f.resize(if next() % 9 == 0 { 140 } else { 148 }, 0);
                if f.len() == 148 {
                    put(&mut f, 128, formats[(next() % 20) as usize]);
                    put(&mut f, 136, if next() % 3 == 0 { 4 } else { 0 });
                    put(&mut f, 140, if next() % 5 == 0 { 6 } else { 1 });
                }
            }
        } else if layout == 13 {
            put(&mut f, 80, 0x4);
            put(&mut f, 84, 113);
        } else if layout == 14 {
            put(&mut f, 80, 0x4);
            put(&mut f, 84, 36);
        } else {
            let row = legacy[layout - 15];
            put(&mut f, 80, row[0]);
            for (k, &value) in row.iter().enumerate().skip(1) {
                put(&mut f, 84 + k * 4, value);
            }
        }
        put(&mut f, 112, caps[(next() % 8) as usize]);
        let payload = if next() % 4 == 0 {
            next() % 300
        } else {
            next() % 40000
        };
        for _ in 0..payload {
            f.push(next() as u8);
        }
        if next() % 25 == 0 {
            f.resize((next() % 128) as usize, 0);
        }
        dump_texture_image(&f, names[(next() % names.len() as u32) as usize], &mut out);
    }

    let ids = [
        0x0812u32,
        0x0812,
        0x0814,
        0x0815,
        0x0816,
        0x0817,
        0x0810,
        0x8000_0814,
    ];
    for _ in 0..12 {
        let mut f: Vec<u8> = Vec::new();
        let chunks = next() % 7;
        for _ in 0..chunks {
            let id = ids[(next() % 8) as usize];
            let size = (next() % 48) as usize;
            let at = f.len();
            f.resize(at + 8 + size, 0);
            put(&mut f, at, id);
            put(&mut f, at + 4, size as u32);
            for i in 0..size {
                let v = next();
                f[at + 8 + i] = if v % 7 == 0 { 0 } else { (v >> 3) as u8 };
            }
            if size >= 8 && next() % 3 != 0 {
                put(&mut f, at + 12, next() % 5);
            }
        }
        if !f.is_empty() && next() % 6 == 0 {
            f.pop();
        }
        dump_texture_params(&f, names[(next() % names.len() as u32) as usize], &mut out);
    }
    out
}

fn dump_ogf(path: &str) -> Vec<u8> {
    let file = std::fs::read(path).unwrap_or_default();
    let mut out = Vec::new();
    match read_ogf(&file) {
        Ok((mesh, info)) => {
            out.extend_from_slice(
                format!(
                    "type {} parts {}{} refs ",
                    info.kind.0,
                    info.parts,
                    if info.skeleton { " skeleton" } else { "" }
                )
                .as_bytes(),
            );
            escape(&info.motion_refs, &mut out);
            out.extend_from_slice(
                format!(" userdata {:08x}\n", crc32(&to_game_bytes(&info.user_data))).as_bytes(),
            );
            out.extend_from_slice(
                format!(
                    "mesh {} {} {} {} {} nmesh {}\n",
                    mesh.vertices.len(),
                    mesh.triangle_count(),
                    mesh.sections.len(),
                    mesh.bones.len(),
                    mesh.skin.len(),
                    crc_of(&write_nmesh(&mesh))
                )
                .as_bytes(),
            );
            for m in &mesh.materials {
                out.push(b' ');
                escape(&m.shader, &mut out);
                out.push(b' ');
                escape(&m.textures, &mut out);
                out.extend_from_slice(format!(" {} {}\n", m.blend as u32, m.flags).as_bytes());
            }
        }
        Err(error) => out.extend_from_slice(format!("error {error}\n").as_bytes()),
    }
    match read_ogf_physics(&file) {
        Ok(physics) => {
            out.extend_from_slice(format!("physics {}\n", physics.len()).as_bytes());
            for b in &physics {
                escape(&b.name, &mut out);
                out.extend_from_slice(b" <");
                escape(&b.parent, &mut out);
                out.push(b' ');
                escape(&b.material, &mut out);
                out.extend_from_slice(
                    format!(
                        " {} {} {} {}",
                        b.shape_type, b.shape_flags, b.joint_type, b.ik_flags
                    )
                    .as_bytes(),
                );
                let mut values: Vec<f32> = b.box_rotation.to_vec();
                for list in [
                    b.box_center,
                    b.box_half,
                    b.sphere_center,
                    b.cylinder_center,
                    b.cylinder_direction,
                    b.center_of_mass,
                ] {
                    values.extend_from_slice(&list);
                }
                for limit in b.limits {
                    values.extend_from_slice(&limit);
                }
                values.extend_from_slice(&[
                    b.sphere_radius,
                    b.cylinder_height,
                    b.cylinder_radius,
                    b.spring,
                    b.damping,
                    b.break_force,
                    b.break_torque,
                    b.friction,
                    b.mass,
                ]);
                for f in values {
                    out.extend_from_slice(format!(" {}", bits(f)).as_bytes());
                }
                out.push(b'\n');
            }
        }
        Err(error) => out.extend_from_slice(format!("physics error {error}\n").as_bytes()),
    }
    out
}

fn dump_motions(path: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let set = match read_motions(&std::fs::read(path).unwrap_or_default()) {
        Ok(set) => set,
        Err(error) => return format!("error {error}\n").into_bytes(),
    };
    out.extend_from_slice(
        format!(
            "tracks {} parts {} motions {} nanim {}\n",
            set.tracks.len(),
            set.parts.len(),
            set.motions.len(),
            crc_of(&write_nanim(&set))
        )
        .as_bytes(),
    );
    for track in &set.tracks {
        out.push(b' ');
        escape(track, &mut out);
    }
    out.push(b'\n');
    for part in &set.parts {
        escape(&part.name, &mut out);
        out.push(b':');
        for bone in &part.bones {
            out.push(b' ');
            escape(bone, &mut out);
        }
        out.push(b'\n');
    }
    for m in &set.motions {
        escape(&m.name, &mut out);
        let rotations: usize = m.tracks.iter().map(|t| t.rotations.len()).sum();
        let translations: usize = m.tracks.iter().map(|t| t.translations.len()).sum();
        out.extend_from_slice(
            format!(
                " {} {} {} {} {} {} {} {rotations} {translations}\n",
                m.frames,
                m.flags,
                m.part_or_bone,
                bits(m.speed),
                bits(m.power),
                bits(m.accrue),
                bits(m.falloff)
            )
            .as_bytes(),
        );
    }
    out
}

fn dump_details(path: &str) -> Vec<u8> {
    let mut details = DetailData::default();
    if let Err(error) = details.load(&std::fs::read(path).unwrap_or_default()) {
        return format!("error {error}\n").into_bytes();
    }
    let mut out = format!("objects {}\n", details.objects().len()).into_bytes();
    for (i, o) in details.objects().iter().enumerate() {
        escape(&o.shader, &mut out);
        out.push(b' ');
        escape(&o.texture, &mut out);
        let nmesh = details.object_nmesh(i, &format!("levels/x/{}", o.texture));
        out.extend_from_slice(
            format!(
                " {} {} {} {} {} nmesh {}\n",
                o.flags,
                bits(o.min_scale),
                bits(o.max_scale),
                o.vertices.len(),
                o.indices.len(),
                crc_of(&nmesh)
            )
            .as_bytes(),
        );
    }
    let dither: Vec<u8> = details
        .dither_matrix()
        .iter()
        .flatten()
        .flat_map(|level| level.to_le_bytes())
        .collect();
    out.extend_from_slice(
        format!(
            "dither {} past {}\n",
            crc_of(&dither),
            crc_of(&details.object_nmesh(999, "x"))
        )
        .as_bytes(),
    );
    let Some((min_x, min_y, max_x, max_y)) = details.slot_range() else {
        out.extend_from_slice(b"no slots\n");
        return out;
    };
    out.extend_from_slice(format!("slots {min_x} {min_y} {max_x} {max_y}\n").as_bytes());
    // The ground: halfway up the slot with a ripple, and none on some squares.
    let mut ground = |x: f32, y: f32, top: f32, bottom: f32| {
        if ((x / 100.0).floor() as i32 + (y / 100.0).floor() as i32) % 7 == 0 {
            return None;
        }
        Some((top + bottom) * 0.5 + ((x * 0.37 + y * 0.11).abs() % 50.0) - 10.0)
    };
    for sy in min_y - 1..=max_y + 1 {
        for sx in min_x - 1..=max_x + 1 {
            let (bottom, top) = details.slot_height(sx, sy);
            out.extend_from_slice(
                format!(
                    "{sx},{sy}{} {} {}",
                    if details.slot_empty(sx, sy) {
                        " empty"
                    } else {
                        ""
                    },
                    bits(bottom),
                    bits(top)
                )
                .as_bytes(),
            );
            if let Some(data) = details.get_slot(sx, sy) {
                let mut raw = Vec::new();
                raw.extend_from_slice(&data.xr_x.to_le_bytes());
                raw.extend_from_slice(&data.xr_z.to_le_bytes());
                raw.extend_from_slice(&data.y_base.to_le_bytes());
                raw.extend_from_slice(&data.y_height.to_le_bytes());
                raw.extend_from_slice(&data.id);
                for value in data.alpha.iter().flatten() {
                    raw.extend_from_slice(&value.to_le_bytes());
                }
                raw.extend_from_slice(&data.sun.to_le_bytes());
                raw.extend_from_slice(&data.hemi.to_le_bytes());
                out.extend_from_slice(format!(" slot {}", crc_of(&raw)).as_bytes());
            }
            for density in [0.3f32, 0.55] {
                let mut instances = Vec::new();
                details.generate_slot(sx, sy, density, 1.25, &mut ground, &mut instances);
                let mut raw = Vec::new();
                for inst in &instances {
                    raw.push(inst.object);
                    for f in [
                        inst.position[0],
                        inst.position[1],
                        inst.position[2],
                        inst.yaw,
                        inst.scale,
                        inst.sun,
                        inst.hemi,
                    ] {
                        raw.extend_from_slice(&f.to_le_bytes());
                    }
                }
                out.extend_from_slice(
                    format!(" grass {} {}", instances.len(), crc_of(&raw)).as_bytes(),
                );
            }
            out.push(b'\n');
        }
    }
    out
}

/// What decoding an .ntex gives.
fn dump_decoded(ntex: &[u8], out: &mut Vec<u8>) {
    match decode_ntex(ntex) {
        Ok(decoded) => out.extend_from_slice(
            format!(
                " decoded {} {} {} {} {} {}:{:08x}\n",
                decoded.width,
                decoded.height,
                decoded.role.name(),
                decoded.srgb as u8,
                decoded.has_alpha as u8,
                decoded.bgra.len(),
                crc32(&decoded.bgra)
            )
            .as_bytes(),
        ),
        Err(error) => {
            out.extend_from_slice(b" not decoded: ");
            escape(&error.to_string(), out);
            out.push(b'\n');
        }
    }
}

/// An image through the enhancer: what it is after, then what its .ntex decodes
/// to.
fn dump_enhanced(
    image: &mut TextureImage,
    role: TextureRole,
    options: &TextureEnhanceOptions,
    out: &mut Vec<u8>,
) {
    match enhance_texture(image, role, options) {
        Ok(changed) => {
            out.extend_from_slice(
                format!(
                    "{} {} {} {} {} {} {}:{:08x}\n",
                    if changed { "enhanced" } else { "kept" },
                    image.format.name(),
                    image.width,
                    image.height,
                    image.mips.len(),
                    image.has_alpha as u8,
                    image.data.len(),
                    crc32(&image.data)
                )
                .as_bytes(),
            );
            for mip in &image.mips {
                out.extend_from_slice(
                    format!(
                        " {} {} {} {}\n",
                        mip.width, mip.height, mip.depth, mip.data_size
                    )
                    .as_bytes(),
                );
            }
        }
        Err(error) => {
            out.extend_from_slice(b"error ");
            escape(&error.to_string(), out);
            out.push(b'\n');
        }
    }
    dump_decoded(&write_ntex(image, role), out);
}

fn dump_enhance(path: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut image = match read_dds(&std::fs::read(path).unwrap_or_default()) {
        Ok(image) => image,
        Err(error) => {
            out.extend_from_slice(b"error ");
            escape(&error.to_string(), &mut out);
            out.push(b'\n');
            return out;
        }
    };
    let role = guess_texture_role(texture_game_path(path), None, image.kind);
    out.extend_from_slice(format!("role {}\n", role.name()).as_bytes());
    dump_enhanced(
        &mut image,
        role,
        &TextureEnhanceOptions::default(),
        &mut out,
    );
    out
}

fn dump_enhancer(seed: &str) -> Vec<u8> {
    use std::sync::{Arc, Mutex};
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(
            state
                .get()
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223),
        );
        state.get() >> 8
    };
    use PixelFormat::*;
    let formats = [
        Bc1, Bc1, Bc2, Bc3, Bc3, Bc4, Bc5, Bc7, Bc7, Bgra8, Rgba8, G8, Rgba16F, Unknown, Bc1, Bc5,
    ];
    let sizes = [4u32, 5, 8, 12, 16, 20, 3, 32, 7, 24, 9, 4];
    let roles = [
        TextureRole::Diffuse,
        TextureRole::Diffuse,
        TextureRole::Diffuse,
        TextureRole::Bump,
        TextureRole::BumpError,
        TextureRole::Lightmap,
        TextureRole::Mask,
        TextureRole::Detail,
        TextureRole::Sky,
        TextureRole::Ui,
        TextureRole::Normal,
        TextureRole::Detail,
    ];
    let scales = [2u32, 2, 2, 2, 1, 3, 0, 4];
    let sharpens = [0.5f32, 0.5, 0.0, 1.0];
    let contrasts = [1.05f32, 1.05, 1.0, 1.2];
    let max_sizes = [4096u32, 4096, 64, 16];
    let put = |f: &mut Vec<u8>, o: usize, v: u32| f[o..o + 4].copy_from_slice(&v.to_le_bytes());

    let mut out = Vec::new();
    for n in 0..16 {
        let mut image = TextureImage {
            format: formats[(next() % 16) as usize],
            ..TextureImage::default()
        };
        image.width = sizes[(next() % 12) as usize];
        image.height = sizes[(next() % 12) as usize];
        // The shape: 0 is a cube map, 1 a volume, 2 a texture with no mips at all, and
        // the rest are plain textures.
        let shape = next() % 12;
        if shape == 0 {
            image.kind = TextureKind::Cube;
            image.faces = 6;
        } else if shape == 1 {
            image.kind = TextureKind::Volume;
            image.depth = 4;
        }
        image.has_alpha = next() % 4 == 0;
        image.source_format = "made up".to_string();
        let wanted = if shape == 2 { 0 } else { 1 + next() % 7 };
        let smooth = next() % 2 == 0;
        let opaque = next() % 2 == 0;
        let base = next();
        let (mut w, mut h) = (image.width, image.height);
        for _ in 0..wanted {
            let mip = NtexMip {
                width: w,
                height: h,
                depth: 1,
                reserved: 0,
                data_size: mip_data_size(image.format, w, h),
            };
            let at = image.data.len();
            for _ in 0..mip.data_size {
                image.data.push(if smooth {
                    base.wrapping_add(next() % 24)
                } else {
                    next()
                } as u8);
            }
            if opaque && image.format == Bc1 {
                // No block with see-through pixels: the first colour above the second, or the
                // two the same and every pixel the first.
                for block in image.data[at..].as_chunks_mut::<8>().0 {
                    let (c0, c1) = (
                        u16::from_le_bytes([block[0], block[1]]),
                        u16::from_le_bytes([block[2], block[3]]),
                    );
                    if c0 < c1 {
                        block.swap(0, 2);
                        block.swap(1, 3);
                    } else if c0 == c1 {
                        block[4..8].fill(0);
                    }
                }
            }
            if opaque && (image.format == Bgra8 || image.format == Rgba8) {
                for alpha in image.data[at..].iter_mut().skip(3).step_by(4) {
                    *alpha = 255;
                }
            }
            image.mips.push(mip);
            if w == 1 && h == 1 {
                break;
            }
            w = (w / 2).max(1);
            h = (h / 2).max(1);
        }
        // Now and then the first mip says it is longer or shorter than it is, or half
        // the data is gone.
        let damage = next() % 10;
        if damage == 0 && !image.mips.is_empty() {
            image.mips[0].data_size += u64::from(1 + next() % 64);
        } else if damage == 1 {
            image.data.truncate(image.data.len() / 2);
        } else if damage == 2 && !image.mips.is_empty() {
            image.mips[0].data_size /= 2;
        }

        let role = roles[(next() % 12) as usize];
        let mut options = TextureEnhanceOptions {
            enabled: next() % 10 != 0,
            ..TextureEnhanceOptions::default()
        };
        options.scale = scales[(next() % 8) as usize];
        options.sharpen = sharpens[(next() % 4) as usize];
        options.contrast = contrasts[(next() % 4) as usize];
        options.max_size = max_sizes[(next() % 4) as usize];
        // The graphics card: 0 is one that hands the pixels back as the top mip, 1 one
        // that fails, and the rest are none.
        let gpu = next() % 4;
        let said = Arc::new(Mutex::new(Vec::new()));
        if gpu < 2 {
            let said = Arc::clone(&said);
            options.gpu = Some(Arc::new(move |job: &GpuTextureJob| {
                said.lock().unwrap().extend_from_slice(
                    format!(
                        " gpu {} {} {} {} {} {} {} {} {}:{:08x}\n",
                        job.width,
                        job.height,
                        job.scale,
                        job.colour as u8,
                        bits(job.sharpen),
                        bits(job.contrast),
                        job.format.name(),
                        job.mip_count,
                        job.rgba.len(),
                        crc32(&job.rgba)
                    )
                    .as_bytes(),
                );
                if gpu == 1 {
                    return None;
                }
                let (width, height) = (
                    job.width.wrapping_mul(job.scale),
                    job.height.wrapping_mul(job.scale),
                );
                Some(GpuTextureResult {
                    width,
                    height,
                    mips: vec![NtexMip {
                        width,
                        height,
                        depth: 1,
                        reserved: 0,
                        data_size: job.rgba.len() as u64,
                    }],
                    data: job.rgba.clone(),
                })
            }));
        }

        out.extend_from_slice(
            format!(
                "image {} {} {} {} {} role {}\n",
                n,
                image.format.name(),
                image.kind.name(),
                image.width,
                image.height,
                role.name()
            )
            .as_bytes(),
        );
        // What the graphics card was asked comes before what came of it, as the C++
        // prints it.
        let mut after = Vec::new();
        dump_enhanced(&mut image, role, &options, &mut after);
        out.append(&mut said.lock().unwrap());
        out.append(&mut after);

        // Its .ntex with one thing wrong, four times.
        let ntex = write_ntex(&image, role);
        for _ in 0..4 {
            let mut bad = ntex.clone();
            match next() % 8 {
                0 => bad.truncate((next() % (bad.len() as u32 + 1)) as usize),
                1 => put(&mut bad, 12, 1 + next() % 2), // The kind.
                // The number of mips.
                2 => put(&mut bad, 32, if next() % 2 == 0 { 0 } else { 1_000_000 }),
                3 => put(&mut bad, 8, next() % 14), // The format.
                4 => put(&mut bad, 0, 0x1234_5678), // The magic.
                5 => put(&mut bad, 40, next() % 9), // The role (one there is).
                6 => put(&mut bad, 16, 1 + next() % 100_000), // The width.
                _ => put(&mut bad, 36, next() % 4), // The flags.
            }
            dump_decoded(&bad, &mut out);
        }
    }
    out
}

fn dump_vfs(folder: &str) -> Vec<u8> {
    let Some(install) = identify_install(Path::new(folder)) else {
        return b"not an install\n".to_vec();
    };
    let relative = |path: &Path| path_to_utf8(&lexically_relative(path, &install.root));
    let mut out = Vec::new();
    let line = |out: &mut Vec<u8>, text: String| {
        out.extend_from_slice(text.as_bytes());
        out.push(b'\n');
    };
    line(&mut out, format!("install {}", install.name()));
    line(
        &mut out,
        format!("game {} ({})", install.game.as_str(), install.game.short()),
    );
    line(&mut out, format!("edition {}", install.edition.as_str()));
    line(&mut out, format!("store {}", install.store.as_str()));
    line(&mut out, format!("patch {}", install.patch));
    line(&mut out, format!("fsgame {}", relative(&install.fsgame)));
    line(
        &mut out,
        format!("gamedata {}", relative(&Vfs::game_data_folder(&install))),
    );
    let order = Vfs::archives_in_mount_order(&install);
    line(&mut out, format!("mount order {}", order.len()));
    for path in &order {
        line(&mut out, relative(path));
    }
    match Vfs::new(&install) {
        Ok(vfs) => {
            line(&mut out, format!("archives {}", vfs.archives().len()));
            for archive in vfs.archives() {
                line(&mut out, relative(archive.path()));
            }
            line(&mut out, format!("warnings {}", vfs.warnings().len()));
            for warning in vfs.warnings() {
                line(&mut out, warning.clone());
            }
            line(&mut out, format!("files {}", vfs.files().len()));
            for (path, file) in vfs.files() {
                escape(path, &mut out);
                let source = match &file.source {
                    VfsSource::Archive { archive, .. } => relative(vfs.archives()[*archive].path()),
                    VfsSource::Loose(loose) => format!("loose {}", relative(loose)),
                };
                out.extend_from_slice(format!("\t{}\t{}", file.size, source).as_bytes());
                match vfs.read(file) {
                    Ok(data) => line(&mut out, format!("\t{:08x}", crc32(&data))),
                    Err(_) => line(&mut out, "\tunreadable".to_string()),
                }
            }
            let mismatches = vfs.crc_mismatches();
            line(&mut out, format!("crc mismatches {}", mismatches.len()));
            for path in &mismatches {
                escape(path, &mut out);
                out.push(b'\n');
            }
        }
        Err(_) => line(&mut out, "no game data".to_string()),
    }
    line(
        &mut out,
        format!("fingerprint {}", Vfs::source_fingerprint(&install)),
    );
    out
}

/// Every file under a folder, in the order of their names: its size and the CRC
/// of what is in it.
fn dump_folder(root: &Path, out: &mut Vec<u8>) {
    fn walk(folder: &Path, root: &Path, files: &mut Vec<(String, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, root, files);
            } else if path.is_file() {
                files.push((
                    path_to_utf8(&lexically_relative(&path, root)).replace('\\', "/"),
                    path,
                ));
            }
        }
    }
    let mut files = Vec::new();
    walk(root, root, &mut files);
    files.sort();
    out.extend_from_slice(format!("files {}\n", files.len()).as_bytes());
    for (name, path) in &files {
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(
            format!("\t{}\n", crc_of(&std::fs::read(path).unwrap_or_default())).as_bytes(),
        );
    }
}

/// One run of the texture conversion into a folder: its report, how its
/// progress was told, every file in the folder afterwards, and the index.
fn dump_conversion(
    vfs: &Vfs,
    out_root: &Path,
    pattern: &str,
    enhance: bool,
    threads: usize,
    out: &mut Vec<u8>,
) {
    out.extend_from_slice(b"convert ");
    escape(pattern, out);
    out.extend_from_slice(format!(" enhance {} threads {threads}\n", enhance as u8).as_bytes());
    let told: Mutex<(Vec<usize>, usize)> = Mutex::new((Vec::new(), 0));
    let progress = |done: usize, total: usize| {
        let mut told = told.lock().unwrap();
        told.0.push(done);
        told.1 = total;
    };
    let mut options = TextureConversionOptions {
        pattern: pattern.to_string(),
        threads,
        progress: Some(&progress),
        ..Default::default()
    };
    options.enhance.enabled = enhance;
    match convert_textures(vfs, out_root, &options) {
        Ok(report) => {
            out.extend_from_slice(
                format!(
                    "converted {}\nfailed {}\nbytes in {}\nbytes out {}\nparams thm {}\nparams ltx {}\nenhanced {}\n",
                    report.converted, report.failed, report.bytes_in, report.bytes_out, report.params_from_thm, report.params_from_ltx, report.enhanced
                )
                .as_bytes(),
            );
            for (name, count) in &report.source_formats {
                out.extend_from_slice(format!("format {name} {count}\n").as_bytes());
            }
            for (name, count) in &report.roles {
                out.extend_from_slice(format!("role {name} {count}\n").as_bytes());
            }
            for error in &report.errors {
                out.extend_from_slice(b"error ");
                escape(error, out);
                out.push(b'\n');
            }
        }
        Err(error) => {
            out.extend_from_slice(b"threw ");
            escape(&error.to_string(), out);
            out.push(b'\n');
        }
    }
    // The threads tell their progress in any order: what has to hold is that each
    // count comes once.
    let (mut counts, last_total) = told.into_inner().unwrap();
    counts.sort_unstable();
    let each = counts.iter().enumerate().all(|(i, &done)| done == i + 1);
    out.extend_from_slice(
        format!(
            "progress {} of {last_total}{}",
            counts.len(),
            if each {
                " each once\n"
            } else {
                " NOT each once\n"
            }
        )
        .as_bytes(),
    );
    dump_folder(out_root, out);
    out.extend_from_slice(b"index\n");
    out.extend_from_slice(&std::fs::read(out_root.join("textures.json")).unwrap_or_default());
}

/// A folder of this program's own in the temporary folder, empty.
fn scratch_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("noolith-parity-rust-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::create_dir_all(&folder);
    folder
}

fn write_made_up(path: &Path, data: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, data);
}

fn dump_texture_conversion(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    fn put(f: &mut [u8], o: usize, v: u32) {
        f[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }
    fn add(f: &mut Vec<u8>, v: u32) {
        f.extend_from_slice(&v.to_le_bytes());
    }

    // A DDS file that is mostly a good one: a made-up size, layout and kind, with
    // noise for pixels.
    let make_dds = || {
        const SIZES: [u32; 8] = [4, 8, 16, 32, 12, 20, 24, 1];
        let w = SIZES[(next() % 8) as usize];
        let h = SIZES[(next() % 8) as usize];
        let chain = next() % 2 == 0;
        let layout = (next() % 7) as usize;
        let kind = next() % 10;
        let mut f = vec![0u8; 128];
        f[..4].copy_from_slice(b"DDS ");
        put(&mut f, 4, 124);
        let mut mips = 1u32;
        if chain {
            let mut m = w.max(h);
            while m > 1 {
                mips += 1;
                m >>= 1;
            }
        }
        let mut flags = 0x1007 | if mips > 1 { 0x20000 } else { 0 };
        put(&mut f, 12, h);
        put(&mut f, 16, w);
        put(&mut f, 28, mips);
        put(&mut f, 76, 32);
        if layout < 3 {
            put(&mut f, 80, 0x4);
            f[84..88].copy_from_slice([b"DXT1", b"DXT3", b"DXT5"][layout]);
        } else {
            // The legacy layouts: flags, bits, and the masks for red, green, blue and
            // alpha.
            const LEGACY: [[u32; 6]; 4] = [
                [0x41, 32, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000],
                [0x40, 32, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0],
                [0x40, 24, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0],
                [0x20000, 8, 0xFF, 0, 0, 0],
            ];
            let row = &LEGACY[layout - 3];
            put(&mut f, 80, row[0]);
            for (k, &value) in row.iter().enumerate().skip(1) {
                put(&mut f, 84 + k * 4, value);
            }
        }
        let mut faces = 1u32;
        let mut depth = 1u32;
        if kind == 0 {
            put(&mut f, 112, 0xFE00);
            faces = 6;
        } else if kind == 1 {
            put(&mut f, 112, 0x20_0000);
            depth = 4;
            put(&mut f, 24, depth);
            flags |= 0x80_0000;
        }
        put(&mut f, 8, flags);
        let mut payload = faces * depth * w * h * 6 + 64;
        if next() % 9 == 0 {
            payload = next() % 600;
        }
        for _ in 0..payload {
            f.push(next() as u8);
        }
        let broken = next() % 20;
        if broken == 0 {
            f.resize((next() % 128) as usize, 0);
        } else if broken == 1 {
            f[0] = b'X';
        } else if broken == 2 {
            put(&mut f, 16, 0);
        }
        f
    };

    // The floats 1, 5, 12.5 and 0.333...
    const FLOATS: [u32; 4] = [0x3F80_0000, 0x40A0_0000, 0x4148_0000, 0x3EAA_AAAB];
    let make_thm = || {
        const DETAILS: [&str; 4] = [
            "detail\\detail_grnd_grass",
            "detail_grnd_asphalt",
            "levels\\zaton\\detail_x",
            "Detail/Detail_Mixed.dds",
        ];
        const BUMPS: [&str; 4] = [
            "wood\\wood_board1_bump",
            "prop\\prop_bumper_bump",
            "textures\\act\\act_face_bump",
            "a.b\\thing_bump",
        ];
        let mut f = Vec::new();
        if next() % 6 == 0 {
            for _ in 0..40 {
                f.push(next() as u8);
            }
            return f;
        }
        add(&mut f, 0x0812);
        add(&mut f, 32);
        for _ in 0..32 {
            f.push(next() as u8);
        }
        if next() % 2 == 0 {
            add(&mut f, 0x0814);
            add(&mut f, 4);
            add(&mut f, next() % 5);
        }
        if next() % 2 == 0 {
            let name = DETAILS[(next() % 4) as usize];
            add(&mut f, 0x0815);
            add(&mut f, name.len() as u32 + 5);
            f.extend_from_slice(name.as_bytes());
            f.push(0);
            add(&mut f, FLOATS[(next() % 4) as usize]);
        }
        if next() % 2 == 0 {
            add(&mut f, 0x0816);
            add(&mut f, 8);
            add(&mut f, next() % 4);
            add(&mut f, FLOATS[(next() % 4) as usize]);
        }
        if next() % 2 == 0 {
            let name = BUMPS[(next() % 4) as usize];
            add(&mut f, 0x0817);
            add(&mut f, name.len() as u32 + 9);
            add(&mut f, FLOATS[(next() % 4) as usize]);
            add(&mut f, 1 + next() % 3);
            f.extend_from_slice(name.as_bytes());
            f.push(0);
        }
        f
    };

    // The install: what marks the game, and loose files under gamedata.
    let root = scratch_folder(&format!("texconv-{seed}"));
    let install = root.join("install");
    write_made_up(&install.join("fsgame.ltx"), b"; made up\n");
    const MARKS: [&str; 3] = ["bin/XR_3DA.exe", "bin/xrEngine.exe", "Stalker-COP.exe"];
    write_made_up(&install.join(MARKS[(next() % 3) as usize]), b"x");
    const NAMES: [&str; 21] = [
        "textures/wood/wood_board1",
        "textures/wood/wood_board1_bump",
        "textures/wood/wood_board1_bump#",
        "textures/wood/wood_plank",
        "textures/detail/detail_grnd_grass",
        "textures/sky/sky_9_cube",
        "textures/ui/ui_common",
        "textures/prop/prop_bumper",
        "textures/water/water_normal",
        "textures/map/map_lm",
        "textures/terrain/terrain_zaton",
        "textures/terrain/terrain_zaton_mask",
        "textures/act/act_nmap_face",
        "textures/a.b/thing",
        "Textures/Mixed/Case_Name",
        "levels/zaton/lmap#1_1",
        "levels/zaton/terrain/terrain_zaton",
        "levels/zaton/level_lods",
        "levels/jupiter/terrain/terrain_jupiter",
        "levels/jupiter/wood/wood_board1",
        "thing",
    ];
    const IN_TEXTURES: usize = 15; // How many of the names are under textures.
    let gamedata = install.join("gamedata");
    for name in NAMES {
        if next() % 4 != 0 {
            write_made_up(&gamedata.join(format!("{name}.dds")), &make_dds());
        }
    }
    for name in NAMES {
        if next() % 3 == 0 {
            write_made_up(&gamedata.join(format!("{name}.thm")), &make_thm());
        }
    }
    write_made_up(
        &gamedata.join("textures/wood/readme.txt"),
        b"not a texture\n",
    );

    // textures.ltx: lines of every shape, and for two seeds in three a name that is
    // not ASCII (in Windows-1251, which makes the file not UTF-8, or in UTF-8).
    let flavour = next() % 3;
    let grass: &[u8] = match flavour {
        1 => b"detail\\detail_\xf2\xf0\xe0\xe2\xe0",
        2 => b"detail\\detail_\xd1\x82\xd1\x80\xd0\xb0\xd0\xb2\xd0\xb0",
        _ => b"detail\\detail_grnd_grass",
    };
    let in_ltx = |name: &str| name[9..].replace('/', "\\").into_bytes(); // Without "textures/".
    let mut ltx = b"; made up\n[association]\n".to_vec();
    for name in &NAMES[..IN_TEXTURES] {
        if next() % 2 != 0 {
            continue;
        }
        let shape = next() % 5;
        ltx.extend_from_slice(&in_ltx(name));
        match shape {
            0 => {
                ltx.extend_from_slice(b" = ");
                ltx.extend_from_slice(grass);
                ltx.extend_from_slice(b", 5.000000 usage[diffuse_or_bump]");
            }
            1 => ltx.extend_from_slice(b" = detail\\detail_grnd_asphalt, 12.5 usage[bump]"),
            2 => {
                ltx.extend_from_slice(b" = ");
                ltx.extend_from_slice(grass);
                ltx.extend_from_slice(b" usage[diffuse]");
            }
            3 => ltx.extend_from_slice(b" = detail\\detail_grnd_earth,0.25"),
            _ => {}
        }
        ltx.push(b'\n');
    }
    ltx.extend_from_slice(b"[specification]\n");
    for name in &NAMES[..IN_TEXTURES] {
        if next() % 2 != 0 {
            continue;
        }
        let shape = next() % 5;
        ltx.extend_from_slice(&in_ltx(name));
        ltx.extend_from_slice(b" = ");
        match shape {
            0 => {
                ltx.extend_from_slice(b"bump_mode[use:");
                ltx.extend_from_slice(&in_ltx(name));
                ltx.extend_from_slice(b"_bump], material[2.00]");
            }
            1 => ltx.extend_from_slice(b"bump_mode[none], material[0.50]"),
            2 => {
                ltx.extend_from_slice(b"bump_mode[use:");
                ltx.extend_from_slice(&in_ltx(name));
                ltx.extend_from_slice(b"_bump");
            }
            3 => ltx.extend_from_slice(b"material[1.5], bump_mode[use:wood\\wood_board1_bump]"),
            _ => ltx.extend_from_slice(b"bump_mode[use:textures\\act\\act_face_bump], material[x]"),
        }
        ltx.push(b'\n');
    }
    write_made_up(&gamedata.join("textures/textures.ltx"), &ltx);
    if next() % 2 == 0 {
        write_made_up(
            &gamedata.join("levels/zaton/textures.ltx"),
            b"[association]\nterrain\\terrain_zaton = detail\\detail_grnd_grass, 8.0 usage[diffuse]\nlmap#1_1 = detail\\detail_x, 2\n\
              [specification]\nlevel_lods = bump_mode[use:level_lods_bump], material[3]\n",
        );
    }
    let there = next() % 3; // The index that is already in the last folder.

    let mut out = Vec::new();
    match identify_install(&install) {
        None => out.extend_from_slice(b"not an install\n"),
        Some(found) => match Vfs::new(&found) {
            Ok(vfs) => {
                // Everything, then some of it again on top (which keeps the rest of the index),
                // the second time without the enhancer.
                dump_conversion(&vfs, &root.join("out1"), "*.dds", true, 2, &mut out);
                dump_conversion(
                    &vfs,
                    &root.join("out1"),
                    "textures\\wood\\*",
                    true,
                    2,
                    &mut out,
                );
                dump_conversion(&vfs, &root.join("out1"), "levels\\*", false, 1, &mut out);
                // Everything without the enhancer.
                dump_conversion(&vfs, &root.join("out2"), "*", false, 1, &mut out);
                // Some of it onto an index that is not this run's: not JSON, another version,
                // or good.
                let before = if there == 0 {
                    "not an index".to_string()
                } else {
                    format!(
                        "{{\"format\": \"noolith-textures\", \"version\": {}, \"textures\": {{\"zzz/kept\": {{\"file\": \"zzz/kept.ntex\", \"n\": [1, 2]}}, \"textures/wood/wood_plank\": {{\"old\": true}}}}}}",
                        if there == 1 {
                            NTEX_VERSION + 1
                        } else {
                            NTEX_VERSION
                        }
                    )
                };
                write_made_up(&root.join("out3").join("textures.json"), before.as_bytes());
                dump_conversion(&vfs, &root.join("out3"), "*wood*", true, 0, &mut out);
            }
            Err(error) => {
                out.extend_from_slice(b"no game data: ");
                escape(&error.to_string(), &mut out);
                out.push(b'\n');
            }
        },
    }
    let _ = std::fs::remove_dir_all(&root);
    out
}

fn dump_textures(folder: &str) -> Vec<u8> {
    let Some(install) = identify_install(Path::new(folder)) else {
        return b"not an install\n".to_vec();
    };
    let mut out = Vec::new();
    let root = scratch_folder("textures");
    match Vfs::new(&install) {
        Ok(vfs) => dump_conversion(&vfs, &root, "*.dds", true, 0, &mut out),
        Err(_) => out.extend_from_slice(b"no game data\n"),
    }
    let _ = std::fs::remove_dir_all(&root);
    out
}

/// One level read and written: what was read (the cells, the tree groups and
/// where they stand, the collision, the lights), the report of the writing, and
/// every file written. `full` adds the text of level.json.
#[allow(clippy::too_many_arguments)]
fn dump_one_level(
    vfs: &Vfs,
    name: &str,
    cell_size: f32,
    threads: usize,
    glb: bool,
    full: bool,
    out_root: &Path,
    out: &mut Vec<u8>,
) {
    out.extend_from_slice(b"level ");
    escape(name, out);
    out.push(b'\n');
    let mesh_line = |mesh: &Mesh| {
        format!(
            "vertices {} indices {} sections {} materials {} flags {}",
            mesh.vertices.len(),
            mesh.indices.len(),
            mesh.sections.len(),
            mesh.materials.len(),
            mesh.flags
        )
    };
    fn add_floats(to: &mut Vec<u8>, values: &[f32]) {
        for value in values {
            to.extend_from_slice(&value.to_bits().to_le_bytes());
        }
    }
    let mut run = || -> Result<(), String> {
        let level = read_level(vfs, name, cell_size, threads)?;
        out.extend_from_slice(b"name ");
        escape(&level.name, out);
        out.extend_from_slice(
            format!(
                "\nxrlc {}\nvisuals {} skipped {}\n",
                level.xrlc_version, level.visuals_total, level.visuals_skipped
            )
            .as_bytes(),
        );
        for warning in &level.warnings {
            out.extend_from_slice(b"warning ");
            escape(warning, out);
            out.push(b'\n');
        }
        out.extend_from_slice(format!("cells {}\n", level.cells.len()).as_bytes());
        for cell in &level.cells {
            out.extend_from_slice(
                format!("cell {} {} {}\n", cell.x, cell.y, mesh_line(&cell.mesh)).as_bytes(),
            );
        }
        out.extend_from_slice(format!("trees {}\n", level.trees.len()).as_bytes());
        for tree in &level.trees {
            let mut places = Vec::new();
            for instance in &tree.instances {
                add_floats(&mut places, instance);
            }
            out.extend_from_slice(
                format!(
                    "tree {} instances {} {}\n",
                    mesh_line(&tree.mesh),
                    tree.instances.len(),
                    crc_of(&places)
                )
                .as_bytes(),
            );
        }
        out.extend_from_slice(format!("collision {}\n", level.collision.len()).as_bytes());
        for cell in &level.collision {
            out.extend_from_slice(
                format!("cell {} {} {}\n", cell.x, cell.y, mesh_line(&cell.mesh)).as_bytes(),
            );
        }
        out.extend_from_slice(format!("lights {}\n", level.lights.len()).as_bytes());
        for light in &level.lights {
            let mut values = Vec::new();
            add_floats(&mut values, &light.color);
            add_floats(&mut values, &light.position);
            add_floats(&mut values, &light.direction);
            add_floats(&mut values, &[light.range]);
            out.extend_from_slice(
                format!(
                    "light {} {} {}\n",
                    light.light_type,
                    light.controller,
                    crc_of(&values)
                )
                .as_bytes(),
            );
        }
        let report = write_level(&level, out_root, glb, threads)?;
        out.extend_from_slice(
            format!(
                "written files {} bytes {} triangles {} collision {} tree instances {}\n",
                report.files,
                report.bytes,
                report.triangles,
                report.collision_triangles,
                report.tree_instances
            )
            .as_bytes(),
        );
        let folder = out_root.join("levels").join(path_from_utf8(&level.name));
        dump_folder(&folder, out);
        if full {
            out.extend_from_slice(&std::fs::read(folder.join("level.json")).unwrap_or_default());
        }
        Ok(())
    };
    if let Err(error) = run() {
        out.extend_from_slice(b"threw ");
        escape(&error, out);
        out.push(b'\n');
    }
}

/// A made-up level's files: vertex buffers of every layout, visuals of every
/// kind, trees, sliding windows, lights and collision, with faults in each.
/// `state` is the caller's run of made-up numbers, which goes on from where
/// this leaves it.
struct MadeUpLevel {
    level: Vec<u8>,
    geom: Vec<u8>,
    cform: Vec<u8>,
}

fn made_up_level(state: &Cell<u32>) -> MadeUpLevel {
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    fn u16(f: &mut Vec<u8>, v: u32) {
        f.extend_from_slice(&(v as u16).to_le_bytes());
    }
    fn u32(f: &mut Vec<u8>, v: u32) {
        f.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(f: &mut Vec<u8>, v: f32) {
        f.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    let noise = |f: &mut Vec<u8>, count: u32| {
        for _ in 0..count {
            f.push(next() as u8);
        }
    };
    // A number a float holds exactly: -2000..2000 over `scale`.
    let sane = |scale: f32| ((next() % 4001) as i32 - 2000) as f32 / scale;
    fn chunk(to: &mut Vec<u8>, id: u32, data: &[u8]) {
        u32(to, id);
        u32(to, data.len() as u32);
        to.extend_from_slice(data);
    }

    // The vertex layouts: each element's offset, type, usage and usage index.
    type El = (u16, u8, u8, u8);
    const LAYOUTS: [&[El]; 6] = [
        &[
            (0, 2, 0, 0),
            (12, 4, 3, 0),
            (16, 4, 6, 0),
            (20, 4, 7, 0),
            (24, 6, 5, 0),
            (28, 6, 5, 1),
        ],
        &[
            (0, 2, 0, 0),
            (12, 4, 3, 0),
            (16, 4, 6, 0),
            (20, 4, 7, 0),
            (24, 4, 10, 0),
            (28, 6, 5, 0),
        ],
        &[
            (0, 2, 0, 0),
            (12, 4, 3, 0),
            (16, 4, 6, 0),
            (20, 4, 7, 0),
            (24, 7, 5, 0),
        ],
        &[(0, 2, 0, 0), (12, 2, 3, 0), (24, 1, 5, 0), (32, 1, 5, 1)],
        &[
            (0, 3, 0, 0),
            (16, 8, 3, 0),
            (20, 10, 6, 0),
            (28, 10, 7, 0),
            (36, 15, 5, 0),
            (40, 11, 5, 1),
            (44, 8, 10, 0),
        ],
        &[
            (0, 2, 0, 0),
            (12, 9, 5, 0),
            (16, 3, 10, 0),
            (32, 13, 5, 1),
            (36, 16, 5, 2),
            (44, 5, 10, 1),
            (48, 12, 3, 0),
            (56, 0, 9, 0),
        ],
    ];
    let size_of = |kind: u8| -> u32 {
        if kind < 4 {
            (u32::from(kind) + 1) * 4
        } else if kind == 7 || kind == 10 || kind == 12 || kind == 16 {
            8
        } else {
            4
        }
    };

    // level.geom: the vertex buffers, the index buffers, the sliding windows.
    let vb_count = 1 + next() % 3;
    let mut vertex_counts: Vec<u32> = Vec::new();
    let mut vbs = Vec::new();
    u32(&mut vbs, vb_count);
    for _ in 0..vb_count {
        let layout = LAYOUTS[(next() % LAYOUTS.len() as u32) as usize];
        for &(offset, kind, usage, index) in layout {
            u16(&mut vbs, 0);
            u16(&mut vbs, u32::from(offset));
            vbs.extend_from_slice(&[kind, 0, usage, index]);
        }
        u16(&mut vbs, 0xFF);
        u16(&mut vbs, 0);
        vbs.extend_from_slice(&[17, 0, 0, 0]);
        let count = 20 + next() % 200;
        vertex_counts.push(count);
        u32(&mut vbs, count);
        for _ in 0..count {
            for &(_, kind, usage, _) in layout {
                if kind < 4 {
                    for _ in 0..=kind {
                        f32(&mut vbs, sane(if usage == 0 { 8.0 } else { 64.0 }));
                    }
                } else if kind == 15 || kind == 16 {
                    for _ in 0..size_of(kind) / 2 {
                        // No infinities, and nothing that is not a number.
                        u16(&mut vbs, next() & 0xBFFF);
                    }
                } else {
                    noise(&mut vbs, size_of(kind));
                }
            }
        }
    }
    let ib_count = 1 + next() % 2;
    let mut ibs = Vec::new();
    u32(&mut ibs, ib_count);
    for _ in 0..ib_count {
        let count = 3 * (30 + next() % 200);
        u32(&mut ibs, count);
        for _ in 0..count {
            let index = next() % 16;
            u16(&mut ibs, if next() % 300 == 0 { 500 } else { index });
        }
    }
    let mut geom = Vec::new();
    chunk(&mut geom, 9, &vbs);
    chunk(&mut geom, 10, &ibs);
    if next() % 4 != 0 {
        let mut swis = Vec::new();
        let count = 1 + next() % 3;
        u32(&mut swis, count);
        for _ in 0..count {
            noise(&mut swis, 16);
            let windows = next() % 3;
            u32(&mut swis, windows);
            for _ in 0..windows {
                u32(&mut swis, 3 * (next() % 10));
                u16(&mut swis, next() % 20);
                u16(&mut swis, next() % 100);
            }
        }
        chunk(&mut geom, 11, &swis);
    }

    // The file called level: the header, the shaders, the visuals, the lights.
    let mut level_file = Vec::new();
    if next() % 8 != 0 {
        let mut header = Vec::new();
        u16(&mut header, 13 + next() % 2);
        u16(&mut header, 0);
        chunk(&mut level_file, 1, &header);
    }
    const SHADER_NAMES: [&str; 9] = [
        "",
        "default/wood\\wood_board1,lmap#1_1",
        "def_shaders\\def_aref/trees\\trees_fuflo",
        "details\\set/Terrain\\Terrain_made_up,terrain\\terrain_made_up_mask",
        "noslash",
        "effects\\water/water\\water_studen,,levels_dummy,",
        "models\\selflight/lights\\lights_a",
        "default/",
        "/wood\\wood_plank,LMAP#2_3",
    ];
    let shader_count = 3 + next() % 7;
    {
        let mut shaders = Vec::new();
        u32(&mut shaders, shader_count);
        for name in &SHADER_NAMES[..shader_count as usize] {
            shaders.extend_from_slice(name.as_bytes());
            shaders.push(0);
        }
        chunk(&mut level_file, 2, &shaders);
    }
    // A geometry container: where a visual's vertices and indices are.
    #[derive(Clone, Copy, Default)]
    struct Container {
        vb: u32,
        v_base: u32,
        v_count: u32,
        ib: u32,
        i_base: u32,
        i_count: u32,
        shader: u32,
    }
    let container = || {
        let vb = next() % vb_count;
        let v_base = next() % (vertex_counts[vb as usize] - 16);
        let v_count = 16 + next() % (vertex_counts[vb as usize] - 16 - v_base + 1);
        let ib = next() % ib_count;
        let i_base = 3 * (next() % 20);
        let i_count = 3 * (1 + next() % 8);
        let shader = next() % (shader_count + 2);
        Container {
            vb,
            v_base,
            v_count,
            ib,
            i_base,
            i_count,
            shader,
        }
    };
    let mut tree_kinds = [Container::default(); 3];
    for kind in &mut tree_kinds {
        *kind = container();
    }
    let visual_count = 20 + next() % 40;
    let oddity = next() % 12;
    let odd_at = next() % visual_count;
    {
        let mut visuals = Vec::new();
        for i in 0..visual_count {
            const TYPES: [u8; 24] = [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 2, 7, 7, 7, 11, 11, 1, 1, 6, 3, 10, 8, 0,
            ];
            let kind = TYPES[(next() % 24) as usize];
            let tree = kind == 7 || kind == 11;
            let fault = next() % 40;
            let mut c = container();
            if tree {
                c = tree_kinds[(next() % 3) as usize];
            }
            if fault == 1 {
                c.vb = vb_count;
            }
            if fault == 2 {
                c.i_count = 300_000;
            }
            let mut ogf = Vec::new();
            if fault != 4 {
                let mut header = vec![4, kind];
                u16(&mut header, c.shader);
                noise(&mut header, 28);
                chunk(&mut ogf, 1, &header);
            }
            if fault != 0 {
                let mut gc = Vec::new();
                for value in [c.vb, c.v_base, c.v_count, c.ib, c.i_base, c.i_count] {
                    u32(&mut gc, value);
                }
                if fault == 3 {
                    gc.truncate(8);
                }
                chunk(&mut ogf, 21, &gc);
            }
            if kind == 2 && next() % 3 != 0 {
                let mut swi = Vec::new();
                noise(&mut swi, 16);
                let windows = next() % 3;
                u32(&mut swi, windows);
                for _ in 0..windows {
                    u32(&mut swi, 3 * (next() % 10));
                    u16(&mut swi, 1 + next() % 6);
                    u16(&mut swi, next() % 100);
                }
                chunk(&mut ogf, 6, &swi);
            }
            if tree && fault != 5 {
                let mut def = Vec::new();
                for _ in 0..16 {
                    f32(&mut def, sane(16.0));
                }
                noise(&mut def, 24);
                chunk(&mut ogf, 12, &def);
            }
            if kind == 11 && next() % 4 != 0 {
                let mut sc = Vec::new();
                u32(&mut sc, next() % 4);
                chunk(&mut ogf, 20, &sc);
            }
            let mut id = i;
            if i == odd_at && oddity == 1 {
                id |= 0x8000_0000;
            } else if i == odd_at && oddity == 2 {
                id = 1000 + i;
            } else if i == odd_at && oddity == 3 && i > 0 {
                id = i - 1;
            }
            chunk(&mut visuals, id, &ogf);
        }
        chunk(&mut level_file, 3, &visuals);
    }
    if next() % 5 != 0 {
        let mut lights = Vec::new();
        let count = next() % 5;
        for _ in 0..count {
            u32(&mut lights, next() % 4);
            u32(&mut lights, 1 + next() % 3);
            for _ in 0..26 {
                f32(&mut lights, sane(16.0));
            }
        }
        let extra = next() % 50;
        noise(&mut lights, extra);
        chunk(&mut level_file, 6, &lights);
    }

    // level.cform: the collision's vertices and triangles, each with its game
    // material.
    let mut cform = Vec::new();
    {
        let vertices = 30 + next() % 100;
        let faces = 20 + next() % 200;
        u32(&mut cform, 4);
        u32(&mut cform, vertices);
        u32(&mut cform, faces);
        noise(&mut cform, 24);
        for _ in 0..vertices * 3 {
            f32(&mut cform, sane(8.0));
        }
        for _ in 0..faces {
            for _ in 0..3 {
                let corner = next() % vertices;
                u32(
                    &mut cform,
                    if next() % 40 == 0 {
                        vertices + corner
                    } else {
                        corner
                    },
                );
            }
            let material = next() % 5;
            u32(&mut cform, material | ((next() & 0x3FFFF) << 14));
        }
        if next() % 15 == 0 {
            let cut = 1 + (next() % 40) as usize;
            cform.truncate(cform.len() - cut);
        }
    }

    MadeUpLevel {
        level: level_file,
        geom,
        cform,
    }
}

fn dump_level_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let MadeUpLevel {
        level: level_file,
        geom,
        cform,
    } = made_up_level(&state);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };

    // The install: what marks the game, and the level's files loose under gamedata.
    let root = scratch_folder(&format!("level-{seed}"));
    let install = root.join("install");
    write_made_up(&install.join("fsgame.ltx"), b"; made up\n");
    const MARKS: [&str; 3] = ["bin/XR_3DA.exe", "bin/xrEngine.exe", "Stalker-COP.exe"];
    write_made_up(&install.join(MARKS[(next() % 3) as usize]), b"x");
    const LEVEL_NAMES: [&str; 3] = ["l01_made_up", "Zaton", "k00.marsh"];
    let level_name = LEVEL_NAMES[(next() % 3) as usize];
    let levels = install.join("gamedata").join("levels");
    write_made_up(&levels.join(level_name).join("level"), &level_file);
    write_made_up(&levels.join(level_name).join("level.geom"), &geom);
    if next() % 5 != 0 {
        write_made_up(&levels.join(level_name).join("level.cform"), &cform);
    }
    write_made_up(
        &levels
            .join(level_name)
            .join("terrain")
            .join("terrain_made_up.dds"),
        b"x",
    );
    write_made_up(&levels.join("empty").join("level"), b"x");
    write_made_up(&levels.join("deep").join("inner").join("level"), b"x");
    write_made_up(&levels.join("nolevel").join("level.geom"), b"x");
    const CELL_SIZES: [f32; 3] = [10000.0, 2500.0, 50000.0];
    let cell_size = CELL_SIZES[(next() % 3) as usize];
    let threads = (next() % 3) as usize;

    let mut out = Vec::new();
    match identify_install(&install) {
        None => out.extend_from_slice(b"not an install\n"),
        Some(found) => match Vfs::new(&found) {
            Ok(vfs) => {
                for name in list_levels(&vfs) {
                    out.extend_from_slice(b"listed ");
                    escape(&name, &mut out);
                    out.push(b'\n');
                }
                dump_one_level(
                    &vfs,
                    level_name,
                    cell_size,
                    threads,
                    true,
                    true,
                    &root.join("out"),
                    &mut out,
                );
                dump_one_level(
                    &vfs,
                    "empty",
                    cell_size,
                    threads,
                    false,
                    true,
                    &root.join("out"),
                    &mut out,
                );
                dump_one_level(
                    &vfs,
                    "nowhere",
                    cell_size,
                    threads,
                    false,
                    true,
                    &root.join("out"),
                    &mut out,
                );
            }
            Err(error) => {
                out.extend_from_slice(b"no game data: ");
                escape(&error.to_string(), &mut out);
                out.push(b'\n');
            }
        },
    }
    let _ = std::fs::remove_dir_all(&root);
    out
}

fn dump_levels(folder: &str) -> Vec<u8> {
    let Some(install) = identify_install(Path::new(folder)) else {
        return b"not an install\n".to_vec();
    };
    let mut out = Vec::new();
    let root = scratch_folder("levels");
    match Vfs::new(&install) {
        Ok(vfs) => {
            for name in list_levels(&vfs) {
                dump_one_level(&vfs, &name, 10000.0, 0, false, false, &root, &mut out);
            }
        }
        Err(_) => out.extend_from_slice(b"no game data\n"),
    }
    let _ = std::fs::remove_dir_all(&root);
    out
}

// ---- The conversion of an install ----

fn replace_all(text: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        if text[at..].starts_with(from) {
            out.extend_from_slice(to);
            at += from.len();
        } else {
            out.push(text[at]);
            at += 1;
        }
    }
    out
}

/// A manifest's text with what differs from run to run taken out: the seconds,
/// and whatever `masks` names (the install's folder, the fingerprints: they
/// have the files' times in them).
fn masked_manifest(out_root: &Path, masks: &[(String, String)]) -> Vec<u8> {
    let mut text = std::fs::read(out_root.join("manifest.json")).unwrap_or_default();
    for (from, to) in masks {
        if !from.is_empty() {
            text = replace_all(&text, from.as_bytes(), to.as_bytes());
        }
    }
    const KEY: &[u8] = b"\"seconds\": ";
    if let Some(seconds) = text.windows(KEY.len()).position(|window| window == KEY)
        && let Some(end) = text[seconds..].iter().position(|&b| b == b',')
    {
        text.splice(seconds + KEY.len()..seconds + end, *b"S");
    }
    text
}

fn dump_status(out_root: &Path, fingerprint: &str, label: &str, out: &mut Vec<u8>) {
    let status = read_data_status(out_root, fingerprint);
    let state = match status.state {
        DataState::Missing => "missing",
        DataState::Outdated => "outdated",
        DataState::Current => "current",
    };
    out.extend_from_slice(
        format!(
            "status {label}: {state} outdated {:08x} converter [{}] changed {}\n",
            status.outdated_steps, status.converter, status.source_changed as u8
        )
        .as_bytes(),
    );
}

fn dump_converted_from(out_root: &Path, root: &Path, out: &mut Vec<u8>) {
    match converted_from(out_root) {
        None => out.extend_from_slice(b"from nothing\n"),
        Some(from) => out.extend_from_slice(
            format!(
                "from {} {}\n",
                from.game.short(),
                path_to_utf8(&lexically_relative(&from.root, root)).replace('\\', "/")
            )
            .as_bytes(),
        ),
    }
}

/// One run of the conversion into a folder: its report, how its progress was
/// told, every file in the folder afterwards, the indexes and the manifest.
#[allow(clippy::too_many_arguments)]
fn dump_convert_run(
    vfs: &Vfs,
    out_root: &Path,
    label: &str,
    steps: u32,
    pattern: &str,
    levels: &[String],
    glb: bool,
    enhance: bool,
    threads: usize,
    masks: &[(String, String)],
    out: &mut Vec<u8>,
) {
    out.extend_from_slice(format!("run {label}: steps {steps:08x} pattern ").as_bytes());
    escape(pattern, out);
    out.extend_from_slice(b" levels");
    for level in levels {
        out.push(b' ');
        escape(level, out);
    }
    out.extend_from_slice(
        format!(
            " glb {} enhance {} threads {threads}\n",
            glb as u8, enhance as u8
        )
        .as_bytes(),
    );
    let told: Mutex<BTreeMap<String, (Vec<usize>, usize)>> = Mutex::new(BTreeMap::new());
    let progress = |step: &str, done: usize, total: usize| {
        let mut told = told.lock().unwrap();
        let of = told.entry(step.to_string()).or_default();
        of.0.push(done);
        of.1 = total;
    };
    let options = ConversionOptions {
        steps,
        pattern: pattern.to_string(),
        levels: levels.to_vec(),
        write_glb: glb,
        enhance_textures: enhance,
        gpu_textures: None,
        threads,
        progress: Some(&progress),
    };
    match convert_install(vfs, out_root, &options) {
        Ok(report) => {
            for (name, step) in &report.steps {
                out.extend_from_slice(
                    format!(
                        "step {name} converted {} failed {} bytes {}\n",
                        step.converted, step.failed, step.bytes_out
                    )
                    .as_bytes(),
                );
                for error in &step.errors {
                    out.extend_from_slice(b"error ");
                    escape(error, out);
                    out.push(b'\n');
                }
            }
            out.extend_from_slice(format!("warnings {}\n", report.warnings.len()).as_bytes());
            for warning in &report.warnings {
                escape(warning, out);
                out.push(b'\n');
            }
        }
        Err(error) => {
            out.extend_from_slice(b"threw ");
            escape(&error.to_string(), out);
            out.push(b'\n');
        }
    }
    // The threads tell their progress in any order: what has to hold is that each
    // count comes once.
    for (name, (mut counts, total)) in told.into_inner().unwrap() {
        counts.sort_unstable();
        let each = counts.iter().enumerate().all(|(i, &done)| done == i + 1);
        out.extend_from_slice(
            format!(
                "progress {name} {} of {total}{}",
                counts.len(),
                if each {
                    " each once\n"
                } else {
                    " NOT each once\n"
                }
            )
            .as_bytes(),
        );
    }
    // Every file but the manifest (the times in it differ from run to run), which
    // follows as text.
    let mut folder = Vec::new();
    dump_folder(out_root, &mut folder);
    const MANIFEST: &[u8] = b"\nmanifest.json\t";
    if let Some(manifest) = folder
        .windows(MANIFEST.len())
        .position(|window| window == MANIFEST)
    {
        let end = folder[manifest + 1..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(folder.len(), |end| manifest + 1 + end);
        folder.drain(manifest..end);
    }
    out.extend_from_slice(&folder);
    for index in ["models.json", "animations.json", "physics.json"] {
        out.extend_from_slice(format!("index {index}\n").as_bytes());
        out.extend_from_slice(&std::fs::read(out_root.join(index)).unwrap_or_default());
    }
    out.extend_from_slice(b"manifest\n");
    out.extend_from_slice(&masked_manifest(out_root, masks));
}

fn dump_convert_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    // The level first (its maker takes the numbers it needs).
    let level = made_up_level(&state);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    fn u16(f: &mut Vec<u8>, v: u32) {
        f.extend_from_slice(&(v as u16).to_le_bytes());
    }
    fn u32(f: &mut Vec<u8>, v: u32) {
        f.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(f: &mut Vec<u8>, v: f32) {
        f.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    let noise = |count: u32| -> Vec<u8> { (0..count).map(|_| next() as u8).collect() };
    // A number a float holds exactly: -2000..2000 over `scale`.
    let sane = |scale: f32| ((next() % 4001) as i32 - 2000) as f32 / scale;
    fn chunk(id: u32, data: &[u8]) -> Vec<u8> {
        let mut to = Vec::new();
        u32(&mut to, id);
        u32(&mut to, data.len() as u32);
        to.extend_from_slice(data);
        to
    }
    fn header(kind: u8) -> Vec<u8> {
        vec![4, kind, 0, 0]
    }

    // A model's texture and shader (OGF_TEXTURE): a name that is not ASCII among
    // them, and shaders of every way of blending.
    let make_texture = || -> Vec<u8> {
        const TEXTURES: [&[u8]; 5] = [
            b"wood\\wood_board1",
            b"act\\act_stalker",
            b"Prop\\Prop_Barrel.dds",
            b"detail\\detail_\xf2\xf0\xe0\xe2\xe0",
            b"a,b\\c",
        ];
        const SHADERS: [&[u8]; 6] = [
            b"default",
            b"def_shaders\\def_aref",
            b"models\\lightplanes",
            b"effects\\wallmark",
            b"glass",
            b"Models/Model",
        ];
        let mut texture = TEXTURES[(next() % 5) as usize].to_vec();
        texture.push(0);
        texture.extend_from_slice(SHADERS[(next() % 6) as usize]);
        texture.push(0);
        texture
    };
    // A static leaf: vertices with a normal and one UV set, and triangles between
    // them.
    let make_leaf = || -> Vec<u8> {
        let texture = make_texture();
        let count = 4 + next() % 6;
        let mut vertices = Vec::new();
        u32(&mut vertices, 0x112);
        u32(&mut vertices, count);
        for _ in 0..count {
            for _ in 0..3 {
                f32(&mut vertices, sane(8.0));
            }
            f32(&mut vertices, 0.0);
            f32(&mut vertices, 1.0);
            f32(&mut vertices, 0.0);
            for _ in 0..2 {
                f32(&mut vertices, sane(100.0));
            }
        }
        let corners = 3 * (1 + next() % 4);
        let mut indices = Vec::new();
        u32(&mut indices, corners);
        for _ in 0..corners {
            u16(&mut indices, next() % count);
        }
        [
            chunk(1, &header(0)),
            chunk(2, &texture),
            chunk(3, &vertices),
            chunk(4, &indices),
        ]
        .concat()
    };
    // A static model: a leaf, two under a hierarchy, or one of three that cannot be
    // read.
    let make_static = || -> Vec<u8> {
        let variant = next() % 6;
        if variant < 4 {
            return make_leaf();
        }
        if variant == 4 {
            let first = make_leaf();
            let second = make_leaf();
            return [
                chunk(1, &header(1)),
                chunk(9, &[chunk(0, &first), chunk(1, &second)].concat()),
            ]
            .concat();
        }
        let broken = next() % 3;
        if broken == 0 {
            return noise(40);
        }
        if broken == 1 {
            return chunk(1, &[2, 0, 0, 0]);
        }
        let mut leaf = make_leaf();
        leaf.truncate(leaf.len() / 2);
        leaf
    };
    // A skeleton: up to three bones with their physics (a mass that is not a number
    // now and then), one skinned leaf, and sometimes user data, motion references
    // of either kind, no physics at all, or a file cut short.
    let make_skeleton = || -> Vec<u8> {
        const BONE_NAMES: [&str; 3] = ["Root", "Arm", "Hand"];
        const PARENTS: [&str; 3] = ["", "root", "arm"];
        const MATERIALS: [&str; 3] = ["objects\\metal", "default_object", "Creatures/Actor"];
        let bones = 1 + next() % 3;
        let mut names = Vec::new();
        u32(&mut names, bones);
        for b in 0..bones as usize {
            names.extend_from_slice(BONE_NAMES[b].as_bytes());
            names.push(0);
            names.extend_from_slice(PARENTS[b].as_bytes());
            names.push(0);
            names.extend_from_slice(&[0u8; 60]);
        }
        let mut ik = Vec::new();
        for _ in 0..bones {
            u32(&mut ik, 1);
            ik.extend_from_slice(MATERIALS[(next() % 3) as usize].as_bytes());
            ik.push(0);
            u16(&mut ik, next() % 4);
            u16(&mut ik, next() % 8);
            for _ in 0..9 {
                f32(&mut ik, sane(2000.0));
            }
            for _ in 0..18 {
                // The box's centre and half size, then the sphere and the cylinder.
                f32(&mut ik, sane(100.0));
            }
            u32(&mut ik, next() % 6);
            for _ in 0..12 {
                f32(&mut ik, sane(100.0));
            }
            for _ in 0..2 {
                f32(&mut ik, sane(10.0));
            }
            u32(&mut ik, next() % 4);
            for _ in 0..3 {
                f32(&mut ik, sane(1.0));
            }
            for _ in 0..6 {
                f32(&mut ik, sane(500.0));
            }
            let odd = next() % 8;
            if odd == 0 {
                u32(&mut ik, 0x7F80_0000);
            } else if odd == 1 {
                u32(&mut ik, 0x7FC0_0000);
            } else {
                f32(&mut ik, sane(4.0));
            }
            for _ in 0..3 {
                f32(&mut ik, sane(100.0));
            }
        }
        let count = 3 + next() % 4;
        let mut vertices = Vec::new();
        u32(&mut vertices, 2);
        u32(&mut vertices, count);
        for _ in 0..count {
            u16(&mut vertices, next() % bones);
            u16(&mut vertices, next() % bones);
            for _ in 0..3 {
                f32(&mut vertices, sane(8.0));
            }
            for v in [0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
                f32(&mut vertices, v);
            }
            f32(&mut vertices, (next() % 5) as f32 / 4.0);
            for _ in 0..2 {
                f32(&mut vertices, sane(100.0));
            }
        }
        let corners = 3 * (1 + next() % 3);
        let mut indices = Vec::new();
        u32(&mut indices, corners);
        for _ in 0..corners {
            u16(&mut indices, next() % count);
        }
        let texture = make_texture();
        let leaf = [
            chunk(1, &header(5)),
            chunk(2, &texture),
            chunk(3, &vertices),
            chunk(4, &indices),
        ]
        .concat();
        let mut file = [chunk(1, &header(3)), chunk(13, &names)].concat();
        if next() % 5 != 0 {
            file.extend_from_slice(&chunk(16, &ik));
        }
        if next() % 2 == 0 {
            file.extend_from_slice(&chunk(17, b"[x]\r\nk = v\r\n"));
        }
        let refs = next() % 3;
        if refs == 1 {
            let mut list = Vec::new();
            u32(&mut list, 2);
            list.extend_from_slice(b"actors\\a\0actors\\b\0");
            file.extend_from_slice(&chunk(24, &list));
        } else if refs == 2 {
            file.extend_from_slice(&chunk(19, b"actors\\stalker_animation,actors\\b\0"));
        }
        file.extend_from_slice(&chunk(9, &chunk(0, &leaf)));
        if next() % 7 == 0 {
            file.truncate(file.len() * 3 / 4);
        }
        file
    };
    // Motions: two bones in one partition and one motion of two frames (a name that
    // is not ASCII among them); a version that is refused, half a file or noise now
    // and then.
    let make_omf = || -> Vec<u8> {
        const MOTION_NAMES: [&[u8]; 3] = [b"Idle_0", b"Walk_Fwd", b"\xe1\xe5\xe3"];
        let name = MOTION_NAMES[(next() % 3) as usize];
        let mut params = Vec::new();
        u16(&mut params, if next() % 9 == 0 { 5 } else { 4 });
        u16(&mut params, 1);
        params.extend_from_slice(b"Body\0");
        u16(&mut params, 2);
        params.extend_from_slice(b"Root\0");
        u32(&mut params, 0);
        params.extend_from_slice(b"Arm\0");
        u32(&mut params, 1);
        u16(&mut params, 1);
        params.extend_from_slice(name);
        params.push(0);
        u32(&mut params, next() % 256);
        u16(&mut params, 0);
        u16(&mut params, 0);
        for _ in 0..4 {
            f32(&mut params, sane(100.0));
        }
        u32(&mut params, 1);
        params.extend_from_slice(b"step\r\n");
        u32(&mut params, 1);
        f32(&mut params, 0.1);
        f32(&mut params, 0.2);
        let mut motion = name.to_vec();
        motion.push(0);
        u32(&mut motion, 2);
        motion.push(2); // The root: one rotation, no translation keys.
        for _ in 0..4 {
            u16(&mut motion, next());
        }
        for _ in 0..3 {
            f32(&mut motion, sane(100.0));
        }
        motion.push(1); // The arm: a rotation and a translation for each frame.
        u32(&mut motion, 0);
        for _ in 0..8 {
            u16(&mut motion, next());
        }
        u32(&mut motion, 0);
        motion.extend_from_slice(&noise(6));
        for _ in 0..6 {
            f32(&mut motion, sane(100.0));
        }
        let mut count = Vec::new();
        u32(&mut count, 1);
        let mut file = [
            chunk(15, &params),
            chunk(14, &[chunk(0, &count), chunk(1, &motion)].concat()),
        ]
        .concat();
        let fault = next() % 6;
        if fault == 0 {
            file.truncate(file.len() / 2);
        } else if fault == 1 {
            file = noise(30);
        }
        file
    };
    // A small block-compressed texture with noise for pixels.
    let make_dds = || -> Vec<u8> {
        fn put(f: &mut [u8], o: usize, v: u32) {
            f[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
        let w = 4u32 << (next() % 2);
        let h = 4u32 << (next() % 2);
        let dxt5 = next() % 2 == 0;
        let mut f = vec![0u8; 128];
        f[..4].copy_from_slice(b"DDS ");
        put(&mut f, 4, 124);
        put(&mut f, 8, 0x1007);
        put(&mut f, 12, h);
        put(&mut f, 16, w);
        put(&mut f, 28, 1);
        put(&mut f, 76, 32);
        put(&mut f, 80, 0x4);
        f[84..88].copy_from_slice(if dxt5 { b"DXT5" } else { b"DXT1" });
        f.extend_from_slice(&noise((w / 4) * (h / 4) * if dxt5 { 16 } else { 8 }));
        f
    };

    // The install: what marks the game, and loose files under gamedata for every
    // step.
    let root = scratch_folder(&format!("convert-{seed}"));
    let install = root.join("install");
    write_made_up(&install.join("fsgame.ltx"), b"; made up\n");
    const MARKS: [&str; 3] = ["bin/XR_3DA.exe", "bin/xrEngine.exe", "Stalker-COP.exe"];
    write_made_up(&install.join(MARKS[(next() % 3) as usize]), b"x");
    const LEVEL_NAMES: [&str; 2] = ["l01_made_up", "zaton"];
    let level_name = LEVEL_NAMES[(next() % 2) as usize];
    let gamedata = install.join("gamedata");
    write_made_up(&gamedata.join("textures/wood/wood_board1.dds"), &make_dds());
    write_made_up(&gamedata.join("textures/act/act_stalker.dds"), &make_dds());
    write_made_up(&gamedata.join("textures/ui/ui_common.dds"), &make_dds());
    write_made_up(&gamedata.join("textures/prop/broken.dds"), &noise(50));
    write_made_up(&gamedata.join("meshes/props/box.ogf"), &make_static());
    write_made_up(&gamedata.join("meshes/props/barrel.ogf"), &make_static());
    write_made_up(
        &gamedata.join("meshes/actors/stalker.ogf"),
        &make_skeleton(),
    );
    write_made_up(&gamedata.join("meshes/actors/zombie.ogf"), &make_skeleton());
    write_made_up(
        &gamedata
            .join("levels")
            .join(level_name)
            .join("meshes/brk.ogf"),
        &make_static(),
    );
    write_made_up(&gamedata.join("meshes/readme.txt"), b"not a model\n");
    write_made_up(&gamedata.join("meshes/actors/stalker.omf"), &make_omf());
    write_made_up(&gamedata.join("meshes/actors/extra.omf"), &make_omf());
    write_made_up(
        &gamedata.join("levels").join(level_name).join("level"),
        &level.level,
    );
    write_made_up(
        &gamedata.join("levels").join(level_name).join("level.geom"),
        &level.geom,
    );
    write_made_up(
        &gamedata.join("levels").join(level_name).join("level.cform"),
        &level.cform,
    );
    write_made_up(&gamedata.join("levels/empty/level"), b"x");

    // Text: Windows-1251 and UTF-8, and XML declarations of every kind (the
    // encoding in other letters, said to be UTF-8 already, past the 200 bytes that
    // are searched, and with the 200th byte in the middle of a letter).
    const HELLO: &[u8] = b"\xcf\xf0\xe8\xe2\xe5\xf2"; // In Windows-1251.
    write_made_up(
        &gamedata.join("configs/system.ltx"),
        &[b"[actor]\nname = ", HELLO, b" ; a comment\n"].concat(),
    );
    let declaration = next() % 5;
    let xml: Vec<u8> = if declaration == 0 {
        [
            b"<?xml version=\"1.0\" encoding=\"windows-1251\" ?>\n<w>",
            HELLO,
            b"</w>\n",
        ]
        .concat()
    } else if declaration == 1 {
        [
            b"<?xml version='1.0' Encoding=\"WINDOWS-1251\"?>\n<w>",
            HELLO,
            b"</w>\n",
        ]
        .concat()
    } else if declaration == 2 {
        b"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<w>\xd0\x9f\xd1\x80</w>\n".to_vec()
    } else if declaration == 3 {
        [
            b"<!--",
            &[b'x'; 185][..],
            b"-->\n<?xml version=\"1.0\" encoding=\"windows-1251\"?>\n<w/>\n",
        ]
        .concat()
    } else {
        [
            b"a",
            &HELLO.repeat(20)[..],
            b"<?xml encoding=\"windows-1251\"?>\n",
        ]
        .concat()
    };
    write_made_up(&gamedata.join("configs/ui/ui_main.xml"), &xml);
    write_made_up(
        &gamedata.join("configs/text/rus/strings.xml"),
        &[
            b"b",
            &HELLO.repeat(10)[..],
            b"<?xml encoding=\"windows-1251\"?><string_table/>\n",
        ]
        .concat(),
    );
    write_made_up(&gamedata.join("configs/empty.xml"), b"");
    write_made_up(
        &gamedata.join("configs/gameplay/.ltx"),
        &[HELLO, b"\n"].concat(),
    );
    write_made_up(&gamedata.join("configs/blob.bin"), &noise(50));
    write_made_up(&gamedata.join("configs/noext"), &noise(20));
    write_made_up(&gamedata.join("config/old_style.ltx"), b"[old]\n");
    write_made_up(
        &gamedata.join("scripts/_g.script"),
        &[b"-- ", HELLO, b"\nfunction f() end\n"].concat(),
    );
    write_made_up(
        &gamedata.join("scripts/notes.TXT"),
        &[HELLO, b"\r\n"].concat(),
    );
    write_made_up(&gamedata.join("scripts/lib.lua"), b"x = 1\n");
    write_made_up(&gamedata.join("scripts/stalker_tools.dat"), &noise(10));

    // What is copied as it is, and what is not.
    write_made_up(&gamedata.join("game.graph"), &noise(30));
    write_made_up(&gamedata.join("sounds/weapons/shot.ogg"), &noise(40));
    write_made_up(&gamedata.join("spawns/all.spawn"), &noise(40));
    write_made_up(&gamedata.join("ai/alife.x"), &noise(8));
    write_made_up(&gamedata.join("anims/cam.anm"), &noise(8));
    write_made_up(&gamedata.join("video/intro.ogm"), &noise(16));
    write_made_up(&gamedata.join("clip.mp4"), &noise(16));
    write_made_up(&gamedata.join("shaders.xr"), &noise(16));
    write_made_up(
        &gamedata.join("textures/ui/ui_font.ini"),
        b"[symbol_coords]\n",
    );
    write_made_up(&gamedata.join("textures/ui/skipped.txt"), b"x");
    write_made_up(&gamedata.join("other.bin"), b"x");
    for name in [
        "level.ai",
        "level.game",
        "level.spawn",
        "level.other",
        "level_rs.spawn",
        "stalker.details",
    ] {
        write_made_up(
            &gamedata.join("levels").join(level_name).join(name),
            &noise(12),
        );
    }

    let enhance = next() % 4 == 0;
    let glb = next() % 2 == 0;
    let threads = (next() % 3) as usize;
    let some_steps = (next() % 128) | STEP_MODELS;
    const PATTERNS: [&str; 4] = ["*stalker*", "meshes\\props\\*", "configs\\*", "*.ogf"];
    let some_pattern = PATTERNS[(next() % 4) as usize];
    let two_levels = next() % 2 == 0;
    let there = next() % 8;
    let onto_steps = (1u32 << (next() % 7)) | STEP_TEXT;
    let onto_limited = next() % 3 == 0;

    let mut out = Vec::new();
    match identify_install(&install) {
        None => out.extend_from_slice(b"not an install\n"),
        Some(found) => {
            let run = |out: &mut Vec<u8>| -> Result<(), String> {
                let fingerprint = Vfs::source_fingerprint(&found);
                let source = json_escape(&path_to_utf8(&found.root));
                let mut masks = vec![
                    (source.clone(), "ROOT".to_string()),
                    (fingerprint.clone(), "FP1".to_string()),
                ];
                let out1 = root.join("out1");
                {
                    let vfs = Vfs::new(&found)?;
                    // Everything; then some steps for some files on top; then a level by its name.
                    dump_status(&out1, "", "before", out);
                    dump_convert_run(
                        &vfs,
                        &out1,
                        "all",
                        STEP_ALL,
                        "*",
                        &[],
                        glb,
                        enhance,
                        threads,
                        &masks,
                        out,
                    );
                    dump_status(&out1, "", "all, not compared", out);
                    dump_status(&out1, &fingerprint, "all, the same source", out);
                    dump_status(&out1, "0123456789abcdef", "all, another source", out);
                    dump_converted_from(&out1, &root, out);
                    dump_convert_run(
                        &vfs,
                        &out1,
                        "some",
                        some_steps,
                        some_pattern,
                        &[],
                        false,
                        enhance,
                        threads,
                        &masks,
                        out,
                    );
                    dump_status(&out1, &fingerprint, "some", out);
                    let mut levels = Vec::new();
                    if two_levels {
                        levels.push("nowhere".to_string());
                    }
                    levels.push(level_name.to_string());
                    dump_convert_run(
                        &vfs,
                        &out1,
                        "levels",
                        STEP_LEVELS | STEP_COPY,
                        "*",
                        &levels,
                        glb,
                        false,
                        threads,
                        &masks,
                        out,
                    );
                    dump_status(&out1, &fingerprint, "levels", out);
                    // Some files into a folder with nothing in it: no step is whole.
                    let out2 = root.join("out2");
                    dump_convert_run(
                        &vfs,
                        &out2,
                        "fresh",
                        STEP_MODELS | STEP_ANIMATIONS | STEP_PHYSICS | STEP_TEXT | STEP_COPY,
                        some_pattern,
                        &[],
                        false,
                        false,
                        threads,
                        &masks,
                        out,
                    );
                    dump_status(&out2, &fingerprint, "fresh", out);

                    // Onto a manifest that is already there: not one, another format, the old
                    // layout (current and too old), the new one (whole, mixed, with odd numbers),
                    // empty.
                    const STEP_NAMES: [&str; 7] = [
                        "textures",
                        "models",
                        "animations",
                        "physics",
                        "levels",
                        "text",
                        "copy",
                    ];
                    let head = "{\"format\": \"noolith-converted-data\", ";
                    let each = |entry: &str| {
                        STEP_NAMES
                            .iter()
                            .map(|name| format!("\"{name}\": {entry}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    let before = match there {
                        0 => "not a manifest".to_string(),
                        1 => "{\"format\": \"something-else\", \"manifestVersion\": 2, \"steps\": {\"models\": {\"converter\": \"0.4.3\", \"complete\": true}}}".to_string(),
                        2 | 3 => format!(
                            "{head}\"converter\": \"{}\", \"source\": \"{source}\", \"steps\": {{{}}}}}",
                            if there == 2 { "0.4.3" } else { "0.4.0" },
                            each("{\"converted\": 3, \"failed\": 1, \"bytes\": 100}")
                        ),
                        4 => format!(
                            "{head}\"manifestVersion\": 2, \"steps\": {{{}}}}}",
                            each(&format!("{{\"converter\": \"0.4.3\", \"complete\": true, \"sourceFingerprint\": \"{fingerprint}\", \"converted\": 7.5, \"failed\": 2.9, \"bytes\": 1e15}}"))
                        ),
                        5 => format!(
                            "{head}\"manifestVersion\": 2, \"steps\": {{\"textures\": {{\"converter\": \"0.4.0\", \"complete\": true}}, \
                             \"models\": {{\"converter\": \"0.4.0\", \"complete\": true}}, \"animations\": {{\"converter\": \"9.9\", \"complete\": true}}, \
                             \"physics\": {{\"converter\": \"0.4.3\", \"complete\": false}}, \
                             \"levels\": {{\"converter\": \"0.4.3\", \"complete\": true, \"sourceFingerprint\": \"aaaa\"}}, \
                             \"text\": {{\"converter\": 5, \"complete\": \"yes\"}}, \"copy\": \"not an object\", \
                             \"bogus\": {{\"converter\": \"0.4.3\", \"complete\": true}}}}}}"
                        ),
                        6 => format!(
                            "{head}\"manifestVersion\": 3, \"source\": \"{source}/nowhere\", \"steps\": {{{}}}}}",
                            each("{\"converter\": \"0.4.3\", \"complete\": true, \"converted\": \"many\"}")
                        ),
                        _ => String::new(),
                    };
                    let out3 = root.join("out3");
                    write_made_up(&out3.join("manifest.json"), before.as_bytes());
                    dump_status(&out3, "", "there, not compared", out);
                    dump_status(&out3, &fingerprint, "there, the same source", out);
                    dump_converted_from(&out3, &root, out);
                    dump_convert_run(
                        &vfs,
                        &out3,
                        "onto",
                        onto_steps,
                        if onto_limited { some_pattern } else { "*" },
                        &[],
                        false,
                        false,
                        threads,
                        &masks,
                        out,
                    );
                    dump_status(&out3, &fingerprint, "onto", out);
                }

                // The install changes: what was converted from it as it was is out of date, and
                // a run limited to some files does not make a step whole again.
                write_made_up(&gamedata.join("configs/added.ltx"), b"[added]\n");
                let changed = Vfs::source_fingerprint(&found);
                out.extend_from_slice(
                    format!(
                        "fingerprint {}\n",
                        if changed != fingerprint {
                            "changed"
                        } else {
                            "the same"
                        }
                    )
                    .as_bytes(),
                );
                masks.push((changed.clone(), "FP2".to_string()));
                dump_status(&out1, &changed, "source changed", out);
                let vfs = Vfs::new(&found)?;
                dump_convert_run(
                    &vfs,
                    &out1,
                    "text again",
                    STEP_TEXT,
                    "*",
                    &[],
                    false,
                    false,
                    threads,
                    &masks,
                    out,
                );
                dump_status(&out1, &changed, "text again", out);
                dump_convert_run(
                    &vfs,
                    &out1,
                    "models limited",
                    STEP_MODELS,
                    "*stalker*",
                    &[],
                    false,
                    false,
                    threads,
                    &masks,
                    out,
                );
                dump_status(&out1, &changed, "models limited", out);
                Ok(())
            };
            if let Err(error) = run(&mut out) {
                out.extend_from_slice(b"no game data: ");
                escape(&error, &mut out);
                out.push(b'\n');
            }
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    out
}

/// An install converted but for its textures and levels, then a few textures
/// and one level.
fn dump_convert_install(folder: &str) -> Vec<u8> {
    let Some(install) = identify_install(Path::new(folder)) else {
        return b"not an install\n".to_vec();
    };
    let mut out = Vec::new();
    let root = scratch_folder("conversion");
    match Vfs::new(&install) {
        Ok(vfs) => {
            let fingerprint = Vfs::source_fingerprint(&install);
            let masks = vec![
                (
                    json_escape(&path_to_utf8(&install.root)),
                    "ROOT".to_string(),
                ),
                (fingerprint.clone(), "FP1".to_string()),
            ];
            dump_status(&root, &fingerprint, "before", &mut out);
            dump_convert_run(
                &vfs,
                &root,
                "all but textures and levels",
                STEP_MODELS | STEP_ANIMATIONS | STEP_PHYSICS | STEP_TEXT | STEP_COPY,
                "*",
                &[],
                false,
                false,
                0,
                &masks,
                &mut out,
            );
            dump_convert_run(
                &vfs,
                &root,
                "some textures",
                STEP_TEXTURES,
                "textures\\ui\\ui_c*",
                &[],
                false,
                false,
                0,
                &masks,
                &mut out,
            );
            let levels = list_levels(&vfs);
            if let Some(first) = levels.first() {
                dump_convert_run(
                    &vfs,
                    &root,
                    "one level",
                    STEP_LEVELS,
                    "*",
                    std::slice::from_ref(first),
                    false,
                    false,
                    0,
                    &masks,
                    &mut out,
                );
            }
            dump_status(&root, &fingerprint, "after", &mut out);
            dump_converted_from(
                &root,
                install.root.parent().unwrap_or(Path::new("")),
                &mut out,
            );
        }
        Err(_) => out.extend_from_slice(b"no game data\n"),
    }
    let _ = std::fs::remove_dir_all(&root);
    out
}

// ---- The game's rules (`game::items`, `trade`, `upgrades`, `detector`) ----

/// A float as its bits; every not-a-number as one (which of them an operation
/// gives is the processor's business).
fn num(value: f32) -> String {
    if value.is_nan() {
        "nan".to_string()
    } else {
        bits(value)
    }
}

/// A game folder's configs: its "configs" or "config" folder, or the folder
/// itself.
fn config_folder_of(folder: &str) -> String {
    for name in ["configs", "config"] {
        if Path::new(folder).join(name).is_dir() {
            return format!("{folder}/{name}");
        }
    }
    folder.to_string()
}

fn parse_made_up(text: &str) -> Rc<Ini> {
    Rc::new(Ini::parse(text, "", &NoFiles))
}

/// Values as a config might have them: numbers of every shape, words, lists,
/// nothing.
const MADE_UP_VALUES: [&str; 30] = [
    "0",
    "1",
    "2",
    "3",
    "7",
    "12",
    "0.5",
    "0.05",
    "1.5",
    "-0.25",
    "30",
    "100",
    "1e2",
    "-7.9",
    " 4 ",
    "0x10",
    "2147483648",
    "-3000000000",
    "abc",
    "true",
    "on",
    "false",
    "1, 2",
    "0.3,0.7",
    "0.05, 2, 9",
    ",",
    "nan",
    "inf",
    "1.0f",
    "",
];

/// One of the made-up values.
fn made_up_value(next: &dyn Fn() -> u32) -> &'static str {
    MADE_UP_VALUES[(next() % MADE_UP_VALUES.len() as u32) as usize]
}

/// Sections `<prefix>0`, `<prefix>1` and on: each perhaps a child of an earlier
/// one, with one in `one_in` of `lines`, most of them with a value.
fn made_up_sections(
    next: &dyn Fn() -> u32,
    prefix: &str,
    count: u32,
    lines: &[&str],
    one_in: u32,
) -> String {
    let mut text = String::new();
    for i in 0..count {
        text += &format!("[{prefix}{i}]");
        if i > 0 && next().is_multiple_of(3) {
            text += &format!(":{prefix}{}", next() % i);
        }
        text += "\n";
        for line in lines {
            if !next().is_multiple_of(one_in) {
                continue;
            }
            text += line;
            if !next().is_multiple_of(8) {
                text += &format!(" = {}", made_up_value(next));
            }
            text += "\n";
        }
    }
    text
}

fn dump_float_map(label: &str, map: &BTreeMap<String, f32>, out: &mut Vec<u8>) {
    out.extend_from_slice(label.as_bytes());
    for (name, value) in map {
        out.push(b' ');
        escape(name, out);
        out.extend_from_slice(format!("={}", num(*value)).as_bytes());
    }
    out.push(b'\n');
}

/// Every section of a config as an item: all it is read as, or that it is none.
fn dump_items_of(system: Rc<Ini>, out: &mut Vec<u8>) {
    let catalogue = ItemCatalogue::new(Some(Rc::clone(&system)));
    let mut items = 0usize;
    for section in system.sections() {
        let Some(i) = catalogue.get(&section.name) else {
            continue;
        };
        items += 1;
        out.extend_from_slice(b"item ");
        escape(&i.section, out);
        out.extend_from_slice(b" class ");
        escape(&i.class_name, out);
        out.extend_from_slice(format!(" kind {} name ", i.kind as i32).as_bytes());
        escape(&i.name, out);
        out.extend_from_slice(b" short ");
        escape(&i.name_short, out);
        out.extend_from_slice(b" description ");
        escape(&i.description, out);
        out.extend_from_slice(
            format!(
                "\n grid {} {} {} {} weight {} cost {} slot {} belt {} quest {} condition {} ruck {} weapon {}\n magazine {} {} ammo",
                i.grid_x,
                i.grid_y,
                i.grid_width,
                i.grid_height,
                num(i.weight),
                num(i.cost),
                i.slot,
                i.belt as u8,
                i.quest_item as u8,
                i.using_condition as u8,
                i.default_to_ruck as u8,
                i.is_weapon() as u8,
                i.mag_size,
                i.ammo_elapsed
            )
            .as_bytes(),
        );
        for name in &i.ammo_classes {
            out.push(b' ');
            escape(name, out);
        }
        out.extend_from_slice(b" grenades");
        for name in &i.grenade_classes {
            out.push(b' ');
            escape(name, out);
        }
        out.extend_from_slice(b" modes ");
        escape(&i.fire_modes, out);
        out.extend_from_slice(
            format!(
                " box {}\n eat {} {} {} {} {} {} {} {} {} sound ",
                i.box_size,
                i.portions,
                num(i.eat_health),
                num(i.eat_power),
                num(i.eat_max_power),
                num(i.eat_satiety),
                num(i.eat_radiation),
                num(i.eat_alcohol),
                num(i.wounds_heal),
                num(i.boost_time)
            )
            .as_bytes(),
        );
        escape(&i.use_sound, out);
        out.extend_from_slice(
            format!(
                " more {} {} {} asked {} {} {} ",
                num(i.additional_weight),
                i.artefact_count,
                num(i.power_loss),
                num(i.property("burn_protection")),
                num(i.property("health_restore")),
                num(catalogue.float(&section.name, "cost", -1.0))
            )
            .as_bytes(),
        );
        escape(&catalogue.string(&section.name, "class", "?"), out);
        out.push(b'\n');
        dump_float_map(" boosts", &i.boosts, out);
        dump_float_map(" properties", &i.properties, out);
        // The same one the second time.
        if !catalogue
            .get(&section.name)
            .is_some_and(|again| Rc::ptr_eq(&again, &i))
        {
            out.extend_from_slice(b" NOT KEPT\n");
        }
    }
    out.extend_from_slice(
        format!("items {items} of {} sections\n", system.section_count()).as_bytes(),
    );
    let none = ItemCatalogue::default();
    out.extend_from_slice(
        format!(
            "without a config {} {} {}\n",
            none.get("anything").is_some() as u8,
            num(none.float("a", "b", 2.5)),
            none.string("a", "b", "c")
        )
        .as_bytes(),
    );
}

fn dump_items(folder: &str) -> Vec<u8> {
    let system = Rc::new(Ini::load_file(&format!(
        "{}/system.ltx",
        config_folder_of(folder)
    )));
    let mut out = Vec::new();
    dump_items_of(system, &mut out);
    out
}

fn dump_item_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    const LINES: [&str; 60] = [
        "inv_grid_x",
        "inv_grid_y",
        "inv_grid_width",
        "inv_grid_height",
        "inv_name",
        "inv_name_short",
        "description",
        "inv_weight",
        "cost",
        "slot",
        "belt",
        "quest_item",
        "default_to_ruck",
        "use_condition",
        "ammo_mag_size",
        "ammo_elapsed",
        "ammo_class",
        "grenade_class",
        "fire_modes",
        "box_size",
        "eat_portions_num",
        "eat_health",
        "eat_power",
        "eat_max_power",
        "eat_satiety",
        "eat_radiation",
        "eat_alcohol",
        "wounds_heal_perc",
        "boost_time",
        "boost_health_restore",
        "boost_radiation_protection",
        "boost_",
        "use_sound",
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
        "artefact_count",
        "power_loss",
    ];
    const CLASSES: [&str; 22] = [
        "WP_PM",
        "WP_KNIFE",
        "WP_BINOC",
        "WP_SCOPE",
        "W_RPG7",
        "G_F1",
        "II_BOLT",
        "AMMO_S",
        "S_VOG25",
        "E_STLK",
        "E_HLMET",
        "ARTEFACT",
        "AF_MEDUZA",
        "S_FOOD",
        "II_MEDKI",
        "DET_ELIT",
        "D_SIMDET",
        "TORCH_S",
        "D_PDA",
        "O_PHYS_S",
        "wp_pm",
        "",
    ];
    let count = 6 + next() % 20;
    let mut text = made_up_sections(&next, "s", count, &LINES, 3);
    // Their classes, the grid most have, and where some keep their immunities.
    for i in 0..count {
        text += &format!("[c{i}]:s{i}\n");
        if next() % 6 != 0 {
            text += &format!("class = {}\n", CLASSES[(next() % 22) as usize]);
        }
        if next() % 4 != 0 {
            text += &format!("inv_grid_x = {}\n", next() % 20);
        }
        if next() % 3 == 0 {
            text += &format!("hit_absorbation_sect = s{}\n", next() % (count + 2));
        }
    }
    let mut out = Vec::new();
    dump_items_of(parse_made_up(&text), &mut out);
    out
}

/// A trader's terms after one section was read as its buying, selling and
/// showing list: every item of the section, and what each costs at made-up
/// conditions, attitudes and discounts.
fn dump_trade_section(
    lists: &Ini,
    section: &str,
    system: &Ini,
    next: &dyn Fn() -> u32,
    out: &mut Vec<u8>,
) {
    let mut trader = TradeParameters::default();
    trader.load_defaults(system);
    trader.process(TradeDeal::Buy, lists, section, system);
    trader.process(TradeDeal::Sell, lists, section, system);
    trader.process_show(lists, section);
    out.extend_from_slice(b"terms ");
    escape(section, out);
    out.push(b'\n');
    const ATTITUDES: [i32; 7] = [-1000, -400, 0, 250, 1000, 5000, NO_TRADE_GOODWILL];
    const CONDITIONS: [f32; 4] = [1.0, 0.37, 0.0, 0.99];
    const DISCOUNTS: [f32; 4] = [1.0, 0.8, 1.25, 0.0];
    let count = lists.line_count(section);
    for i in 0..=count {
        // And one the section does not name, which the defaults decide.
        let name = match lists.read_line(section, i as i32) {
            Some(line) if i < count => line.name.clone(),
            _ => "no_such_thing".to_string(),
        };
        let cost = system
            .read_string(&name, "cost")
            .map_or(100.0, |text| atof(text) as f32);
        escape(&name, out);
        for deal in [TradeDeal::Buy, TradeDeal::Sell] {
            let factors = *trader.factors(deal, &name);
            out.extend_from_slice(
                format!(
                    " {} {} {}",
                    trader.enabled(deal, &name) as u8,
                    num(factors.friend_factor),
                    num(factors.enemy_factor)
                )
                .as_bytes(),
            );
            let attitude = ATTITUDES[(next() % 7) as usize];
            let condition = CONDITIONS[(next() % 4) as usize];
            let discount = DISCOUNTS[(next() % 4) as usize];
            out.extend_from_slice(
                format!(
                    " {} {}",
                    trade_price(&trader, deal, &name, cost, 1.0, 0, 1.0),
                    trade_price(&trader, deal, &name, cost, condition, attitude, discount)
                )
                .as_bytes(),
            );
        }
        out.extend_from_slice(format!(" shown {}\n", trader.shown(&name) as u8).as_bytes());
    }
    // The scripts' own default factors.
    trader.set_defaults(TradeDeal::Buy, 0.7, 0.1);
    out.extend_from_slice(
        format!(
            "defaults {} {}\n",
            num(trader
                .factors(TradeDeal::Buy, "no_such_thing")
                .friend_factor),
            trade_price(
                &trader,
                TradeDeal::Buy,
                "no_such_thing",
                1000.0,
                0.5,
                300,
                1.0
            )
        )
        .as_bytes(),
    );
}

/// Every trade list of a game's configs (the files named trade*.ltx, wherever
/// the game keeps them), each of its sections read as a trader's terms.
fn dump_trades(folder: &str) -> Vec<u8> {
    let configs = config_folder_of(folder);
    let system = Ini::load_file(&format!("{configs}/system.ltx"));
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    fn walk(folder: &Path, base: &Path, files: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, base, files);
            } else if path.is_file() {
                let file = lower(&path_to_utf8(Path::new(&entry.file_name())));
                if file.starts_with("trade") && file.len() > 4 && file.ends_with(".ltx") {
                    files.push(path_to_utf8(&lexically_relative(&path, base)).replace('\\', "/"));
                }
            }
        }
    }
    let mut files = Vec::new();
    walk(Path::new(&configs), Path::new(&configs), &mut files);
    files.sort();
    let mut out = format!("trade lists {}\n", files.len()).into_bytes();
    for name in &files {
        let lists = Ini::load_file(&format!("{configs}/{name}"));
        out.extend_from_slice(format!("list {name} {}\n", lists.section_count()).as_bytes());
        for section in lists.sections() {
            dump_trade_section(&lists, &section.name, &system, &next, &mut out);
        }
    }
    out
}

fn dump_trade_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    // The game's items and its default factors (some missing, some odd).
    let mut system_text = "[trade]\n".to_string();
    for line in [
        "buy_price_factor_hostile",
        "buy_price_factor_friendly",
        "sell_price_factor_hostile",
        "sell_price_factor_friendly",
    ] {
        if next() % 4 != 0 {
            system_text += &format!("{line} = {}\n", made_up_value(&next));
        }
    }
    let items = 3 + next() % 10;
    for i in 0..items {
        system_text += &format!("[item{i}]\n");
        if next() % 5 != 0 {
            system_text += &format!("cost = {}\n", next() % 5000);
        }
    }
    // Lists: items with two factors, with one, named alone, with nothing after the
    // sign, and names the game does not have.
    let mut list_text = String::new();
    let sections = 1 + next() % 4;
    for s in 0..sections {
        list_text += &format!("[list{s}]\n");
        for i in 0..items + 2 {
            let shape = next() % 7;
            if shape == 0 {
                continue;
            }
            list_text += &format!("item{i}");
            if shape == 1 {
                list_text += &format!(" = {}", made_up_value(&next));
            } else if shape == 2 {
                list_text += &format!(" = 0.{}", next() % 100);
                list_text += &format!(", {}", next() % 3);
                list_text += &format!(".{}", next() % 10);
            } else if shape == 3 {
                list_text += &format!(" = {}", next() % 3);
                list_text += &format!(".{}", next() % 100);
            } else if shape == 4 {
                list_text += " =";
            }
            list_text += "\n";
        }
    }
    let system = parse_made_up(&system_text);
    let lists = parse_made_up(&list_text);
    let mut out = Vec::new();
    for section in lists.sections() {
        dump_trade_section(&lists, &section.name, &system, &next, &mut out);
    }
    dump_trade_section(&lists, "no_such_list", &system, &next, &mut out);
    out
}

/// Every item of a config that can be upgraded: its tree, then upgrades
/// installed one after another under both games' rules, with scripts that
/// answer by what they are asked.
fn dump_upgrades_of(system: Rc<Ini>, out: &mut Vec<u8>) {
    let mut manager = UpgradeManager::new(Rc::clone(&system));
    let ran: Rc<RefCell<Vec<String>>> = Rc::default();
    // A game string's chars are its bytes.
    let size = |text: &str| text.chars().count();
    manager.host.precondition = Some(Box::new(move |functor, parameter, section| {
        let sum = (size(functor) + size(parameter) * 3 + size(section) * 5) % 9;
        if sum < 5 { 0 } else { sum as i32 - 5 }
    }));
    let log = Rc::clone(&ran);
    manager.host.effect = Some(Box::new(move |functor, parameter, section, loading| {
        log.borrow_mut().push(format!(
            "{functor}({parameter},{section}{}",
            if loading { ",loading)" } else { ")" }
        ))
    }));
    manager.host.prerequisites = Some(Box::new(|functor, parameter, section| {
        format!("{functor}({parameter}) for {section}")
    }));
    const NUMBERS: [&str; 8] = [
        "cost",
        "inv_weight",
        "hit_power",
        "cam_dispersion",
        "fire_dispersion_base",
        "rpm",
        "ammo_mag_size",
        "no_such_line",
    ];
    const TEXTS: [&str; 5] = [
        "scope_status",
        "silencer_status",
        "grenade_launcher_status",
        "ammo_class",
        "no_such_line",
    ];
    let mut items = 0usize;
    for section in system.sections() {
        if !system.line_exist(&section.name, "upgrades")
            && !system.line_exist(&section.name, "upgrade_scheme")
        {
            continue;
        }
        items += 1;
        let item = section.name.as_str();
        out.extend_from_slice(b"item ");
        escape(item, out);
        out.extend_from_slice(b" scheme ");
        escape(&manager.scheme(item), out);
        out.push(b'\n');
        let tree: Vec<Upgrade> = manager.upgrades_of(item).into_iter().cloned().collect();
        for u in &tree {
            out.extend_from_slice(b" upgrade ");
            for text in [
                &u.id,
                &u.group,
                &u.name,
                &u.description,
                &u.icon,
                &u.section,
                &u.precondition_functor,
                &u.precondition_parameter,
                &u.effect_functor,
                &u.effect_parameter,
                &u.prereq_functor,
                &u.prereq_parameter,
            ] {
                escape(text, out);
                out.push(b'|');
            }
            for effect in &u.effects {
                escape(effect, out);
                out.push(b',');
            }
            out.push(b'|');
            for property in &u.properties {
                escape(property, out);
                out.push(b',');
            }
            out.extend_from_slice(
                format!("| {} {} known {} ", u.scheme_x, u.scheme_y, u.known as u8).as_bytes(),
            );
            let at = manager
                .by_index(item, u.scheme_x, u.scheme_y)
                .map_or("-".to_string(), |at| at.id.clone());
            escape(&at, out);
            out.extend_from_slice(b" needs ");
            escape(&manager.prerequisites(&u.id), out);
            out.push(b'\n');
        }
        for clear_sky in [false, true] {
            manager.clear_sky_rules = clear_sky;
            let mut installed = Vec::new();
            manager.init_install(item, &mut installed);
            out.extend_from_slice(if clear_sky {
                b" clear sky's rules, comes with".as_slice()
            } else {
                b" comes with".as_slice()
            });
            for id in &installed {
                out.push(b' ');
                escape(id, out);
            }
            out.push(b'\n');
            for u in &tree {
                let id = u.id.as_str();
                let before = manager.can_install(item, &installed, id, false) as i32;
                // Under the second rules, every upgrade is known from here on.
                let was_known = manager.is_known(id);
                let made = manager.make_known(id);
                let after = manager.can_install(item, &installed, id, false) as i32;
                let loading = manager.can_install(item, &installed, id, true) as i32;
                let done = manager.install(item, &mut installed, id, false);
                out.extend_from_slice(b"  ");
                escape(id, out);
                out.extend_from_slice(
                    format!(
                        " {before} {}{} {after} {loading} {}\n",
                        was_known as u8,
                        made as u8,
                        if done { "installed" } else { "not" }
                    )
                    .as_bytes(),
                );
            }
            out.extend_from_slice(b"  has");
            for id in &installed {
                out.push(b' ');
                escape(id, out);
            }
            out.extend_from_slice(b"\n  numbers");
            for line in NUMBERS {
                out.extend_from_slice(
                    format!(" {}", num(manager.value(item, &installed, line, 0.25))).as_bytes(),
                );
            }
            out.extend_from_slice(b"\n  texts");
            for line in TEXTS {
                out.push(b' ');
                escape(&manager.text(item, &installed, line, "none"), out);
            }
            out.push(b'\n');
        }
    }
    out.extend_from_slice(format!("upgradable items {items}\n").as_bytes());
    out.extend_from_slice(
        format!(
            "no such: {} {}{}{} [{}] [{}] {}\n",
            manager.can_install("no_such_item", &[], "no_such_upgrade", false) as i32,
            manager.find("no_such_upgrade").is_some() as u8,
            manager.make_known("no_such_upgrade") as u8,
            manager.is_known("no_such_upgrade") as u8,
            manager.scheme("no_such_item"),
            manager.prerequisites("no_such_upgrade"),
            manager.upgrades_of("no_such_item").len()
        )
        .as_bytes(),
    );
    out.extend_from_slice(format!("effects {}\n", ran.borrow().len()).as_bytes());
    for line in ran.borrow().iter() {
        escape(line, out);
        out.push(b'\n');
    }
}

fn dump_upgrades(folder: &str) -> Vec<u8> {
    let system = Rc::new(Ini::load_file(&format!(
        "{}/system.ltx",
        config_folder_of(folder)
    )));
    let mut out = Vec::new();
    dump_upgrades_of(system, &mut out);
    out
}

fn dump_upgrade_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    const SETTINGS: [&str; 6] = [
        "cost",
        "inv_weight",
        "hit_power",
        "rpm",
        "scope_status",
        "ammo_class",
    ];
    let groups = 2 + next() % 6;
    let upgrades = 3 + next() % 10;
    let settings = 1 + next() % 5;
    // A list of up to three of `<prefix>0..<prefix>(count)`, some of them not
    // there.
    let list = |prefix: &str, count: u32| {
        let mut text = String::new();
        let n = next() % 4;
        for i in 0..n {
            text += &format!(
                "{}{prefix}{}",
                if i != 0 { ", " } else { "" },
                next() % (count + 1)
            );
        }
        text
    };
    let mut text = String::new();
    let items = 1 + next() % 3;
    for i in 0..items {
        text += &format!("[item{i}]\n");
        if next() % 6 != 0 {
            text += &format!("upgrades = {}\n", list("gr", groups));
        }
        if next() % 3 != 0 {
            text += &format!("upgrade_scheme = scheme_{}\n", next() % 3);
        }
        if next() % 2 == 0 {
            text += &format!("installed_upgrades = {}\n", list("up", upgrades));
        }
        for line in SETTINGS {
            if next() % 2 == 0 {
                text += &format!("{line} = {}\n", made_up_value(&next));
            }
        }
    }
    for i in 0..groups {
        text += &format!("[gr{i}]\n");
        if next() % 8 != 0 {
            text += &format!("elements = {}\n", list("up", upgrades));
        }
    }
    for i in 0..upgrades {
        text += &format!("[up{i}]\n");
        if next() % 6 != 0 {
            text += &format!("section = set{}\n", next() % (settings + 1));
        }
        if next() % 2 == 0 {
            text += &format!("known = {}\n", made_up_value(&next));
        }
        if next() % 3 != 0 {
            text += &format!("scheme_index = {}", next() % 3);
            text += &format!(", {}\n", next() % 4);
        } else if next() % 2 == 0 {
            text += &format!("scheme_index = {}\n", made_up_value(&next));
        }
        if next() % 2 == 0 {
            text += &format!("effects = {}\n", list("gr", groups));
        }
        if next() % 2 == 0 {
            text += "property = prop_a, prop_b\n";
        }
        for line in [
            "name",
            "description",
            "icon",
            "precondition_functor",
            "precondition_parameter",
            "effect_functor",
            "effect_parameter",
            "prereq_functor",
            "prereq_params",
        ] {
            if next() % 2 == 0 {
                text += &format!("{line} = {}\n", "x".repeat((1 + next() % 9) as usize));
            }
        }
    }
    for i in 0..settings {
        text += &format!("[set{i}]\n");
        for line in SETTINGS {
            if next() % 2 == 0 {
                text += &format!("{line} = {}\n", made_up_value(&next));
            }
        }
    }
    let mut out = Vec::new();
    dump_upgrades_of(parse_made_up(&text), &mut out);
    out
}

/// Every detector of a config with its settings, every artefact with its rank,
/// then each detector carried for some frames among artefacts scattered around
/// it.
fn dump_detectors_of(system: &Ini, next: &dyn Fn() -> u32, out: &mut Vec<u8>) {
    let mut detectors: Vec<(String, DetectorParams)> = Vec::new();
    let mut artefacts: Vec<DetectedArtefact> = Vec::new();
    for section in system.sections() {
        if let Some(params) = DetectorParams::load(system, &section.name) {
            out.extend_from_slice(b"detector ");
            escape(&section.name, out);
            out.extend_from_slice(
                format!(
                    " kind {} rank {} {} {}\n",
                    params.kind as i32,
                    params.rank,
                    num(params.radius),
                    num(params.vis_radius)
                )
                .as_bytes(),
            );
            for (artefact, kind) in &params.types {
                out.extend_from_slice(b" finds ");
                escape(artefact, out);
                out.extend_from_slice(
                    format!(
                        " {} {} {} ",
                        num(kind.period_near),
                        num(kind.period_far),
                        num(kind.radius)
                    )
                    .as_bytes(),
                );
                escape(&kind.sound, out);
                out.push(b'\n');
            }
            detectors.push((section.name.clone(), params));
        }
        if system.line_exist(&section.name, "af_rank")
            || system.line_exist(&section.name, "can_be_controlled")
        {
            let mut a = DetectedArtefact::default();
            read_artefact_detection(system, &section.name, &mut a);
            a.id = (artefacts.len() + 1) as u16;
            out.extend_from_slice(b"artefact ");
            escape(&a.section, out);
            out.extend_from_slice(
                format!(" rank {} hides {}\n", a.rank, a.can_hide as u8).as_bytes(),
            );
            if artefacts.len() < 40 {
                artefacts.push(a);
            }
        }
    }
    // A number of metres a float holds exactly, within `reach` either way.
    let metres = |reach: i32| ((next() % (reach * 16 + 1) as u32) as i32 - reach * 8) as f32 / 8.0;
    for (name, params) in &detectors {
        out.extend_from_slice(b"carried ");
        escape(name, out);
        out.push(b'\n');
        let mut around = artefacts.clone();
        for a in &mut around {
            for p in &mut a.position {
                *p = metres(20);
            }
        }
        let mut visible = vec![ArtefactVisibility::default(); around.len()];
        let mut detector = Detector::new(params.clone());
        let mut at = [0.0f32; 3];
        for frame in 0..40 {
            let dt = (1 + next() % 12) as f32 / 60.0;
            for p in &mut at {
                *p += metres(2);
            }
            let mut camera = [0.0f32; 3];
            for k in 0..3 {
                camera[k] = at[k] + metres(1);
            }
            if frame == 25 {
                detector.reset();
            }
            let f = detector.update(dt, &at, &camera, &around);
            out.extend_from_slice(format!(" {frame} seen").as_bytes());
            for id in &f.seen {
                out.extend_from_slice(format!(" {id}").as_bytes());
                if visible[*id as usize - 1].show() {
                    out.push(b'!');
                }
            }
            for a in 0..around.len() {
                if visible[a].update(dt * 20.0, around[a].rank) {
                    out.extend_from_slice(format!(" hid {}", a + 1).as_bytes());
                }
            }
            out.extend_from_slice(
                format!(
                    " nearest {} {} beep {} ",
                    if f.has_nearest {
                        f.nearest.to_string()
                    } else {
                        "-".to_string()
                    },
                    num(f.signal),
                    f.beep as u8
                )
                .as_bytes(),
            );
            escape(&f.beep_sound, out);
            out.extend_from_slice(
                format!(
                    " {} {} to {} {} {} {} dots",
                    num(f.beep_frequency),
                    num(f.flash_seconds),
                    f.has_direction as u8,
                    num(f.direction[0]),
                    num(f.direction[1]),
                    num(f.direction[2])
                )
                .as_bytes(),
            );
            for dot in &f.dots {
                out.extend_from_slice(format!(" {}:", dot.id).as_bytes());
                escape(&dot.section, out);
                out.extend_from_slice(
                    format!(
                        ":{}{}{}",
                        num(dot.position[0]),
                        num(dot.position[1]),
                        num(dot.position[2])
                    )
                    .as_bytes(),
                );
            }
            out.push(b'\n');
        }
    }
    out.extend_from_slice(format!("detectors {}\n", detectors.len()).as_bytes());
}

fn dump_detectors(folder: &str) -> Vec<u8> {
    let system = Ini::load_file(&format!("{}/system.ltx", config_folder_of(folder)));
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let mut out = Vec::new();
    dump_detectors_of(&system, &next, &mut out);
    out
}

fn dump_detector_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let artefacts = 2 + next() % 6;
    let mut text = String::new();
    for i in 0..artefacts {
        text += &format!("[af{i}]\n");
        if next() % 5 != 0 {
            text += &format!("af_rank = {}\n", next() % 4);
        } else {
            text += &format!("af_rank = {}\n", made_up_value(&next));
        }
        let hides = next() % 3;
        if hides == 1 {
            text += "can_be_controlled = true\n";
        } else if hides == 2 {
            text += &format!("can_be_controlled = {}\n", made_up_value(&next));
        }
    }
    const CLASSES: [&str; 6] = [
        "DET_SIMP", "DET_ADVA", "DET_ELIT", "DET_SCIE", "II_MEDKI", "det_simp",
    ];
    let detectors = 1 + next() % 5;
    for i in 0..detectors {
        text += &format!("[det{i}]");
        if i > 0 && next() % 3 == 0 {
            text += &format!(":det{}", next() % i);
        }
        text += "\n";
        if next() % 8 != 0 {
            text += &format!("class = {}\n", CLASSES[(next() % 6) as usize]);
        }
        if next() % 3 != 0 {
            text += &format!("af_radius = {}\n", 5 + next() % 60);
        } else if next() % 2 == 0 {
            text += &format!("af_radius = {}\n", made_up_value(&next));
        }
        if next() % 2 == 0 {
            text += &format!("af_vis_radius = {}\n", next() % 12);
        }
        // `af_class_1`, `af_class_2` and on: now and then one is left out (which ends
        // the list), names an artefact the game does not have, or has its settings in
        // the oldest form.
        let kinds = next() % 6;
        for n in 1..=kinds {
            if next() % 9 == 0 {
                continue;
            }
            text += &format!("af_class_{n} = af{}\n", next() % (artefacts + 1));
            let form = next() % 5;
            if form == 0 {
                text += &format!("af_min_freq_{n} = {}\n", made_up_value(&next));
                text += &format!("af_max_freq_{n} = {}\n", 1 + next() % 20);
            } else if form == 1 {
                text += &format!("af_freq_{n} = {}\n", made_up_value(&next));
            } else if form < 4 {
                text += &format!("af_freq_{n} = 0.0{}", 1 + next() % 9);
                text += &format!(", {}", next() % 3);
                text += &format!(".{}\n", next() % 10);
            }
            if next() % 4 != 0 {
                text += &format!("af_sound_{n}_ = detectors\\beep{}, 1\n", next() % 3);
            }
            if next() % 4 == 0 {
                text += &format!("af_radius_{n} = {}\n", next() % 50);
            }
        }
    }
    let mut out = Vec::new();
    dump_detectors_of(&parse_made_up(&text), &next, &mut out);
    out
}

// ---- Hits (`game::combat`) ----

/// A config's immunities, bone damage scales, bone armour, outfits and
/// everything alive: each as read, then put through made-up hits (and, for the
/// living, the game's time going by).
fn dump_combat_of(system: &Ini, next: &dyn Fn() -> u32, out: &mut Vec<u8>) {
    let kind_of = |t: u32| HitType::from_index(t as i32).unwrap_or(HitType::Wound);
    out.extend_from_slice(b"hit types");
    for i in -1..=HIT_TYPE_COUNT as i32 {
        let name = HitType::from_index(i).map_or("wound", hit_type_name);
        out.extend_from_slice(format!(" {name}={}", hit_type_from_name(name) as i32).as_bytes());
    }
    out.extend_from_slice(
        format!(
            " {}{}\ndifficulties",
            hit_type_from_name("Fire_Wound") as i32,
            hit_type_from_name("nothing") as i32
        )
        .as_bytes(),
    );
    for i in -1..=DIFFICULTY_COUNT as i32 {
        let name = Difficulty::from_index(i).map_or("gd_stalker", difficulty_name);
        out.extend_from_slice(format!(" {name}={}", difficulty_from_name(name) as i32).as_bytes());
    }
    out.extend_from_slice(
        format!(
            " {}{}\n",
            difficulty_from_name("GD_Master") as i32,
            difficulty_from_name("nothing") as i32
        )
        .as_bytes(),
    );

    // The game's random numbers from a seed.
    seed_game_random(next());
    out.extend_from_slice(b"random");
    for (from, to) in [
        (0.5f32, 1.5f32),
        (0.0, 1.0),
        (-3.0, 7.0),
        (2.0, 2.0),
        (5.0, 1.0),
        (0.0, 1e-30),
    ] {
        for _ in 0..3 {
            out.extend_from_slice(format!(" {}", num(random_float(from, to))).as_bytes());
        }
    }
    for n in [1, 2, 6, 100, 1000000, 0, -3, 2147483647] {
        for _ in 0..3 {
            out.extend_from_slice(format!(" {}", random_int(n)).as_bytes());
        }
    }
    out.push(b'\n');

    const IMMUNITY_LINES: [&str; 10] = [
        "burn_immunity",
        "strike_immunity",
        "shock_immunity",
        "wound_immunity",
        "radiation_immunity",
        "telepatic_immunity",
        "chemical_burn_immunity",
        "explosion_immunity",
        "fire_wound_immunity",
        "physic_strike_wound_immunity",
    ];
    let mut damage_sections: std::collections::BTreeSet<String> = Default::default();
    let (mut protection_sections, mut outfit_sections, mut entity_sections) =
        (Vec::new(), Vec::new(), Vec::new());
    for section in system.sections() {
        let name = section.name.as_str();
        if IMMUNITY_LINES
            .iter()
            .any(|line| system.line_exist(name, line))
        {
            let mut loaded = Immunities::default();
            loaded.load(system, name, false);
            let mut inverted = Immunities::default();
            inverted.load(system, name, true);
            let mut added = loaded;
            added.add(system, name, true);
            added.add(system, name, false);
            out.extend_from_slice(b"immunity ");
            escape(name, out);
            for t in 0..HIT_TYPE_COUNT {
                out.extend_from_slice(
                    format!(
                        " {}/{}/{}",
                        num(loaded.k[t]),
                        num(inverted.k[t]),
                        num(added.k[t])
                    )
                    .as_bytes(),
                );
            }
            out.push(b'\n');
        }
        if let Some(damage) = system.read_string(name, "damage") {
            damage_sections.insert(damage.to_string());
        }
        if system.line_exist(name, "hit_fraction_npc") || system.line_exist(name, "hit_fraction") {
            protection_sections.push(name.to_string());
        }
        if system.line_exist(name, "bones_koeff_protection")
            || system.line_exist(name, "hit_fraction_actor")
        {
            outfit_sections.push(name.to_string());
        }
        if system.line_exist(name, "damage")
            || system.line_exist(name, "condition_sect")
            || system.line_exist(name, "immunities_sect")
        {
            entity_sections.push(name.to_string());
        }
    }
    // The names of a section's lines (a damage or protection section's bones), and
    // one of them or another name by the made-up numbers.
    let bones_of = |section: &str| -> Vec<String> {
        system.find_section(section).map_or(Vec::new(), |s| {
            s.data.iter().map(|line| line.name.clone()).collect()
        })
    };
    let pick = |names: &[String]| -> String {
        const OTHERS: [&str; 4] = ["", "bip01_head", "Bip01_Spine", "no_such_bone"];
        let n = (next() % (names.len() + 4) as u32) as usize;
        if n < names.len() {
            names[n].clone()
        } else {
            OTHERS[n - names.len()].to_string()
        }
    };

    for name in &damage_sections {
        let mut damage = BoneDamage::default();
        damage.load(system, name);
        out.extend_from_slice(b"damage ");
        escape(name, out);
        out.push(b'\n');
        let mut bones = bones_of(name);
        bones.push(String::new());
        bones.push("no_such_bone".to_string());
        for bone in &bones {
            let (hit, wound) = damage.scale(bone, false);
            let (aimed, aimed_wound) = damage.scale(bone, true);
            out.push(b' ');
            escape(bone, out);
            out.extend_from_slice(
                format!(
                    " {} {} {} {} {}\n",
                    num(hit),
                    num(wound),
                    num(aimed),
                    num(aimed_wound),
                    damage.anim_index(bone)
                )
                .as_bytes(),
            );
        }
    }

    let mut protections: Vec<Rc<BoneProtections>> = Vec::new();
    for name in &protection_sections {
        let mut bones = BoneProtections::default();
        bones.load(system, name);
        let mut preset = BoneProtections::default();
        preset.formula = ArmorFormula::ActorCop;
        preset.hit_fraction = 0.25;
        preset.load(system, name);
        out.extend_from_slice(b"protection ");
        escape(name, out);
        out.extend_from_slice(
            format!(
                " formula {} {} preset {} {}\n",
                bones.formula as i32,
                num(bones.hit_fraction),
                preset.formula as i32,
                num(preset.hit_fraction)
            )
            .as_bytes(),
        );
        let names = bones_of(name);
        let mut all = names.clone();
        all.push("no_such_bone".to_string());
        for bone in &all {
            out.push(b' ');
            escape(bone, out);
            out.extend_from_slice(
                format!(
                    " {} {} {}\n",
                    num(bones.protection(bone)),
                    num(bones.armor(bone)),
                    bones.pass_bullet(bone) as u8
                )
                .as_bytes(),
            );
        }
        out.extend_from_slice(b" hits");
        for _ in 0..8 {
            let power = (1 + next() % 200) as f32 / 100.0;
            let ap = (next() % 100) as f32 / 100.0;
            let bone = pick(&names);
            let mut add_wound = true;
            let through = bone_armor_hit(&bones, power, &bone, ap, &mut add_wound);
            out.extend_from_slice(
                format!(" {}{}", num(through), if add_wound { "+" } else { "-" }).as_bytes(),
            );
        }
        out.push(b'\n');
        if protections.len() < 6 {
            protections.push(Rc::new(bones));
        }
    }

    let mut armors: Vec<Armor> = Vec::new();
    for name in &outfit_sections {
        let mut armor = Armor::default();
        armor.load(system, name);
        out.extend_from_slice(b"outfit ");
        escape(name, out);
        out.extend_from_slice(
            format!(
                " formula {} {} loss {} protection",
                armor.bones.formula as i32,
                num(armor.bones.hit_fraction),
                num(armor.power_loss)
            )
            .as_bytes(),
        );
        for t in 0..HIT_TYPE_COUNT {
            out.extend_from_slice(
                format!(" {}/{}", num(armor.protection[t]), num(armor.wear.k[t])).as_bytes(),
            );
        }
        out.extend_from_slice(b"\n hits");
        let names = system
            .read_string(name, "bones_koeff_protection")
            .map_or(Vec::new(), bones_of);
        let mut worn = armor.clone();
        for _ in 0..12 {
            let power = (1 + next() % 200) as f32 / 100.0;
            let ap = (next() % 100) as f32 / 100.0;
            let kind = kind_of(next() % 12);
            let bone = pick(&names);
            let mut add_wound = true;
            let through = worn.hit_through(power, &bone, ap, &mut add_wound, kind);
            out.extend_from_slice(
                format!(
                    " {}{}{}",
                    num(through),
                    if add_wound { "+" } else { "-" },
                    num(worn.condition)
                )
                .as_bytes(),
            );
        }
        out.push(b'\n');
        if armors.len() < 6 {
            armors.push(armor);
        }
    }

    for name in &entity_sections {
        let mut entity = EntityCondition::default();
        entity.load(system, name);
        out.extend_from_slice(b"entity ");
        escape(name, out);
        for value in [
            entity.rules.health_hit_part,
            entity.rules.power_hit_part,
            entity.rules.min_wound_size,
            entity.kill_hit_threshold,
            entity.last_chance_health,
            entity.invulnerable_time,
            entity.radiation_v,
            entity.radiation_health_v,
            entity.morale_v,
            entity.psy_health_v,
            entity.bleeding_v,
            entity.wound_incarnation_v,
            entity.health_restore_v,
        ] {
            out.extend_from_slice(format!(" {}", num(value)).as_bytes());
        }
        out.extend_from_slice(b" immune");
        for immunity in entity.rules.immunities.k {
            out.extend_from_slice(format!(" {}", num(immunity)).as_bytes());
        }
        out.push(b'\n');
        let names = system
            .read_string(name, "damage")
            .map_or(Vec::new(), bones_of);
        // Some have a rank, some a body with its own armour, some boosters.
        if next().is_multiple_of(3) {
            entity.rank_immunity = (1 + next() % 8) as f32 / 4.0;
        }
        if !protections.is_empty() && next().is_multiple_of(3) {
            entity.bone_armor = Some(Rc::clone(
                &protections[(next() % protections.len() as u32) as usize],
            ));
        }
        if next().is_multiple_of(4) {
            entity.rules.boost_immunity[(next() % 12) as usize] = 0.25;
            entity.rules.boost_protection[(next() % 12) as usize] = 0.125;
        }
        for _ in 0..24 {
            if !next().is_multiple_of(3) {
                let mut hit = Hit {
                    kind: kind_of(next() % 12),
                    ..Hit::default()
                };
                hit.power = (next() % 120) as f32 / 400.0;
                hit.armor_piercing = (next() % 60) as f32 / 100.0;
                hit.bone = pick(&names);
                hit.aim_bullet = next().is_multiple_of(2);
                hit.add_wound = !next().is_multiple_of(4);
                hit.who = next() % 1000;
                let mut outfit = None;
                let mut helmet = None;
                if !armors.is_empty() && next().is_multiple_of(3) {
                    outfit = Some((next() % armors.len() as u32) as usize);
                }
                if !armors.is_empty() && next().is_multiple_of(4) {
                    helmet = Some((next() % armors.len() as u32) as usize);
                }
                // One piece of armour is not worn twice.
                let e = match (outfit, helmet) {
                    (Some(o), Some(h)) if o != h => {
                        let (low, high) = armors.split_at_mut(o.max(h));
                        let (first, second) = (&mut low[o.min(h)], &mut high[0]);
                        if o < h {
                            entity.apply_hit(&hit, Some(first), Some(second))
                        } else {
                            entity.apply_hit(&hit, Some(second), Some(first))
                        }
                    }
                    (Some(o), _) => entity.apply_hit(&hit, Some(&mut armors[o]), None),
                    (None, Some(h)) => entity.apply_hit(&hit, None, Some(&mut armors[h])),
                    (None, None) => entity.apply_hit(&hit, None, None),
                };
                out.extend_from_slice(
                    format!(
                        " hit {} {} {} {} {} {} {} {}",
                        hit.kind as i32,
                        num(e.health),
                        num(e.power),
                        num(e.radiation),
                        num(e.psy_health),
                        num(e.wound_size),
                        num(e.hit_scale),
                        num(e.wound_scale)
                    )
                    .as_bytes(),
                );
            } else {
                let seconds = (next() % 500) as f32 / 10.0;
                entity.update(seconds);
                out.extend_from_slice(format!(" time {}", num(seconds)).as_bytes());
            }
            out.extend_from_slice(
                format!(
                    " is {} {} {} {} {} wounds {} {} by {}{}",
                    num(entity.health),
                    num(entity.power),
                    num(entity.radiation),
                    num(entity.psy_health),
                    num(entity.morale),
                    entity.wounds.list.len(),
                    num(entity.bleeding_speed()),
                    entity.last_hitter,
                    if entity.alive() {
                        " alive\n"
                    } else {
                        " dead\n"
                    }
                )
                .as_bytes(),
            );
        }
        for wound in &entity.wounds.list {
            out.extend_from_slice(b" wound ");
            escape(&wound.bone, out);
            out.extend_from_slice(
                format!(" {} {}\n", num(wound.total()), num(wound.blood())).as_bytes(),
            );
        }
    }
    out.extend_from_slice(
        format!(
            "sections {} {} {} {}\n",
            damage_sections.len(),
            protection_sections.len(),
            outfit_sections.len(),
            entity_sections.len()
        )
        .as_bytes(),
    );
}

fn dump_combats(folder: &str) -> Vec<u8> {
    let system = Ini::load_file(&format!("{}/system.ltx", config_folder_of(folder)));
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let mut out = Vec::new();
    dump_combat_of(&system, &next, &mut out);
    out
}

fn dump_combat_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    const IMMUNITY_LINES: [&str; 10] = [
        "burn_immunity",
        "strike_immunity",
        "shock_immunity",
        "wound_immunity",
        "radiation_immunity",
        "telepatic_immunity",
        "chemical_burn_immunity",
        "explosion_immunity",
        "fire_wound_immunity",
        "physic_strike_wound_immunity",
    ];
    const BONE_NAMES: [&str; 7] = [
        "default",
        "bip01_head",
        "bip01_spine",
        "Bip01_L_Hand",
        "bip01_r_foot",
        "hit_fraction",
        "hit_fraction_npc",
    ];
    // A number with two decimals, now and then one of the odd values.
    let number = |below: u32| -> String {
        if next() % 12 == 0 {
            return made_up_value(&next).to_string();
        }
        let n = next() % below;
        format!("{}.{}{}", n / 100, n % 100 / 10, n % 10)
    };
    let mut text = made_up_sections(&next, "imm", 2 + next() % 4, &IMMUNITY_LINES, 2);
    // Bone damage: hit scale, animation, wound scale and sometimes an aim scale.
    let damages = 1 + next() % 3;
    for i in 0..damages {
        text += &format!("[dmg{i}]\n");
        for bone in &BONE_NAMES[..5] {
            if next() % 3 == 0 {
                continue;
            }
            text += &format!("{bone} = {}", number(500));
            text += &format!(", {}", (next() % 6) as i32 - 1);
            text += &format!(", {}", number(300));
            if next() % 2 == 0 {
                text += &format!(", {}", number(500));
            }
            text += "\n";
        }
        if next() % 6 == 0 {
            text += "bip01_neck\n";
        }
    }
    // Bone armour: coefficient, armour, whether a bullet passes; the fraction that
    // gets through.
    let armours = 1 + next() % 4;
    for i in 0..armours {
        text += &format!("[arm{i}]\n");
        let fraction = next() % 4;
        if fraction == 1 {
            text += &format!("hit_fraction = {}\n", number(100));
        } else if fraction == 2 {
            text += &format!("hit_fraction_npc = {}\n", number(100));
        } else if fraction == 3 {
            text += &format!("hit_fraction_actor = {}\n", number(100));
        }
        for bone in &BONE_NAMES[..5] {
            if next() % 3 == 0 {
                continue;
            }
            text += &format!("{bone} = {}", number(100));
            text += &format!(", {}", number(80));
            text += &format!(", {}\n", next() % 2);
        }
    }
    // Outfits: protections of every kind, their bones' armour, how they wear.
    const PROTECTION_LINES: [&str; 11] = [
        "burn_protection",
        "strike_protection",
        "shock_protection",
        "wound_protection",
        "radiation_protection",
        "telepatic_protection",
        "chemical_burn_protection",
        "explosion_protection",
        "fire_wound_protection",
        "physic_strike_protection",
        "power_loss",
    ];
    let outfits = 1 + next() % 4;
    for i in 0..outfits {
        text += &format!("[outfit{i}]\n");
        for line in PROTECTION_LINES {
            if next() % 3 != 0 {
                text += &format!("{line} = {}\n", number(100));
            }
        }
        if next() % 4 != 0 {
            text += &format!("hit_fraction_actor = {}\n", number(100));
        }
        if next() % 5 != 0 {
            text += &format!("bones_koeff_protection = arm{}\n", next() % (armours + 1));
        }
        if next() % 3 != 0 {
            text += &format!("immunities_sect = imm{}\n", next() % 3);
        }
    }
    // The living: their condition's rates, immunities and bone damage.
    const CONDITION_LINES: [&str; 13] = [
        "health_hit_part",
        "power_hit_part",
        "min_wound_size",
        "killing_hit_treshold",
        "last_chance_health",
        "invulnerable_time",
        "radiation_v",
        "radiation_health_v",
        "morale_v",
        "psy_health_v",
        "bleeding_v",
        "wound_incarnation_v",
        "health_restore_v",
    ];
    let entities = 1 + next() % 4;
    for i in 0..entities {
        text += &format!("[cond{i}]\n");
        for line in CONDITION_LINES {
            if next() % 3 != 0 {
                text += &format!(
                    "{line} = {}\n",
                    number(if line == "invulnerable_time" {
                        90000
                    } else {
                        100
                    })
                );
            }
        }
        text += &format!("[entity{i}]\n");
        if next() % 4 != 0 {
            text += &format!("condition_sect = cond{}\n", next() % (entities + 1));
        }
        if next() % 4 != 0 {
            text += &format!("immunities_sect = imm{}\n", next() % 3);
        }
        if next() % 4 != 0 {
            text += &format!("damage = dmg{}\n", next() % (damages + 1));
        }
        if next() % 3 == 0 {
            text += &format!("health_hit_part = {}\n", number(200));
        }
    }
    let mut out = Vec::new();
    dump_combat_of(&parse_made_up(&text), &next, &mut out);
    out
}

// ---- Post-process effectors (`game::post_process`) ----

fn dump_post_process_info(info: &PostProcessInfo, out: &mut Vec<u8>) {
    for value in [
        info.blur,
        info.gray,
        info.duality_h,
        info.duality_v,
        info.noise_intensity,
        info.noise_grain,
        info.noise_fps,
        info.color_base[0],
        info.color_base[1],
        info.color_base[2],
        info.color_gray[0],
        info.color_gray[1],
        info.color_gray[2],
        info.color_add[0],
        info.color_add[1],
        info.color_add[2],
        info.color_map_influence,
        info.color_map_interpolate,
    ] {
        out.extend_from_slice(format!(" {}", num(value)).as_bytes());
    }
    out.extend_from_slice(b" [");
    escape(&info.color_map1, out);
    out.extend_from_slice(b"] [");
    escape(&info.color_map2, out);
    out.extend_from_slice(
        format!(
            "] {}{}",
            if info.is_identity(1e-4) {
                "identity"
            } else {
                "changed"
            },
            if info.is_identity(0.25) {
                " near\n"
            } else {
                " far\n"
            }
        )
        .as_bytes(),
    );
}

/// A .ppe file's bytes: whether they load (and cut short at made-up places),
/// the curves at times before, through and past the file's length, then
/// effectors playing it: added, stopped, taken away and given factors over 40
/// frames.
fn dump_post_process_bytes(file: &[u8], next: &dyn Fn() -> u32, out: &mut Vec<u8>) {
    let mut animation = PostProcessAnimation::default();
    let loaded = animation.load(file);
    let animation = Rc::new(animation);
    out.extend_from_slice(
        format!(
            "bytes {}{} length {}\ncut",
            file.len(),
            if loaded { " loaded" } else { " refused" },
            num(animation.length())
        )
        .as_bytes(),
    );
    for _ in 0..12 {
        let size = if file.is_empty() {
            0
        } else {
            (next() % file.len() as u32) as usize
        };
        let mut part = PostProcessAnimation::default();
        let whole = part.load(&file[..size]);
        out.extend_from_slice(
            format!(
                " {size}{}{}",
                if whole { "+" } else { "-" },
                num(part.length())
            )
            .as_bytes(),
        );
    }
    out.push(b'\n');
    if !loaded {
        return;
    }
    let length = animation.length();
    for k in -2..=20 {
        let time = length * k as f32 / 16.0 + if k == -2 { -1.0 } else { 0.0 };
        out.extend_from_slice(format!("at {}", num(time)).as_bytes());
        dump_post_process_info(&animation.evaluate(time), out);
    }
    let mut playing = PostProcessEffectors::default();
    let mut clock = (next() % 100) as f32;
    for frame in 0..40 {
        let dt = (1 + next() % 30) as f32 / 60.0;
        clock += dt;
        let id = (next() % 4) as i32;
        let what = next() % 12;
        let mut did = "-";
        if what < 3 {
            playing.add(id, Some(Rc::clone(&animation)), what == 0);
            did = "add";
        } else if what == 3 {
            let speed = (1 + next() % 4) as f32 / 2.0;
            did = if playing.stop(id, speed) {
                "stop"
            } else {
                "stop?"
            };
        } else if what == 4 {
            playing.remove(id);
            did = "remove";
        } else if what == 5 {
            let factor = (next() % 5) as f32 / 4.0;
            let speed = (1 + next() % 6) as f32;
            did = if playing.set_desired_factor(id, factor, speed) {
                "wish"
            } else {
                "wish?"
            };
        } else if what == 6 {
            let factor = (next() % 5) as f32 / 4.0;
            did = if playing.set_current_factor(id, factor) {
                "set"
            } else {
                "set?"
            };
        } else if what == 7 {
            playing.add(id, None, true);
            did = "none";
        }
        let now = playing.update(clock, dt).clone();
        out.extend_from_slice(
            format!(
                "frame {frame} {did} {id} playing {}{}",
                playing.count(),
                if playing.has(id) { "+" } else { "-" }
            )
            .as_bytes(),
        );
        dump_post_process_info(&now, out);
    }
}

fn dump_post_process(path: &str) -> Vec<u8> {
    let file = std::fs::read(path).unwrap_or_default();
    let state = Cell::new(file.len() as u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let mut out = Vec::new();
    dump_post_process_bytes(&file, &next, &mut out);
    out
}

fn dump_post_process_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let file: RefCell<Vec<u8>> = RefCell::new(Vec::new());
    let u8 = |v: u32| file.borrow_mut().push(v as u8);
    let u16 = |v: u32| {
        file.borrow_mut()
            .extend_from_slice(&(v as u16).to_le_bytes())
    };
    let f32 = |v: f32| file.borrow_mut().extend_from_slice(&v.to_le_bytes());
    // An envelope of up to six keys of every shape, their times going up (now and
    // then not).
    let envelope = || {
        u8(next() % 7);
        u8(next() % 7);
        let count = if next() % 3 == 0 { 0 } else { 1 + next() % 6 };
        u16(count);
        let mut time = (next() % 8) as f32 / 4.0;
        for _ in 0..count {
            f32(((next() % 401) as i32 - 200) as f32 / 100.0);
            f32(time);
            let shape = next() % 7;
            u8(shape);
            if shape != 4 {
                for _ in 0..7 {
                    u16(if next() % 16 == 0 {
                        next()
                    } else {
                        32768 + next() % 2048 - 1024
                    });
                }
            }
            if next() % 10 != 0 {
                time += (1 + next() % 12) as f32 / 8.0;
            }
        }
    };
    let versions = next() % 8;
    let version: u32 = match versions {
        0 => 1,
        1 => 0,
        2 => 17,
        _ => 2,
    };
    for k in 0..4 {
        u8(version >> (8 * k));
    }
    for _ in 0..3 {
        f32((next() % 3) as f32);
        for _ in 0..3 {
            envelope();
        }
    }
    for _ in 0..7 {
        envelope();
    }
    if version >= 2 {
        envelope();
        const MAPS: [&[u8]; 3] = [b"", b"fx\\cm_night", b"cm_\xf2\xe5\xf1\xf2"];
        for &c in MAPS[(next() % 3) as usize] {
            u8(u32::from(c));
        }
        if next() % 4 != 0 {
            u8(0);
        }
    }
    let mut file = file.into_inner();
    if next() % 12 == 0 {
        let cut = (next() % file.len() as u32) as usize;
        file.truncate(file.len() - cut);
    }

    // The first of the envelopes on its own, at times all round its keys.
    let mut out = Vec::new();
    let mut alone = Envelope::default();
    let mut pos = 8usize;
    let read = file.len() > 8 && alone.load(&file, &mut pos);
    out.extend_from_slice(
        format!(
            "envelope {}{} {}{} {}\n",
            if read { "read " } else { "not read " },
            alone.keys.len(),
            alone.behavior[0],
            alone.behavior[1],
            num(alone.length())
        )
        .as_bytes(),
    );
    for key in &alone.keys {
        out.extend_from_slice(
            format!(
                " key {} {} {} {} {} {} {} {} {} {}\n",
                num(key.value),
                num(key.time),
                key.shape,
                num(key.tension),
                num(key.continuity),
                num(key.bias),
                num(key.param[0]),
                num(key.param[1]),
                num(key.param[2]),
                num(key.param[3])
            )
            .as_bytes(),
        );
    }
    out.extend_from_slice(b" values");
    for k in -24..=96 {
        out.extend_from_slice(format!(" {}", num(alone.evaluate(k as f32 / 8.0))).as_bytes());
    }
    out.push(b'\n');
    dump_post_process_bytes(&file, &next, &mut out);
    out
}

// ---- Server entities (`game::server_entities`) ----

/// A spawn packet's state as an A-Life object with its shapes (as far as they
/// read), and as a zone of each of the four server classes.
fn dump_zone_state(data: &[u8], version: u16, out: &mut Vec<u8>) {
    let mut object = AlifeObjectState::default();
    let mut shapes = Vec::new();
    let mut r = ByteReader::new(data);
    let mut failed = String::new();
    let read = read_alife_object_state(&mut r, version, &mut object)
        .map_err(ShapeError::from)
        .and_then(|()| read_shapes(&mut r));
    match read {
        Ok(read) => shapes = read,
        Err(error) => failed = error.to_string(),
    }
    out.extend_from_slice(
        format!(
            " object {} {} {} {} {:08x} {} {} shapes {} at {} [{failed}]\n",
            object.graph_id,
            num(object.distance),
            object.node_id,
            object.flags,
            crc32(&to_game_bytes(&object.custom_data)),
            object.story_id,
            object.spawn_story_id,
            shapes.len(),
            r.position()
        )
        .as_bytes(),
    );
    for (index, entity) in [
        ZoneEntity::Custom,
        ZoneEntity::Anomalous,
        ZoneEntity::Visual,
        ZoneEntity::Torrid,
    ]
    .into_iter()
    .enumerate()
    {
        let mut zone = ZoneSpawnState::default();
        let read = read_zone_spawn_state(data, version, entity, &mut zone);
        out.extend_from_slice(
            format!(
                " zone {index}{}{} {} {} {} {} {} {} {} {} [",
                if read { " read " } else { " not read " },
                zone.restrictor_type,
                num(zone.max_power),
                zone.owner_id,
                zone.enabled_time,
                zone.disabled_time,
                zone.start_time_shift,
                num(zone.offline_radius),
                zone.artefact_spawn_count,
                zone.artefact_position_offset
            )
            .as_bytes(),
        );
        escape(&zone.visual, out);
        out.extend_from_slice(b"] [");
        escape(&zone.startup_animation, out);
        out.extend_from_slice(b"] [");
        escape(&zone.attack_animation, out);
        out.extend_from_slice(b"] [");
        escape(&zone.motion, out);
        out.extend_from_slice(format!("] {} shapes", zone.object.node_id).as_bytes());
        for shape in &zone.shapes {
            let (name, values): (&str, &[f32]) = if shape.kind == SpawnShapeType::Sphere {
                (" sphere", &shape.sphere)
            } else {
                (" box", &shape.box_matrix)
            };
            out.extend_from_slice(name.as_bytes());
            for v in values {
                out.extend_from_slice(format!(" {}", num(*v)).as_bytes());
            }
        }
        out.push(b'\n');
    }
}

fn dump_server_entities(path: &str) -> Vec<u8> {
    let mut spawn = AllSpawn::default();
    if !spawn.read(&std::fs::read(path).unwrap_or_default()) {
        return b"not a spawn file\n".to_vec();
    }
    let mut out = format!("spawns {}\n", spawn.spawns().len()).into_bytes();
    for s in spawn.spawns() {
        let e = &s.entity;
        out.extend_from_slice(format!("{} ", s.id).as_bytes());
        escape(&e.section, &mut out);
        out.extend_from_slice(
            format!(" version {} state {}\n", e.version, e.state.len()).as_bytes(),
        );
        dump_zone_state(&e.state, e.version, &mut out);
    }
    out
}

fn dump_server_entity_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    // The packet versions on each side of every change of the format.
    const VERSIONS: [u16; 46] = [
        0, 1, 3, 4, 7, 8, 21, 22, 23, 24, 25, 26, 27, 28, 38, 39, 49, 50, 57, 58, 61, 62, 66, 67,
        74, 75, 78, 79, 80, 82, 83, 84, 101, 102, 103, 104, 105, 106, 107, 111, 112, 113, 117, 118,
        122, 128,
    ];
    let mut out = Vec::new();
    for _ in 0..6 {
        let version = VERSIONS[(next() % 46) as usize];
        let entity = next() % 4;
        let data: RefCell<Vec<u8>> = RefCell::new(Vec::new());
        let noise = |count: u32| {
            for _ in 0..count {
                data.borrow_mut().push(next() as u8);
            }
        };
        let text = || {
            const TEXTS: [&[u8]; 5] = [
                b"",
                b"idle",
                b"dynamics\\anomaly\\fuzz",
                b"[logic]\ncfg = x.ltx",
                b"\xe7\xee\xed\xe0",
            ];
            data.borrow_mut()
                .extend_from_slice(TEXTS[(next() % 5) as usize]);
            data.borrow_mut().push(0);
        };
        if next() % 10 == 0 {
            noise(next() % 200);
        } else {
            // A state as its classes write it for this version (CSE_ALifeObject, the
            // shapes, the restrictor, the custom zone, then the class's own), every number
            // made up.
            if version >= 1 {
                if version > 24 {
                    if version < 83 {
                        noise(4);
                    }
                } else {
                    noise(1);
                }
                if version < 83 {
                    noise(4);
                }
                if version < 4 {
                    noise(2);
                }
                noise(6);
            }
            if version >= 4 {
                noise(4);
            }
            if version >= 8 {
                noise(4);
            }
            if version > 22 && version <= 79 {
                noise(2);
            }
            if version > 23 && version < 84 {
                text();
            }
            if version > 49 {
                noise(4);
            }
            if version > 57 {
                text();
            }
            if version > 61 {
                noise(4);
            }
            if version > 111 {
                noise(4);
            }
            let shapes = next() % 4;
            data.borrow_mut().push(shapes as u8);
            for _ in 0..shapes {
                let kind = if next() % 12 == 0 { 2 } else { next() % 2 };
                data.borrow_mut().push(kind as u8);
                noise(if kind == 0 { 16 } else { 48 });
            }
            if version > 74 {
                noise(1);
            }
            noise(4);
            if version < 113 {
                noise(8);
            }
            if version > 66 && version < 118 {
                noise(4);
            }
            if version > 102 {
                noise(4);
            }
            if version > 105 {
                noise(8);
            }
            if version > 106 {
                noise(4);
            }
            if entity == 3 {
                text();
            } else if entity != 0 {
                if version > 21 {
                    noise(4);
                    if version < 113 {
                        noise(4);
                        let count = next() % 3;
                        data.borrow_mut().extend_from_slice(&[count as u8, 0]);
                        for _ in 0..count {
                            text();
                            noise(4);
                        }
                    }
                }
                if version > 25 {
                    noise(6);
                }
                if version < 67 && version > 27 {
                    noise(4);
                }
                if version > 38 && version < 113 {
                    noise(4);
                }
                if version > 78 && version < 113 {
                    noise(12);
                }
                if version == 102 {
                    noise(4);
                }
                if entity == 2 {
                    text();
                    if version > 103 {
                        noise(1);
                    }
                    text();
                    text();
                }
            }
            let fault = next() % 8;
            let size = data.borrow().len();
            if fault == 0 && size != 0 {
                data.borrow_mut().truncate((next() % size as u32) as usize);
            } else if fault == 1 {
                noise(next() % 9);
            }
        }
        let data = data.into_inner();
        out.extend_from_slice(
            format!("state version {version} as {entity} bytes {}\n", data.len()).as_bytes(),
        );
        dump_zone_state(&data, version, &mut out);
    }
    out
}

// ---- Restrictor shapes and the news (`game::shapes`, `game::news`) ----

fn dump_shape_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    // A number of quarters a float holds exactly, within `reach` either way.
    let exact = |reach: i32| ((next() % (reach * 8 + 1) as u32) as i32 - reach * 4) as f32 / 4.0;
    let mut shapes = RestrictorShapes::default();
    let mut out = format!(
        "new {}{}",
        if shapes.is_empty() {
            "empty"
        } else {
            "not empty"
        },
        if shapes.inside(&[0.0; 3], 0.001) {
            " inside\n"
        } else {
            " outside\n"
        }
    )
    .into_bytes();
    let mut position = [0.0f32; 3];
    if next() % 4 != 0 {
        let mut angles = [0.0f32; 3];
        for p in &mut position {
            *p = exact(200);
        }
        for a in &mut angles {
            // Hundredths from -3.14 to 3.14, as the C++ dump makes them.
            *a = (next() % 629) as f32 / 100.0 - 314.0 / 100.0;
        }
        shapes.set_transform(&position, &angles);
    }
    let spheres = next() % 3;
    for _ in 0..spheres {
        let mut center = [0.0f32; 3];
        for c in &mut center {
            *c = exact(20);
        }
        let radius = (next() % 40) as f32 / 4.0;
        shapes.add_sphere(&center, radius);
    }
    let boxes = next() % 3;
    for _ in 0..boxes {
        // The unit cube scaled along its axes, sometimes sheared or turned, sometimes
        // flat.
        let mut matrix = [0.0f32; 12];
        let kind = next() % 8;
        if kind != 0 {
            for axis in 0..3 {
                matrix[axis * 4] = (1 + next() % 10) as f32;
            }
            if kind < 3 {
                for (k, value) in matrix.iter_mut().enumerate().take(9) {
                    if k % 4 != 0 {
                        *value = exact(4);
                    }
                }
            }
        }
        for value in &mut matrix[9..] {
            *value = exact(30);
        }
        shapes.add_box(&matrix);
    }
    out.extend_from_slice(
        format!(
            "shapes {spheres} {boxes}{}",
            if shapes.is_empty() {
                " empty\n"
            } else {
                " not empty\n"
            }
        )
        .as_bytes(),
    );
    const RADII: [f32; 4] = [0.001, 0.5, 2.0, 0.0];
    let mut inside = 0;
    for _ in 0..6 {
        for _ in 0..64 {
            let mut point = [0.0f32; 3];
            for a in 0..3 {
                point[a] = position[a] + exact(25);
            }
            let radius = RADII[(next() % 4) as usize];
            let is = shapes.inside(&point, radius);
            inside += i32::from(is);
            out.push(if is { b'1' } else { b'0' });
        }
        out.push(b'\n');
    }
    shapes.clear();
    out.extend_from_slice(
        format!(
            "inside {inside}{}",
            if shapes.is_empty() {
                " cleared\n"
            } else {
                " NOT cleared\n"
            }
        )
        .as_bytes(),
    );
    out
}

fn dump_news_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    const TEXTS: [&str; 4] = ["", "st_tip", "A stalker has died.", "ui\\ui_iconsTotal"];
    let made = || {
        let mut news = GameNews {
            kind: if next() % 2 == 0 {
                GameNewsType::News
            } else {
                GameNewsType::Talk
            },
            ..GameNews::default()
        };
        news.caption = TEXTS[(next() % 4) as usize].to_string();
        news.text = TEXTS[(next() % 4) as usize].to_string();
        news.texture = TEXTS[(next() % 4) as usize].to_string();
        for v in &mut news.texture_rect {
            *v = (next() % 400) as f32 / 4.0;
        }
        news.show_time = (next() % 9000) as i32;
        news
    };
    fn line(news: &GameNews, out: &mut Vec<u8>) {
        let r = &news.texture_rect;
        out.extend_from_slice(
            format!(
                " {} [{}] [{}] [{}] {}{}{}{} {} {}\n",
                news.kind as i32,
                news.caption,
                news.text,
                news.texture,
                num(r[0]),
                num(r[1]),
                num(r[2]),
                num(r[3]),
                news.show_time,
                news.receive_time
            )
            .as_bytes(),
        );
    }
    let mut log = NewsLog::default();
    let mut clock = next();
    let mut game = 0u64;
    let mut out = Vec::new();
    for step in 0..40 {
        clock = clock.wrapping_add(next() % 3000);
        game += u64::from(next() % 100000);
        let what = next() % 8;
        out.extend_from_slice(format!("step {step} {what}").as_bytes());
        if what < 2 {
            log.add(made(), game);
        } else if what < 4 {
            let news = made();
            let delay = if next() % 10 == 0 {
                0xFFFF_FFF0
            } else {
                next() % 5000
            };
            log.add_deferred(news, delay, clock);
        } else if what == 4 {
            log.update(clock, game);
        } else if what == 5 {
            let fresh = log.take_new();
            out.extend_from_slice(format!(" took {}\n", fresh.len()).as_bytes());
            for news in &fresh {
                line(news, &mut out);
            }
        } else if what == 6 && next() % 4 == 0 {
            log.clear();
        }
        out.extend_from_slice(
            format!(
                " all {} waiting {}\n",
                log.all().len(),
                log.deferred_count()
            )
            .as_bytes(),
        );
    }
    log.update(clock.wrapping_add(5000), game);
    out.extend_from_slice(
        format!(
            "log {} waiting {} new {}\n",
            log.all().len(),
            log.deferred_count(),
            log.take_new().len()
        )
        .as_bytes(),
    );
    for news in log.all() {
        line(news, &mut out);
    }
    out
}

// ---- The UI's XML reader (`ui::xml`) ----

fn dump_xml_node(node: &XmlNode, depth: usize, out: &mut Vec<u8>) {
    out.extend(std::iter::repeat_n(b' ', depth));
    escape(&node.name, out);
    for (name, value) in &node.attributes {
        out.push(b' ');
        escape(name, out);
        out.extend_from_slice(b"=[");
        escape(value, out);
        out.push(b']');
    }
    out.extend_from_slice(b" {");
    escape(&node.text, out);
    out.extend_from_slice(b"}\n");
    for child in &node.children {
        dump_xml_node(child, depth + 1, out);
    }
}

/// What a reader answers about its file: each of the root's first children by
/// its name and index (its text as text and as numbers, its first attribute the
/// same ways, how many of its first child's name it has), a path two names
/// deep, and the same from a local root.
fn dump_xml_queries(xml: &XmlReader, out: &mut Vec<u8>) {
    let Some(root) = xml.root() else {
        out.extend_from_slice(b"no root\n");
        return;
    };
    let same = |a: Option<&XmlNode>, b: &XmlNode| a.is_some_and(|a| std::ptr::eq(a, b));
    out.extend_from_slice(b"root ");
    escape(&root.name, out);
    out.extend_from_slice(
        format!(
            " {}{}{}",
            root.children.len(),
            if same(xml.local_root(), root) {
                " local"
            } else {
                " NOT local"
            },
            if same(xml.navigate_to_node("", 0), root) {
                " found\n"
            } else {
                " NOT found\n"
            }
        )
        .as_bytes(),
    );
    for (i, child) in root.children.iter().enumerate().take(6) {
        let index = root.children[..i]
            .iter()
            .filter(|before| before.name == child.name)
            .count() as i32;
        let path = child.name.as_str();
        let tag = child
            .children
            .first()
            .map_or("x", |first| first.name.as_str());
        out.push(b' ');
        escape(path, out);
        out.extend_from_slice(
            format!(
                "#{index}{}{}",
                if same(xml.navigate_to_node(path, index), child) {
                    " found"
                } else {
                    " NOT found"
                },
                if xml.node_exist(path, index + 50) {
                    " more ["
                } else {
                    " ["
                }
            )
            .as_bytes(),
        );
        escape(&xml.read(path, index, "def"), out);
        out.extend_from_slice(
            format!(
                "] {} {} {} {}",
                num(xml.read_flt(path, index, -1.0)),
                xml.read_int(path, index, -1),
                xml.get_nodes_num(path, index, tag),
                root.child_count(path)
            )
            .as_bytes(),
        );
        let attribute = child
            .attributes
            .first()
            .map_or("x", |first| first.0.as_str());
        out.extend_from_slice(b" [");
        escape(&xml.read_attrib(path, index, attribute, "def"), out);
        out.extend_from_slice(
            format!(
                "] {} {} [",
                num(xml.read_attrib_flt(path, index, attribute, -1.0)),
                xml.read_attrib_int(path, index, attribute, -1)
            )
            .as_bytes(),
        );
        escape(&xml.read_attrib(path, index, "no_such_attribute", ""), out);
        out.push(b']');
        if !child.children.is_empty() {
            let deep = format!("{path}:{tag}");
            out.extend_from_slice(b" deep [");
            escape(&xml.read(&deep, 0, "def"), out);
            out.extend_from_slice(
                format!(
                    "] {}",
                    xml.get_nodes_num(if index == 0 { path } else { "no_such_node" }, 0, tag)
                )
                .as_bytes(),
            );
            xml.set_local_root(Some(child));
            out.extend_from_slice(b" local [");
            escape(&xml.read(tag, 0, "def"), out);
            out.extend_from_slice(
                format!(
                    "]{}{}",
                    if xml.node_exist(path, 0) { "+" } else { "-" },
                    if same(xml.local_root(), child) {
                        ""
                    } else {
                        " NOT set"
                    }
                )
                .as_bytes(),
            );
            xml.set_local_root(None);
        }
        out.push(b'\n');
    }
}

fn dump_xml(path: &str) -> Vec<u8> {
    let Ok(bytes) = std::fs::read(path) else {
        return b"no file\n".to_vec();
    };
    let text = from_game_bytes(&bytes);
    let mut out = Vec::new();
    let mut xml = XmlReader::new();
    out.extend_from_slice(if xml.load_text(&text) {
        b"parsed\n".as_slice()
    } else {
        b"not parsed\n".as_slice()
    });
    if let Some(root) = xml.root() {
        dump_xml_node(root, 0, &mut out);
    }
    dump_xml_queries(&xml, &mut out);
    // As the game loads it: from its folder under configs, with what it includes,
    // and the widescreen file when there is one.
    let slashed = path.replace('\\', "/");
    if let (Some(configs), Some(name)) = (slashed.rfind("/configs/"), slashed.rfind('/'))
        && name > configs + 8
    {
        let game_root = &slashed[..configs];
        let folder = &slashed[configs + 9..name];
        let file = &slashed[name + 1..];
        let read = |relative: &str| {
            std::fs::read(format!("{game_root}/{relative}"))
                .ok()
                .map(|bytes| from_game_bytes(&bytes))
        };
        for widescreen in [false, true] {
            let mut loaded = XmlReader::new();
            let ok = loaded.load(&read, folder, file, widescreen);
            let mut tree = Vec::new();
            if let Some(root) = loaded.root() {
                dump_xml_node(root, 0, &mut tree);
            }
            out.extend_from_slice(
                format!(
                    "loaded {}{}{}] {} {:08x}\n",
                    if widescreen { "wide " } else { "" },
                    if ok { "yes [" } else { "no [" },
                    loaded.file_name(),
                    tree.iter().filter(|&&b| b == b'\n').count(),
                    crc32(&tree)
                )
                .as_bytes(),
            );
        }
    }
    out
}

fn dump_xml_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    // XML from pieces: tags that open and close (not always in step), attributes of
    // every form, entities, comments, CDATA, instructions, text, and now and then
    // something broken.
    const NAMES: [&[u8]; 7] = [b"w", b"text", b"auto_static", b"btn", b"string", b"a", b"b"];
    const VALUES: [&[u8]; 17] = [
        b"",
        b"1",
        b"2.5",
        b"-7",
        b"ui\\\\back",
        b"x&amp;y",
        b"&lt;&#65;&#x42;&gt;",
        b"&#1055;&#x44f;",
        b"&unknown;",
        b"&#-5;",
        b"&toolongentityname;",
        b"a'b",
        b"12abc",
        b"&quot;q&apos;",
        b"\xf2\xe5\xea\xf1\xf2",
        b"0x10",
        b" 3 ",
    ];
    const PIECES: [&[u8]; 16] = [
        b"<!-- a comment -->",
        b"<![CDATA[<raw> & ]]>",
        b"<?pi x?>",
        b" some text ",
        b"\n",
        b"&amp;",
        b"<!DOCTYPE w>",
        b"<![CDATA[open",
        b"<!-- open",
        b"</",
        b"<",
        b">",
        b"#include \"ui\\\\x.xml\"\n",
        b"\t",
        b"12.5",
        b"&#x20AC;",
    ];
    let mut text: Vec<u8> = Vec::new();
    if next() % 6 == 0 {
        text.extend_from_slice(b"\xEF\xBB\xBF");
    }
    if next() % 3 == 0 {
        text.extend_from_slice(b"<?xml version=\"1.0\" encoding=\"windows-1251\"?>\n");
    }
    let count = 4 + next() % 40;
    let mut open: Vec<&[u8]> = Vec::new();
    for _ in 0..count {
        let what = next() % 10;
        if what < 4 {
            let name = NAMES[(next() % 7) as usize];
            text.push(b'<');
            text.extend_from_slice(name);
            let attributes = next() % 4;
            for _ in 0..attributes {
                if next() % 8 != 0 {
                    text.push(b' ');
                }
                text.extend_from_slice(NAMES[(next() % 7) as usize]);
                let form = next() % 8;
                let value = VALUES[(next() % 17) as usize];
                if form < 4 {
                    text.extend_from_slice(b"=\"");
                    text.extend_from_slice(value);
                    text.push(b'"');
                } else if form == 4 {
                    text.extend_from_slice(b" = '");
                    text.extend_from_slice(value);
                    text.push(b'\'');
                } else if form == 5 {
                    text.push(b'=');
                    text.extend_from_slice(value);
                } else if form == 6 {
                    text.extend_from_slice(b"=\"");
                    text.extend_from_slice(value);
                }
            }
            let end = next() % 8;
            if end < 2 {
                text.extend_from_slice(b"/>");
            } else if end < 7 {
                text.push(b'>');
                open.push(name);
            }
        } else if what < 6 && !open.is_empty() {
            text.extend_from_slice(b"</");
            text.extend_from_slice(if next() % 10 == 0 {
                b"other"
            } else {
                open[open.len() - 1]
            });
            text.push(b'>');
            open.pop();
        } else if what < 8 {
            text.extend_from_slice(VALUES[(next() % 17) as usize]);
        } else {
            text.extend_from_slice(PIECES[(next() % 16) as usize]);
        }
    }
    if next() % 3 != 0 {
        while let Some(name) = open.pop() {
            text.extend_from_slice(b"</");
            text.extend_from_slice(name);
            text.push(b'>');
        }
    }
    let mut out = format!("text {:08x}\n", crc32(&text)).into_bytes();
    let mut xml = XmlReader::new();
    out.extend_from_slice(if xml.load_text(&from_game_bytes(&text)) {
        b"parsed\n".as_slice()
    } else {
        b"not parsed\n".as_slice()
    });
    if let Some(root) = xml.root() {
        dump_xml_node(root, 0, &mut out);
    }
    dump_xml_queries(&xml, &mut out);
    out.extend_from_slice(b"names");
    for file in ["menu", "menu.xml", "ui/a.b/menu", "a.b\\menu", ""] {
        for widescreen in [false, true] {
            let has = next() % 2 == 0;
            out.extend_from_slice(
                format!(" [{}]", correct_xml_name(file, widescreen, &|_| has)).as_bytes(),
            );
        }
    }
    out.push(b'\n');
    out
}

// ---- The AI graphs ----

fn add_u32(to: &mut Vec<u8>, v: u32) {
    to.extend_from_slice(&v.to_le_bytes());
}

fn add_f32(to: &mut Vec<u8>, v: f32) {
    add_u32(to, v.to_bits());
}

fn bits3(v: &[f32; 3]) -> String {
    format!("{} {} {}", bits(v[0]), bits(v[1]), bits(v[2]))
}

/// A level graph: what it holds, and what it answers to made-up questions (the
/// vertex at a position and near it, heights, distances, ways from one vertex
/// to another).
fn dump_level_graph(g: &LevelGraph, out: &mut Vec<u8>) {
    let count = g.vertex_count();
    let mut line = |text: String| {
        out.extend_from_slice(text.as_bytes());
        out.push(b'\n');
    };
    line(format!(
        "version {} vertices {count} cell {} box {} {}",
        g.version(),
        bits(g.cell_size()),
        bits3(&g.box_min()),
        bits3(&g.box_max())
    ));
    let (mut all, mut positions, mut normals) = (Vec::new(), Vec::new(), Vec::new());
    for (i, v) in g.vertices().iter().enumerate() {
        for link in v.links {
            add_u32(&mut all, link);
        }
        add_u32(
            &mut all,
            u32::from(v.high_cover) | (u32::from(v.low_cover) << 16),
        );
        add_u32(&mut all, u32::from(v.plane) | (u32::from(v.y) << 16));
        add_u32(&mut all, v.xz);
        for c in g.position(i as u32) {
            add_f32(&mut positions, c);
        }
        for c in g.normal(i as u32) {
            add_f32(&mut normals, c);
        }
    }
    line(format!(
        "vertices {} positions {} normals {}",
        crc_of(&all),
        crc_of(&positions),
        crc_of(&normals)
    ));

    let state = Cell::new(count.wrapping_mul(2654435761).wrapping_add(12345));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let offset = |scale: f32| ((next() % 2001) as i32 - 1000) as f32 / scale;
    let path_line = |from: u32, to: u32, max_visited: u32| {
        let mut ids = Vec::new();
        for id in g.find_path(from, to, max_visited) {
            add_u32(&mut ids, id);
        }
        format!("path {from} {to} {max_visited} {}", crc_of(&ids))
    };
    // Vertices there are none of.
    line(format!(
        "past the end {} {} {} {}",
        bits3(&g.position(count)),
        bits3(&g.normal(count.wrapping_add(7))),
        bits(g.plane_y(count, 1.0, 2.0)),
        bits(g.distance(count, 0))
    ));
    line(path_line(count, 0, 0));
    line(path_line(0, 0, 0));
    let origin = [0.0f32; 3];
    line(format!(
        "origin {} {} {} {}",
        g.vertex_id(&origin),
        g.vertex_near(&origin),
        g.nearest_vertex(&origin),
        if g.inside_box(&origin) { "in" } else { "out" }
    ));
    if count == 0 {
        return;
    }
    for _ in 0..300 {
        let v = next() % count;
        let w = next() % count;
        let mut p = g.position(v);
        p[0] += offset(64.0);
        p[1] += offset(256.0);
        p[2] += offset(64.0);
        line(format!(
            "probe {v} {} {} {} {} {}",
            g.vertex_id(&p),
            g.vertex_near(&p),
            if g.inside_box(&p) { "in" } else { "out" },
            bits(g.plane_y(v, p[0], p[2])),
            bits(g.distance(v, w))
        ));
    }
    for i in 0..4 {
        let away = [
            g.box_min()[0] - 50.0 - i as f32 * 10.0,
            g.box_min()[1],
            g.box_max()[2] + 30.0 + i as f32,
        ];
        line(format!(
            "far {} {}",
            g.nearest_vertex(&away),
            g.vertex_near(&away)
        ));
    }
    for _ in 0..60 {
        let from = next() % count;
        let kind = next() % 3;
        let pick = next();
        // A way to a vertex not far off in the file with no limit, or to any vertex
        // with one.
        line(path_line(
            from,
            if kind == 0 {
                (from + pick % 2000) % count
            } else {
                pick % count
            },
            [0, 500, 20000][kind as usize],
        ));
    }
}

fn cross_line(table: &CrossTable) -> String {
    let mut cells = Vec::new();
    for i in 0..table.level_vertex_count() {
        add_u32(&mut cells, u32::from(table.vertex(i).game_vertex));
        add_f32(&mut cells, table.vertex(i).distance);
    }
    let past = table.vertex(table.level_vertex_count());
    format!(
        "version {} vertices {} game vertices {} cells {} past the end {} {}",
        table.version(),
        table.level_vertex_count(),
        table.game_vertex_count(),
        crc_of(&cells),
        past.game_vertex,
        bits(past.distance)
    )
}

/// A game graph: its levels, vertices, edges, death points and cross tables,
/// and what it answers to made-up questions (levels by name, edges' lengths,
/// the nearest vertex, ways between vertices).
fn dump_game_graph(g: &GameGraph, out: &mut Vec<u8>) {
    let count = g.vertex_count();
    out.extend_from_slice(
        format!(
            "version {} vertices {count} levels {}\n",
            g.version(),
            g.levels().len()
        )
        .as_bytes(),
    );
    for (id, level) in g.levels() {
        out.extend_from_slice(format!("level {id} ").as_bytes());
        escape(&level.name, out);
        out.push(b' ');
        escape(&level.section, out);
        let found = g.find_level(&level.name.to_ascii_uppercase());
        out.extend_from_slice(
            format!(
                " {} {} by name {} by id {} next id {} first vertex {}\n",
                bits3(&level.offset),
                crc_of(&level.guid),
                found.map_or("none".to_string(), |found| found.id.to_string()),
                if g.level_by_id(*id)
                    .is_some_and(|by_id| std::ptr::eq(by_id, level))
                {
                    "yes"
                } else {
                    "no"
                },
                if g.level_by_id(id.wrapping_add(1)).is_some() {
                    "yes"
                } else {
                    "no"
                },
                g.some_vertex_of_level(*id)
            )
            .as_bytes(),
        );
        match g.cross_table_of(*id) {
            Some(table) => {
                out.extend_from_slice(format!("cross {}\n", cross_line(table)).as_bytes())
            }
            None => out.extend_from_slice(b"cross none\n"),
        }
    }
    let mut all = Vec::new();
    for (i, v) in g.vertices().iter().enumerate() {
        for c in v.level_point {
            add_f32(&mut all, c);
        }
        for c in v.game_point {
            add_f32(&mut all, c);
        }
        add_u32(&mut all, u32::from(v.level_id));
        add_u32(&mut all, v.level_vertex_id);
        all.extend_from_slice(&v.vertex_types);
        add_u32(&mut all, v.edge_offset);
        add_u32(&mut all, v.death_point_offset);
        add_u32(
            &mut all,
            u32::from(v.edge_count) | (u32::from(v.death_point_count) << 8),
        );
        for edge in g.edges(i as u32) {
            add_u32(&mut all, u32::from(edge.vertex));
            add_f32(&mut all, edge.distance);
        }
        for point in g.death_points(i as u32) {
            for c in point.point {
                add_f32(&mut all, c);
            }
            add_u32(&mut all, point.level_vertex_id);
            add_f32(&mut all, point.distance);
        }
    }
    out.extend_from_slice(format!("vertices {}\n", crc_of(&all)).as_bytes());
    out.extend_from_slice(
        format!(
            "none {} {} {} {} {}\n",
            if g.find_level("no such level").is_some() {
                "found"
            } else {
                "none"
            },
            if g.edges(count).is_empty() {
                "no edges"
            } else {
                "edges"
            },
            bits(g.edge_distance(count, 0)),
            g.find_path(count, 0).len(),
            g.find_path(0, 0).len()
        )
        .as_bytes(),
    );
    if count == 0 {
        return;
    }
    let state = Cell::new(count.wrapping_mul(2654435761).wrapping_add(54321));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    for _ in 0..200 {
        let v = next() % count;
        let w = next() % count;
        let nudge = (next() % 2001) as i32 - 1000;
        let at = g.vertices()[w as usize].level_point;
        let p = [at[0] + nudge as f32 / 8.0, at[1], at[2]];
        let (mut way, mut through) = (Vec::new(), Vec::new());
        for id in g.find_path(v, w) {
            add_u32(&mut way, id);
        }
        // The same, by way of only the vertices whose first location type is not a
        // multiple of 3.
        for id in g.find_path_through(
            v,
            w,
            Some(&|id| !g.vertices()[id as usize].vertex_types[0].is_multiple_of(3) || id == w),
        ) {
            add_u32(&mut through, id);
        }
        out.extend_from_slice(
            format!(
                "ask {v} {w} {} {} {} {}\n",
                bits(g.edge_distance(v, w)),
                g.nearest_vertex_on_level(g.vertices()[v as usize].level_id, &p),
                crc_of(&way),
                crc_of(&through)
            )
            .as_bytes(),
        );
    }
}

fn dump_level_ai(path: &str) -> Vec<u8> {
    let mut out = Vec::new();
    match LevelGraph::read(&std::fs::read(path).unwrap_or_default()) {
        Ok(graph) => dump_level_graph(&graph, &mut out),
        Err(error) => out.extend_from_slice(format!("not a level graph: {error}\n").as_bytes()),
    }
    out
}

fn dump_gct(path: &str) -> Vec<u8> {
    match CrossTable::read(&std::fs::read(path).unwrap_or_default(), true) {
        Ok(table) => format!("{}\n", cross_line(&table)).into_bytes(),
        Err(error) => format!("not a cross table: {error}\n").into_bytes(),
    }
}

fn dump_game_graph_file(path: &str) -> Vec<u8> {
    let bytes = std::fs::read(path).unwrap_or_default();
    // all.spawn: the graph is chunk 4 (Clear Sky and Call of Pripyat).
    let data = if path.ends_with(".spawn") {
        match noolith_data::chunks::ByteReader::new(&bytes).chunk(4) {
            Some(chunk) => chunk.data(),
            None => return b"no chunk 4\n".to_vec(),
        }
    } else {
        &bytes
    };
    let mut out = Vec::new();
    match GameGraph::read(data) {
        Ok(graph) => dump_game_graph(&graph, &mut out),
        Err(error) => out.extend_from_slice(format!("not a game graph: {error}\n").as_bytes()),
    }
    out
}

/// The graphs of a converted game's folder, as the game asks for them: the game
/// graph, then each level in its levels folder (and one there is not) with its
/// graph, cross table and id, and the game vertex at made-up positions; what
/// was noted on the way.
fn dump_ai_graphs(folder: &str) -> Vec<u8> {
    let mut graphs = AiGraphs::new(folder);
    let mut out = Vec::new();
    match graphs.game() {
        Some(game) => out.extend_from_slice(
            format!(
                "game version {} vertices {}\n",
                game.version(),
                game.vertex_count()
            )
            .as_bytes(),
        ),
        None => out.extend_from_slice(b"game none\n"),
    }
    let mut names: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(Path::new(folder).join("levels")) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                names.push(path_to_utf8(Path::new(&entry.file_name())));
            }
        }
    }
    names.sort();
    names.push("nowhere".to_string());
    let state = Cell::new(
        (names.len() as u32)
            .wrapping_mul(2654435761)
            .wrapping_add(999),
    );
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let mut shout = false;
    for name in &names {
        // Every second one asked for in capitals.
        let name = if shout {
            name.to_ascii_uppercase()
        } else {
            name.clone()
        };
        shout = !shout;
        out.extend_from_slice(b"level ");
        out.extend_from_slice(name.as_bytes());
        let graph = graphs
            .level(&name)
            .map(|graph| (graph.version(), graph.vertex_count()));
        match graph {
            Some((version, count)) => {
                out.extend_from_slice(format!(" graph {version} {count}").as_bytes())
            }
            None => out.extend_from_slice(b" graph none"),
        }
        match graphs.cross(&name) {
            Some(table) => {
                out.extend_from_slice(format!(" cross {}", cross_line(table)).as_bytes())
            }
            None => out.extend_from_slice(b" cross none"),
        }
        out.extend_from_slice(format!(" id {} at", graphs.level_id(&name)).as_bytes());
        out.extend_from_slice(format!(" {}", graphs.game_vertex_at(&name, &[0.0; 3])).as_bytes());
        if let Some((_, count)) = graph.filter(|&(_, count)| count != 0) {
            for _ in 0..10 {
                let vertex = next() % count;
                let mut p = graphs
                    .level(&name)
                    .map_or([0.0; 3], |graph| graph.position(vertex));
                let nudge = (next() % 2001) as i32 - 1000;
                p[0] += nudge as f32 / 64.0;
                out.extend_from_slice(format!(" {}", graphs.game_vertex_at(&name, &p)).as_bytes());
            }
        }
        out.push(b'\n');
    }
    for warning in graphs.warnings() {
        out.extend_from_slice(b"warning ");
        escape(warning, &mut out);
        out.push(b'\n');
    }
    out
}

fn dump_ai_graph_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    fn u16(f: &mut Vec<u8>, v: u32) {
        f.extend_from_slice(&(v as u16).to_le_bytes());
    }
    fn u32(f: &mut Vec<u8>, v: u32) {
        f.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(f: &mut Vec<u8>, v: f32) {
        f.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    let noise = |f: &mut Vec<u8>, count: u32| {
        for _ in 0..count {
            f.push(next() as u8);
        }
    };
    let sane = |scale: f32| ((next() % 4001) as i32 - 2000) as f32 / scale;
    fn chunk(to: &mut Vec<u8>, id: u32, data: &[u8]) {
        u32(to, id);
        u32(to, data.len() as u32);
        to.extend_from_slice(data);
    }

    // A level graph of a made-up version: a grid of cells, some of them holes, some
    // with two floors, each linked to its neighbours (or not, or to nothing there
    // is). With it, how many vertices it has.
    let make_level = || -> (Vec<u8>, u32) {
        let version = 8 + next() % 6;
        const CELLS: [f32; 3] = [0.7, 1.0, 0.35];
        let cell = CELLS[(next() % 3) as usize];
        let columns = 3 + next() % 14;
        let rows = 3 + next() % 14;
        let mut first = vec![0u32; (columns * rows) as usize];
        let mut floors = vec![0u32; (columns * rows) as usize];
        let mut count = 0u32;
        for c in 0..(columns * rows) as usize {
            let chance = next() % 20;
            floors[c] = if chance < 3 {
                0
            } else if chance < 5 {
                2
            } else {
                1
            };
            first[c] = count;
            count += floors[c];
        }
        let fault = next() % 40;
        let mut f = Vec::new();
        u32(
            &mut f,
            if fault == 1 {
                7
            } else if fault == 2 {
                14
            } else {
                version
            },
        );
        u32(&mut f, if fault == 3 { count + 1000 } else { count });
        f32(&mut f, if fault == 4 { 0.0 } else { cell });
        f32(&mut f, 20.0);
        let low = [-10.0f32, -2.0, -20.0];
        let high = [
            low[0] + (columns - 1) as f32 * cell,
            18.0,
            low[2] + (rows - 1) as f32 * cell,
        ];
        // Now and then a box is turned inside out: by a cell, which leaves no rows, or
        // by far more.
        for k in 0..3 {
            f32(
                &mut f,
                if fault == 5 {
                    high[k] + cell
                } else if fault == 7 {
                    high[k] + 40.0
                } else {
                    low[k]
                },
            );
        }
        for value in high {
            f32(&mut f, value);
        }
        noise(&mut f, 16);
        let bits = if version <= 10 {
            23u32
        } else if version <= 12 {
            25
        } else {
            26
        };
        let link_bytes = if version <= 10 { 12usize } else { 13 };
        for c in 0..columns * rows {
            for storey in 0..floors[c as usize] {
                let (x, z) = (c / rows, c % rows);
                let mut links = [0u32; 4];
                for (side, link) in links.iter_mut().enumerate() {
                    let nx = if side == 0 {
                        x.wrapping_sub(1)
                    } else if side == 1 {
                        x + 1
                    } else {
                        x
                    };
                    let nz = if side == 2 {
                        z.wrapping_sub(1)
                    } else if side == 3 {
                        z + 1
                    } else {
                        z
                    };
                    let chance = next() % 50;
                    *link = (1u32 << bits) - 1;
                    if nx < columns
                        && nz < rows
                        && floors[(nx * rows + nz) as usize] != 0
                        && chance >= 5
                    {
                        *link = first[(nx * rows + nz) as usize]
                            + (chance % 2) * (floors[(nx * rows + nz) as usize] - 1);
                    }
                    if chance == 0 {
                        *link = count + 3;
                    }
                }
                let mut packed = vec![0u8; link_bytes];
                for (side, link) in links.iter().enumerate() {
                    for bit in 0..bits {
                        if link & (1 << bit) != 0 {
                            let at = side as u32 * bits + bit;
                            packed[(at / 8) as usize] |= 1 << (at % 8);
                        }
                    }
                }
                f.extend_from_slice(&packed);
                u16(&mut f, next());
                if version >= 10 {
                    u16(&mut f, next());
                }
                let plane = if next() % 4 == 0 { next() } else { 126 };
                u16(&mut f, plane);
                if version >= 12 {
                    u32(&mut f, c);
                } else {
                    u16(&mut f, c);
                    f.push(0);
                }
                u16(&mut f, storey * 30000 + next() % 20000);
            }
        }
        if fault == 6 {
            let keep = next() % (f.len() as u32 + 1);
            f.truncate(keep as usize);
        }
        (f, count)
    };

    // A cross table for a level of that many vertices, bare.
    let make_cross = |vertices: u32, game_vertices: u32| -> Vec<u8> {
        let fault = next() % 12;
        let mut f = Vec::new();
        let version = if fault == 1 { 7 } else { 8 + next() % 6 };
        u32(&mut f, version);
        u32(&mut f, if fault == 2 { vertices + 5 } else { vertices });
        u32(&mut f, game_vertices);
        noise(&mut f, 32);
        for _ in 0..vertices {
            u16(&mut f, next() % (game_vertices + 1));
            f32(&mut f, sane(16.0));
        }
        if fault == 3 {
            f.truncate((next() % 44) as usize);
        }
        f
    };

    // A game graph over some levels, with their cross tables after it from version
    // 9 on. With it, the levels' names.
    let make_game = |level_vertices: &[u32]| -> (Vec<u8>, Vec<&'static str>) {
        const NAMES: [&str; 4] = ["Level_A", "l02_made_up", "ZATON", "k00.marsh"];
        let shape = next() % 4; // Version 8 with the long header or the short, 9 or 10.
        let version = if shape < 2 {
            8u32
        } else if shape == 2 {
            9
        } else {
            10
        };
        let levels = level_vertices.len() as u32;
        let count = 8 + next() % 50;
        let fault = next() % 14;
        let mut edge_counts = vec![0u32; count as usize];
        let mut point_counts = vec![0u32; count as usize];
        let (mut edges, mut points) = (0u32, 0u32);
        for v in 0..count as usize {
            edge_counts[v] = next() % 5;
            point_counts[v] = next() % 3;
            edges += edge_counts[v];
            points += point_counts[v];
        }
        let mut f = Vec::new();
        if shape == 0 {
            u32(&mut f, if fault == 1 { 7 } else { version });
            u32(&mut f, levels);
            u32(&mut f, count);
            u32(&mut f, edges);
            u32(&mut f, points);
            noise(&mut f, 16);
        } else {
            f.push(if fault == 1 { 14 } else { version as u8 });
            u16(&mut f, count);
            u32(&mut f, if fault == 2 { edges + 100_000 } else { edges });
            u32(&mut f, points);
            noise(&mut f, 16);
            f.push(levels as u8);
        }
        let mut ids: Vec<u32> = Vec::new();
        for l in 0..levels as usize {
            // Now and then two levels have one id, and the later one stays.
            let same = next() % 9 == 0;
            let id = if same && l > 0 {
                ids[l - 1]
            } else {
                3 + l as u32 * 2
            };
            ids.push(id);
            f.extend_from_slice(NAMES[l].as_bytes());
            f.push(0);
            for _ in 0..3 {
                f32(&mut f, sane(2.0));
            }
            f.push(id as u8);
            f.extend_from_slice(format!("section_{}", NAMES[l]).as_bytes());
            f.push(0);
            noise(&mut f, 16);
        }
        let (mut edge_at, mut point_at) = (0u32, 0u32);
        for v in 0..count as usize {
            for _ in 0..6 {
                f32(&mut f, sane(4.0));
            }
            let level = next() % (levels + 1);
            let node = next() % 60;
            u32(
                &mut f,
                (if level < levels {
                    ids[level as usize]
                } else {
                    200
                }) | (node << 8),
            );
            noise(&mut f, 4);
            let odd = next() % 25;
            u32(
                &mut f,
                if odd == 0 {
                    5
                } else if odd == 1 {
                    4_000_000_000
                } else {
                    count * 42 + edge_at * 6
                },
            );
            u32(
                &mut f,
                if odd == 2 {
                    7
                } else if odd == 3 {
                    4_000_000_000
                } else {
                    count * 42 + edges * 6 + point_at * 20
                },
            );
            f.push(edge_counts[v] as u8);
            f.push(point_counts[v] as u8);
            edge_at += edge_counts[v];
            point_at += point_counts[v];
        }
        for _ in 0..edges {
            let to = next() % count;
            u16(&mut f, if next() % 30 == 0 { count + to } else { to });
            // Lengths are in eighths, so that ways of one length are common.
            f32(&mut f, (1 + next() % 40) as f32 / 8.0);
        }
        for _ in 0..points {
            for _ in 0..3 {
                f32(&mut f, sane(4.0));
            }
            u32(&mut f, next() % 500);
            f32(&mut f, sane(16.0));
        }
        if version >= 9 {
            for (l, &vertices) in level_vertices.iter().enumerate().take(levels as usize) {
                let table = make_cross(vertices, count);
                u32(
                    &mut f,
                    table.len() as u32
                        + if fault == 3 && l + 1 == levels as usize {
                            5000
                        } else {
                            4
                        },
                );
                f.extend_from_slice(&table);
            }
        }
        if fault == 4 {
            let keep = next() % (f.len() as u32 + 1);
            f.truncate(keep as usize);
        }
        (f, NAMES[..levels as usize].to_vec())
    };

    let mut out = Vec::new();
    // The level graphs on their own, and their cross tables bare and in chunks.
    let levels = 1 + next() % 4;
    let mut level_files: Vec<Vec<u8>> = Vec::new();
    let mut level_vertices: Vec<u32> = Vec::new();
    for _ in 0..levels {
        let (file, vertices) = make_level();
        match LevelGraph::read(&file) {
            Ok(graph) => dump_level_graph(&graph, &mut out),
            Err(error) => out.extend_from_slice(format!("not a level graph: {error}\n").as_bytes()),
        }
        level_files.push(file);
        level_vertices.push(vertices);
    }
    let mut cross_files: Vec<Vec<u8>> = Vec::new();
    for &vertices in level_vertices.iter().take(levels as usize) {
        let bare = make_cross(vertices, 20);
        let mut chunked = Vec::new();
        let shape = next() % 8;
        if shape != 0 {
            chunk(
                &mut chunked,
                0,
                &bare[..bare.len().min(if shape == 1 { 40 } else { 44 })],
            );
        }
        if shape != 2 {
            chunk(
                &mut chunked,
                1,
                if bare.len() > 44 { &bare[44..] } else { &[] },
            );
        }
        for (file, in_chunks) in [(&bare, false), (&chunked, true)] {
            match CrossTable::read(file, in_chunks) {
                Ok(table) => {
                    out.extend_from_slice(format!("cross {}\n", cross_line(&table)).as_bytes())
                }
                Err(error) => {
                    out.extend_from_slice(format!("not a cross table: {error}\n").as_bytes())
                }
            }
        }
        cross_files.push(chunked);
    }
    let (game_file, level_names) = make_game(&level_vertices);
    match GameGraph::read(&game_file) {
        Ok(graph) => dump_game_graph(&graph, &mut out),
        Err(error) => out.extend_from_slice(format!("not a game graph: {error}\n").as_bytes()),
    }

    // The same as a converted game's folder: the game graph in all.spawn's chunk 4,
    // in game.graph or in ai/game.graph (or a broken one before a good one, or
    // none), and the levels' files, some of them missing.
    let root = scratch_folder(&format!("aigraph-{seed}"));
    const PLACES: [u32; 8] = [0, 0, 1, 1, 2, 3, 4, 5];
    let place = PLACES[(next() % 8) as usize];
    if place == 0 || place == 4 {
        let mut spawn = Vec::new();
        chunk(&mut spawn, 0, b"header");
        chunk(
            &mut spawn,
            4,
            if place == 4 {
                b"not a graph at all, but long enough to be read as one"
            } else {
                &game_file
            },
        );
        write_made_up(&root.join("spawns").join("all.spawn"), &spawn);
    }
    if place == 1 || place == 4 {
        let junk = place == 4 && next() % 2 == 0;
        write_made_up(
            &root.join("game.graph"),
            if junk { b"junk" } else { &game_file },
        );
    }
    if place == 2 || place == 4 {
        write_made_up(&root.join("ai").join("game.graph"), &game_file);
    }
    if place == 5 {
        let mut spawn = Vec::new();
        chunk(&mut spawn, 0, b"header");
        write_made_up(&root.join("spawns").join("all.spawn"), &spawn);
    }
    for l in 0..levels as usize {
        let folder = root
            .join("levels")
            .join(level_names[l].to_ascii_lowercase());
        let there = next() % 8;
        if there != 0 {
            write_made_up(&folder.join("level.ai"), &level_files[l]);
        }
        if there != 1 {
            write_made_up(&folder.join("level.gct"), &cross_files[l]);
        }
        if there < 2 {
            write_made_up(&folder.join("level.spawn"), b"x");
        }
    }
    let slash = if next() % 2 == 0 { "/" } else { "" };
    out.extend_from_slice(&dump_ai_graphs(&format!("{}{slash}", path_to_utf8(&root))));
    let _ = std::fs::remove_dir_all(&root);
    out
}

// ---- Walking on a level (`game::level_walker`) ----

/// Ten walks on a level graph: from a vertex to one some links away (or
/// anywhere), by the way found and its corners, step by step at a made-up
/// speed.
fn dump_walk_on(graph: &LevelGraph, next: &dyn Fn() -> u32, out: &mut Vec<u8>) {
    let count = graph.vertex_count();
    out.extend_from_slice(format!("vertices {count}\n").as_bytes());
    if count == 0 {
        return;
    }
    // A little off a cell's centre.
    let offset = || ((next() % 9) as i32 - 4) as f32 * graph.cell_size() / 16.0;
    for _ in 0..10 {
        let from = next() % count;
        let mut at = graph.position(from);
        at[0] += offset();
        at[2] += offset();
        let heading = (next() % 64) as f32 / 10.0 - 3.2;
        let mut walker = LevelWalker::default();
        walker.place(graph, &at, heading);
        let mut to = from;
        if next().is_multiple_of(5) {
            to = next() % count;
        } else {
            let steps = 1 + next() % 120;
            for _ in 0..steps {
                let link = graph.vertices()[to as usize].links[(next() % 4) as usize];
                if graph.valid_vertex_id(link) {
                    to = link;
                }
            }
        }
        let mut target = graph.position(to);
        target[0] += offset();
        target[2] += offset();
        let given = next().is_multiple_of(2);
        let straight = LevelWalker::straight(graph, walker.vertex(), walker.position(), &target);
        let found = walker.go_to(
            graph,
            if given { to } else { INVALID_VERTEX },
            &target,
            20000,
        );
        out.extend_from_slice(
            format!(
                "walk from {from} ({}) to {to}{}{}{}\n",
                walker.vertex(),
                if straight { " straight" } else { " round" },
                if found { " found " } else { " none " },
                walker.corners_left()
            )
            .as_bytes(),
        );
        let speed = (1 + next() % 40) as f32 / 8.0;
        let turn = (1 + next() % 32) as f32 / 4.0;
        for _ in 0..40 {
            if !walker.moving() {
                break;
            }
            let seconds = (1 + next() % 20) as f32 / 20.0;
            walker.update(graph, seconds, speed, turn);
            let p = walker.position();
            out.extend_from_slice(
                format!(
                    " {} {} {} {} {} {}\n",
                    num(p[0]),
                    num(p[1]),
                    num(p[2]),
                    num(walker.heading()),
                    walker.vertex(),
                    walker.corners_left()
                )
                .as_bytes(),
            );
        }
        if next().is_multiple_of(4) {
            walker.stop();
            walker.update(graph, 0.5, speed, turn);
            let p = walker.position();
            out.extend_from_slice(
                format!(
                    " stopped {} {} {} {} {}{}",
                    num(p[0]),
                    num(p[1]),
                    num(p[2]),
                    num(walker.heading()),
                    walker.vertex(),
                    if walker.moving() {
                        " moving\n"
                    } else {
                        " still\n"
                    }
                )
                .as_bytes(),
            );
        }
    }
}

fn dump_walk(path: &str) -> Vec<u8> {
    let graph = match LevelGraph::read(&std::fs::read(path).unwrap_or_default()) {
        Ok(graph) => graph,
        Err(error) => return format!("not a level graph: {error}\n").into_bytes(),
    };
    let state = Cell::new(777u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let mut out = Vec::new();
    dump_walk_on(&graph, &next, &mut out);
    out
}

fn dump_walk_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    // A level graph (version 10) of a grid of cells: some of them holes, some links
    // missing, the ground at several heights with a step too high here and there.
    let width = 4 + next() % 7;
    let depth = 4 + next() % 7;
    let cell = 0.7f32;
    let mut index = vec![-1i32; (width * depth) as usize];
    let mut count = 0u32;
    for i in &mut index {
        if next() % 6 != 0 {
            *i = count as i32;
            count += 1;
        }
    }
    let mut file = Vec::new();
    add_u32(&mut file, 10);
    add_u32(&mut file, count);
    add_f32(&mut file, cell);
    add_f32(&mut file, 4.0);
    for v in [
        0.0,
        0.0,
        0.0,
        (width - 1) as f32 * cell,
        4.0,
        (depth - 1) as f32 * cell,
    ] {
        add_f32(&mut file, v);
    }
    file.extend_from_slice(&[0; 16]);
    const NONE: u32 = 0x7F_FFFF;
    for x in 0..width {
        for z in 0..depth {
            if index[(x * depth + z) as usize] < 0 {
                continue;
            }
            let mut links = [NONE; 4];
            for (slot, (dx, dz)) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)]
                .into_iter()
                .enumerate()
            {
                let (lx, lz) = (x as i32 + dx, z as i32 + dz);
                if lx < 0 || lz < 0 || lx >= width as i32 || lz >= depth as i32 {
                    continue;
                }
                let there = index[lx as usize * depth as usize + lz as usize];
                if there >= 0 && next() % 10 != 0 {
                    links[slot] = there as u32;
                }
            }
            // Four 23-bit links packed into 12 bytes.
            let mut packed = [0u8; 12];
            for (l, link) in links.iter().enumerate() {
                for bit in 0..23 {
                    if link & (1 << bit) != 0 {
                        let at = l * 23 + bit;
                        packed[at / 8] |= 1 << (at % 8);
                    }
                }
            }
            file.extend_from_slice(&packed);
            file.extend_from_slice(&[0; 4]); // The covers.
            file.extend_from_slice(&[126, 0]); // The plane's normal, straight up.
            let xz = x * depth + z;
            file.extend_from_slice(&[xz as u8, (xz >> 8) as u8, 0]);
            let level = next() % 8;
            let y = if level < 5 {
                level * 2000
            } else if level == 5 {
                30000
            } else {
                0
            };
            file.extend_from_slice(&(y as u16).to_le_bytes());
        }
    }
    let graph = match LevelGraph::read(&file) {
        Ok(graph) => graph,
        Err(error) => return format!("not a level graph: {error}\n").into_bytes(),
    };
    let mut out = Vec::new();
    dump_walk_on(&graph, &next, &mut out);
    out
}

// ---- Anomalies (`game::anomaly`) ----

/// A number with two decimals as a config writes it.
fn fixed2(hundredths: u32) -> String {
    format!("{}.{:02}", hundredths / 100, hundredths % 100)
}

fn num3(v: &[f32; 3]) -> String {
    format!("{} {} {}", num(v[0]), num(v[1]), num(v[2]))
}

/// A time in ms. One too long to mean anything (above a thousand million:
/// eleven days) prints as "huge": a config's whole number that fits no 32 bits
/// is one thing in the C++ built for Windows and another built for Linux
/// (docs/RUST_REWRITE.md, "Where C++ left it open"), and Clear Sky's minefield
/// has one (accamulate_time 10000000000).
fn ms(value: i64) -> String {
    if value > 1_000_000_000 {
        "huge".to_string()
    } else {
        value.to_string()
    }
}

fn dump_zone_settings(s: &ZoneSettings, out: &mut Vec<u8>) {
    fn text(out: &mut Vec<u8>, label: &str, value: &str) {
        if value.is_empty() {
            return;
        }
        out.extend_from_slice(format!(" {label}=").as_bytes());
        escape(value, out);
    }
    out.extend_from_slice(
        format!(
            " settings kind {} hit {} disable {} {} {} scale {} radius {} ignore {}{}{} states {} {} {} {} once {}\n",
            s.kind as i32,
            s.hit_type as i32,
            ms(i64::from(s.disable_hit_time)),
            ms(i64::from(s.disable_hit_time_small)),
            ms(i64::from(s.disable_idle_time)),
            num(s.hit_impulse_scale),
            num(s.effective_radius),
            s.ignore_non_alive as i32,
            s.ignore_small as i32,
            s.ignore_artefacts as i32,
            ms(i64::from(s.state_time[0])),
            ms(i64::from(s.state_time[1])),
            ms(i64::from(s.state_time[2])),
            ms(i64::from(s.state_time[3])),
            s.blowout_once as i32
        )
        .as_bytes(),
    );
    out.extend_from_slice(b" names");
    text(out, "section", &s.section);
    text(out, "idle", &s.idle_sound);
    text(out, "accum", &s.accum_sound);
    text(out, "awake", &s.awake_sound);
    text(out, "blowout", &s.blowout_sound);
    text(out, "hit", &s.hit_sound);
    text(out, "entrance", &s.entrance_sound);
    text(out, "pidle", &s.idle_particles);
    text(out, "pblowout", &s.blowout_particles);
    text(out, "paccum", &s.accum_particles);
    text(out, "pawake", &s.awake_particles);
    text(out, "pentrance_s", &s.entrance_particles_small);
    text(out, "pentrance_b", &s.entrance_particles_big);
    text(out, "phit_s", &s.hit_particles_small);
    text(out, "phit_b", &s.hit_particles_big);
    text(out, "pobject_s", &s.idle_object_particles_small);
    text(out, "pobject_b", &s.idle_object_particles_big);
    text(out, "pbolt", &s.bolt_entrance_particles);
    text(out, "pp", &s.postprocess);
    text(out, "ppe", &s.postprocess_file);
    text(out, "lanim", &s.idle_light_animation);
    text(out, "partefact", &s.artefact_spawn_particles);
    text(out, "born", &s.artefact_born_sound);
    text(out, "ptele_s", &s.tele_particles_small);
    text(out, "ptele_b", &s.tele_particles_big);
    text(out, "ptearing", &s.tearing_particles);
    text(out, "ptorn", &s.torn_particles);
    text(out, "tearing", &s.tearing_sound);
    text(out, "pdisabled", &s.disabled_particles);
    text(out, "penabling", &s.enabling_particles);
    text(out, "disabled", &s.disabled_sound);
    out.push(b'\n');
    out.extend_from_slice(
        format!(
            " blowout {} {} {} {} dontstop {} pp {} {} wind {} {} {} {} {}\n",
            ms(i64::from(s.blowout_particles_time)),
            ms(i64::from(s.blowout_light_time)),
            ms(i64::from(s.blowout_sound_time)),
            ms(i64::from(s.blowout_explosion_time)),
            s.idle_object_particles_dont_stop as i32,
            num(s.postprocess_radius_min),
            num(s.postprocess_radius_max),
            s.blowout_wind as i32,
            ms(i64::from(s.wind_time_start)),
            ms(i64::from(s.wind_time_peak)),
            ms(i64::from(s.wind_time_end)),
            num(s.wind_power)
        )
        .as_bytes(),
    );
    out.extend_from_slice(
        format!(
            " light {} {} {} {} {} idle {} {} {} {} {}{}\n",
            s.blowout_light as i32,
            num3(&s.light_color),
            num(s.light_range),
            num(s.light_time),
            num(s.light_height),
            s.idle_light as i32,
            num(s.idle_light_range),
            num(s.idle_light_range_delta),
            num(s.idle_light_height),
            s.idle_light_shadow as i32,
            s.idle_light_volumetric as i32
        )
        .as_bytes(),
    );
    out.extend_from_slice(
        format!(
            " artefacts {} {} {} {}",
            s.spawn_artefacts as i32,
            num(s.artefact_spawn_probability),
            num(s.throw_out_power),
            num(s.artefact_spawn_height)
        )
        .as_bytes(),
    );
    for (name, probability) in &s.artefacts {
        out.push(b' ');
        escape(name, out);
        out.extend_from_slice(format!("={}", num(*probability)).as_bytes());
    }
    out.push(b'\n');
    out.extend_from_slice(
        format!(
            " power {} {} {} {} gravi {} {} {} {} {} {} {} {} {} visual {} {} {} {}\n",
            s.secondary_hit as i32,
            num(s.secondary_hit_power),
            num(s.max_start_power),
            num(s.attenuation),
            num(s.throw_in_impulse),
            num(s.throw_in_impulse_alive),
            num(s.throw_in_atten),
            num(s.blowout_radius_percent),
            num(s.tele_height),
            ms(i64::from(s.time_to_tele)),
            ms(i64::from(s.tele_pause)),
            num(s.throw_out_impulse),
            num(s.actor_blowout_radius_percent),
            num(s.min_speed_to_react),
            ms(i64::from(s.attack_animation_start)),
            ms(i64::from(s.attack_animation_end)),
            num(s.max_velocity_in_zone)
        )
        .as_bytes(),
    );
}

fn dump_zone_frame(f: &ZoneFrame, out: &mut Vec<u8>) {
    for h in &f.hits {
        out.extend_from_slice(
            format!(
                " hit {} {} {} {} {} ",
                h.id,
                h.hit.kind as i32,
                num(h.hit.power),
                num(h.hit.impulse),
                num3(&h.hit.direction)
            )
            .as_bytes(),
        );
        escape(&h.hit.bone, out);
    }
    for p in &f.pulls {
        out.extend_from_slice(
            format!(
                " pull {} {} {} {}",
                p.id,
                num3(&p.direction),
                num(p.velocity),
                num(p.impulse)
            )
            .as_bytes(),
        );
    }
    for l in &f.lifts {
        out.extend_from_slice(
            format!(
                " lift {} {} {} {} {} {} {}",
                l.kind as i32,
                l.id,
                num3(&l.target),
                num(l.strength),
                l.time,
                num3(&l.direction),
                num(l.impulse)
            )
            .as_bytes(),
        );
    }
    for e in &f.effects {
        out.extend_from_slice(b" effect ");
        escape(&e.particles, out);
        out.push(b' ');
        escape(&e.sound, out);
        out.extend_from_slice(format!(" {} {}", num3(&e.position), e.object).as_bytes());
    }
    for p in &f.object_particles {
        out.extend_from_slice(format!(" particles {} ", p.id).as_bytes());
        escape(&p.particles, out);
        out.extend_from_slice(format!(" {}", p.start as i32).as_bytes());
    }
    for a in &f.artefacts {
        out.extend_from_slice(b" artefact ");
        escape(&a.section, out);
        out.extend_from_slice(
            format!(
                " {} {} {} ",
                num3(&a.position),
                num3(&a.direction),
                num(a.impulse)
            )
            .as_bytes(),
        );
        escape(&a.particles, out);
        out.push(b' ');
        escape(&a.sound, out);
    }
    for g in &f.gravity {
        out.extend_from_slice(format!(" gravity {} {}", g.id, g.on as i32).as_bytes());
    }
    for l in &f.speed_limits {
        out.extend_from_slice(format!(" limit {} {}", l.id, num(l.speed)).as_bytes());
    }
    for id in &f.entered {
        out.extend_from_slice(format!(" in {id}").as_bytes());
    }
    for id in &f.left {
        out.extend_from_slice(format!(" out {id}").as_bytes());
    }
    if !f.animation.is_empty() {
        out.extend_from_slice(b" animation ");
        escape(&f.animation, out);
    }
    if f.idle_changed {
        out.extend_from_slice(b" idle");
    }
    if f.wind != -1.0 {
        out.extend_from_slice(format!(" wind {}", num(f.wind)).as_bytes());
    }
    if f.wind_stopped {
        out.extend_from_slice(b" calm");
    }
    if f.blowout_light_started {
        out.extend_from_slice(b" flash");
    }
    if f.state_changed {
        out.extend_from_slice(b" switched");
    }
}

/// Every zone of a config: its settings, then the zone set up from a made-up
/// spawn and run for some frames with made-up objects moving in and out of it,
/// and what the front end asks of it.
fn dump_zones_of(system: &Ini, next: &dyn Fn() -> u32, made_up: bool, out: &mut Vec<u8>) {
    const STEPS: [f32; 10] = [0.016, 0.016, 0.033, 0.033, 0.05, 0.1, 0.25, 0.7, 0.0, -1.0];
    for section in system.sections() {
        let Some(class) = system.read_string(&section.name, "class") else {
            continue;
        };
        let Some((kind, entity)) = zone_kind_of(class) else {
            if made_up {
                out.extend_from_slice(b"other ");
                escape(&section.name, out);
                out.push(b'\n');
            }
            continue;
        };
        out.extend_from_slice(b"zone ");
        escape(&section.name, out);
        out.extend_from_slice(
            format!(" kind {} entity {}\n", kind as i32, entity as i32).as_bytes(),
        );
        let mut settings = ZoneSettings::default();
        let loaded = settings.load(system, &section.name, kind);
        out.extend_from_slice(format!(" loaded {}\n", loaded as i32).as_bytes());
        dump_zone_settings(&settings, out);

        // The spawn: a sphere mostly, now and then more shapes or boxes.
        let mut spawn = ZoneSpawnState::default();
        let mut shape_count = 1;
        if next().is_multiple_of(6) {
            shape_count = 2 + next() % 2;
        }
        if made_up && next().is_multiple_of(25) {
            shape_count = 0;
        }
        for i in 0..shape_count {
            let mut shape = SpawnShape::default();
            let form = next() % 4;
            let mut size = (1 + next() % 12) as f32 * 0.5;
            if made_up && next().is_multiple_of(12) {
                size = 0.0;
            }
            let mut offset = [0.0f32; 3];
            if i > 0 || next().is_multiple_of(4) {
                for v in &mut offset {
                    *v = ((next() % 9) as i32 - 4) as f32 * 0.5;
                }
            }
            if form != 0 {
                shape.kind = SpawnShapeType::Sphere;
                shape.sphere = [offset[0], offset[1], offset[2], size];
            } else {
                shape.kind = SpawnShapeType::Box;
                let height = (1 + next() % 6) as f32 * 0.5;
                let depth = (1 + next() % 12) as f32 * 0.5;
                let shear = if next().is_multiple_of(3) {
                    (next() % 5) as f32 * 0.25
                } else {
                    0.0
                };
                shape.box_matrix = [
                    size * 2.0,
                    0.0,
                    shear,
                    0.0,
                    height,
                    0.0,
                    -shear,
                    0.0,
                    depth,
                    offset[0],
                    offset[1],
                    offset[2],
                ];
            }
            spawn.shapes.push(shape);
        }
        spawn.max_power = (next() % 300) as f32 * 0.01;
        if next().is_multiple_of(5) {
            spawn.enabled_time = 1 + next() % 3;
            spawn.disabled_time = 1 + next() % 3;
            spawn.start_time_shift = next() % 4;
        }
        spawn.startup_animation = "idle".to_string();
        spawn.attack_animation = "attack".to_string();
        let mut position = [0.0f32; 3];
        let mut angles = [0.0f32; 3];
        for v in &mut position {
            *v = ((next() % 2001) as i32 - 1000) as f32 * 0.1;
        }
        if next().is_multiple_of(3) {
            for v in &mut angles {
                *v = ((next() % 629) as i32 - 314) as f32 * 0.01;
            }
        }

        let mut zone = Zone::default();
        let ok = zone.setup(system, &section.name, kind, &spawn, &position, &angles);
        out.extend_from_slice(
            format!(
                " setup {} shapes {} radius {} power {} centre {} at {}\n",
                ok as i32,
                zone.shapes().len(),
                num(zone.radius()),
                num(zone.max_power()),
                num3(&zone.centre()),
                num3(&zone.position())
            )
            .as_bytes(),
        );
        if !ok {
            continue;
        }

        let mut objects = vec![ZoneObject::default(); (1 + next() % 4) as usize];
        for (i, o) in objects.iter_mut().enumerate() {
            o.id = i as u32 + 1;
            let bits = next();
            if i == 0 && !bits.is_multiple_of(4) {
                o.actor = true;
                o.creature = true;
                o.alive = true;
                o.radius = 0.9;
                o.mass = 80.0;
            } else {
                o.creature = bits & 1 != 0;
                o.alive = o.creature && bits & 2 != 0;
                o.artefact = !o.creature && bits & 4 != 0;
                o.bolt = !o.creature && !o.artefact && bits & 8 != 0;
                o.physics = bits & 48 != 0;
                o.radius = (20 + next() % 100) as f32 * 0.01;
                o.mass = (1 + next() % 120) as f32;
            }
        }
        let reach = zone.radius() + 1.0;
        let mut camera = position;
        let mut frame = ZoneFrame::default();
        for step in 0..90 {
            let dt = STEPS[(next() % 10) as usize];
            let mut nearby: Vec<ZoneObject> = Vec::new();
            for o in &mut objects {
                if step == 0 || next().is_multiple_of(4) {
                    let mut offset = [0.0f32; 3];
                    for v in &mut offset {
                        *v = ((next() % 3001) as i32 - 1500) as f32 * 0.001 * reach;
                    }
                    offset[1] *= 0.3;
                    for k in 0..3 {
                        o.position[k] = position[k] + offset[k];
                        o.centre[k] = o.position[k];
                    }
                    o.centre[1] += o.radius;
                    o.speed = (next() % 500) as f32 * 0.01;
                }
                if o.alive && !o.actor && next().is_multiple_of(40) {
                    o.alive = false;
                }
                if !next().is_multiple_of(8) {
                    nearby.push(*o);
                }
            }
            if step == 0 || next().is_multiple_of(8) {
                for k in 0..3 {
                    camera[k] =
                        position[k] + ((next() % 3001) as i32 - 1500) as f32 * 0.004 * reach;
                }
            }
            zone.update(dt, &nearby, &camera, &mut frame);
            out.extend_from_slice(
                format!(" f{} s{} {}", step, zone.state() as i32, num(zone.time())).as_bytes(),
            );
            dump_zone_frame(&frame, out);
            out.push(b'\n');

            let probe = next() % 8;
            if probe == 0 {
                let mut point = [0.0f32; 3];
                for v in &mut point {
                    *v = ((next() % 201) as i32 - 100) as f32 * 0.1;
                }
                let mut shot = ZoneFrame::default();
                zone.bullet_hit(&point, &mut shot);
                out.extend_from_slice(b"  bullet");
                dump_zone_frame(&shot, out);
                out.push(b'\n');
            } else if probe == 1 {
                match zone.blowout_light() {
                    Some((color, range)) => out.extend_from_slice(
                        format!("  flash 1 {} {}\n", num3(&color), num(range)).as_bytes(),
                    ),
                    None => out.extend_from_slice(b"  flash 0\n"),
                }
            } else if probe == 2 {
                match zone.idle_light() {
                    Some((range, height)) => out.extend_from_slice(
                        format!("  light 1 {} {}\n", num(range), num(height)).as_bytes(),
                    ),
                    None => out.extend_from_slice(b"  light 0\n"),
                }
            } else if probe == 3 {
                let protection = (next() % 50) as f32 * 0.01;
                out.extend_from_slice(
                    format!(
                        "  effector {}\n",
                        num(zone.effector_factor(&camera, protection))
                    )
                    .as_bytes(),
                );
            } else if probe == 4 {
                let distance = (next() % 1000) as f32 * 0.01;
                let (to, size) = zone.distance_to(&camera);
                out.extend_from_slice(
                    format!(
                        "  power {} {} to {} {} touch {}{} centre {}\n",
                        num(zone.power(distance, zone.radius())),
                        num(zone.relative_power(distance, size)),
                        num(to),
                        num(size),
                        zone.contact(&objects[0].centre, objects[0].radius) as i32,
                        zone.contact(&camera, 0.0) as i32,
                        num3(&zone.centre())
                    )
                    .as_bytes(),
                );
            } else if probe == 5 && kind == ZoneKind::Campfire {
                let mut turned = ZoneFrame::default();
                if zone.is_on() {
                    zone.turn_off(&mut turned);
                } else {
                    zone.turn_on(&mut turned);
                }
                out.extend_from_slice(
                    format!("  turned {} {}", zone.is_on() as i32, zone.enabled() as i32)
                        .as_bytes(),
                );
                dump_zone_frame(&turned, out);
                out.push(b'\n');
            } else if probe == 6 && kind == ZoneKind::Campfire {
                out.extend_from_slice(format!("  fade {}\n", num(zone.campfire_fade())).as_bytes());
            }
        }
    }
}

fn dump_zones(folder: &str) -> Vec<u8> {
    let system = Ini::load_file(&format!("{}/system.ltx", config_folder_of(folder)));
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    seed_game_random(12345);
    let mut out = Vec::new();
    dump_zones_of(&system, &next, false, &mut out);
    out
}

/// Made-up zones: sections of every class with most of a zone's lines, their
/// values mostly of the line's kind (a time, a number, a switch, a name), now
/// and then of any shape or missing.
fn dump_zone_seed(seed_text: &str) -> Vec<u8> {
    let seed = seed_text.parse::<u32>().unwrap_or(0);
    let state = Cell::new(seed);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    const LINES: [(&str, char); 85] = [
        ("disable_time", 'd'),
        ("disable_time_small", 'd'),
        ("disable_idle_time", 'd'),
        ("hit_impulse_scale", 'f'),
        ("effective_radius", 'f'),
        ("hit_type", 'h'),
        ("ignore_nonalive", 'r'),
        ("ignore_small", 'r'),
        ("ignore_artefacts", 'b'),
        ("awaking_time", 't'),
        ("blowout_time", 't'),
        ("accamulate_time", 't'),
        ("idle_sound", 's'),
        ("accum_sound", 's'),
        ("awake_sound", 's'),
        ("blowout_sound", 's'),
        ("hit_sound", 's'),
        ("entrance_sound", 's'),
        ("idle_particles", 's'),
        ("blowout_particles", 's'),
        ("blowout_once", 'r'),
        ("accum_particles", 's'),
        ("awake_particles", 's'),
        ("entrance_small_particles", 's'),
        ("entrance_big_particles", 's'),
        ("hit_small_particles", 's'),
        ("hit_big_particles", 's'),
        ("idle_small_particles", 's'),
        ("idle_big_particles", 's'),
        ("idle_particles_dont_stop", 'b'),
        ("bolt_entrance_particles", 's'),
        ("postprocess", 'e'),
        ("blowout_particles_time", 't'),
        ("blowout_light_time", 't'),
        ("blowout_sound_time", 't'),
        ("blowout_explosion_time", 't'),
        ("blowout_wind", 'b'),
        ("blowout_wind_time_start", '1'),
        ("blowout_wind_time_peak", '2'),
        ("blowout_wind_time_end", '3'),
        ("blowout_wind_power", 'p'),
        ("blowout_light", 'b'),
        ("light_color", 'c'),
        ("light_range", 'f'),
        ("light_time", 'f'),
        ("light_height", 'f'),
        ("idle_light", 'b'),
        ("idle_light_range", 'f'),
        ("idle_light_range_delta", 'p'),
        ("idle_light_anim", 's'),
        ("idle_light_height", 'f'),
        ("idle_light_volumetric", 'b'),
        ("idle_light_shadow", 'b'),
        ("spawn_blowout_artefacts", 'b'),
        ("artefact_spawn_probability", 'p'),
        ("artefact_spawn_particles", 's'),
        ("artefact_born_sound", 's'),
        ("throw_out_power", 'f'),
        ("artefact_spawn_height", 'f'),
        ("artefacts", 'a'),
        ("use_secondary_hit", 'b'),
        ("secondary_hit_power", 'p'),
        ("max_start_power", 'f'),
        ("attenuation", 'p'),
        ("throw_in_impulse", 'F'),
        ("throw_in_impulse_alive", 'F'),
        ("throw_in_atten", 'f'),
        ("blowout_radius_percent", 'p'),
        ("tele_height", 'f'),
        ("time_to_tele", 't'),
        ("tele_pause", 't'),
        ("tele_particles_small", 's'),
        ("tele_particles_big", 's'),
        ("tearing_particles", 's'),
        ("torn_particles", 's'),
        ("body_tearing_sound", 's'),
        ("throw_out_impulse", 'F'),
        ("actor_blowout_radius_percent", 'p'),
        ("min_speed_to_react", 'f'),
        ("attack_animation_start", 't'),
        ("attack_animation_end", 't'),
        ("max_velocity_in_zone", 'f'),
        ("disabled_particles", 's'),
        ("enabling_particles", 's'),
        ("disabled_sound", 's'),
    ];
    const CLASSES: [&str; 16] = [
        "Z_ZONE",
        "Z_MBALD",
        "ZS_MBALD",
        "Z_MINCER",
        "ZS_GALAN",
        "Z_RADIO",
        "ZS_RADIO",
        "Z_BFUZZ",
        "Z_RUSTYH",
        "Z_AMEBA",
        "ZS_AMEBA",
        "Z_TORRID",
        "Z_NOGRAV",
        "Z_CFIRE",
        " zs_mbald ",
        "O_PHYSIC",
    ];
    const HITS: [&str; 12] = [
        "burn",
        "shock",
        "strike",
        "wound",
        "radiation",
        "telepatic",
        "chemical_burn",
        "explosion",
        "fire_wound",
        "light_burn",
        "physic_strike",
        "nonsense",
    ];
    let mut text = String::new();
    let effectors = next() % 3;
    for i in 0..effectors {
        text += &format!("[pp{i}]\n");
        if next() % 3 != 0 {
            text += &format!("pp_eff_name = eff{i}.ppe\n");
        } else if next() % 2 == 0 {
            text += &format!("ppe_file = old{i}.ppe\n");
        }
        text += &format!("radius_min = {}\n", fixed2(next() % 100));
        text += &format!("radius_max = {}\n", fixed2(50 + next() % 300));
    }
    let zones = 2 + next() % 5;
    for i in 0..zones {
        text += &format!("[z{i}]");
        if i > 0 && next() % 4 == 0 {
            text += &format!(":z{}", next() % i);
        }
        text += "\n";
        text += &format!("class = {}\n", CLASSES[(next() % 16) as usize]);
        for (name, kind) in LINES {
            let how = next() % 12;
            if how == 0 {
                continue;
            }
            text += name;
            if how == 1 {
                text += "\n";
                continue;
            }
            text += " = ";
            if how == 2 {
                // Not the whole numbers that fit no 32 bits: the C++ leaves those to the
                // platform (docs/RUST_REWRITE.md, "Where C++ left it open").
                let mut v = (next() % MADE_UP_VALUES.len() as u32) as usize;
                if v == 16 || v == 17 {
                    v = 5;
                }
                text += MADE_UP_VALUES[v];
                text += "\n";
                continue;
            }
            let n = next();
            match kind {
                't' => text += &(n % 2000).to_string(),
                'd' => {
                    text += &if n % 4 == 0 {
                        "-1".to_string()
                    } else {
                        (n % 3000).to_string()
                    }
                }
                'f' => text += &fixed2(n % 400),
                'F' => text += &(n % 3000).to_string(),
                'p' => text += &fixed2(n % 101),
                'b' => text += if n % 2 == 0 { "on" } else { "off" },
                'r' => text += if n % 8 == 0 { "true" } else { "false" },
                's' => {
                    text += &if n % 7 == 0 {
                        format!("\"q{}\"", n % 3)
                    } else {
                        format!("fx\\{}", n % 3)
                    }
                }
                'h' => text += HITS[(n % 12) as usize],
                'e' => text += &format!("pp{}", n % 3),
                '1' => text += &(n % 300).to_string(),
                '2' => text += &(300 + n % 300).to_string(),
                '3' => text += &(700 + n % 1500).to_string(),
                'c' => {
                    text += &format!(
                        "{},{}, {}",
                        fixed2(n % 100),
                        fixed2((n >> 8) % 100),
                        fixed2((n >> 16) % 100)
                    )
                }
                'a' => {
                    let count = 1 + n % 3;
                    for j in 0..count {
                        text += &format!(
                            "{}{}, {}",
                            if j != 0 { ", af_" } else { "af_" },
                            j,
                            fixed2((n >> (4 * (j + 1))) % 100)
                        );
                    }
                    if n & 0x10_0000 != 0 {
                        text += ", af_odd";
                    }
                }
                _ => {}
            }
            text += "\n";
        }
    }
    seed_game_random(seed);
    let mut out = Vec::new();
    dump_zones_of(&parse_made_up(&text), &next, true, &mut out);
    out
}

// ---- Weapons (`game::weapon`) ----

/// A running sum of floats (every not-a-number counted as one), for lists too
/// long to print.
fn mix_float(h: u32, value: f32) -> u32 {
    let bits = if value.is_nan() {
        0x7fc0_0000
    } else {
        value.to_bits()
    };
    (h ^ bits).wrapping_mul(16777619)
}

fn dump_recoil(r: &CameraRecoil) -> String {
    format!(
        "{} {} {} {} {} {} {} {} {}{}",
        num(r.dispersion),
        num(r.dispersion_inc),
        num(r.dispersion_frac),
        num(r.max_angle_vert),
        num(r.max_angle_horz),
        num(r.step_angle_horz),
        num(r.relax_speed),
        num(r.relax_speed_ai),
        r.return_mode as i32,
        r.stop_return as i32
    )
}

fn num4(v: &[f32; 4]) -> String {
    format!("{} {} {} {}", num(v[0]), num(v[1]), num(v[2]), num(v[3]))
}

fn dump_weapon_params(p: &WeaponParams, out: &mut Vec<u8>) {
    out.extend_from_slice(b" class ");
    escape(&p.class_name, out);
    out.extend_from_slice(b" hud ");
    escape(&p.hud_section, out);
    out.extend_from_slice(
        format!(
            " kinds {}{}{}\n",
            p.knife as i32, p.magazined as i32, p.shotgun as i32
        )
        .as_bytes(),
    );
    out.extend_from_slice(
        format!(
            " fire {} {} {} modes",
            num(p.one_shot_time),
            num(p.mode_shot_time),
            p.cycle_down as i32
        )
        .as_bytes(),
    );
    for mode in &p.fire_modes {
        out.extend_from_slice(format!(" {mode}").as_bytes());
    }
    out.extend_from_slice(
        format!(
            " preferred {} power {} critical {} impulse {} type {} distance {} speed {} air {} aim {} {}\n",
            p.preferred_fire_mode,
            num4(&p.hit_power),
            num4(&p.hit_power_critical),
            num(p.hit_impulse),
            p.hit_type as i32,
            num(p.fire_distance),
            num(p.bullet_speed),
            num(p.air_resistance_factor),
            p.use_aim_bullet as i32,
            num(p.time_to_aim)
        )
        .as_bytes(),
    );
    out.extend_from_slice(
        format!(
            " spread {} {} {} {} probability {} wear {} {} misfire {} {} {} {} {} {} {}\n",
            num(p.fire_dispersion_base),
            num(p.condition_dispersion_factor),
            num(p.crosshair_inertion),
            p.base_dispersioned_bullets,
            num4(&p.hit_probability),
            num(p.condition_shot_dec),
            num(p.condition_queue_shot_dec),
            p.misfire_old_formula as i32,
            num(p.misfire_probability),
            num(p.misfire_condition_k),
            num(p.misfire_start_condition),
            num(p.misfire_end_condition),
            num(p.misfire_start_probability),
            num(p.misfire_end_probability)
        )
        .as_bytes(),
    );
    out.extend_from_slice(
        format!(
            " recoil {} zoom {} pdm {} {} {} {} {}\n",
            dump_recoil(&p.recoil),
            dump_recoil(&p.zoom_recoil),
            num(p.pdm_base),
            num(p.pdm_vel),
            num(p.pdm_accel),
            num(p.pdm_crouch),
            num(p.pdm_crouch_no_acc)
        )
        .as_bytes(),
    );
    out.extend_from_slice(
        format!(
            " magazine {} tracers {} ammo",
            p.mag_size, p.has_tracers as i32
        )
        .as_bytes(),
    );
    for ammo in &p.ammo_classes {
        out.push(b' ');
        escape(ammo, out);
    }
    out.push(b'\n');
    out.extend_from_slice(
        format!(
            " knife {} {} {} {} {} {} {}\n",
            num4(&p.hit_power2),
            num(p.hit_impulse2),
            p.hit_type2 as i32,
            num(p.splash1_dist),
            num(p.splash2_dist),
            num(p.splash1_radius),
            num(p.splash2_radius)
        )
        .as_bytes(),
    );
    out.extend_from_slice(
        format!(
            " zoom {} {} {} {} status {} fov {} {} attached {}{}",
            p.zoom_enabled as i32,
            num(p.zoom_rotate_time),
            num(p.scope_zoom_factor),
            num(p.ironsight_zoom_factor),
            p.scope_status,
            num(p.zoom_fov(0)),
            num(p.zoom_fov(1)),
            p.attached_scope(0).is_some() as i32,
            p.attached_scope(1).is_some() as i32
        )
        .as_bytes(),
    );
    for scope in &p.scopes {
        out.extend_from_slice(b" scope ");
        escape(&scope.item, out);
        out.push(b' ');
        escape(&scope.texture, out);
        out.extend_from_slice(format!(" {}", num(scope.zoom_factor)).as_bytes());
    }
    out.push(b'\n');
    out.extend_from_slice(b" sounds");
    for (name, sound) in &p.sounds {
        out.push(b' ');
        escape(name, out);
        out.push(b'=');
        escape(&sound.file, out);
        out.extend_from_slice(format!(",{},{}", num(sound.volume), num(sound.delay)).as_bytes());
    }
    out.push(b'\n');
    out.extend_from_slice(b" shows ");
    escape(&p.flame_particles, out);
    out.push(b' ');
    escape(&p.smoke_particles, out);
    out.push(b' ');
    escape(&p.shell_particles, out);
    out.push(b' ');
    escape(&p.shot_particles, out);
    out.extend_from_slice(
        format!(
            " {} {} light {} {} {} {} {} {}\n",
            num3(&p.fire_point),
            num3(&p.shell_point),
            p.light_enabled as i32,
            num3(&p.light_color),
            num(p.light_range),
            num(p.light_var_color),
            num(p.light_var_range),
            num(p.light_time)
        )
        .as_bytes(),
    );
    out.extend_from_slice(b" misfires");
    for k in 0..=10 {
        out.extend_from_slice(
            format!(" {}", num(p.misfire_probability(k as f32 * 0.1))).as_bytes(),
        );
    }
    out.extend_from_slice(
        format!(
            " factor {} snd {}{}\n",
            num(p.condition_dispersion_factor(0.25)),
            p.sound("snd_shoot").is_some() as i32,
            p.sound("snd_nothing").is_some() as i32
        )
        .as_bytes(),
    );
}

fn dump_shot(s: &Shot, out: &mut Vec<u8>) {
    out.extend_from_slice(
        format!(
            " shot {} {} {} {} {} {} {} {} {} {} {}{}{}{}{} {} {} {} {} {}",
            num3(&s.origin),
            num3(&s.direction),
            num(s.speed),
            num(s.power),
            num(s.impulse),
            num(s.max_distance),
            num(s.armor_piercing),
            num(s.pierce),
            num(s.air_resistance),
            s.kind as i32,
            s.tracer as i32,
            s.ricochet as i32,
            s.explosive as i32,
            s.magnetic_beam as i32,
            s.aim_bullet as i32,
            num(s.wallmark_size),
            s.tracer_color,
            s.shot_number,
            s.who,
            s.weapon
        )
        .as_bytes(),
    );
}

/// The world's ballistics, the actor's accuracy, every cartridge and every
/// weapon of a config as read; then each weapon in hand for some frames (the
/// trigger pressed and let go, fire modes, aiming, jams cleared, the magazine
/// filled again) and some of its bullets flown and stopped by made-up surfaces.
fn dump_weapons_of(system: &Rc<Ini>, next: &dyn Fn() -> u32, made_up: bool, out: &mut Vec<u8>) {
    const STEPS: [f32; 5] = [0.016, 0.033, 0.05, 0.1, 0.25];
    const DIRECTIONS: [[f32; 3]; 6] = [
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.6, 0.0, 0.8],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 0.0],
    ];
    const SHOOT_FACTORS: [f32; 5] = [0.0, 0.1, 0.5, 1.0, 5.0];
    let mut ballistics = BallisticsConfig::default();
    ballistics.load(system, "bullet_manager");
    out.extend_from_slice(
        format!(
            "ballistics {} {} {} {} {} {} {} {} {} {}\n",
            num(ballistics.gravity),
            num(ballistics.air_resistance_k),
            num(ballistics.min_bullet_speed),
            num(ballistics.collision_energy_min),
            num(ballistics.collision_energy_max),
            num(ballistics.hit_probability_max_dist),
            num(ballistics.tracer_width),
            num(ballistics.tracer_length_max),
            num(ballistics.tracer_length_min),
            num(ballistics.time_factor)
        )
        .as_bytes(),
    );
    let mut accuracy = ActorAccuracyParams::default();
    accuracy.load(system, "actor");
    out.extend_from_slice(
        format!(
            "accuracy {} {} {} {} {} {}\n",
            num(accuracy.disp_base),
            num(accuracy.disp_aim),
            num(accuracy.disp_vel_factor),
            num(accuracy.disp_accel_factor),
            num(accuracy.disp_crouch_factor),
            num(accuracy.disp_crouch_no_accel_factor)
        )
        .as_bytes(),
    );
    let default_air = system
        .read_string("bullet_manager", "air_resistance_k")
        .map_or(1.0, |v| atof(v) as f32);
    let catalogue = Rc::new(ItemCatalogue::new(Some(system.clone())));
    for section in system.sections() {
        let name = &section.name;
        if system.line_exist(name, "k_hit")
            || system.line_exist(name, "k_disp")
            || system.line_exist(name, "buck_shot")
            || system.line_exist(name, "k_ap")
        {
            let mut c = CartridgeParams::default();
            c.load(system, name, default_air);
            out.extend_from_slice(b"cartridge ");
            escape(&c.section, out);
            out.extend_from_slice(
                format!(
                    " {} {} {} {} {} {} {} {} {} {} {} {}{}{}{}{}\n",
                    num(c.k_dist),
                    num(c.k_disp),
                    num(c.k_hit),
                    num(c.k_impulse),
                    num(c.k_ap),
                    num(c.k_air_res),
                    num(c.k_pierce),
                    c.buck_shot,
                    num(c.impair),
                    num(c.wallmark_size),
                    c.tracer_color,
                    c.tracer as i32,
                    c.ricochet as i32,
                    c.explosive as i32,
                    c.magnetic_beam as i32,
                    c.four_to_one_tracer as i32
                )
                .as_bytes(),
            );
        }
        let Some(params) = WeaponParams::get(system, name) else {
            continue;
        };
        out.extend_from_slice(b"weapon ");
        escape(name, out);
        out.push(b'\n');
        dump_weapon_params(&params, out);

        let item = Rc::new(RefCell::new(Item {
            section: name.clone(),
            ..Item::default()
        }));
        let mut ammo = if params.mag_size > 0 && params.mag_size < 200 {
            params.mag_size
        } else {
            12
        };
        if made_up && ammo > 12 {
            ammo = 12;
        }
        let magazine = ammo;
        item.borrow_mut().ammo = ammo;
        item.borrow_mut().condition = (40 + next() % 61) as f32 * 0.01;
        if !params.ammo_classes.is_empty() {
            item.borrow_mut().ammo_type = (next() % (params.ammo_classes.len() as u32 + 1)) as i32;
            if next().is_multiple_of(8) {
                item.borrow_mut().ammo_type -= 1;
            }
        }
        let mut weapon = Weapon::default();
        weapon.bind(
            Some(item.clone()),
            Some(params.clone()),
            Some(catalogue.clone()),
        );
        out.extend_from_slice(
            format!(
                " bound {} {} type {}\n",
                weapon.fire_mode(),
                num(weapon.fire_dispersion(0.01)),
                item.borrow().ammo_type
            )
            .as_bytes(),
        );
        let mut time = 0.0f32;
        let mut trigger2 = false;
        for step in 0..50 {
            let what = next() % 16;
            let mut did = String::new();
            if what == 0 || step == 0 {
                weapon.set_trigger(true);
            } else if what == 1 {
                weapon.set_trigger(false);
            } else if what == 2 {
                did = format!(" next{}", weapon.next_fire_mode() as i32);
            } else if what == 3 {
                did = format!(" prev{}", weapon.prev_fire_mode() as i32);
            } else if what == 4 {
                let zoomed = weapon.zoomed();
                weapon.set_zoomed(!zoomed);
            } else if what == 5 {
                weapon.clear_misfire();
            } else if what == 6 {
                item.borrow_mut().ammo = magazine;
            } else if what == 7 {
                trigger2 = !trigger2;
                weapon.set_trigger2(trigger2);
            }
            let mut shooter = ShooterState {
                velocity: (next() % 80) as f32 * 0.1,
                ..ShooterState::default()
            };
            shooter.angular_velocity = (next() % 30) as f32 * 0.1;
            let pose = next();
            shooter.crouch = pose & 1 != 0;
            shooter.accelerated = pose & 2 != 0;
            shooter.aiming = pose & 12 == 0;
            let mut ctx = FireContext::default();
            ctx.origin[1] = 1.6;
            let mut way = next() % 24;
            if way > 5 {
                way %= 4;
            }
            if way == 5 && !made_up {
                way = 0;
            }
            ctx.direction = DIRECTIONS[way as usize];
            ctx.owner_accuracy = actor_accuracy(
                &accuracy,
                if pose & 16 != 0 { Some(&*params) } else { None },
                &shooter,
            );
            ctx.difficulty =
                Difficulty::from_index((next() % 4) as i32).unwrap_or(Difficulty::Stalker);
            ctx.actor = !next().is_multiple_of(4);
            ctx.ready = !next().is_multiple_of(8);
            let dt = STEPS[(next() % 5) as usize];
            time += dt;
            ctx.time = time;
            ctx.who = 7;
            ctx.weapon_id = 9;
            let frame = weapon.update(dt, &ctx);
            out.extend_from_slice(
                format!(
                    " f{}{} s{} q{} n{} z{}{}{} ammo {} {} disp {} {} recoil {} {} {} {} {} flags {}{}{}{}{}{}{}{} shots {} {}",
                    step,
                    did,
                    weapon.state() as i32,
                    weapon.fire_mode(),
                    weapon.shots_fired(),
                    weapon.zoomed() as i32,
                    weapon.trigger_down() as i32,
                    weapon.is_misfire() as i32,
                    item.borrow().ammo,
                    num(item.borrow().condition),
                    num(weapon.current_dispersion()),
                    num(ctx.owner_accuracy),
                    num(weapon.recoil().pitch()),
                    num(weapon.recoil().yaw()),
                    num(weapon.recoil().delta_pitch()),
                    num(weapon.recoil().delta_yaw()),
                    weapon.recoil().active() as i32,
                    frame.shot_sound as i32,
                    frame.empty_click as i32,
                    frame.misfire as i32,
                    frame.magazine_empty as i32,
                    frame.want_reload as i32,
                    frame.fire_mode_changed as i32,
                    frame.swing as i32,
                    frame.swing_second as i32,
                    frame.shot_count,
                    frame.shots.len()
                )
                .as_bytes(),
            );
            let mut sum = 2166136261u32;
            for (i, shot) in frame.shots.iter().enumerate() {
                if i < 3 {
                    dump_shot(shot, out);
                }
                for value in shot.direction {
                    sum = mix_float(sum, value);
                }
                sum = mix_float(sum, shot.power);
            }
            if frame.shots.len() > 3 {
                out.extend_from_slice(format!(" sum {sum}").as_bytes());
            }
            out.push(b'\n');
            if frame.shots.is_empty() || !next().is_multiple_of(2) {
                continue;
            }
            // One of its bullets flown, and stopped by something on its way.
            ballistics.shadow_of_chernobyl = next().is_multiple_of(6);
            let mut bullet = Bullet::new(&frame.shots[0], &ballistics);
            let meets = 1 + next() % 3;
            for leg in 0..6u32 {
                let (flying, from, to) = bullet.advance(0.05);
                out.extend_from_slice(
                    format!(
                        "  leg {} {} {} {} {} {} {}\n",
                        flying as i32,
                        num3(&from),
                        num3(&to),
                        num(bullet.speed()),
                        num(bullet.fly_distance()),
                        bullet.done() as i32,
                        num3(&bullet.direction())
                    )
                    .as_bytes(),
                );
                if !flying {
                    break;
                }
                if leg + 1 != meets && leg != 4 {
                    continue;
                }
                let mut point = [0.0f32; 3];
                let mut normal = [0.0f32; 3];
                for k in 0..3 {
                    point[k] = (from[k] + to[k]) * 0.5;
                }
                for v in &mut normal {
                    *v = ((next() % 21) as i32 - 10) as f32 * 0.1;
                }
                let mut material = GameMaterial {
                    shoot_factor: SHOOT_FACTORS[(next() % 5) as usize],
                    ..GameMaterial::default()
                };
                material.density_factor = if next().is_multiple_of(3) { 0.5 } else { 0.0 };
                material.flags = if next().is_multiple_of(4) {
                    GameMaterial::NO_RICOCHET
                } else {
                    0
                };
                let bare = next().is_multiple_of(5);
                let impact =
                    bullet.hit_surface(&point, &normal, if bare { None } else { Some(&material) });
                let hit = bullet.make_hit(&impact, "bip01_spine");
                let probability = (next() % 101) as f32 * 0.01;
                let hits = bullet.hits_actor(0.5, probability, 1.0, (next() % 50) as f32 * 0.1);
                out.extend_from_slice(
                    format!(
                        "  met {} {} {}{}{}{} hit {} {} {} {} {} {} {} {} at {} {}\n",
                        num(impact.power),
                        num(impact.impulse),
                        impact.stopped as i32,
                        impact.ricochet as i32,
                        impact.pierced as i32,
                        impact.passed as i32,
                        hit.kind as i32,
                        num(hit.power),
                        num(hit.impulse),
                        num(hit.armor_piercing),
                        num3(&hit.direction),
                        hit.who,
                        hit.weapon,
                        hit.aim_bullet as i32,
                        num3(&bullet.position()),
                        hits as i32
                    )
                    .as_bytes(),
                );
            }
            ballistics.shadow_of_chernobyl = false;
        }
    }
}

fn dump_weapons(folder: &str) -> Vec<u8> {
    let system = Rc::new(Ini::load_file(&format!(
        "{}/system.ltx",
        config_folder_of(folder)
    )));
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    seed_game_random(12345);
    let mut out = Vec::new();
    dump_weapons_of(&system, &next, false, &mut out);
    out
}

/// What a made-up line's value is, mostly: f a number with two decimals up to
/// 4, p up to 1, n a whole number up to 60, b a switch, s a name, h a hit type,
/// 4 four numbers, 3 three, m fire modes, a ammo sections, c scope sections, r
/// a rate of fire, v a bullet's speed, k a scope status, w a sound with its
/// volume and delay.
fn typed_weapon_value(kind: char, n: u32) -> String {
    const HITS: [&str; 6] = [
        "fire_wound",
        "wound",
        "strike",
        "explosion",
        "burn",
        "nonsense",
    ];
    match kind {
        'f' => fixed2(n % 400),
        'p' => fixed2(n % 101),
        'n' => (n % 60).to_string(),
        'b' => if n.is_multiple_of(2) { "on" } else { "off" }.to_string(),
        's' => format!("fx\\{}", n % 3),
        'h' => HITS[(n % 6) as usize].to_string(),
        '4' => {
            let mut text = format!("{}, {}", fixed2(n % 100), fixed2((n >> 4) % 100));
            if !n.is_multiple_of(3) {
                text += &format!(", {}, {}", fixed2((n >> 8) % 100), fixed2((n >> 12) % 100));
            }
            text
        }
        '3' => format!(
            "{}, {}, {}",
            fixed2(n % 100),
            fixed2((n >> 4) % 100),
            fixed2((n >> 8) % 100)
        ),
        'm' => ["1", "1, -1", "1, 3, -1", "2, x, -1"][(n % 4) as usize].to_string(),
        'a' => ["a0", "a1, a2", "a3,a0, nothing"][(n % 3) as usize].to_string(),
        'c' => ["sc0", "sc1, sc2", " sc2 ,,nothing"][(n % 3) as usize].to_string(),
        'r' => (60 + n % 1200).to_string(),
        'v' => (100 + n % 900).to_string(),
        'k' => (n % 3).to_string(),
        'w' => {
            let mut text = format!("snd\\{}", n % 4);
            if !n.is_multiple_of(3) {
                text += &format!(", {}", fixed2((n >> 4) % 100));
                if n % 3 != 1 {
                    text += &format!(", {}", fixed2((n >> 8) % 50));
                }
            }
            text
        }
        _ => String::new(),
    }
}

/// Made-up weapons: the ballistics, the actor, cartridges, scopes and weapons
/// of every class with most of a weapon's lines, their values mostly of the
/// line's kind, now and then of any shape.
fn dump_weapon_seed(seed_text: &str) -> Vec<u8> {
    let seed = seed_text.parse::<u32>().unwrap_or(0);
    let state = Cell::new(seed);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let lines = |lines: &[(&str, char)], text: &mut String| {
        for (name, kind) in lines {
            let how = next() % 10;
            if how == 0 {
                continue;
            }
            *text += name;
            if how == 1 {
                *text += "\n";
                continue;
            }
            *text += " = ";
            if how == 2 {
                // `fire_modes` is read with `std::atoi`, so not the whole numbers that fit no
                // 32 bits (docs/RUST_REWRITE.md, "Where C++ left it open").
                let mut v = (next() % MADE_UP_VALUES.len() as u32) as usize;
                if *kind == 'm' && (v == 16 || v == 17) {
                    v = 5;
                }
                *text += MADE_UP_VALUES[v];
                *text += "\n";
                continue;
            }
            *text += &typed_weapon_value(*kind, next());
            *text += "\n";
        }
    };
    const WORLD: [(&str, char); 10] = [
        ("gravity_const", 'f'),
        ("air_resistance_k", 'p'),
        ("min_bullet_speed", 'f'),
        ("collision_energy_min", 'p'),
        ("collision_energy_max", 'p'),
        ("hit_probability_max_dist", 'f'),
        ("tracer_width", 'p'),
        ("tracer_length_max", 'n'),
        ("tracer_length_min", 'f'),
        ("bullet_velocity_time_factor", 'f'),
    ];
    const ACTOR: [(&str, char); 6] = [
        ("disp_base", 'f'),
        ("disp_aim", 'p'),
        ("disp_vel_factor", 'f'),
        ("disp_accel_factor", 'f'),
        ("disp_crouch_factor", 'p'),
        ("disp_crouch_no_acc_factor", 'p'),
    ];
    const AMMO: [(&str, char); 16] = [
        ("k_dist", 'f'),
        ("k_disp", 'f'),
        ("k_hit", 'f'),
        ("k_impulse", 'f'),
        ("k_ap", 'p'),
        ("k_pierce", 'p'),
        ("tracer_color_ID", 'n'),
        ("k_air_resistance", 'f'),
        ("tracer", 'b'),
        ("buck_shot", 'k'),
        ("impair", 'f'),
        ("wm_size", 'p'),
        ("allow_ricochet", 'b'),
        ("magnetic_beam_shot", 'b'),
        ("4to1_tracer", 'b'),
        ("explosive", 'b'),
    ];
    const SCOPE: [(&str, char); 3] = [
        ("scope_name", 's'),
        ("scope_texture", 's'),
        ("scope_zoom_factor", 'n'),
    ];
    const GUN: [(&str, char); 91] = [
        ("hud", 's'),
        ("rpm_mode_2", 'r'),
        ("cycle_down", 'b'),
        ("fire_dispersion_base", 'p'),
        ("hit_power", '4'),
        ("hit_power_critical", '4'),
        ("hit_impulse", 'n'),
        ("hit_type", 'h'),
        ("fire_distance", 'n'),
        ("bullet_speed", 'v'),
        ("use_aim_bullet", 'b'),
        ("time_to_aim", 'p'),
        ("air_resistance_factor", 'f'),
        ("flame_particles", 's'),
        ("smoke_particles", 's'),
        ("shell_particles", 's'),
        ("shot_particles", 's'),
        ("fire_point", '3'),
        ("shell_point", '3'),
        ("light_disabled", 'b'),
        ("light_color", '3'),
        ("light_range", 'f'),
        ("light_var_color", 'p'),
        ("light_var_range", 'p'),
        ("light_time", 'p'),
        ("ammo_mag_size", 'n'),
        ("ammo_class", 'a'),
        ("fire_dispersion_condition_factor", 'n'),
        ("misfire_start_condition", 'p'),
        ("misfire_end_condition", 'p'),
        ("misfire_start_prob", 'p'),
        ("misfire_end_prob", 'p'),
        ("misfire_probability", 'p'),
        ("misfire_condition_k", 'p'),
        ("condition_shot_dec", 'p'),
        ("condition_queue_shot_dec", 'p'),
        ("zoom_enabled", 'b'),
        ("zoom_rotate_time", 'p'),
        ("scope_zoom_factor", 'n'),
        ("ironsight_zoom_factor", 'n'),
        ("scope_status", 'k'),
        ("scope_texture", 's'),
        ("scopes_sect", 'c'),
        ("scope_name", 's'),
        ("tracers", 'b'),
        ("crosshair_inertion", 'f'),
        ("PDM_disp_base", 'f'),
        ("PDM_disp_vel_factor", 'f'),
        ("PDM_disp_accel_factor", 'f'),
        ("PDM_disp_crouch", 'f'),
        ("PDM_disp_crouch_no_acc", 'f'),
        ("hit_probability_gd_novice", 'p'),
        ("hit_probability_gd_stalker", 'p'),
        ("hit_probability_gd_veteran", 'p'),
        ("hit_probability_gd_master", 'p'),
        ("cam_return", 'k'),
        ("cam_return_stop", 'k'),
        ("cam_relax_speed", 'n'),
        ("cam_relax_speed_ai", 'n'),
        ("cam_max_angle", 'n'),
        ("cam_max_angle_horz", 'n'),
        ("cam_step_angle_horz", 'f'),
        ("cam_dispersion_frac", 'p'),
        ("cam_dispersion", 'f'),
        ("cam_dispersion_inc", 'p'),
        ("zoom_cam_relax_speed", 'n'),
        ("zoom_cam_relax_speed_ai", 'n'),
        ("zoom_cam_max_angle", 'n'),
        ("zoom_cam_max_angle_horz", 'n'),
        ("zoom_cam_step_angle_horz", 'f'),
        ("zoom_cam_dispersion_frac", 'p'),
        ("zoom_cam_dispersion", 'f'),
        ("zoom_cam_dispersion_inc", 'p'),
        ("base_dispersioned_bullets_count", 'k'),
        ("fire_modes", 'm'),
        ("preffered_fire_mode", 'k'),
        ("hit_power_2", '4'),
        ("hit_impulse_2", 'n'),
        ("hit_type_2", 'h'),
        ("splash1_dist", 'f'),
        ("spash1_dist", 'f'),
        ("splash2_dist", 'f'),
        ("spash2_dist", 'f'),
        ("splash1_radius", 'f'),
        ("splash2_radius", 'f'),
        ("spash2_radius", 'f'),
        ("snd_shoot", 'w'),
        ("snd_empty", 'w'),
        ("snd_reload", 'w'),
        ("snd_draw", 'w'),
        ("sound_other", 'w'),
    ];
    const CLASSES: [&str; 8] = [
        "WP_AK74", "WP_AK74", "WP_PM", "WP_KNIFE", "WP_BM16", "WP_SHOTG", "WP_ASHTG", "wp_knife",
    ];
    let mut text = String::new();
    if next() % 6 != 0 {
        text += "[bullet_manager]\n";
        lines(&WORLD, &mut text);
    }
    if next() % 6 != 0 {
        text += "[actor]\n";
        lines(&ACTOR, &mut text);
    }
    for i in 0..4 {
        text += &format!("[a{i}]\n");
        lines(&AMMO, &mut text);
    }
    for i in 0..3 {
        text += &format!("[sc{i}]\n");
        lines(&SCOPE, &mut text);
    }
    let guns = 2 + next() % 4;
    for i in 0..guns {
        text += &format!("[w{i}]");
        if i > 0 && next() % 4 == 0 {
            text += &format!(":w{}", next() % i);
        }
        text += "\n";
        if next() % 10 != 0 {
            text += &format!("class = {}\n", CLASSES[(next() % 8) as usize]);
        }
        let rate = next() % 12;
        if rate == 0 {
            text += &format!("rpm = {}\n", made_up_value(&next));
        } else if rate != 1 {
            text += &format!("rpm = {}\n", 60 + next() % 1200);
        }
        lines(&GUN, &mut text);
    }
    seed_game_random(seed);
    let mut out = Vec::new();
    dump_weapons_of(&parse_made_up(&text), &next, true, &mut out);
    out
}

// ---- The actor and the world's items (`game::actor`, `game::world`) ----

fn dump_inventory(actor: &Actor, out: &mut Vec<u8>) {
    for i in actor.inventory.all() {
        let i = i.borrow();
        out.extend_from_slice(format!("  item {} ", i.id).as_bytes());
        escape(&i.section, out);
        out.extend_from_slice(
            format!(
                " {} {} {} {} {} {} {} {} {}\n",
                i.place as i32,
                i.slot,
                i.ammo,
                i.ammo_type,
                i.portions,
                i.addons,
                num(i.condition),
                num(i.weight()),
                num(i.cost())
            )
            .as_bytes(),
        );
    }
}

fn dump_actor_state(actor: &Actor, out: &mut Vec<u8>) {
    let c = &actor.condition;
    out.extend_from_slice(
        format!(
            " n{} belt {} {} ruck {} w {} {} hp {} {} {} {} {} {} {} {} wounds {} boosts {} {}{}{}{}{}{} slot {} money {} who {}\n",
            actor.inventory.count(),
            actor.inventory.belt_width(),
            actor.inventory.belt().len(),
            actor.inventory.ruck().len(),
            num(actor.inventory.total_weight()),
            num(actor.max_carry_weight()),
            num(c.health),
            num(c.power),
            num(c.max_power),
            num(c.radiation),
            num(c.satiety),
            num(c.bleeding),
            num(c.psy_health),
            num(c.alcohol),
            c.wounds.list.len(),
            c.boosters.len(),
            c.is_dead() as i32,
            c.is_cant_walk() as i32,
            c.is_cant_sprint() as i32,
            c.is_limping() as i32,
            actor.just_died as i32,
            actor.reloading() as i32,
            actor.active_slot,
            actor.money,
            c.last_hitter
        )
        .as_bytes(),
    );
}

/// An actor of a config started as a new game, then put through made-up doings
/// (items taken, moved, used and dropped, reloading, shooting, hits, time going
/// by, saved and read back).
fn dump_actor_of(
    system: &Rc<Ini>,
    next: &dyn Fn() -> u32,
    read_config: &dyn Fn(&str) -> Option<String>,
    out: &mut Vec<u8>,
) {
    let catalogue = Rc::new(ItemCatalogue::new(Some(system.clone())));
    let mut pool: Vec<String> = Vec::new();
    let mut ammo_pool: Vec<String> = Vec::new();
    for section in system.sections() {
        if let Some(info) = catalogue.get(&section.name) {
            pool.push(section.name.clone());
            if info.kind == ItemKind::Ammo {
                ammo_pool.push(section.name.clone());
            }
        }
    }
    let mut actor = Actor::default();
    let events = Rc::new(RefCell::new(String::new()));
    let log = events.clone();
    actor.on_item_event = Some(Box::new(move |item, what| {
        *log.borrow_mut() += &format!(" event {} {}", what, item.id)
    }));
    actor.new_game(&catalogue, Some(read_config));
    out.extend_from_slice(b"actor ");
    escape(&actor.name, out);
    out.push(b' ');
    escape(&actor.icon, out);
    out.push(b' ');
    escape(&actor.community, out);
    out.extend_from_slice(
        format!(
            " {} {} {} belt {} {} difficulty {} {} pool {}\n",
            actor.rank,
            actor.reputation,
            actor.money,
            actor.inventory.max_belt,
            num(actor.inventory.max_weight),
            actor.difficulty() as i32,
            num(actor.hit_probability()),
            pool.len()
        )
        .as_bytes(),
    );
    {
        let c = &actor.condition;
        let rates = [
            c.satiety_v,
            c.radiation_v,
            c.satiety_power_v,
            c.satiety_health_v,
            c.satiety_critical,
            c.radiation_health_v,
            c.bleeding_v,
            c.health_restore_v,
            c.psy_health_v,
            c.alcohol_v,
            c.jump_power,
            c.jump_weight_power,
            c.overweight_jump_k,
            c.stand_power,
            c.walk_power,
            c.walk_weight_power,
            c.overweight_walk_k,
            c.accel_k,
            c.sprint_k,
            c.power_leak_speed,
            c.limping_begin,
            c.limping_end,
            c.cant_walk_begin,
            c.cant_walk_end,
            c.cant_sprint_begin,
            c.cant_sprint_end,
            c.max_walk_weight,
            c.wound_incarnation_v,
            c.rules.health_hit_part,
            c.rules.power_hit_part,
            c.rules.min_wound_size,
            c.kill_hit_threshold,
            c.last_chance_health,
            c.invulnerable_time,
        ];
        out.extend_from_slice(b" rates");
        for rate in rates {
            out.extend_from_slice(format!(" {}", num(rate)).as_bytes());
        }
        out.push(b'\n');
    }
    out.extend_from_slice(b" quick");
    for q in &actor.quick_slots {
        out.push(b' ');
        escape(q, out);
    }
    out.push(b'\n');
    dump_actor_state(&actor, out);
    dump_inventory(&actor, out);
    if pool.is_empty() {
        return;
    }

    const BONES: [&str; 4] = ["", "bip01_head", "bip01_spine", "bip01_l_finger0"];
    const PROPERTIES: [&str; 4] = [
        "health_restore_speed",
        "burn_immunity",
        "additional_inventory_weight",
        "nothing",
    ];
    let (eye, forward) = ([0.0f32, 1.6, 0.0], [0.0f32, 0.0, 1.0]);
    let mut time = 0.0f32;
    let id_of = |item: &Option<ItemRef>| item.as_ref().map_or(0, |item| item.borrow().id);
    for step in 0..150 {
        let what = next() % 22;
        let pick = next();
        let r = next();
        let all = actor.inventory.all();
        let item: Option<ItemRef> = if all.is_empty() {
            None
        } else {
            Some(all[(pick % all.len() as u32) as usize].clone())
        };
        let section = &pool[(r % pool.len() as u32) as usize];
        out.extend_from_slice(format!(" op{what}").as_bytes());
        let same_as = |name: &str| all.iter().filter(|i| i.borrow().section == name).count();
        if actor.condition.is_dead() && pick.is_multiple_of(4) {
            // Back on its feet, so the rest of the run has someone to happen to.
            actor.condition.health = 0.5;
            out.extend_from_slice(b" revived");
        }
        if what == 0 {
            if catalogue
                .get(section)
                .is_some_and(|info| info.kind != ItemKind::Ammo || same_as(section) < 4)
                && all.len() < 60
            {
                let added = actor.inventory.add(section, pick & 1 != 0);
                out.extend_from_slice(format!(" add {}", id_of(&added)).as_bytes());
            }
        } else if what == 1 {
            if !ammo_pool.is_empty() {
                let ammo = &ammo_pool[(r % ammo_pool.len() as u32) as usize];
                if same_as(ammo) < 4 {
                    actor.inventory.add_ammo(ammo, (pick % 40) as i32);
                }
                out.extend_from_slice(
                    format!(" ammo {}", actor.inventory.ammo_count(ammo)).as_bytes(),
                );
            }
        } else if what == 2 {
            let slot = if r & 3 == 0 {
                (r % 15) as i32 - 1
            } else {
                item.as_ref()
                    .and_then(|item| item.borrow().info.as_ref().map(|info| info.slot))
                    .unwrap_or(0)
            };
            out.extend_from_slice(
                format!(
                    " can {}",
                    actor.inventory.can_put_in_slot(item.as_ref(), slot) as i32
                )
                .as_bytes(),
            );
            out.extend_from_slice(
                format!(
                    " slot {}",
                    actor.inventory.to_slot(item.as_ref(), slot) as i32
                )
                .as_bytes(),
            );
        } else if what == 3 {
            out.extend_from_slice(
                format!(
                    " can {}",
                    actor.inventory.can_put_in_belt(item.as_ref()) as i32
                )
                .as_bytes(),
            );
            out.extend_from_slice(
                format!(" belt {}", actor.inventory.to_belt(item.as_ref()) as i32).as_bytes(),
            );
        } else if what == 4 {
            out.extend_from_slice(
                format!(" ruck {}", actor.inventory.to_ruck(item.as_ref()) as i32).as_bytes(),
            );
        } else if what == 5 {
            out.extend_from_slice(
                format!(" use {}", actor.use_item(item.as_ref()) as i32).as_bytes(),
            );
        } else if what == 6 {
            let index = (r % 6) as i32 - 1;
            out.extend_from_slice(
                format!(" quick {}", id_of(&actor.quick_slot_item(index))).as_bytes(),
            );
            out.extend_from_slice(format!(" {}", actor.use_quick_slot(index) as i32).as_bytes());
        } else if what == 7 {
            if r.is_multiple_of(3) {
                out.extend_from_slice(
                    format!(" drop {}", actor.drop_item(item.as_ref()) as i32).as_bytes(),
                );
            }
        } else if what == 8 {
            actor.select_slot((r % 14) as i32);
            out.extend_from_slice(format!(" select {}", id_of(&actor.active_item())).as_bytes());
        } else if what == 9 {
            out.extend_from_slice(format!(" start {}", actor.start_reload() as i32).as_bytes());
        } else if what == 10 {
            actor.finish_reload();
            out.extend_from_slice(b" finish");
        } else if what == 11 {
            out.extend_from_slice(
                format!(" reload {}", actor.reload(item.as_ref()) as i32).as_bytes(),
            );
        } else if what == 12 {
            out.extend_from_slice(
                format!(" unload {}", actor.unload(item.as_ref()) as i32).as_bytes(),
            );
        } else if what == 13 || what == 20 {
            let hit = Hit {
                kind: HitType::from_index((pick % 12) as i32).unwrap_or(HitType::Wound),
                power: (r % 40) as f32 * 0.01,
                armor_piercing: ((r >> 8) % 60) as f32 * 0.01,
                bone: BONES[((pick >> 4) % 4) as usize].to_string(),
                who: 40 + pick % 3,
                aim_bullet: pick & 64 != 0,
                ..Hit::default()
            };
            let e = actor.take_hit(&hit);
            out.extend_from_slice(
                format!(
                    " hit {} {} {} {} {}",
                    num(e.health),
                    num(e.power),
                    num(e.radiation),
                    num(e.psy_health),
                    num(e.wound_size)
                )
                .as_bytes(),
            );
        } else if what == 14 || what == 21 {
            let motion = Motion {
                moving: pick & 1 != 0,
                accelerated: pick & 2 != 0,
                sprinting: pick & 4 != 0,
                jumped: pick & 8 != 0,
            };
            let real = (r % 300) as f32 * 0.01;
            actor.update(real * (1 + (pick >> 4) % 10) as f32, real, &motion);
            out.extend_from_slice(b" time");
        } else if what == 15 {
            if actor.active_item().is_none() {
                actor.select_slot(2 + ((r >> 4) % 2) as i32);
            }
            actor.weapon.set_trigger(pick & 1 != 0);
            let shooter = ShooterState {
                velocity: (r % 60) as f32 * 0.1,
                crouch: pick & 2 != 0,
                aiming: pick & 4 != 0,
                ..ShooterState::default()
            };
            for _ in 0..3 {
                time += 0.05;
                let frame =
                    actor.update_weapon(0.05, &eye, &forward, &shooter, pick & 24 != 0, time);
                out.extend_from_slice(
                    format!(
                        " shots {} {}{}{} s{}",
                        frame.shots.len(),
                        frame.empty_click as i32,
                        frame.misfire as i32,
                        frame.want_reload as i32,
                        actor.weapon.state() as i32
                    )
                    .as_bytes(),
                );
                if let Some(shot) = frame.shots.first() {
                    out.extend_from_slice(
                        format!(" {} {}", num3(&shot.direction), num(shot.power)).as_bytes(),
                    );
                }
            }
        } else if what == 16 {
            actor.set_difficulty(
                Difficulty::from_index((r % 4) as i32).unwrap_or(Difficulty::Stalker),
            );
            out.extend_from_slice(
                format!(
                    " difficulty {} {} {} {} {}",
                    num(actor.hit_probability()),
                    num(actor.condition.kill_hit_threshold),
                    num(actor.condition.last_chance_health),
                    num(actor.condition.invulnerable_time),
                    num(actor.condition.rules.immunities.get(HitType::FireWound))
                )
                .as_bytes(),
            );
        } else if what == 17 {
            if !ammo_pool.is_empty() {
                let ammo = &ammo_pool[(r % ammo_pool.len() as u32) as usize];
                out.extend_from_slice(
                    format!(
                        " take {}",
                        actor.inventory.take_ammo(ammo, (pick % 40) as i32)
                    )
                    .as_bytes(),
                );
            }
        } else if what == 18 {
            if let Some(item) = &item {
                actor.quick_slots[(pick % 4) as usize] = item.borrow().section.clone();
            }
            out.extend_from_slice(
                format!(
                    " property {}",
                    num(actor.belt_property(PROPERTIES[(r % 4) as usize]))
                )
                .as_bytes(),
            );
            out.extend_from_slice(
                format!(" {}", id_of(&actor.inventory.find_section(section))).as_bytes(),
            );
            out.extend_from_slice(
                format!(" {}", id_of(&actor.inventory.find(pick % 40))).as_bytes(),
            );
        } else if what == 19 {
            let saved = actor.to_json();
            let mut copy = Actor::default();
            let read = copy.from_json(&saved, &catalogue);
            let again = copy.to_json();
            out.extend_from_slice(
                format!(
                    " saved {} {:08x} {:08x} {}",
                    read as i32,
                    crc32(&to_game_bytes(&saved)),
                    crc32(&to_game_bytes(&again)),
                    copy.from_json("[1]", &catalogue) as i32
                )
                .as_bytes(),
            );
            let lying = WorldItem {
                section: section.clone(),
                condition: (pick % 101) as f32 * 0.01,
                ammo: (pick % 7) as i32 - 1,
                portions: (r % 4) as i32 - 1,
                ammo_type: (r % 3) as i32,
                ..WorldItem::default()
            };
            if all.len() < 60 && same_as(section) < 4 {
                out.extend_from_slice(
                    format!(" lying {}", actor.take_world_item(&lying) as i32).as_bytes(),
                );
            }
        }
        out.extend_from_slice(&to_game_bytes(&events.borrow()));
        out.push(b'\n');
        events.borrow_mut().clear();
        dump_actor_state(&actor, out);
        if step % 10 == 9 {
            dump_inventory(&actor, out);
        }
    }
    out.extend_from_slice(&to_game_bytes(&actor.to_json()));
    out.push(b'\n');
}

fn dump_actors(folder: &str) -> Vec<u8> {
    let configs = config_folder_of(folder);
    let system = Rc::new(Ini::load_file(&format!("{configs}/system.ltx")));
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    seed_game_random(12345);
    let read_config = |path: &str| {
        std::fs::read(format!("{configs}/{path}"))
            .ok()
            .map(|bytes| from_game_bytes(&bytes))
    };
    let mut out = Vec::new();
    dump_actor_of(&system, &next, &read_config, &mut out);
    out
}

/// A made-up game for the actor: the inventory's limits, the actor's settings
/// by difficulty, food and medicine, ammunition, guns, outfits, helmets and
/// artefacts, and a character with supplies.
fn dump_actor_seed(seed_text: &str) -> Vec<u8> {
    let seed = seed_text.parse::<u32>().unwrap_or(0);
    let state = Cell::new(seed);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    // A line's value, mostly: s a small rate (thousandths), f up to 4, p up to 1, n
    // a whole number up to 60, b a switch, t one to three, m a signed part of one.
    let lines = |lines: &[(&str, char)], text: &mut String| {
        for (name, kind) in lines {
            let how = next() % 10;
            if how == 0 {
                continue;
            }
            *text += name;
            *text += " = ";
            if how == 1 {
                // Not the whole numbers that fit no 32 bits (docs/RUST_REWRITE.md, "Where C++
                // left it open").
                let mut v = (next() % MADE_UP_VALUES.len() as u32) as usize;
                if v == 16 || v == 17 {
                    v = 5;
                }
                *text += MADE_UP_VALUES[v];
                *text += "\n";
                continue;
            }
            let n = next();
            match kind {
                's' => *text += &format!("0.0{}", n % 100),
                'f' => *text += &fixed2(n % 400),
                'p' => *text += &fixed2(n % 101),
                'n' => *text += &(n % 60).to_string(),
                'b' => *text += if n % 2 == 0 { "true" } else { "false" },
                't' => *text += &(1 + n % 3).to_string(),
                'm' => {
                    *text += &format!(
                        "{}{}",
                        if n % 4 == 0 { "-" } else { "" },
                        fixed2((n >> 2) % 60)
                    )
                }
                _ => {}
            }
            *text += "\n";
        }
    };
    const CONDITION: [(&str, char); 31] = [
        ("satiety_v", 's'),
        ("radiation_v", 's'),
        ("satiety_power_v", 's'),
        ("satiety_health_v", 's'),
        ("satiety_critical", 'p'),
        ("radiation_health_v", 's'),
        ("bleeding_v", 's'),
        ("health_restore_v", 's'),
        ("psy_health_v", 's'),
        ("alcohol_v", 's'),
        ("jump_power", 's'),
        ("jump_weight_power", 's'),
        ("overweight_jump_k", 'f'),
        ("stand_power", 's'),
        ("walk_power", 's'),
        ("walk_weight_power", 's'),
        ("overweight_walk_k", 'f'),
        ("accel_k", 'f'),
        ("sprint_k", 'n'),
        ("max_power_leak_speed", 's'),
        ("limping_power_begin", 'p'),
        ("limping_power_end", 'p'),
        ("cant_walk_power_begin", 's'),
        ("cant_walk_power_end", 'p'),
        ("cant_sprint_power_begin", 'p'),
        ("cant_sprint_power_end", 'p'),
        ("max_walk_weight", 'n'),
        ("wound_incarnation_v", 's'),
        ("health_hit_part", 'p'),
        ("power_hit_part", 'p'),
        ("min_wound_size", 's'),
    ];
    const IMMUNITIES: [(&str, char); 9] = [
        ("burn_immunity", 'p'),
        ("strike_immunity", 'p'),
        ("shock_immunity", 'p'),
        ("wound_immunity", 'p'),
        ("radiation_immunity", 'p'),
        ("telepatic_immunity", 'p'),
        ("chemical_burn_immunity", 'p'),
        ("explosion_immunity", 'p'),
        ("fire_wound_immunity", 'p'),
    ];
    const THRESHOLD: [(&str, char); 3] = [
        ("killing_hit_treshold", 'p'),
        ("last_chance_health", 'p'),
        ("invulnerable_time", 'n'),
    ];
    const FOOD: [(&str, char); 19] = [
        ("inv_weight", 'f'),
        ("cost", 'n'),
        ("eat_portions_num", 't'),
        ("eat_health", 'm'),
        ("eat_power", 'm'),
        ("eat_max_power", 'm'),
        ("eat_satiety", 'm'),
        ("eat_radiation", 'm'),
        ("eat_alcohol", 'm'),
        ("wounds_heal_perc", 'p'),
        ("boost_time", 'f'),
        ("boost_health_restore", 's'),
        ("boost_power_restore", 's'),
        ("boost_radiation_restore", 's'),
        ("boost_bleeding_restore", 's'),
        ("boost_max_weight", 'n'),
        ("boost_radiation_protection", 'p'),
        ("boost_fire_wound_immunity", 'p'),
        ("quest_item", 'b'),
    ];
    const AMMO: [(&str, char); 6] = [
        ("inv_weight", 'f'),
        ("cost", 'n'),
        ("k_hit", 'f'),
        ("k_ap", 'p'),
        ("impair", 'f'),
        ("buck_shot", 't'),
    ];
    const GUN: [(&str, char); 15] = [
        ("inv_weight", 'f'),
        ("cost", 'n'),
        ("ammo_mag_size", 'n'),
        ("ammo_elapsed", 'n'),
        ("hit_power", 'p'),
        ("hit_impulse", 'n'),
        ("fire_distance", 'n'),
        ("fire_dispersion_base", 'p'),
        ("misfire_probability", 's'),
        ("misfire_condition_k", 'p'),
        ("condition_shot_dec", 's'),
        ("cam_dispersion", 'f'),
        ("cam_max_angle", 'n'),
        ("PDM_disp_base", 'f'),
        ("zoom_enabled", 'b'),
    ];
    const OUTFIT: [(&str, char); 17] = [
        ("inv_weight", 'f'),
        ("cost", 'n'),
        ("artefact_count", 'n'),
        ("additional_inventory_weight", 'n'),
        ("default_to_ruck", 'b'),
        ("helmet_avaliable", 'b'),
        ("burn_protection", 'p'),
        ("strike_protection", 'p'),
        ("shock_protection", 'p'),
        ("wound_protection", 'p'),
        ("radiation_protection", 'p'),
        ("telepatic_protection", 'p'),
        ("chemical_burn_protection", 'p'),
        ("explosion_protection", 'p'),
        ("fire_wound_protection", 'p'),
        ("hit_fraction_actor", 'p'),
        ("power_loss", 'p'),
    ];
    const ARTEFACT: [(&str, char); 9] = [
        ("inv_weight", 'f'),
        ("cost", 'n'),
        ("belt", 'b'),
        ("health_restore_speed", 's'),
        ("radiation_restore_speed", 's'),
        ("satiety_restore_speed", 's'),
        ("power_restore_speed", 's'),
        ("bleeding_restore_speed", 's'),
        ("additional_inventory_weight", 'n'),
    ];
    const DIFFICULTIES: [&str; 4] = ["gd_novice", "gd_stalker", "gd_veteran", "gd_master"];
    let mut text = String::from("[inventory]\n");
    if next() % 4 != 0 {
        text += &format!("max_belt = {}\n", next() % 7);
    }
    if next() % 4 != 0 {
        text += &format!("max_weight = {}\n", 20 + next() % 60);
    }
    text += &format!("[actor]\nmoney = {}\n", next() % 5000);
    if next() % 4 != 0 {
        text += "condition_sect = cond\n";
    }
    if next() % 4 != 0 {
        text += "damage = dmg\n";
    }
    if next() % 3 == 0 {
        text += "immunities_sect = imm_all\n";
    }
    for difficulty in DIFFICULTIES {
        if next() % 3 != 0 {
            text += &format!(
                "hit_probability_{} = {}\n",
                difficulty,
                fixed2(next() % 101)
            );
        }
    }
    text += &format!("disp_base = {}\n", fixed2(next() % 300));
    text += &format!("disp_vel_factor = {}\n", fixed2(next() % 300));
    text += "[cond]\n";
    lines(&CONDITION, &mut text);
    text += "[actor_condition]\n";
    lines(&CONDITION, &mut text);
    text += &format!(
        "[dmg]\ndefault = 1.0, -1, 1.0\nbip01_head = {}",
        fixed2(next() % 400)
    );
    text += &format!(", 0, {}\n", fixed2(next() % 200));
    text += "bip01_l_finger0 = 0.0, 4, 0.0\n[imm_all]\n";
    lines(&IMMUNITIES, &mut text);
    for difficulty in DIFFICULTIES {
        if next() % 3 != 0 {
            text += &format!("[actor_immunities_{difficulty}]\n");
            lines(&IMMUNITIES, &mut text);
        }
        if next() % 3 != 0 {
            text += &format!("[actor_thd_{difficulty}]\n");
            lines(&THRESHOLD, &mut text);
        }
    }
    text += &format!(
        "[bones]\nhit_fraction_actor = 0.1\ndefault = 0, 0.05, 0\nbip01_head = 0, {}, 0\n[wear]\n",
        fixed2(next() % 60)
    );
    lines(&IMMUNITIES, &mut text);
    for i in 0..3 {
        text += &format!(
            "[med{}]\nclass = {}\ninv_grid_x = 1\n",
            i,
            if next() % 2 == 0 {
                "S_FOOD"
            } else {
                "II_MEDKI"
            }
        );
        lines(&FOOD, &mut text);
        // Boxes of ten rounds or more, and few boxes of a kind below: which of two
        // boxes as full gives its rounds first is `std::sort`'s business past sixteen
        // of them.
        text += &format!("[ammo{i}]\nclass = AMMO_S\ninv_grid_x = 2\n");
        text += &format!("box_size = {}\n", 10 + next() % 50);
        lines(&AMMO, &mut text);
        text += &format!(
            "[gun{}]\nclass = {}\ninv_grid_x = 3\n",
            i,
            if next() % 2 == 0 { "WP_PM" } else { "WP_AK74" }
        );
        text += &format!("slot = {}\n", 1 + next() % 2);
        text += &format!("rpm = {}\n", 60 + next() % 900);
        let takes = next() % 4;
        if takes != 0 {
            text += &format!(
                "ammo_class = ammo{}{}\n",
                next() % 3,
                if takes == 2 {
                    ", ammo0"
                } else if takes == 3 {
                    ", nothing, ammo2"
                } else {
                    ""
                }
            );
        }
        if next() % 2 == 0 {
            text += "fire_modes = 1, -1\n";
        }
        lines(&GUN, &mut text);
        text += &format!("[suit{i}]\nclass = E_STLK\ninv_grid_x = 4\nslot = 6\n");
        if next() % 2 == 0 {
            text += "bones_koeff_protection = bones\n";
        }
        if next() % 2 == 0 {
            text += "immunities_sect = wear\n";
        }
        lines(&OUTFIT, &mut text);
        text += &format!("[af{i}]\nclass = ARTEFACT\ninv_grid_x = 5\n");
        if next() % 2 == 0 {
            text += "hit_absorbation_sect = imm_all\n";
        }
        lines(&ARTEFACT, &mut text);
    }
    text += "[helm]\nclass = E_HLMET\ninv_grid_x = 6\nslot = 11\n";
    lines(&OUTFIT, &mut text);
    text += "[knife]\nclass = WP_KNIFE\ninv_grid_x = 7\nslot = 0\nrpm = 100\nhit_power = 1.0\nfire_distance = 2\n";

    // The character: the actor's among others, its supplies as the games write
    // them.
    let mut xml = String::from(
        "<xml>\n<specific_character id=\"stalker\"><name>other</name><supplies>[spawn] \\n knife</supplies></specific_character>\n",
    );
    let who = next() % 8;
    if who != 0 {
        xml += "<specific_character id=\"actor\" team_default=\"1\">\n";
        if next() % 3 != 0 {
            xml += &format!("<name>st_name_{}</name>\n", next() % 9);
        }
        if next() % 3 != 0 {
            xml += &format!("<icon>ui_actor_{}</icon>\n", next() % 9);
        }
        if next() % 3 != 0 {
            xml += "<community>actor_dolg</community>\n";
        }
        if next() % 2 == 0 {
            xml += &format!("<rank>{}</rank>\n", next() % 900);
        }
        if next() % 2 == 0 {
            xml += &format!("<reputation>-{}</reputation>\n", next() % 90);
        }
        if next() % 2 == 0 {
            xml += &format!(
                "<money min=\"{}\" max=\"1\" infinitive=\"0\"/>\n",
                next() % 9000
            );
        }
        if who != 1 {
            const NAMES: [&str; 8] = ["med", "ammo", "gun", "suit", "af", "med", "gun", "nothing"];
            xml += "<supplies>\n[spawn] \\n\n";
            let count = next() % 12;
            for _ in 0..count {
                let n = next();
                xml += &format!(
                    " {}{}",
                    NAMES[(n % 8) as usize],
                    if n % 8 == 7 {
                        String::new()
                    } else {
                        ((n >> 3) % 3).to_string()
                    }
                );
                let form = (n >> 8) % 6;
                if form == 1 {
                    xml += &format!(" = {}", (n >> 12) % 4);
                } else if form == 2 {
                    xml += &format!(" = {}, cond={}", 1 + (n >> 12) % 3, fixed2((n >> 16) % 101));
                } else if form == 3 {
                    xml += " = cond=0.5, x, 2 ; a comment";
                } else if form == 4 {
                    xml += "=";
                }
                xml += " \\n\n";
            }
            xml += " helm \\n knife = 1</supplies>\n";
        }
        xml += "</specific_character>\n";
    }
    xml += "</xml>\n";
    let general = next() % 6 != 0;
    let read_config = |path: &str| {
        (path
            == if general {
                "gameplay/character_desc_general.xml"
            } else {
                "gameplay/character_desc_escape.xml"
            })
        .then(|| xml.clone())
    };
    seed_game_random(seed);
    let mut out = Vec::new();
    dump_actor_of(&parse_made_up(&text), &next, &read_config, &mut out);
    out
}

/// A world's items through made-up doings: levels entered and left, the level's
/// own items and dropped ones, taken, moved, looked for, saved and read back.
fn dump_world_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    const LEVELS: [&str; 4] = ["zaton", "jupiter", "", "l01 \"escape\""];
    const SECTIONS: [&str; 4] = ["medkit", "wpn_pm", "ammo_9x18", "af \\ odd"];
    let mut world = World::default();
    let mut out = Vec::new();
    for _ in 0..80 {
        let what = next() % 10;
        let a = next();
        let b = next();
        let mut place = [0.0f32; 3];
        for v in &mut place {
            *v = ((next() % 61) as i32 - 30) as f32 * 0.1;
        }
        out.extend_from_slice(format!("op{what}").as_bytes());
        if what == 0 {
            world.set_level(LEVELS[(a % 4) as usize]);
        } else if what == 1 || what == 2 {
            let mut item = WorldItem {
                section: SECTIONS[(a % 4) as usize].to_string(),
                position: place,
                condition: (b % 101) as f32 * 0.01,
                ammo: (b % 9) as i32 - 1,
                ammo_type: ((b >> 4) % 3) as i32,
                portions: ((b >> 8) % 4) as i32 - 1,
                ..WorldItem::default()
            };
            if (a >> 4) % 4 != 0 {
                item.spawn_key = format!("{}:{}", world.level(), (a >> 8) % 6);
            }
            out.extend_from_slice(format!(" spawned {}", world.add_spawned(&item)).as_bytes());
        } else if what == 3 {
            let item = Item {
                section: SECTIONS[(a % 4) as usize].to_string(),
                condition: (b % 101) as f32 * 0.01,
                ammo: (b % 30) as i32,
                ammo_type: ((b >> 5) % 3) as i32,
                portions: ((b >> 8) % 4) as i32,
                ..Item::default()
            };
            out.extend_from_slice(
                format!(" dropped {}", world.add_dropped(&item, &place)).as_bytes(),
            );
        } else if what == 4 {
            out.extend_from_slice(
                format!(" new {}", world.add_new(SECTIONS[(a % 4) as usize], &place)).as_bytes(),
            );
        } else if what == 5 {
            out.extend_from_slice(format!(" take {}", world.take(a % 40) as i32).as_bytes());
        } else if what == 6 {
            world.move_item(a % 40, &place);
            out.extend_from_slice(
                format!(" moved {}", world.find(a % 40).map_or(0, |w| w.id)).as_bytes(),
            );
        } else if what == 7 || what == 8 {
            let (actor, eye) = ([0.0f32; 3], [0.0f32, 1.6, 0.0]);
            let mut direction = [place[0], place[1] - 1.6, place[2]];
            let length = (direction[0] * direction[0]
                + direction[1] * direction[1]
                + direction[2] * direction[2])
                .sqrt();
            if length > 0.0 {
                for v in &mut direction {
                    *v /= length;
                }
            }
            out.extend_from_slice(
                format!(
                    " pick {}",
                    world.pickup_candidate(&actor, &eye, &direction, None)
                )
                .as_bytes(),
            );
            out.extend_from_slice(
                format!(
                    " {}",
                    world.pickup_candidate(
                        &actor,
                        &eye,
                        &direction,
                        Some(&|w: &WorldItem| w.id.wrapping_add(a) % 2 == 0)
                    )
                )
                .as_bytes(),
            );
        } else {
            let saved = world.to_json();
            let mut copy = World::default();
            let read = copy.from_json(&saved);
            copy.set_level(world.level());
            out.extend_from_slice(
                format!(
                    " saved {} {} {}\n",
                    read as i32,
                    copy.items().len(),
                    copy.from_json("7") as i32
                )
                .as_bytes(),
            );
            out.extend_from_slice(&to_game_bytes(&saved));
            if a % 4 == 0 {
                world = copy;
                out.extend_from_slice(b"\n restored");
            }
        }
        out.extend_from_slice(b"\n level ");
        escape(world.level(), &mut out);
        for w in world.items() {
            out.extend_from_slice(format!(" [{} ", w.id).as_bytes());
            escape(&w.section, &mut out);
            out.extend_from_slice(
                format!(
                    " {} {} {} {} {} ",
                    num3(&w.position),
                    num(w.condition),
                    w.ammo,
                    w.ammo_type,
                    w.portions
                )
                .as_bytes(),
            );
            escape(&w.spawn_key, &mut out);
            out.push(b']');
        }
        out.push(b'\n');
    }
    out
}

// ---- Grenades (`game::grenade`) ----

/// Every grenade of a config as read, its throw wound up and let go, its blast
/// on made-up things around it and its fragments.
fn dump_grenades_of(system: &Ini, next: &dyn Fn() -> u32, out: &mut Vec<u8>) {
    for section in system.sections() {
        let Some(p) = GrenadeParams::load(system, &section.name) else {
            continue;
        };
        out.extend_from_slice(b"grenade ");
        escape(&section.name, out);
        out.extend_from_slice(
            format!(
                " {} {} {} {} {} blast {} {} {} {} {} frags {} {} {} {} {} {} shows ",
                num(p.force_min),
                num(p.force_const),
                num(p.force_max),
                num(p.force_grow_speed),
                p.destroy_time_ms,
                num(p.blast),
                num(p.blast_radius),
                num(p.blast_impulse),
                p.blast_type as i32,
                num(p.up_throw_factor),
                p.frags,
                num(p.frags_radius),
                num(p.frag_hit),
                num(p.frag_impulse),
                num(p.fragment_speed),
                p.frag_type as i32
            )
            .as_bytes(),
        );
        escape(&p.explode_particles, out);
        out.push(b' ');
        escape(&p.explode_sound, out);
        out.extend_from_slice(
            format!(
                " {} {} {} {}\n",
                num3(&p.light_color),
                num(p.light_range),
                num(p.light_time),
                num(p.wallmark_size)
            )
            .as_bytes(),
        );

        let mut hand = GrenadeThrow::new(&p);
        for _ in 0..16 {
            let what = next() % 4;
            let n = next();
            out.extend_from_slice(format!(" hand{what}").as_bytes());
            if what == 0 {
                out.extend_from_slice(
                    format!(" start {}", hand.start(n & 1 != 0) as i32).as_bytes(),
                );
            } else if what == 1 || what == 2 {
                hand.hold((n % 100) as f32 * 0.01);
            } else {
                let force = hand.release();
                let mut direction = [0.0f32; 3];
                let mut thrower = [0.0f32; 3];
                for v in &mut direction {
                    *v = ((next() % 21) as i32 - 10) as f32 * 0.1;
                }
                for v in &mut thrower {
                    *v = ((next() % 11) as i32 - 5) as f32;
                }
                let velocity = grenade_velocity(
                    &direction,
                    force,
                    if n & 1 != 0 { Some(&thrower) } else { None },
                );
                out.extend_from_slice(
                    format!(" thrown {} {}", num(force), num3(&velocity)).as_bytes(),
                );
            }
            out.extend_from_slice(
                format!(" {} {}\n", hand.active() as i32, num(hand.factor())).as_bytes(),
            );
        }
        let mut centre = [0.0f32; 3];
        for v in &mut centre {
            *v = ((next() % 201) as i32 - 100) as f32 * 0.1;
        }
        for k in 0..12 {
            let mut target = [0.0f32; 3];
            let reach = if k == 0 {
                0.0
            } else {
                (1 + next() % 30) as f32 * 0.01 * (p.blast_radius + 1.0) * 0.05 * k as f32
            };
            for i in 0..3 {
                target[i] = centre[i] + ((next() % 21) as i32 - 10) as f32 * 0.1 * reach;
            }
            let cover = ((next() % 16) as i32 - 2) as f32 * 0.1;
            let hit = grenade_blast(&p, &centre, &target, if k % 3 == 0 { 1.0 } else { cover });
            out.extend_from_slice(
                format!(
                    " blast {} {} {} {} {}\n",
                    num(hit.power),
                    num(hit.impulse),
                    num3(&hit.direction),
                    hit.kind as i32,
                    hit.any() as i32
                )
                .as_bytes(),
            );
        }
        let mut few = p.clone();
        if few.frags > 40 {
            few.frags = 40;
        }
        let frags = grenade_fragments(&few, &centre, 3, 11);
        out.extend_from_slice(format!(" fragments {}", frags.len()).as_bytes());
        let mut sum = 2166136261u32;
        for (i, shot) in frags.iter().enumerate() {
            if i < 2 {
                dump_shot(shot, out);
            }
            for value in shot.direction {
                sum = mix_float(sum, value);
            }
        }
        out.extend_from_slice(format!(" sum {sum}\n").as_bytes());
    }
}

fn dump_grenades(folder: &str) -> Vec<u8> {
    let system = Ini::load_file(&format!("{}/system.ltx", config_folder_of(folder)));
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    seed_game_random(12345);
    let mut out = Vec::new();
    dump_grenades_of(&system, &next, &mut out);
    out
}

fn dump_grenade_seed(seed_text: &str) -> Vec<u8> {
    let seed = seed_text.parse::<u32>().unwrap_or(0);
    let state = Cell::new(seed);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    const LINES: [&str; 21] = [
        "force_min",
        "force_const",
        "force_max",
        "force_grow_speed",
        "destroy_time",
        "blast",
        "blast_r",
        "blast_impulse",
        "frags",
        "frags_r",
        "frag_hit",
        "frag_hit_impulse",
        "fragment_speed",
        "hit_type_blast",
        "hit_type_frag",
        "up_throw_factor",
        "wm_size",
        "explode_particles",
        "snd_explode",
        "light_range",
        "light_time",
    ];
    // The light's colour as sscanf takes it: numbers and commas, cut short, spaced,
    // or words.
    const COLOURS: [&str; 8] = [
        "1.9,1.4,0.5",
        "1, 2,3",
        "0.5",
        "1 ,2,3",
        "abc",
        "",
        "0.25,0.5,x",
        " 1e1,-2,.5 rest",
    ];
    let count = 3 + next() % 6;
    let mut text = made_up_sections(&next, "g", count, &LINES, 2);
    for i in 0..count {
        text += &format!("[t{i}]:g{i}\n");
        if next() % 5 != 0 {
            text += &format!("force_min = {}\n", next() % 20);
        }
        if next() % 5 != 0 {
            text += &format!("destroy_time = {}\n", next() % 5000);
        }
        if next() % 2 == 0 {
            text += &format!("force_max = {}\n", 10 + next() % 40);
        }
        if next() % 2 == 0 {
            text += &format!("blast_r = {}\n", 1 + next() % 12);
        }
        if next() % 2 == 0 {
            text += &format!("frags = {}\n", next() % 30);
        }
        if next() % 2 == 0 {
            text += &format!("light_color = {}\n", COLOURS[(next() % 8) as usize]);
        }
    }
    seed_game_random(seed);
    let mut out = Vec::new();
    dump_grenades_of(&parse_made_up(&text), &next, &mut out);
    out
}

// ---- The player's hands (`game::player_hud`) ----

fn dump_hud_desc(d: &HudItemDesc, out: &mut Vec<u8>) {
    escape(&d.section, out);
    out.push(b' ');
    escape(&d.visual, out);
    // An anchor's number that fits no 32 bits is the platform's business: see `ms`.
    out.extend_from_slice(
        format!(
            " {} {}",
            d.monolithic as i32,
            if d.attach_place < -1_000_000 {
                "huge".to_string()
            } else {
                ms(i64::from(d.attach_place))
            }
        )
        .as_bytes(),
    );
    for m in &d.measures {
        out.extend_from_slice(
            format!(
                " | {} {} {} {}",
                num3(&m.hands_position),
                num3(&m.hands_orientation),
                num3(&m.item_position),
                num3(&m.item_orientation)
            )
            .as_bytes(),
        );
    }
    out.extend_from_slice(b" fire ");
    escape(&d.fire_bone, out);
    out.extend_from_slice(format!(" {} shell ", num3(&d.fire_point)).as_bytes());
    escape(&d.shell_bone, out);
    out.extend_from_slice(format!(" {}", num3(&d.shell_point)).as_bytes());
    for (key, name) in &d.anims {
        out.push(b' ');
        escape(key, out);
        out.push(b'=');
        escape(name, out);
    }
    out.push(b'\n');
}

fn dump_hud_state(hud: &PlayerHud, out: &mut Vec<u8>) {
    out.extend_from_slice(format!(" s{} ", hud.state() as i32).as_bytes());
    escape(hud.motion(), out);
    out.extend_from_slice(
        format!(
            " {} {}{}{} ",
            hud.motion_serial(),
            hud.ready() as i32,
            hud.visible() as i32,
            hud.motion_loops() as i32
        )
        .as_bytes(),
    );
    escape(
        hud.current()
            .map_or("-", |current| current.section.as_str()),
        out,
    );
    out.push(b'\n');
}

/// The hands of a config: their model and anchors, every item's hud section
/// described, then the hands through made-up doings (items taken in hand and
/// put away, reloads, shots, the clock, the walk) on their own and following an
/// actor.
fn dump_huds_of(system: &Rc<Ini>, next: &dyn Fn() -> u32, out: &mut Vec<u8>) {
    let catalogue = Rc::new(ItemCatalogue::new(Some(system.clone())));
    let mut hud = PlayerHud::new(Some(system.clone()), "actor_hud");
    out.extend_from_slice(b"hands ");
    escape(hud.hands_visual(), out);
    for anchor in hud.anchors() {
        out.push(b' ');
        escape(anchor, out);
    }
    out.push(b'\n');
    let mut pool: Vec<String> = Vec::new();
    for section in system.sections() {
        if let Some(d) = hud.describe_item(&section.name) {
            out.extend_from_slice(b"item ");
            escape(&section.name, out);
            out.push(b' ');
            dump_hud_desc(&d, out);
            if !hud
                .describe_item(&section.name)
                .is_some_and(|again| Rc::ptr_eq(&again, &d))
            {
                out.extend_from_slice(b"read twice\n");
            }
        } else if section.name.contains("hud")
            && let Some(plain) = hud.describe(&section.name)
        {
            out.extend_from_slice(b"hud ");
            dump_hud_desc(&plain, out);
        }
        if catalogue.get(&section.name).is_some() && pool.len() < 400 {
            pool.push(section.name.clone());
        }
    }
    let none = hud.measures(true);
    let variants = PlayerHud::motion_variants("a_b");
    out.extend_from_slice(
        format!(
            "none {} {} {}\n",
            num3(&none.hands_position),
            variants.len(),
            variants[8]
        )
        .as_bytes(),
    );
    if pool.is_empty() {
        return;
    }

    dump_hud_state(&hud, out);
    for _ in 0..200 {
        let what = next() % 12;
        let n = next();
        out.extend_from_slice(format!(" op{what}").as_bytes());
        if what == 0 || what == 1 {
            hud.set_item(
                catalogue
                    .get(&pool[(n % pool.len() as u32) as usize])
                    .as_deref(),
            );
        } else if what == 2 {
            hud.set_item(None);
        } else if what == 3 {
            hud.reload();
        } else if what == 4 {
            hud.shoot(n & 1 != 0);
        } else if what == 5 || what == 6 {
            hud.set_motion_length((n % 30) as f32 * 0.1 - 0.2);
        } else if what == 7 {
            let m = hud.measures(n & 1 != 0);
            out.extend_from_slice(
                format!(
                    " measures {} {}",
                    num3(&m.hands_position),
                    num3(&m.item_orientation)
                )
                .as_bytes(),
            );
        } else {
            hud.update((n % 20) as f32 * 0.1, n & 32 != 0, n & 64 != 0);
        }
        dump_hud_state(&hud, out);
    }

    // Following an actor with what the config's items give it.
    let mut actor = Actor::default();
    actor.new_game(&catalogue, None);
    let mut i = 0;
    while i < pool.len() && actor.inventory.count() < 12 {
        let info = catalogue.get(&pool[(i * 7) % pool.len()]);
        i += 1;
        let Some(info) = info.filter(|info| info.slot != NO_SLOT && info.kind != ItemKind::Ammo)
        else {
            continue;
        };
        actor.inventory.add(&info.section, true);
        if let Some(ammo) = info.ammo_classes.first() {
            actor.inventory.add_ammo(ammo, 40);
        }
    }
    let mut hands = PlayerHud::new(Some(system.clone()), "actor_hud");
    for _ in 0..150 {
        let what = next() % 8;
        let n = next();
        let mut frame = WeaponFrame::default();
        out.extend_from_slice(format!(" follow{what}").as_bytes());
        if what == 0 {
            actor.select_slot((n % 14) as i32);
        } else if what == 1 {
            out.extend_from_slice(format!(" start {}", actor.start_reload() as i32).as_bytes());
        } else if what == 2 {
            frame.shot_count = (n % 3) as i32;
        } else if what == 3 {
            frame.swing = true;
            frame.swing_second = n & 1 != 0;
        } else if what == 4
            && let Some(active) = actor.active_item()
        {
            active.borrow_mut().ammo = (n % 5) as i32;
        }
        hands.follow(&mut actor, &frame);
        if what >= 5 {
            hands.set_motion_length((n % 12) as f32 * 0.1);
            hands.update(((n >> 4) % 15) as f32 * 0.1, n & 256 != 0, n & 512 != 0);
        }
        let ammo = actor
            .active_item()
            .map_or(-1, |active| active.borrow().ammo);
        out.extend_from_slice(
            format!(
                " slot {} {} {}",
                actor.active_slot,
                actor.reloading() as i32,
                ammo
            )
            .as_bytes(),
        );
        dump_hud_state(&hands, out);
    }
}

fn dump_huds(folder: &str) -> Vec<u8> {
    let system = Rc::new(Ini::load_file(&format!(
        "{}/system.ltx",
        config_folder_of(folder)
    )));
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let mut out = Vec::new();
    dump_huds_of(&system, &next, &mut out);
    out
}

fn dump_hud_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    const LINES: [&str; 13] = [
        "attach_place_idx",
        "hands_position",
        "hands_orientation",
        "item_position",
        "item_orientation",
        "hands_position_16x9",
        "hands_orientation_16x9",
        "position",
        "orientation",
        "fire_bone",
        "fire_point",
        "shell_bone",
        "shell_point",
    ];
    const ANIMS: [&str; 10] = [
        "anm_show",
        "anm_hide",
        "anm_idle",
        "anm_idle_moving",
        "anm_idle_sprint",
        "anm_reload",
        "anm_shots",
        "anm_attack",
        "anm_attack2",
        "anm_bore",
    ];
    const CLASSES: [&str; 5] = ["WP_AK74", "WP_PM", "WP_KNIFE", "S_FOOD", "G_F1"];
    let mut text = String::new();
    if next() % 5 != 0 {
        text += "[actor_hud]\n";
        if next() % 4 != 0 {
            text += &format!(
                "visual = hands\\model{}\n",
                if next() % 2 == 0 { ".ogf" } else { "" }
            );
        }
        let anchors = next() % 4;
        for i in 0..anchors {
            text += &format!(
                "ancor_{} = bone{} ; which\n",
                if next() % 5 == 0 { i + 1 } else { i },
                i
            );
        }
    }
    let count = 3 + next() % 5;
    text += &made_up_sections(&next, "h", count, &LINES, 2);
    for i in 0..count {
        text += &format!("[k{i}_hud]:h{i}\n");
        let model = next() % 5;
        if model < 3 {
            text += &format!(
                "item_visual = dynamics\\w.{}\\model{}\n",
                i,
                [".ogf", "", ".x\\y"][model as usize]
            );
        } else if model == 3 {
            text += &format!("visual = whole{i}.ogf\n");
        }
        for anim in ANIMS {
            let how = next() % 5;
            if how == 0 {
                text += &format!("{} = m{}_{}, extra\n", anim, i, &anim[4..]);
            } else if how < 3 {
                text += &format!("{} = m{}_{}\n", anim, i, &anim[4..]);
            }
        }
        text += &format!("[item{i}]\ninv_grid_x = 1\n");
        text += &format!("class = {}\n", CLASSES[(next() % 5) as usize]);
        text += &format!(
            "slot = {}\nrpm = 600\nammo_mag_size = 10\nammo_class = rounds\n",
            next() % 4
        );
        let link = next() % 6;
        if link < 4 {
            text += &format!("hud = k{}_hud\n", next() % count);
        } else if link == 4 {
            text += "hud = nothing_hud\n";
        }
    }
    text += "[rounds]\nclass = AMMO_S\ninv_grid_x = 2\nbox_size = 30\n[inventory]\nmax_belt = 3\n";
    let mut out = Vec::new();
    dump_huds_of(&parse_made_up(&text), &next, &mut out);
    out
}

// ---- Characters (`game::characters`) ----

/// The characters and profiles the config's `[profiles]` files hold, each as
/// the library has it, who a profile's choice falls on, and the communities
/// with their relations.
fn dump_characters_of(
    system: &Ini,
    next: &dyn Fn() -> u32,
    read: &dyn Fn(&str) -> Option<String>,
    out: &mut Vec<u8>,
) {
    let mut library = CharacterLibrary::default();
    let loaded = library.load(system, read);
    out.extend_from_slice(format!("characters {} {}\n", loaded as i32, library.count()).as_bytes());
    // Their ids, from the files themselves (the library is asked by id).
    let mut ids: Vec<String> = Vec::new();
    let xml_read = |path: &str| read(path.strip_prefix("configs/").unwrap_or(path));
    for line in ["specific_characters_files", "files"] {
        if let Some(names) = system.read_string("profiles", line) {
            for i in 0..item_count(names, ',') {
                let mut xml = XmlReader::new();
                if !xml.load(&xml_read, "gameplay", &get_item(names, i, ','), false) {
                    continue;
                }
                let Some(root) = xml.root() else {
                    continue;
                };
                for node in &root.children {
                    if let Some(id) = node.attribute("id") {
                        ids.push(id.to_string());
                    }
                }
            }
        }
    }
    ids.push("nobody at all".to_string());
    for id in &ids {
        if let Some(c) = library.find(id) {
            out.extend_from_slice(b"character ");
            escape(&c.id, out);
            out.push(b' ');
            escape(&c.name, out);
            out.push(b' ');
            escape(&c.icon, out);
            out.push(b' ');
            escape(&c.community, out);
            out.extend_from_slice(format!(" {} {} ", c.rank, c.reputation).as_bytes());
            escape(&c.visual, out);
            out.extend_from_slice(
                format!(
                    " money {} {} {}{}{} bio {:08x} supplies {:08x} ",
                    c.money_min,
                    c.money_max,
                    c.money_infinite as i32,
                    c.no_random as i32,
                    c.default_for_community as i32,
                    crc32(&to_game_bytes(&c.bio)),
                    crc32(&to_game_bytes(&c.supplies))
                )
                .as_bytes(),
            );
            escape(&c.start_dialog, out);
            out.push(b' ');
            escape(&c.terrain_section, out);
            out.push(b' ');
            escape(&c.sound_config, out);
            out.push(b' ');
            escape(&c.npc_config, out);
            out.extend_from_slice(b" classes");
            for name in &c.classes {
                out.push(b' ');
                escape(name, out);
            }
            out.extend_from_slice(b" dialogs");
            for name in &c.actor_dialogs {
                out.push(b' ');
                escape(name, out);
            }
            out.push(b'\n');
        }
        if let Some(p) = library.profile(id) {
            out.extend_from_slice(b"profile ");
            escape(&p.id, out);
            out.push(b' ');
            escape(&p.specific_character, out);
            out.push(b' ');
            escape(&p.character_class, out);
            out.extend_from_slice(format!(" {} {}\n", p.rank, p.reputation).as_bytes());
        }
        let salt = next();
        out.extend_from_slice(b" pick ");
        escape(&library.pick(id, None, None), out);
        out.push(b' ');
        escape(
            &library.pick(
                id,
                Some(&|who: &str| {
                    (who.chars().count() as u32)
                        .wrapping_add(salt)
                        .is_multiple_of(3)
                }),
                Some(&|_n: i32| (salt % 7) as i32 - 1),
            ),
            out,
        );
        out.push(b' ');
        escape(
            &library.pick(
                id,
                Some(&|who: &str| {
                    (who.chars().count() as u32)
                        .wrapping_add(salt)
                        .is_multiple_of(2)
                }),
                Some(&|n: i32| (salt % n as u32) as i32),
            ),
            out,
        );
        out.push(b'\n');
    }
    let mut communities = Communities::default();
    out.extend_from_slice(format!("communities {}\n", communities.load(system) as i32).as_bytes());
    for i in -1..40 {
        let name = communities.name(i).to_string();
        if name.is_empty() {
            continue;
        }
        out.extend_from_slice(format!(" community {i} ").as_bytes());
        escape(&name, out);
        out.extend_from_slice(
            format!(
                " {} {}",
                communities.index(&name),
                communities.index(&format!(" {name}"))
            )
            .as_bytes(),
        );
        for j in -1..40 {
            if communities.relation(i, j) != 0 {
                out.extend_from_slice(format!(" {}:{}", j, communities.relation(i, j)).as_bytes());
            }
        }
        out.push(b'\n');
    }
    communities.set_relation(3, 4, 77);
    out.extend_from_slice(
        format!(
            " set {} {}\n",
            communities.relation(3, 4),
            communities.relation(4, 3)
        )
        .as_bytes(),
    );
}

fn dump_characters(folder: &str) -> Vec<u8> {
    let configs = config_folder_of(folder);
    let system = Ini::load_file(&format!("{configs}/system.ltx"));
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let read = |path: &str| {
        std::fs::read(format!("{}/{}", configs, path.replace('\\', "/")))
            .ok()
            .map(|bytes| from_game_bytes(&bytes))
    };
    let mut out = Vec::new();
    dump_characters_of(&system, &next, &read, &mut out);
    out
}

fn dump_character_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    const CLASSES: [&str; 4] = ["sim_novice", "Sim_Veteran", "trader", ""];
    const NUMBERS: [&str; 8] = ["0", "5", "12", "40", "-20", "x", "", " 7 "];
    const COMMUNITIES: [&str; 5] = ["stalker", "Bandit", "dolg", "monolith", "army "];
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    // Two files of characters, one of profiles; a name in the lists that is no
    // file.
    for f in 0..2 {
        let mut xml = String::from("<xml>\n");
        let count = next() % 9;
        for _ in 0..count {
            let n = next();
            xml += if n % 11 == 0 {
                "<other"
            } else {
                "<specific_character"
            };
            if n % 13 != 0 {
                xml += &format!(" id=\"c{}\"", (n >> 4) % 12);
            }
            if (n >> 8) % 5 == 0 {
                xml += " no_random=\"1\"";
            }
            if (n >> 11) % 4 == 0 {
                xml += &format!(
                    " team_default=\"{}\"",
                    if (n >> 13) % 4 == 0 { "2" } else { "1" }
                );
            }
            xml += ">";
            let parts = next();
            let more = next();
            for k in 0..parts % 3 {
                xml += &format!(
                    "<class>{}</class>",
                    CLASSES[((parts >> (4 + 2 * k)) % 4) as usize]
                );
            }
            if (parts >> 10) % 3 != 0 {
                xml += &format!("<rank>{}</rank>", NUMBERS[((parts >> 12) % 8) as usize]);
            }
            if (parts >> 15) % 3 != 0 {
                xml += &format!(
                    "<reputation>{}</reputation>",
                    NUMBERS[((parts >> 17) % 8) as usize]
                );
            }
            if (parts >> 20) % 3 != 0 {
                xml += &format!(
                    "<community>{}</community>",
                    COMMUNITIES[((parts >> 21) % 5) as usize]
                );
            }
            if more % 2 == 0 {
                xml += &format!("<name>st_{}</name>", more % 50);
            }
            if (more >> 1) % 3 == 0 {
                xml += &format!("<icon>ui_{}</icon>", more % 9);
            }
            if (more >> 3) % 3 == 0 {
                xml += &format!(
                    "<visual>actors\\v{}</visual><bio>born &amp; raised</bio>",
                    more % 9
                );
            }
            if (more >> 5) % 3 == 0 {
                xml += "<supplies>[spawn] \\n med = 2 \\\\n odd \\n</supplies>";
            }
            if (more >> 7) % 3 == 0 {
                xml += &format!(
                    "<money min=\"{}\" max=\"{}\" infinitive=\"{}\"/>",
                    NUMBERS[((more >> 9) % 8) as usize],
                    NUMBERS[((more >> 12) % 8) as usize],
                    if (more >> 15) % 2 == 0 { "0" } else { "1" }
                );
            }
            if (more >> 16) % 3 == 0 {
                xml += "<start_dialog>hello</start_dialog><actor_dialog>a</actor_dialog><actor_dialog>b</actor_dialog>";
            }
            if (more >> 18) % 4 == 0 {
                xml += "<terrain_sect>t</terrain_sect><snd_config>s</snd_config><npc_config>n</npc_config>";
            }
            xml += if n % 11 == 0 {
                "</other>\n"
            } else {
                "</specific_character>\n"
            };
        }
        xml += "</xml>";
        files.insert(format!("gameplay/chars{f}.xml"), xml);
    }
    let mut profiles = String::from("<xml>\n");
    let count = next() % 8;
    for _ in 0..count {
        let n = next();
        profiles += "<character";
        if n % 9 != 0 {
            profiles += &format!(" id=\"p{}\"", (n >> 4) % 6);
        }
        profiles += ">";
        if (n >> 8) % 4 == 0 {
            profiles += &format!(
                "<specific_character>c{}</specific_character>",
                (n >> 10) % 12
            );
        }
        if (n >> 14) % 3 != 0 {
            profiles += &format!("<class>{}</class>", CLASSES[((n >> 16) % 4) as usize]);
        }
        if (n >> 18) % 2 == 0 {
            profiles += &format!("<rank>{}</rank>", NUMBERS[((n >> 19) % 8) as usize]);
        }
        if (n >> 22) % 2 == 0 {
            profiles += &format!(
                "<reputation>{}</reputation>",
                NUMBERS[((n >> 20) % 8) as usize]
            );
        }
        profiles += "</character>\n";
    }
    files.insert("gameplay/profiles.xml".to_string(), profiles + "</xml>");
    let mut text = String::new();
    if next() % 8 != 0 {
        text += "[profiles]\n";
        if next() % 8 != 0 {
            text += if next() % 3 == 0 {
                "specific_characters_files = chars0\n"
            } else {
                "specific_characters_files = chars0, missing , chars1.xml, chars0\n"
            };
        }
        if next() % 8 != 0 {
            text += "files = profiles\n";
        }
    }
    if next() % 6 != 0 {
        text += "[game_relations]\n";
        let shape = next() % 5;
        text += match shape {
            0 => "communities\n",
            1 => "communities = stalker, 0, bandit, 1, dolg\n",
            2 => "communities = Stalker , 5, bandit, 2, dolg, x, army, 2\n",
            _ => "communities = stalker, 0, bandit, 1, dolg, 2, monolith, 3\n",
        };
        text += "[communities_relations]\n";
        for name in ["stalker", "bandit", "dolg", "monolith", "army"] {
            if next() % 4 == 0 {
                continue;
            }
            text += &format!("{name} =");
            let entries = next() % 6;
            for k in 0..entries {
                text += &format!(
                    "{}{}",
                    if k != 0 { ", " } else { " " },
                    (next() % 4001) as i32 - 2000
                );
            }
            text += "\n";
        }
    }
    let read = |path: &str| files.get(path).cloned();
    let mut out = Vec::new();
    dump_characters_of(&parse_made_up(&text), &next, &read, &mut out);
    out
}

// ---- Info portions, dialogs and the talk (`game::dialog`) ----

fn crc_number(text: &str) -> u32 {
    crc32(&to_game_bytes(text))
}

fn dump_names(label: &str, names: &[String], out: &mut Vec<u8>) {
    if names.is_empty() {
        return;
    }
    out.extend_from_slice(format!(" {label}").as_bytes());
    for name in names {
        out.push(b' ');
        escape(name, out);
    }
}

fn dump_dialog_script(s: &DialogScript, out: &mut Vec<u8>) {
    dump_names("pre", &s.preconditions, out);
    dump_names("act", &s.actions, out);
    dump_names("has", &s.has_info, out);
    dump_names("hasnt", &s.dont_has_info, out);
    dump_names("give", &s.give_info, out);
    dump_names("take", &s.disable_info, out);
    if !s.script_text.is_empty() {
        out.extend_from_slice(b" text ");
        escape(&s.script_text, out);
    }
}

/// The game and its scripts as a dialog sees them, answering by what they are
/// asked (and by the made-up numbers), and writing down every call.
struct DumpDialogHost<'a> {
    next: &'a dyn Fn() -> u32,
    portions: &'a InfoPortionLibrary,
    log: Vec<u8>,
    known: BTreeSet<String>,
    talk: Option<TalkSignals>,
    salt: u32,
}

impl DialogHost for DumpDialogHost<'_> {
    fn has_info(&mut self, info: &str) -> bool {
        self.known.contains(info)
    }

    fn transfer_info(&mut self, info: &str, give: bool) {
        self.log.extend_from_slice(if give { b" +" } else { b" -" });
        escape(info, &mut self.log);
        if give {
            self.known.insert(info.to_string());
        } else {
            self.known.remove(info);
        }
    }

    fn precondition(
        &mut self,
        function: &str,
        speaker1: u16,
        speaker2: u16,
        dialog: &str,
        phrase: &str,
        next_phrase: &str,
    ) -> bool {
        let holds = !crc_number(&format!("{function}{phrase}{next_phrase}"))
            .wrapping_add(self.salt)
            .is_multiple_of(4);
        self.log.extend_from_slice(b" pre(");
        escape(function, &mut self.log);
        self.log
            .extend_from_slice(format!(",{speaker1},{speaker2},").as_bytes());
        escape(dialog, &mut self.log);
        self.log.push(b',');
        escape(phrase, &mut self.log);
        self.log.push(b',');
        escape(next_phrase, &mut self.log);
        self.log
            .extend_from_slice(format!(")={}", holds as i32).as_bytes());
        holds
    }

    fn action(&mut self, function: &str, speaker1: u16, speaker2: u16, dialog: &str, phrase: &str) {
        self.log.extend_from_slice(b" act(");
        escape(function, &mut self.log);
        self.log
            .extend_from_slice(format!(",{speaker1},{speaker2},").as_bytes());
        escape(dialog, &mut self.log);
        self.log.push(b',');
        escape(phrase, &mut self.log);
        self.log.push(b')');
        let Some(talk) = &self.talk else {
            return;
        };
        let what = crc_number(function).wrapping_add(self.salt) % 12;
        if what == 0 {
            self.log.extend_from_slice(b" stops");
            talk.borrow_mut().push(TalkSignal::Stop);
        } else if what == 1 {
            talk.borrow_mut().push(TalkSignal::IconedMessage {
                caption: "given".to_string(),
                text: function.to_string(),
                texture: "ui_icon".to_string(),
                texture_rect: if self.salt.is_multiple_of(2) {
                    Some([1.0, 2.0, 3.0, 4.0])
                } else {
                    None
                },
                template_name: if self.salt.is_multiple_of(3) {
                    ""
                } else {
                    "own_template"
                }
                .to_string(),
            });
        } else if what == 2 {
            talk.borrow_mut().push(TalkSignal::NeedUpdateQuestions);
        }
    }

    fn phrase_text(&mut self, function: &str, speaker: u16, dialog: &str, phrase: &str) -> String {
        if crc_number(function)
            .wrapping_add(self.salt)
            .is_multiple_of(9)
        {
            return String::new();
        }
        format!("{function}:{speaker}:{dialog}:{phrase}")
    }

    fn script_text(
        &mut self,
        function: &str,
        speaker1: u16,
        speaker2: u16,
        _dialog: &str,
        phrase: &str,
    ) -> String {
        format!("{function}/{speaker1}/{speaker2}/{phrase}")
    }

    fn init_dialog(&mut self, function: &str, dialog: &mut DialogData) {
        self.log.extend_from_slice(b" init(");
        escape(function, &mut self.log);
        self.log.push(b')');
        let shape = crc_number(function);
        if shape.is_multiple_of(7) {
            return; // A function that adds nothing.
        }
        dialog.add_phrase("init_0", "0", "", NO_GOODWILL);
        if let Some(answer) = dialog.add_phrase("", "1", "0", (shape % 5) as i32 * 10) {
            answer.script.add_give_info("init_told");
            answer.script.set_script_text(if shape.is_multiple_of(3) {
                "scripts.text"
            } else {
                ""
            });
        }
        if let Some(other) = dialog.add_phrase("init_2", "2", "0", 5) {
            other.script.add_dont_has_info("init_told");
        }
        dialog.add_phrase("again", "1", "2", 99);
        if let Some(last) = dialog.add_phrase("init_3", "3", "1", NO_GOODWILL) {
            last.finalizer = true;
            last.script.add_action("scripts.bye");
            last.script.add_precondition(if shape.is_multiple_of(2) {
                "scripts.may"
            } else {
                ""
            });
            last.script.add_has_info("init_told");
            last.script.add_disable_info("init_told");
        }
        dialog.add_phrase("nowhere", "4", "9", 1);
    }

    fn actor_info_dialogs(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        for info in &self.known {
            if let Some(p) = self.portions.find(info) {
                out.extend(p.dialogs.iter().cloned());
            }
        }
        out
    }

    fn attitude(&mut self, from: u16, to: u16) -> i32 {
        (self
            .salt
            .wrapping_add(u32::from(from))
            .wrapping_add(u32::from(to))
            % 60) as i32
            - 20
    }

    fn random(&mut self, _n: i32) -> i32 {
        ((self.next)() % 5) as i32 - 1
    }

    fn error(&mut self, message: &str) {
        self.log.extend_from_slice(b" error(");
        escape(message, &mut self.log);
        self.log.push(b')');
    }
}

/// The info portions and dialogs the config's files hold, each as read (its
/// phrases from the file or from its init function), then made-up talks: who
/// opens, what the actor may ask, what is answered, what the scripts are asked
/// on the way.
fn dump_dialogs_of(
    system: &Ini,
    next: &dyn Fn() -> u32,
    read: &dyn Fn(&str) -> Option<String>,
    out: &mut Vec<u8>,
) {
    let mut portions = InfoPortionLibrary::default();
    let loaded = portions.load(system, read);
    out.extend_from_slice(format!("portions {} {}\n", loaded as i32, portions.count()).as_bytes());
    let mut infos: Vec<String> = Vec::new();
    let xml_read = |path: &str| read(path.strip_prefix("configs/").unwrap_or(path));
    if let Some(names) = system.read_string("info_portions", "files") {
        for i in 0..item_count(names, ',') {
            let mut xml = XmlReader::new();
            if !xml.load(&xml_read, "gameplay", &get_item(names, i, ','), false) {
                continue;
            }
            let Some(root) = xml.root() else {
                continue;
            };
            for node in &root.children {
                if let Some(id) = node.attribute("id") {
                    infos.push(id.to_string());
                }
            }
        }
    }
    infos.push("never written".to_string());
    for id in &infos {
        if let Some(p) = portions.find(id) {
            if p.dialogs.is_empty()
                && p.disables.is_empty()
                && p.tasks.is_empty()
                && p.articles.is_empty()
                && p.articles_disable.is_empty()
                && p.actions.is_empty()
            {
                continue;
            }
            out.extend_from_slice(b"portion ");
            escape(&p.id, out);
            dump_names("dialogs", &p.dialogs, out);
            dump_names("disables", &p.disables, out);
            dump_names("tasks", &p.tasks, out);
            dump_names("articles", &p.articles, out);
            dump_names("articles_off", &p.articles_disable, out);
            dump_names("actions", &p.actions, out);
            out.push(b'\n');
        }
    }

    let mut host = DumpDialogHost {
        next,
        portions: &portions,
        log: Vec::new(),
        known: BTreeSet::new(),
        talk: None,
        salt: 0,
    };
    let mut library = DialogLibrary::default();
    let dialogs_loaded = library.load(system, read);
    let ids = library.ids();
    out.extend_from_slice(
        format!(
            "dialogs {} {} {} {}{}\n",
            dialogs_loaded as i32,
            library.count(),
            ids.len(),
            library.has("hello_dialog") as i32,
            library.has("no such dialog") as i32
        )
        .as_bytes(),
    );
    for id in &ids {
        let data = library.get(id, &mut host);
        out.extend_from_slice(b"dialog ");
        escape(id, out);
        let Some(data) = data else {
            out.extend_from_slice(b" none\n");
            continue;
        };
        {
            let data = data.borrow();
            out.push(b' ');
            escape(&data.caption, out);
            out.extend_from_slice(
                format!(" {} phrases {}", data.priority, data.phrase_count()).as_bytes(),
            );
            dump_dialog_script(&data.script, out);
            out.extend_from_slice(b" |");
            out.append(&mut host.log);
            out.push(b'\n');
            for i in 0..data.phrase_count() {
                let p = data.phrase_at(i);
                out.extend_from_slice(b" phrase ");
                escape(&p.id, out);
                out.push(b' ');
                escape(&p.text, out);
                out.push(b' ');
                escape(&p.script_text_id, out);
                out.extend_from_slice(
                    format!(
                        " {} {}{}",
                        p.goodwill,
                        p.finalizer as i32,
                        p.is_dummy() as i32
                    )
                    .as_bytes(),
                );
                dump_dialog_script(&p.script, out);
                dump_names("next", &p.next, out);
                out.push(b'\n');
            }
        }
        if !library
            .get(id, &mut host)
            .is_some_and(|again| Rc::ptr_eq(&again, &data))
        {
            out.extend_from_slice(b" built twice\n");
        }
    }
    out.extend_from_slice(
        format!(
            "missing {}\n",
            library.get("no such dialog", &mut host).is_some() as i32
        )
        .as_bytes(),
    );
    if ids.is_empty() {
        return;
    }

    let talks = ids.len().min(80);
    for t in 0..talks {
        host.salt = next();
        host.known.clear();
        let knows = next() % 6;
        for _ in 0..knows {
            host.known
                .insert(infos[(next() % infos.len() as u32) as usize].clone());
        }
        let starts = next();
        let start = match starts % 4 {
            0 => String::new(),
            1 => "no such dialog".to_string(),
            _ => ids[((starts >> 2) % ids.len() as u32) as usize].clone(),
        };
        let mut own: Vec<String> = Vec::new();
        let owns = next() % 5;
        for _ in 0..owns {
            own.push(ids[(next() % ids.len() as u32) as usize].clone());
        }
        own.push(ids[t % ids.len()].clone());
        if starts % 16 == 5 {
            library.reset();
        }
        let mut talk = Talk::new();
        host.talk = Some(talk.signals());
        let (actor, partner) = (0u16, (100 + t) as u16);
        talk.start(&mut library, &mut host, actor, partner, &start, own);
        out.extend_from_slice(format!("talk {t} ").as_bytes());
        escape(&start, out);
        out.extend_from_slice(b" |");
        out.append(&mut host.log);
        out.push(b'\n');
        let mut said = 0;
        for _ in 0..14 {
            out.extend_from_slice(
                format!(
                    " state {}{} ",
                    talk.active() as i32,
                    talk.topic_mode() as i32
                )
                .as_bytes(),
            );
            match talk.current() {
                None => escape("-", out),
                Some(current) => {
                    let current = current.borrow();
                    escape(&current.id(), out);
                    out.extend_from_slice(
                        format!(
                            " {} {} {} {}{} ",
                            current.first_speaker(),
                            current.second_speaker(),
                            current.current_speaker(),
                            current.is_finished() as i32,
                            current.is_inited() as i32
                        )
                        .as_bytes(),
                    );
                    escape(current.last_phrase(), out);
                }
            }
            out.push(b'\n');
            while said < talk.answers().len() {
                let a = &talk.answers()[said];
                out.extend_from_slice(
                    format!(
                        "  said {} {}{} ",
                        a.speaker, a.actor as i32, a.iconed as i32
                    )
                    .as_bytes(),
                );
                escape(&a.text, out);
                if a.iconed {
                    out.push(b' ');
                    escape(&a.caption, out);
                    out.push(b' ');
                    escape(&a.texture, out);
                    out.push(b' ');
                    escape(&a.template_name, out);
                    out.extend_from_slice(
                        format!(" {} {}", num(a.texture_rect[0]), num(a.texture_rect[3]))
                            .as_bytes(),
                    );
                }
                out.push(b'\n');
                said += 1;
            }
            for q in talk.questions() {
                out.extend_from_slice(b"  ask ");
                escape(&q.id, out);
                out.push(b' ');
                escape(&q.text, out);
                out.extend_from_slice(format!(" {} {}\n", q.number, q.finalizer as i32).as_bytes());
            }
            if !talk.active() || talk.questions().is_empty() {
                break;
            }
            let pick = next();
            let question = if pick.is_multiple_of(11) {
                "not offered".to_string()
            } else {
                talk.questions()[((pick >> 4) % talk.questions().len() as u32) as usize]
                    .id
                    .clone()
            };
            if pick.is_multiple_of(13) {
                talk.need_update_questions();
            }
            let asked = talk.ask(&mut host, &question);
            out.extend_from_slice(b" asked ");
            escape(&question, out);
            out.extend_from_slice(format!(" {} |", asked as i32).as_bytes());
            out.append(&mut host.log);
            out.push(b'\n');
            if pick.is_multiple_of(7) && talk.active() {
                talk.add_iconed_message("", "money", "ui_money", Some(&[0.5, 0.0, 0.0, 9.0]), "");
            }
            talk.update(&mut library, &mut host);
            out.extend_from_slice(b" updated |");
            out.append(&mut host.log);
            out.push(b'\n');
        }
        host.talk = None;
    }
}

fn dump_dialogs(folder: &str) -> Vec<u8> {
    let configs = config_folder_of(folder);
    let system = Ini::load_file(&format!("{configs}/system.ltx"));
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let read = |path: &str| {
        std::fs::read(format!("{}/{}", configs, path.replace('\\', "/")))
            .ok()
            .map(|bytes| from_game_bytes(&bytes))
    };
    let mut out = Vec::new();
    dump_dialogs_of(&system, &next, &read, &mut out);
    out
}

// ---- The talk window (`Ui/UiTalk`) ----

fn dump_collect_named(w: &Wnd, name: &str, found: &mut Vec<Wnd>) {
    if w.window_name() == name {
        found.push(w.clone());
    }
    for child in w.children() {
        dump_collect_named(&child, name, found);
    }
}

/// The game's talk with the library and host it runs on, for the window.
struct DumpTalkSession {
    talk: RefCell<Talk>,
    library: Rc<RefCell<DialogLibrary>>,
    host: Rc<RefCell<DumpDialogHost<'static>>>,
}

impl TalkSession for DumpTalkSession {
    fn active(&self) -> bool {
        self.talk.borrow().active()
    }
    fn update(&self) {
        self.talk
            .borrow_mut()
            .update(&mut self.library.borrow_mut(), &mut *self.host.borrow_mut());
    }
    fn ask(&self, question_id: &str) {
        self.talk
            .borrow_mut()
            .ask(&mut *self.host.borrow_mut(), question_id);
    }
    fn answers(&self) -> Vec<TalkAnswer> {
        self.talk.borrow().answers().to_vec()
    }
    fn questions(&self) -> Vec<TalkQuestion> {
        self.talk.borrow().questions().to_vec()
    }
}

/// The talk window made from the context's talk.xml, over talks of the game's
/// dialogs: phrases clicked and picked by number, the exit and trade buttons,
/// Escape, messages with icons.
fn dump_talk_wnd_of(
    ctx: &UiRef,
    system: &Ini,
    next: &'static dyn Fn() -> u32,
    read: &dyn Fn(&str) -> Option<String>,
    out: &Rc<RefCell<Vec<u8>>>,
) {
    let say = |text: &str| out.borrow_mut().extend_from_slice(text.as_bytes());
    let mut portions = InfoPortionLibrary::default();
    portions.load(system, read);
    let portions: &'static InfoPortionLibrary = Box::leak(Box::new(portions));
    let infos = ["i0", "i1", "i2", "i3", "init_told", "i5", "never written"];
    let host = Rc::new(RefCell::new(DumpDialogHost {
        next,
        portions,
        log: Vec::new(),
        known: BTreeSet::new(),
        talk: None,
        salt: 0,
    }));
    let library = Rc::new(RefCell::new(DialogLibrary::default()));
    let loaded = library.borrow_mut().load(system, read);
    let ids = library.borrow().ids();
    let wnd: Wnd = TalkWnd::new();
    let ok = wnd.init_talk();
    let mut tree = String::new();
    dump_tree_of(&*wnd, 0, &mut tree);
    say(&format!(
        "init {} dialogs {} {}\n{}",
        ok as i32,
        loaded as i32,
        ids.len(),
        tree
    ));
    let stopped = Rc::new(Cell::new(false));
    {
        let (o, s) = (out.clone(), stopped.clone());
        *wnd.tw().on_stop.borrow_mut() = Some(Rc::new(move || {
            o.borrow_mut().extend_from_slice(b"  stop\n");
            s.set(true);
        }));
        let o = out.clone();
        *wnd.tw().on_trade.borrow_mut() = Some(Rc::new(move || {
            o.borrow_mut().extend_from_slice(b"  trade\n")
        }));
        let o = out.clone();
        *wnd.tw().on_phrase.borrow_mut() = Some(Rc::new(move |id: &str, actor: bool| {
            let mut line = b"  phrase ".to_vec();
            escape(id, &mut line);
            line.extend_from_slice(format!(" {}\n", actor as i32).as_bytes());
            o.borrow_mut().extend_from_slice(&line);
        }));
    }
    let report = || {
        ctx.borrow_mut().time_ms += 100;
        wnd.update();
        ctx.borrow_mut().draw.clear();
        wnd.draw();
        let mut tree = String::new();
        dump_tree_of(&*wnd, 0, &mut tree);
        let (count, hash) = {
            let ui = ctx.borrow();
            (ui.draw.quads.len(), hash_quads(&ui.draw.quads))
        };
        say(&format!(
            " quads {} {} tree {:08x} questions {} answers {} |",
            count,
            hash,
            crc32(&to_game_bytes(&tree)),
            wnd.question_count(),
            wnd.answer_count()
        ));
        let mut log = std::mem::take(&mut host.borrow_mut().log);
        out.borrow_mut().append(&mut log);
        say("\n");
    };
    let talks = ids.len().min(30);
    for t in 0..talks {
        host.borrow_mut().salt = next();
        host.borrow_mut().known.clear();
        let knows = next() % 6;
        for _ in 0..knows {
            let info = infos[(next() % 7) as usize].to_string();
            host.borrow_mut().known.insert(info);
        }
        let starts = next();
        let start = match starts % 4 {
            0 => String::new(),
            1 => "no such dialog".to_string(),
            _ => ids[((starts >> 2) % ids.len() as u32) as usize].clone(),
        };
        let mut own: Vec<String> = Vec::new();
        let owns = next() % 5;
        for _ in 0..owns {
            own.push(ids[(next() % ids.len() as u32) as usize].clone());
        }
        own.push(ids[t % ids.len()].clone());
        let session = Rc::new(DumpTalkSession {
            talk: RefCell::new(Talk::new()),
            library: library.clone(),
            host: host.clone(),
        });
        host.borrow_mut().talk = Some(session.talk.borrow().signals());
        session.talk.borrow_mut().start(
            &mut library.borrow_mut(),
            &mut *host.borrow_mut(),
            0,
            (100 + t) as u16,
            &start,
            own,
        );
        let mut line = format!("talk {t} ").into_bytes();
        escape(&start, &mut line);
        line.extend_from_slice(b" |");
        line.append(&mut host.borrow_mut().log);
        line.push(b'\n');
        out.borrow_mut().extend_from_slice(&line);
        stopped.set(false);
        wnd.set_talk(
            Some(session.clone()),
            "Me",
            "Them",
            (starts >> 8).is_multiple_of(4),
            (starts >> 10).is_multiple_of(2),
        );
        report();
        let mut step = 0;
        while step < 10 && !stopped.get() {
            let pick = next();
            let what = pick % 8;
            say(&format!(" step {} {}\n", step, what));
            if what < 3 {
                // A phrase clicked.
                let mut buttons: Vec<Wnd> = Vec::new();
                dump_collect_named(&wnd, "question_item:content_text", &mut buttons);
                if !buttons.is_empty() {
                    wnd.send_message(
                        Some(&*buttons[(pick >> 4) as usize % buttons.len()]),
                        ui_msg::BUTTON_CLICKED,
                        None,
                    );
                }
            } else if what == 3 {
                let handled = wnd
                    .on_keyboard_action(2 + ((pick >> 4) % 10) as i32, ui_msg::WINDOW_KEY_PRESSED);
                say(&format!("  key {}\n", handled as i32));
            } else if what == 4 {
                if (pick >> 4).is_multiple_of(3) {
                    let handled = wnd.on_keyboard_action(
                        1,
                        if !(pick >> 6).is_multiple_of(2) {
                            ui_msg::WINDOW_KEY_PRESSED
                        } else {
                            ui_msg::WINDOW_KEY_RELEASED
                        },
                    );
                    say(&format!("  escape {}\n", handled as i32));
                }
            } else if what == 5 {
                if let Some(button) = wnd.find_child(if (pick >> 4).is_multiple_of(2) {
                    "button"
                } else {
                    "button_exit"
                }) {
                    wnd.send_message(Some(&*button), ui_msg::BUTTON_CLICKED, None);
                }
            } else if what == 6 {
                if session.talk.borrow().active() {
                    let rect = [
                        0.5f32,
                        0.0,
                        0.0,
                        if (pick >> 8).is_multiple_of(2) {
                            9.0
                        } else {
                            0.0
                        },
                    ];
                    session.talk.borrow_mut().add_iconed_message(
                        if (pick >> 4).is_multiple_of(2) {
                            ""
                        } else {
                            "st_ok"
                        },
                        "money",
                        if (pick >> 7).is_multiple_of(2) {
                            "ui_money"
                        } else {
                            ""
                        },
                        Some(&rect),
                        if (pick >> 5).is_multiple_of(3) {
                            "iconed_answer_item"
                        } else if (pick >> 5) % 3 == 1 {
                            ""
                        } else {
                            "no_such_template"
                        },
                    );
                }
            } else {
                session.talk.borrow_mut().need_update_questions();
            }
            report();
            step += 1;
        }
        wnd.set_talk(None, "", "", false, false);
        host.borrow_mut().talk = None;
    }
    let warnings: Vec<String> = ctx.borrow().warnings().to_vec();
    for w in warnings {
        say(&format!("warning {}\n", w));
    }
    window_destroy(&*wnd);
}

fn dump_talk_wnds(folder: &str) -> Vec<u8> {
    let configs = config_folder_of(folder);
    let system = Ini::load_file(&format!("{configs}/system.ltx"));
    let state: &'static Cell<u32> = Box::leak(Box::new(Cell::new(12345u32)));
    let next: &'static dyn Fn() -> u32 = Box::leak(Box::new(move || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    }));
    let read = |path: &str| {
        std::fs::read(format!("{}/{}", configs, path.replace('\\', "/")))
            .ok()
            .map(|bytes| from_game_bytes(&bytes))
    };
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_game_files(folder), 1024.0, 768.0);
    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    dump_talk_wnd_of(&ctx, &system, next, &read, &out);

    out.borrow().clone()
}

/// The talk window over a made-up game's dialogs (dump_dialog_seed_with's) and
/// a made-up talk.xml.
fn dump_talk_wnd_made_up(
    system: &Ini,
    next: &'static dyn Fn() -> u32,
    read: &dyn Fn(&str) -> Option<String>,
) -> Vec<u8> {
    let mut more: BTreeMap<String, String> = BTreeMap::new();
    let tb = next();
    let tw = next();
    let mut layout = String::from("<w>");
    if !tb.is_multiple_of(4) {
        layout += "<main x=\"100\" y=\"50\" width=\"800\" height=\"650\"/>";
    }
    if !(tb >> 2).is_multiple_of(4) {
        layout += "<top_background x=\"0\" y=\"0\" width=\"800\" height=\"400\"><texture>box</texture></top_background>";
    }
    if !(tb >> 4).is_multiple_of(4) {
        layout += "<frame_top x=\"10\" y=\"10\" width=\"780\" height=\"380\"/>";
    }
    if !(tb >> 6).is_multiple_of(4) {
        layout += "<frame_bottom x=\"10\" y=\"400\" width=\"780\" height=\"200\"/>";
    }
    if !(tb >> 8).is_multiple_of(4) {
        layout += "<frame_line_window x=\"12\" y=\"12\" width=\"776\" height=\"376\" vertical=\"1\"><texture>ln</texture></frame_line_window><frame_line_window x=\"12\" y=\"402\" width=\"776\" height=\"196\" vertical=\"1\"><texture>ln</texture></frame_line_window>";
    }
    if !(tb >> 10).is_multiple_of(4) {
        layout += "<answers_list x=\"5\" y=\"5\" width=\"760\" height=\"360\" always_show_scroll=\"1\" vert_interval=\"2\"/>";
    }
    if !(tb >> 12).is_multiple_of(4) {
        layout += "<questions_list x=\"5\" y=\"5\" width=\"760\" height=\"180\" always_show_scroll=\"0\"/>";
    }
    if !(tb >> 14).is_multiple_of(4) {
        layout += "<button x=\"600\" y=\"610\" width=\"80\" height=\"20\"><texture>btn</texture><text>st_ok</text></button>";
    }
    if !(tb >> 16).is_multiple_of(4) {
        layout += "<button_exit x=\"700\" y=\"610\" width=\"80\" height=\"20\"><texture>btn</texture></button_exit>";
    }
    if !(tb >> 18).is_multiple_of(4) {
        layout += "<actor_answer_item x=\"0\" y=\"0\" width=\"700\" height=\"20\" min_height=\"18\" bottom_footer=\"4\"><name_caption x=\"0\" y=\"0\" width=\"100\" height=\"16\"><text font=\"letterica16\" color=\"green\"/></name_caption><content_text x=\"110\" y=\"0\" width=\"300\" height=\"16\" complex_mode=\"1\"><text font=\"letterica16\" complex_mode=\"1\"/></content_text></actor_answer_item>";
    }
    if !(tb >> 20).is_multiple_of(4) {
        layout += "<other_answer_item x=\"0\" y=\"0\" width=\"700\" height=\"20\"><content_text x=\"110\" y=\"2\" width=\"400\" height=\"16\" complex_mode=\"1\"><text font=\"letterica16\" complex_mode=\"1\"/></content_text></other_answer_item>";
    }
    if !(tb >> 22).is_multiple_of(4) {
        layout += "<iconed_answer_item x=\"0\" y=\"0\" width=\"700\" height=\"40\" min_height=\"40\"><msg_icon x=\"0\" y=\"0\" width=\"40\" height=\"40\"/><name_caption x=\"50\" y=\"0\" width=\"100\" height=\"16\"/><content_text x=\"50\" y=\"0\" width=\"300\" height=\"16\" complex_mode=\"1\"><text font=\"letterica16\" complex_mode=\"1\"/></content_text></iconed_answer_item>";
    }
    if !tw.is_multiple_of(6) {
        layout += &format!(
            "<question_item x=\"0\" y=\"0\" width=\"700\" height=\"20\" min_height=\"16\"><num_text x=\"0\" y=\"0\" width=\"20\" height=\"16\"><text font=\"letterica16\"/></num_text><content_text x=\"25\" y=\"0\" width=\"{}\" height=\"16\"><text font=\"letterica16\" complex_mode=\"1\"/></content_text></question_item>",
            60 + (tw >> 3) % 400
        );
    }
    layout += "</w>";
    if !next().is_multiple_of(13) {
        more.insert("configs/ui/talk.xml".to_string(), layout.clone());
    }
    more.insert(
        "configs/ui/textures_descr/ctl.xml".to_string(),
        dump_control_textures(),
    );
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_window_files_with(more), 1024.0, 768.0);
    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(
        format!("files {:08x}\n", crc32(&to_game_bytes(&layout))).into_bytes(),
    ));
    dump_talk_wnd_of(&ctx, system, next, read, &out);

    out.borrow().clone()
}

fn dump_dialog_seed(seed_text: &str) -> Vec<u8> {
    dump_dialog_seed_with(seed_text, false)
}

fn dump_dialog_seed_with(seed_text: &str, talk_window: bool) -> Vec<u8> {
    // Kept for the length of the program, as the talk window's host holds on to
    // them.
    let state: &'static Cell<u32> =
        Box::leak(Box::new(Cell::new(seed_text.parse::<u32>().unwrap_or(0))));
    let next: &'static dyn Fn() -> u32 = Box::leak(Box::new(move || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    }));
    const INFO_NAMES: [&str; 6] = ["i0", "i1", "i2", "i3", "init_told", "i5"];
    const FUNCTIONS: [&str; 5] = ["scripts.a", "scripts.b", "dialogs.c", "", "x.y.z"];
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    let mut infos = String::from("<xml>\n");
    let portion_count = next() % 8;
    for _ in 0..portion_count {
        let n = next();
        if n.is_multiple_of(9) {
            infos += "<info_portion>";
        } else {
            infos += &format!(
                "<info_portion id=\"{}\">",
                INFO_NAMES[((n >> 4) % 6) as usize]
            );
        }
        for k in 0..(n >> 8) % 3 {
            infos += &format!("<dialog>d{}</dialog>", (n >> (10 + 3 * k)) % 7);
        }
        if (n >> 17).is_multiple_of(3) {
            infos += "<disable>i1</disable><task>t</task><article>a</article><article_disable>b</article_disable><action>scripts.got</action>";
        }
        infos += "</info_portion>\n";
    }
    files.insert("gameplay/infos.xml".to_string(), infos + "</xml>");
    let mut talks = String::from("<xml>\n");
    let dialog_count = 1 + next() % 8;
    for i in 0..dialog_count {
        let n = next();
        let id = if n.is_multiple_of(6) {
            "hello_dialog".to_string()
        } else {
            format!("d{}", (n >> 3) % 7)
        };
        if n % 17 == 1 {
            talks += "<dialog";
        } else {
            talks += &format!("<dialog id=\"{id}\"");
        }
        if (n >> 6).is_multiple_of(3) {
            talks += &format!(" priority=\"{}\"", ((n >> 8) % 9) as i32 - 3);
        }
        talks += ">";
        if (n >> 12).is_multiple_of(4) {
            talks += &format!("<caption>cap_{i}</caption>");
        }
        if (n >> 14).is_multiple_of(4) {
            talks += &format!(
                "<has_info>{}</has_info>",
                INFO_NAMES[((n >> 16) % 6) as usize]
            );
        }
        if (n >> 19).is_multiple_of(5) {
            talks += &format!(
                "<precondition>{}</precondition>",
                FUNCTIONS[((n >> 21) % 5) as usize]
            );
        }
        let shape = next() % 10;
        if shape == 0 {
            talks += &format!("<init_func>scripts.init{}</init_func>", next() % 9);
        } else if shape > 1 {
            talks += "<phrase_list>";
            let phrases = 1 + next() % 7;
            for p in 0..phrases {
                let a = next();
                let b = next();
                let pid = if p == 0 && !a.is_multiple_of(12) {
                    0
                } else {
                    a % 8
                };
                if a % 19 == 3 {
                    talks += "<phrase>";
                } else {
                    talks += &format!("<phrase id=\"{pid}\">");
                }
                if !(a >> 5).is_multiple_of(4) {
                    talks += &format!("<text>t_{i}_{p}</text>");
                }
                if (a >> 7).is_multiple_of(6) {
                    talks += &format!(
                        "<script_text>{}</script_text>",
                        FUNCTIONS[((a >> 9) % 5) as usize]
                    );
                }
                if (a >> 12).is_multiple_of(3) {
                    talks += &format!("<goodwill>{}</goodwill>", ((a >> 14) % 9) as i32 * 10 - 30);
                }
                if (a >> 18).is_multiple_of(5) {
                    talks += "<is_final>1</is_final>";
                }
                for k in 0..b % 4 {
                    talks += &format!(
                        "<next>{}{}</next>",
                        if k == 2 { " " } else { "" },
                        (b >> (2 + 3 * k)) % 8
                    );
                }
                if (b >> 12).is_multiple_of(4) {
                    talks += &format!(
                        "<has_info>{}</has_info>",
                        INFO_NAMES[((b >> 14) % 6) as usize]
                    );
                }
                if (b >> 17).is_multiple_of(5) {
                    talks += &format!(
                        "<dont_has_info>{}</dont_has_info>",
                        INFO_NAMES[((b >> 19) % 6) as usize]
                    );
                }
                if (b >> 22).is_multiple_of(2) {
                    talks += &format!(
                        "<give_info>{}</give_info>",
                        INFO_NAMES[((a >> 20) % 6) as usize]
                    );
                }
                if (a >> 23).is_multiple_of(2) {
                    talks += &format!(
                        "<disable_info>{}</disable_info>",
                        INFO_NAMES[((b >> 9) % 6) as usize]
                    );
                }
                let c = next();
                if c.is_multiple_of(3) {
                    talks += &format!(
                        "<precondition>{}</precondition>",
                        FUNCTIONS[((c >> 2) % 5) as usize]
                    );
                }
                if (c >> 5).is_multiple_of(3) {
                    talks += &format!(
                        "<action>{}{}</action>",
                        FUNCTIONS[((c >> 7) % 5) as usize],
                        (c >> 10) % 12
                    );
                }
                talks += "</phrase>";
            }
            talks += "</phrase_list>";
        }
        talks += "</dialog>\n";
    }
    files.insert("gameplay/talks.xml".to_string(), talks + "</xml>");
    let mut text = String::new();
    if !next().is_multiple_of(10) {
        text += "[dialogs]\nfiles = talks, missing\n";
    }
    if !next().is_multiple_of(6) {
        text += "[info_portions]\nfiles = infos\n";
    }
    let read = |path: &str| files.get(path).cloned();
    if talk_window {
        return dump_talk_wnd_made_up(&parse_made_up(&text), next, &read);
    }
    let mut out = Vec::new();
    dump_dialogs_of(&parse_made_up(&text), &next, &read, &mut out);
    out
}

// ---- Tasks (`Game/Tasks`) ----

#[derive(Default)]
struct DumpTaskHost {
    time: u64,
    known: BTreeSet<String>,
    holding: BTreeSet<String>,
    out: Vec<u8>,
}

impl DumpTaskHost {
    fn say(&mut self, text: &str) {
        self.out.extend_from_slice(text.as_bytes());
    }
}

impl TaskHost for DumpTaskHost {
    fn game_time(&mut self) -> u64 {
        self.time
    }
    fn has_info(&mut self, info: &str) -> bool {
        let has = self.known.contains(info);
        self.say("  has ");
        escape(info, &mut self.out);
        self.say(if has { " 1\n" } else { " 0\n" });
        has
    }
    fn give_info(&mut self, info: &str) {
        self.known.insert(info.to_string());
        self.say("  give ");
        escape(info, &mut self.out);
        self.say("\n");
    }
    fn check(&mut self, function: &str, task_id: &str, _objective_idx: u16) -> bool {
        let holds = self.holding.contains(function);
        self.say("  check ");
        escape(function, &mut self.out);
        self.say(" ");
        escape(task_id, &mut self.out);
        self.say(if holds { " 1\n" } else { " 0\n" });
        holds
    }
    fn call(&mut self, function: &str, task_id: &str, _objective_idx: u16) {
        self.say("  call ");
        escape(function, &mut self.out);
        self.say(" ");
        escape(task_id, &mut self.out);
        self.say("\n");
    }
    fn add_map_location(&mut self, kind: &str, object_id: u16, hint: &str, task_id: &str) {
        self.say("  location ");
        escape(kind, &mut self.out);
        self.say(&format!(" {object_id} "));
        escape(hint, &mut self.out);
        self.say(" ");
        escape(task_id, &mut self.out);
        self.say("\n");
    }
    fn remove_map_location(&mut self, kind: &str, object_id: u16) {
        self.say("  location off ");
        escape(kind, &mut self.out);
        self.say(&format!(" {object_id}\n"));
    }
    fn state_changed(&mut self, task: &TaskRef, objective: Option<u16>, state: TaskState) {
        let t = task.borrow();
        self.say("  state ");
        escape(&t.id, &mut self.out);
        let objective = objective.map_or_else(
            || "-".to_string(),
            |o| format!("{}/{}", t.objective(o).idx, t.objective(o).state.0),
        );
        self.say(&format!(
            " {} {} objectives {}\n",
            objective,
            state.0,
            t.objective_count(false)
        ));
    }
    fn story_object(&mut self, story_name: &str) -> u16 {
        let mut sum = 0u32;
        for b in to_game_bytes(story_name) {
            sum = sum.wrapping_mul(31).wrapping_add(u32::from(b));
        }
        if sum.is_multiple_of(7) {
            NO_TASK_OBJECT
        } else {
            (sum % 500) as u16
        }
    }
    fn error(&mut self, message: &str) {
        self.say("  error ");
        escape(message, &mut self.out);
        self.say("\n");
    }
}

fn dump_task_list(name: &str, list: &[String], out: &mut Vec<u8>) {
    if list.is_empty() {
        return;
    }
    out.extend_from_slice(format!("    {name}").as_bytes());
    for s in list {
        out.extend_from_slice(b" [");
        escape(s, out);
        out.push(b']');
    }
    out.push(b'\n');
}

fn dump_task_objective(o: &TaskObjective, out: &mut Vec<u8>) {
    out.extend_from_slice(
        format!(
            "   objective {} state {} type {} title [",
            o.idx, o.state.0, o.kind.0
        )
        .as_bytes(),
    );
    escape(&o.title, out);
    out.extend_from_slice(b"] text [");
    escape(&o.description, out);
    out.extend_from_slice(b"] article [");
    escape(&o.article_id, out);
    out.extend_from_slice(b"] key [");
    escape(&o.article_key, out);
    out.extend_from_slice(b"] icon [");
    escape(&o.icon_texture, out);
    out.extend_from_slice(
        format!(
            "] {} {} {} {} hint [",
            num(o.icon_rect[0]),
            num(o.icon_rect[1]),
            num(o.icon_rect[2]),
            num(o.icon_rect[3])
        )
        .as_bytes(),
    );
    escape(&o.map_hint, out);
    out.extend_from_slice(b"] location [");
    escape(&o.map_location, out);
    out.extend_from_slice(
        format!(
            "] on {} shown {} {} times {} {} {} {}\n",
            o.map_object_id,
            o.def_location_enabled as i32,
            o.on_map as i32,
            o.receive_time,
            o.finish_time,
            o.time_to_complete,
            o.timer_finish
        )
        .as_bytes(),
    );
    dump_task_list("complete", &o.complete_infos, out);
    dump_task_list("fail", &o.fail_infos, out);
    dump_task_list("on complete", &o.infos_on_complete, out);
    dump_task_list("on fail", &o.infos_on_fail, out);
    dump_task_list("complete if", &o.complete_functions, out);
    dump_task_list("fail if", &o.fail_functions, out);
    dump_task_list("call on complete", &o.functions_on_complete, out);
    dump_task_list("call on fail", &o.functions_on_fail, out);
}

fn dump_task(task: &GameTask, out: &mut Vec<u8>) {
    out.extend_from_slice(b"  task [");
    escape(&task.id, out);
    out.extend_from_slice(
        format!(
            "] prio {} read {} active {} linked {} in progress {}\n",
            task.priority,
            task.read as i32,
            task.active_objective(),
            task.linked_objective().idx,
            task.has_objective_in_progress() as i32
        )
        .as_bytes(),
    );
    for i in 0..task.objective_count(false) {
        dump_task_objective(task.objective(i), out);
    }
}

fn task_names(o: &TaskObjective, infos: &mut BTreeSet<String>, functions: &mut BTreeSet<String>) {
    infos.extend(o.complete_infos.iter().cloned());
    infos.extend(o.fail_infos.iter().cloned());
    functions.extend(o.complete_functions.iter().cloned());
    functions.extend(o.fail_functions.iter().cloned());
}

fn dump_tasks_of(next: &dyn Fn() -> u32, read: &dyn Fn(&str) -> Option<String>) -> Vec<u8> {
    let mut host = DumpTaskHost {
        time: 1000,
        ..DumpTaskHost::default()
    };
    let manager = TaskManager::new();
    let loaded = manager.load_definitions(read);
    let ids = manager.definition_ids();
    host.say(&format!("definitions {} {}\n", loaded as i32, ids.len()));
    let mut info_set: BTreeSet<String> = ["i0", "i1", "i2"].iter().map(|s| s.to_string()).collect();
    let mut function_set: BTreeSet<String> = ["scripts.a", "scripts.b"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    for id in &ids {
        let mut task = GameTask::new();
        let ok = manager.load_task(&mut host, &mut task, id);
        host.say(&format!(
            " definition {} {}\n",
            ok as i32,
            manager.has_definition(id) as i32
        ));
        dump_task(&task, &mut host.out);
        for i in 0..task.objective_count(false) {
            task_names(task.objective(i), &mut info_set, &mut function_set);
        }
    }
    {
        let mut task = GameTask::new();
        task.root.title = "kept".to_string();
        let ok = manager.load_task(&mut host, &mut task, "no_such_task");
        host.say(&format!(
            " definition {} {}\n",
            ok as i32,
            manager.has_definition("no_such_task") as i32
        ));
        dump_task(&task, &mut host.out);
    }
    let info_pool: Vec<String> = info_set.into_iter().collect();
    let function_pool: Vec<String> = function_set.into_iter().collect();
    let info_at = |n: u32| info_pool[n as usize % info_pool.len()].clone();
    let function_at = |n: u32| function_pool[n as usize % function_pool.len()].clone();

    let slots = next();
    manager.allow_multiple_tasks(slots.is_multiple_of(2));
    host.say(&format!(
        "slots {}\n",
        if slots.is_multiple_of(2) { 2 } else { 1 }
    ));
    // The tasks the scripts build.
    let mut built: Vec<TaskRef> = Vec::new();
    let built_count = next() % 5;
    for i in 0..built_count {
        let n = next();
        let m = next();
        let mut task = GameTask::new();
        task.id = format!("built{}", n % 3);
        task.priority = (((n >> 2) % 7) as i32 - 1) as u32;
        if !(n >> 5).is_multiple_of(3) {
            task.root.kind = TaskType((n >> 7) % 5);
        }
        task.root.title = format!("title{i}");
        if (n >> 10).is_multiple_of(2) {
            task.root.complete_infos.push(info_at(n >> 11));
        }
        if (n >> 14).is_multiple_of(3) {
            task.root.fail_infos.push(info_at(n >> 16));
        }
        if (n >> 19).is_multiple_of(3) {
            task.root.complete_functions.push(function_at(n >> 21));
        }
        if m.is_multiple_of(3) {
            task.root.fail_functions.push(function_at(m >> 2));
        }
        if (m >> 5).is_multiple_of(2) {
            task.root.infos_on_complete.push("i1".to_string());
        }
        if (m >> 6).is_multiple_of(2) {
            task.root.infos_on_fail.push("i2".to_string());
        }
        if (m >> 7).is_multiple_of(2) {
            task.root
                .functions_on_complete
                .push(if (m >> 8).is_multiple_of(4) {
                    String::new()
                } else {
                    "scripts.done".to_string()
                });
        }
        if (m >> 10).is_multiple_of(2) {
            task.root
                .functions_on_fail
                .push("scripts.failed".to_string());
        }
        if (m >> 11).is_multiple_of(2) {
            task.root.map_location = "built_location".to_string();
        }
        if !(m >> 12).is_multiple_of(3) {
            task.root.map_object_id = if (m >> 14).is_multiple_of(4) {
                0xFFFF
            } else {
                ((m >> 16) % 90) as u16
            };
        }
        task.root.map_hint = "built_hint".to_string();
        let objectives = (m >> 23) % 4;
        for k in 0..objectives {
            let q = next();
            let mut objective =
                TaskObjective::new(if q.is_multiple_of(5) { q % 7 } else { k + 1 } as i32);
            objective.description = format!("part{k}");
            if (q >> 3).is_multiple_of(2) {
                objective.complete_infos.push(info_at(q >> 4));
            }
            if (q >> 8).is_multiple_of(4) {
                objective.fail_functions.push(function_at(q >> 10));
            }
            if (q >> 13).is_multiple_of(2) {
                objective.map_location = "part_location".to_string();
                objective.map_object_id = ((q >> 14) % 50) as u16;
                objective.def_location_enabled = !(q >> 20).is_multiple_of(3);
            }
            if (q >> 22).is_multiple_of(2) {
                objective.infos_on_complete.push("i0".to_string());
            }
            task.add_objective(&objective);
        }
        built.push(Rc::new(RefCell::new(task)));
    }

    let status = |manager: &TaskManager, host: &mut DumpTaskHost| {
        host.say(&format!(
            " pda {} active",
            manager.take_pda_changed() as i32
        ));
        for t in 0..4u32 {
            host.say(" [");
            match manager.active_task(TaskType(t)) {
                Some(active) => {
                    escape(&active.borrow().id, &mut host.out);
                    host.say("]");
                }
                None => host.say("-]"),
            }
        }
        host.say(" tasks");
        for task in manager.tasks() {
            let t = task.borrow();
            host.say(" ");
            escape(&t.id, &mut host.out);
            host.say(&format!(
                ":{}:{}:{}:",
                t.root.state.0,
                t.active_objective(),
                t.read as i32
            ));
            for i in 1..t.objective_count(false) {
                host.say(&(t.objective(i).state.0 % 10).to_string());
            }
        }
        host.say("\n");
    };

    let steps = 30 + ids.len() as u32 * 3;
    for step in 0..steps {
        let n = next();
        let m = next();
        let what = n % 12;
        host.say(&format!("step {step} {what}\n"));
        if what < 3 && !ids.is_empty() {
            let id = &ids[(n >> 4) as usize % ids.len()];
            let given = manager.give_by_id(
                &mut host,
                id,
                if m.is_multiple_of(3) {
                    (m >> 2) % 40
                } else {
                    0
                },
                !(m >> 8).is_multiple_of(5),
                (m >> 11) % 20,
            );
            host.say(" give ");
            escape(id, &mut host.out);
            host.say(if given.is_some() {
                " given\n"
            } else {
                " not\n"
            });
        } else if what == 3 && !built.is_empty() {
            let task = built[(n >> 4) as usize % built.len()].clone();
            let given = manager.give(
                &mut host,
                task.clone(),
                if m.is_multiple_of(2) {
                    (m >> 2) % 40
                } else {
                    0
                },
                (m >> 11) % 20,
            );
            host.say(" give built ");
            escape(&task.borrow().id, &mut host.out);
            host.say(if given.is_some() {
                " given\n"
            } else {
                " not\n"
            });
        } else if what == 5 {
            let pick = (n >> 4) as usize % (ids.len() + 4);
            let id = if pick < ids.len() {
                ids[pick].clone()
            } else if pick == ids.len() {
                "nope".to_string()
            } else {
                format!("built{}", pick % 3)
            };
            manager.set_state_by_id(
                &mut host,
                &id,
                TaskState(m % 3),
                if (m >> 2).is_multiple_of(3) {
                    ((m >> 4) % 5) as u16
                } else {
                    0
                },
            );
        } else if what == 6 && !manager.tasks().is_empty() {
            let task = manager.tasks()[(n >> 4) as usize % manager.tasks().len()].clone();
            if m.is_multiple_of(2) {
                manager.set_active_task(&task);
            } else {
                manager.set_active_task_objective(&task, ((m >> 1) % 5) as u16);
            }
        } else if what == 7 && !manager.tasks().is_empty() {
            let task = manager.tasks()[(n >> 4) as usize % manager.tasks().len()].clone();
            let objective = (m % 5) as u16;
            if (m >> 3).is_multiple_of(3) {
                let location = if (m >> 5).is_multiple_of(4) {
                    ""
                } else {
                    "moved_location"
                };
                GameTask::change_map_location(
                    &task,
                    objective,
                    &mut host,
                    location,
                    if (m >> 7).is_multiple_of(4) {
                        0xFFFF
                    } else {
                        ((m >> 9) % 60) as u16
                    },
                );
            } else if (m >> 3) % 3 == 1 {
                GameTask::remove_map_locations(
                    &task,
                    objective,
                    &mut host,
                    (m >> 5).is_multiple_of(2),
                );
            } else {
                GameTask::create_map_location(
                    &task,
                    objective,
                    &mut host,
                    (m >> 5).is_multiple_of(2),
                );
            }
        } else if what == 8 && !manager.tasks().is_empty() {
            let task = manager.tasks()[(n >> 4) as usize % manager.tasks().len()].clone();
            manager.set_state(&mut host, &task, TaskState(m % 3), ((m >> 2) % 6) as u16);
        } else if what == 9 {
            let info = info_at(n >> 4);
            if m.is_multiple_of(4) {
                host.known.remove(&info);
            } else {
                host.known.insert(info);
            }
            let function = function_at(m >> 2);
            if (m >> 12).is_multiple_of(3) {
                host.holding.remove(&function);
            } else {
                host.holding.insert(function);
            }
        } else if what == 10 {
            host.time += u64::from(if m.is_multiple_of(4) { 30000 } else { m % 3000 });
        }
        manager.update(&mut host);
        status(&manager, &mut host);
    }
    host.say("at the end\n");
    for task in manager.tasks() {
        dump_task(&task.borrow(), &mut host.out);
    }
    host.say("built\n");
    for task in &built {
        dump_task(&task.borrow(), &mut host.out);
    }
    host.out
}

fn dump_tasks(folder: &str) -> Vec<u8> {
    let configs = config_folder_of(folder);
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let read = |path: &str| {
        std::fs::read(format!("{}/{}", configs, path.replace('\\', "/")))
            .ok()
            .map(|bytes| from_game_bytes(&bytes))
    };
    dump_tasks_of(&next, &read)
}

fn dump_task_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    const INFO_NAMES: [&str; 5] = ["i0", "i1", "i2", "i3", "i4"];
    const FUNCTIONS: [&str; 5] = ["scripts.a", "scripts.b", "tasks.c", "", "x.y.z"];
    const ICONS: [&str; 4] = [
        "ui\\ui_icons_task",
        "UI\\Ui_Icons_Task",
        "ui_icon_other",
        "ui\\ui_icons_task2",
    ];
    const PRIOS: [&str; 6] = ["0", "3", "-1", "7 ", "abc", "2000000000"];
    const SEQUENCES: [&str; 8] = [
        "infoportion_complete",
        "infoportion_fail",
        "infoportion_set_complete",
        "infoportion_set_fail",
        "function_complete",
        "function_fail",
        "function_call_complete",
        "function_call_fail",
    ];
    let mut xml = String::from("<xml>\n");
    let task_count = next() % 7;
    for i in 0..task_count {
        let n = next();
        if n % 11 == 0 {
            xml += "<game_task";
        } else {
            xml += &format!("<game_task id=\"t{}\"", (n >> 4) % 5);
        }
        if (n >> 7) % 4 != 0 {
            xml += &format!(" prio=\"{}\"", PRIOS[((n >> 9) % 6) as usize]);
        }
        xml += ">";
        if (n >> 12) % 5 != 0 {
            xml += &format!("<title>title_{i}</title>");
        }
        let objectives = (n >> 15) % 5;
        for k in 0..objectives {
            let a = next();
            let b = next();
            if a % 5 == 0 {
                xml += &format!("<objective key=\"key_{k}\">");
            } else {
                xml += "<objective>";
            }
            if (a >> 3) % 6 != 0 {
                xml += &format!("<text>text_{i}_{k}</text>");
            }
            if (a >> 6) % 4 == 0 {
                xml += &format!("<article>article_{k}</article>");
            }
            if (a >> 8) % 3 != 0 {
                if (a >> 10) % 3 == 0 {
                    xml += "<icon>";
                } else {
                    xml += &format!(
                        "<icon x=\"{}\" y=\"1.5e1\" width=\"50\" height=\"x\">",
                        (a >> 12) % 400
                    );
                }
                xml += &format!("{}</icon>", ICONS[((a >> 21) % 4) as usize]);
            }
            if b % 3 != 0 {
                if (b >> 2) % 3 == 0 {
                    xml += "<map_location_type>";
                } else {
                    xml += &format!("<map_location_type hint=\"hint_{k}\">");
                }
                if (b >> 4) % 5 == 0 {
                    xml += "</map_location_type>";
                } else {
                    xml += &format!("spot{}</map_location_type>", (b >> 7) % 3);
                }
            }
            if (b >> 9) % 3 != 0 {
                xml += &format!("<object_story_id>story{}</object_story_id>", (b >> 11) % 9);
            }
            if (b >> 15) % 4 == 0 {
                xml += &format!(
                    "<map_location_hidden>{}</map_location_hidden>",
                    ["0", "1", "x"][((b >> 17) % 3) as usize]
                );
            }
            let lists = (b >> 19) % 5;
            for _ in 0..lists {
                let c = next();
                let tag = SEQUENCES[(c % 8) as usize];
                let value = if c % 8 < 4 {
                    INFO_NAMES[((c >> 3) % 5) as usize]
                } else {
                    FUNCTIONS[((c >> 3) % 5) as usize]
                };
                xml += &format!("<{tag}>{value}</{tag}>");
            }
            xml += "</objective>";
        }
        xml += "</game_task>\n";
    }
    xml += "</xml>";
    let there = next() % 8 != 0;
    let read = |path: &str| (there && path == "gameplay/game_tasks.xml").then(|| xml.clone());
    dump_tasks_of(&next, &read)
}

// ---- The UI core (`Ui/UiCore`) ----

fn rect_text(r: &UiRect) -> String {
    format!("{} {} {} {}", num(r.x1), num(r.y1), num(r.x2), num(r.y2))
}

fn collect_xml_ids(node: &XmlNode, tag: &str, attribute: &str, ids: &mut Vec<String>) {
    if node.name == tag
        && let Some(id) = node.attribute(attribute)
    {
        ids.push(id.to_string());
    }
    for child in &node.children {
        collect_xml_ids(child, tag, attribute, ids);
    }
}

fn xml_ids_of(fs: &UiFileSystem, folder: &str, tag: &str, attribute: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for name in fs.list(folder, "*.xml") {
        let Some(text) = fs.read(&format!("{folder}/{name}")) else {
            continue;
        };
        if let Some(root) = parse_xml(&text) {
            collect_xml_ids(&root, tag, attribute, &mut ids);
        }
    }
    ids.sort_by_key(|a| to_game_bytes(a));
    ids.dedup();
    ids
}

fn dump_ui_core_of(
    fs: &UiFileSystem,
    next: &dyn Fn() -> u32,
    sizes: &[[f32; 2]; 3],
    out: &mut Vec<u8>,
) {
    const FONT_NAMES: [&str; 13] = [
        "medium",
        "di",
        "arial_14",
        "graffiti19",
        "graffiti22",
        "letterica16",
        "letterica18",
        "graffiti32",
        "graffiti50",
        "letterica25",
        "small",
        "nope",
        "",
    ];
    let texts: [String; 4] = [
        "Hello, world".to_string(),
        from_game_bytes(b"\xD0\x9F\xD1\x80\xD0\xB8\xD0\xB2\xD0\xB5\xD1\x82 \xE2\x82\xAC"),
        from_game_bytes(b"a\xFF\xC3"),
        String::new(),
    ];
    for (size, [width, height]) in sizes.iter().enumerate() {
        let mut ctx = UiContext::new();
        ctx.load(fs, *width, *height);
        out.extend_from_slice(
            format!(
                "screen {} {} wide {}\n",
                num(*width),
                num(*height),
                ctx.widescreen as i32
            )
            .as_bytes(),
        );
        for name in FONT_NAMES {
            out.extend_from_slice(format!(" font [{name}]").as_bytes());
            let Some(font) = ctx.fonts.get(name) else {
                out.extend_from_slice(b" none\n");
                continue;
            };
            let mut h = 2166136261u32;
            for g in &font.glyphs {
                h = mix_float(h, g.x);
                h = mix_float(h, g.y);
                h = mix_float(h, g.width);
            }
            out.extend_from_slice(b" [");
            escape(&font.name, out);
            out.extend_from_slice(b"] [");
            escape(&font.texture, out);
            out.extend_from_slice(
                format!(
                    "] {} {} {} {} mb {} glyphs {} {} widths",
                    num(font.height),
                    num(font.scale),
                    num(font.interval),
                    num(font.ui_height()),
                    font.multibyte as i32,
                    font.glyphs.len(),
                    h
                )
                .as_bytes(),
            );
            for text in &texts {
                out.extend_from_slice(
                    format!(" {}/{}", num(font.width(text)), font.codes(text).len()).as_bytes(),
                );
            }
            match font.glyph(u32::from(b'A')) {
                Some(a) => out.extend_from_slice(
                    format!(" A {} {} {}", num(a.x), num(a.y), num(a.width)).as_bytes(),
                ),
                None => out.extend_from_slice(b" no A"),
            }
            out.extend_from_slice(if font.glyph(70000).is_some() {
                b" far\n"
            } else {
                b"\n"
            });
        }
        let fallback = ctx
            .fonts
            .default_font()
            .map_or_else(|| "-".to_string(), |f| f.name.clone());
        out.extend_from_slice(format!(" default [{fallback}]").as_bytes());
        for name in ["", "nope", "graffiti22", "nope", "other"] {
            let font = ctx
                .font_by_name(name)
                .map_or_else(|| "-".to_string(), |f| f.name.clone());
            out.extend_from_slice(format!(" [{font}]").as_bytes());
        }
        out.push(b'\n');
        for w in ctx.warnings() {
            out.extend_from_slice(b" warning ");
            escape(w, out);
            out.push(b'\n');
        }
        let mut xml = XmlReader::new();
        let menu = ctx.load_xml(&mut xml, "ui_mm_main.xml", "ui");
        out.extend_from_slice(format!(" menu {} [", menu as i32).as_bytes());
        escape(xml.file_name(), out);
        out.extend_from_slice(
            format!("] {}\n", xml.root().map_or(0, |root| root.children.len())).as_bytes(),
        );
        if size != 0 {
            continue;
        }

        out.extend_from_slice(format!(" textures {}\n", ctx.textures.count()).as_bytes());
        let mut ids = xml_ids_of(fs, "configs/ui/textures_descr", "texture", "id");
        ids.extend(xml_ids_of(fs, "configs/ui", "texture", "id"));
        ids.sort_by_key(|a| to_game_bytes(a));
        ids.dedup();
        ids.push("no such texture".to_string());
        for id in &ids {
            out.extend_from_slice(b"  ");
            escape(id, out);
            match ctx.textures.find(id) {
                Some(info) => {
                    out.extend_from_slice(b" [");
                    escape(&info.file, out);
                    out.extend_from_slice(
                        format!(
                            "] {} {} {}\n",
                            rect_text(&info.rect),
                            num(info.rect.width()),
                            num(info.rect.height())
                        )
                        .as_bytes(),
                    );
                }
                None => out.extend_from_slice(b" none\n"),
            }
        }

        ctx.strings.action_key = Some(Box::new(|action: &str| {
            if action.len().is_multiple_of(3) {
                String::new()
            } else {
                format!("<{action}>")
            }
        }));
        out.extend_from_slice(b" strings [");
        escape(ctx.strings.language(), out);
        out.extend_from_slice(format!("] {}\n", ctx.strings.count()).as_bytes());
        let mut string_ids = xml_ids_of(
            fs,
            &format!("configs/text/{}", ctx.strings.language()),
            "string",
            "id",
        );
        string_ids.push("no such string".to_string());
        for id in &string_ids {
            let text = to_game_bytes(&ctx.strings.translate(id));
            out.extend_from_slice(b"  ");
            escape(id, out);
            out.extend_from_slice(
                format!(
                    " {} {} {:08x}\n",
                    ctx.strings.has(id) as i32,
                    text.len(),
                    crc32(&text)
                )
                .as_bytes(),
            );
        }
        for language in ["rus", "eng", "nowhere"] {
            let mut table = StringTable::default();
            table.load(fs, language);
            out.extend_from_slice(
                format!(
                    " language {language} [{}] {} {:08x}\n",
                    table.language(),
                    table.count(),
                    crc32(&to_game_bytes(&table.translate("ui_mm_newgame")))
                )
                .as_bytes(),
            );
        }

        let mut colors = xml_ids_of(fs, "configs/ui", "color", "name");
        colors.push("no such colour".to_string());
        for name in &colors {
            let found = ctx.colors.find(name);
            let color = found.unwrap_or(7);
            out.extend_from_slice(b" colour ");
            escape(name, out);
            out.extend_from_slice(
                format!(
                    " {} {} {} {} {} {}\n",
                    found.is_some() as i32,
                    color,
                    color_a(color),
                    color_r(color),
                    color_g(color),
                    color_b(color)
                )
                .as_bytes(),
            );
        }

        // Scissors and quads.
        let coordinate = || {
            let n = next();
            if n.is_multiple_of(23) {
                f32::NAN
            } else if n.is_multiple_of(29) {
                1.0e9
            } else {
                (n % 1500) as f32 - 200.0 + ((n >> 12) % 4) as f32 * 0.25
            }
        };
        for op in 0..60 {
            let n = next();
            let x1 = coordinate();
            let y1 = coordinate();
            let x2 = coordinate();
            let y2 = coordinate();
            if n.is_multiple_of(5) {
                ctx.push_scissor(&UiRect::new(x1, y1, x2, y2));
            } else if n % 5 == 1 {
                ctx.pop_scissor();
            } else {
                ctx.add_quad(DrawQuad {
                    texture: format!("t{op}"),
                    screen: UiRect::new(x1, y1, x2, y2),
                    color: n,
                    ..DrawQuad::default()
                });
            }
            let clipped = ctx.current_scissor();
            let current = clipped.unwrap_or_default();
            out.extend_from_slice(
                format!(
                    " op {} {} {} quads {} in {}{}\n",
                    n % 5,
                    clipped.is_some() as i32,
                    clipped.map_or_else(|| "-".to_string(), |c| rect_text(&c)),
                    ctx.draw.quads.len(),
                    current.contains(x1, y1) as i32,
                    current.contains_point(&UiVec2::new(x2, y2)) as i32
                )
                .as_bytes(),
            );
        }
        for quad in &ctx.draw.quads {
            out.extend_from_slice(
                format!(
                    " quad {} {} {} {} {}\n",
                    quad.texture,
                    rect_text(&quad.screen),
                    quad.color,
                    quad.clipped as i32,
                    rect_text(&quad.scissor)
                )
                .as_bytes(),
            );
        }
    }
}

fn dump_ui_cores(folder: &str) -> Vec<u8> {
    // The converted data of Shadow of Chernobyl keeps its configs in "config".
    let configs = config_folder_of(folder);
    let config_name = if configs.len() > folder.len() {
        configs[folder.len() + 1..].to_string()
    } else {
        "configs".to_string()
    };
    let disk = disk_file_system(folder);
    let place = {
        let config_name = config_name.clone();
        move |path: &str| {
            if path.starts_with("configs/") {
                format!("{}{}", config_name, &path[7..])
            } else {
                path.to_string()
            }
        }
    };
    let (read_disk, read_place) = (disk.clone(), place.clone());
    let (list_disk, list_place) = (disk.clone(), place);
    let fs = UiFileSystem {
        read: Rc::new(move |path: &str| read_disk.read(&read_place(path))),
        list: Rc::new(move |path: &str, mask: &str| list_disk.list(&list_place(path), mask)),
    };
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let mut out = Vec::new();
    out.extend_from_slice(b"names");
    for name in disk.list(&format!("{config_name}/ui"), "UI_MM*.X?L") {
        out.extend_from_slice(format!(" {name}").as_bytes());
    }
    out.extend_from_slice(
        format!(
            " / {} {}\n",
            disk.list(&config_name, "*").len(),
            disk.list("no such folder", "*").len()
        )
        .as_bytes(),
    );
    dump_ui_core_of(
        &fs,
        &next,
        &[[1024.0, 768.0], [1920.0, 1080.0], [800.0, 600.0]],
        &mut out,
    );
    out
}

fn dump_ui_core_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    const SECTIONS: [&str; 12] = [
        "hud_font_medium",
        "hud_font_di",
        "ui_font_arial_14",
        "ui_font_graffiti19_russian",
        "ui_font_graffiti22_russian",
        "ui_font_letterica16_russian",
        "ui_font_letterica18_russian",
        "ui_font_graff_32",
        "ui_font_graff_50",
        "ui_font_letter_25",
        "stat_font",
        "not_a_font",
    ];
    const KEYS: [&str; 3] = ["texture800", "texture", "texture1600"];
    const NUMBERS: [&str; 10] = [
        "0", "8", "16", "12.5", "-3", "x", "1e2", " 20 ", "300", "65",
    ];
    const LANGUAGES: [&str; 4] = ["eng", "rus", "ger", ""];
    const PREFIXES: [&str; 3] = ["", "_cent", "_west"];
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    let loc = next();
    if loc % 7 != 0 {
        files.insert(
            "configs/localization.ltx".to_string(),
            format!(
                "[string_table]\nlanguage = {}\nfont_prefix = {}\n",
                LANGUAGES[((loc >> 3) % 4) as usize],
                PREFIXES[((loc >> 5) % 3) as usize]
            ),
        );
    }
    let mut fonts = String::new();
    for section in SECTIONS {
        let n = next();
        if n % 3 == 0 {
            continue;
        }
        fonts += &format!("[{section}]\n");
        for (k, key) in KEYS.iter().enumerate() {
            if (n >> (2 + k)) % 2 == 0 {
                fonts += &format!("{} = ui\\font{}\n", key, (n >> (6 + 2 * k)) % 4);
            }
        }
        if (n >> 14) % 4 == 0 {
            fonts += &format!("size = {}\n", NUMBERS[((n >> 16) % 10) as usize]);
        }
    }
    if next() % 9 != 0 {
        files.insert("configs/fonts.ltx".to_string(), fonts);
    }
    for f in 0..4 {
        for p in 0..2 {
            let n = next();
            let form = n % 7;
            if form == 0 {
                continue;
            }
            let mut ini;
            if form == 1 || form == 2 {
                ini = String::from(if form == 1 {
                    "[symbol_coords]\n"
                } else {
                    "[mb_symbol_coords]\n"
                });
                if (n >> 3) % 4 != 0 {
                    ini += &format!("height = {}\n", NUMBERS[((n >> 5) % 10) as usize]);
                }
                let count = (n >> 9) % 40;
                for _ in 0..count {
                    let a = next();
                    let code = if a % 11 == 0 {
                        a % 70000
                    } else if a % 11 == 1 {
                        1040 + a % 64
                    } else {
                        32 + a % 96
                    };
                    ini += &match (a >> 20) % 13 {
                        0 => "-5".to_string(),
                        1 => format!("0{code}x"),
                        _ => code.to_string(),
                    };
                    if (a >> 24) % 17 == 0 {
                        ini += "\n";
                        continue;
                    }
                    ini += &format!(
                        " = {}{}{}",
                        (a >> 7) % 500,
                        if (a >> 16) % 5 == 0 { " ,\t" } else { "," },
                        (a >> 9) % 60
                    );
                    if (a >> 18) % 9 != 0 {
                        ini += &format!(
                            ", {}{}",
                            (a >> 7) % 500 + (a >> 3) % 20,
                            if (a >> 19) % 2 == 0 { ", 16" } else { "" }
                        );
                    }
                    ini += "\n";
                }
            } else if form == 3 || form == 4 {
                ini = String::from("[font_size]\n");
                if (n >> 3) % 5 != 0 {
                    ini += &format!("width = {}\n", NUMBERS[((n >> 5) % 10) as usize]);
                }
                if (n >> 9) % 3 != 0 {
                    ini += &format!("height = {}\n", NUMBERS[((n >> 11) % 10) as usize]);
                }
                if (n >> 15) % 3 != 0 {
                    ini += &format!("cpl = {}\n", NUMBERS[((n >> 17) % 10) as usize]);
                }
                if (n >> 21) % 3 == 0 {
                    ini += "interval = 0.75\n";
                }
            } else if form == 5 {
                ini = String::from("[char widths]\n");
                if (n >> 3) % 4 != 0 {
                    ini += &format!("height = {}\n", NUMBERS[((n >> 5) % 10) as usize]);
                }
                let count = (n >> 9) % 60;
                for _ in 0..count {
                    let a = next();
                    ini += &format!("{} = {}\n", a % 300, NUMBERS[((a >> 9) % 10) as usize]);
                }
            } else {
                ini = String::from("[other]\nheight = 3\n");
            }
            files.insert(
                format!(
                    "textures/ui/font{}{}.ini",
                    f,
                    if p == 0 {
                        ""
                    } else {
                        PREFIXES[((loc >> 5) % 3) as usize]
                    }
                ),
                ini,
            );
        }
    }
    // Texture descriptions: the folder's form or Shadow of Chernobyl's.
    let descr = next();
    for f in 0..descr % 4 {
        let n = next();
        let folder_form = (descr >> 4) % 3 != 0;
        let mut xml = String::from("<w>");
        let parts = if folder_form { 1 + n % 3 } else { 1 };
        for part in 0..parts {
            if folder_form {
                if (n >> (3 + part)) % 5 == 0 {
                    xml += "<file>";
                } else {
                    xml += &format!("<file name=\"ui\\atlas{f}_{part}\">");
                }
            } else if (n >> 3) % 5 != 0 {
                if (n >> 6) % 4 == 0 {
                    xml += "<file_name>  </file_name>";
                } else {
                    xml += &format!("<file_name> ui\\sheet{f}\n</file_name>");
                }
            }
            let count = (n >> (9 + 2 * part)) % 6;
            for _ in 0..count {
                let a = next();
                if a % 9 == 0 {
                    xml += "<texture";
                } else {
                    xml += &format!("<texture id=\"tex{}\"", (a >> 4) % 12);
                }
                if (a >> 8) % 6 != 0 {
                    xml += &format!(
                        " x=\"{}\" y=\"{}\"",
                        NUMBERS[((a >> 10) % 10) as usize],
                        (a >> 14) % 300
                    );
                }
                if (a >> 20) % 6 != 0 {
                    xml += &format!(" width=\"{}.5\" height=\"40\"", (a >> 22) % 90);
                }
                xml += "/>";
            }
            if folder_form {
                xml += "</file>";
            }
        }
        xml += if (n >> 20) % 11 == 0 {
            "<broken"
        } else {
            "</w>"
        };
        files.insert(
            format!(
                "{}{}.xml",
                if folder_form {
                    "configs/ui/textures_descr/d"
                } else {
                    "configs/ui/sheet"
                },
                f
            ),
            xml,
        );
    }
    // Strings.
    for l in 0..2 {
        let n = next();
        for f in 0..n % 3 {
            let mut xml = String::from("<string_table>");
            let count = 1 + (n >> (3 + 4 * f)) % 9;
            for s in 0..count {
                let a = next();
                if a % 13 == 0 {
                    xml += "<string>";
                } else if a % 7 == 0 {
                    xml += "<string id=\"ui_mm_newgame\">";
                } else {
                    xml += &format!("<string id=\"st{}\">", (a >> 4) % 9);
                }
                if (a >> 8) % 11 != 0 {
                    xml += &format!("<text>text {l}{f}{s}");
                    if (a >> 12) % 3 == 0 {
                        xml += " $$ACTION_use$$";
                    }
                    if (a >> 14) % 4 == 0 {
                        xml += " $$ACTION_a$$ and $$ACTION_abc$$";
                    }
                    if (a >> 16) % 5 == 0 {
                        xml += " $$ACTION_open";
                    }
                    if (a >> 19) % 6 == 0 {
                        xml += " $$";
                    }
                    xml += "</text>";
                }
                xml += "</string>";
            }
            files.insert(
                format!(
                    "configs/text/{}/s{}.xml",
                    if l == 0 { "eng" } else { "rus" },
                    f
                ),
                xml + "</string_table>",
            );
        }
    }
    // Colours.
    let col = next();
    if col % 5 != 0 {
        let mut xml = String::from("<colors>");
        for _ in 0..(col >> 3) % 7 {
            let a = next();
            if a % 9 == 0 {
                xml += "<color";
            } else {
                xml += &format!("<color name=\"c{}\"", (a >> 4) % 5);
            }
            for (ch, channel) in ["a", "r", "g", "b"].iter().enumerate() {
                if (a >> (8 + ch)) % 2 == 0 {
                    let value = match (a >> (12 + 3 * ch)) % 8 {
                        0 => "-1".to_string(),
                        1 => "300".to_string(),
                        _ => ((a >> (20 + ch)) % 256).to_string(),
                    };
                    xml += &format!(" {channel}=\"{value}\"");
                }
            }
            xml += "/>";
        }
        files.insert("configs/ui/color_defs.xml".to_string(), xml + "</colors>");
    }
    if next() % 3 != 0 {
        files.insert(
            "configs/ui/ui_mm_main.xml".to_string(),
            "<w><a/><b/></w>".to_string(),
        );
    }
    if next() % 3 == 0 {
        files.insert(
            "configs/ui/ui_mm_main_16.xml".to_string(),
            "<w><a/></w>".to_string(),
        );
    }

    let files = Rc::new(files);
    let list_files = files.clone();
    let fs = UiFileSystem {
        read: Rc::new(move |path: &str| files.get(path).cloned()),
        list: Rc::new(move |folder: &str, mask: &str| {
            // "*.xml" and "*.ltx" are all the masks there are.
            let ending = &mask[1..];
            list_files
                .keys()
                .filter(|path| {
                    path.len() > folder.len() + 1
                        && path.starts_with(folder)
                        && path.as_bytes()[folder.len()] == b'/'
                        && !path[folder.len() + 1..].contains('/')
                        && path.ends_with(ending)
                })
                .map(|path| path[folder.len() + 1..].to_string())
                .collect()
        }),
    };
    let screen = next();
    let sizes = [
        [1024.0, 768.0],
        [(640 + screen % 2000) as f32, ((screen >> 11) % 1400) as f32],
        [1280.0, 1024.0],
    ];
    let mut out = Vec::new();
    dump_ui_core_of(&fs, &next, &sizes, &mut out);
    out
}

// ---- Keys and their bindings (`Ui/UiInput`) ----

fn dump_bindings_of(fs: &UiFileSystem, next: &dyn Fn() -> u32, out: &mut Vec<u8>) {
    let all = all_keys();
    for (name, code) in &all {
        out.extend_from_slice(
            format!(
                "key {} {} [{}] {} {} {} {} {} [{}]\n",
                name,
                code,
                key_display_name(*code),
                key_code_from_name(name),
                key_code_from_name(&lower(name)),
                key_code_from_name(&format!("k{}", &name[4..])),
                key_code_from_name(&name[4..]),
                key_code_from_name(&name[5..]),
                key_name_from_code(code + 1)
            )
            .as_bytes(),
        );
    }
    let binds = KeyBindings::action_bind_names();
    for (i, bind) in binds.iter().enumerate() {
        let name = KeyBindings::action_name(i as i32);
        out.extend_from_slice(
            format!(
                "action {} {} {} {} {} {}\n",
                bind,
                name,
                KeyBindings::action_id(bind),
                KeyBindings::action_id(&name),
                KeyBindings::action_id(&format!("k{bind}")),
                KeyBindings::action_id(&lower(&name))
            )
            .as_bytes(),
        );
    }
    out.extend_from_slice(
        format!(
            "no action [{}] [{}]\n",
            KeyBindings::action_name(-1),
            KeyBindings::action_name(binds.len() as i32)
        )
        .as_bytes(),
    );

    let mut keys = KeyBindings::default();
    let state = |keys: &KeyBindings, out: &mut Vec<u8>| {
        for bind in &binds {
            let first = keys.key(bind, 0);
            let second = keys.key(bind, 1);
            if first != 0 || second != 0 {
                out.extend_from_slice(
                    format!(
                        " {} {} {} {} {}{}{}{}{}\n",
                        bind,
                        first,
                        second,
                        keys.key_of_action(bind),
                        keys.key(bind, 2),
                        keys.key(bind, -1),
                        keys.is_binded(bind, first) as i32,
                        keys.is_binded(bind, second) as i32,
                        keys.is_binded(bind, 0x58) as i32
                    )
                    .as_bytes(),
                );
            }
        }
        for (name, code) in &all {
            let bind = keys.bind_of_key(*code);
            if !bind.is_empty() {
                out.extend_from_slice(
                    format!(" {} -> {} {}\n", name, bind, keys.action_of_key(*code)).as_bytes(),
                );
            }
        }
        out.extend_from_slice(
            format!(
                " none [{}{}{}]\n",
                keys.bind_of_key(0),
                keys.action_of_key(0),
                keys.bind_of_key(0x999)
            )
            .as_bytes(),
        );
    };
    keys.load(fs);
    out.extend_from_slice(b"loaded\n");
    escape(&keys.save_text(), out);
    out.push(b'\n');
    state(&keys, out);

    const VERBS: [&str; 8] = [
        "bind",
        "bind_sec",
        "unbind",
        "unbind_sec",
        "unbindall",
        "say",
        "",
        "BIND",
    ];
    const ODD: [&str; 8] = [
        "kFooBar",
        "kx",
        "Kq",
        "k",
        "my_action",
        "kQUIT",
        "QUIT",
        "kFWD",
    ];
    const ODD_KEYS: [&str; 6] = ["nokey", "k", "dik_w", "W", "kmouse1", "DIK_"];
    const GAPS: [&str; 4] = [" ", "\t", "  ", " \r"];
    for step in 0..120 {
        let n = next();
        let m = next();
        let verb = if n.is_multiple_of(23) {
            4
        } else if n % 23 == 1 {
            5 + (n >> 5) % 3
        } else if n % 8 < 5 {
            n % 2
        } else {
            2 + n % 2
        };
        let mut command = String::from(if (n >> 9).is_multiple_of(7) {
            GAPS[((n >> 12) % 4) as usize]
        } else {
            ""
        });
        command += VERBS[verb as usize];
        if !(m >> 2).is_multiple_of(11) {
            let a = ((m >> 6) % (binds.len() as u32 + 8)) as usize;
            command += GAPS[((m >> 14) % 4) as usize];
            if a < binds.len() {
                command += &if (m >> 16).is_multiple_of(2) {
                    binds[a].clone()
                } else {
                    KeyBindings::action_name(a as i32)
                };
            } else {
                command += ODD[a - binds.len()];
            }
            if !(m >> 17).is_multiple_of(9) {
                let k = ((n >> 14) % (all.len() as u32 + 6)) as usize;
                command += GAPS[((m >> 20) % 4) as usize];
                if k < all.len() {
                    command += &if (m >> 22).is_multiple_of(3) {
                        all[k].0.clone()
                    } else {
                        format!("k{}", &all[k].0[4..])
                    };
                } else {
                    command += ODD_KEYS[k - all.len()];
                }
                if (m >> 24).is_multiple_of(5) {
                    command += " extra";
                }
            }
        }
        let done = keys.execute(&command);
        out.extend_from_slice(format!("step {step} [").as_bytes());
        escape(&command, out);
        out.extend_from_slice(
            format!(
                "] {} {:08x}\n",
                done as i32,
                crc32(&to_game_bytes(&keys.save_text()))
            )
            .as_bytes(),
        );
        if step % 20 == 19 {
            state(&keys, out);
        }
        if step == 60 {
            keys.unbind(&binds[m as usize % binds.len()], -1);
            keys.unbind("forward", 5);
            keys.bind("forward", 0x11, 2);
            keys.bind("forward", 0, 0);
            keys.bind("kFWD", 0x11, 1);
        }
    }
    escape(&keys.save_text(), out);
    out.push(b'\n');
    keys.unbind_all();
    state(&keys, out);
}

fn dump_bindings(folder: &str) -> Vec<u8> {
    let configs = config_folder_of(folder);
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let disk = disk_file_system(&configs);
    let read_disk = disk.clone();
    let fs = UiFileSystem {
        read: Rc::new(move |path: &str| {
            read_disk.read(path.strip_prefix("configs/").unwrap_or(path))
        }),
        list: disk.list.clone(),
    };
    let mut out = Vec::new();
    dump_bindings_of(&fs, &next, &mut out);
    out
}

fn dump_binding_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let binds = KeyBindings::action_bind_names();
    let all = all_keys();
    let mut text = String::new();
    let lines = next() % 40;
    for _ in 0..lines {
        let n = next();
        let m = next();
        if n % 13 == 0 {
            text += "; ";
        }
        text += match n % 5 {
            0 => "bind_sec",
            1 => "binds",
            _ => "bind",
        };
        text += if (n >> 4) % 6 == 0 { "\t" } else { " " };
        text += &binds[(n >> 7) as usize % binds.len()];
        if (m >> 3) % 10 != 0 {
            text += &format!(" k{}", &all[m as usize % all.len()].0[4..]);
        }
        if (m >> 9) % 6 == 0 {
            text += " ; a note";
        }
        if (m >> 13) % 7 == 0 {
            text += ";bind quit kF1";
        }
        text += if (m >> 17) % 5 == 0 { "\r\n" } else { "\n" };
    }
    let there = next() % 9 != 0;
    let fs = UiFileSystem {
        read: Rc::new(move |path: &str| {
            (there && path == "configs/default_controls.ltx").then(|| text.clone())
        }),
        list: Rc::new(|_, _| Vec::new()),
    };
    let mut out = Vec::new();
    dump_bindings_of(&fs, &next, &mut out);
    out
}

// ---- The window tree (`Ui/UiWindow`) ----

struct DumpLogData {
    out: Rc<RefCell<Vec<u8>>>,
    callbacks: WndCallback,
}

fn dump_log_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    msg: i32,
    data: Option<&dyn std::any::Any>,
) {
    let log = window_data::<DumpLogData>(this);
    log.out.borrow_mut().extend_from_slice(
        format!(
            "  msg {} {}\n",
            sender.map_or_else(|| "-".to_string(), |s| s.window_name()),
            msg
        )
        .as_bytes(),
    );
    if log.callbacks.on_event(sender, msg, data) {
        log.out.borrow_mut().extend_from_slice(b"  handled\n");
    }
    window_send_message(this, sender, msg, data);
}

noolith_data::window_type! {
    pub struct DumpLogWindow { log: DumpLogData }
    send_message => dump_log_send_message,
}

/// The files every window dump has: two fonts, some texture descriptions,
/// strings and colours.
fn dump_window_files() -> UiFileSystem {
    dump_window_files_with(BTreeMap::new())
}

/// The same with more files, or others in their place.
fn dump_window_files_with(more: BTreeMap<String, String>) -> UiFileSystem {
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    files.insert("configs/fonts.ltx".to_string(), "[ui_font_letterica16_russian]\ntexture = ui\\font_a\n[ui_font_graffiti22_russian]\ntexture = ui\\font_b\n".to_string());
    let mut table = String::from("[symbol_coords]\nheight = 16\n");
    for c in 32..128 {
        table += &format!(
            "{} = {}, 0, {}, 16\n",
            c,
            (c - 32) * 12,
            (c - 32) * 12 + 5 + c % 7
        );
    }
    files.insert("textures/ui/font_a.ini".to_string(), table);
    files.insert(
        "textures/ui/font_b.ini".to_string(),
        "[font_size]\nheight = 22\nwidth = 14\ncpl = 16\ninterval = 0.75\n".to_string(),
    );
    files.insert(
        "configs/ui/textures_descr/ui.xml".to_string(),
        "<w><file name=\"ui\\atlas\"><texture id=\"btn_e\" x=\"0\" y=\"0\" width=\"40\" height=\"20\"/><texture id=\"btn_h\" x=\"40\" y=\"0\" width=\"40\" height=\"20\"/>\
         <texture id=\"btn_t\" x=\"80\" y=\"0\" width=\"40\" height=\"20\"/><texture id=\"chk_e\" x=\"0\" y=\"20\" width=\"16\" height=\"16\"/>\
         <texture id=\"chk_t\" x=\"16\" y=\"20\" width=\"16\" height=\"16\"/><texture id=\"box\" x=\"0\" y=\"100\" width=\"200\" height=\"100\"/>\
         <texture id=\"slider\" x=\"10\" y=\"40\" width=\"100\" height=\"30\"/></file></w>"
            .to_string(),
    );
    files.insert(
        "configs/text/eng/st.xml".to_string(),
        "<string_table><string id=\"st_ok\"><text>OK</text></string><string id=\"st_long\"><text>A longer text that has to wrap over several lines of a narrow window</text></string></string_table>".to_string(),
    );
    files.insert("configs/ui/color_defs.xml".to_string(), "<colors><color name=\"red\" r=\"255\" g=\"0\" b=\"0\"/><color name=\"green\" a=\"128\" r=\"0\" g=\"255\" b=\"0\"/></colors>".to_string());
    files.extend(more);
    let files = Rc::new(files);
    let list_files = files.clone();
    UiFileSystem {
        read: Rc::new(move |path: &str| files.get(path).cloned()),
        list: Rc::new(move |folder: &str, mask: &str| {
            let ending = &mask[1..];
            list_files
                .keys()
                .filter(|path| {
                    path.len() > folder.len() + 1
                        && path.starts_with(folder)
                        && path.as_bytes()[folder.len()] == b'/'
                        && !path[folder.len() + 1..].contains('/')
                        && path.ends_with(ending)
                })
                .map(|path| path[folder.len() + 1..].to_string())
                .collect()
        }),
    }
}

fn hash_quads(quads: &[DrawQuad]) -> u32 {
    let mut h = 2166136261u32;
    for q in quads {
        for v in [
            q.screen.x1,
            q.screen.y1,
            q.screen.x2,
            q.screen.y2,
            q.texels.x1,
            q.texels.y1,
            q.texels.x2,
            q.texels.y2,
        ] {
            h = mix_float(h, v);
        }
        h = (h ^ q.color).wrapping_mul(16777619);
        h = (h ^ crc32(&to_game_bytes(&q.texture))).wrapping_mul(16777619);
        h = (h ^ if q.additive { 2 } else { 0 } ^ if q.clipped { 1 } else { 0 })
            .wrapping_mul(16777619);
    }
    h
}

fn dump_window_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let say = |text: &str| out.borrow_mut().extend_from_slice(text.as_bytes());
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_window_files(), 1024.0, 768.0);
    let console = Rc::new(RefCell::new(Console::new()));
    console.borrow_mut().register_bool("opt_a", true);
    console.borrow_mut().register_bool("opt_b", false);
    ctx.borrow_mut().console = Some(console.clone());
    let sound_out = out.clone();
    ctx.borrow_mut().play_sound = Some(Box::new(move |sound: &str| {
        sound_out
            .borrow_mut()
            .extend_from_slice(format!("  sound {sound}\n").as_bytes())
    }));
    ctx.borrow_mut().texture_size = Some(Box::new(|texture: &str| {
        if texture.starts_with("ui\\raw") {
            UiVec2::new(64.0, 32.0)
        } else {
            UiVec2::new(0.0, 0.0)
        }
    }));

    const TEXTURES: [&str; 6] = ["", "box", "ui\\raw_tex", "slider", "nothing", "btn_e"];
    const TEXTS: [&str; 8] = [
        "",
        "Hello",
        "st_ok",
        "two\\nlines",
        "%c[red]red %c[default]plain %c[255,0,0,255]blue",
        "st_long",
        "%c[green]a %c[1,2,3]b %c[oops",
        "many words to wrap in a window that is narrow\nand a second line",
    ];
    const FONTS: [&str; 3] = ["letterica16", "graffiti22", "nope"];
    const ALIGNMENTS: [Alignment; 6] = [
        Alignment::None,
        Alignment::Left,
        Alignment::Right,
        Alignment::Top,
        Alignment::Bottom,
        Alignment::Center,
    ];
    const TEXT_ALIGNS: [TextAlign; 3] = [TextAlign::Left, TextAlign::Right, TextAlign::Center];
    const V_TEXT_ALIGNS: [VTextAlign; 3] =
        [VTextAlign::Top, VTextAlign::Center, VTextAlign::Bottom];

    let root_window = make_window(DumpLogWindow {
        base: WindowBase::new("root"),
        log: DumpLogData {
            out: out.clone(),
            callbacks: WndCallback::default(),
        },
    });
    let root: Wnd = root_window.clone();
    root.set_wnd_rect(UiRect::new(0.0, 0.0, 1024.0, 768.0));
    let mut all: Vec<Wnd> = vec![root.clone()];
    let mut kinds: Vec<i32> = vec![0];
    let count = 6 + next() % 10;
    for i in 1..=count {
        let n = next();
        let m = next();
        let q = next();
        let kind = (n % 6) as i32;
        let name = if (n >> 3) % 9 == 0 {
            "dup".to_string()
        } else {
            format!("w{i}")
        };
        let w: Wnd = match kind {
            0 => PlainWindow::new(&name),
            2 => Button::new(&name),
            3 => Button3t::new(&name),
            4 => CheckButton::new(&name),
            _ => Static::new(&name),
        };
        w.set_wnd_pos(UiVec2::new(
            ((n >> 7) % 520) as f32 - 20.0,
            ((n >> 16) % 420) as f32 - 20.0,
        ));
        w.set_wnd_size(UiVec2::new(
            20.0 + (m % 280) as f32,
            10.0 + ((m >> 9) % 190) as f32,
        ));
        if (m >> 17) % 7 == 0 {
            w.set_alignment(ALIGNMENTS[((m >> 20) % 6) as usize]);
        }
        if kind != 0 {
            let texture = q % 6;
            if texture != 0 {
                w.init_texture(TEXTURES[texture as usize]);
            }
            w.set_stretch_texture((q >> 3) % 2 == 0);
            if (q >> 4) % 5 == 0 {
                w.set_texture_offset(3.0, -2.0);
            }
            if (q >> 7) % 4 == 0 {
                w.set_texture_color(0x80FF8040);
            }
            let text = ((q >> 9) % 8) as usize;
            if text != 0 {
                if text == 2 || text == 5 {
                    w.set_text_st(TEXTS[text]);
                } else {
                    w.set_text(TEXTS[text]);
                }
                if (q >> 12) % 3 == 0 {
                    let font = ctx
                        .borrow_mut()
                        .font_by_name(FONTS[((q >> 14) % 3) as usize]);
                    w.set_font(font);
                }
                if (q >> 16) % 3 == 0 {
                    w.set_text_alignment(TEXT_ALIGNS[((q >> 18) % 3) as usize]);
                }
                if (q >> 20) % 3 == 0 {
                    w.set_v_text_alignment(V_TEXT_ALIGNS[((q >> 22) % 3) as usize]);
                }
                if kind == 5 || (q >> 22) % 4 == 0 {
                    w.set_text_complex_mode(true);
                }
                if (n >> 19) % 5 == 0 {
                    w.set_text_color(0xFF102030);
                }
                if (n >> 21) % 6 == 0 {
                    with_text_of(&*w, |t| t.set_password_mode(true));
                }
            }
        }
        if (2..=4).contains(&kind) {
            w.add_accelerator(match (m >> 19) % 3 {
                0 => 0x1C,
                1 => 0x39,
                _ => 0,
            });
            if kind != 4 && (m >> 21) % 4 == 0 {
                w.set_switch(true);
            }
        }
        if kind == 3 {
            if (n >> 5) % 3 != 0 {
                w.init_3t_texture("btn");
            } else {
                w.init_state_texture(S_HIGHLIGHTED, "btn_h");
            }
            if (n >> 12) % 3 == 0 {
                w.set_state_text_color(S_HIGHLIGHTED, 0xFF00FF00);
            }
            if (n >> 14) % 2 == 0 {
                w.set_sound_hover("ui\\hover");
            }
            if (n >> 15) % 2 == 0 {
                w.set_sound_click("ui\\click");
            }
        }
        if kind == 4 {
            w.init_check_button("chk");
            w.assign_option_props(
                if (n >> 12) % 2 == 0 {
                    "opt_a"
                } else if (n >> 13) % 2 == 0 {
                    "opt_b"
                } else {
                    "opt_none"
                },
                "grp",
            );
            if (n >> 14) % 2 == 0 {
                w.set_depend_control(Some(&*all[(m >> 13) as usize % all.len()]));
            }
        }
        let parent = all[((q >> 10) + (m >> 5)) as usize % all.len()].clone();
        parent.attach_child(&w);
        if (q >> 5) % 4 != 0 {
            w.set_message_target(Some(&*root));
        }
        all.push(w);
        kinds.push(kind);
    }
    let clicked_out = out.clone();
    root_window.log.callbacks.add_callback(
        Some(&*all[1]),
        ui_msg::BUTTON_CLICKED,
        Some(Rc::new(
            move |sender: Option<&dyn Window>, _: Option<&dyn std::any::Any>| {
                clicked_out.borrow_mut().extend_from_slice(
                    format!(
                        "  clicked {}\n",
                        sender.map_or_else(String::new, |s| s.window_name())
                    )
                    .as_bytes(),
                )
            },
        )),
    );
    let focused_out = out.clone();
    root_window.log.callbacks.add_callback_str(
        "dup",
        ui_msg::WINDOW_FOCUS_RECEIVED,
        Some(Rc::new(
            move |_: Option<&dyn Window>, _: Option<&dyn std::any::Any>| {
                focused_out
                    .borrow_mut()
                    .extend_from_slice(b"  dup focused\n")
            },
        )),
    );
    root_window
        .log
        .callbacks
        .add_callback(Some(&*all[2]), ui_msg::WINDOW_FOCUS_LOST, None);

    let report = |all: &[Wnd]| {
        root.update();
        ctx.borrow_mut().draw.clear();
        root.draw();
        let quads = ctx.borrow().draw.quads.clone();
        say(&format!(" quads {} {}\n", quads.len(), hash_quads(&quads)));
        for (i, w) in all.iter().enumerate() {
            let mut line = format!(
                " {} {} {}{}{}{} {}",
                w.window_name(),
                rect_text(&w.get_absolute_rect()),
                w.is_shown() as i32,
                w.is_enabled() as i32,
                w.cursor_over_window() as i32,
                w.get_parent().is_some() as i32,
                w.children().len()
            );
            if kinds[i] != 0 {
                line += &format!(" {}", w.get_text_color());
            }
            if (2..=4).contains(&kinds[i]) {
                line += &format!(" {}", w.get_button_state() as i32);
            }
            say(&(line + "\n"));
        }
    };
    report(&all);
    for step in 0..150 {
        let n = next();
        let m = next();
        let what = n % 16;
        let w = all[(n >> 5) as usize % all.len()].clone();
        let kind = kinds[(n >> 5) as usize % all.len()];
        say(&format!("step {} {} {}\n", step, what, w.window_name()));
        if what < 5 {
            let mut x = (m % 700) as f32;
            let mut y = ((m >> 11) % 500) as f32;
            if what < 3 {
                let r = w.get_absolute_rect();
                x = (r.x1 + r.x2) / 2.0;
                y = (r.y1 + r.y2) / 2.0;
            }
            ctx.borrow_mut().cursor = UiVec2::new(x, y);
            let handled = root.on_mouse_action(x, y, ui_msg::WINDOW_MOUSE_MOVE);
            say(&format!(" move {} {} {}\n", num(x), num(y), handled as i32));
        } else if what < 8 {
            const ACTIONS: [i32; 6] = [
                ui_msg::WINDOW_LBUTTON_DOWN,
                ui_msg::WINDOW_LBUTTON_UP,
                ui_msg::WINDOW_RBUTTON_DOWN,
                ui_msg::WINDOW_MOUSE_WHEEL_UP,
                ui_msg::WINDOW_MOUSE_WHEEL_DOWN,
                ui_msg::WINDOW_CBUTTON_DOWN,
            ];
            let action = match what {
                5 => ui_msg::WINDOW_LBUTTON_DOWN,
                6 => ui_msg::WINDOW_LBUTTON_UP,
                _ => ACTIONS[2 + (m % 4) as usize],
            };
            if action == ui_msg::WINDOW_LBUTTON_DOWN {
                ctx.borrow_mut().mouse_down[0] = true;
            }
            if action == ui_msg::WINDOW_LBUTTON_UP {
                ctx.borrow_mut().mouse_down[0] = false;
            }
            let cursor = ctx.borrow().cursor;
            let handled = root.on_mouse_action(cursor.x, cursor.y, action);
            say(&format!(" mouse {} {}\n", action, handled as i32));
        } else if what == 8 {
            let dik = match m % 3 {
                0 => 0x1C,
                1 => 0x39,
                _ => 0x11,
            };
            let handled = root.on_keyboard_action(
                dik,
                if (m >> 2) % 4 == 0 {
                    ui_msg::WINDOW_KEY_RELEASED
                } else {
                    ui_msg::WINDOW_KEY_PRESSED
                },
            );
            let typed = root.on_text_input("a");
            say(&format!(
                " key {} {}{}\n",
                dik, handled as i32, typed as i32
            ));
        } else if what == 9 {
            let time = ctx.borrow().time_ms.wrapping_add(m % 400);
            ctx.borrow_mut().time_ms = time;
        } else if what == 10 {
            match m % 3 {
                0 => w.show(!w.is_shown()),
                1 => w.enable(!w.is_enabled()),
                _ => w.show_children((m >> 2) % 2 == 0),
            }
            if w.is(&*root) {
                w.show(true);
            }
        } else if what == 11 {
            match w.get_parent() {
                Some(parent) => {
                    if m % 2 == 0 {
                        parent.set_capture(Some(&*w), (m >> 1) % 3 != 0);
                    } else {
                        parent.set_keyboard_capture(Some(&*w), (m >> 1) % 3 != 0);
                    }
                }
                _ => {
                    if m % 5 == 0 {
                        root.reset_all();
                    }
                }
            }
        } else if what == 12 {
            match m % 6 {
                0 => options_set_current_values("grp"),
                1 => options_save_backup_values("grp"),
                2 => options_save_values("grp"),
                3 => options_undo_group("grp"),
                4 => {
                    console.borrow_mut().execute(if (m >> 3) % 2 == 0 {
                        "opt_a 0"
                    } else {
                        "opt_b 1"
                    });
                }
                _ => options_send_message_to_group("grp", "hello"),
            }
            say(&format!(
                " options {}{}{}{}\n",
                options_is_group_changed("grp") as i32,
                options_is_group_changed("none") as i32,
                console.borrow().get_bool("opt_a") as i32,
                console.borrow().get_bool("opt_b") as i32
            ));
        } else if what == 13 {
            match m % 7 {
                0 => w.set_wnd_pos(UiVec2::new(
                    ((m >> 3) % 500) as f32,
                    ((m >> 12) % 400) as f32,
                )),
                1 => w.set_width(((m >> 3) % 300) as f32),
                2 => w.set_height(((m >> 3) % 200) as f32),
                3 => {
                    if !w.is(&*root) {
                        w.set_wnd_rect(UiRect::new(
                            10.0,
                            20.0,
                            ((m >> 3) % 300) as f32,
                            ((m >> 12) % 300) as f32,
                        ));
                    }
                }
                4 => {
                    if kind != 0 {
                        w.adjust_height_to_text();
                    }
                }
                5 => {
                    if kind != 0 {
                        w.adjust_width_to_text();
                    }
                }
                _ => {
                    if kind != 0 {
                        w.set_text(TEXTS[((m >> 3) % 8) as usize]);
                    }
                }
            }
            if kind != 0 {
                say(" text [");
                escape(&w.get_text(), &mut out.borrow_mut());
                say(&format!(
                    "] {} {}\n",
                    w.get_font().is_some() as i32,
                    rect_text(&w.get_texture_rect())
                ));
            }
        } else if what == 14 {
            // A leaf moves to another parent.
            if !w.is(&*root) && w.children().is_empty() {
                let target = all[(m >> 4) as usize % all.len()].clone();
                if !target.is(&*w) {
                    if let Some(parent) = w.get_parent() {
                        parent.detach_child(&*w);
                    }
                    if m % 5 != 0 {
                        target.attach_child(&w);
                    }
                    if m % 3 == 0 {
                        target.attach_child(&w);
                    }
                    say(&format!(
                        " moved under {} {}\n",
                        target.window_name(),
                        target.is_child(&*w) as i32
                    ));
                }
            }
        } else {
            let mut line = format!(
                " handler {}",
                root.get_current_mouse_handler().window_name()
            );
            for name in ["dup", "w3", "nope", "root"] {
                line += &format!(
                    " {}",
                    root.find_child(name).map_or_else(
                        || "-".to_string(),
                        |found| found.children().len().to_string()
                    )
                );
            }
            let cursor = w.get_cursor_pos();
            line += &format!(
                " {} {} {}\n",
                num(cursor.x),
                num(cursor.y),
                w.get_message_target()
                    .map_or_else(|| "-".to_string(), |t| t.window_name())
            );
            say(&line);
            if kind == 4 {
                let (f, low, high) = w.get_opt_float_value();
                let (v, least, most) = w.get_opt_integer_value();
                say(&format!(
                    " check {}{} {}{}{} {}{}{} [{}]\n",
                    w.get_check() as i32,
                    w.get_opt_bool_value() as i32,
                    num(f),
                    num(low),
                    num(high),
                    v,
                    least,
                    most,
                    w.get_opt_token_value()
                ));
                if m % 3 == 0 {
                    w.set_check(!w.get_check());
                }
            }
        }
        report(&all);
    }

    out.borrow().clone()
}

// ---- The controls and their XML (`Ui/UiControls`, `Ui/UiXmlInit`) ----

/// The whole tree under a window, a line a window: what a layout came to.
fn dump_tree_of(w: &dyn Window, depth: i32, text: &mut String) {
    *text += &format!(
        "{} {} {} {}{}{}{}\n",
        depth,
        w.window_name(),
        rect_text(&w.get_absolute_rect()),
        w.is_shown() as i32,
        w.is_enabled() as i32,
        w.is_auto_delete() as i32,
        w.get_alignment() as i32
    );
    for child in w.children() {
        dump_tree_of(&*child, depth + 1, text);
    }
}

/// More texture descriptions for the controls' pieces.
fn dump_control_textures() -> String {
    let mut xml = String::from("<w><file name=\"ui\\controls\">");
    const FRAME: [&str; 9] = ["_lt", "_t", "_rt", "_l", "_back", "_r", "_lb", "_b", "_rb"];
    for (i, suffix) in FRAME.iter().enumerate() {
        xml += &format!(
            "<texture id=\"frm{}\" x=\"{}\" y=\"0\" width=\"{}\" height=\"{}\"/>",
            suffix,
            i * 10,
            6 + i % 3,
            5 + i / 3
        );
    }
    const OTHERS: [(&str, &str); 18] = [
        ("ln_b", "6"),
        ("ln_back", "4"),
        ("ln_e", "7"),
        ("ui_slider_e", "50"),
        ("ui_slider_d", "50"),
        ("ui_slider_button_e", "12"),
        ("ui_slider_button_d", "12"),
        ("ui_cb_listline_b", "4"),
        ("ui_cb_listline_back", "4"),
        ("ui_cb_listline_e", "4"),
        ("ui_cb_linetext_e", "30"),
        ("ui_listline_e", "20"),
        ("ui_listline_h", "20"),
        ("ui_scroll_btn_up_e", "15"),
        ("ui_scroll_btn_down_e", "15"),
        ("ui_scroll_back", "15"),
        ("ui_scroll_box", "15"),
        ("ui_checker_e", "14"),
    ];
    for (i, (id, width)) in OTHERS.iter().enumerate() {
        xml += &format!(
            "<texture id=\"{}\" x=\"{}\" y=\"40\" width=\"{}\" height=\"18\"/>",
            id,
            i * 20,
            width
        );
    }
    xml + "</file></w>"
}

fn dump_control_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let pick = |count: u32| next() % count;
    let flag = |name: &str, one_in: u32| {
        let n = next();
        if n % one_in == 0 {
            format!(
                " {}=\"{}\"",
                name,
                if (n >> 5) % 4 == 0 { "0" } else { "1" }
            )
        } else {
            String::new()
        }
    };
    let place = |row: u32| {
        let n = next();
        format!(
            " x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"",
            10 + (n % 3) * 330 + (n >> 4) % 20,
            10 + row * 150 + (n >> 9) % 20,
            60 + (n >> 13) % 240,
            16 + (n >> 18) % 110
        )
    };
    const TEXT_FONTS: [&str; 4] = ["letterica16", "graffiti22", "nope", ""];
    const TEXT_COLORS: [&str; 5] = [
        " color=\"red\"",
        " r=\"10\" g=\"200\"",
        " a=\"128\"",
        " color=\"nope\" b=\"7\"",
        "",
    ];
    let text = |tag: &str| {
        let n = next();
        const TEXTS: [&str; 5] = ["st_ok", "st_long", "Hello there", "%c[red]two\\nlines", ""];
        const ALIGNS: [&str; 4] = [
            "",
            " align=\"c\"",
            " align=\"r\" vert_align=\"b\"",
            " vert_align=\"c\" align=\"x\"",
        ];
        let font = TEXT_FONTS[((n >> 2) % 4) as usize];
        format!(
            "<{}{}{}{}{}{}>{}</{}>",
            tag,
            ALIGNS[(n % 4) as usize],
            if font.is_empty() {
                String::new()
            } else {
                format!(" font=\"{font}\"")
            },
            TEXT_COLORS[((n >> 4) % 5) as usize],
            if (n >> 7) % 3 == 0 {
                " complex_mode=\"1\""
            } else {
                ""
            },
            if (n >> 9) % 4 == 0 {
                " x=\"3\" y=\"-2\""
            } else {
                ""
            },
            TEXTS[((n >> 11) % 5) as usize],
            tag
        )
    };
    let state_colors = || {
        let n = next();
        if n % 3 == 0 {
            return String::new();
        }
        format!(
            "<text_color><e{}/>{}{}</text_color>",
            TEXT_COLORS[((n >> 2) % 5) as usize],
            if (n >> 5) % 2 == 0 {
                format!("<h{}/>", TEXT_COLORS[((n >> 6) % 5) as usize])
            } else {
                String::new()
            },
            if (n >> 9) % 2 == 0 {
                format!("<d{}/><t r=\"1\"/>", TEXT_COLORS[((n >> 10) % 5) as usize])
            } else {
                String::new()
            }
        )
    };
    const COLORS: [&str; 5] = [
        " color=\"red\"",
        " r=\"10\" g=\"200\"",
        " a=\"128\"",
        " color=\"nope\" b=\"7\"",
        "",
    ];
    const TEXTURES: [&str; 7] = ["box", "frm", "ln", "slider", "ui\\raw_tex", "btn", ""];
    const MODES: [&str; 8] = [
        "",
        "horz",
        "back",
        "down",
        "from_center",
        "vert_from_center",
        "vert",
        "odd",
    ];
    const IDS: [&str; 4] = ["st_ok", "tok_b", "tok_c", "tok_b"];
    const TABTEX: [&str; 3] = [
        "<texture>btn</texture>",
        "<texture_e>btn_e</texture_e><texture_h>btn_h</texture_h><texture_t>nothing</texture_t><texture_d></texture_d>",
        "",
    ];
    const FONTS: [&str; 4] = ["letterica16", "graffiti22", "nope", ""];
    const OPTS: [&str; 2] = ["opt_f", "opt_i"];
    const FORMATS: [&str; 6] = [
        "",
        " format=\"%.2f\"",
        " format=\"%5.1f|\"",
        " format=\"v=%+.3f%%\"",
        " format=\"%-7.1fx\"",
        " format=\"%08.2f\"",
    ];
    const CHECKTEX: [&str; 4] = ["<texture>chk</texture>", "<texture></texture>", "", ""];
    const MIRRORS: [&str; 5] = [
        "",
        " mirror=\"h\"",
        " mirror=\"v\"",
        " mirror=\"b\"",
        " mirror=\"x\"",
    ];
    const ALIGNMENTS: [&str; 7] = [
        "",
        " alignment=\"c\"",
        " alignment=\"r\"",
        " alignment=\"t\"",
        " alignment=\"b\"",
        " alignment=\"l\"",
        " alignment=\"q\"",
    ];
    const TEXRECT: [&str; 4] = [
        " x=\"2\" y=\"3\" width=\"20\" height=\"10\"",
        " width=\"5\"",
        "",
        "",
    ];
    let mut xml = String::new();
    xml += "<w>\n";
    xml += "<view";
    xml += &place(0);
    xml += &flag("right_ident", 3);
    xml += &flag("left_ident", 3);
    xml += &flag("top_indent", 3);
    xml += &flag("bottom_indent", 3);
    xml += " vert_interval=\"";
    xml += &pick(5).to_string();
    xml += "\"";
    xml += &flag("inverse_dir", 5);
    xml += &flag("flip_vert", 4);
    xml += &flag("always_show_scroll", 2);
    xml += &flag("can_select", 2);
    if pick(3) == 0 {
        xml += " scroll_profile=\"other\"";
    }
    xml += ">";
    let count1 = pick(4);
    for _ in 0..count1 {
        xml += &text("text");
    }
    xml += "</view>\n";
    xml += "<frame";
    xml += &place(0);
    xml += ">";
    if pick(4) != 0 {
        xml += "<texture";
        xml += COLORS[pick(5) as usize];
        xml += ">";
        xml += TEXTURES[pick(6) as usize];
        xml += "</texture>";
    }
    xml += "</frame>\n";
    xml += "<line";
    xml += &place(0);
    xml += &flag("vertical", 3);
    xml += &flag("stretch", 2);
    xml += ">";
    if pick(5) != 0 {
        xml += "<texture";
        xml += COLORS[pick(5) as usize];
        xml += ">";
        xml += TEXTURES[pick(6) as usize];
        xml += "</texture>";
    }
    if pick(2) == 0 {
        xml += "<title x=\"2\" y=\"1\" width=\"50\" height=\"14\">";
        xml += &text("text");
        xml += "</title>";
    }
    xml += "</line>\n";
    xml += "<bar";
    xml += &place(1);
    if pick(4) == 0 {
        xml += " horz=\"1\"";
    }
    xml += " mode=\"";
    xml += MODES[pick(8) as usize];
    xml += "\" min=\"";
    xml += &pick(3).to_string();
    xml += "\" max=\"";
    xml += &pick(12).to_string();
    xml += "\" pos=\"";
    xml += &pick(10).to_string();
    xml += "\"";
    if pick(3) == 0 {
        xml += " inertion=\"0.25\"";
    }
    xml += "><progress";
    if pick(2) == 0 {
        xml += " x=\"2\" y=\"3\" width=\"40\" height=\"10\"";
    }
    xml += &flag("stretch", 2);
    xml += "><texture";
    if pick(3) == 0 {
        xml += " x=\"1\" y=\"2\" width=\"30\" height=\"8\"";
    }
    xml += ">";
    xml += TEXTURES[pick(6) as usize];
    xml += "</texture></progress>";
    if pick(3) != 0 {
        xml += "<background";
        if pick(2) == 0 {
            xml += " x=\"0\" y=\"0\" width=\"44\" height=\"12\"";
        }
        xml += ">";
        if pick(4) != 0 {
            xml += "<texture>box</texture>";
        }
        xml += "</background>";
    }
    if pick(2) == 0 {
        xml += "<min_color";
        xml += COLORS[pick(5) as usize];
        xml += "/><middle_color r=\"0\" g=\"255\" b=\"0\"/><max_color";
        xml += COLORS[pick(5) as usize];
        xml += "/>";
    }
    xml += "</bar>\n";
    xml += "<tabs";
    xml += &place(1);
    xml += &flag("radio", 2);
    xml += ">";
    if pick(4) != 0 {
        xml += "<options_item entry=\"opt_tok\" group=\"grp\"/>";
    }
    let count1 = pick(5);
    for i1 in 0..count1 {
        xml += "<button id=\"";
        xml += IDS[pick(4) as usize];
        xml += "\" x=\"";
        xml += &(i1 * 62).to_string();
        xml += "\" y=\"0\" width=\"60\" height=\"22\"";
        xml += &flag("frame_mode", 4);
        xml += &flag("vertical", 4);
        if pick(5) == 0 {
            xml += " accel=\"kSPACE\" accel_ext=\"DIK_F5\" hint=\"st_ok\"";
        }
        xml += ">";
        xml += TABTEX[pick(3) as usize];
        if pick(2) == 0 {
            xml += "<texture_offset x=\"1\" y=\"2\"/>";
        }
        xml += &text("text");
        xml += &state_colors();
        if pick(3) == 0 {
            xml += "<sound_h>ui\\hover</sound_h><sound_t>ui\\click</sound_t>";
        }
        xml += "</button>";
    }
    xml += "</tabs>\n";
    xml += "<list";
    xml += &place(1);
    xml += " item_height=\"";
    xml += &(12 + pick(14)).to_string();
    xml += "\"";
    xml += &flag("always_show_scroll", 2);
    xml += &flag("can_select", 4);
    xml += ">";
    if pick(3) != 0 {
        xml += "<font font=\"";
        xml += FONTS[pick(4) as usize];
        xml += "\"";
        xml += COLORS[pick(5) as usize];
        xml += "/>";
    }
    xml += "</list>\n";
    xml += "<edit";
    xml += &place(2);
    if pick(3) == 0 {
        xml += " max_symb_count=\"";
        xml += &(3 + pick(9)).to_string();
        xml += "\"";
    }
    xml += &flag("num_only", 5);
    xml += &flag("read_only", 7);
    xml += &flag("file_name_mode", 4);
    xml += &flag("password", 4);
    xml += ">";
    if pick(4) != 0 {
        xml += "<texture>ln</texture>";
    }
    if pick(3) != 0 {
        xml += &text("text");
    }
    xml += &state_colors();
    xml += "</edit>\n";
    xml += "<combo";
    xml += &place(2);
    if pick(2) == 0 {
        xml += " list_length=\"";
        xml += &pick(7).to_string();
        xml += "\"";
    }
    xml += ">";
    if pick(4) != 0 {
        xml += "<options_item entry=\"opt_tok\" group=\"grp\"/>";
    }
    if pick(2) == 0 {
        xml += "<list_font font=\"";
        xml += FONTS[pick(4) as usize];
        xml += "\"";
        xml += COLORS[pick(5) as usize];
        xml += "/>";
    }
    xml += &state_colors();
    xml += "</combo>\n";
    xml += "<track";
    xml += &place(2);
    xml += &flag("is_integer", 3);
    xml += &flag("invert", 3);
    if pick(2) == 0 {
        xml += " step=\"0.25\"";
    }
    if pick(2) == 0 {
        xml += " min=\"";
        xml += &pick(3).to_string();
        xml += "\" max=\"";
        xml += &pick(6).to_string();
        xml += "\"";
    }
    xml += ">";
    if pick(4) != 0 {
        xml += "<options_item entry=\"";
        xml += OPTS[pick(2) as usize];
        xml += "\" group=\"grp\"/>";
    }
    if pick(3) != 0 {
        xml += "<output_wnd x=\"5\" y=\"-16\" width=\"80\" height=\"14\"";
        xml += FORMATS[pick(6) as usize];
        xml += ">";
        xml += &text("text");
        xml += "</output_wnd>";
    }
    xml += "</track>\n";
    xml += "<check";
    xml += &place(3);
    xml += ">";
    xml += CHECKTEX[pick(4) as usize];
    xml += &text("text");
    xml += &state_colors();
    if pick(4) != 0 {
        xml += "<options_item entry=\"opt_a\" group=\"grp\"/>";
    }
    xml += "</check>\n";
    xml += "<stat";
    xml += &place(3);
    xml += MIRRORS[pick(5) as usize];
    if pick(4) == 0 {
        xml += ALIGNMENTS[pick(7) as usize];
    }
    xml += &flag("heading", 4);
    if pick(5) == 0 {
        xml += " heading_angle=\"90\"";
    }
    xml += &flag("complex_mode", 3);
    xml += &flag("stretch", 2);
    if pick(4) == 0 {
        xml += " hint=\"st_ok\"";
    }
    xml += ">";
    if pick(4) != 0 {
        xml += "<texture";
        xml += TEXRECT[pick(4) as usize];
        if pick(3) == 0 {
            xml += " shader=\"hud\\add\"";
        }
        xml += COLORS[pick(5) as usize];
        xml += ">";
        xml += TEXTURES[pick(7) as usize];
        xml += "</texture>";
    }
    if pick(3) == 0 {
        xml += "<texture_offset x=\"4\" y=\"-1\"/>";
    }
    if pick(3) != 0 {
        xml += &text("text");
    }
    if pick(4) == 0 {
        xml += "<window_name>named</window_name>";
    }
    let count1 = pick(3);
    for i1 in 0..count1 {
        xml += "<auto_static x=\"";
        xml += &(i1 * 9).to_string();
        xml += "\" y=\"2\" width=\"30\" height=\"12\"><texture>box</texture>";
        xml += &text("text");
        xml += "<window_name>ignored</window_name></auto_static>";
    }
    if pick(4) == 0 {
        xml += "<auto_frameline x=\"0\" y=\"20\" width=\"40\" height=\"6\"><texture>ln</texture></auto_frameline>";
    }
    xml += "</stat>\n";
    xml += "<stat";
    xml += &place(3);
    xml += MIRRORS[pick(5) as usize];
    if pick(4) == 0 {
        xml += ALIGNMENTS[pick(7) as usize];
    }
    xml += &flag("heading", 4);
    if pick(5) == 0 {
        xml += " heading_angle=\"90\"";
    }
    xml += &flag("complex_mode", 3);
    xml += &flag("stretch", 2);
    if pick(4) == 0 {
        xml += " hint=\"st_ok\"";
    }
    xml += ">";
    if pick(4) != 0 {
        xml += "<texture";
        xml += TEXRECT[pick(4) as usize];
        if pick(3) == 0 {
            xml += " shader=\"hud\\add\"";
        }
        xml += COLORS[pick(5) as usize];
        xml += ">";
        xml += TEXTURES[pick(7) as usize];
        xml += "</texture>";
    }
    if pick(3) == 0 {
        xml += "<texture_offset x=\"4\" y=\"-1\"/>";
    }
    if pick(3) != 0 {
        xml += &text("text");
    }
    if pick(4) == 0 {
        xml += "<window_name>named</window_name>";
    }
    let count1 = pick(3);
    for i1 in 0..count1 {
        xml += "<auto_static x=\"";
        xml += &(i1 * 9).to_string();
        xml += "\" y=\"2\" width=\"30\" height=\"12\"><texture>box</texture>";
        xml += &text("text");
        xml += "<window_name>ignored</window_name></auto_static>";
    }
    if pick(4) == 0 {
        xml += "<auto_frameline x=\"0\" y=\"20\" width=\"40\" height=\"6\"><texture>ln</texture></auto_frameline>";
    }
    xml += "</stat>\n";
    xml += "<btn3";
    xml += &place(3);
    xml += " accel=\"kRETURN\"><texture>btn</texture>";
    xml += &text("text");
    xml += "</btn3>\n<btn";
    xml += &place(3);
    if pick(2) == 0 {
        xml += " accel=\"kF5\" hint=\"st_long\"";
    }
    xml += ">";
    xml += &text("text");
    xml += "</btn>\n</w>";
    let mut bars = String::new();
    if pick(4) != 0 {
        bars += "<w><default height=\"17\"";
        if pick(3) != 0 {
            bars += " height_v=\"16\"";
        }
        bars += "><left_arrow width=\"17\" height=\"17\"><texture>btn</texture></left_arrow><right_arrow width=\"17\" height=\"17\"><texture>btn</texture></right_arrow><up_arrow width=\"16\" height=\"12\"><texture>btn</texture></up_arrow><down_arrow";
        if pick(2) == 0 {
            bars += " width=\"16\" height=\"12\"";
        }
        bars += "><texture>btn</texture></down_arrow><back><texture>ln</texture></back><back_v><texture>ln</texture></back_v><box><texture>box</texture></box><box_v><texture>box</texture></box_v></default></w>";
    }

    let mut more: BTreeMap<String, String> = BTreeMap::new();
    more.insert("configs/ui/controls.xml".to_string(), xml.clone());
    more.insert(
        "configs/ui/textures_descr/ctl.xml".to_string(),
        dump_control_textures(),
    );
    if !bars.is_empty() {
        more.insert("configs/ui/scroll_bar.xml".to_string(), bars);
    }

    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let say = |text: &str| out.borrow_mut().extend_from_slice(text.as_bytes());
    say(&format!("xml {:08x}\n", crc32(&to_game_bytes(&xml))));
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_window_files_with(more), 1024.0, 768.0);
    let console = Rc::new(RefCell::new(Console::new()));
    console.borrow_mut().register_bool("opt_a", true);
    console.borrow_mut().register_float("opt_f", 0.3, 0.0, 2.0);
    console.borrow_mut().register_int("opt_i", 3, 1, 9);
    console.borrow_mut().register_token(
        "opt_tok",
        &[
            ConsoleToken {
                name: "st_ok".to_string(),
                id: 0,
            },
            ConsoleToken {
                name: "tok_b".to_string(),
                id: 1,
            },
            ConsoleToken {
                name: "tok_c".to_string(),
                id: 5,
            },
        ],
        1,
    );
    ctx.borrow_mut().console = Some(console.clone());
    let sound_out = out.clone();
    ctx.borrow_mut().play_sound = Some(Box::new(move |sound: &str| {
        sound_out
            .borrow_mut()
            .extend_from_slice(format!("  sound {sound}\n").as_bytes())
    }));
    ctx.borrow_mut().texture_size = Some(Box::new(|texture: &str| {
        if texture.starts_with("ui\\raw") {
            UiVec2::new(64.0, 32.0)
        } else {
            UiVec2::new(0.0, 0.0)
        }
    }));

    let mut layout = XmlReader::new();
    let loaded = ctx.borrow().load_xml(&mut layout, "controls.xml", "ui");
    say(&format!("layout {}\n", loaded as i32));
    let root_window = make_window(DumpLogWindow {
        base: WindowBase::new("root"),
        log: DumpLogData {
            out: out.clone(),
            callbacks: WndCallback::default(),
        },
    });
    let root: Wnd = root_window.clone();
    root.set_wnd_rect(UiRect::new(0.0, 0.0, 1024.0, 768.0));
    let sbar: Wnd = ScrollBar::new("CUIScrollBar");
    let sbar_length = (80 + pick(200)) as f32;
    let sbar_horizontal = pick(4) == 0;
    let sbar_other = pick(3) == 0;
    sbar.init_scroll_bar(
        UiVec2::new(980.0, 20.0),
        sbar_length,
        sbar_horizontal,
        if sbar_other { "other" } else { "" },
    );
    let hbar: Wnd = ScrollBar::new("hbar");
    let hbar_length = (60 + pick(200)) as f32;
    hbar.init_scroll_bar(UiVec2::new(700.0, 740.0), hbar_length, true, "default");
    let view: Wnd = ScrollView::new("CUIScrollView");
    let frame: Wnd = FrameWindow::new("CUIFrameWindow");
    let line: Wnd = FrameLine::new("CUIFrameLineWnd");
    let bar: Wnd = ProgressBar::new("CUIProgressBar");
    let tabs: Wnd = TabControl::new("CUITabControl");
    let list: Wnd = ListBox::new("CUIListBox");
    let edit: Wnd = EditBox::new("CUIEditBox");
    let combo: Wnd = ComboBox::new("CUIComboBox");
    let track: Wnd = TrackBar::new("CUITrackBar");
    let check: Wnd = CheckButton::new("CUICheckButton");
    let stat0: Wnd = Static::new("stat0");
    let stat1: Wnd = Static::new("stat1");
    let btn3: Wnd = Button3t::new("CUI3tButton");
    let btn: Wnd = Button::new("CUIButton");
    let all: Vec<Wnd> = vec![
        sbar.clone(),
        hbar.clone(),
        view.clone(),
        frame.clone(),
        line.clone(),
        bar.clone(),
        tabs.clone(),
        list.clone(),
        edit.clone(),
        combo.clone(),
        track.clone(),
        check.clone(),
        stat0.clone(),
        stat1.clone(),
        btn3.clone(),
        btn.clone(),
    ];
    let mut inits = String::new();
    inits += &(xml_init::init_scroll_view(&layout, "view", 0, &*view) as i32).to_string();
    inits += &(xml_init::init_frame_window(&layout, "frame", 0, &*frame) as i32).to_string();
    inits += &(xml_init::init_frame_line(&layout, "line", 0, &*line) as i32).to_string();
    inits += &(xml_init::init_progress_bar(&layout, "bar", 0, &*bar) as i32).to_string();
    inits += &(xml_init::init_tab_control(&layout, "tabs", 0, &*tabs) as i32).to_string();
    inits += &(xml_init::init_list_box(&layout, "list", 0, &*list) as i32).to_string();
    inits += &(xml_init::init_edit_box(&layout, "edit", 0, &*edit) as i32).to_string();
    inits += &(xml_init::init_combo_box(&layout, "combo", 0, &*combo) as i32).to_string();
    inits += &(xml_init::init_track_bar(&layout, "track", 0, &*track) as i32).to_string();
    inits += &(xml_init::init_check(&layout, "check", 0, &*check) as i32).to_string();
    inits += &(xml_init::init_static(&layout, "stat", 0, &*stat0, true, false) as i32).to_string();
    inits += &(xml_init::init_static(&layout, "stat", 1, &*stat1, false, true) as i32).to_string();
    inits += &(xml_init::init_3t_button(&layout, "btn3", 0, &*btn3) as i32).to_string();
    inits += &(xml_init::init_button(&layout, "btn", 0, &*btn) as i32).to_string();
    inits +=
        &(xml_init::init_static(&layout, "nowhere", 0, &*stat1, false, false) as i32).to_string();
    inits += &(xml_init::init_window(&layout, "nowhere", 0, &*stat1, true) as i32).to_string();
    inits += &(xml_init::init_alignment(&layout, "stat", 1, &*btn) as i32).to_string();
    let (font_color, font) = xml_init::init_font(&layout, "list:font", 0);
    inits += &(font.is_some() as i32).to_string();
    say(&format!(
        "inits {} {} {} {} {}\n",
        inits,
        font_color,
        font.map_or_else(|| "-".to_string(), |f| f.name.clone()),
        xml_init::get_color(&layout, "frame:texture", 0, 0x11223344),
        xml_init::get_color(&layout, "nowhere", 0, 0x11223344)
    ));
    for w in &all {
        root.attach_child(w);
        w.set_message_target(Some(&*root));
    }
    let list_items = pick(6);
    for i in 0..list_items {
        list.add_text_item(&format!("item {i}"));
    }
    if pick(2) == 0 {
        options_set_current_values("grp");
    }
    options_save_backup_values("grp");
    for (control, message, words) in [
        (&tabs, ui_msg::TAB_CHANGED, "  tab changed\n"),
        (&list, ui_msg::LIST_ITEM_CLICKED, "  list clicked\n"),
        (&edit, ui_msg::EDIT_TEXT_COMMIT, "  committed\n"),
    ] {
        let callback_out = out.clone();
        root_window.log.callbacks.add_callback(
            Some(&**control),
            message,
            Some(Rc::new(
                move |_: Option<&dyn Window>, _: Option<&dyn std::any::Any>| {
                    callback_out
                        .borrow_mut()
                        .extend_from_slice(words.as_bytes())
                },
            )),
        );
    }

    let report = || {
        root.update();
        ctx.borrow_mut().draw.clear();
        root.draw();
        let mut tree = String::new();
        dump_tree_of(&*root, 0, &mut tree);
        let view_selected = view.get_selected();
        let list_selected = list.get_selected_item();
        let pad_size = view.get_pad_size();
        let quads = ctx.borrow().draw.quads.clone();
        say(&format!(
            " quads {} {} tree {:08x}\n",
            quads.len(),
            hash_quads(&quads),
            crc32(&to_game_bytes(&tree))
        ));
        say(&format!(
            " bars {}/{}/{}/{} {} view {} {} {} {} {} {}{} bar {} tabs {}/{} [{}] list {}/{} {} [{}]{} edit [",
            sbar.get_scroll_pos(),
            sbar.get_min_range(),
            sbar.get_max_range(),
            sbar.get_page_size(),
            hbar.get_scroll_pos(),
            view.get_current_scroll_pos(),
            view.get_size(),
            num(pad_size.x),
            num(pad_size.y),
            num(view.get_desired_child_width()),
            view_selected.map_or_else(|| "-".to_string(), |w| w.window_name()),
            view.view_is_empty() as i32,
            num(bar.get_progress_pos()),
            tabs.get_active_index(),
            tabs.get_tabs_count(),
            tabs.get_active_id(),
            list.get_selected_index(),
            list.get_size(),
            list.get_current_scroll_pos(),
            list.get_selected_text(),
            list_selected.map_or(2, |item| item.is_item_selected() as i32)
        ));
        escape(&edit.get_edit_text(), &mut out.borrow_mut());
        let changed = options_is_group_changed("grp");
        say(&format!(
            "] combo {} [{}] track {} {} check {} options {} [{}] {} {}{}\n",
            combo.current_id(),
            combo.get_combo_text(),
            num(track.get_f_value()),
            track.get_i_value(),
            check.get_check() as i32,
            changed as i32,
            console.borrow().get_token("opt_tok"),
            num(console.borrow().get_float("opt_f")),
            console.borrow().get_int("opt_i"),
            console.borrow().get_bool("opt_a") as i32
        ));
        let output = track.tb().output_window.borrow().clone();
        if let Some(output) = output {
            say(" shown [");
            escape(&output.get_text(), &mut out.borrow_mut());
            say("]\n");
        }
    };
    let mut tree = String::new();
    dump_tree_of(&*root, 0, &mut tree);
    say(&tree);
    for w in ctx.borrow().warnings() {
        say(&format!("warning {w}\n"));
    }
    report();
    let typed: [String; 6] = [
        "a".to_string(),
        "7".to_string(),
        "/".to_string(),
        from_game_bytes(b"\xD0\x96"),
        "ab".to_string(),
        "\x05".to_string(),
    ];
    const DIKS: [i32; 6] = [0x0F, 0x1C, 0x0E, 0x01, 0x39, 0x9C];
    for step in 0..220 {
        let n = next();
        let m = next();
        let what = n % 20;
        let w = all[(n >> 5) as usize % all.len()].clone();
        say(&format!(
            "step {} {} {}\n",
            step,
            what,
            (n >> 5) as usize % all.len()
        ));
        if what < 6 {
            let r = w.get_absolute_rect();
            let mut x = r.x1 + r.width() * (m % 11) as f32 / 10.0;
            let mut y = r.y1 + r.height() * ((m >> 4) % 11) as f32 / 10.0;
            if what == 5 {
                x = (m % 1024) as f32;
                y = ((m >> 11) % 768) as f32;
            } else if (m >> 9) % 4 == 0 {
                y += ((m >> 12) % 90) as f32;
            }
            ctx.borrow_mut().cursor = UiVec2::new(x, y);
            let handled = root.on_mouse_action(x, y, ui_msg::WINDOW_MOUSE_MOVE);
            say(&format!(" move {} {} {}\n", num(x), num(y), handled as i32));
        } else if what < 10 {
            let action = if what == 6 || what == 9 {
                ui_msg::WINDOW_LBUTTON_DOWN
            } else if what == 7 {
                ui_msg::WINDOW_LBUTTON_UP
            } else if m % 2 == 0 {
                ui_msg::WINDOW_MOUSE_WHEEL_UP
            } else {
                ui_msg::WINDOW_MOUSE_WHEEL_DOWN
            };
            if action == ui_msg::WINDOW_LBUTTON_DOWN {
                ctx.borrow_mut().mouse_down[0] = true;
            }
            if action == ui_msg::WINDOW_LBUTTON_UP {
                ctx.borrow_mut().mouse_down[0] = false;
            }
            let cursor = ctx.borrow().cursor;
            let handled = root.on_mouse_action(cursor.x, cursor.y, action);
            say(&format!(" mouse {} {}\n", action, handled as i32));
        } else if what == 10 {
            let handled = root.on_keyboard_action(
                DIKS[(m % 6) as usize],
                if (m >> 3) % 5 == 0 {
                    ui_msg::WINDOW_KEY_RELEASED
                } else {
                    ui_msg::WINDOW_KEY_PRESSED
                },
            );
            say(&format!(
                " key {} {}\n",
                DIKS[(m % 6) as usize],
                handled as i32
            ));
        } else if what == 11 {
            let handled = root.on_text_input(&typed[(m % 6) as usize]);
            say(&format!(" typed {} {}\n", m % 6, handled as i32));
        } else if what == 12 {
            let time = ctx.borrow().time_ms.wrapping_add(m % 600);
            ctx.borrow_mut().time_ms = time;
        } else if what == 13 {
            match m % 8 {
                0 => options_set_current_values("grp"),
                1 => options_save_backup_values("grp"),
                2 => options_save_values("grp"),
                3 => options_undo_group("grp"),
                4 => {
                    console.borrow_mut().execute(if (m >> 3) % 2 == 0 {
                        "opt_tok tok_c"
                    } else {
                        "opt_tok st_ok"
                    });
                }
                5 => {
                    console.borrow_mut().execute(if (m >> 3) % 2 == 0 {
                        "opt_f 1.5"
                    } else {
                        "opt_i 7"
                    });
                }
                6 => {
                    console.borrow_mut().execute("opt_a 0");
                }
                _ => options_send_message_to_group("grp", "hello"),
            }
        } else {
            let k = (m >> 6) % 97;
            match m % 44 {
                0 => sbar.set_scroll_pos(k as i32 - 10),
                1 => sbar.set_scroll_range((k % 7) as i32 - 3, (k * 5) as i32),
                2 => sbar.try_scroll_inc(k % 2 == 0),
                3 => {
                    sbar.set_page_size((k % 50) as i32);
                    sbar.set_step_size((1 + k % 9) as i32);
                }
                4 => {
                    hbar.set_scroll_range(0, (k * 3) as i32);
                    hbar.try_scroll_dec(false);
                }
                5 => sbar.set_height((40 + k * 2) as f32),
                6..=8 => {
                    let added: Wnd = Static::new(&format!("added{step}"));
                    added.set_wnd_size(UiVec2::new(
                        view.get_desired_child_width(),
                        (8 + k % 40) as f32,
                    ));
                    added.set_text("Hello");
                    if k % 3 == 0 {
                        added.init_texture("box");
                    }
                    view.add_window(&added, true);
                }
                9 => {
                    if let Some(first) = view.get_item((k % 3) as usize) {
                        view.remove_window(&*first);
                    }
                }
                10 => {
                    if k % 4 == 0 {
                        view.clear_view();
                    }
                }
                11 => view.scroll_to_end(),
                12 => view.scroll_to_begin(),
                13 => {
                    if let Some(item) = view.get_item((k % 5) as usize) {
                        view.scroll_to_window(&*item);
                    }
                }
                14 => view.set_current_scroll_pos((k * 3) as i32 - 20),
                15 => view.set_selected(view.get_item((k % 4) as usize).as_deref()),
                16 => {
                    if let Some(item) = view.get_item((k % 4) as usize) {
                        item.set_height((5 + k % 60) as f32);
                        view.send_message(Some(&*item), ui_msg::CHILD_CHANGED_SIZE, None);
                    }
                }
                17 => bar.set_progress_pos(k as f32 / 9.0 - 1.0),
                18 => bar.set_progress_range((k % 5) as f32, (k % 13) as f32),
                19 => tabs.set_active_tab(IDS[(k % 4) as usize]),
                20 => tabs.set_active_tab_by_index((k % 7) as i32 - 1),
                21 => {
                    if let Some(button) = tabs.get_button_by_id(IDS[(k % 4) as usize]) {
                        say(&format!(
                            " tab button {} {}\n",
                            button.window_name(),
                            button.get_button_state() as i32
                        ));
                    }
                }
                22 | 23 => {
                    let item = list.add_text_item(&format!("more {step}"));
                    if k % 3 == 0 {
                        item.add_text_field("field", 30.0);
                    }
                    if k % 5 == 0 {
                        item.add_text_field("second", 20.0);
                    }
                }
                24 => {
                    if let Some(item) = list.get_item_by_index((k % 6) as i32 - 1) {
                        list.remove_item(&*item);
                    }
                }
                25 => {
                    if k % 5 == 0 {
                        list.remove_all();
                    }
                }
                26 => list.set_selected_index((k % 8) as i32 - 1),
                27 => list.show_selected_item(k % 2 == 0),
                28 => {
                    if let Some(item) = list.get_item_by_index((k % 4) as i32) {
                        item.set_item_text_color(0xFF00FF00u32.wrapping_add(k));
                        list.scroll_to_window(&*item);
                    }
                }
                29 => edit.set_edit_text(&match k % 3 {
                    0 => String::new(),
                    1 => "typed".to_string(),
                    _ => from_game_bytes(b"\xD0\x96\xD1\x8F"),
                }),
                30 => edit.capture_focus(k % 3 != 0),
                31 => {
                    combo.add_combo_item(&format!("entry {k}"), (k % 5) as i32);
                }
                32 => {
                    if k % 4 == 0 {
                        combo.clear_list();
                    }
                }
                33 => combo.set_item_idx((k % 6) as i32 - 1),
                34 => combo.set_item_token((k % 7) as i32),
                35 => combo.show_list(k % 3 != 0),
                36 => combo.disable_id((k % 6) as i32),
                37 => {
                    combo.enable_id((k % 6) as i32);
                    combo.set_combo_text_color(0xFF112233, 0xFF445566);
                }
                38 => track.set_f_value(k as f32 / 20.0 - 0.5),
                39 => track.set_i_value((k % 12) as i32),
                40 => {
                    if k % 6 == 0 {
                        track.set_opt_i_bounds((k % 4) as i32, (k % 11) as i32);
                    } else {
                        track.set_opt_f_bounds(0.5, (k % 5) as f32);
                    }
                }
                41 => w.show(!w.is_shown()),
                42 => w.enable(!w.is_enabled()),
                _ => line.title().set_text(&format!("title {k}")),
            }
            say(&format!(" did {} {}\n", m % 44, k));
        }
        report();
    }
    for w in ctx.borrow().warnings() {
        say(&format!("warning {w}\n"));
    }

    out.borrow().clone()
}

// ---- The games' layouts through `Ui/UiXmlInit` ----

fn dump_layouts(folder: &str) -> Vec<u8> {
    // The converted data of Shadow of Chernobyl keeps its configs in "config"; the
    // workspace's converted data has no font tables, so every font gets a made-up
    // one.
    let configs = config_folder_of(folder);
    let config_name = if configs.len() > folder.len() {
        configs[folder.len() + 1..].to_string()
    } else {
        "configs".to_string()
    };
    let disk = disk_file_system(folder);
    let place = move |path: &str| {
        if path.starts_with("configs/") {
            format!("{}{}", config_name, &path[7..])
        } else {
            path.to_string()
        }
    };
    let mut table = String::from("[symbol_coords]\nheight = 16\n");
    for c in 32..256 {
        table += &format!(
            "{} = {}, {}, {}, 16\n",
            c,
            (c % 64) * 12,
            (c / 64) * 16,
            (c % 64) * 12 + 5 + c % 7
        );
    }
    let (read_disk, read_place) = (disk.clone(), place.clone());
    let (list_disk, list_place) = (disk, place);
    let fs = UiFileSystem {
        read: Rc::new(move |path: &str| {
            if path.starts_with("textures/") && path.len() > 4 && path.ends_with(".ini") {
                Some(table.clone())
            } else {
                read_disk.read(&read_place(path))
            }
        }),
        list: Rc::new(move |path: &str, mask: &str| list_disk.list(&list_place(path), mask)),
    };
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &fs, 1024.0, 768.0);
    ctx.borrow_mut().console = Some(Rc::new(RefCell::new(Console::new())));
    let mut out: Vec<u8> = Vec::new();
    let mut nodes = 0usize;
    for name in fs.list("configs/ui", "*.xml") {
        let mut xml = XmlReader::new();
        let loaded = ctx.borrow().load_xml(&mut xml, &name, "ui");
        let Some(root) = xml.root().filter(|_| loaded) else {
            continue;
        };
        // Every node under the root, and every node under the first of each name there.
        let mut paths: Vec<(String, i32)> = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        for child in &root.children {
            if seen.contains(&child.name.as_str()) {
                continue;
            }
            seen.push(&child.name);
            for i in 0..root.child_count(&child.name) {
                paths.push((child.name.clone(), i));
            }
            let mut under: Vec<&str> = Vec::new();
            for inner in &child.children {
                if under.contains(&inner.name.as_str()) {
                    continue;
                }
                under.push(&inner.name);
                for i in 0..child.child_count(&inner.name) {
                    paths.push((format!("{}:{}", child.name, inner.name), i));
                }
            }
        }
        out.extend_from_slice(format!("file {} {}\n", name, paths.len()).as_bytes());
        for (path, index) in &paths {
            let index = *index;
            let mut oks = String::new();
            let mut details = String::new();
            for kind in 0..15 {
                let (w, ok): (Wnd, bool) = match kind {
                    0 => {
                        let s: Wnd = Static::new("CUIStatic");
                        let ok = xml_init::init_static(&xml, path, index, &*s, true, false);
                        (s, ok)
                    }
                    1 => {
                        let s: Wnd = Static::new("CUIStatic");
                        let ok = xml_init::init_static(&xml, path, index, &*s, false, true);
                        (s, ok)
                    }
                    2 => {
                        let s: Wnd = Button::new("CUIButton");
                        let ok = xml_init::init_button(&xml, path, index, &*s);
                        (s, ok)
                    }
                    3 => {
                        let s: Wnd = Button3t::new("CUI3tButton");
                        let ok = xml_init::init_3t_button(&xml, path, index, &*s);
                        (s, ok)
                    }
                    4 => {
                        let s: Wnd = CheckButton::new("CUICheckButton");
                        let ok = xml_init::init_check(&xml, path, index, &*s);
                        (s, ok)
                    }
                    5 => {
                        let s: Wnd = FrameWindow::new("CUIFrameWindow");
                        let ok = xml_init::init_frame_window(&xml, path, index, &*s);
                        (s, ok)
                    }
                    6 => {
                        let s: Wnd = FrameLine::new("CUIFrameLineWnd");
                        let ok = xml_init::init_frame_line(&xml, path, index, &*s);
                        (s, ok)
                    }
                    7 => {
                        let s: Wnd = ProgressBar::new("CUIProgressBar");
                        let ok = xml_init::init_progress_bar(&xml, path, index, &*s);
                        (s, ok)
                    }
                    8 => {
                        let s: Wnd = ScrollView::new("CUIScrollView");
                        let ok = xml_init::init_scroll_view(&xml, path, index, &*s);
                        (s, ok)
                    }
                    9 => {
                        let s: Wnd = ListBox::new("CUIListBox");
                        let ok = xml_init::init_list_box(&xml, path, index, &*s);
                        // A node with `<text>` children puts statics in the list, which the C++
                        // list box takes for its items: nothing is selected there.
                        if s.get_size() == 0 {
                            s.add_text_item("one");
                            s.add_text_item("st_two").add_text_field("field", 40.0);
                            s.set_selected_index(1);
                        }
                        (s, ok)
                    }
                    10 => {
                        let s: Wnd = TabControl::new("CUITabControl");
                        let ok = xml_init::init_tab_control(&xml, path, index, &*s);
                        (s, ok)
                    }
                    11 => {
                        let s: Wnd = EditBox::new("CUIEditBox");
                        let ok = xml_init::init_edit_box(&xml, path, index, &*s);
                        (s, ok)
                    }
                    12 => {
                        let s: Wnd = ComboBox::new("CUIComboBox");
                        let ok = xml_init::init_combo_box(&xml, path, index, &*s);
                        s.add_combo_item("first", 3);
                        s.add_combo_item("second", 4);
                        s.set_item_token(4);
                        s.show_list(true);
                        (s, ok)
                    }
                    13 => {
                        let s: Wnd = TrackBar::new("CUITrackBar");
                        let ok = xml_init::init_track_bar(&xml, path, index, &*s);
                        s.set_f_value(0.5);
                        (s, ok)
                    }
                    _ => {
                        let s: Wnd = PlainWindow::new("");
                        let ok = xml_init::init_window(&xml, path, index, &*s, true);
                        (s, ok)
                    }
                };
                oks += if ok { "1" } else { "0" };
                w.update();
                ctx.borrow_mut().draw.clear();
                w.draw();
                {
                    let ui = ctx.borrow();
                    details += &format!(
                        "{} {} {}\n",
                        kind,
                        ui.draw.quads.len(),
                        hash_quads(&ui.draw.quads)
                    );
                }
                dump_tree_of(&*w, 0, &mut details);
                if kind < 5 {
                    details += &format!(
                        "text [{}] {} {} {} {} [{}]\n",
                        w.get_text(),
                        w.get_text_color(),
                        w.get_texture_color(),
                        rect_text(&w.get_texture_rect()),
                        w.get_stretch_texture() as i32,
                        w.st().item.borrow().texture()
                    );
                }
                window_destroy(&*w);
            }
            nodes += 1;
            out.extend_from_slice(
                format!(
                    " {} {} {} {:08x}\n",
                    path,
                    index,
                    oks,
                    crc32(&to_game_bytes(&details))
                )
                .as_bytes(),
            );
        }
    }
    let ui = ctx.borrow();
    out.extend_from_slice(format!("nodes {} warnings {}\n", nodes, ui.warnings().len()).as_bytes());
    for w in ui.warnings() {
        out.push(b' ');
        escape(w, &mut out);
        out.push(b'\n');
    }
    out
}

// ---- Dialogs, their holders and message boxes (`Ui/UiDialog`) ----

struct DumpDialogData {
    out: Rc<RefCell<Vec<u8>>>,
    stops: Cell<bool>,
    cursor: Cell<bool>,
    centers: Cell<bool>,
}

fn dump_dialog_stops(this: &dyn Window) -> bool {
    window_data::<DumpDialogData>(this).stops.get()
}

fn dump_dialog_cursor(this: &dyn Window) -> bool {
    window_data::<DumpDialogData>(this).cursor.get()
}

fn dump_dialog_centers(this: &dyn Window) -> bool {
    window_data::<DumpDialogData>(this).centers.get()
}

fn dump_dialog_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    msg: i32,
    data: Option<&dyn std::any::Any>,
) {
    let d = window_data::<DumpDialogData>(this);
    d.out.borrow_mut().extend_from_slice(
        format!(
            "  {} msg {} {}\n",
            this.window_name(),
            sender.map_or_else(|| "-".to_string(), |s| s.window_name()),
            msg
        )
        .as_bytes(),
    );
    window_send_message(this, sender, msg, data);
}

noolith_data::window_type! {
    pub struct DumpDialog { dlg: noolith_data::ui::dialog::DialogWndData, dump: DumpDialogData }
    show => dialog_show,
    on_keyboard_action => dialog_on_keyboard_action,
    on_destroy => dialog_on_destroy,
    stop_any_move => dump_dialog_stops,
    need_cursor => dump_dialog_cursor,
    need_center_cursor => dump_dialog_centers,
    send_message => dump_dialog_send_message,
}

fn dump_holder_state(name: &str, holder: &DialogHolder) -> String {
    format!(
        " {} {} [{}] {}",
        name,
        holder.open_count(),
        holder
            .top_input_receiver()
            .map_or_else(|| "-".to_string(), |top| top.window_name()),
        holder.need_cursor() as i32
    )
}

fn dump_ui_dialog_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let pick = |count: u32| next() % count;
    const TYPES: [&str; 12] = [
        "ok",
        "info",
        "yes_no",
        "yes_no_cancel",
        "yes_no_copy",
        "direct_ip",
        "ra_login",
        "password",
        "quit_windows",
        "quit_game",
        "odd",
        "",
    ];
    const PARTS: [&str; 14] = [
        "picture",
        "message_text",
        "button_ok",
        "button_yes",
        "button_no",
        "button_cancel",
        "button_copy",
        "edit_host",
        "cap_host",
        "edit_password",
        "cap_password",
        "edit_user_password",
        "cap_user_password",
        "edit_login",
    ];
    let mut boxes = String::from("<w>");
    for t in 0..4 {
        let n = next();
        boxes += &format!(
            "<box{} type=\"{}\" x=\"{}\" y=\"{}\" width=\"400\" height=\"200\"{}><texture>box</texture>",
            t,
            TYPES[(n % 12) as usize],
            100 + (n >> 5) % 300,
            80 + (n >> 9) % 300,
            if (n >> 14) % 4 == 0 {
                " alignment=\"c\""
            } else {
                ""
            }
        );
        for (p, part) in PARTS.iter().enumerate() {
            let m = next();
            if m % 4 == 0 {
                continue;
            }
            boxes += &format!(
                "<{} x=\"{}\" y=\"{}\" width=\"70\" height=\"24\">",
                part,
                10 + (p % 5) * 75,
                20 + (p / 5) * 50
            );
            if (2..=6).contains(&p) {
                boxes += "<texture>btn</texture>";
            }
            if (m >> 3) % 3 != 0 {
                boxes += &format!(
                    "<text{}>{}</text>",
                    if (m >> 5) % 2 == 0 {
                        " font=\"graffiti22\""
                    } else {
                        ""
                    },
                    if p == 1 { "st_long" } else { "st_ok" }
                );
            }
            boxes += &format!("</{part}>");
        }
        boxes += &format!("</box{t}>");
    }
    boxes += "</w>";
    let mut more: BTreeMap<String, String> = BTreeMap::new();
    let have_boxes = pick(9) != 0;
    if have_boxes {
        more.insert("configs/ui/message_box.xml".to_string(), boxes.clone());
    }
    more.insert(
        "configs/ui/textures_descr/ctl.xml".to_string(),
        dump_control_textures(),
    );

    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let say = |text: &str| out.borrow_mut().extend_from_slice(text.as_bytes());
    let teller = |words: &'static str| {
        let out = out.clone();
        move || out.borrow_mut().extend_from_slice(words.as_bytes())
    };
    say(&format!(
        "xml {:08x} {}\n",
        crc32(&to_game_bytes(&boxes)),
        have_boxes as i32
    ));
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_window_files_with(more), 1024.0, 768.0);
    let sound_out = out.clone();
    ctx.borrow_mut().play_sound = Some(Box::new(move |sound: &str| {
        sound_out
            .borrow_mut()
            .extend_from_slice(format!("  sound {sound}\n").as_bytes())
    }));
    set_current_dialog_holder(None);
    let holder = DialogHolder::new();
    let second = DialogHolder::new();
    say(&format!(
        "current {}\n",
        current_dialog_holder().is_some_and(|h| Rc::ptr_eq(&h, &holder)) as i32
    ));
    let log: Wnd = make_window(DumpLogWindow {
        base: WindowBase::new("log"),
        log: DumpLogData {
            out: out.clone(),
            callbacks: WndCallback::default(),
        },
    });

    // A plain dialog with two buttons and an edit box.
    let plain_dialog = make_window(DumpDialog {
        base: WindowBase::new("plain"),
        dlg: noolith_data::ui::dialog::DialogWndData::default(),
        dump: DumpDialogData {
            out: out.clone(),
            stops: Cell::new(true),
            cursor: Cell::new(true),
            centers: Cell::new(true),
        },
    });
    dialog_construct(&*plain_dialog);
    let plain: Wnd = plain_dialog.clone();
    plain.set_wnd_rect(UiRect::new(50.0, 50.0, 450.0, 350.0));
    let flags = next();
    plain_dialog.dump.stops.set(flags % 2 == 0);
    plain_dialog.dump.cursor.set((flags >> 1) % 3 != 0);
    plain_dialog.dump.centers.set((flags >> 3) % 2 == 0);
    plain_dialog.dlg.work_in_pause.set((flags >> 4) % 2 == 0);
    let first: Wnd = Button3t::new("first");
    first.set_wnd_rect(UiRect::new(10.0, 10.0, 110.0, 40.0));
    first.init_3t_texture("btn");
    first.add_accelerator(0x1C);
    let other: Wnd = Button3t::new("other");
    other.set_wnd_rect(UiRect::new(120.0, 10.0, 220.0, 40.0));
    other.init_3t_texture("btn");
    other.add_accelerator(0x100);
    let edit: Wnd = EditBox::new("edit");
    edit.set_wnd_rect(UiRect::new(10.0, 60.0, 210.0, 84.0));
    for w in [&first, &other, &edit] {
        w.set_auto_delete(true);
        plain.attach_child(w);
    }

    // A script dialog with registered controls, callbacks and hooks.
    let script: Wnd = ScriptWnd::new();
    script.set_wnd_rect(UiRect::new(300.0, 200.0, 800.0, 600.0));
    let a: Wnd = Button3t::new("unnamed");
    a.set_wnd_rect(UiRect::new(20.0, 20.0, 140.0, 50.0));
    a.init_3t_texture("btn");
    a.set_auto_delete(true);
    script.attach_child(&a);
    script.register_named(&*a, "btn_a");
    let check: Wnd = CheckButton::new("chk");
    check.set_wnd_rect(UiRect::new(20.0, 60.0, 140.0, 80.0));
    check.init_check_button("chk");
    check.set_auto_delete(true);
    script.attach_child(&check);
    script.register(&*check);
    let list: Wnd = ListBox::new("list");
    list.set_wnd_rect(UiRect::new(160.0, 20.0, 360.0, 120.0));
    list.init_scroll_view();
    list.set_auto_delete(true);
    script.attach_child(&list);
    script.register_named(&*list, "list");
    for i in 0..4 {
        list.add_text_item(&format!("row {i}"));
    }
    let box_a = MessageBoxEx::new();
    let box_b = MessageBoxEx::new();
    let template_a = pick(5);
    let template_b = pick(5);
    box_a.init_message_box(&format!("box{template_a}"));
    box_b.init_message_box(&format!("box{template_b}"));
    box_a.set_text("st_long");
    box_b.set_text("plain words");
    box_a.set_message_target(Some(&*log));
    box_b.set_message_target(Some(&*script));
    box_a.set_on_ok(Some(Rc::new(teller("  box a ok\n"))));
    box_a.set_on_no(Some(Rc::new(teller("  box a no\n"))));
    {
        let (out, plain) = (out.clone(), Rc::downgrade(&plain));
        box_b.set_on_ok(Some(Rc::new(move || {
            out.borrow_mut().extend_from_slice(b"  box b ok\n");
            if let Some(plain) = plain.upgrade() {
                plain.show_dialog(true);
            }
        })));
    }
    let hooks = next();
    {
        let (out, script_weak, box_a) =
            (out.clone(), Rc::downgrade(&script), Rc::downgrade(&box_a));
        script.add_script_callback(
            "btn_a",
            ui_msg::BUTTON_CLICKED,
            Some(Rc::new(move || {
                let sender = script_weak
                    .upgrade()
                    .and_then(|script| script.last_sender())
                    .map_or_else(|| "-".to_string(), |s| s.window_name());
                out.borrow_mut()
                    .extend_from_slice(format!("  script clicked {sender}\n").as_bytes());
                if let Some(box_a) = box_a.upgrade() {
                    box_a.show_dialog(true);
                }
            })),
        );
    }
    {
        let (out, script_weak) = (out.clone(), Rc::downgrade(&script));
        script.add_script_callback(
            "chk",
            ui_msg::BUTTON_CLICKED,
            Some(Rc::new(move || {
                out.borrow_mut().extend_from_slice(b"  script check\n");
                if let Some(script) = script_weak.upgrade() {
                    script.hide_dialog();
                }
            })),
        );
    }
    script.add_script_callback("list", ui_msg::LIST_ITEM_CLICKED, None);
    script.add_script_callback(
        "btn_a",
        ui_msg::BUTTON_CLICKED,
        Some(Rc::new(teller("  never\n"))),
    );
    if hooks % 2 == 0 {
        let (out, script_weak) = (out.clone(), Rc::downgrade(&script));
        *script.sw().on_keyboard.borrow_mut() = Some(Rc::new(move |dik: i32, action: i32| {
            out.borrow_mut()
                .extend_from_slice(format!("  script key {dik} {action}\n").as_bytes());
            dik == 0x39
                || script_weak
                    .upgrade()
                    .is_some_and(|script| script.on_keyboard_base(dik, action))
        }));
    }
    let updates = Rc::new(Cell::new(0));
    if (hooks >> 1) % 2 == 0 {
        let (updates, script_weak) = (updates.clone(), Rc::downgrade(&script));
        *script.sw().on_update.borrow_mut() = Some(Rc::new(move || {
            updates.set(updates.get() + 1);
            if let Some(script) = script_weak.upgrade() {
                script.update_base();
            }
        }));
    }
    if (hooks >> 2) % 2 == 0 {
        let out = out.clone();
        *script.sw().on_dispatch.borrow_mut() = Some(Rc::new(move |cmd: i32, param: i32| {
            out.borrow_mut()
                .extend_from_slice(format!("  script dispatch {cmd} {param}\n").as_bytes());
            cmd > param
        }));
    }
    say(&format!(
        "boxes {} {} [{}] [{}]\n",
        box_a.message_box().message_box_style() as i32,
        box_b.message_box().message_box_style() as i32,
        box_a.get_text(),
        box_b.get_text()
    ));
    {
        let mut tree = String::new();
        dump_tree_of(&*box_a, 0, &mut tree);
        dump_tree_of(&*box_b, 0, &mut tree);
        say(&tree);
    }
    box_a.message_box().set_message_host("10.0.0.1:5445");
    box_a.message_box().set_message_password("secret");
    say(&format!(
        "host [{}] [{}] [{}]\n",
        box_a.get_host(),
        box_a.get_password(),
        box_b.get_host()
    ));

    let box_a_window: Wnd = box_a.clone();
    let box_b_window: Wnd = box_b.clone();
    let dialogs: [Wnd; 4] = [plain.clone(), script.clone(), box_a_window, box_b_window];
    let report = || {
        holder.on_frame();
        second.on_frame();
        ctx.borrow_mut().draw.clear();
        holder.do_render_dialogs();
        second.do_render_dialogs();
        let (quads, cursor_visible, cursor) = {
            let ui = ctx.borrow();
            (ui.draw.quads.clone(), ui.cursor_visible, ui.cursor)
        };
        let mut line = format!(" quads {} {}", quads.len(), hash_quads(&quads));
        line += &dump_holder_state("holder", &holder);
        line += &dump_holder_state("second", &second);
        line += &format!(
            " cursor {} {} {} dialogs",
            cursor_visible as i32,
            num(cursor.x),
            num(cursor.y)
        );
        for d in &dialogs {
            let on = match d.get_holder() {
                Some(h) if Rc::ptr_eq(&h, &holder) => "h",
                Some(h) if Rc::ptr_eq(&h, &second) => "s",
                _ => "-",
            };
            line += &format!(
                " {}{}{}{}",
                d.is_shown() as i32,
                d.is_enabled() as i32,
                on,
                holder.is_dialog_open(&**d) as i32
            );
        }
        line += &format!(
            " updates {} check {} list {} edit [",
            updates.get(),
            check.get_check() as i32,
            list.get_selected_index()
        );
        say(&line);
        escape(&edit.get_edit_text(), &mut out.borrow_mut());
        say("]\n");
    };
    report();
    const DIKS: [i32; 7] = [0x1C, 0x01, 0x39, 0x0F, 0x9C, 0x0E, 0x11];
    for step in 0..160 {
        let n = next();
        let m = next();
        let what = n % 18;
        let d = dialogs[((n >> 5) % 4) as usize].clone();
        let h = if (n >> 7) % 5 == 0 {
            second.clone()
        } else {
            holder.clone()
        };
        say(&format!("step {} {} {}\n", step, what, (n >> 5) % 4));
        let mut taken = false;
        if what < 3 {
            d.show_dialog(m % 2 == 0);
        } else if what == 3 {
            d.hide_dialog();
        } else if what == 4 {
            match m % 3 {
                0 => second.start_dialog(&d, false),
                1 => h.stop_dialog(&*d),
                _ => set_current_dialog_holder(Some(if m % 2 == 0 { &second } else { &holder })),
            }
        } else if what < 9 {
            let mut x = (m % 1024) as f32;
            let mut y = ((m >> 11) % 768) as f32;
            if what < 8 {
                // Onto one of the top dialog's children.
                if let Some(top) = h.top_input_receiver() {
                    let children = top.children();
                    if !children.is_empty() {
                        let r = children[m as usize % children.len()].get_absolute_rect();
                        x = r.x1 + r.width() * ((m >> 4) % 11) as f32 / 10.0;
                        y = r.y1
                            + r.height() * ((m >> 8) % 11) as f32 / 10.0
                            + ((m >> 12) % 3) as f32 * 22.0;
                        if what == 7 {
                            x = (r.x1 + r.x2) / 2.0;
                            y = (r.y1 + r.y2) / 2.0;
                        }
                    }
                }
            }
            taken = h.on_mouse_move(x, y);
            if what == 7 {
                // A click: there, seen, pressed and let go.
                h.on_frame();
                h.on_mouse_button(0, true);
                taken = h.on_mouse_button(0, false);
            }
        } else if what < 12 {
            taken = h.on_mouse_button(
                if what == 11 { (m % 5) as i32 - 1 } else { 0 },
                what == 9 || (what == 11 && (m >> 3) % 2 == 0),
            );
        } else if what == 12 {
            taken = h.on_mouse_wheel(if m % 2 == 0 { 1.0 } else { -1.0 });
        } else if what == 13 {
            taken = h.on_key(DIKS[(m % 7) as usize], (m >> 3) % 4 != 0);
        } else if what == 14 {
            taken = if m % 2 == 0 {
                h.on_key_hold(DIKS[((m >> 1) % 7) as usize])
            } else {
                h.on_text_input(if m % 4 == 1 { "x" } else { "9" })
            };
        } else if what == 15 {
            let time = ctx.borrow().time_ms.wrapping_add(m % 500);
            ctx.borrow_mut().time_ms = time;
        } else if what == 16 {
            taken = d.dispatch((m % 7) as i32, ((m >> 3) % 7) as i32);
        } else {
            d.enable(m % 3 != 0);
            taken = d.work_in_pause();
        }
        say(&format!(" taken {}\n", taken as i32));
        report();
    }
    for w in ctx.borrow().warnings() {
        say(&format!("warning {w}\n"));
    }
    // A dialog stopped on a holder that is not its own stays on its own: it comes
    // off both before it goes.
    for d in &dialogs {
        holder.stop_dialog(&**d);
        second.stop_dialog(&**d);
    }
    for d in &dialogs {
        window_destroy(&**d);
    }
    say(&format!(
        "left {}{}\n",
        holder.open_count(),
        second.open_count()
    ));

    out.borrow().clone()
}

fn dump_message_boxes(folder: &str) -> Vec<u8> {
    let configs = config_folder_of(folder);
    let config_name = if configs.len() > folder.len() {
        configs[folder.len() + 1..].to_string()
    } else {
        "configs".to_string()
    };
    let disk = disk_file_system(folder);
    let place = move |path: &str| {
        if path.starts_with("configs/") {
            format!("{}{}", config_name, &path[7..])
        } else {
            path.to_string()
        }
    };
    let mut table = String::from("[symbol_coords]\nheight = 16\n");
    for c in 32..256 {
        table += &format!(
            "{} = {}, {}, {}, 16\n",
            c,
            (c % 64) * 12,
            (c / 64) * 16,
            (c % 64) * 12 + 5 + c % 7
        );
    }
    let (read_disk, read_place) = (disk.clone(), place.clone());
    let (list_disk, list_place) = (disk, place);
    let fs = UiFileSystem {
        read: Rc::new(move |path: &str| {
            if path.starts_with("textures/") && path.len() > 4 && path.ends_with(".ini") {
                Some(table.clone())
            } else {
                read_disk.read(&read_place(path))
            }
        }),
        list: Rc::new(move |path: &str, mask: &str| list_disk.list(&list_place(path), mask)),
    };
    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let say = |text: &str| out.borrow_mut().extend_from_slice(text.as_bytes());
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &fs, 1024.0, 768.0);
    let mut xml = XmlReader::new();
    let loaded = ctx.borrow().load_xml(&mut xml, "message_box.xml", "ui");
    let Some(root) = xml.root().filter(|_| loaded) else {
        return b"no message boxes\n".to_vec();
    };
    set_current_dialog_holder(None);
    let holder = DialogHolder::new();
    let log: Wnd = make_window(DumpLogWindow {
        base: WindowBase::new("log"),
        log: DumpLogData {
            out: out.clone(),
            callbacks: WndCallback::default(),
        },
    });
    let mut names: Vec<String> = root
        .children
        .iter()
        .map(|child| child.name.clone())
        .collect();
    names.push("no_such_box".to_string());
    for name in &names {
        let dialog = MessageBoxEx::new();
        dialog.set_message_target(Some(&*log));
        let ok_out = out.clone();
        dialog.set_on_ok(Some(Rc::new(move || {
            ok_out.borrow_mut().extend_from_slice(b"  ok\n")
        })));
        let no_out = out.clone();
        dialog.set_on_no(Some(Rc::new(move || {
            no_out.borrow_mut().extend_from_slice(b"  no\n")
        })));
        dialog.init_message_box(name);
        dialog.set_text("ui_mm_quit_game_message");
        dialog.message_box().set_message_host("host:1");
        dialog.message_box().set_message_password("pass");
        say(&format!(
            "box {} {} [",
            name,
            dialog.message_box().message_box_style() as i32
        ));
        escape(&dialog.get_text(), &mut out.borrow_mut());
        say(&format!(
            "] [{}] [{}]\n",
            dialog.get_host(),
            dialog.get_password()
        ));
        let mut tree = String::new();
        dump_tree_of(&*dialog, 0, &mut tree);
        say(&tree);
        for key in [0x1C, 0x01, 0x9C] {
            dialog.show_dialog(true);
            holder.on_frame();
            ctx.borrow_mut().draw.clear();
            holder.do_render_dialogs();
            {
                let ui = ctx.borrow();
                say(&format!(
                    " shown {} quads {} {} cursor {}\n",
                    dialog.is_shown() as i32,
                    ui.draw.quads.len(),
                    hash_quads(&ui.draw.quads),
                    num(ui.cursor.x)
                ));
            }
            let taken = holder.on_key(key, true);
            say(&format!(
                " key {} {} shown {} open {}\n",
                key,
                taken as i32,
                dialog.is_shown() as i32,
                holder.open_count()
            ));
            dialog.hide_dialog();
        }
        window_destroy(&*dialog);
    }
    for w in ctx.borrow().warnings() {
        say(&format!("warning {w}\n"));
    }

    out.borrow().clone()
}

// ---- The Controls tab's list of keys (`Ui/UiKeyBinding`) ----

/// A game folder's converted data as the UI reads it: Shadow of Chernobyl's
/// "config" as "configs", and a made-up character table for every font (the
/// workspace has none).
fn dump_game_files(folder: &str) -> UiFileSystem {
    let configs = config_folder_of(folder);
    let config_name = if configs.len() > folder.len() {
        configs[folder.len() + 1..].to_string()
    } else {
        "configs".to_string()
    };
    let disk = disk_file_system(folder);
    let place = move |path: &str| {
        if path.starts_with("configs/") {
            format!("{}{}", config_name, &path[7..])
        } else {
            path.to_string()
        }
    };
    let mut table = String::from("[symbol_coords]\nheight = 16\n");
    for c in 32..256 {
        table += &format!(
            "{} = {}, {}, {}, 16\n",
            c,
            (c % 64) * 12,
            (c / 64) * 16,
            (c % 64) * 12 + 5 + c % 7
        );
    }
    let (read_disk, read_place) = (disk.clone(), place.clone());
    let (list_disk, list_place) = (disk, place);
    UiFileSystem {
        read: Rc::new(move |path: &str| {
            if path.starts_with("textures/") && path.len() > 4 && path.ends_with(".ini") {
                Some(table.clone())
            } else {
                read_disk.read(&read_place(path))
            }
        }),
        list: Rc::new(move |path: &str, mask: &str| list_disk.list(&list_place(path), mask)),
    }
}

/// The path to the first node of a name under a node ("a:b:name"), if there is
/// one.
fn find_node_path(node: &XmlNode, name: &str, path: &str) -> Option<String> {
    for child in &node.children {
        let here = if path.is_empty() {
            child.name.clone()
        } else {
            format!("{}:{}", path, child.name)
        };
        if child.name == name {
            return Some(here);
        }
        if let Some(deeper) = find_node_path(child, name, &here) {
            return Some(deeper);
        }
    }
    None
}

fn dump_key_binding_of(ctx: &UiRef, next: &dyn Fn() -> u32, out: &Rc<RefCell<Vec<u8>>>) {
    let say = |text: &str| out.borrow_mut().extend_from_slice(text.as_bytes());
    let bindings: SharedBindings = Rc::new(RefCell::new(KeyBindings::default()));
    let fs = ctx.borrow().fs.clone();
    bindings.borrow_mut().load(&fs);
    let mut xml = XmlReader::new();
    let loaded = ctx.borrow().load_xml(&mut xml, "ui_mm_opt.xml", "ui");
    let found = xml
        .root()
        .and_then(|root| find_node_path(root, "key_binding", ""));
    let path = found.clone().unwrap_or_default();
    say(&format!(
        "layout {}{} [{}]\n",
        loaded as i32,
        found.is_some() as i32,
        path
    ));
    let root: Wnd = make_window(DumpLogWindow {
        base: WindowBase::new("root"),
        log: DumpLogData {
            out: out.clone(),
            callbacks: WndCallback::default(),
        },
    });
    root.set_wnd_rect(UiRect::new(0.0, 0.0, 1024.0, 768.0));
    let list: Wnd = KeyBinding::new();
    list.init_key_binding_from_xml(&xml, &path, Some(&bindings));
    root.attach_child(&list);
    options_set_current_values("key_binding");
    options_save_backup_values("key_binding");
    let mut tree = String::new();
    dump_tree_of(&*root, 0, &mut tree);
    say(&tree);
    let edits = list.key_edits();
    let report = || {
        root.update();
        ctx.borrow_mut().draw.clear();
        root.draw();
        let mut state = String::new();
        for e in &edits {
            state += &format!(
                "{} {} {} {} {} {}\n",
                e.key_action(),
                e.key_code(),
                e.get_text(),
                e.is_edit_mode() as i32,
                e.get_text_color(),
                rect_text(&e.get_absolute_rect())
            );
        }
        let quads = ctx.borrow().draw.quads.clone();
        say(&format!(
            " quads {} {} edits {} {:08x} changed {} bound {:08x}\n",
            quads.len(),
            hash_quads(&quads),
            edits.len(),
            crc32(&to_game_bytes(&state)),
            options_is_group_changed("key_binding") as i32,
            crc32(&to_game_bytes(&bindings.borrow().save_text()))
        ));
    };
    for e in &edits {
        say(&format!(
            " edit {} {} [{}]\n",
            e.key_action(),
            e.key_code(),
            e.get_text()
        ));
    }
    report();
    let keys = all_keys();
    for step in 0..150 {
        if edits.is_empty() {
            break;
        }
        let n = next();
        let m = next();
        let what = n % 12;
        let e = edits[(n >> 5) as usize % edits.len()].clone();
        say(&format!(
            "step {} {} {}\n",
            step,
            what,
            (n >> 5) as usize % edits.len()
        ));
        if !(3..=9).contains(&what) {
            let r = e.get_absolute_rect();
            let mut x = (r.x1 + r.x2) / 2.0;
            let mut y = (r.y1 + r.y2) / 2.0;
            if what > 9 {
                x = (m % 1024) as f32;
                y = ((m >> 11) % 768) as f32;
            }
            ctx.borrow_mut().cursor = UiVec2::new(x, y);
            let handled = root.on_mouse_action(x, y, ui_msg::WINDOW_MOUSE_MOVE);
            say(&format!(" move {} {} {}\n", num(x), num(y), handled as i32));
            if what == 0 {
                // A key rebound: seen under the cursor, clicked (long enough after the last
                // click to be one of its own), and another key pressed.
                let time = ctx.borrow().time_ms.wrapping_add(300);
                ctx.borrow_mut().time_ms = time;
                root.update();
                root.on_mouse_action(x, y, ui_msg::WINDOW_LBUTTON_DOWN);
                let dik = keys[(m >> 3) as usize % keys.len()].1;
                let taken = root.on_keyboard_action(dik, ui_msg::WINDOW_KEY_PRESSED);
                say(&format!(
                    " rebound {} {} {}\n",
                    dik,
                    taken as i32,
                    e.key_code()
                ));
            }
        } else if what == 3 || what == 4 || what == 6 || what == 9 {
            let action = match what {
                3 => ui_msg::WINDOW_LBUTTON_DOWN,
                4 => ui_msg::WINDOW_LBUTTON_UP,
                6 => {
                    if m.is_multiple_of(2) {
                        ui_msg::WINDOW_RBUTTON_DOWN
                    } else {
                        ui_msg::WINDOW_CBUTTON_DOWN
                    }
                }
                _ => {
                    if m.is_multiple_of(2) {
                        ui_msg::WINDOW_MOUSE_WHEEL_UP
                    } else {
                        ui_msg::WINDOW_MOUSE_WHEEL_DOWN
                    }
                }
            };
            if action == ui_msg::WINDOW_LBUTTON_DOWN {
                ctx.borrow_mut().mouse_down[0] = true;
            }
            if action == ui_msg::WINDOW_LBUTTON_UP {
                ctx.borrow_mut().mouse_down[0] = false;
            }
            let cursor = ctx.borrow().cursor;
            let handled = root.on_mouse_action(cursor.x, cursor.y, action);
            say(&format!(" mouse {} {}\n", action, handled as i32));
        } else if what == 5 {
            let dik = keys[m as usize % keys.len()].1;
            let handled = root.on_keyboard_action(
                dik,
                if (m >> 9).is_multiple_of(5) {
                    ui_msg::WINDOW_KEY_RELEASED
                } else {
                    ui_msg::WINDOW_KEY_PRESSED
                },
            );
            say(&format!(
                " key {} {} {}{}\n",
                dik,
                handled as i32,
                e.key_code(),
                e.is_edit_mode() as i32
            ));
        } else if what == 7 {
            let time = ctx.borrow().time_ms.wrapping_add(m % 300);
            ctx.borrow_mut().time_ms = time;
        } else {
            match m % 7 {
                0 => options_set_current_values("key_binding"),
                1 => options_save_backup_values("key_binding"),
                2 => options_save_values("key_binding"),
                3 => options_undo_group("key_binding"),
                4 => {
                    bindings
                        .borrow_mut()
                        .execute(if (m >> 3).is_multiple_of(2) {
                            "unbind forward"
                        } else {
                            "bind jump kF9"
                        });
                    list.on_key_map_changed();
                }
                5 => e.on_options_message(&match (m >> 3) % 3 {
                    0 => "nonsense".to_string(),
                    1 => format!("{}=DIK_W", e.key_action()),
                    _ => format!("other={}", key_name_from_code(e.key_code())),
                }),
                _ => e.on_focus_lost(),
            }
        }
        report();
    }
    for w in ctx.borrow().warnings() {
        say(&format!("warning {w}\n"));
    }
    window_destroy(&*root);
    window_destroy(&*list);
}

fn dump_key_bindings(folder: &str) -> Vec<u8> {
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_game_files(folder), 1024.0, 768.0);
    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    dump_key_binding_of(&ctx, &next, &out);

    out.borrow().clone()
}

fn dump_key_binding_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let binds = KeyBindings::action_bind_names();
    let keys = all_keys();
    let mut more: BTreeMap<String, String> = BTreeMap::new();
    let shape = next();
    let mut layout = format!(
        "<w><tab_controls x=\"100\" y=\"50\" width=\"600\" height=\"500\"><key_binding x=\"10\" y=\"{}\" width=\"451\" height=\"{}\">",
        20 + shape % 60,
        120 + (shape >> 6) % 200
    );
    layout += &format!(
        "<header_1 x=\"0\" y=\"0\" width=\"200\" height=\"15\"><texture>ln</texture></header_1><header_2 x=\"200\" y=\"0\" width=\"{}\" height=\"15\"><texture>ln</texture></header_2>",
        80 + (shape >> 14) % 60
    );
    if (shape >> 20) % 5 != 0 {
        layout += "<header_3 x=\"330\" y=\"0\" width=\"100\" height=\"15\"/>";
    }
    layout += "<frame x=\"0\" y=\"15\" width=\"451\" height=\"180\"><texture>frm</texture></frame>";
    let view = next();
    layout += &format!(
        "<scroll_view x=\"0\" y=\"17\" width=\"449\" height=\"{}\" always_show_scroll=\"{}\" vert_interval=\"{}\">",
        80 + view % 180,
        if view % 2 == 0 { "1" } else { "0" },
        (view >> 3) % 4
    );
    layout += &format!(
        "<item_group x=\"0\" y=\"0\" width=\"430\" height=\"{}\"><text font=\"graffiti22\" color=\"red\"/></item_group>",
        14 + (view >> 6) % 10
    );
    if (view >> 12) % 7 != 0 {
        layout += &format!(
            "<item_key x=\"0\" y=\"0\" width=\"430\" height=\"{}\"><text x=\"10\"/></item_key>",
            12 + (view >> 15) % 12
        );
    }
    layout += "</scroll_view></key_binding></tab_controls></w>";
    if next() % 11 != 0 {
        more.insert("configs/ui/ui_mm_opt.xml".to_string(), layout.clone());
    }
    let mut list = String::from("<keybinding>");
    let groups = next() % 4;
    for g in 0..groups {
        let count = next() % 6;
        list += if g == 2 {
            "<group>"
        } else {
            "<group name=\"st_ok\">"
        };
        for _ in 0..count {
            let a = next();
            list += &format!(
                "<command id=\"{}\" exe=\"{}\"/>",
                if a % 5 == 0 {
                    "st_long".to_string()
                } else {
                    format!("kb_{}", a % 30)
                },
                if (a >> 5) % 9 == 0 {
                    "made_up"
                } else {
                    binds[(a >> 9) as usize % binds.len()].as_str()
                }
            );
        }
        list += "</group>";
    }
    list += "</keybinding>";
    if next() % 9 != 0 {
        more.insert("configs/ui/ui_keybinding.xml".to_string(), list.clone());
    }
    let mut controls = String::new();
    let lines = next() % 30;
    for _ in 0..lines {
        let a = next();
        controls += &format!(
            "{}{} k{}\n",
            if a % 4 == 0 { "bind_sec " } else { "bind " },
            binds[(a >> 3) as usize % binds.len()],
            &keys[(a >> 11) as usize % keys.len()].0[4..]
        );
    }
    more.insert("configs/default_controls.ltx".to_string(), controls.clone());
    more.insert(
        "configs/ui/textures_descr/ctl.xml".to_string(),
        dump_control_textures(),
    );
    if next() % 2 == 0 {
        more.insert("configs/ui/textures_descr/key.xml".to_string(), "<w><file name=\"ui\\keys\"><texture id=\"ui_options_string\" x=\"0\" y=\"0\" width=\"100\" height=\"16\"/></file></w>".to_string());
    }
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_window_files_with(more), 1024.0, 768.0);
    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    out.borrow_mut().extend_from_slice(
        format!(
            "files {:08x} {:08x} {:08x}\n",
            crc32(&to_game_bytes(&layout)),
            crc32(&to_game_bytes(&list)),
            crc32(&to_game_bytes(&controls))
        )
        .as_bytes(),
    );
    dump_key_binding_of(&ctx, &next, &out);

    out.borrow().clone()
}

// ---- The inventory's lists (`Ui/UiDragDrop`, `Ui/UiHelper`) ----

struct DumpCellData {
    cond: Cell<f32>,
}

fn dump_cell_condition(this: &dyn Window) -> f32 {
    window_data::<DumpCellData>(this).cond.get()
}

noolith_data::window_type! {
    pub struct DumpCellItem { st: StaticData, ci: CellItemData, dump: DumpCellData }
    draw => cell_item_draw,
    update => cell_item_update,
    on_mouse_action => cell_item_on_mouse_action,
    on_destroy => cell_item_on_destroy,
    condition_value => dump_cell_condition,
}

struct DumpListTargetData {
    out: Rc<RefCell<Vec<u8>>>,
    passes_on: bool,
}

fn dump_list_target_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    msg: i32,
    data: Option<&dyn std::any::Any>,
) {
    let target = window_data::<DumpListTargetData>(this);
    target.out.borrow_mut().extend_from_slice(
        format!(
            "  msg {} {}\n",
            sender.map_or_else(|| "-".to_string(), |s| s.window_name()),
            msg
        )
        .as_bytes(),
    );
    if target.passes_on {
        window_send_message(this, sender, msg, data);
    }
}

noolith_data::window_type! {
    /// Whoever handles the lists (the actor menu): it gets their items' events, and
    /// passes none on unless told to.
    pub struct DumpListTarget { target: DumpListTargetData }
    send_message => dump_list_target_send_message,
}

fn dump_name_of(w: Option<&Wnd>) -> String {
    w.map_or_else(|| "-".to_string(), |w| w.window_name())
}

/// The list an item is in (its number), -2 for one grouped under an item that
/// is in none, -1 for one that is nowhere.
fn dump_where(lists: &[Wnd], pool: &[Option<Wnd>], p: &dyn Window) -> i32 {
    for (i, l) in lists.iter().enumerate() {
        if l.is_owner(p) {
            return i as i32;
        }
    }
    if pool.iter().flatten().any(|r| r.has_child(p)) {
        return -2;
    }
    -1
}

fn dump_item_text(c: &Wnd) -> String {
    let ci = c.ci();
    let mut text = format!(
        "{} {} grid {}x{} data {} owner {} {}{} childs",
        c.window_name(),
        rect_text(&c.get_absolute_rect()),
        ci.grid_size.get().x,
        ci.grid_size.get().y,
        ci.data
            .borrow()
            .as_ref()
            .and_then(|d| d.downcast_ref::<i32>())
            .map_or_else(|| "-".to_string(), |d| d.to_string()),
        dump_name_of(c.owner_list().as_ref()),
        ci.selected.get() as i32,
        ci.mark.get() as i32
    );
    for g in c.childs() {
        text += &format!(" {}", g.window_name());
    }
    for w in c.children() {
        text += &format!(
            " [{} {} {}",
            w.window_name(),
            w.is_shown() as i32,
            rect_text(&w.get_wnd_rect())
        );
        if w.window_name() == "Text" {
            text += &format!(" {}", w.get_text());
        } else {
            text += &format!(" {}", num(w.get_progress_pos()));
        }
        text += "]";
    }
    text
}

/// Lists made from nodes of a layout, and made-up doings with a pool of items:
/// put in, taken out, dragged from one to another, grouped, the lists cleared,
/// compacted and resized.
fn dump_drag_drop_of(
    ctx: &UiRef,
    xml: &XmlReader,
    paths: &[(String, i32)],
    next: &dyn Fn() -> u32,
    out: &Rc<RefCell<Vec<u8>>>,
    steps: i32,
) {
    let say = |text: &str| out.borrow_mut().extend_from_slice(text.as_bytes());
    // The lists' handler takes their events, or (one run in four) is a window that
    // prints them and sends them on to its children, the lists among them.
    let passes_on = next().is_multiple_of(4);
    let root: Wnd = make_window(DumpListTarget {
        base: WindowBase::new("root"),
        target: DumpListTargetData {
            out: out.clone(),
            passes_on,
        },
    });
    root.set_wnd_rect(UiRect::new(0.0, 0.0, 1024.0, 768.0));
    let mut lists: Vec<Wnd> = Vec::new();
    let mut extras: Vec<Wnd> = Vec::new();
    for (path, index) in paths {
        let Some(l) = xml_init::create_drag_drop_list(xml, path, Some(&*root), *index) else {
            continue;
        };
        l.set_window_name(&format!("list{}", lists.len()));
        lists.push(l.clone());
        let n = next();
        let cell = UiVec2::new(l.cell_size().x as f32, l.cell_size().y as f32);
        let apart = UiVec2::new(
            (l.cell_size().x + l.cells_spacing().x) as f32,
            (l.cell_size().y + l.cells_spacing().y) as f32,
        );
        let d = l.ddl();
        if n.is_multiple_of(3) {
            let h: Wnd = Static::new("highlight");
            h.init_texture("box");
            h.set_stretch_texture(true);
            h.set_wnd_pos(UiVec2::new(
                l.get_absolute_rect().x1,
                l.get_absolute_rect().y1,
            ));
            h.set_wnd_size(cell);
            h.show((n >> 4).is_multiple_of(2));
            *d.highlighter.borrow_mut() = Some(h.clone());
            d.highlighter_spacing.set(apart);
            extras.push(h);
        }
        if (n >> 6).is_multiple_of(3) {
            let b: Wnd = Static::new("blocker");
            b.init_texture("chk_t");
            b.set_stretch_texture(true);
            b.set_wnd_pos(UiVec2::new(
                l.get_absolute_rect().x1,
                l.get_absolute_rect().y1,
            ));
            b.set_wnd_size(cell);
            *d.blocker.borrow_mut() = Some(b.clone());
            d.blocker_spacing.set(apart);
            d.max_capacity.set(Vec2i::new(
                l.cells_capacity().x + ((n >> 9) % 3) as i32,
                l.cells_capacity().y + ((n >> 12) % 2) as i32,
            ));
            extras.push(b);
        }
        say(&format!(
            "list {} {} {} cell {}x{} sp {}x{} cap {}x{} flags {}{}{}{}{}{}{}{}{} {} {}\n",
            path,
            index,
            rect_text(&l.get_absolute_rect()),
            l.cell_size().x,
            l.cell_size().y,
            l.cells_spacing().x,
            l.cells_spacing().y,
            l.cells_capacity().x,
            l.cells_capacity().y,
            d.auto_grow.get() as i32,
            d.grouping.get() as i32,
            d.custom_placement.get() as i32,
            d.vertical_placement.get() as i32,
            d.always_show_scroll.get() as i32,
            d.condition_bar.get() as i32,
            d.virtual_cells.get() as i32,
            d.virtual_align_x.get(),
            d.virtual_align_y.get(),
            d.back_color.get(),
            l.get_alignment() as i32
        ));
    }
    let mut pool: Vec<Option<Wnd>> = vec![None; 12];
    // An item out of its list with the ones it groups: they are in no list either.
    let freed = |item: Option<&Wnd>| {
        if let Some(item) = item {
            for c in item.childs() {
                c.set_owner_list(None);
            }
        }
    };
    let report = |pool: &[Option<Wnd>]| {
        root.update();
        ctx.borrow_mut().draw.clear();
        root.draw();
        draw_drag_item();
        let mut tree = String::new();
        dump_tree_of(&*root, 0, &mut tree);
        let (count, hash) = {
            let ui = ctx.borrow();
            (ui.draw.quads.len(), hash_quads(&ui.draw.quads))
        };
        say(&format!(
            " quads {} {} tree {:08x} drag {} {}\n",
            count,
            hash,
            crc32(&to_game_bytes(&tree)),
            dump_name_of(drag_item().as_ref()),
            dump_name_of(drag_target().as_ref())
        ));
        let cursor = ctx.borrow().cursor;
        for l in &lists {
            let pick = l.pick_cell(cursor);
            say(&format!(
                " {} cap {}x{} items {} all {} pick {},{}\n",
                l.window_name(),
                l.cells_capacity().x,
                l.cells_capacity().y,
                l.items_count(),
                l.all_items().len(),
                pick.x,
                pick.y
            ));
            for i in 0..l.items_count() {
                say(&format!(
                    "  {}\n",
                    dump_item_text(&l.get_item_idx(i).unwrap())
                ));
            }
        }
        for p in pool.iter().flatten() {
            if dump_where(&lists, pool, &**p) < 0 {
                say(&format!(
                    "  out {} {}\n",
                    dump_where(&lists, pool, &**p),
                    dump_item_text(p)
                ));
            }
        }
    };
    let drop_item = || {
        let Some(d) = drag_item() else { return };
        let t = drag_target();
        let from = d.owner_list();
        say(&format!(
            " drop {} {} {}\n",
            d.window_name(),
            dump_name_of(from.as_ref()),
            dump_name_of(t.as_ref())
        ));
        match (&t, &from) {
            (Some(t), Some(from)) if t.can_set_item(Some(&*d)) => {
                let taken = from.remove_cell_item(&*d, false);
                end_drag();
                say(&format!(" taken {}\n", dump_name_of(taken.as_ref())));
                if let Some(taken) = taken {
                    let cursor = ctx.borrow().cursor;
                    t.set_cell_item_at(&taken, cursor);
                }
            }
            _ => end_drag(),
        }
    };
    report(&pool);
    let mut step = 0;
    while step < steps && !lists.is_empty() {
        let n = next();
        let m = next();
        let what = n % 16;
        let slot = (n >> 4) as usize % pool.len();
        let li = (n >> 8) as usize % lists.len();
        let l = lists[li].clone();
        let d = l.ddl();
        let p = pool[slot].clone();
        say(&format!("step {} {} {} {}\n", step, what, slot, li));
        if what < 3 {
            match &p {
                None => {
                    let item = make_window(DumpCellItem {
                        base: WindowBase::new("Cell Item"),
                        st: StaticData::default(),
                        ci: CellItemData::default(),
                        dump: DumpCellData {
                            cond: Cell::new(-1.0),
                        },
                    });
                    cell_item_construct(&*item);
                    item.set_window_name(&format!("item{}", slot));
                    item.ci
                        .grid_size
                        .set(Vec2i::new(1 + (m % 3) as i32, 1 + ((m >> 2) % 2) as i32));
                    if !(m >> 4).is_multiple_of(4) {
                        item.init_texture(if !(m >> 6).is_multiple_of(2) {
                            "btn_e"
                        } else {
                            "chk_e"
                        });
                    }
                    if !(m >> 7).is_multiple_of(3) {
                        item.init_decorations();
                    }
                    item.dump.cond.set(if (m >> 9).is_multiple_of(4) {
                        -1.0
                    } else {
                        ((m >> 11) % 11) as f32 / 10.0
                    });
                    *item.ci.data.borrow_mut() = Some(Rc::new(slot as i32));
                    let item: Wnd = item;
                    say(&format!(" made {}\n", dump_item_text(&item)));
                    pool[slot] = Some(item);
                }
                Some(p) => {
                    let at = dump_where(&lists, &pool, &**p);
                    if at == -1 {
                        say(&format!(" can {}\n", l.can_set_item(Some(&**p)) as i32));
                        if m.is_multiple_of(3) {
                            let r = l.get_absolute_rect();
                            l.set_cell_item_at(
                                p,
                                UiVec2::new(
                                    r.x1 + ((m >> 3) % 300) as f32 - 20.0,
                                    r.y1 + ((m >> 12) % 300) as f32 - 20.0,
                                ),
                            );
                        } else {
                            l.set_cell_item(p);
                        }
                    } else if at >= 0 {
                        let got = lists[at as usize].remove_cell_item(&**p, m.is_multiple_of(2));
                        freed(got.as_ref());
                        say(&format!(" removed {}\n", dump_name_of(got.as_ref())));
                    } else if let Some(r) = pool.iter().flatten().find(|r| r.has_child(&**p)) {
                        let got = r.pop_child(if m.is_multiple_of(2) {
                            Some(&**p)
                        } else {
                            None
                        });
                        say(&format!(
                            " popped {} from {}\n",
                            dump_name_of(got.as_ref()),
                            r.window_name()
                        ));
                    }
                }
            }
        } else if what == 3 {
            let mut x = (m % 1024) as f32;
            let mut y = ((m >> 10) % 768) as f32;
            if !(n >> 12).is_multiple_of(3) && l.items_count() > 0 {
                let r = l
                    .get_item_idx((n >> 14) as usize % l.items_count())
                    .unwrap()
                    .get_absolute_rect();
                x = (r.x1 + r.x2) / 2.0;
                y = (r.y1 + r.y2) / 2.0;
            }
            ctx.borrow_mut().cursor = UiVec2::new(x, y);
            let handled = root.on_mouse_action(x, y, ui_msg::WINDOW_MOUSE_MOVE);
            update_drag(&lists);
            say(&format!(" move {} {} {}\n", num(x), num(y), handled as i32));
        } else if what == 4 || what == 5 || what == 7 {
            let others = [
                ui_msg::WINDOW_RBUTTON_DOWN,
                ui_msg::WINDOW_MOUSE_WHEEL_UP,
                ui_msg::WINDOW_MOUSE_WHEEL_DOWN,
                ui_msg::WINDOW_LBUTTON_DB_CLICK,
            ];
            let action = if what == 4 {
                ui_msg::WINDOW_LBUTTON_DOWN
            } else if what == 5 {
                ui_msg::WINDOW_LBUTTON_UP
            } else {
                others[(m % 4) as usize]
            };
            if action == ui_msg::WINDOW_LBUTTON_DOWN {
                ctx.borrow_mut().mouse_down[0] = true;
            }
            if action == ui_msg::WINDOW_LBUTTON_UP {
                ctx.borrow_mut().mouse_down[0] = false;
            }
            let cursor = ctx.borrow().cursor;
            let handled = root.on_mouse_action(cursor.x, cursor.y, action);
            say(&format!(" mouse {} {}\n", action, handled as i32));
            if action == ui_msg::WINDOW_LBUTTON_UP {
                drop_item();
            }
        } else if what == 6 {
            // An item dragged: seen under the cursor, the button down on it (long enough
            // after the last click to be one of its own), moved to a list and let go.
            if l.items_count() > 0 {
                let r = l
                    .get_item_idx((n >> 14) as usize % l.items_count())
                    .unwrap()
                    .get_absolute_rect();
                let mut x = (r.x1 + r.x2) / 2.0;
                let mut y = (r.y1 + r.y2) / 2.0;
                ctx.borrow_mut().cursor = UiVec2::new(x, y);
                root.on_mouse_action(x, y, ui_msg::WINDOW_MOUSE_MOVE);
                ctx.borrow_mut().time_ms += 300;
                root.update();
                ctx.borrow_mut().mouse_down[0] = true;
                let down = root.on_mouse_action(x, y, ui_msg::WINDOW_LBUTTON_DOWN);
                let to = lists[m as usize % lists.len()].get_absolute_rect();
                x = to.x1 + ((m >> 4) % 200) as f32 - 10.0;
                y = to.y1 + ((m >> 12) % 200) as f32 - 10.0;
                ctx.borrow_mut().cursor = UiVec2::new(x, y);
                let moved = root.on_mouse_action(x, y, ui_msg::WINDOW_MOUSE_MOVE);
                update_drag(&lists);
                say(&format!(
                    " dragged {}{} {} {} {} {}\n",
                    down as i32,
                    moved as i32,
                    num(x),
                    num(y),
                    dump_name_of(drag_item().as_ref()),
                    dump_name_of(drag_target().as_ref())
                ));
                ctx.borrow_mut().draw.clear();
                root.draw();
                draw_drag_item();
                let (count, hash) = {
                    let ui = ctx.borrow();
                    (ui.draw.quads.len(), hash_quads(&ui.draw.quads))
                };
                say(&format!(" quads {} {}\n", count, hash));
                ctx.borrow_mut().mouse_down[0] = false;
                let up = root.on_mouse_action(x, y, ui_msg::WINDOW_LBUTTON_UP);
                say(&format!(" up {}\n", up as i32));
                drop_item();
            }
        } else if what == 8 {
            l.compact();
        } else if what == 9 {
            if m.is_multiple_of(3) {
                let destroy = (m >> 2).is_multiple_of(2);
                let inside = l.all_items();
                if destroy {
                    for r in pool.iter_mut() {
                        if r.as_ref()
                            .is_some_and(|r| inside.iter().any(|c| c.is(&**r)))
                        {
                            *r = None;
                        }
                    }
                }
                l.clear_all(destroy);
                if !destroy {
                    for c in &inside {
                        c.set_owner_list(None);
                    }
                }
                say(&format!(" cleared {} {}\n", destroy as i32, inside.len()));
            } else {
                let at = UiVec2::new(((m >> 2) % 1024) as f32, ((m >> 12) % 768) as f32);
                let pick = l.pick_cell(at);
                say(&format!(
                    " pick {},{} can {} owner {}\n",
                    pick.x,
                    pick.y,
                    l.can_set_item(p.as_deref()) as i32,
                    p.as_ref().is_some_and(|p| l.is_owner(&**p)) as i32
                ));
            }
        } else if what == 10 {
            if (n >> 12).is_multiple_of(2) {
                match m % 5 {
                    0 => l.set_cells_capacity(Vec2i::new(
                        ((m >> 3) % 8) as i32,
                        ((m >> 6) % 7) as i32,
                    )),
                    1 => l.set_start_cells_capacity(Vec2i::new(
                        ((m >> 3) % 8) as i32,
                        ((m >> 6) % 7) as i32,
                    )),
                    2 => l.set_cell_size(Vec2i::new(
                        20 + ((m >> 3) % 40) as i32,
                        20 + ((m >> 9) % 40) as i32,
                    )),
                    3 => l.set_cells_spacing(Vec2i::new(
                        ((m >> 3) % 4) as i32,
                        ((m >> 5) % 4) as i32,
                    )),
                    _ => d
                        .max_capacity
                        .set(Vec2i::new(((m >> 3) % 9) as i32, ((m >> 7) % 8) as i32)),
                }
            }
        } else if what == 11 {
            let on = (m >> 4).is_multiple_of(2);
            match m % 11 {
                0 => d.auto_grow.set(on),
                1 => d.grouping.set(on),
                2 => d.custom_placement.set(on),
                3 => d.vertical_placement.set(on),
                4 => d.always_show_scroll.set(on),
                5 => d.condition_bar.set(on),
                6 => d.virtual_cells.set(on),
                7 => {
                    d.virtual_align_x.set(((m >> 5) % 3) as i32);
                    d.virtual_align_y.set(((m >> 7) % 3) as i32);
                }
                8 => d.back_color.set(if (m >> 5).is_multiple_of(3) {
                    0x00FF_FFFF
                } else if (m >> 5) % 3 == 1 {
                    0xFFFF_FFFF
                } else {
                    0x80FF_0000
                }),
                9 => {
                    let highlighter = d.highlighter.borrow().clone();
                    if let Some(h) = highlighter {
                        h.show(on);
                    }
                }
                _ => l.show(on || (m >> 5).is_multiple_of(2)),
            }
        } else if what == 12 {
            if let Some(p) = &p {
                let ci = p.ci();
                match m % 5 {
                    0 => ci.selected.set(!ci.selected.get()),
                    1 => ci.mark.set(!ci.mark.get()),
                    2 => {
                        window_data::<DumpCellData>(&**p)
                            .cond
                            .set(if (m >> 3).is_multiple_of(4) {
                                -1.0
                            } else {
                                ((m >> 5) % 11) as f32 / 10.0
                            })
                    }
                    3 => p.set_count_text(if (m >> 3).is_multiple_of(2) {
                        ""
                    } else {
                        "7/30"
                    }),
                    _ => p.update_item_text(),
                }
            }
        } else if what == 13 {
            if let Some(p) = p
                .as_ref()
                .filter(|p| dump_where(&lists, &pool, &***p) == -1)
            {
                for r in pool.iter_mut() {
                    if r.as_ref().is_some_and(|r| p.has_child(&**r)) {
                        *r = None;
                    }
                }
                say(&format!(" destroyed {}\n", p.window_name()));
                window_destroy(&**p);
                pool[slot] = None;
            }
        } else if what == 14 {
            ctx.borrow_mut().time_ms += m % 500;
        } else {
            match m % 5 {
                0 => l.send_message(Some(&*root), ui_msg::SCROLLBAR_VSCROLL, None),
                1 => l.send_message(p.as_deref(), ui_msg::DRAG_DROP_ITEM_DRAG, None),
                2 => l.send_message(p.as_deref(), 77, None),
                3 => end_drag(),
                _ => update_drag(&lists),
            }
        }
        report(&pool);
        step += 1;
    }
    let warnings: Vec<String> = ctx.borrow().warnings().to_vec();
    for w in warnings {
        say(&format!("warning {}\n", w));
    }
    end_drag();
    let loose: Vec<Wnd> = pool
        .iter()
        .flatten()
        .filter(|p| dump_where(&lists, &pool, &***p) == -1)
        .cloned()
        .collect();
    window_destroy(&*root);
    for p in loose {
        window_destroy(&*p);
    }
    for s in extras {
        window_destroy(&*s);
    }
}

fn dump_drag_drops(folder: &str) -> Vec<u8> {
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let ctx = UiContext::new_shared();
    let fs = dump_game_files(folder);
    load_ui(&ctx, &fs, 1024.0, 768.0);
    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    for name in fs.list("configs/ui", "*.xml") {
        let mut xml = XmlReader::new();
        let loaded = ctx.borrow().load_xml(&mut xml, &name, "ui");
        let Some(root) = xml.root().filter(|_| loaded) else {
            continue;
        };
        // Every list under the root, and under the first node of each name there.
        let mut paths: Vec<(String, i32)> = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        for child in &root.children {
            if seen.contains(&child.name.as_str()) {
                continue;
            }
            seen.push(&child.name);
            for i in 0..root.child_count(&child.name) {
                if !xml
                    .read_attrib_of(xml.navigate_to_node(&child.name, i), "cell_width", "")
                    .is_empty()
                {
                    paths.push((child.name.clone(), i));
                }
            }
            let mut under: Vec<&str> = Vec::new();
            for inner in &child.children {
                if under.contains(&inner.name.as_str()) {
                    continue;
                }
                under.push(&inner.name);
                for i in 0..child.child_count(&inner.name) {
                    let path = format!("{}:{}", child.name, inner.name);
                    if !xml
                        .read_attrib_of(xml.navigate_to_node(&path, i), "cell_width", "")
                        .is_empty()
                    {
                        paths.push((path, i));
                    }
                }
            }
        }
        if paths.is_empty() {
            continue;
        }
        out.borrow_mut()
            .extend_from_slice(format!("file {} {}\n", name, paths.len()).as_bytes());
        dump_drag_drop_of(&ctx, &xml, &paths, &next, &out, 80);
    }

    out.borrow().clone()
}

fn dump_drag_drop_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let mut more: BTreeMap<String, String> = BTreeMap::new();
    let deco = next();
    let mut item = String::from("<w>");
    if deco % 7 != 0 {
        item += &format!(
            "<cell_item_text x=\"{}\" y=\"2\" width=\"30\" height=\"16\"><text font=\"letterica16\" color=\"red\"/></cell_item_text>",
            (deco >> 3) % 20
        );
    }
    if (deco >> 8) % 5 != 0 {
        let tag = if (deco >> 11) % 3 == 0 {
            "condition_progess_bar"
        } else {
            "condition_progress_bar"
        };
        item += &format!(
            "<{} x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" horz=\"1\" min=\"0\" max=\"1\" pos=\"0\"><progress><texture>slider</texture></progress></{}>",
            tag,
            20 + (deco >> 13) % 30,
            3 + (deco >> 18) % 5,
            tag
        );
    }
    item += "</w>";
    if (deco >> 21) % 6 != 0 {
        more.insert("configs/ui/actor_menu_item.xml".to_string(), item.clone());
    }
    let mut layout = String::from("<w>");
    let count = 1 + next() % 3;
    for i in 0..count {
        let a = next();
        let b = next();
        let c = next();
        layout += &format!(
            "<dragdrop x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"",
            20 + i * 330 + a % 40,
            30 + (a >> 6) % 200,
            100 + (a >> 14) % 220,
            60 + (a >> 19) % 300
        );
        layout += &format!(
            " cell_width=\"{}\" cell_height=\"{}\" cell_sp_x=\"{}\" cell_sp_y=\"{}\" cols_num=\"{}\" rows_num=\"{}\"",
            if b % 13 == 0 { 0 } else { 20 + b % 40 },
            20 + (b >> 6) % 40,
            (b >> 12) % 4,
            (b >> 14) % 4,
            (b >> 16) % 8,
            (b >> 19) % 7
        );
        if c % 2 == 0 {
            layout += " unlimited=\"1\"";
        }
        if (c >> 1) % 2 == 0 {
            layout += " group_similar=\"1\"";
        }
        if (c >> 2) % 4 == 0 {
            layout += " custom_placement=\"0\"";
        }
        if (c >> 4) % 4 == 0 {
            layout += " vertical_placement=\"1\"";
        }
        if (c >> 6) % 3 == 0 {
            layout += " always_show_scroll=\"1\"";
        }
        if (c >> 8) % 2 == 0 {
            layout += " condition_progress_bar=\"1\"";
        }
        if (c >> 9) % 5 == 0 {
            layout += &format!(
                " virtual_cells=\"1\" vc_vert_align=\"{}\" vc_horiz_align=\"{}\"",
                if (c >> 12) % 3 == 0 {
                    "c"
                } else if (c >> 12) % 3 == 1 {
                    "b"
                } else {
                    "t"
                },
                if (c >> 14) % 3 == 0 {
                    "c"
                } else if (c >> 14) % 3 == 1 {
                    "r"
                } else {
                    "l"
                }
            );
        }
        if (c >> 16) % 4 == 0 {
            layout += if (c >> 18) % 2 == 0 {
                " color=\"green\""
            } else {
                " a=\"0\" r=\"200\""
            };
        }
        if (c >> 19) % 5 == 0 {
            layout += " alignment=\"c\"";
        }
        layout += "/>";
    }
    let others = next();
    if others % 4 != 0 {
        layout += "<wnd x=\"1\" y=\"2\" width=\"30\" height=\"40\"/>";
    }
    if (others >> 2) % 4 != 0 {
        layout += "<st x=\"5\" y=\"6\" width=\"80\" height=\"20\"><texture>btn_e</texture><text>st_ok</text></st>";
    }
    if (others >> 4) % 4 != 0 {
        layout += "<bar x=\"7\" y=\"50\" width=\"90\" height=\"8\"><progress><texture>slider</texture></progress></bar>";
    }
    if (others >> 6) % 4 != 0 {
        layout += "<btn x=\"9\" y=\"70\" width=\"40\" height=\"20\"><texture>btn</texture><text>st_ok</text></btn>";
    }
    if (others >> 8) % 4 != 0 {
        layout += "<chk x=\"60\" y=\"70\" width=\"16\" height=\"16\"><texture>chk</texture></chk>";
    }
    if (others >> 10) % 4 != 0 {
        layout +=
            "<frame x=\"100\" y=\"10\" width=\"120\" height=\"90\"><texture>frm</texture></frame>";
    }
    if (others >> 12) % 4 != 0 {
        layout +=
            "<line x=\"100\" y=\"110\" width=\"120\" height=\"6\"><texture>ln</texture></line>";
    }
    if (others >> 14) % 4 != 0 {
        layout += "<view x=\"230\" y=\"10\" width=\"150\" height=\"200\"/>";
    }
    layout += "</w>";
    more.insert("configs/ui/dd.xml".to_string(), layout.clone());
    more.insert(
        "configs/ui/textures_descr/ctl.xml".to_string(),
        dump_control_textures(),
    );
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_window_files_with(more), 1024.0, 768.0);
    if next() % 3 == 0 {
        ctx.borrow_mut().texture_size = Some(Box::new(|texture: &str| {
            if texture == "ui\\ui_grid" {
                UiVec2::new(128.0, 32.0)
            } else {
                UiVec2::default()
            }
        }));
    }
    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    out.borrow_mut().extend_from_slice(
        format!(
            "files {:08x} {:08x}\n",
            crc32(&to_game_bytes(&item)),
            crc32(&to_game_bytes(&layout))
        )
        .as_bytes(),
    );
    let mut xml = XmlReader::new();
    let loaded = ctx.borrow().load_xml(&mut xml, "dd.xml", "ui");
    out.borrow_mut()
        .extend_from_slice(format!("loaded {}\n", loaded as i32).as_bytes());
    // UIHelper's makers over the same layout, some attached to a window and some to
    // none.
    {
        let par = next();
        let holder: Wnd = PlainWindow::new("holder");
        holder.set_wnd_rect(UiRect::new(10.0, 10.0, 500.0, 400.0));
        let mut made: Vec<Option<Wnd>> = Vec::new();
        let mut orphans: Vec<Wnd> = Vec::new();
        made.push(xml_init::create_window(
            &xml,
            "wnd",
            if par % 4 == 0 { None } else { Some(&*holder) },
        ));
        made.push(xml_init::create_static(
            &xml,
            "st",
            if (par >> 2) % 4 == 0 {
                None
            } else {
                Some(&*holder)
            },
            1,
        ));
        made.push(xml_init::create_text_wnd(
            &xml,
            "st",
            if (par >> 4) % 4 == 0 {
                None
            } else {
                Some(&*holder)
            },
        ));
        made.push(xml_init::create_progress_bar(
            &xml,
            "bar",
            if (par >> 6) % 4 == 0 {
                None
            } else {
                Some(&*holder)
            },
        ));
        made.push(xml_init::create_3t_button(
            &xml,
            "btn",
            if (par >> 8) % 4 == 0 {
                None
            } else {
                Some(&*holder)
            },
            1,
        ));
        made.push(xml_init::create_check(
            &xml,
            "chk",
            if (par >> 10) % 4 == 0 {
                None
            } else {
                Some(&*holder)
            },
        ));
        made.push(xml_init::create_frame_window(
            &xml,
            "frame",
            if (par >> 12) % 4 == 0 {
                None
            } else {
                Some(&*holder)
            },
        ));
        made.push(xml_init::create_frame_line(
            &xml,
            "line",
            if (par >> 14) % 4 == 0 {
                None
            } else {
                Some(&*holder)
            },
        ));
        made.push(xml_init::create_scroll_view(
            &xml,
            "view",
            if (par >> 16) % 4 == 0 {
                None
            } else {
                Some(&*holder)
            },
        ));
        made.push(xml_init::create_static(
            &xml,
            "st",
            if (par >> 18) % 4 == 0 {
                None
            } else {
                Some(&*holder)
            },
            1,
        ));
        for (i, w) in made.iter().enumerate() {
            out.borrow_mut().extend_from_slice(
                format!(
                    "helper {} {}\n",
                    i,
                    w.as_ref().map_or_else(
                        || "-".to_string(),
                        |w| format!("{} {}", w.window_name(), w.is_auto_delete() as i32)
                    )
                )
                .as_bytes(),
            );
            if let Some(w) = w.as_ref().filter(|w| w.get_parent().is_none()) {
                orphans.push(w.clone());
            }
        }
        let mut tree = String::new();
        dump_tree_of(&*holder, 0, &mut tree);
        for w in &orphans {
            dump_tree_of(&**w, 0, &mut tree);
        }
        out.borrow_mut().extend_from_slice(tree.as_bytes());
        for w in &orphans {
            window_destroy(&**w);
        }
        window_destroy(&*holder);
    }
    let paths: Vec<(String, i32)> = (0..count + 1)
        .map(|i| ("dragdrop".to_string(), i as i32))
        .collect();
    dump_drag_drop_of(&ctx, &xml, &paths, &next, &out, 200);

    out.borrow().clone()
}

// ---- The HUD's message list (`Ui/UiMessages`) ----

/// The list made from the context's files, then made-up news added and time
/// passing.
fn dump_messages_of(ctx: &UiRef, next: &dyn Fn() -> u32, out: &mut Vec<u8>, steps: i32) {
    let captions = [
        "st_ok",
        "Sidorovich",
        "st_long",
        "",
        "general_pda",
        "ui_st_news",
    ];
    let texts = [
        "st_long",
        "Come and see me.",
        "st_ok",
        "",
        "A message that is long enough to need more than the one line an item starts with, so the item grows",
        "ui_inv_weight",
    ];
    let textures = ["", "btn_e", "ui\\ui_icons_npc", "slider"];
    let wnd: Wnd = MessagesWnd::new();
    let ok = wnd.init_messages();
    let mut tree = String::new();
    dump_tree_of(&*wnd, 0, &mut tree);
    out.extend_from_slice(format!("init {}\n{}", ok as i32, tree).as_bytes());
    for step in 0..steps {
        let n = next();
        let m = next();
        let what = n % 4;
        if what < 2 {
            let mut news = GameNews {
                caption: captions[(n >> 2) as usize % 6].to_string(),
                text: texts[(n >> 6) as usize % 6].to_string(),
                texture: textures[(n >> 10) as usize % 4].to_string(),
                ..GameNews::default()
            };
            if (n >> 13).is_multiple_of(3) {
                news.texture_rect[0] = (m % 100) as f32;
                news.texture_rect[1] = ((m >> 7) % 100) as f32;
                news.texture_rect[2] = news.texture_rect[0] + ((m >> 14) % 80) as f32;
                news.texture_rect[3] = news.texture_rect[1] + ((m >> 19) % 30) as f32;
            }
            news.show_time = if m.is_multiple_of(5) {
                -5
            } else {
                ((m >> 3) % 4000) as i32
            };
            news.receive_time = m as u64 * 977 + n as u64;
            wnd.add_news(&news);
        } else if what == 2 {
            ctx.borrow_mut().time_ms += m % 3000;
        }
        wnd.update();
        ctx.borrow_mut().draw.clear();
        wnd.draw();
        tree.clear();
        dump_tree_of(&*wnd, 0, &mut tree);
        let (count, hash) = {
            let ui = ctx.borrow();
            (ui.draw.quads.len(), hash_quads(&ui.draw.quads))
        };
        out.extend_from_slice(
            format!(
                "step {} {} count {} quads {} {} tree {:08x}\n",
                step,
                what,
                wnd.messages_count(),
                count,
                hash,
                crc32(&to_game_bytes(&tree))
            )
            .as_bytes(),
        );
    }
    tree.clear();
    dump_tree_of(&*wnd, 0, &mut tree);
    out.extend_from_slice(tree.as_bytes());
    for w in ctx.borrow().warnings() {
        out.extend_from_slice(format!("warning {}\n", w).as_bytes());
    }
    window_destroy(&*wnd);
}

fn dump_messages_wnds(folder: &str) -> Vec<u8> {
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_game_files(folder), 1024.0, 768.0);
    let mut out = Vec::new();
    dump_messages_of(&ctx, &next, &mut out, 120);
    out
}

fn dump_messages_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let mut more: BTreeMap<String, String> = BTreeMap::new();
    let a = next();
    let mut window = String::from("<w>");
    if a % 9 != 0 {
        window += &format!(
            "<sp_log_list x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" always_show_scroll=\"{}\"/>",
            10 + (a >> 4) % 100,
            200 + (a >> 11) % 200,
            200 + (a >> 15) % 200,
            60 + (a >> 19) % 200,
            if (a >> 3) % 2 == 0 { "1" } else { "0" }
        );
    }
    window += "</w>";
    if next() % 9 != 0 {
        more.insert("configs/ui/messages_window.xml".to_string(), window.clone());
    }
    let b = next();
    let c = next();
    let mut item = String::from("<w>");
    if b % 5 != 0 {
        item += &format!(
            "<icon_static x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" stretch=\"1\">{}</icon_static>",
            20 + (b >> 3) % 40,
            20 + (b >> 9) % 30,
            if (b >> 14) % 3 != 0 {
                "<texture>chk_e</texture>"
            } else {
                ""
            }
        );
    }
    if (b >> 16) % 5 != 0 {
        item += &format!(
            "<time_static x=\"{}\" y=\"0\" width=\"40\" height=\"16\"><text font=\"letterica16\" color=\"green\"/></time_static>",
            50 + (b >> 19) % 20
        );
    }
    if c % 5 != 0 {
        item += &format!(
            "<caption_static x=\"100\" y=\"{}\" width=\"150\" height=\"16\"><text font=\"graffiti22\"/></caption_static>",
            (c >> 3) % 4
        );
    }
    if (c >> 5) % 6 != 0 {
        let tag = if (c >> 8) % 3 == 0 {
            "text_static"
        } else {
            "msg_static"
        };
        let complex = if (c >> 21) % 4 == 0 { "0" } else { "1" };
        item += &format!(
            "<{} x=\"50\" y=\"{}\" width=\"{}\" height=\"16\" complex_mode=\"{}\"><text font=\"letterica16\" complex_mode=\"{}\"/></{}>",
            tag,
            16 + (c >> 10) % 8,
            80 + (c >> 13) % 200,
            complex,
            complex,
            tag
        );
    }
    if (c >> 19) % 3 == 0 {
        item += "<name_static x=\"0\" y=\"40\" width=\"50\" height=\"16\"><text>st_ok</text></name_static>";
    }
    item += "</w>";
    if next() % 11 != 0 {
        more.insert("configs/ui/maingame_pda_msg.xml".to_string(), item.clone());
    }
    more.insert(
        "configs/ui/textures_descr/ctl.xml".to_string(),
        dump_control_textures(),
    );
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_window_files_with(more), 1024.0, 768.0);
    let mut out = format!(
        "files {:08x} {:08x}\n",
        crc32(&to_game_bytes(&window)),
        crc32(&to_game_bytes(&item))
    )
    .into_bytes();
    dump_messages_of(&ctx, &next, &mut out, 150);
    out
}

// ---- The HUD (`Ui/UiHud`) ----

/// The HUD made from the context's maingame.xml over an actor of the game, then
/// made-up doings: items taken, put in hands and used, the actor's condition
/// changed, time passing, the weapon worked, things looked at.
fn dump_main_hud_of(
    ctx: &UiRef,
    system: &Rc<Ini>,
    read_config: &dyn Fn(&str) -> Option<String>,
    next: &dyn Fn() -> u32,
    out: &mut Vec<u8>,
    steps: i32,
) {
    let catalogue = Rc::new(ItemCatalogue::new(Some(system.clone())));
    let mut pool: Vec<String> = Vec::new();
    let mut ammo_pool: Vec<String> = Vec::new();
    for section in system.sections() {
        if let Some(info) = catalogue.get(&section.name) {
            pool.push(section.name.clone());
            if info.kind == ItemKind::Ammo {
                ammo_pool.push(section.name.clone());
            }
        }
    }
    let actor: ActorRef = Rc::new(RefCell::new(Actor::default()));
    actor.borrow_mut().new_game(&catalogue, Some(read_config));
    let hud: Wnd = Hud::new();
    let ok = hud.init_hud();
    hud.set_hud_actor(Some(actor.clone()));
    let mut tree = String::new();
    dump_tree_of(&*hud, 0, &mut tree);
    out.extend_from_slice(
        format!(
            "init {} pool {} items {}\n{}",
            ok as i32,
            pool.len(),
            actor.borrow().inventory.all().len(),
            tree
        )
        .as_bytes(),
    );
    let report = |out: &mut Vec<u8>| {
        hud.update();
        ctx.borrow_mut().draw.clear();
        hud.draw();
        let mut tree = String::new();
        dump_tree_of(&*hud, 0, &mut tree);
        let (count, hash) = {
            let ui = ctx.borrow();
            (ui.draw.quads.len(), hash_quads(&ui.draw.quads))
        };
        let actor = actor.borrow();
        let mut inventory = String::new();
        for i in actor.inventory.all() {
            let i = i.borrow();
            inventory += &format!(
                "{} {} {} {} {} {} {} {}\n",
                i.id,
                i.section,
                i.place as i32,
                i.slot,
                i.ammo,
                i.ammo_type,
                i.portions,
                num(i.condition)
            );
        }
        out.extend_from_slice(
            format!(
                " inventory {} {:08x}\n",
                actor.inventory.all().len(),
                crc32(&to_game_bytes(&inventory))
            )
            .as_bytes(),
        );
        out.extend_from_slice(
            format!(
                " quads {} {} tree {:08x} active {} {}{}{} {}\n",
                count,
                hash,
                crc32(&to_game_bytes(&tree)),
                actor.active_item().map_or(0, |a| a.borrow().id),
                actor.condition.is_dead() as i32,
                actor.weapon.params().is_some() as i32,
                actor.weapon.zoomed() as i32,
                num(actor.weapon.current_dispersion())
            )
            .as_bytes(),
        );
    };
    report(out);
    let tips = ["", "character_use", "st_ok", "inventory_item_use", ""];
    let (eye, forward) = ([0.0f32, 1.6, 0.0], [0.0f32, 0.0, 1.0]);
    let mut time = 0.0f32;
    for step in 0..steps {
        let what = next() % 14;
        let pick = next();
        let r = next();
        let all = actor.borrow().inventory.all();
        let item = if all.is_empty() {
            None
        } else {
            Some(all[pick as usize % all.len()].clone())
        };
        let section = if pool.is_empty() {
            String::new()
        } else {
            pool[r as usize % pool.len()].clone()
        };
        out.extend_from_slice(format!("step {} {}", step, what).as_bytes());
        if actor.borrow().condition.is_dead() && pick.is_multiple_of(4) {
            actor.borrow_mut().condition.health = 0.5;
            out.extend_from_slice(b" revived");
        }
        if what == 0 {
            // Few boxes of a kind: which of two boxes as full gives its rounds first is
            // `std::sort`'s business past sixteen of them.
            let info = if pool.is_empty() {
                None
            } else {
                catalogue.get(&section)
            };
            let same = all.iter().filter(|i| i.borrow().section == section).count();
            if info.is_some_and(|info| info.kind != ItemKind::Ammo || same < 4) && all.len() < 40 {
                let added = actor.borrow_mut().inventory.add(&section, pick & 1 != 0);
                out.extend_from_slice(
                    format!(" add {}", added.map_or(0, |a| a.borrow().id)).as_bytes(),
                );
            }
        } else if what == 1 {
            let slot = item
                .as_ref()
                .and_then(|item| item.borrow().info.as_ref().map(|info| info.slot));
            if let Some(slot) = slot {
                let done = actor.borrow_mut().inventory.to_slot(item.as_ref(), slot);
                out.extend_from_slice(format!(" slot {}", done as i32).as_bytes());
            }
        } else if what == 2 {
            actor.borrow_mut().select_slot((r % 14) as i32);
            let active = actor.borrow().active_item();
            out.extend_from_slice(
                format!(" select {}", active.map_or(0, |a| a.borrow().id)).as_bytes(),
            );
        } else if what == 3 {
            let used = actor.borrow_mut().use_item(item.as_ref());
            out.extend_from_slice(format!(" use {}", used as i32).as_bytes());
        } else if what == 4 {
            let mut actor = actor.borrow_mut();
            let c = &mut actor.condition;
            c.health = (r % 101) as f32 / 100.0;
            c.power = ((r >> 7) % 101) as f32 / 100.0;
            c.satiety = ((r >> 14) % 101) as f32 / 100.0;
            c.bleeding = if pick.is_multiple_of(5) {
                0.0
            } else {
                ((pick >> 3) % 100) as f32 / 100.0
            };
            c.radiation = if (pick >> 10).is_multiple_of(4) {
                0.0
            } else {
                ((pick >> 12) % 100) as f32 / 100.0
            };
        } else if what == 5 {
            if let Some(item) = &item {
                item.borrow_mut().condition = (r % 101) as f32 / 100.0;
            }
        } else if what == 6 {
            let motion = Motion::default();
            let real = (r % 300) as f32 * 0.01;
            actor
                .borrow_mut()
                .update(real * (1 + (pick >> 4) % 10) as f32, real, &motion);
            out.extend_from_slice(b" time");
        } else if what == 7 {
            let mut actor = actor.borrow_mut();
            if actor.active_item().is_none() {
                actor.select_slot(2 + ((r >> 4) % 2) as i32);
            }
            actor.weapon.set_trigger(pick & 1 != 0);
            let shooter = ShooterState {
                velocity: (r % 60) as f32 * 0.1,
                crouch: pick & 2 != 0,
                aiming: pick & 4 != 0,
                ..ShooterState::default()
            };
            time += 0.05;
            let frame = actor.update_weapon(0.05, &eye, &forward, &shooter, pick & 24 != 0, time);
            actor.weapon.set_zoomed(pick & 96 == 96);
            out.extend_from_slice(format!(" shots {}", frame.shots.len()).as_bytes());
        } else if what == 8 {
            let info = if pick.is_multiple_of(4) || pool.is_empty() {
                None
            } else {
                catalogue.get(&section)
            };
            hud.set_pickup_item(info.as_deref());
        } else if what == 9 {
            hud.set_use_tip(tips[(r % 5) as usize]);
            out.extend_from_slice(format!(" tip {}", hud.use_tip()).as_bytes());
        } else if what == 10 {
            let quick = if r.is_multiple_of(5) || pool.is_empty() {
                String::new()
            } else {
                match &item {
                    Some(item) if !r.is_multiple_of(2) => item.borrow().section.clone(),
                    _ => section.clone(),
                }
            };
            actor.borrow_mut().quick_slots[(pick % 4) as usize] = quick;
        } else if what == 11 {
            let mut ui = ctx.borrow_mut();
            ui.view_fov = 5.0 + (r % 180) as f32;
            if pick.is_multiple_of(7) {
                ui.widescreen = !ui.widescreen;
            }
        } else if what == 12 {
            if !ammo_pool.is_empty() {
                let ammo = &ammo_pool[r as usize % ammo_pool.len()];
                if all.iter().filter(|i| i.borrow().section == *ammo).count() < 4 {
                    actor
                        .borrow_mut()
                        .inventory
                        .add_ammo(ammo, (pick % 40) as i32);
                }
            }
        } else {
            let started = actor.borrow_mut().start_reload();
            out.extend_from_slice(format!(" start {}", started as i32).as_bytes());
            actor.borrow_mut().finish_reload();
        }
        out.extend_from_slice(b"\n");
        report(out);
    }
    for w in ctx.borrow().warnings() {
        out.extend_from_slice(format!("warning {}\n", w).as_bytes());
    }
    window_destroy(&*hud);
}

fn dump_main_huds(folder: &str) -> Vec<u8> {
    let configs = config_folder_of(folder);
    let system = Rc::new(Ini::load_file(&format!("{configs}/system.ltx")));
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    seed_game_random(12345);
    let read_config = |path: &str| {
        std::fs::read(format!("{configs}/{path}"))
            .ok()
            .map(|bytes| from_game_bytes(&bytes))
    };
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_game_files(folder), 1024.0, 768.0);
    let mut out = Vec::new();
    dump_main_hud_of(&ctx, &system, &read_config, &next, &mut out, 150);
    out
}

fn dump_main_hud_seed(seed_text: &str) -> Vec<u8> {
    let seed = seed_text.parse::<u32>().unwrap_or(0);
    let state = Cell::new(seed);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let mut more: BTreeMap<String, String> = BTreeMap::new();
    let b0 = next();
    let b1 = next();
    let b2 = next();
    let b3 = next();
    let mut layout = String::from("<w>");
    if b0 % 4 != 0 {
        layout += "<main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/>";
    }
    if (b0 >> 2) % 4 != 0 {
        layout += "<indicator_starvation x=\"20\" y=\"500\" width=\"32\" height=\"32\"/>";
    }
    if (b0 >> 4) % 4 != 0 {
        layout += "<indicator_helmet_broken x=\"60\" y=\"500\" width=\"32\" height=\"32\"/>";
    }
    if (b0 >> 6) % 4 != 0 {
        layout += "<indicator_outfit_broken x=\"100\" y=\"500\" width=\"32\" height=\"32\"/>";
    }
    if (b0 >> 8) % 4 != 0 {
        layout += "<indicator_weapon_broken x=\"140\" y=\"500\" width=\"32\" height=\"32\"/>";
    }
    if (b0 >> 10) % 4 != 0 {
        layout += "<indicator_overweight x=\"180\" y=\"500\" width=\"32\" height=\"32\"/>";
    }
    if (b0 >> 12) % 4 != 0 {
        layout += "<indicator_radiation x=\"220\" y=\"500\" width=\"32\" height=\"32\"/>";
    }
    if (b0 >> 14) % 4 != 0 {
        layout += "<indicator_bleeding x=\"260\" y=\"500\" width=\"32\" height=\"32\"/>";
    }
    if (b0 >> 16) % 4 != 0 {
        layout += "<indicator_booster_psy x=\"20\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_psy>";
    }
    if (b0 >> 18) % 4 != 0 {
        layout += "<indicator_booster_radia x=\"50\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_radia>";
    }
    if b1 % 4 != 0 {
        layout += "<indicator_booster_chem x=\"80\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_chem>";
    }
    if (b1 >> 2) % 4 != 0 {
        layout += "<indicator_booster_wound x=\"110\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_wound>";
    }
    if (b1 >> 4) % 4 != 0 {
        layout += "<indicator_booster_weight x=\"140\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_weight>";
    }
    if (b1 >> 6) % 4 != 0 {
        layout += "<indicator_booster_health x=\"170\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_health>";
    }
    if (b1 >> 8) % 4 != 0 {
        layout += "<indicator_booster_power x=\"200\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_power>";
    }
    if (b1 >> 10) % 4 != 0 {
        layout += "<indicator_booster_rad x=\"230\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_rad>";
    }
    if (b1 >> 12) % 4 != 0 {
        layout += "<quick_slot0 x=\"300\" y=\"700\" width=\"40\" height=\"40\"><counter x=\"20\" y=\"25\" width=\"20\" height=\"14\"><text font=\"letterica16\"/></counter></quick_slot0>";
    }
    if (b1 >> 14) % 4 != 0 {
        layout += "<quick_slot0_text x=\"300\" y=\"745\" width=\"40\" height=\"14\"><text font=\"letterica16\" align=\"c\"/></quick_slot0_text>";
    }
    if (b1 >> 16) % 4 != 0 {
        layout += "<quick_slot1 x=\"360\" y=\"700\" width=\"40\" height=\"40\"><counter x=\"20\" y=\"25\" width=\"20\" height=\"14\"><text font=\"letterica16\"/></counter></quick_slot1>";
    }
    if (b1 >> 18) % 4 != 0 {
        layout += "<quick_slot1_text x=\"360\" y=\"745\" width=\"40\" height=\"14\"><text font=\"letterica16\" align=\"c\"/></quick_slot1_text>";
    }
    if b2 % 4 != 0 {
        layout += "<quick_slot2 x=\"420\" y=\"700\" width=\"40\" height=\"40\"><counter x=\"20\" y=\"25\" width=\"20\" height=\"14\"><text font=\"letterica16\"/></counter></quick_slot2>";
    }
    if (b2 >> 2) % 4 != 0 {
        layout += "<quick_slot2_text x=\"420\" y=\"745\" width=\"40\" height=\"14\"><text font=\"letterica16\" align=\"c\"/></quick_slot2_text>";
    }
    if (b2 >> 4) % 4 != 0 {
        layout += "<quick_slot3 x=\"480\" y=\"700\" width=\"40\" height=\"40\"><counter x=\"20\" y=\"25\" width=\"20\" height=\"14\"><text font=\"letterica16\"/></counter></quick_slot3>";
    }
    if (b2 >> 6) % 4 != 0 {
        layout += "<quick_slot3_text x=\"480\" y=\"745\" width=\"40\" height=\"14\"><text font=\"letterica16\" align=\"c\"/></quick_slot3_text>";
    }
    if (b2 >> 8) % 4 != 0 {
        layout += "<pick_up_item x=\"437\" y=\"400\" width=\"150\" height=\"100\"/>";
    }
    if (b2 >> 10) % 4 != 0 {
        layout += "<quick_info x=\"1\" y=\"650\" width=\"1022\" height=\"40\"><text font=\"graffiti22\" align=\"c\"/></quick_info>";
    }
    if (b2 >> 12) % 4 != 0 {
        layout += "<hud_states x=\"800\" y=\"600\" width=\"220\" height=\"160\">";
        if (b2 >> 14) % 4 != 0 {
            layout +=
                "<back x=\"0\" y=\"0\" width=\"220\" height=\"160\"><texture>box</texture></back>";
        }
        if (b2 >> 16) % 4 != 0 {
            layout += "<progress_bar_health x=\"10\" y=\"10\" width=\"150\" height=\"10\" horz=\"1\" min=\"0\" max=\"100\"><progress><texture>slider</texture></progress></progress_bar_health>";
        }
        if (b2 >> 18) % 4 != 0 {
            layout += "<progress_bar_stamina x=\"10\" y=\"25\" width=\"150\" height=\"6\" horz=\"1\" min=\"0\" max=\"100\"><progress><texture>ui_slider_e</texture></progress></progress_bar_stamina>";
        }
        if b3 % 4 != 0 {
            layout += "<static_cur_ammo x=\"10\" y=\"50\" width=\"40\" height=\"22\"><text font=\"graffiti22\" align=\"r\"/></static_cur_ammo>";
        }
        if (b3 >> 2) % 4 != 0 {
            layout += "<static_fmj_ammo x=\"60\" y=\"50\" width=\"40\" height=\"16\"><text font=\"letterica16\"/></static_fmj_ammo>";
        }
        if (b3 >> 4) % 4 != 0 {
            layout += "<static_ap_ammo x=\"60\" y=\"70\" width=\"40\" height=\"16\"><text font=\"letterica16\"/></static_ap_ammo>";
        }
        if (b3 >> 6) % 4 != 0 {
            layout += "<static_grenade x=\"110\" y=\"50\" width=\"30\" height=\"16\"><text font=\"letterica16\"/></static_grenade>";
        }
        if (b3 >> 8) % 4 != 0 {
            layout += "<static_wpn_icon x=\"150\" y=\"40\" width=\"60\" height=\"40\"/>";
        }
        if (b3 >> 10) % 4 != 0 {
            layout += "<static_fire_mode x=\"10\" y=\"80\" width=\"30\" height=\"16\"><text font=\"letterica16\"/></static_fire_mode>";
        }
        layout += "</hud_states>";
    }
    layout += "</w>";
    if next() % 13 != 0 {
        more.insert("configs/ui/maingame.xml".to_string(), layout.clone());
    }
    more.insert(
        "configs/ui/textures_descr/ctl.xml".to_string(),
        dump_control_textures(),
    );
    more.insert(
        "configs/text/eng/q.xml".to_string(),
        "<string_table><string id=\"quick_use_str_1\"><text>F1, the first</text></string><string id=\"quick_use_str_2\"><text>F2</text></string>\
         <string id=\"quick_use_str_3\"><text>LongName</text></string><string id=\"character_use\"><text>Speak (F)</text></string>\
         <string id=\"inventory_item_use\"><text>Take</text></string></string_table>"
            .to_string(),
    );
    // A small game: food, ammunition, two guns, grenades, an outfit, a helmet and a
    // knife.
    let g = next();
    let h = next();
    let mut text = format!(
        "[inventory]\nmax_belt = 5\nmax_weight = {}\n[actor]\nmoney = 100\n",
        20 + g % 40
    );
    if g % 5 != 0 {
        text += "[hud_cursor]\n";
        if (g >> 3) % 4 != 0 {
            text += &format!("cross_length = 0.0{}\n", 10 + (g >> 5) % 30);
        }
        if (g >> 10) % 4 != 0 {
            text += &format!("min_radius = 0.00{}\n", (g >> 12) % 10);
        }
        if (g >> 16) % 4 != 0 {
            text += &format!("max_radius = 0.{}\n", 1 + (g >> 18) % 9);
        }
        if (g >> 21) % 4 != 0 {
            text += if (g >> 21) % 4 == 1 {
                "cross_color = 0.9, 0.2, 0.1\n"
            } else if (g >> 21) % 4 == 2 {
                "cross_color = 1.5, -1, 0.5, 0.25\n"
            } else {
                "cross_color = 0.3\n"
            };
        }
    }
    text += &format!(
        "[med0]\nclass = S_FOOD\ninv_grid_x = 1\ninv_grid_y = 2\ninv_weight = 0.5\neat_portions_num = {}\neat_satiety = 0.2\nboost_time = 3\nboost_health_restore = 0.01\n",
        1 + h % 3
    );
    text += "[med1]\nclass = II_MEDKI\ninv_grid_x = 2\ninv_grid_y = 2\ninv_weight = 0.2\neat_health = 0.3\nboost_time = 2\nboost_radiation_restore = 0.02\nboost_max_weight = 10\n";
    text += &format!(
        "[ammo0]\nclass = AMMO_S\ninv_grid_x = 3\ninv_grid_width = 2\ninv_weight = 0.3\nbox_size = {}\n",
        10 + (h >> 2) % 30
    );
    text += "[ammo1]\nclass = AMMO_S\ninv_grid_x = 5\ninv_weight = 0.3\nbox_size = 30\n";
    text += &format!(
        "[gun0]\nclass = WP_PM\ninv_grid_x = 6\ninv_grid_width = 2\ninv_weight = 1\nslot = 1\nrpm = 300\nammo_mag_size = 8\nhit_power = 0.3\nfire_dispersion_base = 0.{}\nzoom_enabled = true\nammo_class = ammo0{}\n{}",
        1 + (h >> 7) % 9,
        if (h >> 11) % 2 == 0 { ", ammo1" } else { "" },
        if (h >> 12) % 3 == 0 {
            ""
        } else if (h >> 12) % 3 == 1 {
            "fire_modes = 1, -1\n"
        } else {
            "fire_modes = 3\n"
        }
    );
    text += &format!(
        "[gun1]\nclass = WP_AK74\ninv_grid_x = 8\ninv_grid_width = 5\ninv_grid_height = 2\ninv_weight = 3\nslot = 2\nrpm = 600\nammo_mag_size = 30\nhit_power = 0.5\n{}",
        if (h >> 14) % 4 == 0 {
            ""
        } else {
            "ammo_class = ammo1\n"
        }
    );
    text += "[gren]\nclass = G_F1\ninv_grid_x = 13\ninv_weight = 0.4\nslot = 3\n";
    text += "[suit]\nclass = E_STLK\ninv_grid_x = 14\ninv_grid_width = 2\ninv_grid_height = 3\ninv_weight = 4\nslot = 6\n";
    text += "[helm]\nclass = E_HLMET\ninv_grid_x = 16\ninv_weight = 1\nslot = 11\n";
    text += "[knife]\nclass = WP_KNIFE\ninv_grid_x = 17\nslot = 0\nrpm = 100\nhit_power = 1.0\nfire_distance = 2\n";
    let read_config = |_: &str| -> Option<String> { None };
    seed_game_random(seed);
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_window_files_with(more), 1024.0, 768.0);
    let mut out = format!(
        "files {:08x} {:08x}\n",
        crc32(&to_game_bytes(&layout)),
        crc32(&to_game_bytes(&text))
    )
    .into_bytes();
    dump_main_hud_of(
        &ctx,
        &parse_made_up(&text),
        &read_config,
        &next,
        &mut out,
        200,
    );
    out
}

// ---- The main menu (`Ui/UiMainMenu`) ----

/// The sliding list of a layout under a state of the game, through made-up
/// doings (keys, the mouse, pages shown and set), then the menu itself:
/// activated, a frame, drawn, put away.
fn dump_main_menu_of(
    ctx: &UiRef,
    xml: &XmlReader,
    path: &str,
    state: &MenuGameState,
    next: &dyn Fn() -> u32,
    out: &Rc<RefCell<Vec<u8>>>,
    steps: i32,
) {
    let say = |text: &str| out.borrow_mut().extend_from_slice(text.as_bytes());
    let lists = [
        "menu_main",
        "menu_new_game",
        "menu_network_game",
        "menu_main_single",
    ];
    let sounds = out.clone();
    ctx.borrow_mut().play_sound = Some(Box::new(move |sound: &str| {
        sounds
            .borrow_mut()
            .extend_from_slice(format!("  sound {}\n", sound).as_bytes())
    }));
    let root: Wnd = make_window(DumpLogWindow {
        base: WindowBase::new("root"),
        log: DumpLogData {
            out: out.clone(),
            callbacks: WndCallback::default(),
        },
    });
    root.set_wnd_rect(UiRect::new(0.0, 0.0, 1024.0, 768.0));
    let sh: Wnd = MMShniaga::new();
    sh.set_auto_delete(true);
    root.attach_child(&sh);
    *sh.sh().is_binded.borrow_mut() = Some(Rc::new(|action: &str, dik: i32| {
        action == "kUI_ACCEPT" && dik == 0x39
    }));
    sh.init_shniaga(xml, path, state);
    let mut tree = String::new();
    dump_tree_of(&*root, 0, &mut tree);
    {
        let d = sh.sh();
        let (menu_music, menu_random) = {
            let ui = ctx.borrow();
            (ui.menu_music.len(), ui.menu_music_random)
        };
        say(&format!(
            "state {}{}{}{} music {} {} [{}] [{}] {}{}\n{}",
            state.level_loaded as i32,
            state.actor_alive as i32,
            state.single_player as i32,
            state.last_save_valid as i32,
            d.music.borrow().len(),
            d.random_music.get() as i32,
            d.wheel_sound.borrow(),
            d.wheel_click.borrow(),
            menu_music,
            menu_random as i32,
            tree
        ));
    }
    let view = sh.find_child("buttons_region").unwrap();
    let magnifier = sh.find_child("magnifire").unwrap();
    let slider = sh.find_child("shniaga").unwrap();
    let report = || {
        root.update();
        ctx.borrow_mut().draw.clear();
        root.draw();
        let mut tree = String::new();
        dump_tree_of(&*root, 0, &mut tree);
        let (count, hash) = {
            let ui = ctx.borrow();
            (ui.draw.quads.len(), hash_quads(&ui.draw.quads))
        };
        say(&format!(
            " page {} selected {} items {} at {} quads {} {} tree {:08x}\n",
            sh.get_shniaga_page() as i32,
            sh.selected_button()
                .map_or_else(|| "-".to_string(), |s| s.window_name()),
            view.get_size(),
            num(slider.get_wnd_pos().y),
            count,
            hash,
            crc32(&to_game_bytes(&tree))
        ));
    };
    report();
    let pages = [
        PageId::Main,
        PageId::NewGame,
        PageId::NewNetworkGame,
        PageId::None,
    ];
    for step in 0..steps {
        let n = next();
        let m = next();
        let what = n % 10;
        say(&format!("step {} {}\n", step, what));
        if what < 2 {
            let handled = sh.on_keyboard_action(
                if (n >> 4).is_multiple_of(2) {
                    0xC8
                } else {
                    0xD0
                },
                ui_msg::WINDOW_KEY_PRESSED,
            );
            say(&format!(" key {}\n", handled as i32));
        } else if what == 2 {
            let dik = if (n >> 4).is_multiple_of(3) {
                0xC8
            } else if (n >> 4) % 3 == 1 {
                0xD0
            } else {
                0x1E
            };
            let handled = sh.on_keyboard_action(dik, ui_msg::WINDOW_KEY_HOLD);
            say(&format!(" hold {}\n", handled as i32));
        } else if what == 3 {
            let dik = match (n >> 4) % 4 {
                0 => 0x1C,
                1 => 0x9C,
                2 => 0x39,
                _ => 0x1E,
            };
            let handled = sh.on_keyboard_action(
                dik,
                if (n >> 7).is_multiple_of(5) {
                    ui_msg::WINDOW_KEY_RELEASED
                } else {
                    ui_msg::WINDOW_KEY_PRESSED
                },
            );
            say(&format!(" accept {}\n", handled as i32));
        } else if what == 4 {
            let handled = sh.on_keyboard_action(0x01, ui_msg::WINDOW_KEY_PRESSED);
            say(&format!(" escape {}\n", handled as i32));
        } else if what == 5 {
            ctx.borrow_mut().time_ms += m % 400;
        } else if what == 6 {
            if view.get_size() > 0 {
                let r = view
                    .get_item((m >> 3) as usize % view.get_size())
                    .unwrap()
                    .get_absolute_rect();
                let cursor = UiVec2::new((r.x1 + r.x2) / 2.0, (r.y1 + r.y2) / 2.0);
                ctx.borrow_mut().cursor = cursor;
                let handled = root.on_mouse_action(cursor.x, cursor.y, ui_msg::WINDOW_MOUSE_MOVE);
                say(&format!(" move {}\n", handled as i32));
            }
        } else if what == 7 {
            let r = magnifier.get_absolute_rect();
            let cursor = UiVec2::new(
                (r.x1 + r.x2) / 2.0
                    + if (m >> 3).is_multiple_of(4) {
                        400.0
                    } else {
                        0.0
                    },
                (r.y1 + r.y2) / 2.0,
            );
            ctx.borrow_mut().cursor = cursor;
            ctx.borrow_mut().time_ms += 300;
            let down = root.on_mouse_action(cursor.x, cursor.y, ui_msg::WINDOW_LBUTTON_DOWN);
            let up = root.on_mouse_action(cursor.x, cursor.y, ui_msg::WINDOW_LBUTTON_UP);
            say(&format!(" click {}{}\n", down as i32, up as i32));
        } else if what == 8 {
            let page = pages[((m >> 2) % 4) as usize];
            if m.is_multiple_of(3) {
                sh.show_shniaga_page(page);
            } else if m % 3 == 1 {
                sh.set_visible_magnifier((m >> 4).is_multiple_of(2));
            } else {
                sh.set_shniaga_page(
                    page,
                    if (m >> 4).is_multiple_of(5) {
                        "no_such_file.xml"
                    } else {
                        "ui_mm_main.xml"
                    },
                    lists[((m >> 7) % 4) as usize],
                );
            }
        } else {
            ctx.borrow_mut().time_ms += 50;
        }
        report();
    }
    let warnings: Vec<String> = ctx.borrow().warnings().to_vec();
    for w in warnings {
        say(&format!("warning {}\n", w));
    }
    window_destroy(&*root);

    // CMainMenu over a start dialog of the host's.
    {
        let menu = MainMenu::new();
        let made = Rc::new(Cell::new(0));
        say(&format!(
            "menu {} {}{}\n",
            menu.version.borrow(),
            menu.is_active() as i32,
            menu.holder.ignore_pause.get() as i32
        ));
        menu.activate(true);
        say(&format!(
            " no maker {}{}\n",
            menu.is_active() as i32,
            menu.start_dialog().is_some() as i32
        ));
        let makes = !next().is_multiple_of(4);
        let count = made.clone();
        *menu.create_start_dialog.borrow_mut() = Some(Rc::new(move || {
            count.set(count.get() + 1);
            if makes || count.get() > 1 {
                let start: Wnd = DialogWnd::new("start");
                Some(start)
            } else {
                None
            }
        }));
        let log = out.clone();
        *menu.destroy_start_dialog.borrow_mut() = Some(Rc::new(move |dialog: &Wnd| {
            log.borrow_mut().extend_from_slice(
                format!(
                    "  destroyed {} {}\n",
                    dialog.window_name(),
                    dialog.is_shown() as i32
                )
                .as_bytes(),
            );
            window_destroy(&**dialog);
        }));
        let is_current = |menu: &MainMenu| {
            current_dialog_holder().is_some_and(|current| Rc::ptr_eq(&current, &menu.holder)) as i32
        };
        for round in 0..3 {
            menu.activate(true);
            let start = menu.start_dialog();
            say(&format!(
                " active {} {} {} open {} current {}\n",
                menu.is_active() as i32,
                made.get(),
                start.map_or_else(
                    || "-".to_string(),
                    |s| format!(
                        "{}{}",
                        s.is_shown() as i32,
                        s.dlg().work_in_pause.get() as i32
                    )
                ),
                menu.holder.open_count(),
                is_current(&menu)
            ));
            menu.on_frame();
            ctx.borrow_mut().draw.clear();
            menu.on_render();
            menu.notify_reloaded();
            if round == 1 {
                let reloaded = menu.reload_ui();
                say(&format!(" reloaded {} {}\n", reloaded as i32, made.get()));
            }
            ctx.borrow_mut().cursor_visible = true;
            menu.activate(false);
            let visible = ctx.borrow().cursor_visible;
            say(&format!(
                " off {}{}{} current {}\n",
                menu.is_active() as i32,
                menu.start_dialog().is_some() as i32,
                visible as i32,
                is_current(&menu)
            ));
        }
        menu.activate(true);
    }
    say(&format!(
        "menu gone {}\n",
        current_dialog_holder().is_some() as i32
    ));
    ctx.borrow_mut().play_sound = None;
}

fn dump_main_menus(folder: &str) -> Vec<u8> {
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_game_files(folder), 1024.0, 768.0);
    let mut xml = XmlReader::new();
    let loaded = ctx.borrow().load_xml(&mut xml, "ui_mm_main.xml", "ui");
    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(
        format!("loaded {}\n", loaded as i32).into_bytes(),
    ));
    for s in 0..5 {
        let game = MenuGameState {
            level_loaded: s >= 2,
            last_save_valid: s == 1,
            actor_alive: s != 3,
            single_player: s != 4,
        };
        dump_main_menu_of(&ctx, &xml, "shniaga_wnd", &game, &next, &out, 60);
    }

    out.borrow().clone()
}

fn dump_main_menu_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let list_names = [
        "menu_main",
        "menu_main_last_save",
        "menu_new_game",
        "menu_main_single",
        "menu_main_single_dead",
        "menu_main_mm",
        "menu_network_game",
    ];
    let fonts = [
        " font=\"letterica16\"",
        " font=\"graffiti22\" color=\"red\"",
        "",
        " font=\"no_such_font\"",
    ];
    let names = [
        "btn_new_game",
        "btn_load",
        "btn_new_back",
        "btn_quit",
        "btn_novice",
        "btn_options",
    ];
    let captions = ["st_ok", "st_long", "Plain"];
    let a = next();
    let b = next();
    let mut layout = format!(
        "<w><shniaga_wnd x=\"{}\" y=\"{}\" width=\"270\" height=\"{}\">",
        20 + a % 60,
        200 + (a >> 6) % 200,
        if (a >> 14) % 9 == 0 {
            1
        } else {
            200 + (a >> 14) % 300
        }
    );
    layout += &format!(
        "<buttons_region x=\"4\" y=\"0\" width=\"275\" height=\"{}\" always_show_scroll=\"0\" vert_interval=\"{}\"/>",
        100 + (a >> 19) % 300,
        b % 14
    );
    layout += "<shniaga x=\"8\" y=\"-20\" width=\"274\" height=\"61\"><texture>box</texture>";
    if (b >> 4) % 3 != 0 {
        layout += &format!(
            "<left_anim x=\"0\" y=\"10\" width=\"32\" height=\"{}\"><texture>chk_e</texture></left_anim>",
            16 + (b >> 6) % 32
        );
    }
    if (b >> 11) % 3 != 0 {
        layout += "<right_anim x=\"240\" y=\"10\" width=\"32\" height=\"32\"><texture>chk_e</texture></right_anim>";
    }
    if (b >> 13) % 3 == 0 {
        layout += "<left_grating x=\"0\" y=\"0\" width=\"20\" height=\"61\"><texture>ln</texture></left_grating><right_grating x=\"254\" y=\"0\" width=\"20\" height=\"61\"><texture>ln</texture></right_grating>";
    }
    layout += "<magnifire x=\"32\" y=\"15\" width=\"207\" height=\"32\" stretch=\"1\"><texture>slider</texture>";
    if (b >> 15) % 3 != 0 {
        layout += &format!("<y_offset>{}</y_offset>", (b >> 17) % 20);
    }
    layout += "</magnifire></shniaga></shniaga_wnd>";
    if (b >> 22) % 2 == 0 {
        layout += &format!("<button h=\"{}\"/>", 20 + a % 20);
    }
    for list_name in list_names {
        let c = next();
        if c % 6 == 0 {
            continue;
        }
        layout += &format!(
            "<{} btn_height=\"{}\"{}>",
            list_name,
            18 + (c >> 3) % 30,
            fonts[if (c >> 8) % 8 < 5 {
                (c >> 8) % 2
            } else {
                2 + (c >> 8) % 2
            } as usize]
        );
        let count = (c >> 12) % 7;
        for _ in 0..count {
            let e = next();
            layout += &format!(
                "<btn name=\"{}\" caption=\"{}\"/>",
                names[(e % 6) as usize],
                captions[((e >> 3) % 3) as usize]
            );
        }
        layout += &format!("</{}>", list_name);
    }
    let s = next();
    if s % 4 != 0 {
        layout += &format!(
            "<menu_sound random=\"{}\"><menu_music>music\\menu1</menu_music><menu_music></menu_music><menu_music>music\\menu2</menu_music>{}{}</menu_sound>",
            if s % 3 == 0 { "1" } else { "0" },
            if (s >> 3) % 3 != 0 {
                "<whell_sound>snd_wheel</whell_sound>"
            } else {
                ""
            },
            if (s >> 5) % 3 != 0 {
                "<whell_click>snd_click</whell_click>"
            } else {
                ""
            }
        );
    }
    layout += "</w>";
    let mut more: BTreeMap<String, String> = BTreeMap::new();
    more.insert("configs/ui/ui_mm_main.xml".to_string(), layout.clone());
    more.insert(
        "configs/ui/textures_descr/ctl.xml".to_string(),
        dump_control_textures(),
    );
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_window_files_with(more), 1024.0, 768.0);
    let mut xml = XmlReader::new();
    let loaded = ctx.borrow().load_xml(&mut xml, "ui_mm_main.xml", "ui");
    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(
        format!(
            "files {:08x} loaded {}\n",
            crc32(&to_game_bytes(&layout)),
            loaded as i32
        )
        .into_bytes(),
    ));
    let game = MenuGameState {
        level_loaded: (s >> 8) % 2 == 0,
        actor_alive: (s >> 9) % 2 == 0,
        single_player: (s >> 10) % 4 != 0,
        last_save_valid: (s >> 12) % 2 == 0,
    };
    dump_main_menu_of(&ctx, &xml, "shniaga_wnd", &game, &next, &out, 150);

    out.borrow().clone()
}

// ---- The sequences (`Ui/UiSequencer`) ----

/// Every sequence named, played over a host that prints what it is asked: time
/// passing, keys pressed, items skipped and stopped.
fn dump_sequences_of(
    ctx: &UiRef,
    names: &[String],
    next: &dyn Fn() -> u32,
    out: &Rc<RefCell<Vec<u8>>>,
    steps: i32,
) {
    let say = |text: &str| out.borrow_mut().extend_from_slice(text.as_bytes());
    let bindings: SharedBindings = Rc::new(RefCell::new(KeyBindings::default()));
    let fs = ctx.borrow().fs.clone();
    bindings.borrow_mut().load(&fs);
    let keys = all_keys();
    let actions = ["quit", "use", "jump", "inventory", "no_such_action"];
    for name in names {
        let salt = next();
        let paused = Rc::new(Cell::new((salt >> 3).is_multiple_of(3)));
        let game_window = Rc::new(Cell::new(false));
        let mut seq = Sequencer::new();
        if !(salt >> 5).is_multiple_of(7) {
            seq.bindings = Some(bindings.clone());
        }
        let log = |out: &Rc<RefCell<Vec<u8>>>, text: String| {
            out.borrow_mut().extend_from_slice(text.as_bytes())
        };
        let o = out.clone();
        seq.host.call = Some(Rc::new(move |function: &str| {
            log(&o, format!("  call {}\n", function))
        }));
        let o = out.clone();
        seq.host.check = Some(Rc::new(move |function: &str| {
            let passes = !crc_number(function).wrapping_add(salt).is_multiple_of(4);
            log(&o, format!("  check {} {}\n", function, passes as i32));
            passes
        }));
        let o = out.clone();
        seq.host.frame = Some(Rc::new(move |function: &str, factor: f32| {
            log(&o, format!("  frame {} {}\n", function, num(factor)))
        }));
        let o = out.clone();
        seq.host.play_sound = Some(Rc::new(move |sound: &str| {
            let c = crc_number(sound).wrapping_add(salt);
            let length = if c.is_multiple_of(5) {
                0.0
            } else {
                1.0 + (c % 7) as f32
            };
            log(&o, format!("  play {} {}\n", sound, num(length)));
            length
        }));
        let o = out.clone();
        seq.host.stop_sound = Some(Rc::new(move |sound: &str| {
            log(&o, format!("  stop {}\n", sound))
        }));
        let o = out.clone();
        seq.host.video_length = Some(Rc::new(move |texture: &str| {
            let c = crc_number(texture).wrapping_add(salt);
            let length = if c.is_multiple_of(3) {
                0.0
            } else {
                2.0 + (c % 9) as f32
            };
            log(&o, format!("  video {} {}\n", texture, num(length)));
            length
        }));
        let (o, p) = (out.clone(), paused.clone());
        seq.host.pause = Some(Rc::new(move |on: bool| {
            log(&o, format!("  pause {}\n", on as i32));
            p.set(on);
        }));
        let p = paused.clone();
        seq.host.paused = Some(Rc::new(move || p.get()));
        let o = out.clone();
        seq.host.show_pda = Some(Rc::new(move |section: &str| {
            log(&o, format!("  pda [{}]\n", section))
        }));
        if !(salt >> 8).is_multiple_of(5) {
            let g = game_window.clone();
            seq.host.game_window_shown = Some(Rc::new(move || g.get()));
        }
        let mut now = (salt % 100) as f32;
        say(&format!("sequence {}\n", name));
        let started = seq.start(name, now);
        let report = |seq: &Sequencer| {
            ctx.borrow_mut().draw.clear();
            seq.draw();
            let mut tree = String::new();
            if let Some(main_wnd) = seq.main_wnd() {
                dump_tree_of(&*main_wnd, 0, &mut tree);
            }
            let (count, hash) = {
                let ui = ctx.borrow();
                (ui.draw.quads.len(), hash_quads(&ui.draw.quads))
            };
            say(&format!(
                " active {}{}{}{} [{}] left {} video [{}] {} quads {} {} tree {:08x} paused {}\n",
                seq.is_active() as i32,
                seq.persistent() as i32,
                seq.over_main_menu() as i32,
                seq.grabs_input() as i32,
                seq.name(),
                seq.items_left(),
                seq.playing_video(),
                num(seq.playing_video_time()),
                count,
                hash,
                crc32(&to_game_bytes(&tree)),
                paused.get() as i32
            ));
        };
        say(&format!(" started {}\n", started as i32));
        report(&seq);
        let mut step = 0;
        while step < steps && seq.is_active() {
            let n = next();
            let what = n % 8;
            say(&format!(" step {} {}\n", step, what));
            if what < 4 {
                now += ((n >> 3) % 30) as f32 * 0.1;
                seq.on_frame(now);
            } else if what == 4 {
                let dik = keys[(n >> 3) as usize % keys.len()].1;
                let taken = seq.on_key_press(dik);
                say(&format!("  key {} {}\n", dik, taken as i32));
            } else if what == 5 {
                let dik = bindings.borrow().key(actions[((n >> 3) % 5) as usize], 0);
                let taken = seq.on_key_press(dik);
                say(&format!("  action key {} {}\n", dik, taken as i32));
            } else if what == 6 {
                if (n >> 3).is_multiple_of(6) {
                    seq.stop();
                } else {
                    seq.next();
                }
            } else if (n >> 3).is_multiple_of(2) {
                game_window.set(!game_window.get());
            } else {
                paused.set(!paused.get());
            }
            report(&seq);
            step += 1;
        }
        if (salt >> 11).is_multiple_of(2) {
            seq.stop();
        }
        say(&format!(" end {}\n", seq.is_active() as i32));
    }
    let warnings: Vec<String> = ctx.borrow().warnings().to_vec();
    for w in warnings {
        say(&format!("warning {}\n", w));
    }
}

fn dump_sequences(folder: &str) -> Vec<u8> {
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_game_files(folder), 1024.0, 768.0);
    let mut xml = XmlReader::new();
    let mut names: Vec<String> = Vec::new();
    let loaded = ctx.borrow().load_xml(&mut xml, "game_tutorials.xml", "ui");
    if let Some(root) = xml.root().filter(|_| loaded) {
        for child in &root.children {
            if !names.contains(&child.name) {
                names.push(child.name.clone());
            }
        }
    }
    names.push("no_such_sequence".to_string());
    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(
        format!("sequences {}\n", names.len()).into_bytes(),
    ));
    dump_sequences_of(&ctx, &names, &next, &out, 60);
    // Once more on a wide screen (global_wnd_16, the films' height).
    ctx.borrow_mut().widescreen = true;
    dump_sequences_of(&ctx, &names, &next, &out, 20);

    out.borrow().clone()
}

fn dump_sequence_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let pauses = ["on", "OFF", "ignore", "On"];
    let guards = ["", "any", "use", "jump", "no_such_action"];
    let functions = ["fx.a", "fx.b", "", "fx.c"];
    let mut text = String::from("<window>");
    let mut names: Vec<String> = Vec::new();
    let sequences = 1 + next() % 3;
    for q in 0..sequences {
        let g = next();
        let name = format!("seq{}", q);
        names.push(name.clone());
        text += &format!("<{}>", name);
        if g % 4 == 0 {
            text += "<play_each_item>1</play_each_item>";
        }
        if (g >> 2) % 3 == 0 {
            text += "<persistent/>";
        }
        if (g >> 4) % 3 == 0 {
            text += "<over_main_menu/>";
        }
        if (g >> 6) % 5 != 0 {
            text += &format!(
                "<global_wnd x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><auto_static x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><window_name>back</window_name><texture>box</texture></auto_static><pause_state>{}</pause_state>",
                pauses[((g >> 9) % 4) as usize]
            );
            if (g >> 11) % 2 == 0 {
                text += "<sound>global_snd</sound>";
            }
            if (g >> 12) % 2 == 0 {
                text += "<function_on_start>fx.begin</function_on_start>";
            }
            if (g >> 13) % 2 == 0 {
                text += "<function_on_stop>fx.end</function_on_stop>";
            }
            text += "</global_wnd>";
        }
        if (g >> 14) % 3 == 0 {
            text += "<global_wnd_16 x=\"10\" y=\"10\" width=\"1000\" height=\"700\"/>";
        }
        let count = (g >> 16) % 6;
        for _ in 0..count {
            let a = next();
            let b = next();
            let video = a % 3 == 0;
            text += if video {
                if (a >> 2) % 2 == 0 {
                    "<item type=\"video\">"
                } else {
                    "<item type=\"Video\">"
                }
            } else {
                "<item>"
            };
            if (a >> 3) % 4 == 0 {
                text += &format!(
                    "<disabled_key>{}</disabled_key>",
                    if (a >> 5) % 2 == 0 { "quit" } else { "use" }
                );
            }
            if (a >> 6) % 3 == 0 {
                text += &format!(
                    "<function_on_start>{}</function_on_start>",
                    functions[((a >> 8) % 4) as usize]
                );
            }
            if (a >> 10) % 3 == 0 {
                text += &format!(
                    "<function_on_stop>{}</function_on_stop>",
                    functions[((a >> 12) % 4) as usize]
                );
            }
            if (a >> 14) % 4 == 0 {
                text += &format!(
                    "<function_check_start>fx.check{}</function_check_start>",
                    (a >> 16) % 5
                );
            }
            if (a >> 19) % 4 == 0 {
                text += "<function_on_frame>fx.frame</function_on_frame>";
            }
            if (a >> 21) % 3 == 0 {
                text += &format!(
                    "<pause_state>{}</pause_state>",
                    pauses[((a >> 22) % 4) as usize]
                );
            }
            if video {
                if b % 3 == 0 {
                    text += &format!(
                        "<can_be_stopped>{}</can_be_stopped>",
                        if b % 2 == 0 { "off" } else { "on" }
                    );
                }
                if (b >> 2) % 3 == 0 {
                    text += "<back_show>off</back_show>";
                }
                if (b >> 4) % 3 == 0 {
                    text += &format!("<delay>{}</delay>", fixed2((b >> 6) % 300));
                }
                if (b >> 9) % 3 == 0 {
                    text += "<background x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><texture>box</texture></background>";
                }
                if (b >> 11) % 6 != 0 {
                    text += &format!(
                        "<video_wnd x=\"0\" y=\"0\" width=\"1024\" height=\"768\" stretch=\"1\"{}><texture{}>film{}</texture></video_wnd>",
                        if (b >> 14) % 2 == 0 {
                            " fullscreen=\"1\""
                        } else {
                            ""
                        },
                        if (b >> 15) % 2 == 0 {
                            " x=\"0\" y=\"0\" width=\"512\" height=\"256\""
                        } else {
                            ""
                        },
                        (b >> 16) % 4
                    );
                }
                if (b >> 18) % 3 != 0 {
                    text += &format!("<sound>film_snd{}</sound>", (b >> 20) % 5);
                }
            } else {
                if b % 4 != 0 {
                    text += &format!("<length_sec>{}</length_sec>", fixed2(b % 500));
                }
                if (b >> 3) % 3 == 0 {
                    text += "<sound>item_snd</sound>";
                }
                if (b >> 5) % 4 == 0 {
                    text += "<pda_section>pda_map</pda_section>";
                }
                if (b >> 7) % 2 == 0 {
                    text += &format!("<guard_key>{}</guard_key>", guards[((b >> 8) % 5) as usize]);
                }
                if (b >> 11) % 4 == 0 {
                    text += &format!(
                        "<grab_input>{}</grab_input>",
                        if (b >> 13) % 3 == 0 {
                            "1"
                        } else if (b >> 13) % 3 == 1 {
                            "off"
                        } else {
                            "On"
                        }
                    );
                }
                if (b >> 15) % 3 == 0 {
                    text += &format!(
                        "<action id=\"{}\" finalize=\"{}\">fx.action</action>",
                        if (b >> 17) % 2 == 0 { "use" } else { "jump" },
                        if (b >> 18) % 2 == 0 { "1" } else { "0" }
                    );
                }
                if (b >> 19) % 5 != 0 {
                    text += "<main_wnd x=\"100\" y=\"100\" width=\"800\" height=\"500\">";
                    let statics = (b >> 21) % 4;
                    for _ in 0..statics {
                        let c = next();
                        text += &format!(
                            "<auto_static x=\"{}\" y=\"{}\" width=\"200\" height=\"40\" start_time=\"{}\" length_sec=\"{}\"><texture>btn_e</texture><text font=\"letterica16\">st_long</text></auto_static>",
                            c % 300,
                            (c >> 9) % 200,
                            fixed2((c >> 14) % 300),
                            fixed2((c >> 17) % 400)
                        );
                    }
                    text += "</main_wnd>";
                }
            }
            text += "</item>";
        }
        text += &format!("</{}>", name);
    }
    text += "</window>";
    names.push("no_such_sequence".to_string());
    let mut more: BTreeMap<String, String> = BTreeMap::new();
    if next() % 13 != 0 {
        more.insert("configs/ui/game_tutorials.xml".to_string(), text.clone());
    }
    more.insert(
        "configs/default_controls.ltx".to_string(),
        "bind quit kESCAPE\nbind use kF\nbind jump kSPACE\nbind inventory kI\n".to_string(),
    );
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_window_files_with(more), 1024.0, 768.0);
    ctx.borrow_mut().widescreen = next() % 3 == 0;
    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(
        format!("files {:08x}\n", crc32(&to_game_bytes(&text))).into_bytes(),
    ));
    dump_sequences_of(&ctx, &names, &next, &out, 80);

    out.borrow().clone()
}

// ---- The PDA (`Ui/UiPda`) ----

/// The PDA made from the context's files over a made-up actor: opened and
/// closed, its tabs, the map moved, zoomed and dragged, tasks, spots, the
/// clock.
fn dump_pda_of(ctx: &UiRef, next: &dyn Fn() -> u32, out: &Rc<RefCell<Vec<u8>>>, steps: i32) {
    let say = |text: &str| out.borrow_mut().extend_from_slice(text.as_bytes());
    let tab_ids = ["eptTasks", "eptRanking", "eptLogs", "nonsense"];
    let nav_names = [
        "btn_nav_up",
        "btn_nav_down",
        "btn_nav_left",
        "btn_nav_right",
        "btn_nav_zoom_in",
        "btn_nav_zoom_out",
        "btn_nav_center",
        "btn_task_focus",
        "btn_nav_zmreset",
        "btn_nav_legend",
    ];
    let spot_types = [
        "storyline_task_location",
        "secondary_task_location",
        "no_spot_type",
        "bad_spot",
        "",
    ];
    let sounds = out.clone();
    ctx.borrow_mut().play_sound = Some(Box::new(move |sound: &str| {
        sounds
            .borrow_mut()
            .extend_from_slice(format!("  sound {}\n", sound).as_bytes())
    }));
    let actor: ActorRef = Rc::new(RefCell::new(Actor::default()));
    let holder = Rc::new(DialogHolder::default());
    let pda: Wnd = PdaWnd::new();
    let ok = pda.init_pda();
    pda.set_pda_actor(Some(actor.clone()));
    let mut tree = String::new();
    dump_tree_of(&*pda, 0, &mut tree);
    let map = pda.get_map();
    say(&format!(
        "init {} map {} second {}\n{}",
        ok as i32,
        map.is_some() as i32,
        pda.has_secondary_task_item() as i32,
        tree
    ));
    let mut level_names: Vec<String> = Vec::new();
    if let Some(map) = &map {
        for l in map.map_levels() {
            say(&format!(
                "level {} {} {} {}\n",
                l.name,
                l.texture,
                rect_text(&l.bound),
                rect_text(&l.global)
            ));
            level_names.push(l.name);
        }
    }
    level_names.push("nowhere".to_string());
    let report = || {
        pda.update();
        ctx.borrow_mut().draw.clear();
        if pda.is_shown() {
            holder.do_render_dialogs();
        } else {
            pda.draw();
        }
        let mut tree = String::new();
        dump_tree_of(&*pda, 0, &mut tree);
        let (count, hash) = {
            let ui = ctx.borrow();
            (ui.draw.quads.len(), hash_quads(&ui.draw.quads))
        };
        say(&format!(
            " shown {} open {} quads {} {} tree {:08x} spots {}\n",
            pda.is_shown() as i32,
            holder.open_count(),
            count,
            hash,
            crc32(&to_game_bytes(&tree)),
            map.as_ref().map_or(0, |m| m.spot_count())
        ));
    };
    report();
    let mut step = 0;
    while step < steps && ok {
        let n = next();
        let m = next();
        let what = n % 12;
        say(&format!("step {} {}\n", step, what));
        if what == 0 {
            let mut actor = actor.borrow_mut();
            actor.level = level_names[m as usize % level_names.len()].clone();
            actor.position[0] = ((m >> 4) % 2000) as f32 - 1000.0;
            actor.position[2] = ((m >> 13) % 2000) as f32 - 1000.0;
            actor.heading = ((n >> 4) % 628) as f32 / 100.0;
        } else if what == 1 {
            if pda.is_shown() {
                pda.hide_dialog();
            } else {
                holder.start_dialog(&pda, true);
            }
        } else if what == 2 {
            pda.set_active_pda_tab(tab_ids[(m % 4) as usize]);
        } else if what == 3 {
            if let Some(tabs) = pda.find_child("CUITabControl") {
                tabs.set_active_tab(tab_ids[(m % 4) as usize]);
            }
        } else if what == 4 {
            let cursor = UiVec2::new((m % 1024) as f32, ((m >> 10) % 768) as f32);
            ctx.borrow_mut().cursor = cursor;
            let handled = pda.on_mouse_action(
                cursor.x,
                cursor.y,
                if (n >> 4).is_multiple_of(2) {
                    ui_msg::WINDOW_MOUSE_WHEEL_UP
                } else {
                    ui_msg::WINDOW_MOUSE_WHEEL_DOWN
                },
            );
            say(&format!(" wheel {}\n", handled as i32));
        } else if what == 5 {
            ctx.borrow_mut().time_ms += 300;
            let mut cursor =
                UiVec2::new(350.0 + (m % 600) as f32, 110.0 + ((m >> 10) % 500) as f32);
            ctx.borrow_mut().cursor = cursor;
            ctx.borrow_mut().mouse_down[0] = true;
            let down = pda.on_mouse_action(cursor.x, cursor.y, ui_msg::WINDOW_LBUTTON_DOWN);
            cursor = UiVec2::new(
                cursor.x + ((n >> 4) % 200) as f32 - 100.0,
                cursor.y + ((n >> 12) % 200) as f32 - 100.0,
            );
            ctx.borrow_mut().cursor = cursor;
            if (n >> 20).is_multiple_of(5) {
                ctx.borrow_mut().mouse_down[0] = false;
            }
            let moved = pda.on_mouse_action(cursor.x, cursor.y, ui_msg::WINDOW_MOUSE_MOVE);
            ctx.borrow_mut().mouse_down[0] = false;
            let up = pda.on_mouse_action(cursor.x, cursor.y, ui_msg::WINDOW_LBUTTON_UP);
            say(&format!(
                " drag {}{}{}\n",
                down as i32, moved as i32, up as i32
            ));
        } else if what == 6 {
            let button = pda.find_child(nav_names[(m % 10) as usize]);
            if let (Some(map), Some(button)) = (&map, &button) {
                map.send_message(
                    Some(&**button),
                    if (m >> 4).is_multiple_of(6) {
                        ui_msg::BUTTON_DOWN
                    } else {
                        ui_msg::BUTTON_CLICKED
                    },
                    None,
                );
            }
            say(&format!(" nav {}\n", button.is_some() as i32));
        } else if what == 7 {
            let story = TaskView {
                has: !m.is_multiple_of(3),
                title: if (m >> 2).is_multiple_of(2) {
                    "st_ok"
                } else {
                    "A task"
                }
                .to_string(),
                icon: if (m >> 3).is_multiple_of(3) {
                    ""
                } else {
                    "chk_e"
                }
                .to_string(),
            };
            let second = TaskView {
                has: (m >> 5).is_multiple_of(2),
                title: "st_long".to_string(),
                icon: if (m >> 6).is_multiple_of(2) {
                    ""
                } else {
                    "btn_e"
                }
                .to_string(),
            };
            pda.set_active_tasks(&story, &second);
        } else if what == 8 {
            let mut spots: Vec<MapSpot> = Vec::new();
            let count = m % 4;
            for _ in 0..count {
                let s = next();
                spots.push(MapSpot {
                    kind: spot_types[(s % 5) as usize].to_string(),
                    level: level_names[(s >> 3) as usize % level_names.len()].clone(),
                    x: ((s >> 6) % 1000) as f32 - 500.0,
                    z: ((s >> 14) % 1000) as f32 - 500.0,
                    hint: String::new(),
                });
            }
            if let Some(map) = &map {
                map.set_spots(spots);
            }
        } else if what == 9 {
            let d = pda.pda();
            d.game_time.set(
                (m as u64)
                    .wrapping_mul(1000003)
                    .wrapping_mul((n % 4000) as u64),
            );
            d.close_keys.borrow_mut().clear();
            if (n >> 12).is_multiple_of(2) {
                d.close_keys.borrow_mut().push(0x19);
            }
            let diks = [0x01, 0x19, 0x32];
            let handled = pda.on_keyboard_action(
                diks[((n >> 13) % 3) as usize],
                if (n >> 15).is_multiple_of(4) {
                    ui_msg::WINDOW_KEY_RELEASED
                } else {
                    ui_msg::WINDOW_KEY_PRESSED
                },
            );
            say(&format!(" key {}\n", handled as i32));
        } else if what == 10 {
            if let Some(map) = &map {
                match m % 4 {
                    0 => map.view_actor(),
                    1 => map.reset_zoom(),
                    2 => map.zoom_map(
                        if (m >> 2).is_multiple_of(2) { 2.0 } else { 0.3 },
                        UiVec2::new(((m >> 3) % 1024) as f32, ((m >> 13) % 768) as f32),
                    ),
                    _ => map.move_map(
                        ((m >> 2) % 400) as f32 - 200.0,
                        ((m >> 11) % 400) as f32 - 200.0,
                    ),
                }
            }
        } else {
            let mut actor = actor.borrow_mut();
            actor.money = (m % 100000) as i32;
            actor.name = if (m >> 3).is_multiple_of(2) {
                "st_ok"
            } else {
                "Strelok"
            }
            .to_string();
            actor.icon = match (m >> 4) % 3 {
                0 => "",
                1 => "chk_e",
                _ => "btn_e",
            }
            .to_string();
        }
        report();
        step += 1;
    }
    let warnings: Vec<String> = ctx.borrow().warnings().to_vec();
    for w in warnings {
        say(&format!("warning {}\n", w));
    }
    window_destroy(&*pda);
    ctx.borrow_mut().play_sound = None;
}

fn dump_pdas(folder: &str) -> Vec<u8> {
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_game_files(folder), 1024.0, 768.0);
    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    dump_pda_of(&ctx, &next, &out, 200);

    out.borrow().clone()
}

fn dump_pda_seed(seed_text: &str) -> Vec<u8> {
    let state = Cell::new(seed_text.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let mut more: BTreeMap<String, String> = BTreeMap::new();
    let pb0 = next();
    let pb1 = next();
    let pb2 = next();
    let pb3 = next();
    let pb4 = next();
    let pb5 = next();
    let pb6 = next();
    let mut xml_pda = String::from("<w>");
    if pb0 % 4 != 0 {
        xml_pda += "<main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/>";
    }
    if (pb0 >> 2) % 4 != 0 {
        xml_pda += "<background_static x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><texture>box</texture></background_static>";
    }
    if (pb0 >> 4) % 4 != 0 {
        xml_pda += "<noice_static x=\"10\" y=\"10\" width=\"1000\" height=\"700\"><texture>slider</texture></noice_static>";
    }
    if (pb0 >> 6) % 4 != 0 {
        xml_pda += "<caption_static x=\"40\" y=\"20\" width=\"300\" height=\"22\"><text font=\"graffiti22\"/></caption_static>";
    }
    if (pb0 >> 8) % 4 != 0 {
        xml_pda += "<clock_wnd x=\"900\" y=\"20\" width=\"80\" height=\"16\"><text font=\"letterica16\"/></clock_wnd>";
    }
    if (pb0 >> 10) % 4 != 0 {
        xml_pda += "<close_button x=\"980\" y=\"10\" width=\"30\" height=\"20\"><texture>btn</texture></close_button>";
    }
    if (pb0 >> 12) % 4 != 0 {
        xml_pda += "<tab x=\"50\" y=\"50\" width=\"600\" height=\"24\"><button x=\"0\" y=\"0\" width=\"190\" height=\"24\" id=\"eptTasks\"><texture>btn</texture><text>eptTasks</text></button><button x=\"200\" y=\"0\" width=\"190\" height=\"24\" id=\"eptRanking\"><texture>btn</texture><text>eptRanking</text></button><button x=\"400\" y=\"0\" width=\"190\" height=\"24\" id=\"eptLogs\"><texture>btn</texture><text>eptLogs</text></button></tab>";
    }
    xml_pda += "</w>";
    let mut xml_tasks = String::from("<w>");
    if (pb0 >> 14) % 4 != 0 {
        xml_tasks += "<main_wnd x=\"20\" y=\"80\" width=\"980\" height=\"660\"/>";
    }
    if (pb0 >> 16) % 4 != 0 {
        xml_tasks += "<background x=\"0\" y=\"0\" width=\"980\" height=\"660\"><texture>frm</texture></background>";
    }
    if (pb0 >> 18) % 4 != 0 {
        xml_tasks += "<center_background x=\"10\" y=\"10\" width=\"960\" height=\"640\"><texture>box</texture></center_background>";
    }
    if pb1 % 4 != 0 {
        xml_tasks += "<line_devider x=\"300\" y=\"0\" width=\"4\" height=\"660\"></line_devider>";
    }
    if (pb1 >> 2) % 4 != 0 {
        xml_tasks += "<map_wnd map_move_step=\"7\">";
        if (pb1 >> 4) % 4 != 0 {
            xml_tasks += "<main_wnd x=\"310\" y=\"10\" width=\"650\" height=\"640\"><auto_static x=\"0\" y=\"0\" width=\"650\" height=\"640\"><texture>box</texture></auto_static></main_wnd>";
        }
        if (pb1 >> 6) % 4 != 0 {
            xml_tasks +=
                "<level_frame x=\"20\" y=\"20\" width=\"600\" height=\"500\"></level_frame>";
        }
        if (pb1 >> 8) % 4 != 0 {
            xml_tasks += "<main_map_frame x=\"10\" y=\"10\" width=\"620\" height=\"520\"><auto_static x=\"0\" y=\"0\" width=\"620\" height=\"520\"><texture>frm_back</texture></auto_static></main_map_frame>";
        }
        xml_tasks += "</map_wnd>";
    }
    if (pb1 >> 10) % 4 != 0 {
        xml_tasks += "<filter_treasures x=\"10\" y=\"100\" width=\"16\" height=\"16\"><texture>chk</texture></filter_treasures>";
    }
    if (pb1 >> 12) % 4 != 0 {
        xml_tasks += "<filter_primary_objects x=\"10\" y=\"120\" width=\"16\" height=\"16\"><texture>chk</texture></filter_primary_objects>";
    }
    if (pb1 >> 14) % 4 != 0 {
        xml_tasks += "<filter_secondary_tasks x=\"10\" y=\"140\" width=\"16\" height=\"16\"><texture>chk</texture></filter_secondary_tasks>";
    }
    if (pb1 >> 16) % 4 != 0 {
        xml_tasks += "<filter_quest_npcs x=\"10\" y=\"160\" width=\"16\" height=\"16\"><texture>chk</texture></filter_quest_npcs>";
    }
    if (pb1 >> 18) % 4 != 0 {
        xml_tasks += "<storyline_task_item x=\"10\" y=\"200\" width=\"280\" height=\"60\">";
        if pb2 % 4 != 0 {
            xml_tasks += "<t_icon x=\"0\" y=\"0\" width=\"50\" height=\"50\"></t_icon>";
        }
        if (pb2 >> 2) % 4 != 0 {
            xml_tasks += "<t_caption x=\"60\" y=\"0\" width=\"200\" height=\"40\"><text font=\"letterica16\"/></t_caption>";
        }
        xml_tasks += "</storyline_task_item>";
    }
    if (pb2 >> 4) % 4 != 0 {
        xml_tasks += "<secondary_task_item x=\"10\" y=\"270\" width=\"280\" height=\"60\">";
        if (pb2 >> 6) % 4 != 0 {
            xml_tasks += "<t_icon x=\"0\" y=\"0\" width=\"50\" height=\"50\"></t_icon>";
        }
        if (pb2 >> 8) % 4 != 0 {
            xml_tasks += "<t_caption x=\"60\" y=\"0\" width=\"200\" height=\"40\"><text font=\"letterica16\"/></t_caption>";
        }
        xml_tasks += "</secondary_task_item>";
    }
    if (pb2 >> 10) % 4 != 0 {
        xml_tasks += "<btn_task_focus x=\"10\" y=\"340\" width=\"40\" height=\"20\"><texture>btn</texture></btn_task_focus>";
    }
    if (pb2 >> 12) % 4 != 0 {
        xml_tasks += "<btn_nav_parent x=\"854\" y=\"458\" width=\"69\" height=\"69\">";
        if (pb2 >> 14) % 4 != 0 {
            xml_tasks += "<btn_nav_0 x=\"0\" y=\"0\" width=\"21\" height=\"21\"><window_name>btn_nav_legend</window_name><texture>btn</texture></btn_nav_0>";
        }
        if (pb2 >> 16) % 4 != 0 {
            xml_tasks += "<btn_nav_1 x=\"24\" y=\"0\" width=\"21\" height=\"21\"><window_name>btn_nav_up</window_name><texture>btn</texture></btn_nav_1>";
        }
        if (pb2 >> 18) % 4 != 0 {
            xml_tasks += "<btn_nav_2 x=\"48\" y=\"0\" width=\"21\" height=\"21\"><window_name>btn_nav_zoom_in</window_name><texture>btn</texture></btn_nav_2>";
        }
        if pb3 % 4 != 0 {
            xml_tasks += "<btn_nav_3 x=\"0\" y=\"24\" width=\"21\" height=\"21\"><window_name>btn_nav_left</window_name><texture>btn</texture></btn_nav_3>";
        }
        if (pb3 >> 2) % 4 != 0 {
            xml_tasks += "<btn_nav_4 x=\"24\" y=\"24\" width=\"21\" height=\"21\"><window_name>btn_nav_center</window_name><texture>btn</texture></btn_nav_4>";
        }
        if (pb3 >> 4) % 4 != 0 {
            xml_tasks += "<btn_nav_5 x=\"48\" y=\"24\" width=\"21\" height=\"21\"><window_name>btn_nav_right</window_name><texture>btn</texture></btn_nav_5>";
        }
        if (pb3 >> 6) % 4 != 0 {
            xml_tasks += "<btn_nav_6 x=\"0\" y=\"48\" width=\"21\" height=\"21\"><window_name>btn_nav_zmreset</window_name><texture>btn</texture></btn_nav_6>";
        }
        if (pb3 >> 8) % 4 != 0 {
            xml_tasks += "<btn_nav_7 x=\"24\" y=\"48\" width=\"21\" height=\"21\"><window_name>btn_nav_down</window_name><texture>btn</texture></btn_nav_7>";
        }
        if (pb3 >> 10) % 4 != 0 {
            xml_tasks += "<btn_nav_8 x=\"48\" y=\"48\" width=\"21\" height=\"21\"><window_name>btn_nav_zoom_out</window_name><texture>btn</texture></btn_nav_8>";
        }
        xml_tasks += "</btn_nav_parent>";
    }
    xml_tasks += "</w>";
    let mut xml_ranking = String::from("<w>");
    if (pb3 >> 12) % 4 != 0 {
        xml_ranking += "<main_wnd x=\"20\" y=\"80\" width=\"980\" height=\"660\"/>";
    }
    if (pb3 >> 14) % 4 != 0 {
        xml_ranking += "<background x=\"0\" y=\"0\" width=\"980\" height=\"660\"><texture>box</texture></background>";
    }
    if (pb3 >> 16) % 4 != 0 {
        xml_ranking += "<down_background x=\"0\" y=\"400\" width=\"980\" height=\"260\"><texture>frm</texture></down_background>";
    }
    if (pb3 >> 18) % 4 != 0 {
        xml_ranking += "<actor_ch_info x=\"10\" y=\"10\" width=\"300\" height=\"120\">";
        if pb4 % 4 != 0 {
            xml_ranking += "<icon x=\"0\" y=\"0\" width=\"100\" height=\"100\"></icon>";
        }
        if (pb4 >> 2) % 4 != 0 {
            xml_ranking += "<name_static x=\"110\" y=\"0\" width=\"180\" height=\"20\"><text font=\"letterica16\"/></name_static>";
        }
        xml_ranking += "</actor_ch_info>";
    }
    if (pb4 >> 4) % 4 != 0 {
        xml_ranking += "<actor_icon_over x=\"10\" y=\"150\" width=\"30\" height=\"30\"><texture>chk_e</texture></actor_icon_over>";
    }
    if (pb4 >> 6) % 4 != 0 {
        xml_ranking += "<money_caption x=\"50\" y=\"150\" width=\"30\" height=\"30\"><texture>chk_e</texture></money_caption>";
    }
    if (pb4 >> 8) % 4 != 0 {
        xml_ranking += "<monster_background x=\"90\" y=\"150\" width=\"30\" height=\"30\"><texture>chk_e</texture></monster_background>";
    }
    if (pb4 >> 10) % 4 != 0 {
        xml_ranking += "<favorite_weapon_back x=\"130\" y=\"150\" width=\"30\" height=\"30\"><texture>chk_e</texture></favorite_weapon_back>";
    }
    if (pb4 >> 12) % 4 != 0 {
        xml_ranking += "<achievements_background x=\"170\" y=\"150\" width=\"30\" height=\"30\"><texture>chk_e</texture></achievements_background>";
    }
    if (pb4 >> 14) % 4 != 0 {
        xml_ranking += "<money_value x=\"120\" y=\"60\" width=\"150\" height=\"20\"><text font=\"letterica16\"/></money_value>";
    }
    xml_ranking += "</w>";
    let mut xml_logs = String::from("<w>");
    if (pb4 >> 16) % 4 != 0 {
        xml_logs += "<main_wnd x=\"20\" y=\"80\" width=\"980\" height=\"660\"/>";
    }
    if (pb4 >> 18) % 4 != 0 {
        xml_logs += "<background x=\"0\" y=\"0\" width=\"980\" height=\"660\"><texture>frm</texture></background>";
    }
    if pb5 % 4 != 0 {
        xml_logs += "<center_background x=\"10\" y=\"10\" width=\"960\" height=\"640\"><texture>box</texture></center_background>";
    }
    if (pb5 >> 2) % 4 != 0 {
        xml_logs += "<center_caption x=\"20\" y=\"20\" width=\"200\" height=\"20\"><text font=\"letterica16\"/></center_caption>";
    }
    if (pb5 >> 4) % 4 != 0 {
        xml_logs += "<period_caption x=\"300\" y=\"20\" width=\"100\" height=\"20\"><text font=\"letterica16\"/></period_caption>";
    }
    if (pb5 >> 6) % 4 != 0 {
        xml_logs += "<period x=\"420\" y=\"20\" width=\"120\" height=\"20\"><text font=\"letterica16\"/></period>";
    }
    if (pb5 >> 8) % 4 != 0 {
        xml_logs += "<filter_news x=\"20\" y=\"60\" width=\"16\" height=\"16\"><texture>chk</texture></filter_news>";
    }
    if (pb5 >> 10) % 4 != 0 {
        xml_logs += "<filter_talk x=\"60\" y=\"60\" width=\"16\" height=\"16\"><texture>chk</texture></filter_talk>";
    }
    if (pb5 >> 12) % 4 != 0 {
        xml_logs += "<btn_prev_period x=\"560\" y=\"20\" width=\"20\" height=\"20\"><texture>btn</texture></btn_prev_period>";
    }
    if (pb5 >> 14) % 4 != 0 {
        xml_logs += "<btn_next_period x=\"590\" y=\"20\" width=\"20\" height=\"20\"><texture>btn</texture></btn_next_period>";
    }
    xml_logs += "</w>";
    let mut xml_spots = String::from("<w>");
    if (pb5 >> 16) % 4 != 0 {
        xml_spots += "<actor_level_spot width=\"20\" height=\"22\"><texture>chk_t</texture></actor_level_spot>";
    }
    if (pb5 >> 18) % 4 != 0 {
        xml_spots += "<actor_level_spot_p width=\"40\" height=\"44\"><texture>btn_h</texture></actor_level_spot_p>";
    }
    if pb6 % 4 != 0 {
        xml_spots +=
            "<storyline_task_location><level_map spot=\"spot_a\"/></storyline_task_location>";
    }
    if (pb6 >> 2) % 4 != 0 {
        xml_spots += "<spot_a width=\"24\" height=\"18\"><texture r=\"255\" g=\"128\" b=\"0\" a=\"200\">chk_e</texture></spot_a>";
    }
    if (pb6 >> 4) % 4 != 0 {
        xml_spots += "<secondary_task_location><level_map spot=\"spot_b\"/></secondary_task_location><spot_b><texture>btn_t</texture></spot_b>";
    }
    if (pb6 >> 6) % 4 != 0 {
        xml_spots += "<no_spot_type><level_map spot=\"spot_none\"/></no_spot_type>";
    }
    if (pb6 >> 8) % 4 != 0 {
        xml_spots += "<bad_spot><level_map spot=\"spot_bare\"/></bad_spot><spot_bare width=\"5\" height=\"5\"/>";
    }
    xml_spots += "</w>";
    let have = next();
    if have % 9 != 0 {
        more.insert("configs/ui/pda.xml".to_string(), xml_pda.clone());
    }
    if (have >> 4) % 7 != 0 {
        more.insert("configs/ui/pda_tasks.xml".to_string(), xml_tasks.clone());
    }
    if (have >> 8) % 7 != 0 {
        more.insert(
            "configs/ui/pda_ranking.xml".to_string(),
            xml_ranking.clone(),
        );
    }
    if (have >> 12) % 7 != 0 {
        more.insert("configs/ui/pda_logs.xml".to_string(), xml_logs.clone());
    }
    if (have >> 16) % 7 != 0 {
        more.insert("configs/ui/map_spots.xml".to_string(), xml_spots.clone());
    }
    more.insert(
        "configs/ui/textures_descr/ctl.xml".to_string(),
        dump_control_textures(),
    );
    // The maps: a global map and up to three levels on it.
    let g = next();
    let mut game = String::new();
    if g % 5 != 0 {
        game += "[global_map]\n";
        if (g >> 3) % 4 != 0 {
            game += "texture = ui\\ui_made_up_map\n";
        }
        if (g >> 5) % 4 != 0 {
            game += &if (g >> 7) % 5 == 0 {
                "bound_rect = 0, 0, nonsense\n".to_string()
            } else {
                format!(
                    "bound_rect = 0.0, 0.0, {}, {}.0\n",
                    600 + (g >> 9) % 800,
                    600 + (g >> 14) % 800
                )
            };
        }
        if (g >> 19) % 4 != 0 {
            game += &format!("max_zoom = {}.5\n", 1 + (g >> 21) % 7);
        }
    }
    game += "[level_maps_single]\n";
    let levels = next() % 4;
    let mut sections = String::new();
    for i in 0..levels {
        let l = next();
        let name = format!("lvl{}", i);
        game += &format!("{} =\n", name);
        if l % 6 != 0 {
            sections += &format!(
                "[{}]\nglobal_rect = {}.0, {}.0,{}, {}\n",
                name,
                50 + i * 250 + l % 100,
                100 + (l >> 7) % 300,
                250 + i * 250 + (l >> 9) % 100,
                450 + (l >> 13) % 300
            );
        }
        if (l >> 16) % 6 != 0 {
            more.insert(
                format!("levels/{}/level.ltx", name),
                format!(
                    "[level_map]\n{}bound_rect = -{}.5, -300.0, {}.0, 500.25\n",
                    if (l >> 19) % 7 == 0 {
                        String::new()
                    } else {
                        format!("texture = map\\map_{}\n", name)
                    },
                    200 + (l >> 3) % 400,
                    300 + (l >> 10) % 400
                ),
            );
        }
    }
    game += &sections;
    more.insert("configs/game.ltx".to_string(), game.clone());
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_window_files_with(more), 1024.0, 768.0);
    let out: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(
        format!(
            "files {:08x} {:08x} {:08x} {:08x} {:08x} {:08x}\n",
            crc32(&to_game_bytes(&xml_pda)),
            crc32(&to_game_bytes(&xml_tasks)),
            crc32(&to_game_bytes(&xml_ranking)),
            crc32(&to_game_bytes(&xml_logs)),
            crc32(&to_game_bytes(&xml_spots)),
            crc32(&to_game_bytes(&game))
        )
        .into_bytes(),
    ));
    dump_pda_of(&ctx, &next, &out, 200);

    out.borrow().clone()
}

// ---- The inventory, search and trade windows (`ui/actor_menu`) ----

/// What the dump's partners hold: items of their own, made as a game's host
/// would make them.
struct DumpHeld {
    actor: ActorRef,
    catalogue: Rc<ItemCatalogue>,
    held: RefCell<Vec<ItemRef>>,
    next_id: Rc<Cell<u32>>,
}

impl DumpHeld {
    fn hold(&self, section: &str) {
        let mut item = Item {
            id: self.next_id.get(),
            section: section.to_string(),
            info: self.catalogue.get(section),
            ..Item::default()
        };
        self.next_id.set(self.next_id.get().wrapping_add(1));
        if let Some(info) = &item.info {
            item.ammo = if info.kind == ItemKind::Ammo {
                info.box_size
            } else {
                0
            };
            item.portions = info.portions;
        }
        self.held.borrow_mut().push(Rc::new(RefCell::new(item)));
    }

    fn all(&self) -> Vec<ItemRef> {
        self.held.borrow().clone()
    }

    fn release(&self, item: &ItemRef) -> bool {
        let found = self.held.borrow().iter().position(|i| Rc::ptr_eq(i, item));
        let Some(found) = found else { return false };
        let section = item.borrow().section.clone();
        self.actor.borrow_mut().inventory.add(&section, false);
        self.held.borrow_mut().remove(found);
        true
    }

    fn text(&self) -> String {
        let mut text = String::new();
        for i in self.held.borrow().iter() {
            let i = i.borrow();
            text += &format!("{} {}\n", i.id, i.section);
        }
        text
    }
}

struct DumpBody {
    h: DumpHeld,
    takes: Cell<bool>,
    name: &'static str,
    community: &'static str,
    icon: &'static str,
    person: bool,
}

impl SearchPartner for DumpBody {
    fn name(&self) -> String {
        self.name.to_string()
    }
    fn community(&self) -> String {
        self.community.to_string()
    }
    fn icon(&self) -> String {
        self.icon.to_string()
    }
    fn person(&self) -> bool {
        self.person
    }
    fn items(&self) -> Vec<ItemRef> {
        self.h.all()
    }
    fn take(&self, item: &ItemRef) {
        self.h.release(item);
    }
    fn give(&self, item: &ItemRef) -> bool {
        if !self.takes.get() {
            return false;
        }
        let section = item.borrow().section.clone();
        self.h.hold(&section);
        self.h.actor.borrow_mut().inventory.remove(item);
        true
    }
}

struct DumpTrader {
    h: DumpHeld,
    money: Cell<i32>,
    max_weight: Cell<f32>,
    refuse: Cell<u32>,
    out: Rc<RefCell<Vec<u8>>>,
}

impl TradePartner for DumpTrader {
    fn name(&self) -> String {
        "Sidorovich".to_string()
    }
    fn community(&self) -> String {
        "trader".to_string()
    }
    fn icon(&self) -> String {
        "btn_e".to_string()
    }
    fn items(&self) -> Vec<ItemRef> {
        self.h.all()
    }
    fn money(&self) -> i32 {
        self.money.get()
    }
    fn price(&self, item: &ItemRef, they_buy: bool) -> i32 {
        let cost = item.borrow().cost();
        noolith_data::cpp::f32_to_i32(if they_buy { cost * 0.5 } else { cost * 2.0 })
    }
    fn buys(&self, item: &ItemRef) -> bool {
        let item = item.borrow();
        !item
            .id
            .wrapping_add(item.section.chars().count() as u32)
            .is_multiple_of(self.refuse.get())
    }
    fn weight(&self) -> f32 {
        let mut total = 0.0f32;
        for i in self.h.held.borrow().iter() {
            total += i.borrow().weight();
        }
        total
    }
    fn max_weight(&self) -> f32 {
        self.max_weight.get()
    }
    fn perform(
        &self,
        from_actor: &[ItemRef],
        to_actor: &[ItemRef],
        actor_gets: i32,
        actor_pays: i32,
    ) {
        self.out.borrow_mut().extend_from_slice(
            format!(
                "  deal {} {} {} {}\n",
                from_actor.len(),
                to_actor.len(),
                actor_gets,
                actor_pays
            )
            .as_bytes(),
        );
        for i in from_actor {
            let section = i.borrow().section.clone();
            self.h.hold(&section);
            self.h.actor.borrow_mut().inventory.remove(i);
        }
        for i in to_actor {
            self.h.release(i);
        }
        let delta = actor_gets.wrapping_sub(actor_pays);
        {
            let mut actor = self.h.actor.borrow_mut();
            actor.money = actor.money.wrapping_add(delta);
        }
        if self.money.get() >= 0 {
            self.money.set(self.money.get().wrapping_sub(delta));
        }
    }
}

/// The drag and drop lists that can be seen (their windows are named after
/// their nodes).
fn dump_shown_lists(w: &Wnd, lists: &mut Vec<Wnd>, cells: &mut Vec<Wnd>) {
    if !w.is_shown() {
        return;
    }
    if w.window_name().starts_with("dragdrop") {
        lists.push(w.clone());
    }
    if w.window_name() == "Cell Item" {
        cells.push(w.clone());
    }
    for child in w.children() {
        dump_shown_lists(&child, lists, cells);
    }
}

/// The window over a game's items and a layout, through made-up doings: items
/// added and changed, the three modes, double clicks, right clicks and their
/// menu, drags, the buttons, keys, time.
fn dump_actor_menu_of(
    ctx: &UiRef,
    system: &Rc<Ini>,
    read_config: &dyn Fn(&str) -> Option<String>,
    next: &dyn Fn() -> u32,
    out: &Rc<RefCell<Vec<u8>>>,
    steps: i32,
) {
    let say = |text: &str| out.borrow_mut().extend_from_slice(text.as_bytes());
    let button_names = [
        "exit_button",
        "takeall_button",
        "trade_buy_button",
        "trade_sell_button",
        "take_all_btn",
        "button",
    ];
    let catalogue = Rc::new(ItemCatalogue::new(Some(system.clone())));
    let mut pool: Vec<String> = Vec::new();
    for section in system.sections() {
        if catalogue.get(&section.name).is_some() {
            pool.push(section.name.clone());
        }
    }
    let actor: ActorRef = Rc::new(RefCell::new(Actor::default()));
    actor.borrow_mut().new_game(&catalogue, Some(read_config));
    let next_id = Rc::new(Cell::new(9000u32));
    let held = || DumpHeld {
        actor: actor.clone(),
        catalogue: catalogue.clone(),
        held: RefCell::new(Vec::new()),
        next_id: next_id.clone(),
    };
    let body = Rc::new(DumpBody {
        h: held(),
        takes: Cell::new(true),
        name: "st_ok",
        community: "stalker",
        icon: "chk_e",
        person: true,
    });
    let chest = Rc::new(DumpBody {
        h: held(),
        takes: Cell::new(true),
        name: "",
        community: "",
        icon: "",
        person: false,
    });
    let trader = Rc::new(DumpTrader {
        h: held(),
        money: Cell::new(500),
        max_weight: Cell::new(30.0),
        refuse: Cell::new(3),
        out: out.clone(),
    });
    let start = next();
    let mut i = 0u32;
    while i < 6 + start % 8 && !pool.is_empty() {
        let a = next();
        let section = &pool[a as usize % pool.len()];
        match (a >> 16) % 4 {
            0 => body.h.hold(section),
            1 => trader.h.hold(section),
            2 => chest.h.hold(section),
            _ => {
                actor
                    .borrow_mut()
                    .inventory
                    .add(section, !(a >> 18).is_multiple_of(2));
            }
        }
        i += 1;
    }
    let sounds = out.clone();
    ctx.borrow_mut().play_sound = Some(Box::new(move |sound: &str| {
        sounds
            .borrow_mut()
            .extend_from_slice(format!("  sound {}\n", sound).as_bytes())
    }));
    let holder = Rc::new(DialogHolder::default());
    let menu: Wnd = ActorMenu::new();
    let messages = out.clone();
    *menu.am().show_message.borrow_mut() = Some(Rc::new(move |text: &str, custom_static: &str| {
        messages
            .borrow_mut()
            .extend_from_slice(format!("  message {} {}\n", text, custom_static).as_bytes())
    }));
    let drops = out.clone();
    *menu.am().on_drop.borrow_mut() = Some(Rc::new(move |i: &Item| {
        drops.borrow_mut().extend_from_slice(
            format!("  drop {} {} {}\n", i.section, i.ammo, num(i.condition)).as_bytes(),
        )
    }));
    if !(start >> 10).is_multiple_of(2) {
        let plays = out.clone();
        *menu.am().play_sound.borrow_mut() = Some(Rc::new(move |sound: &str| {
            plays
                .borrow_mut()
                .extend_from_slice(format!("  play {}\n", sound).as_bytes())
        }));
    }
    let ok = menu.init_actor_menu();
    menu.set_menu_actor(Some(actor.clone()));
    let mut tree = String::new();
    dump_tree_of(&*menu, 0, &mut tree);
    say(&format!(
        "init {} pool {} items {}\n{}",
        ok as i32,
        pool.len(),
        actor.borrow().inventory.all().len(),
        tree
    ));
    let same_search = |b: &Rc<DumpBody>| {
        menu.search_partner()
            .is_some_and(|s| std::ptr::addr_eq(Rc::as_ptr(&s), Rc::as_ptr(b)))
    };
    let report = || {
        menu.update();
        ctx.borrow_mut().draw.clear();
        if menu.is_shown() {
            holder.do_render_dialogs();
        } else {
            menu.draw();
        }
        let mut tree = String::new();
        dump_tree_of(&*menu, 0, &mut tree);
        let (count, hash) = {
            let ui = ctx.borrow();
            (ui.draw.quads.len(), hash_quads(&ui.draw.quads))
        };
        let actor = actor.borrow();
        let mut inventory = String::new();
        for i in actor.inventory.all() {
            let i = i.borrow();
            inventory += &format!(
                "{} {} {} {} {} {} {}\n",
                i.id,
                i.section,
                i.place as i32,
                i.slot,
                i.ammo,
                i.portions,
                num(i.condition)
            );
        }
        say(&format!(
            " shown {} open {} quads {} {} tree {:08x} inventory {} {:08x} held {} {} {} {:08x} money {} {} quick {}|{}|{}|{} active {} mode {}{}\n",
            menu.is_shown() as i32,
            holder.open_count(),
            count,
            hash,
            crc32(&to_game_bytes(&tree)),
            actor.inventory.all().len(),
            crc32(&to_game_bytes(&inventory)),
            body.h.held.borrow().len(),
            chest.h.held.borrow().len(),
            trader.h.held.borrow().len(),
            crc32(&to_game_bytes(&format!(
                "{}|{}|{}",
                body.h.text(),
                chest.h.text(),
                trader.h.text()
            ))),
            actor.money,
            trader.money.get(),
            actor.quick_slots[0],
            actor.quick_slots[1],
            actor.quick_slots[2],
            actor.quick_slots[3],
            actor.active_slot,
            if same_search(&body) {
                1
            } else if same_search(&chest) {
                2
            } else {
                0
            },
            menu.trade_partner().is_some() as i32
        ));
    };
    // A point in one of the lists (more often near its start, where the items lie),
    // or anywhere.
    let at = |m: u32| -> UiVec2 {
        let (mut lists, mut cells): (Vec<Wnd>, Vec<Wnd>) = (Vec::new(), Vec::new());
        dump_shown_lists(&menu, &mut lists, &mut cells);
        if lists.is_empty() || m % 8 == 7 {
            return UiVec2::new(((m >> 5) % 1024) as f32, ((m >> 15) % 512) as f32);
        }
        if m % 8 < 4 && !cells.is_empty() {
            // On an item.
            let c = cells[(m >> 3) as usize % cells.len()].get_absolute_rect();
            return UiVec2::new(
                c.x1 + 1.0 + ((m >> 14) % 8) as f32,
                c.y1 + 1.0 + ((m >> 17) % 8) as f32,
            );
        }
        let r = lists[(m >> 3) as usize % lists.len()].get_absolute_rect();
        let mut fx = ((m >> 5) % 64) as f32 / 64.0;
        let mut fy = ((m >> 11) % 64) as f32 / 64.0;
        if !(m >> 17).is_multiple_of(4) {
            fx *= 0.25;
            fy *= 0.125;
        }
        let dx = fx * (r.x2 - r.x1);
        let dy = fy * (r.y2 - r.y1);
        UiVec2::new(r.x1 + dx, r.y1 + dy)
    };
    let mouse = |p: UiVec2, action: i32| {
        ctx.borrow_mut().cursor = p;
        let handled = menu.on_mouse_action(p.x, p.y, action);
        say(if handled { "1" } else { "0" });
    };
    let toggle = || {
        if menu.is_shown() {
            menu.hide_dialog();
        } else {
            holder.start_dialog(&menu, true);
        }
    };
    report();
    let mut step = 0;
    while step < steps && ok {
        let n = next();
        let m = next();
        let k = next();
        let what = n % 16;
        let all = actor.borrow().inventory.all();
        say(&format!("step {} {} ", step, what));
        // Mostly open, as a closed window does little.
        if !menu.is_shown() && !(n >> 8).is_multiple_of(4) {
            holder.start_dialog(&menu, true);
        }
        if what == 0 {
            if !pool.is_empty() && all.len() < 40 {
                let added = actor
                    .borrow_mut()
                    .inventory
                    .add(&pool[m as usize % pool.len()], k & 1 != 0);
                say(&format!("add {}", added.map_or(0, |a| a.borrow().id)));
                menu.update_contents();
            }
        } else if what == 1 {
            if !menu.is_shown() {
                holder.start_dialog(&menu, true);
            } else if m.is_multiple_of(3) {
                menu.hide_dialog();
            }
        } else if what == 2 {
            match m % 5 {
                0 => {
                    menu.set_search(None);
                    menu.set_trade(None);
                }
                1 => menu.set_search(Some(body.clone())),
                2 => menu.set_search(Some(chest.clone())),
                _ => menu.set_trade(Some(trader.clone())),
            }
        } else if what == 3 {
            let p = at(m);
            ctx.borrow_mut().cursor = p;
            menu.update();
            mouse(p, ui_msg::WINDOW_MOUSE_MOVE);
            mouse(p, ui_msg::WINDOW_LBUTTON_DOWN);
            mouse(p, ui_msg::WINDOW_LBUTTON_UP);
            mouse(p, ui_msg::WINDOW_LBUTTON_DB_CLICK);
            mouse(p, ui_msg::WINDOW_LBUTTON_UP);
        } else if what == 4 {
            let p = at(m);
            ctx.borrow_mut().cursor = p;
            menu.update();
            mouse(p, ui_msg::WINDOW_MOUSE_MOVE);
            mouse(p, ui_msg::WINDOW_RBUTTON_DOWN);
        } else if what == 5 {
            let mut p = at(m);
            if let Some(props) = menu.find_child("property_box").filter(|p| p.is_shown()) {
                let r = props.get_absolute_rect();
                let dx = (k % 100) as f32 / 100.0 * (r.x2 - r.x1);
                let dy = ((k >> 7) % 100) as f32 / 100.0 * (r.y2 - r.y1);
                p = UiVec2::new(r.x1 + dx, r.y1 + dy);
            }
            mouse(p, ui_msg::WINDOW_MOUSE_MOVE);
            mouse(p, ui_msg::WINDOW_LBUTTON_DOWN);
            mouse(p, ui_msg::WINDOW_LBUTTON_UP);
        } else if what == 6 {
            let a = at(m);
            let b = at(k);
            ctx.borrow_mut().cursor = a;
            menu.update();
            mouse(a, ui_msg::WINDOW_MOUSE_MOVE);
            ctx.borrow_mut().mouse_down[0] = true;
            mouse(a, ui_msg::WINDOW_LBUTTON_DOWN);
            mouse(
                UiVec2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5),
                ui_msg::WINDOW_MOUSE_MOVE,
            );
            menu.update();
            mouse(b, ui_msg::WINDOW_MOUSE_MOVE);
            ctx.borrow_mut().mouse_down[0] = false;
            if (n >> 4).is_multiple_of(8) {
                toggle();
            }
            mouse(b, ui_msg::WINDOW_LBUTTON_UP);
        } else if what == 7 {
            let mut actor = actor.borrow_mut();
            let c = &mut actor.condition;
            c.health = (m % 101) as f32 / 100.0;
            c.power = ((m >> 7) % 101) as f32 / 100.0;
            c.bleeding = if k.is_multiple_of(5) {
                0.0
            } else {
                ((k >> 3) % 100) as f32 / 100.0
            };
            c.radiation = if (k >> 10).is_multiple_of(4) {
                0.0
            } else {
                ((k >> 12) % 100) as f32 / 100.0
            };
            actor.money = ((m >> 14) % 1000) as i32;
            actor.name = if (n >> 4).is_multiple_of(2) {
                "st_ok"
            } else {
                "Strelok"
            }
            .to_string();
            actor.icon = match (n >> 5) % 3 {
                0 => "",
                1 => "chk_e",
                _ => "btn_e",
            }
            .to_string();
        } else if what == 8 {
            mouse(at(m), ui_msg::WINDOW_MOUSE_MOVE);
            menu.update();
            ctx.borrow_mut().time_ms += 100 + k % 1200;
        } else if what == 9 {
            ctx.borrow_mut().time_ms += k % 2000;
        } else if what == 10 {
            let diks = [0x01, 0x17, 0x1C, 0x1C, 0x39, 0x1C, 0x39, 0x17];
            menu.am()
                .inventory_key
                .set(if (m >> 4).is_multiple_of(2) { 0x17 } else { 0 });
            let handled = menu.on_keyboard_action(
                diks[(m % 8) as usize],
                if (m >> 6).is_multiple_of(4) {
                    ui_msg::WINDOW_KEY_RELEASED
                } else {
                    ui_msg::WINDOW_KEY_PRESSED
                },
            );
            say(&format!("key {}", handled as i32));
        } else if what == 11 {
            if let Some(button) = menu.find_child(button_names[(m % 6) as usize]) {
                let r = button.get_absolute_rect();
                let p = UiVec2::new((r.x1 + r.x2) * 0.5, (r.y1 + r.y2) * 0.5);
                ctx.borrow_mut().cursor = p;
                menu.update();
                mouse(p, ui_msg::WINDOW_MOUSE_MOVE);
                mouse(p, ui_msg::WINDOW_LBUTTON_DOWN);
                mouse(p, ui_msg::WINDOW_LBUTTON_UP);
            }
        } else if what == 12 {
            if !all.is_empty() {
                {
                    let mut item = all[m as usize % all.len()].borrow_mut();
                    item.condition = (k % 101) as f32 / 100.0;
                    let portions = item.info.as_ref().map_or(0, |info| info.portions);
                    if (k >> 7).is_multiple_of(3) && portions > 1 {
                        item.portions = 1 + ((k >> 9) % portions as u32) as i32;
                    }
                }
                menu.update_contents();
            }
        } else if what == 13 {
            trader.money.set(if m.is_multiple_of(3) {
                -1
            } else {
                ((m >> 2) % 3000) as i32
            });
            trader.max_weight.set((k % 60) as f32);
            body.takes.set(!(k >> 6).is_multiple_of(4));
            chest.takes.set((k >> 6) % 8 != 1);
            trader.refuse.set(2 + (k >> 8) % 4);
            if (k >> 10).is_multiple_of(2) && !pool.is_empty() {
                let h = match (k >> 11) % 3 {
                    0 => &body.h,
                    1 => &chest.h,
                    _ => &trader.h,
                };
                if h.held.borrow().len() < 12 {
                    h.hold(&pool[(m >> 5) as usize % pool.len()]);
                }
            }
            menu.update_contents();
        } else if what == 14 {
            let quick = if k.is_multiple_of(5) || pool.is_empty() {
                String::new()
            } else if !all.is_empty() && !k.is_multiple_of(2) {
                all[(k >> 3) as usize % all.len()].borrow().section.clone()
            } else {
                pool[(k >> 3) as usize % pool.len()].clone()
            };
            actor.borrow_mut().quick_slots[(m % 4) as usize] = quick;
            menu.update_contents();
        } else {
            let p = UiVec2::new((m % 1024) as f32, ((m >> 10) % 768) as f32);
            mouse(p, ui_msg::WINDOW_MOUSE_MOVE);
            mouse(p, ui_msg::WINDOW_LBUTTON_DOWN);
            mouse(p, ui_msg::WINDOW_LBUTTON_UP);
        }
        say("\n");
        report();
        step += 1;
    }
    for w in ctx.borrow().warnings() {
        say(&format!("warning {}\n", w));
    }
    window_destroy(&*menu);
    ctx.borrow_mut().play_sound = None;
}

fn dump_actor_menus(folder: &str) -> Vec<u8> {
    let configs = config_folder_of(folder);
    let system = Rc::new(Ini::load_file(&format!("{configs}/system.ltx")));
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    seed_game_random(12345);
    let read_config = |path: &str| {
        std::fs::read(format!("{configs}/{path}"))
            .ok()
            .map(|bytes| from_game_bytes(&bytes))
    };
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_game_files(folder), 1024.0, 768.0);
    let out = Rc::new(RefCell::new(Vec::new()));
    dump_actor_menu_of(&ctx, &system, &read_config, &next, &out, 300);

    out.borrow().clone()
}

fn dump_actor_menu_seed(seed_text: &str) -> Vec<u8> {
    let seed = seed_text.parse::<u32>().unwrap_or(0);
    let state = Cell::new(seed);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let mut more: BTreeMap<String, String> = BTreeMap::new();
    let ab0 = next();
    let ab1 = next();
    let ab2 = next();
    let ab3 = next();
    let ab4 = next();
    let ab5 = next();
    let ab6 = next();
    let ab7 = next();
    let ab8 = next();
    let ab9 = next();
    let ab10 = next();
    let ab11 = next();
    let ab12 = next();
    let ab13 = next();
    let ab14 = next();
    let ab15 = next();
    let ab16 = next();
    let mut xml_menu = String::from("<w>");
    if ab0 % 4 != 0 {
        xml_menu += "<main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/>";
    }
    if (ab0 >> 2) % 4 != 0 {
        xml_menu += "<left_background x=\"0\" y=\"0\" width=\"340\" height=\"768\"><texture>box</texture></left_background>";
    }
    if (ab0 >> 4) % 4 != 0 {
        xml_menu += "<actor_ch_info x=\"700\" y=\"10\" width=\"300\" height=\"90\">";
        if (ab0 >> 6) % 4 != 0 {
            xml_menu += "<name_static x=\"10\" y=\"18\" width=\"140\" height=\"16\"><text font=\"letterica16\"/></name_static>";
        }
        if (ab0 >> 8) % 4 != 0 {
            xml_menu += "<community_static x=\"10\" y=\"36\" width=\"140\" height=\"14\"><text font=\"letterica16\"/></community_static>";
        }
        if (ab0 >> 10) % 4 != 0 {
            xml_menu += "<icon x=\"197\" y=\"1\" width=\"100\" height=\"87\"></icon>";
        }
        xml_menu += "</actor_ch_info>";
    }
    if (ab0 >> 12) % 4 != 0 {
        xml_menu += "<actor_money_static x=\"860\" y=\"95\" width=\"130\" height=\"20\"><text font=\"letterica16\"/></actor_money_static>";
    }
    if (ab0 >> 14) % 4 != 0 {
        xml_menu += "<partner_ch_info x=\"11\" y=\"10\" width=\"300\" height=\"90\">";
        if (ab0 >> 16) % 4 != 0 {
            xml_menu += "<name_static x=\"10\" y=\"18\" width=\"140\" height=\"16\"><text font=\"letterica16\"/></name_static>";
        }
        if (ab0 >> 18) % 4 != 0 {
            xml_menu += "<community_static x=\"10\" y=\"36\" width=\"140\" height=\"14\"><text font=\"letterica16\"/></community_static>";
        }
        if ab1 % 4 != 0 {
            xml_menu += "<icon x=\"197\" y=\"1\" width=\"100\" height=\"87\"><deadbody r=\"255\" g=\"160\" b=\"160\" a=\"205\"/></icon>";
        }
        xml_menu += "</partner_ch_info>";
    }
    if (ab1 >> 2) % 4 != 0 {
        xml_menu += "<inv_slot2_highlight x=\"358\" y=\"118\" width=\"90\" height=\"50\"><texture>btn_h</texture></inv_slot2_highlight>";
    }
    if (ab1 >> 4) % 4 != 0 {
        xml_menu += "<inv_slot3_highlight x=\"458\" y=\"118\" width=\"210\" height=\"90\"><texture>btn_h</texture></inv_slot3_highlight>";
    }
    if (ab1 >> 6) % 4 != 0 {
        xml_menu += "<outfit_slot_highlight x=\"358\" y=\"218\" width=\"90\" height=\"130\"><texture>btn_h</texture></outfit_slot_highlight>";
    }
    if (ab1 >> 8) % 4 != 0 {
        xml_menu += "<helmet_slot_highlight x=\"458\" y=\"218\" width=\"90\" height=\"90\"><texture>btn_h</texture></helmet_slot_highlight>";
    }
    if (ab1 >> 10) % 4 != 0 {
        xml_menu += "<detector_slot_highlight x=\"558\" y=\"218\" width=\"90\" height=\"50\"><texture>btn_h</texture></detector_slot_highlight>";
    }
    if (ab1 >> 12) % 4 != 0 {
        xml_menu += "<quick_slot_highlight x=\"358\" y=\"418\" width=\"44\" height=\"44\" dx=\"46\"><texture>chk_t</texture></quick_slot_highlight>";
    }
    if (ab1 >> 14) % 4 != 0 {
        xml_menu += "<artefact_slot_highlight x=\"358\" y=\"358\" width=\"44\" height=\"44\" dx=\"41\"><texture>chk_t</texture></artefact_slot_highlight>";
    }
    if (ab1 >> 16) % 4 != 0 {
        xml_menu += "<quick_slot1_text x=\"360\" y=\"465\" width=\"40\" height=\"14\"><text font=\"letterica16\"/></quick_slot1_text>";
    }
    if (ab1 >> 18) % 4 != 0 {
        xml_menu += "<quick_slot2_text x=\"406\" y=\"465\" width=\"40\" height=\"14\"><text font=\"letterica16\"/></quick_slot2_text>";
    }
    if ab2 % 4 != 0 {
        xml_menu += "<quick_slot3_text x=\"452\" y=\"465\" width=\"40\" height=\"14\"><text font=\"letterica16\"/></quick_slot3_text>";
    }
    if (ab2 >> 2) % 4 != 0 {
        xml_menu += "<quick_slot4_text x=\"498\" y=\"465\" width=\"40\" height=\"14\"><text font=\"letterica16\"/></quick_slot4_text>";
    }
    if (ab2 >> 4) % 4 != 0 {
        xml_menu += "<progess_bar_weapon1 x=\"360\" y=\"170\" width=\"80\" height=\"5\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></progess_bar_weapon1>";
    }
    if (ab2 >> 6) % 4 != 0 {
        xml_menu += "<progess_bar_weapon2 x=\"460\" y=\"205\" width=\"80\" height=\"5\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></progess_bar_weapon2>";
    }
    if (ab2 >> 8) % 4 != 0 {
        xml_menu += "<progess_bar_outfit x=\"360\" y=\"345\" width=\"80\" height=\"5\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></progess_bar_outfit>";
    }
    if (ab2 >> 10) % 4 != 0 {
        xml_menu += "<progess_bar_helmet x=\"460\" y=\"305\" width=\"80\" height=\"5\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></progess_bar_helmet>";
    }
    if (ab2 >> 12) % 4 != 0 {
        xml_menu += "<actor_weight_caption x=\"700\" y=\"738\" width=\"60\" height=\"14\"><text font=\"letterica16\"/></actor_weight_caption>";
    }
    if (ab2 >> 14) % 4 != 0 {
        xml_menu += "<actor_weight x=\"770\" y=\"738\" width=\"60\" height=\"14\"><text font=\"letterica16\"/></actor_weight>";
    }
    if (ab2 >> 16) % 4 != 0 {
        xml_menu += "<actor_weight_max x=\"840\" y=\"738\" width=\"100\" height=\"14\"><text font=\"letterica16\"/></actor_weight_max>";
    }
    if (ab2 >> 18) % 4 != 0 {
        xml_menu += "<belt_list_over x=\"360\" y=\"360\" width=\"41\" height=\"41\" dx=\"41\"><texture>chk_e</texture></belt_list_over>";
    }
    if ab3 % 4 != 0 {
        xml_menu += "<helmet_over x=\"460\" y=\"220\" width=\"82\" height=\"82\"><texture>box</texture></helmet_over>";
    }
    if (ab3 >> 2) % 4 != 0 {
        xml_menu += "<dragdrop_pistol x=\"360\" y=\"120\" width=\"86\" height=\"45\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"1\" condition_progress_bar=\"1\"/>";
    }
    if (ab3 >> 4) % 4 != 0 {
        xml_menu += "<dragdrop_automatic x=\"460\" y=\"120\" width=\"209\" height=\"86\" cell_width=\"41\" cell_height=\"41\" cols_num=\"5\" rows_num=\"2\"/>";
    }
    if (ab3 >> 6) % 4 != 0 {
        xml_menu += "<dragdrop_outfit x=\"360\" y=\"220\" width=\"86\" height=\"127\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"3\"/>";
    }
    if (ab3 >> 8) % 4 != 0 {
        xml_menu += "<dragdrop_helmet x=\"460\" y=\"220\" width=\"86\" height=\"86\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"2\"/>";
    }
    if (ab3 >> 10) % 4 != 0 {
        xml_menu += "<dragdrop_detector x=\"560\" y=\"220\" width=\"86\" height=\"45\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"1\"/>";
    }
    if (ab3 >> 12) % 4 != 0 {
        xml_menu += "<dragdrop_belt x=\"360\" y=\"360\" width=\"209\" height=\"45\" cell_width=\"41\" cell_height=\"41\" cols_num=\"5\" rows_num=\"1\"/>";
    }
    if (ab3 >> 14) % 4 != 0 {
        xml_menu += "<dragdrop_bag x=\"702\" y=\"119\" width=\"291\" height=\"578\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"14\" unlimited=\"1\" group_similar=\"1\"/>";
    }
    if (ab3 >> 16) % 4 != 0 {
        xml_menu += "<dragdrop_trash x=\"0\" y=\"0\" width=\"340\" height=\"768\" cell_width=\"340\" cell_height=\"768\" rows_num=\"1\" cols_num=\"1\"/>";
    }
    if (ab3 >> 18) % 4 != 0 {
        xml_menu += "<dragdrop_quick_slots x=\"360\" y=\"420\" width=\"168\" height=\"45\" cell_width=\"41\" cell_height=\"41\" cols_num=\"4\" rows_num=\"1\" cell_sp_x=\"5\"/>";
    }
    if ab4 % 4 != 0 {
        xml_menu += "<dragdrop_deadbody_bag x=\"20\" y=\"119\" width=\"291\" height=\"578\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"14\" unlimited=\"1\" group_similar=\"1\"/>";
    }
    if (ab4 >> 2) % 4 != 0 {
        xml_menu += "<dragdrop_actor_trade x=\"703\" y=\"114\" width=\"291\" height=\"168\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"4\" unlimited=\"1\" group_similar=\"1\"/>";
    }
    if (ab4 >> 4) % 4 != 0 {
        xml_menu += "<dragdrop_actor_trade_bag x=\"703\" y=\"340\" width=\"291\" height=\"373\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"9\" unlimited=\"1\" group_similar=\"1\" condition_progress_bar=\"1\"/>";
    }
    if (ab4 >> 6) % 4 != 0 {
        xml_menu += "<dragdrop_partner_trade x=\"21\" y=\"114\" width=\"291\" height=\"168\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"4\" unlimited=\"1\" group_similar=\"1\"/>";
    }
    if (ab4 >> 8) % 4 != 0 {
        xml_menu += "<dragdrop_partner_bag x=\"21\" y=\"340\" width=\"291\" height=\"373\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"9\" unlimited=\"1\" group_similar=\"1\"/>";
    }
    if (ab4 >> 10) % 4 != 0 {
        xml_menu += "<exit_button x=\"353\" y=\"736\" width=\"320\" height=\"24\"><texture>btn</texture></exit_button>";
    }
    if (ab4 >> 12) % 4 != 0 {
        xml_menu += "<partner_weight_caption x=\"200\" y=\"738\" width=\"90\" height=\"14\"><text font=\"letterica16\"/></partner_weight_caption>";
    }
    if (ab4 >> 14) % 4 != 0 {
        xml_menu += "<partner_weight x=\"300\" y=\"738\" width=\"45\" height=\"14\"><text font=\"letterica16\"/></partner_weight>";
    }
    if (ab4 >> 16) % 4 != 0 {
        xml_menu += "<takeall_button x=\"16\" y=\"695\" width=\"312\" height=\"24\"><texture>btn</texture></takeall_button>";
    }
    if (ab4 >> 18) % 4 != 0 {
        xml_menu += "<partner_money_static x=\"66\" y=\"95\" width=\"130\" height=\"20\"><text font=\"letterica16\"/></partner_money_static>";
    }
    if ab5 % 4 != 0 {
        xml_menu += "<left_delimiter x=\"0\" y=\"226\" width=\"341\" height=\"60\">";
        if (ab5 >> 2) % 4 != 0 {
            xml_menu += "<trade_caption x=\"10\" y=\"5\" width=\"100\" height=\"16\"><text font=\"letterica16\"/></trade_caption>";
        }
        if (ab5 >> 4) % 4 != 0 {
            xml_menu += "<trade_price x=\"207\" y=\"30\" width=\"60\" height=\"16\"><text font=\"letterica16\"/></trade_price>";
        }
        if (ab5 >> 6) % 4 != 0 {
            xml_menu += "<trade_weight_max x=\"270\" y=\"30\" width=\"60\" height=\"16\"><text font=\"letterica16\"/></trade_weight_max>";
        }
        xml_menu += "</left_delimiter>";
    }
    if (ab5 >> 8) % 4 != 0 {
        xml_menu += "<right_delimiter x=\"683\" y=\"226\" width=\"341\" height=\"60\">";
        if (ab5 >> 10) % 4 != 0 {
            xml_menu += "<trade_caption x=\"10\" y=\"5\" width=\"100\" height=\"16\"><text font=\"letterica16\"/></trade_caption>";
        }
        if (ab5 >> 12) % 4 != 0 {
            xml_menu += "<trade_price x=\"207\" y=\"30\" width=\"60\" height=\"16\"><text font=\"letterica16\"/></trade_price>";
        }
        if (ab5 >> 14) % 4 != 0 {
            xml_menu += "<trade_weight_max x=\"270\" y=\"30\" width=\"60\" height=\"16\"><text font=\"letterica16\"/></trade_weight_max>";
        }
        xml_menu += "</right_delimiter>";
    }
    if (ab5 >> 16) % 4 != 0 {
        xml_menu += "<trade_buy_button x=\"14\" y=\"295\" width=\"134\" height=\"26\"><texture>btn</texture></trade_buy_button>";
    }
    if (ab5 >> 18) % 4 != 0 {
        xml_menu += "<trade_sell_button x=\"697\" y=\"295\" width=\"134\" height=\"26\"><texture>btn</texture></trade_sell_button>";
    }
    if ab6 % 4 != 0 {
        xml_menu += "<actor_state_info x=\"360\" y=\"490\" width=\"320\" height=\"240\">";
        if (ab6 >> 2) % 4 != 0 {
            xml_menu += "<health_state x=\"0\" y=\"0\" width=\"300\" height=\"20\">";
            if (ab6 >> 4) % 4 != 0 {
                xml_menu += "<state_progress x=\"10\" y=\"5\" width=\"200\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress>";
            }
            xml_menu += "</health_state>";
        }
        if (ab6 >> 6) % 4 != 0 {
            xml_menu += "<bleeding_state x=\"0\" y=\"25\" width=\"100\" height=\"30\">";
            if (ab6 >> 8) % 4 != 0 {
                xml_menu += "<icon x=\"0\" y=\"0\" width=\"28\" height=\"28\"><texture>chk_e</texture></icon>";
            }
            if (ab6 >> 10) % 4 != 0 {
                xml_menu += "<icon2 x=\"30\" y=\"0\" width=\"28\" height=\"28\"><texture>chk_e</texture></icon2>";
            }
            if (ab6 >> 12) % 4 != 0 {
                xml_menu += "<icon3 x=\"60\" y=\"0\" width=\"28\" height=\"28\"><texture>chk_e</texture></icon3>";
            }
            xml_menu += "</bleeding_state>";
        }
        if (ab6 >> 14) % 4 != 0 {
            xml_menu += "<radiation_state x=\"110\" y=\"25\" width=\"100\" height=\"30\">";
            if (ab6 >> 16) % 4 != 0 {
                xml_menu += "<icon x=\"0\" y=\"0\" width=\"28\" height=\"28\"><texture>chk_t</texture></icon>";
            }
            if (ab6 >> 18) % 4 != 0 {
                xml_menu += "<icon2 x=\"30\" y=\"0\" width=\"28\" height=\"28\"><texture>chk_t</texture></icon2>";
            }
            if ab7 % 4 != 0 {
                xml_menu += "<icon3 x=\"60\" y=\"0\" width=\"28\" height=\"28\"><texture>chk_t</texture></icon3>";
            }
            xml_menu += "</radiation_state>";
        }
        if (ab7 >> 2) % 4 != 0 {
            xml_menu += "<radia_sensor x=\"0\" y=\"60\" width=\"140\" height=\"36\"><icon x=\"0\" y=\"0\" width=\"30\" height=\"30\"><text font=\"letterica16\"/></icon><state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress></radia_sensor>";
        }
        if (ab7 >> 4) % 4 != 0 {
            xml_menu += "<acid_sensor x=\"150\" y=\"60\" width=\"140\" height=\"36\"><icon x=\"0\" y=\"0\" width=\"30\" height=\"30\" magnitude=\"80\"><text font=\"letterica16\"/></icon><state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress></acid_sensor>";
        }
        if (ab7 >> 6) % 4 != 0 {
            xml_menu += "<shock_sensor x=\"0\" y=\"100\" width=\"140\" height=\"36\"><icon x=\"0\" y=\"0\" width=\"30\" height=\"30\" magnitude=\"110\"><text font=\"letterica16\"/></icon><state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress></shock_sensor>";
        }
        if (ab7 >> 8) % 4 != 0 {
            xml_menu += "<fire_sensor x=\"150\" y=\"100\" width=\"140\" height=\"36\"><icon x=\"0\" y=\"0\" width=\"30\" height=\"30\"><text font=\"letterica16\"/></icon><state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress></fire_sensor>";
        }
        if (ab7 >> 10) % 4 != 0 {
            xml_menu += "<psi_sensor x=\"0\" y=\"140\" width=\"140\" height=\"36\"><icon x=\"0\" y=\"0\" width=\"30\" height=\"30\" magnitude=\"170\"><text font=\"letterica16\"/></icon><state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress></psi_sensor>";
        }
        if (ab7 >> 12) % 4 != 0 {
            xml_menu += "<wound_sensor x=\"150\" y=\"140\" width=\"140\" height=\"36\"><icon x=\"0\" y=\"0\" width=\"30\" height=\"30\" magnitude=\"200\"><text font=\"letterica16\"/></icon><state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress></wound_sensor>";
        }
        if (ab7 >> 14) % 4 != 0 {
            xml_menu += "<fire_wound_sensor x=\"0\" y=\"180\" width=\"140\" height=\"36\">";
            if (ab7 >> 16) % 4 != 0 {
                xml_menu += "<icon x=\"0\" y=\"0\" width=\"30\" height=\"30\" magnitude=\"10\"><text font=\"letterica16\"/></icon>";
            }
            if (ab7 >> 18) % 4 != 0 {
                xml_menu += "<state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress>";
            }
            xml_menu += "</fire_wound_sensor>";
        }
        if ab8 % 4 != 0 {
            xml_menu += "<power_sensor x=\"150\" y=\"180\" width=\"140\" height=\"36\">";
            if (ab8 >> 2) % 4 != 0 {
                xml_menu += "<icon x=\"0\" y=\"0\" width=\"30\" height=\"30\" magnitude=\"10\"><text font=\"letterica16\"/></icon>";
            }
            if (ab8 >> 4) % 4 != 0 {
                xml_menu += "<state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress>";
            }
            xml_menu += "</power_sensor>";
        }
        xml_menu += "</actor_state_info>";
    }
    if (ab8 >> 6) % 4 != 0 {
        xml_menu += "<action_sounds>";
        if (ab8 >> 8) % 4 != 0 {
            xml_menu += "<snd_open>interface\\open</snd_open>";
        }
        if (ab8 >> 10) % 4 != 0 {
            xml_menu += "<snd_close>interface\\close</snd_close>";
        }
        if (ab8 >> 12) % 4 != 0 {
            xml_menu += "<snd_item_to_slot>interface\\item_to_slot</snd_item_to_slot>";
        }
        if (ab8 >> 14) % 4 != 0 {
            xml_menu += "<snd_item_to_belt>interface\\item_to_belt</snd_item_to_belt>";
        }
        if (ab8 >> 16) % 4 != 0 {
            xml_menu += "<snd_item_to_ruck>interface\\item_to_ruck</snd_item_to_ruck>";
        }
        if (ab8 >> 18) % 4 != 0 {
            xml_menu += "<snd_properties>interface\\properties</snd_properties>";
        }
        if ab9 % 4 != 0 {
            xml_menu += "<snd_drop_item>interface\\drop_item</snd_drop_item>";
        }
        if (ab9 >> 2) % 4 != 0 {
            xml_menu += "<snd_attach_addon>interface\\attach_addon</snd_attach_addon>";
        }
        if (ab9 >> 4) % 4 != 0 {
            xml_menu += "<snd_detach_addon>interface\\detach_addon</snd_detach_addon>";
        }
        if (ab9 >> 6) % 4 != 0 {
            xml_menu += "<snd_item_use>interface\\item_use</snd_item_use>";
        }
        xml_menu += "</action_sounds>";
    }
    if (ab9 >> 8) % 4 != 0 {
        xml_menu += "<properties_box>";
        if (ab9 >> 10) % 4 != 0 {
            xml_menu += "<texture>frm</texture>";
        }
        if (ab9 >> 12) % 4 != 0 {
            xml_menu +=
                "<list item_height=\"20\" left_ident=\"12\" right_ident=\"6\" bottom_indent=\"4\">";
            if (ab9 >> 14) % 4 != 0 {
                xml_menu += "<font font=\"graffiti22\" r=\"200\" g=\"100\" b=\"50\"/>";
            }
            if (ab9 >> 16) % 4 != 0 {
                xml_menu += "<font_s font=\"letterica16\" r=\"250\" g=\"250\" b=\"0\"/>";
            }
            xml_menu += "</list>";
        }
        xml_menu += "</properties_box>";
    }
    xml_menu += "</w>";
    let mut xml_item = String::from("<w>");
    if (ab9 >> 18) % 4 != 0 {
        xml_item += "<main_frame x=\"0\" y=\"0\" width=\"300\" height=\"120\" delay=\"300\"/>";
    }
    if ab10 % 4 != 0 {
        xml_item += "<background_frame x=\"0\" y=\"0\" width=\"300\" height=\"120\"><texture>frm</texture></background_frame>";
    }
    if (ab10 >> 2) % 4 != 0 {
        xml_item += "<static_name x=\"10\" y=\"10\" width=\"280\" height=\"18\"><text font=\"graffiti22\"/></static_name>";
    }
    if (ab10 >> 4) % 4 != 0 {
        xml_item += "<static_weight x=\"10\" y=\"30\" width=\"100\" height=\"16\"><text font=\"letterica16\"/></static_weight>";
    }
    if (ab10 >> 6) % 4 != 0 {
        xml_item += "<static_cost x=\"150\" y=\"30\" width=\"100\" height=\"16\"><text font=\"letterica16\"/></static_cost>";
    }
    if (ab10 >> 8) % 4 != 0 {
        xml_item += "<description_line x=\"10\" y=\"50\" width=\"280\" height=\"3\"><texture>slider</texture></description_line>";
    }
    if (ab10 >> 10) % 4 != 0 {
        xml_item += "<descr_list x=\"12\" y=\"60\" width=\"270\" height=\"60\">";
        if (ab10 >> 12) % 4 != 0 {
            xml_item += "<font font=\"letterica16\" r=\"180\" g=\"180\" b=\"180\"/>";
        }
        xml_item += "</descr_list>";
    }
    xml_item += "</w>";
    let mut xml_inv = String::from("<w>");
    if (ab10 >> 14) % 4 != 0 {
        xml_inv += "<belt_slots x=\"300\" y=\"600\" width=\"300\" height=\"60\"><texture>box</texture></belt_slots>";
    }
    if (ab10 >> 16) % 4 != 0 {
        xml_inv +=
            "<back x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><texture>box</texture></back>";
    }
    if (ab10 >> 18) % 4 != 0 {
        xml_inv += "<bottom_static x=\"0\" y=\"700\" width=\"1024\" height=\"68\"></bottom_static>";
    }
    if ab11 % 4 != 0 {
        xml_inv += "<bag_static x=\"640\" y=\"100\" width=\"360\" height=\"560\"><texture>frm</texture></bag_static>";
    }
    if (ab11 >> 2) % 4 != 0 {
        xml_inv += "<money_static x=\"700\" y=\"70\" width=\"150\" height=\"20\"><text font=\"letterica16\"/></money_static>";
    }
    if (ab11 >> 4) % 4 != 0 {
        xml_inv += "<descr_static x=\"20\" y=\"400\" width=\"300\" height=\"300\"></descr_static>";
    }
    if (ab11 >> 6) % 4 != 0 {
        xml_inv += "<progress_background x=\"20\" y=\"20\" width=\"300\" height=\"80\">";
        if (ab11 >> 8) % 4 != 0 {
            xml_inv += "<progress_bar_health x=\"10\" y=\"10\" width=\"200\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></progress_bar_health>";
        }
        if (ab11 >> 10) % 4 != 0 {
            xml_inv += "<progress_bar_psy x=\"10\" y=\"30\" width=\"200\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></progress_bar_psy>";
        }
        if (ab11 >> 12) % 4 != 0 {
            xml_inv += "<progress_bar_radiation x=\"10\" y=\"50\" width=\"200\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></progress_bar_radiation>";
        }
        xml_inv += "</progress_background>";
    }
    if (ab11 >> 14) % 4 != 0 {
        xml_inv += "<dragdrop_bag x=\"20\" y=\"20\" width=\"291\" height=\"496\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"12\" unlimited=\"1\" group_similar=\"1\"/>";
    }
    if (ab11 >> 16) % 4 != 0 {
        xml_inv += "<dragdrop_belt x=\"300\" y=\"605\" width=\"209\" height=\"45\" cell_width=\"41\" cell_height=\"41\" cols_num=\"5\" rows_num=\"1\"/>";
    }
    if (ab11 >> 18) % 4 != 0 {
        xml_inv += "<dragdrop_outfit x=\"360\" y=\"220\" width=\"86\" height=\"127\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"3\"/>";
    }
    if ab12 % 4 != 0 {
        xml_inv += "<dragdrop_pistol x=\"360\" y=\"120\" width=\"86\" height=\"45\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"1\"/>";
    }
    if (ab12 >> 2) % 4 != 0 {
        xml_inv += "<dragdrop_automatic x=\"360\" y=\"400\" width=\"209\" height=\"86\" cell_width=\"41\" cell_height=\"41\" cols_num=\"5\" rows_num=\"2\"/>";
    }
    if (ab12 >> 4) % 4 != 0 {
        xml_inv += "<exit_button x=\"900\" y=\"720\" width=\"100\" height=\"24\"><texture>btn</texture></exit_button>";
    }
    if (ab12 >> 6) % 4 != 0 {
        xml_inv += "<action_sounds>";
        if (ab12 >> 8) % 4 != 0 {
            xml_inv += "<snd_open>interface\\soc_open</snd_open>";
        }
        if (ab12 >> 10) % 4 != 0 {
            xml_inv += "<snd_close>interface\\soc_close</snd_close>";
        }
        if (ab12 >> 12) % 4 != 0 {
            xml_inv += "<snd_item_to_slot>interface\\soc_item_to_slot</snd_item_to_slot>";
        }
        if (ab12 >> 14) % 4 != 0 {
            xml_inv += "<snd_item_to_ruck>interface\\soc_item_to_ruck</snd_item_to_ruck>";
        }
        if (ab12 >> 16) % 4 != 0 {
            xml_inv += "<snd_drop_item>interface\\soc_drop_item</snd_drop_item>";
        }
        if (ab12 >> 18) % 4 != 0 {
            xml_inv += "<snd_item_use>interface\\soc_item_use</snd_item_use>";
        }
        xml_inv += "</action_sounds>";
    }
    if ab13 % 4 != 0 {
        xml_inv += "<properties_box><texture>frm</texture></properties_box>";
    }
    xml_inv += "</w>";
    let mut xml_car = String::from("<w>");
    if (ab13 >> 2) % 4 != 0 {
        xml_car += "<top_background x=\"0\" y=\"0\" width=\"1024\" height=\"120\"><texture>box</texture></top_background>";
    }
    if (ab13 >> 4) % 4 != 0 {
        xml_car += "<bottom_background x=\"0\" y=\"120\" width=\"1024\" height=\"648\"></bottom_background>";
    }
    if (ab13 >> 6) % 4 != 0 {
        xml_car += "<static_icon x=\"20\" y=\"20\" width=\"300\" height=\"90\"></static_icon>";
    }
    if (ab13 >> 8) % 4 != 0 {
        xml_car += "<static_icon x=\"700\" y=\"20\" width=\"300\" height=\"90\"></static_icon>";
    }
    if (ab13 >> 10) % 4 != 0 {
        xml_car +=
            "<our_bag_static x=\"20\" y=\"130\" width=\"330\" height=\"560\"></our_bag_static>";
    }
    if (ab13 >> 12) % 4 != 0 {
        xml_car += "<others_bag_static x=\"660\" y=\"130\" width=\"330\" height=\"560\"></others_bag_static>";
    }
    if (ab13 >> 14) % 4 != 0 {
        xml_car += "<frame_window x=\"360\" y=\"130\" width=\"290\" height=\"400\"><texture>frm</texture></frame_window>";
    }
    if (ab13 >> 16) % 4 != 0 {
        xml_car += "<dragdrop_list_our x=\"10\" y=\"10\" width=\"291\" height=\"496\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"12\" unlimited=\"1\" group_similar=\"1\"/>";
    }
    if (ab13 >> 18) % 4 != 0 {
        xml_car += "<dragdrop_list_other x=\"10\" y=\"10\" width=\"291\" height=\"496\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"12\" unlimited=\"1\" group_similar=\"1\"/>";
    }
    if ab14 % 4 != 0 {
        xml_car += "<take_all_btn x=\"700\" y=\"700\" width=\"200\" height=\"24\"><texture>btn</texture></take_all_btn>";
    }
    xml_car += "</w>";
    let mut xml_trade = String::from("<w>");
    if (ab14 >> 2) % 4 != 0 {
        xml_trade +=
            "<top_background x=\"0\" y=\"0\" width=\"1024\" height=\"120\"></top_background>";
    }
    if (ab14 >> 4) % 4 != 0 {
        xml_trade += "<bottom_background x=\"0\" y=\"120\" width=\"1024\" height=\"648\"><texture>box</texture></bottom_background>";
    }
    if (ab14 >> 6) % 4 != 0 {
        xml_trade += "<static_icon x=\"20\" y=\"20\" width=\"300\" height=\"90\"></static_icon>";
    }
    if (ab14 >> 8) % 4 != 0 {
        xml_trade += "<static_icon x=\"700\" y=\"20\" width=\"300\" height=\"90\"></static_icon>";
    }
    if (ab14 >> 10) % 4 != 0 {
        xml_trade +=
            "<our_bag_static x=\"20\" y=\"130\" width=\"330\" height=\"400\"></our_bag_static>";
    }
    if (ab14 >> 12) % 4 != 0 {
        xml_trade += "<others_bag_static x=\"660\" y=\"130\" width=\"330\" height=\"400\"></others_bag_static>";
    }
    if (ab14 >> 14) % 4 != 0 {
        xml_trade += "<static x=\"20\" y=\"540\" width=\"330\" height=\"200\"></static>";
    }
    if (ab14 >> 16) % 4 != 0 {
        xml_trade += "<static x=\"660\" y=\"540\" width=\"330\" height=\"200\"></static>";
    }
    if (ab14 >> 18) % 4 != 0 {
        xml_trade += "<our_money_static x=\"10\" y=\"370\" width=\"150\" height=\"20\"><text font=\"letterica16\"/></our_money_static>";
    }
    if ab15 % 4 != 0 {
        xml_trade += "<other_money_static x=\"10\" y=\"370\" width=\"150\" height=\"20\"><text font=\"letterica16\"/></other_money_static>";
    }
    if (ab15 >> 2) % 4 != 0 {
        xml_trade += "<dragdrop_list x=\"10\" y=\"10\" width=\"291\" height=\"332\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"8\" unlimited=\"1\" group_similar=\"1\"/>";
    }
    if (ab15 >> 4) % 4 != 0 {
        xml_trade += "<dragdrop_list x=\"10\" y=\"10\" width=\"291\" height=\"332\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"8\" unlimited=\"1\" group_similar=\"1\"/>";
    }
    if (ab15 >> 6) % 4 != 0 {
        xml_trade += "<dragdrop_list x=\"10\" y=\"10\" width=\"291\" height=\"127\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"3\" unlimited=\"1\" group_similar=\"1\"/>";
    }
    if (ab15 >> 8) % 4 != 0 {
        xml_trade += "<dragdrop_list x=\"10\" y=\"10\" width=\"291\" height=\"127\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"3\" unlimited=\"1\" group_similar=\"1\"/>";
    }
    if (ab15 >> 10) % 4 != 0 {
        xml_trade += "<price_mt_static x=\"5\" y=\"150\" width=\"250\" height=\"30\"/>";
    }
    if (ab15 >> 12) % 4 != 0 {
        xml_trade += "<button x=\"400\" y=\"300\" width=\"200\" height=\"26\"><texture>btn</texture></button>";
    }
    if (ab15 >> 14) % 4 != 0 {
        xml_trade += "<button x=\"400\" y=\"340\" width=\"200\" height=\"26\"><texture>btn</texture></button>";
    }
    xml_trade += "</w>";
    let mut xml_tchar = String::from("<w>");
    if (ab15 >> 16) % 4 != 0 {
        xml_tchar += "<icon_static x=\"2\" y=\"2\" width=\"80\" height=\"86\"></icon_static>";
    }
    if (ab15 >> 18) % 4 != 0 {
        xml_tchar += "<name_static x=\"90\" y=\"10\" width=\"200\" height=\"16\"><text font=\"letterica16\"/></name_static>";
    }
    if ab16 % 4 != 0 {
        xml_tchar += "<community_caption x=\"90\" y=\"30\" width=\"90\" height=\"14\"><text font=\"letterica16\"/></community_caption>";
    }
    if (ab16 >> 2) % 4 != 0 {
        xml_tchar += "<community_static x=\"190\" y=\"30\" width=\"100\" height=\"14\"><text font=\"letterica16\"/></community_static>";
    }
    xml_tchar += "</w>";
    let f = next();
    if f % 4 != 0 {
        more.insert("configs/ui/actor_menu.xml".to_string(), xml_menu.clone());
    }
    if (f >> 2) % 4 != 0 {
        more.insert(
            "configs/ui/actor_menu_item.xml".to_string(),
            xml_item.clone(),
        );
    }
    if (f >> 4) % 8 != 0 {
        more.insert("configs/ui/inventory_new.xml".to_string(), xml_inv.clone());
    }
    if (f >> 7) % 4 != 0 {
        more.insert("configs/ui/carbody_new.xml".to_string(), xml_car.clone());
    }
    if (f >> 9) % 4 != 0 {
        more.insert("configs/ui/trade.xml".to_string(), xml_trade.clone());
    }
    if (f >> 11) % 4 != 0 {
        more.insert(
            "configs/ui/trade_character.xml".to_string(),
            xml_tchar.clone(),
        );
    }
    more.insert(
        "configs/ui/textures_descr/ctl.xml".to_string(),
        dump_control_textures(),
    );
    let mut strings = String::from(
        "<string_table><string id=\"quick_use_str_1\"><text>F1, the first</text></string><string id=\"quick_use_str_2\"><text>F2</text></string><string id=\"quick_use_str_3\"><text>LongName</text></string>",
    );
    if (f >> 13) % 4 != 0 {
        strings += "<string id=\"st_kg\"><text>kg</text></string>";
    }
    if (f >> 15) % 2 != 0 {
        strings += "<string id=\"st_currency\"><text>cr.</text></string>";
    }
    if (f >> 16) % 4 != 0 {
        strings += "<string id=\"st_drop\"><text>Drop it</text></string><string id=\"st_drop_all\"><text>Drop all of them</text></string><string id=\"st_move_to_bag\"><text>To the bag</text></string>";
    }
    if (f >> 18) % 4 != 0 {
        strings += "<string id=\"med0\"><text>A tin of something</text></string><string id=\"gun1_descr\"><text>A rifle that has seen better days and worse owners</text></string>";
    }
    strings += "</string_table>";
    more.insert("configs/text/eng/q.xml".to_string(), strings);
    // A small game: food, ammunition, two guns, grenades, outfits, a helmet, a
    // knife, artefacts, a detector and papers that stay with the actor.
    let g = next();
    let h = next();
    let mut text = format!(
        "[inventory]\nmax_belt = {}\nmax_weight = {}\n[actor]\nmoney = {}\n",
        g % 7,
        20 + (g >> 3) % 40,
        (g >> 9) % 400
    );
    if (g >> 18) % 3 != 0 {
        text += "[actor_condition]\nradio_zone_max_power = 0.05\nfire_zone_max_power = 0\nmax_wound_protection = 0.9\n";
    }
    text += &format!(
        "[med0]\nclass = S_FOOD\ninv_grid_x = 1\ninv_grid_y = 2\ninv_weight = 0.5\ncost = 30\neat_portions_num = {}\neat_satiety = 0.2\nboost_time = 3\nboost_health_restore = 0.01\n",
        1 + h % 3
    );
    text += "[med1]\nclass = II_MEDKI\ninv_grid_x = 2\ninv_grid_y = 2\ninv_weight = 0.2\ncost = 150\neat_health = 0.3\nboost_time = 2\nboost_radiation_protection = 0.02\n";
    text += "[vodka]\nclass = II_BOTTL\ninv_grid_x = 3\ninv_grid_y = 2\ninv_grid_height = 2\ninv_weight = 0.6\ncost = 80\neat_alcohol = 0.2\n";
    text += "[bread]\nclass = S_FOOD\ninv_grid_x = 4\ninv_grid_y = 2\ninv_weight = 0.3\ncost = 20\neat_satiety = 0.3\n";
    text += &format!(
        "[ammo0]\nclass = AMMO_S\ninv_grid_x = 3\ninv_grid_width = 2\ninv_weight = 0.3\ncost = 60\nbox_size = {}\n",
        10 + (h >> 2) % 30
    );
    text += "[ammo1]\nclass = AMMO_S\ninv_grid_x = 5\ninv_weight = 0.3\ncost = 90\nbox_size = 30\n";
    text += &format!(
        "[gun0]\nclass = WP_PM\ninv_grid_x = 6\ninv_grid_width = 2\ninv_weight = 1\ncost = 400\nslot = 1\nrpm = 300\nammo_mag_size = 8\nhit_power = 0.3\nammo_class = ammo0{}\n",
        if (h >> 11) % 2 == 0 { ", ammo1" } else { "" }
    );
    text += "[gun1]\nclass = WP_AK74\ninv_grid_x = 8\ninv_grid_width = 5\ninv_grid_height = 2\ninv_weight = 3\ncost = 2500\nslot = 2\nrpm = 600\nammo_mag_size = 30\nhit_power = 0.5\nammo_class = ammo1\ndescription = gun1_descr\n";
    text += "[gren]\nclass = G_F1\ninv_grid_x = 13\ninv_weight = 0.4\ncost = 120\nslot = 3\n";
    text += &format!(
        "[suit]\nclass = E_STLK\ninv_grid_x = 14\ninv_grid_width = 2\ninv_grid_height = 3\ninv_weight = 4\ncost = 3000\nslot = 6\nartefact_count = {}\nburn_protection = 0.1\nradiation_protection = 0.02\n{}wound_protection = 0.4\n",
        (h >> 12) % 4,
        if (h >> 14) % 3 == 0 {
            "helmet_avaliable = false\n"
        } else {
            ""
        }
    );
    text += "[suit1]\nclass = E_EXO\ninv_grid_x = 14\ninv_grid_y = 3\ninv_grid_width = 2\ninv_grid_height = 3\ninv_weight = 9\ncost = 9000\nslot = 6\nartefact_count = 5\nfire_wound_protection = 0.8\nshock_protection = 0.5\n";
    text += "[helm]\nclass = E_HLMET\ninv_grid_x = 16\ninv_weight = 1\ncost = 700\nslot = 11\ntelepatic_protection = 0.05\n";
    text += "[knife]\nclass = WP_KNIFE\ninv_grid_x = 17\nslot = 0\nrpm = 100\nhit_power = 1.0\nfire_distance = 2\n";
    text += "[af0]\nclass = ARTEFACT\ninv_grid_x = 18\ninv_weight = 0.5\ncost = 1500\nradiation_immunity = 0.01\nburn_immunity = 0.1\n";
    text += "[af1]\nclass = AF_MBALL\ninv_grid_x = 19\ninv_weight = 0.5\ncost = 800\nshock_immunity = 0.3\nwound_immunity = 0.2\n";
    text += "[det]\nclass = DET_SIMP\ninv_grid_x = 20\ninv_weight = 0.2\ncost = 300\nslot = 8\n";
    text += "[papers]\nclass = II_DOC\ninv_grid_x = 21\ninv_weight = 0.1\nquest_item = true\n";
    let read_config = |_: &str| -> Option<String> { None };
    seed_game_random(seed);
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_window_files_with(more), 1024.0, 768.0);
    let files = format!(
        "{}{}{}{}{}{}",
        xml_menu, xml_item, xml_inv, xml_car, xml_trade, xml_tchar
    );
    let out = Rc::new(RefCell::new(
        format!(
            "files {:08x} {:08x} {}\n",
            crc32(&to_game_bytes(&files)),
            crc32(&to_game_bytes(&text)),
            f
        )
        .into_bytes(),
    ));
    dump_actor_menu_of(&ctx, &parse_made_up(&text), &read_config, &next, &out, 250);

    out.borrow().clone()
}

// ---- The in-game UI (`ui/game`) ----

/// A talk that was never started, as the C++ dump's is: it says and asks
/// nothing.
struct DumpIdleTalk;

impl TalkSession for DumpIdleTalk {
    fn active(&self) -> bool {
        false
    }
    fn update(&self) {}
    fn ask(&self, _question_id: &str) {}
    fn answers(&self) -> Vec<TalkAnswer> {
        Vec::new()
    }
    fn questions(&self) -> Vec<TalkQuestion> {
        Vec::new()
    }
}

/// The HUD and the game's dialogs over a game's items and layouts, through
/// made-up doings: the game's keys through the bindings, the windows shown and
/// hidden, a talk, a search, a trade, news, the tasks, the HUD's messages, the
/// scope, time.
fn dump_game_ui_of(
    ctx: &UiRef,
    system: &Rc<Ini>,
    read_config: &dyn Fn(&str) -> Option<String>,
    next: &dyn Fn() -> u32,
    out: &Rc<RefCell<Vec<u8>>>,
    steps: i32,
) {
    let say = |text: &str| out.borrow_mut().extend_from_slice(text.as_bytes());
    let actions = [
        "inventory",
        "active_jobs",
        "map",
        "contacts",
        "scores",
        "quick_use_1",
        "quick_use_2",
        "quick_use_3",
        "quick_use_4",
        "wpn_1",
        "wpn_2",
        "wpn_3",
        "wpn_4",
        "wpn_5",
        "wpn_6",
        "use",
        "night_vision",
        "wpn_reload",
        "wpn_firemode_next",
        "wpn_firemode_prev",
        "wpn_fire",
        "wpn_zoom",
        "jump",
        "quick_use_9",
    ];
    let statics = [
        "main_task",
        "secondary_task",
        "item_used",
        "gun_jammed",
        "cant_walk",
        "cant_walk_weight",
        "not_enough_money_mine",
        "not_enough_money_other",
        "no_such_static",
    ];
    let tabs = ["eptTasks", "eptRanking", "eptLogs", "nonsense"];
    let texts = ["", "st_ok", "A task", "st_long"];
    let catalogue = Rc::new(ItemCatalogue::new(Some(system.clone())));
    let mut pool: Vec<String> = Vec::new();
    for section in system.sections() {
        if catalogue.get(&section.name).is_some() {
            pool.push(section.name.clone());
        }
    }
    let actor: ActorRef = Rc::new(RefCell::new(Actor::default()));
    actor.borrow_mut().new_game(&catalogue, Some(read_config));
    let next_id = Rc::new(Cell::new(9000u32));
    let held = || DumpHeld {
        actor: actor.clone(),
        catalogue: catalogue.clone(),
        held: RefCell::new(Vec::new()),
        next_id: next_id.clone(),
    };
    let body = Rc::new(DumpBody {
        h: held(),
        takes: Cell::new(true),
        name: "st_ok",
        community: "",
        icon: "chk_e",
        person: true,
    });
    let chest = Rc::new(DumpBody {
        h: held(),
        takes: Cell::new(true),
        name: "",
        community: "",
        icon: "",
        person: false,
    });
    let trader = Rc::new(DumpTrader {
        h: held(),
        money: Cell::new(500),
        max_weight: Cell::new(30.0),
        refuse: Cell::new(3),
        out: out.clone(),
    });
    let start = next();
    let mut i = 0u32;
    while i < 6 + start % 8 && !pool.is_empty() {
        let a = next();
        let section = &pool[a as usize % pool.len()];
        match (a >> 16) % 4 {
            0 => body.h.hold(section),
            1 => trader.h.hold(section),
            2 => chest.h.hold(section),
            _ => {
                actor
                    .borrow_mut()
                    .inventory
                    .add(section, !(a >> 18).is_multiple_of(2));
            }
        }
        i += 1;
    }
    let bindings: SharedBindings = Rc::new(RefCell::new(KeyBindings::default()));
    let fs = ctx.borrow().fs.clone();
    bindings.borrow_mut().load(&fs);
    for (i, action) in actions.iter().enumerate() {
        let b = next();
        if !b.is_multiple_of(4) {
            bindings
                .borrow_mut()
                .bind(action, 0x10 + i as i32, ((b >> 2) % 2) as i32);
        }
    }
    let talk: TalkRef = Rc::new(DumpIdleTalk);
    let sounds = out.clone();
    ctx.borrow_mut().play_sound = Some(Box::new(move |sound: &str| {
        sounds
            .borrow_mut()
            .extend_from_slice(format!("  sound {}\n", sound).as_bytes())
    }));
    let mut time_global = 0u32;
    let mut weapon_time = 0.0f32;
    {
        let game = GameUi::new();
        let said = |text: &'static str| -> Option<Rc<dyn Fn()>> {
            let out = out.clone();
            Some(Rc::new(move || {
                out.borrow_mut().extend_from_slice(text.as_bytes())
            }))
        };
        let drops = out.clone();
        *game.on_drop_item.borrow_mut() = Some(Rc::new(move |i: &Item| {
            drops
                .borrow_mut()
                .extend_from_slice(format!("  drop {}\n", i.section).as_bytes())
        }));
        *game.on_use.borrow_mut() = said("  use\n");
        *game.on_night_vision.borrow_mut() = said("  night vision\n");
        *game.on_search_closed.borrow_mut() = said("  search closed\n");
        *game.on_trade_closed.borrow_mut() = said("  trade closed\n");
        if !(start >> 10).is_multiple_of(8) {
            game.set_bindings(Some(bindings.clone()));
        }
        let ok = game.init();
        game.set_actor(Some(actor.clone()));
        say(&format!(
            "init {} {}{}{}{}{} pool {} items {}\n",
            ok as i32,
            game.get_hud().is_some() as i32,
            game.get_actor_menu().is_some() as i32,
            game.get_pda().is_some() as i32,
            game.get_talk_wnd().is_some() as i32,
            game.get_messages().is_some() as i32,
            pool.len(),
            actor.borrow().inventory.all().len()
        ));
        let report = || {
            game.on_frame();
            ctx.borrow_mut().draw.clear();
            game.render();
            let mut shown = String::new();
            for id in statics {
                if let Some(s) = game.get_custom_static(id) {
                    shown += &format!("{}={}@{};", id, s.wnd.get_text(), num(s.end_time.get()));
                }
            }
            let (count, hash, cursor_visible) = {
                let ui = ctx.borrow();
                (
                    ui.draw.quads.len(),
                    hash_quads(&ui.draw.quads),
                    ui.cursor_visible,
                )
            };
            let actor = actor.borrow();
            let mut inventory = String::new();
            for i in actor.inventory.all() {
                let i = i.borrow();
                inventory += &format!(
                    "{} {} {} {} {} {}\n",
                    i.id, i.section, i.place as i32, i.slot, i.ammo, i.portions
                );
            }
            say(&format!(
                " open {} quads {} {} shown {}{}{}{}{}{}{}{} {} statics {} {:08x} inventory {} {:08x} held {:08x} money {} {} active {} {}{}\n",
                game.holder.open_count(),
                count,
                hash,
                game.is_inventory_shown() as i32,
                game.is_pda_shown() as i32,
                game.is_talk_shown() as i32,
                game.is_search_shown() as i32,
                game.is_trade_shown() as i32,
                game.is_task_shown() as i32,
                game.is_scope_shown() as i32,
                game.any_dialog() as i32,
                game.scope_texture(),
                game.custom_static_count(),
                crc32(&to_game_bytes(&shown)),
                actor.inventory.all().len(),
                crc32(&to_game_bytes(&inventory)),
                crc32(&to_game_bytes(&format!(
                    "{}|{}|{}",
                    body.h.text(),
                    chest.h.text(),
                    trader.h.text()
                ))),
                actor.money,
                trader.money.get(),
                actor.active_slot,
                actor.weapon.zoomed() as i32,
                cursor_visible as i32
            ));
        };
        report();
        for step in 0..steps {
            let n = next();
            let m = next();
            let k = next();
            let what = n % 20;
            let all = actor.borrow().inventory.all();
            say(&format!("step {} {} ", step, what));
            // Often with nothing open, when the game's keys reach the game.
            if (n >> 8).is_multiple_of(2) {
                game.show_inventory(false);
                game.show_pda(false, "eptTasks");
                game.hide_talk();
            }
            if what < 2 {
                let action = actions[(m % 24) as usize];
                let mut dik = bindings.borrow().key(action, 0);
                if dik == 0 {
                    dik = 0x3B + ((m >> 5) % 4) as i32;
                }
                let took = game.on_game_key(dik, !(m >> 8).is_multiple_of(4));
                say(&format!("key {} {}", action, took as i32));
            } else if what == 2 {
                let diks = [0x01, 0x17, 0x0F, 0x1C];
                let took = game.on_game_key(diks[(m % 4) as usize], !(m >> 2).is_multiple_of(4));
                say(&format!("raw {}", took as i32));
            } else if what == 3 {
                game.show_inventory(!m.is_multiple_of(3));
            } else if what == 4 {
                game.show_pda(!m.is_multiple_of(3), tabs[((m >> 2) % 4) as usize]);
            } else if what == 5 {
                if m.is_multiple_of(3) {
                    game.hide_talk();
                } else {
                    let shown = game.show_talk(
                        if m.is_multiple_of(7) {
                            None
                        } else {
                            Some(talk.clone())
                        },
                        "Me",
                        "Them",
                        !(m >> 3).is_multiple_of(2),
                        !(m >> 4).is_multiple_of(2),
                    );
                    say(&format!("talk {}", shown as i32));
                }
            } else if what == 6 {
                let partner: Option<Rc<dyn SearchPartner>> = if m.is_multiple_of(5) {
                    None
                } else if !m.is_multiple_of(2) {
                    Some(body.clone())
                } else {
                    Some(chest.clone())
                };
                game.show_search(partner);
            } else if what == 7 {
                game.show_trade(if m.is_multiple_of(5) {
                    None
                } else {
                    Some(trader.clone())
                });
            } else if what == 8 {
                let news = GameNews {
                    caption: texts[(m % 4) as usize].to_string(),
                    text: texts[((m >> 2) % 4) as usize].to_string(),
                    texture: if (m >> 4).is_multiple_of(2) {
                        "chk_e"
                    } else {
                        ""
                    }
                    .to_string(),
                    show_time: ((m >> 5) % 4000) as i32,
                    receive_time: k as u64 * 977,
                    ..GameNews::default()
                };
                game.add_news(&news);
            } else if what == 9 {
                game.show_weapon_frame(m.is_multiple_of(4), (m >> 2).is_multiple_of(2));
            } else if what == 10 {
                game.set_active_task_texts(
                    texts[(m % 4) as usize],
                    texts[((m >> 2) % 4) as usize],
                    texts[((m >> 4) % 4) as usize],
                    texts[((m >> 6) % 4) as usize],
                );
            } else if what == 11 {
                actor.borrow_mut().condition.power =
                    if (m >> 2).is_multiple_of(3) { 0.0 } else { 1.0 };
                game.show_move_attempt(!m.is_multiple_of(4));
            } else if what == 12 || what == 13 {
                time_global = time_global.wrapping_add(k % 2500);
                game.set_time_global(time_global);
                ctx.borrow_mut().time_ms += k % 2500;
                game.set_game_time(m as u64 * 1000);
                // The weapon in hand is the actor's as a frame of the game makes it.
                let (eye, forward) = ([0.0f32, 1.6, 0.0], [0.0f32, 0.0, 1.0]);
                let shooter = ShooterState::default();
                weapon_time += 0.05;
                let frame = actor.borrow_mut().update_weapon(
                    0.05,
                    &eye,
                    &forward,
                    &shooter,
                    !(m >> 3).is_multiple_of(4),
                    weapon_time,
                );
                say(&format!("shots {}", frame.shots.len()));
            } else if what == 14 {
                let id = statics[((m >> 2) % 9) as usize];
                if !m.is_multiple_of(3) {
                    let s = game.add_custom_static(id, !(m >> 6).is_multiple_of(2));
                    say(&format!(
                        "static {} {} {:08x}",
                        id,
                        num(s.end_time.get()),
                        crc32(&to_game_bytes(&s.wnd.get_text()))
                    ));
                } else {
                    game.remove_custom_static(id);
                }
            } else if what == 15 {
                if m.is_multiple_of(4) {
                    if !pool.is_empty() && all.len() < 40 {
                        actor
                            .borrow_mut()
                            .inventory
                            .add(&pool[(m >> 2) as usize % pool.len()], k & 1 != 0);
                        if let Some(menu) = game.get_actor_menu() {
                            menu.update_contents();
                        }
                    }
                } else if m % 4 == 1 {
                    actor.borrow_mut().select_slot(((m >> 2) % 14) as i32);
                } else if m % 4 == 2 {
                    actor
                        .borrow_mut()
                        .weapon
                        .set_zoomed(!(m >> 2).is_multiple_of(4));
                } else {
                    let quick = if k.is_multiple_of(5) || pool.is_empty() {
                        String::new()
                    } else if !all.is_empty() && !k.is_multiple_of(2) {
                        all[(k >> 3) as usize % all.len()].borrow().section.clone()
                    } else {
                        pool[(k >> 3) as usize % pool.len()].clone()
                    };
                    actor.borrow_mut().quick_slots[((m >> 2) % 4) as usize] = quick;
                }
            } else if what == 16 {
                game.hud_visible.set(!m.is_multiple_of(3));
            } else if what == 17 {
                let moved = game
                    .holder
                    .on_mouse_move((m % 1024) as f32, ((m >> 10) % 768) as f32);
                let down = game.holder.on_mouse_button(0, true);
                let up = game.holder.on_mouse_button(0, false);
                say(&format!(
                    "mouse {}{}{}",
                    moved as i32, down as i32, up as i32
                ));
            } else if what == 18 {
                let mut actor = actor.borrow_mut();
                let c = &mut actor.condition;
                c.health = if m.is_multiple_of(9) {
                    0.0
                } else {
                    (1 + m % 100) as f32 / 100.0
                };
                c.bleeding = if k.is_multiple_of(5) {
                    0.0
                } else {
                    ((k >> 3) % 100) as f32 / 100.0
                };
                c.radiation = if (k >> 10).is_multiple_of(4) {
                    0.0
                } else {
                    ((k >> 12) % 100) as f32 / 100.0
                };
                actor.money = ((m >> 8) % 3000) as i32;
            } else {
                match k % 8 {
                    0 => {
                        let again = game.init();
                        say(&format!("init {}", again as i32));
                    }
                    1 => game.set_actor(None),
                    2 => game.set_bindings(None),
                    3 => game.release_weapon(),
                    _ => {
                        game.set_actor(Some(actor.clone()));
                        game.set_bindings(Some(bindings.clone()));
                    }
                }
            }
            say("\n");
            report();
        }
        for w in ctx.borrow().warnings() {
            say(&format!("warning {}\n", w));
        }
    }
    say("end\n");
    ctx.borrow_mut().play_sound = None;
}

fn dump_game_uis(folder: &str) -> Vec<u8> {
    let configs = config_folder_of(folder);
    let system = Rc::new(Ini::load_file(&format!("{configs}/system.ltx")));
    let state = Cell::new(12345u32);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    seed_game_random(12345);
    let read_config = |path: &str| {
        std::fs::read(format!("{configs}/{path}"))
            .ok()
            .map(|bytes| from_game_bytes(&bytes))
    };
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_game_files(folder), 1024.0, 768.0);
    let out = Rc::new(RefCell::new(Vec::new()));
    dump_game_ui_of(&ctx, &system, &read_config, &next, &out, 400);

    out.borrow().clone()
}

fn dump_game_ui_seed(seed_text: &str) -> Vec<u8> {
    let seed = seed_text.parse::<u32>().unwrap_or(0);
    let state = Cell::new(seed);
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let mut more: BTreeMap<String, String> = BTreeMap::new();
    let gf = next();
    let gm = next();
    if gf % 4 != 0 {
        more.insert("configs/ui/maingame.xml".to_string(), "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/><indicator_bleeding x=\"20\" y=\"500\" width=\"32\" height=\"32\"/><quick_slot0 x=\"300\" y=\"700\" width=\"40\" height=\"40\"><counter x=\"20\" y=\"25\" width=\"20\" height=\"14\"/></quick_slot0><quick_slot0_text x=\"300\" y=\"745\" width=\"40\" height=\"14\"/><hud_states x=\"800\" y=\"600\" width=\"220\" height=\"160\"><progress_bar_health x=\"10\" y=\"10\" width=\"150\" height=\"10\" horz=\"1\" min=\"0\" max=\"100\"><progress><texture>slider</texture></progress></progress_bar_health><static_cur_ammo x=\"10\" y=\"50\" width=\"40\" height=\"22\"/><static_fire_mode x=\"10\" y=\"80\" width=\"30\" height=\"16\"/></hud_states><pick_up_item x=\"437\" y=\"400\" width=\"150\" height=\"100\"/><quick_info x=\"1\" y=\"650\" width=\"1022\" height=\"40\"/></w>".to_string());
    }
    if (gf >> 2) % 4 != 0 {
        more.insert("configs/ui/actor_menu.xml".to_string(), "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/><left_background x=\"0\" y=\"0\" width=\"330\" height=\"768\"><texture>box</texture></left_background><partner_money_static x=\"66\" y=\"75\" width=\"130\" height=\"22\"/><actor_money_static x=\"860\" y=\"95\" width=\"130\" height=\"20\"/><dragdrop_pistol x=\"360\" y=\"120\" width=\"90\" height=\"50\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"1\"/><dragdrop_trash x=\"0\" y=\"0\" width=\"340\" height=\"768\" cell_width=\"340\" cell_height=\"768\" rows_num=\"1\" cols_num=\"1\"/><dragdrop_quick_slots x=\"360\" y=\"420\" width=\"180\" height=\"45\" cell_width=\"41\" cell_height=\"41\" cols_num=\"4\" rows_num=\"1\"/><dragdrop_bag x=\"702\" y=\"119\" width=\"306\" height=\"574\" rows_num=\"14\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/><dragdrop_deadbody_bag x=\"20\" y=\"119\" width=\"306\" height=\"574\" rows_num=\"14\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/><dragdrop_actor_trade x=\"703\" y=\"114\" width=\"306\" height=\"164\" rows_num=\"4\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/><dragdrop_actor_trade_bag x=\"703\" y=\"340\" width=\"306\" height=\"369\" rows_num=\"9\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/><dragdrop_partner_trade x=\"21\" y=\"114\" width=\"306\" height=\"164\" rows_num=\"4\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/><dragdrop_partner_bag x=\"21\" y=\"340\" width=\"306\" height=\"369\" rows_num=\"9\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/><trade_buy_button x=\"14\" y=\"295\" width=\"134\" height=\"26\"><texture>btn</texture></trade_buy_button><trade_sell_button x=\"697\" y=\"295\" width=\"134\" height=\"26\"><texture>btn</texture></trade_sell_button><takeall_button x=\"16\" y=\"695\" width=\"312\" height=\"24\"><texture>btn</texture></takeall_button><exit_button x=\"353\" y=\"736\" width=\"320\" height=\"24\"><texture>btn</texture></exit_button><action_sounds><snd_open>interface\\inv_open</snd_open><snd_close>interface\\inv_close</snd_close><snd_item_use>interface\\inv_use</snd_item_use></action_sounds></w>".to_string());
    }
    if (gf >> 4) % 4 != 0 {
        more.insert("configs/ui/pda.xml".to_string(), "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/><clock_wnd x=\"900\" y=\"20\" width=\"80\" height=\"16\"/><caption_static x=\"40\" y=\"20\" width=\"300\" height=\"22\"/><tab x=\"50\" y=\"50\" width=\"600\" height=\"24\"><button x=\"0\" y=\"0\" width=\"190\" height=\"24\" id=\"eptTasks\"/><button x=\"200\" y=\"0\" width=\"190\" height=\"24\" id=\"eptRanking\"/></tab></w>".to_string());
    }
    if (gf >> 6) % 4 != 0 {
        more.insert("configs/ui/pda_tasks.xml".to_string(), "<w><main_wnd x=\"0\" y=\"80\" width=\"1024\" height=\"600\"/><map_wnd><main_wnd x=\"300\" y=\"0\" width=\"700\" height=\"600\"/><level_frame x=\"0\" y=\"0\" width=\"600\" height=\"500\"/></map_wnd></w>".to_string());
    }
    if (gf >> 8) % 4 != 0 {
        more.insert("configs/ui/pda_ranking.xml".to_string(), "<w><main_wnd x=\"0\" y=\"80\" width=\"1024\" height=\"600\"/><money_value x=\"10\" y=\"10\" width=\"100\" height=\"20\"/></w>".to_string());
    }
    if (gf >> 10) % 4 != 0 {
        more.insert("configs/ui/talk.xml".to_string(), "<w><main x=\"0\" y=\"0\" width=\"800\" height=\"600\"/><answers_list x=\"0\" y=\"0\" width=\"700\" height=\"300\"/><questions_list x=\"0\" y=\"320\" width=\"700\" height=\"200\"/><button_exit x=\"700\" y=\"560\" width=\"80\" height=\"20\"><texture>btn</texture></button_exit><actor_answer_item x=\"0\" y=\"0\" width=\"700\" height=\"20\"><name_caption x=\"0\" y=\"0\" width=\"100\" height=\"16\"/><content_text x=\"110\" y=\"0\" width=\"300\" height=\"16\"/></actor_answer_item><other_answer_item x=\"0\" y=\"0\" width=\"700\" height=\"20\"><name_caption x=\"0\" y=\"0\" width=\"100\" height=\"16\"/><content_text x=\"110\" y=\"0\" width=\"300\" height=\"16\"/></other_answer_item><question_item x=\"0\" y=\"0\" width=\"700\" height=\"20\"><num_text x=\"0\" y=\"0\" width=\"20\" height=\"16\"/><content_text x=\"25\" y=\"0\" width=\"300\" height=\"16\"/></question_item></w>".to_string());
    }
    if (gf >> 12) % 4 != 0 {
        more.insert(
            "configs/ui/messages_window.xml".to_string(),
            "<w><sp_log_list x=\"10\" y=\"300\" width=\"300\" height=\"200\"/></w>".to_string(),
        );
    }
    if (gf >> 14) % 4 != 0 {
        more.insert("configs/ui/maingame_pda_msg.xml".to_string(), "<w><icon_static x=\"0\" y=\"0\" width=\"40\" height=\"30\"/><time_static x=\"50\" y=\"0\" width=\"40\" height=\"16\"/><caption_static x=\"100\" y=\"0\" width=\"150\" height=\"16\"/><msg_static x=\"50\" y=\"16\" width=\"200\" height=\"16\"/></w>".to_string());
    }
    let mut xml_msgs = String::from("<w>");
    if gm % 4 != 0 {
        xml_msgs += "<main_task x=\"200\" y=\"100\" width=\"600\" height=\"30\"><text font=\"graffiti22\" align=\"c\"/></main_task>";
    }
    if (gm >> 2) % 4 != 0 {
        xml_msgs += "<secondary_task x=\"200\" y=\"140\" width=\"600\" height=\"20\"><text font=\"letterica16\"/></secondary_task>";
    }
    if (gm >> 4) % 4 != 0 {
        xml_msgs += "<item_used x=\"300\" y=\"600\" width=\"400\" height=\"20\" ttl=\"2\"><text font=\"letterica16\"/></item_used>";
    }
    if (gm >> 6) % 4 != 0 {
        xml_msgs += "<gun_jammed x=\"400\" y=\"400\" width=\"200\" height=\"20\" ttl=\"1.5\"><text font=\"letterica16\" r=\"255\" g=\"0\" b=\"0\">st_ok</text></gun_jammed>";
    }
    if (gm >> 8) % 4 != 0 {
        xml_msgs += "<cant_walk x=\"300\" y=\"500\" width=\"400\" height=\"20\" ttl=\"0.5\"><text>st_long</text></cant_walk>";
    }
    if (gm >> 10) % 4 != 0 {
        xml_msgs += "<cant_walk_weight x=\"300\" y=\"520\" width=\"400\" height=\"20\" ttl=\"3\"><text font=\"letterica16\"/></cant_walk_weight>";
    }
    if (gm >> 12) % 4 != 0 {
        xml_msgs += "<not_enough_money_mine x=\"300\" y=\"300\" width=\"400\" height=\"20\"><text font=\"letterica16\"/></not_enough_money_mine>";
    }
    if (gm >> 14) % 4 != 0 {
        xml_msgs += "<not_enough_money_other x=\"300\" y=\"320\" width=\"400\" height=\"20\" ttl=\"10\"><text font=\"letterica16\"/></not_enough_money_other>";
    }
    xml_msgs += "</w>";
    if (gm >> 16) % 4 != 0 {
        more.insert(
            "configs/ui/ui_custom_msgs.xml".to_string(),
            xml_msgs.clone(),
        );
    }
    let mut xml_scopes = String::from("<w>");
    if (gm >> 18) % 4 != 0 {
        xml_scopes += "<scope_a x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><auto_static x=\"128\" y=\"0\" width=\"768\" height=\"768\" stretch=\"1\"><texture>box</texture></auto_static><auto_static x=\"0\" y=\"0\" width=\"128\" height=\"768\"><texture>slider</texture></auto_static></scope_a>";
    }
    if (gm >> 20) % 4 != 0 {
        xml_scopes += "<scope_b x=\"100\" y=\"100\" width=\"800\" height=\"600\"/>";
    }
    xml_scopes += "</w>";
    if (gm >> 22) % 2 != 0 {
        more.insert("configs/ui/scopes.xml".to_string(), xml_scopes.clone());
    }
    more.insert(
        "configs/ui/textures_descr/ctl.xml".to_string(),
        dump_control_textures(),
    );
    more.insert(
        "configs/text/eng/q.xml".to_string(),
        "<string_table><string id=\"quick_use_str_1\"><text>F1, the first</text></string><string id=\"st_item_used\"><text>Used</text></string>\
         <string id=\"st_no_active_task\"><text>Nothing to do</text></string><string id=\"med0\"><text>A tin of something</text></string></string_table>"
            .to_string(),
    );
    // A small game: food, ammunition, two guns (one with a scope), an outfit and a
    // knife.
    let h = next();
    let mut text = format!(
        "[inventory]\nmax_belt = 5\nmax_weight = {}\n[actor]\nmoney = 100\n",
        5 + h % 40
    );
    text += &format!(
        "[med0]\nclass = S_FOOD\ninv_grid_x = 1\ninv_grid_y = 2\ninv_weight = 0.5\ncost = 30\neat_portions_num = {}\neat_satiety = 0.2\n",
        1 + (h >> 6) % 3
    );
    text += "[med1]\nclass = II_MEDKI\ninv_grid_x = 2\ninv_grid_y = 2\ninv_weight = 0.2\ncost = 150\neat_health = 0.3\n";
    text += "[ammo0]\nclass = AMMO_S\ninv_grid_x = 3\ninv_grid_width = 2\ninv_weight = 0.3\ncost = 60\nbox_size = 20\n";
    text += &format!(
        "[gun0]\nclass = WP_PM\ninv_grid_x = 6\ninv_grid_width = 2\ninv_weight = 1\ncost = 400\nslot = 1\nrpm = 300\nammo_mag_size = 8\nhit_power = 0.3\nammo_class = ammo0\nfire_modes = 1, -1\nzoom_enabled = true\n{}zoom_rotate_time = 0.{}\n",
        if (h >> 8) % 4 == 0 {
            ""
        } else {
            "scope_status = 1\nscope_texture = scope_a\n"
        },
        (h >> 10) % 10
    );
    text += &format!(
        "[gun1]\nclass = WP_AK74\ninv_grid_x = 8\ninv_grid_width = 5\ninv_grid_height = 2\ninv_weight = 3\ncost = 2500\nslot = 2\nrpm = 600\nammo_mag_size = 30\nhit_power = 0.5\nammo_class = ammo0\nzoom_enabled = true\nscope_status = 1\nscope_texture = {}\n",
        match (h >> 14) % 3 {
            0 => "scope_b",
            1 => "wpn\\crosshair",
            _ => "scope_a",
        }
    );
    text += "[suit]\nclass = E_STLK\ninv_grid_x = 14\ninv_grid_width = 2\ninv_grid_height = 3\ninv_weight = 4\ncost = 3000\nslot = 6\n";
    text += "[knife]\nclass = WP_KNIFE\ninv_grid_x = 17\nslot = 0\nrpm = 100\nhit_power = 1.0\nfire_distance = 2\nzoom_enabled = true\n";
    text += "[heavy]\nclass = II_DOC\ninv_grid_x = 21\ninv_weight = 30\n";
    let read_config = |_: &str| -> Option<String> { None };
    seed_game_random(seed);
    let ctx = UiContext::new_shared();
    load_ui(&ctx, &dump_window_files_with(more), 1024.0, 768.0);
    let out = Rc::new(RefCell::new(
        format!(
            "files {:08x} {:08x} {} {}\n",
            crc32(&to_game_bytes(&format!("{}{}", xml_msgs, xml_scopes))),
            crc32(&to_game_bytes(&text)),
            gf,
            gm
        )
        .into_bytes(),
    ));
    dump_game_ui_of(&ctx, &parse_made_up(&text), &read_config, &next, &out, 300);

    out.borrow().clone()
}

// ---- The weather ----

fn v3(v: &WeatherVec3) -> String {
    format!("{} {} {}", bits(v.x), bits(v.y), bits(v.z))
}

fn dump_weather_key(k: &WeatherKey, out: &mut Vec<u8>) {
    out.extend_from_slice(
        format!(
            "hour {} sun {} hemi {} ambient {} sky {} fog {} {} {} far {} rain {} turn {} {} clouds {} {} {} {} azimuth {}{}{} [",
            bits(k.time),
            v3(&k.sun_color),
            v3(&k.hemi_color),
            v3(&k.ambient_color),
            v3(&k.sky_color),
            v3(&k.fog_color),
            bits(k.fog_density),
            bits(k.fog_distance),
            bits(k.far_plane),
            bits(k.rain_density),
            bits(k.sky_rotation),
            bits(k.clouds_rotation),
            bits(k.clouds_color.x),
            bits(k.clouds_color.y),
            bits(k.clouds_color.z),
            bits(k.clouds_color.w),
            bits(k.sun_azimuth),
            if k.own_sun_dir { " own " } else { " dynamic " },
            v3(&k.sun_dir)
        )
        .as_bytes(),
    );
    escape(&k.sky_texture, out);
    out.extend_from_slice(b"] [");
    escape(&k.clouds_texture, out);
    out.extend_from_slice(b"] [");
    escape(&k.ambient, out);
    out.extend_from_slice(b"]\n");
}

fn dump_weather_mix(m: &WeatherMix, out: &mut Vec<u8>) {
    out.extend_from_slice(
        format!(
            "mix {} sun {} {} hemi {} ambient {} sky {} fog {} {} {} {} {} far {} rain {} turn {} {} clouds {} {} {} {} azimuth {} blend {}",
            bits(m.time),
            v3(&m.sun_color),
            v3(&m.sun_dir),
            v3(&m.hemi_color),
            v3(&m.ambient_color),
            v3(&m.sky_color),
            v3(&m.fog_color),
            bits(m.fog_density),
            bits(m.fog_distance),
            bits(m.fog_near),
            bits(m.fog_far),
            bits(m.far_plane),
            bits(m.rain_density),
            bits(m.sky_rotation),
            bits(m.clouds_rotation),
            bits(m.clouds_color.x),
            bits(m.clouds_color.y),
            bits(m.clouds_color.z),
            bits(m.clouds_color.w),
            bits(m.sun_azimuth),
            bits(m.blend)
        )
        .as_bytes(),
    );
    for text in [
        &m.sky_texture[0],
        &m.sky_texture[1],
        &m.clouds_texture[0],
        &m.clouds_texture[1],
        &m.ambient,
    ] {
        out.extend_from_slice(b" [");
        escape(text, out);
        out.push(b']');
    }
    out.push(b'\n');
}

/// A config folder's weathers as the game uses them: every weather's hours, the
/// blend through a day and a half of each (changing over from one weather to
/// the next, at once or as the hours pass), the dynamic weather's chances, the
/// ambient sets the hours name, and the game clock.
fn dump_weather_folder(config_dir: &str) -> Vec<u8> {
    let configs = WeatherConfigs::new(config_dir);
    let names = configs.names();
    let mut out = format!("weathers {}\n", names.len()).into_bytes();
    let mut cycle = WeatherCycle::default();
    dump_weather_mix(&cycle.evaluate(1234.0), &mut out);
    let mut ambients: Vec<String> = Vec::new();
    let mut seconds = 0i32;
    for (i, name) in names.iter().enumerate() {
        // Every second one asked for in capitals.
        let asked = if i % 2 == 1 {
            name.to_ascii_uppercase()
        } else {
            name.clone()
        };
        let keys = configs.load(&asked);
        out.extend_from_slice(b"weather ");
        escape(name, &mut out);
        out.extend_from_slice(format!(" hours {}\n", keys.len()).as_bytes());
        for key in &keys {
            dump_weather_key(key, &mut out);
            if !ambients.contains(&key.ambient) {
                ambients.push(key.ambient.clone());
            }
        }
        if keys.is_empty() {
            continue;
        }
        cycle.set_weather(name, keys, i % 3 == 0);
        out.extend_from_slice(b"now ");
        escape(cycle.name(), &mut out);
        out.extend_from_slice(
            format!(
                " {} {}\n",
                if cycle.has_weather() { "set" } else { "unset" },
                cycle.keys().len()
            )
            .as_bytes(),
        );
        for _ in 0..76 {
            dump_weather_mix(&cycle.evaluate(seconds as f32), &mut out);
            seconds = (seconds + 1700) % 86400;
        }
        if i % 4 == 1 {
            cycle.invalidate();
        }
    }
    let graph = configs.dynamic_weather_graph();
    out.extend_from_slice(format!("chances {}\n", graph.len()).as_bytes());
    for (name, chance) in &graph {
        out.extend_from_slice(b"chance ");
        escape(name, &mut out);
        out.extend_from_slice(format!(" {}\n", bits(*chance)).as_bytes());
    }
    for random in [0.0f32, 0.25, 0.5, 0.75, 0.999] {
        out.extend_from_slice(b"pick ");
        escape(
            pick_dynamic_weather(&graph, random).unwrap_or("(none)"),
            &mut out,
        );
        out.push(b'\n');
    }
    ambients.push("no_such_ambient".to_string());
    for ambient in &ambients {
        let channels = configs.ambient_channels(ambient);
        out.extend_from_slice(b"ambient [");
        escape(ambient, &mut out);
        out.extend_from_slice(format!("] channels {}\n", channels.len()).as_bytes());
        for channel in &channels {
            out.extend_from_slice(
                format!(
                    "channel {} {}",
                    bits(channel.min_distance),
                    bits(channel.max_distance)
                )
                .as_bytes(),
            );
            for period in channel.period {
                out.extend_from_slice(format!(" {period}").as_bytes());
            }
            for sound in &channel.sounds {
                out.extend_from_slice(b" [");
                escape(sound, &mut out);
                out.push(b']');
            }
            out.push(b'\n');
        }
    }
    let clock = configs.clock();
    out.extend_from_slice(
        format!(
            "clock {} {}\n",
            bits(clock.time_factor),
            bits(clock.start_time)
        )
        .as_bytes(),
    );
    out
}

/// A game folder's weathers: its configs folder ("configs", or "config" in
/// Shadow of Chernobyl), or the folder itself.
fn dump_weather_of(folder: &str) -> Vec<u8> {
    for name in ["configs", "config"] {
        if Path::new(folder).join(name).is_dir() {
            return dump_weather_folder(&format!("{folder}/{name}"));
        }
    }
    dump_weather_folder(folder)
}

fn dump_weather_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    // A number as a config has it: so many thousandths, written out.
    let number = |thousandths: i32| {
        let whole = thousandths.abs();
        format!(
            "{}{}.{:03}",
            if thousandths < 0 { "-" } else { "" },
            whole / 1000,
            whole % 1000
        )
    };
    let sane = |scale: f32| ((next() % 4001) as i32 - 2000) as f32 / scale;
    let mut out = Vec::new();

    // What needs no configs: times, directions, the sun, the weight between two
    // hours.
    const TIMES: [&str; 20] = [
        "9:00:00",
        "21:30",
        "sky",
        "1:2:3:4",
        "",
        "12",
        "7:5",
        "07:05:09",
        "24:00:00",
        "1:60:61",
        "a:1",
        "1:b",
        "1:2:c",
        ":",
        "1::2",
        "::",
        " 9:00",
        "9:00 ",
        "-1:00",
        "0012:0034:0056",
    ];
    for text in TIMES {
        out.extend_from_slice(
            format!(
                "time [{text}] {}\n",
                parse_game_time(text).map_or("no".to_string(), bits)
            )
            .as_bytes(),
        );
    }
    for _ in 0..20 {
        let heading = sane(100.0);
        let pitch = sane(100.0);
        out.extend_from_slice(
            format!("direction {}\n", v3(&direction_from_hp(heading, pitch))).as_bytes(),
        );
    }
    for i in 0..200 {
        let whole = (next() % 86400) as f32;
        let time = whole + (next() % 8) as f32 / 8.0;
        let azimuth = (next() % 6284) as f32 / 1000.0;
        let (sun, blend) = dynamic_sun_direction(time, if i % 4 == 0 { 0.0 } else { azimuth });
        out.extend_from_slice(format!("sun {} {}\n", v3(&sun), bits(blend)).as_bytes());
    }
    const MOMENTS: [f32; 8] = [
        0.0, 3600.0, 43200.0, 43200.5, 82800.0, 86399.0, 86400.0, 1700.0,
    ];
    for _ in 0..100 {
        let base = MOMENTS[(next() % 8) as usize];
        let val = base + (next() % 3000) as f32;
        let from = MOMENTS[(next() % 8) as usize];
        let to = MOMENTS[(next() % 8) as usize];
        out.extend_from_slice(
            format!(
                "weight {} hour {}\n",
                bits(weather_time_weight(val, from, to)),
                if weather_hour_changed(val, to) {
                    "yes"
                } else {
                    "no"
                }
            )
            .as_bytes(),
        );
    }
    {
        let mut graph: Vec<(String, f32)> = Vec::new();
        let count = next() % 6;
        for state in ["a", "b", "c", "d", "e"].into_iter().take(count as usize) {
            graph.push((state.to_string(), ((next() % 12) as i32 - 2) as f32 / 10.0));
        }
        for _ in 0..12 {
            let pick = pick_dynamic_weather(&graph, (next() % 1001) as f32 / 1000.0);
            out.extend_from_slice(format!("pick {}\n", pick.unwrap_or("(none)")).as_bytes());
        }
    }

    // A config folder, in Call of Pripyat's style or the older games'.
    let root = scratch_folder(&format!("weather-{seed}"));
    let older = next() % 2 == 0;
    let configs = root.join(if older { "config" } else { "configs" });

    let colour = || {
        let r = number((next() % 1500) as i32);
        let g = number((next() % 1500) as i32);
        let b = number((next() % 1500) as i32);
        format!("{r}, {g},{b}")
    };
    // An hour's lines. Most are there most of the time; some come without a value,
    // some with too few numbers or too many.
    let hour_lines = |old: bool| {
        let mut text = String::new();
        let mut line = |name: &str, value: &str| {
            match next() % 16 {
                0 => {} // Not there.
                1 => text += &format!("{name}\n"),
                2 => text += &format!("{name} =\n"),
                _ => text += &format!("{name} = {value}\n"),
            }
        };
        const AMBIENT_SETS: [&str; 4] = ["day", "Night", "amb_own", "none_such"];
        line(
            if old { "env_ambient" } else { "ambient" },
            AMBIENT_SETS[(next() % 4) as usize],
        );
        let mut value = colour();
        line(if old { "ambient" } else { "ambient_color" }, &value);
        // `clouds_color` with three numbers, four, or the five the game wants.
        let clouds = next() % 4;
        value = colour();
        if clouds >= 1 {
            value += &format!(", {}", number((next() % 1000) as i32));
        }
        if clouds >= 2 {
            value += &format!(", {}", number((next() % 3000) as i32));
        }
        line("clouds_color", &value);
        line("clouds_texture", "sky\\sky_oblaka");
        line("far_plane", &number((100_000 + next() % 900_000) as i32));
        value = colour();
        line("fog_color", &value);
        line("fog_density", &number((next() % 1000) as i32));
        line(
            "fog_distance",
            &number((50_000 + next() % 2_000_000) as i32),
        );
        let hemisphere = next() % 3 == 0;
        value = format!("{}, 1.0", colour());
        line(
            if hemisphere {
                "hemisphere_color"
            } else {
                "hemi_color"
            },
            &value,
        );
        line("rain_density", &number((next() % 1600) as i32 - 300));
        value = colour();
        line("sky_color", &value);
        line("sky_rotation", &number((next() % 360_000) as i32));
        if next() % 3 == 0 {
            line("clouds_rotation", &number((next() % 360_000) as i32));
        }
        line("sky_texture", &format!("sky\\sky_{}_cube", next() % 20));
        value = colour();
        line("sun_color", &value);
        let sun = next() % 4;
        if sun == 0 || (old && sun != 1) {
            value = number(-((next() % 90_000) as i32));
            value += &format!(", {}", number((next() % 360_000) as i32));
            line("sun_dir", &value);
        } else if sun != 1 {
            line("sun_altitude", &number(-((next() % 90_000) as i32)));
            line("sun_longitude", &number((next() % 360_000) as i32));
        }
        if next() % 2 == 0 {
            line("sun_azimuth", &number((next() % 440_000) as i32 - 40_000));
        }
        text
    };
    const HOURS: [&str; 12] = [
        "00:00:00",
        "03:00:00",
        "06:00:00",
        "9:30",
        "12:00:00",
        "15:00:00",
        "18:00:00",
        "21:00:00",
        "23:59:59",
        "bad",
        "12:00:00:00",
        "07:07",
    ];
    // The sets the hours name (one has no channels, one names one there is not),
    // and the channels: distances, periods and sounds in every form.
    let ambient_files = |list_line: &str| -> (String, String) {
        let mut sets =
            format!("[day]\n{list_line} = ch_a, ch_b , ch_missing\n[night]\n{list_line} =\n");
        if next() % 2 == 0 {
            sets += "[amb_own]\nsounds = ambient\\own_1,ambient\\own_2\nsound_dist = 60, 15\nsound_period = 4, 9\n";
        } else {
            sets += &format!("[amb_own]\n{list_line} = ch_b\nsounds = not\\read\n");
        }
        let mut channel_text = String::new();
        for name in ["ch_a", "ch_b"] {
            channel_text += &format!("[{name}]\n");
            let distances = next() % 3;
            if distances != 1 {
                channel_text += &format!("sound_dist = {}", number((next() % 90_000) as i32));
                channel_text += &format!(", {}\n", number((next() % 90_000) as i32));
            }
            if distances != 0 {
                channel_text += &format!("min_distance = {}", number((next() % 30_000) as i32));
                channel_text += &format!(
                    "\nmax_distance = {}\n",
                    number((30_000 + next() % 60_000) as i32)
                );
            }
            // `sound_period` with two numbers (Shadow of Chernobyl), four, three, or not
            // there.
            let periods = next() % 4;
            if periods != 3 {
                channel_text += &format!("sound_period = {}", next() % 20);
                for _ in 0..[1, 3, 2][periods as usize] {
                    channel_text += &format!(", {}", next() % 20);
                }
                channel_text += "\n";
            }
            for k in 0..4 {
                if next() % 2 == 0 {
                    channel_text += &format!("period{k} = {}\n", next() % 30_000);
                }
            }
            channel_text += [
                "sounds =\n",
                "sounds = ambient\\one\n",
                "sounds = ambient\\a, ambient\\b,, ambient\\c ,\n",
                "",
            ][(next() % 4) as usize];
        }
        (sets, channel_text)
    };
    const CLOCKS: [&str; 5] = ["09:00:00", "6:30", "soon", "23:59:59", "0:0:0"];
    if next() % 6 != 0 {
        let factor = number((next() % 30_000) as i32);
        write_made_up(
            &configs.join("alife.ltx"),
            format!(
                "[alife]\ntime_factor = {factor} ; the clock\nstart_time = {}\n",
                CLOCKS[(next() % 5) as usize]
            )
            .as_bytes(),
        );
    }
    if !older {
        for name in [
            "default_clear",
            "default_cloudy",
            "Clear",
            "foggy",
            "Mixed_Case",
            "x.y",
            "ltx",
        ] {
            if next() % 3 == 0 {
                continue;
            }
            let mut text = String::new();
            for hour in HOURS {
                if next() % 3 != 0 {
                    let lines = hour_lines(false);
                    text += &format!("[{hour}]\n{lines}");
                }
            }
            let ending = if next() % 5 == 0 { ".LTX" } else { ".ltx" };
            write_made_up(
                &configs
                    .join("environment")
                    .join("weathers")
                    .join(format!("{name}{ending}")),
                text.as_bytes(),
            );
        }
        write_made_up(
            &configs
                .join("environment")
                .join("weathers")
                .join("notes.txt"),
            b"[00:00:00]\nfar_plane = 1\n",
        );
        let (sets, channel_text) = ambient_files("sound_channels");
        write_made_up(
            &configs.join("environment").join("ambients.ltx"),
            sets.as_bytes(),
        );
        write_made_up(
            &configs.join("environment").join("sound_channels.ltx"),
            channel_text.as_bytes(),
        );
        if next() % 4 != 0 {
            let cloudy = number((next() % 1000) as i32);
            let dotted = number((next() % 1000) as i32);
            write_made_up(
                &configs.join("environment").join("dynamic_weather_graphs.ltx"),
                format!("[dynamic_default]\nclear = 0.4\ncloudy = {cloudy}\nfoggy = 0.2\nnothing = 0.1\nmixed_case\nx.y = {dotted}\n[dynamic_other]\nclear = 1\n").as_bytes(),
            );
        }
        // The older games' list, which is not read when there are weathers of the new
        // kind.
        if next() % 2 == 0 {
            write_made_up(&configs.join("weathers").join("environment.ltx"), b"[weathers]\nold_one = sect_old\n[sect_old]\n00:00:00 = old_hour\n[old_hour]\nfar_plane = 5\n");
        }
    } else {
        let text = "#include \"weather_*.ltx\"\n[weathers]\ndefault = sect_default\nFoggy = sect_foggy\nnovalue\nbroken = no_such_section\n";
        let mut cycles = String::new();
        let mut sections = String::new();
        let mut made = 0;
        for cycle in ["sect_default", "sect_foggy"] {
            cycles += &format!("[{cycle}]\n");
            for hour in HOURS {
                let chance = next() % 8;
                if chance < 2 {
                    continue;
                }
                if chance == 2 {
                    cycles += &format!("{hour} = no_such_hour\n");
                    continue;
                }
                if chance == 3 {
                    cycles += &format!("{hour}\n");
                    continue;
                }
                let name = format!("hour_{made}");
                made += 1;
                cycles += &format!("{hour} = {name}\n");
                let inherits = made > 1 && next() % 4 == 0;
                let lines = hour_lines(true);
                sections += &format!("[{name}]{}\n{lines}", if inherits { ":hour_0" } else { "" });
            }
        }
        let (sets, channel_text) = ambient_files("snd_channels");
        write_made_up(
            &configs.join("weathers").join("environment.ltx"),
            format!("{text}{sets}").as_bytes(),
        );
        write_made_up(
            &configs.join("weathers").join("weather_default.ltx"),
            format!("{cycles}{sections}").as_bytes(),
        );
        write_made_up(
            &configs.join("weathers").join("weather_sounds.ltx"),
            channel_text.as_bytes(),
        );
    }
    let ending = next() % 3;
    if next() % 2 == 0 {
        out.extend_from_slice(&dump_weather_of(&path_to_utf8(&root)));
    } else {
        out.extend_from_slice(&dump_weather_folder(&format!(
            "{}{}",
            path_to_utf8(&configs),
            ["/", "\\", ""][ending as usize]
        )));
    }
    let _ = std::fs::remove_dir_all(&root);
    out
}

// ---- The action planner ----

/// The properties as the world has them, and what the evaluators and actions
/// were asked to do, in order.
#[derive(Default)]
struct PlanWorld {
    values: RefCell<Vec<bool>>,
    log: RefCell<String>,
}

struct DumpEvaluator {
    world: Rc<PlanWorld>,
    property: usize,
    id: u32,
    kind: u32,
    fail_at: i32,
    calls: i32,
}

impl PlannerEvaluator for DumpEvaluator {
    fn evaluate(&mut self) -> Result<bool, String> {
        self.calls += 1;
        if self.kind == 3 && self.calls == self.fail_at {
            self.world
                .log
                .borrow_mut()
                .push_str(&format!("x{} ", self.id));
            return Err(format!("evaluator {} failed", self.id));
        }
        let mut value = self.world.values.borrow()[self.property];
        if self.kind == 2 && (self.calls / 5) % 2 == 1 {
            value = !value; // One that changes its mind every five askings.
        }
        self.world.log.borrow_mut().push_str(&format!(
            "e{}{}",
            self.id,
            if value { "+ " } else { "- " }
        ));
        Ok(value)
    }
}

struct DumpAction {
    world: Rc<PlanWorld>,
    id: u32,
    odd: bool,
    works: bool,
    /// What it makes of the world when it works.
    does: Vec<(usize, bool)>,
}

impl ActionBehaviour for DumpAction {
    fn weight(&self, set: u16, to: &WorldState, from: &WorldState) -> u16 {
        if self.odd {
            set + ((to.properties().len() + 2 * from.properties().len()) % 3) as u16
        } else {
            set
        }
    }
    fn initialize(&mut self) -> Result<(), String> {
        self.world
            .log
            .borrow_mut()
            .push_str(&format!("+{} ", self.id));
        Ok(())
    }
    fn execute(&mut self) -> Result<(), String> {
        self.world
            .log
            .borrow_mut()
            .push_str(&format!("!{} ", self.id));
        if self.works {
            for &(property, value) in &self.does {
                self.world.values.borrow_mut()[property] = value;
            }
        }
        Ok(())
    }
    fn finalize(&mut self) -> Result<(), String> {
        self.world
            .log
            .borrow_mut()
            .push_str(&format!("-{} ", self.id));
        Ok(())
    }
}

fn dump_planner_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let world = Rc::new(PlanWorld::default());
    let mut planner = ActionPlanner::new();
    let missing = world.clone();
    planner.missing_evaluator = Some(Box::new(move |condition| {
        missing.log.borrow_mut().push_str(&format!("?{condition} "))
    }));
    planner.reset();

    // Now and then a problem too large to search through, which no plan solves.
    let big = next() % 20 == 0;
    let properties = if big { 16 } else { 4 + next() % 6 };
    let property_id = |k: u32| 1 + k * 3;
    let make_evaluator = |k: u32, kind: u32| -> Box<dyn PlannerEvaluator> {
        let fail_at = if kind == 3 {
            4 + (next() % 30) as i32
        } else {
            0
        };
        Box::new(DumpEvaluator {
            world: world.clone(),
            property: k as usize,
            id: property_id(k),
            kind,
            fail_at,
            calls: 0,
        })
    };
    for k in 0..properties {
        let value = next() % 2 == 0;
        world.values.borrow_mut().push(value);
        let kind = next() % 16;
        if kind >= 2 {
            // Kinds 0 and 1 leave the property with nothing to evaluate it.
            let _ = planner.add_evaluator(property_id(k), make_evaluator(k, kind));
        }
    }
    let make_action = |index: u32, id: u32| -> PlannerAction {
        let mut conditions = Vec::new();
        for _ in 0..if big { 0 } else { next() % 3 } {
            let k = next() % properties;
            conditions.push(WorldProperty::new(property_id(k), next() % 2 == 0));
        }
        let mut does = Vec::new();
        for _ in 0..if big { 1 } else { 1 + next() % 3 } {
            let k = if big {
                index % properties
            } else {
                next() % properties
            };
            let value = next() % 2 == 0;
            does.push((k as usize, value));
        }
        let weight = (1 + next() % 4) as u16;
        let odd = next() % 5 == 0;
        let works = next() % 2 == 0;
        let effects: Vec<WorldProperty> = does
            .iter()
            .map(|&(k, value)| WorldProperty::new(property_id(k as u32), value))
            .collect();
        let mut action = PlannerAction::new(Box::new(DumpAction {
            world: world.clone(),
            id,
            odd,
            works,
            does,
        }));
        for condition in conditions {
            action.add_condition(condition);
        }
        for effect in effects {
            action.add_effect(effect);
        }
        action.set_weight(weight);
        action
    };
    let actions = if big { 40 } else { 6 + next() % 10 };
    for i in 0..actions {
        let _ = planner.add_action(10 + i * 7, make_action(i, 10 + i * 7));
    }
    let make_target = |count: u32| {
        let mut target = WorldState::default();
        for _ in 0..count {
            // Mostly something the world is not, so that there is something to plan.
            let k = next() % properties;
            let is = world.values.borrow()[k as usize];
            target.add(WorldProperty::new(
                property_id(k),
                if next() % 4 == 0 { is } else { !is },
            ));
        }
        if big {
            target.add(WorldProperty::new(9999, true));
        }
        target
    };
    let count = 1 + next() % 3;
    planner.set_target(&make_target(count));

    let mut out = format!(
        "{} properties {properties} actions {actions}\n",
        if big { "big" } else { "small" }
    );
    for _ in 0..if big { 3 } else { 30 } {
        let op = next() % 24;
        let mut said = String::new();
        let mut step = || -> Result<(), String> {
            match op {
                12 => {
                    let k = (next() % properties) as usize;
                    let mut values = world.values.borrow_mut();
                    values[k] = !values[k];
                }
                13 => {
                    let count = next() % 3;
                    planner.set_target(&make_target(count));
                }
                14 => {
                    planner.remove_action(10 + (next() % (actions + 2)) * 7);
                }
                15 => {
                    let index = next() % (actions + 4);
                    if planner
                        .add_action(10 + index * 7, make_action(index, 10 + index * 7))
                        .is_err()
                    {
                        said = "taken".to_string();
                    }
                }
                16 => {
                    planner.remove_evaluator(property_id(next() % properties));
                }
                17 => {
                    let k = next() % properties;
                    if planner
                        .add_evaluator(property_id(k), make_evaluator(k, 4))
                        .is_err()
                    {
                        said = "taken".to_string();
                    }
                }
                18 => planner.finalize()?,
                19 => planner.reset(),
                20 => {
                    let id = 10 + (next() % actions) * 7;
                    let weight = (1 + next() % 6) as u16;
                    if let Some(action) = planner.action_mut(id) {
                        action.set_weight(weight);
                    }
                }
                21 => {
                    let id = next() % 5;
                    planner.storage.set(id, next() % 2 == 0);
                }
                22 if next() % 4 == 0 => planner.clear(),
                23 => {
                    said = if planner.actual()? {
                        "actual"
                    } else {
                        "not actual"
                    }
                    .to_string()
                }
                _ => planner.update()?,
            }
            Ok(())
        };
        if let Err(error) = step() {
            said = format!("threw {error}");
        }
        out += &format!("step {op} {said} | plan");
        for id in planner.solution() {
            out += &format!(" {id}");
        }
        out += &format!(
            " | {}{} | running {}{} | world",
            if planner.failed() { "failed" } else { "found" },
            if planner.solution_changed() {
                " changed"
            } else {
                " kept"
            },
            planner.current_action_id(),
            if planner.initialized() {
                " started"
            } else {
                " idle"
            }
        );
        for p in planner.current().properties() {
            out += &format!(" {}{}", p.condition, if p.value { "+" } else { "-" });
        }
        out += " | target";
        for p in planner.target().properties() {
            out += &format!(" {}{}", p.condition, if p.value { "+" } else { "-" });
        }
        out += &format!(
            " | actions {} evaluators {} | stored",
            planner.actions().len(),
            planner.evaluator_ids().count()
        );
        for id in 0..5 {
            out += if !planner.storage.has(id) {
                " ."
            } else if planner.storage.get(id) {
                " +"
            } else {
                " -"
            };
        }
        let log = world.log.take();
        out += &format!(
            " | log {:08x} {} {}\n",
            crc32(log.as_bytes()),
            log.len(),
            &log[..log.len().min(160)]
        );
    }
    out.into_bytes()
}

// ---- Particles ----

/// A float's bits for a comparison; every not-a-number as one (which of them an
/// operation gives is the processor's business, not the simulation's).
fn add_number(to: &mut Vec<u8>, v: f32) {
    if v.is_nan() {
        add_u32(to, 0x7FC0_0000);
    } else {
        add_f32(to, v);
    }
}

fn add_pvec(to: &mut Vec<u8>, v: PVec) {
    add_number(to, v.x);
    add_number(to, v.y);
    add_number(to, v.z);
}

fn actions_crc(actions: &[PAction]) -> String {
    let mut all = Vec::new();
    for a in actions {
        add_u32(&mut all, a.kind);
        add_u32(&mut all, a.flags);
        add_u32(&mut all, a.u);
        for f in a.f {
            add_f32(&mut all, f);
        }
        for v in a.vec {
            for f in [v.x, v.y, v.z] {
                add_f32(&mut all, f);
            }
        }
        for d in a.domain {
            add_u32(&mut all, d.kind);
            for v in [d.p1, d.p2, d.u, d.v] {
                for f in [v.x, v.y, v.z] {
                    add_f32(&mut all, f);
                }
            }
            for f in [d.radius1, d.radius2, d.radius1_sqr, d.radius2_sqr] {
                add_f32(&mut all, f);
            }
        }
    }
    crc_of(&all)
}

/// A particle library: every effect and group as read, the noise, and each of
/// them played for 36 frames of uneven length (moved on the way, stopped, some
/// started again) over a floor to collide with: how many particles there were
/// and a CRC over every particle of every frame.
fn dump_particle_library(lib: &ParticleLibrary, out: &mut Vec<u8>) {
    out.extend_from_slice(
        format!(
            "effects {} groups {}\n",
            lib.effect_count(),
            lib.group_count()
        )
        .as_bytes(),
    );
    for i in 0..lib.effect_count() {
        let e = lib.effect_at(i);
        out.extend_from_slice(b"effect ");
        escape(&e.name, out);
        out.extend_from_slice(format!(" flags {} max {} [", e.flags, e.max_particles).as_bytes());
        escape(&e.shader, out);
        out.extend_from_slice(b"] [");
        escape(&e.texture, out);
        out.extend_from_slice(
            format!(
                "] frames {} {} {} {} {} limit {} collide {} {} {} scale {} turn {} actions {} {} at {}\n",
                bits(e.frame_size[0]),
                bits(e.frame_size[1]),
                e.frame_dim_x,
                e.frame_count,
                bits(e.frame_speed),
                bits(e.time_limit),
                bits(e.collide_one_minus_friction),
                bits(e.collide_resilience),
                bits(e.collide_sqr_cutoff),
                bits3(&e.velocity_scale),
                bits3(&e.ap_default_rotation),
                e.actions.len(),
                actions_crc(&e.actions),
                lib.index_of(e).map_or("nowhere".to_string(), |at| at.to_string())
            )
            .as_bytes(),
        );
    }
    for i in 0..lib.group_count() {
        let g = lib.group_at(i);
        out.extend_from_slice(b"group ");
        escape(&g.name, out);
        out.extend_from_slice(
            format!(
                " flags {} limit {} items {}\n",
                g.flags,
                bits(g.time_limit),
                g.items.len()
            )
            .as_bytes(),
        );
        for item in &g.items {
            out.extend_from_slice(b"item");
            for name in [
                &item.effect,
                &item.on_play_child,
                &item.on_birth_child,
                &item.on_dead_child,
            ] {
                out.extend_from_slice(b" [");
                escape(name, out);
                out.push(b']');
            }
            out.extend_from_slice(
                format!(
                    " {} {} {}\n",
                    bits(item.time0),
                    bits(item.time1),
                    item.flags
                )
                .as_bytes(),
            );
        }
    }

    // Every group, then every effect, played.
    const TURNS: [[f32; 9]; 4] = [
        [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0],
        [-1.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 1.0],
    ];
    const FRAMES: [u32; 8] = [33, 16, 50, 100, 7, 66, 33, 20];
    let count = lib.group_count() + lib.effect_count();
    for n in 0..count {
        let is_group = n < lib.group_count();
        let mut name = if is_group {
            lib.group_at(n).name.clone()
        } else {
            lib.effect_at(n - lib.group_count()).name.clone()
        };
        if n % 3 == 1 {
            // Asked for in capitals and with the other slash.
            name = name.replace('\\', "/").to_ascii_uppercase();
        }
        let seed = particle_hash(n as u32 + 1);
        let state = Cell::new(seed);
        let next = || {
            state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
            state.get() >> 8
        };
        let sane = |scale: f32| ((next() % 401) as i32 - 200) as f32 / scale;
        // The height of a floor a metre under where the player was last put, facing up.
        let floor_y = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let put = |player: &mut ParticlePlayer| {
            let turn = TURNS[(next() % 4) as usize];
            let mut m = [
                turn[0], turn[1], turn[2], 0.0, turn[3], turn[4], turn[5], 0.0, turn[6], turn[7],
                turn[8], 0.0, 0.0, 0.0, 0.0, 1.0,
            ];
            m[12] = sane(8.0);
            m[13] = sane(8.0);
            m[14] = sane(8.0);
            let x = sane(32.0);
            let y = sane(32.0);
            let z = sane(32.0);
            floor_y.store(
                (m[13] - 1.0).to_bits(),
                std::sync::atomic::Ordering::Relaxed,
            );
            player.update_parent(&m, PVec::new(x, y, z));
        };
        let mut player = ParticlePlayer::new();
        if !player.create(lib, &name, seed) {
            out.extend_from_slice(b"play ");
            escape(&name, out);
            out.extend_from_slice(b" none\n");
            continue;
        }
        let floor = floor_y.clone();
        player.set_ray_pick(Some(Arc::new(move |start: PVec, dir: PVec, range: f32| {
            if dir.y.is_nan() || dir.y >= 0.0 {
                return None;
            }
            let t = (f32::from_bits(floor.load(std::sync::atomic::Ordering::Relaxed)) - start.y)
                / dir.y;
            if t.is_nan() || t < 0.0 || t > range {
                return None;
            }
            Some((t, PVec::new(0.0, 1.0, 0.0)))
        })));
        put(&mut player);
        player.play();
        let mut crc = 0u32;
        let (mut peak, mut sum) = (0usize, 0usize);
        for frame in 0..36 {
            if frame == 12 {
                put(&mut player);
            }
            if frame == 24 {
                player.stop(true);
            }
            if frame == 31 {
                match next() % 3 {
                    0 => player.stop(false),
                    1 => player.play(),
                    _ => {}
                }
            }
            player.on_frame(FRAMES[(next() % 8) as usize]);
            let mut all = Vec::new();
            add_u32(&mut all, crc);
            add_u32(&mut all, player.is_playing() as u32);
            let mut particles = 0usize;
            player.for_each_effect(&mut |effect, item| {
                add_u32(&mut all, item as u32);
                add_u32(&mut all, effect.seed());
                add_u32(&mut all, effect.step_count());
                add_u32(&mut all, effect.is_playing() as u32);
                add_u32(&mut all, effect.particles().len() as u32);
                particles += effect.particles().len();
                for p in effect.particles() {
                    add_number(&mut all, p.rot);
                    add_pvec(&mut all, p.pos);
                    add_pvec(&mut all, p.pos_b);
                    add_pvec(&mut all, p.vel);
                    add_pvec(&mut all, p.size);
                    add_u32(&mut all, p.color);
                    add_number(&mut all, p.age);
                    add_u32(&mut all, u32::from(p.frame) | (u32::from(p.flags) << 16));
                    let s = effect.sprite(p);
                    add_u32(&mut all, s.mode as u32);
                    add_pvec(&mut all, s.pos);
                    add_pvec(&mut all, s.dir);
                    add_pvec(&mut all, s.t);
                    add_pvec(&mut all, s.r);
                    for f in [
                        s.rx, s.ry, s.sina, s.cosa, s.uv[0], s.uv[1], s.uv[2], s.uv[3],
                    ] {
                        add_number(&mut all, f);
                    }
                }
            });
            crc = crc32(&all);
            peak = peak.max(particles);
            sum += particles;
        }
        out.extend_from_slice(b"play ");
        escape(&name, out);
        out.extend_from_slice(
            format!(
                "{}{} peak {peak} sum {sum} {crc:08x}\n",
                if is_group { " group" } else { " effect" },
                if player.is_playing() {
                    " playing"
                } else {
                    " stopped"
                }
            )
            .as_bytes(),
        );
    }
}

fn dump_particles(path: &str) -> Vec<u8> {
    let mut lib = ParticleLibrary::default();
    lib.load(&std::fs::read(path).unwrap_or_default());
    let mut out = Vec::new();
    dump_particle_library(&lib, &mut out);
    out
}

/// A made-up particles.xr, drawn from the sequence `state` is at: effects with
/// actions of every kind over domains of every kind, groups with children, and
/// faults.
fn made_up_particles_file(state: &Cell<u32>) -> Vec<u8> {
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    fn u16(f: &mut Vec<u8>, v: u32) {
        f.extend_from_slice(&(v as u16).to_le_bytes());
    }
    fn u32(f: &mut Vec<u8>, v: u32) {
        f.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(f: &mut Vec<u8>, v: f32) {
        f.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    fn chunk(to: &mut Vec<u8>, id: u32, data: &[u8]) {
        u32(to, id);
        u32(to, data.len() as u32);
        to.extend_from_slice(data);
    }
    // Numbers a float holds exactly: a place (within six metres or so), and a small
    // amount.
    let place = || ((next() % 401) as i32 - 200) as f32 / 32.0;
    let amount = || (next() % 65) as f32 / 16.0;
    let vec = |f: &mut Vec<u8>| {
        for _ in 0..3 {
            f32(f, place());
        }
    };
    let domain = |f: &mut Vec<u8>| {
        let kind = next() % 12; // 11 is a kind there is not.
        u32(f, kind);
        for _ in 0..12 {
            f32(f, place());
        }
        let radius1 = (next() % 64) as f32 / 8.0;
        let radius2 = (next() % 32) as f32 / 8.0;
        f32(f, radius1);
        f32(f, radius2);
        f32(f, radius1 * radius1);
        f32(f, radius2 * radius2);
    };
    let amounts = |f: &mut Vec<u8>, count: usize| {
        for _ in 0..count {
            f32(f, amount());
        }
    };
    // `magnitude`, `epsilon` and `max_radius`, the last often the "no limit" of the
    // Particle System API.
    let reach = |f: &mut Vec<u8>| {
        f32(f, place());
        f32(f, amount() * 0.125);
        let endless = next() % 3 == 0;
        f32(f, if endless { 1.0e16 } else { amount() * 2.0 });
    };
    let action = |f: &mut Vec<u8>, kind: u32, soc: bool| {
        const FLAG_BITS: [u32; 8] = [0, 0, 2, 2, 1 << 29, 1 << 31, 2 | (1 << 31), 1 << 30];
        u32(f, kind);
        u32(f, FLAG_BITS[(next() % 8) as usize]);
        u32(f, kind);
        match kind {
            0 | 1 => {
                domain(f);
                amounts(f, 3);
            }
            3 => u32(f, next() % 2),
            4 => {
                for _ in 0..3 {
                    f32(f, (next() % 33) as f32 / 32.0);
                }
                f32(f, 0.0);
                f32(f, amount() * 100.0);
            }
            5 => {
                vec(f);
                amounts(f, 5);
            }
            6 | 7 | 11 => reach(f),
            8 => vec(f),
            9 => {
                vec(f);
                domain(f);
                reach(f);
            }
            10 => {
                f32(f, 0.25 + amount() * 0.5);
                u32(f, (next() % 8 == 0) as u32);
            }
            12 => {}
            13 | 29 => {
                vec(f);
                vec(f);
                reach(f);
            }
            14 | 31 => {
                vec(f);
                reach(f);
            }
            15..=17 => domain(f),
            18 => f32(f, amount() - 1.0),
            19 | 20 => {
                u32(f, next() % 2);
                domain(f);
            }
            21 => {
                for _ in 0..5 {
                    domain(f);
                }
                f32(f, amount() * 0.25); // Alpha.
                f32(f, amount() * 60.0); // Particles a second.
                f32(f, 0.0); // Age.
                f32(f, if next() % 2 == 0 { 0.0 } else { 0.25 }); // And how far off it.
                vec(f);
                f32(f, amount() * 0.25);
            }
            22 => amounts(f, 2),
            23 => {
                vec(f);
                amounts(f, 2);
                if !soc {
                    f32(f, amount() * 0.0625);
                    f32(f, 1.0);
                }
            }
            24 => {
                vec(f);
                vec(f);
            }
            25..=28 => {
                vec(f);
                amounts(f, 1);
            }
            30 => {
                f32(f, amount() + 0.0625);
                u32(f, 1 + next() % 3);
                f32(f, amount());
                f32(f, amount() * 0.0625 + 0.015625);
                vec(f);
            }
            _ => amounts(f, 2), // 2, and kinds there are not: the list does not read.
        }
    };
    let effect_count = 4 + next() % 10;
    let mut names: Vec<String> = Vec::new();
    let mut effects = Vec::new();
    for e in 0..effect_count {
        const FOLDERS: [&str; 4] = ["fx\\", "Zones/", "", "a\\b\\"];
        let name = format!("{}Effect_{e}", FOLDERS[(next() % 4) as usize]);
        names.push(name.clone());
        let soc = next() % 4 == 0;
        let fault = next() % 24;
        let mut list = Vec::new();
        let others = next() % 6;
        u32(&mut list, if fault == 1 { 300 } else { 3 + others });
        action(&mut list, 21, soc);
        for _ in 0..others {
            let kind = next() % 32;
            action(
                &mut list,
                if kind == 2 || kind == 21 {
                    if fault == 2 { 2 } else { 12 }
                } else {
                    kind
                },
                soc,
            );
        }
        action(&mut list, 12, soc);
        action(&mut list, 10, soc);
        if fault == 3 {
            let cut = 1 + (next() % 20) as usize;
            list.truncate(list.len() - cut);
        }
        if fault == 4 {
            list.push(0);
        }
        const FLAG_SETS: [u32; 12] = [
            1,
            1 | (1 << 10),
            1 | (1 << 10) | (1 << 11),
            1 | (1 << 10) | (1 << 11) | (1 << 12) | (1 << 13),
            1 | (1 << 14),
            1 | (1 << 15),
            1 | (1 << 15) | (1 << 20),
            1 | (1 << 15) | (1 << 21),
            1 | (1 << 16),
            1 | (1 << 16) | (1 << 17),
            1 | (1 << 18),
            (1 << 12) | (1 << 16) | (1 << 18) | (1 << 14),
        ];
        let flags = FLAG_SETS[(next() % 12) as usize];
        let mut body = Vec::new();
        let mut part = Vec::new();
        u16(&mut part, if fault == 5 { 2 } else { 1 });
        chunk(&mut body, 1, &part);
        if fault != 6 {
            chunk(&mut body, 2, format!("{name}\0").as_bytes());
        }
        part.clear();
        u32(&mut part, 1 + next() % 60);
        chunk(&mut body, 3, &part);
        chunk(&mut body, 4, &list);
        part.clear();
        u32(&mut part, flags);
        chunk(&mut body, 5, &part);
        if next() % 4 != 0 {
            part.clear();
            f32(&mut part, 0.25);
            f32(&mut part, 0.5);
            f32(&mut part, 0.0);
            f32(&mut part, 0.0);
            let across = if next() % 9 == 0 { 0 } else { 1 + next() % 4 };
            u32(&mut part, across);
            u32(&mut part, 1 + next() % 8);
            f32(&mut part, amount() * 8.0);
            chunk(&mut body, 6, &part);
        }
        chunk(
            &mut body,
            7,
            format!("particles\\add\0pfx\\pfx_{e}\0").as_bytes(),
        );
        part.clear();
        f32(&mut part, 0.125 + amount() * 0.25);
        chunk(&mut body, 8, &part);
        part.clear();
        f32(&mut part, amount() * 0.25);
        f32(&mut part, amount() * 0.25);
        f32(&mut part, amount());
        chunk(&mut body, 0x21, &part);
        part.clear();
        vec(&mut part);
        chunk(&mut body, 0x22, &part);
        part.clear();
        vec(&mut part);
        chunk(&mut body, 0x25, if fault == 7 { &part[..5] } else { &part });
        chunk(&mut effects, e, &body);
    }
    let group_count = 2 + next() % 5;
    let mut groups = Vec::new();
    for g in 0..group_count {
        let fault = next() % 16;
        let mut body = Vec::new();
        let mut part = Vec::new();
        u16(&mut part, if fault == 1 { 2 } else { 3 });
        chunk(&mut body, 1, &part);
        chunk(&mut body, 2, format!("Groups\\Group_{g}\0").as_bytes());
        part.clear();
        u32(&mut part, next() % 4);
        chunk(&mut body, 3, if fault == 2 { &part[..2] } else { &part });
        let items = next() % 5;
        part.clear();
        u32(&mut part, if fault == 3 { items + 2 } else { items });
        for _ in 0..items {
            // The item's effect and its three kinds of children: effects there are, mostly.
            for _ in 0..4 {
                let pick = next() % (effect_count + 3);
                if pick < effect_count {
                    part.extend_from_slice(names[pick as usize].as_bytes());
                } else if pick == effect_count {
                    part.extend_from_slice(b"no\\such_effect");
                }
                part.push(0);
            }
            f32(&mut part, amount() * 0.125);
            f32(&mut part, 0.25 + amount() * 0.5);
            const ITEM_FLAGS: [u32; 9] = [
                4,
                4 | 1,
                4 | 2,
                4 | 2 | 16,
                4 | 32,
                4 | 64,
                4 | 2 | 32 | 64,
                0,
                4 | 1 | 2 | 16 | 32 | 64,
            ];
            u32(&mut part, ITEM_FLAGS[(next() % 9) as usize]);
        }
        chunk(&mut body, 4, &part);
        if next() % 2 == 0 {
            part.clear();
            let limit = if next() % 3 == 0 { 0.0 } else { amount() * 0.5 };
            f32(&mut part, limit);
            chunk(&mut body, 5, &part);
        }
        chunk(&mut groups, g, &body);
    }
    let mut file = Vec::new();
    chunk(&mut file, 1, b"x");
    chunk(&mut file, 3, &effects);
    chunk(&mut file, 4, &groups);
    if next() % 30 == 0 {
        let keep = next() % (file.len() as u32 + 1);
        file.truncate(keep as usize);
    }
    file
}

fn dump_particle_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    // Numbers a float holds exactly: a place (within six metres or so), and a small
    // amount.
    let place = || ((next() % 401) as i32 - 200) as f32 / 32.0;
    let amount = || (next() % 65) as f32 / 16.0;
    let mut out = Vec::new();

    // What needs no library: the hashes and seeds, colours, the noise.
    for i in 0..8u32 {
        let a = next().wrapping_mul(2654435761);
        let b = next();
        let mut random = ParticleRandom::new(a, b, i, b >> 3);
        let first = random.i();
        let below = random.i_below(7);
        out.extend_from_slice(
            format!(
                "hash {} {} {} {first} {below} {}\n",
                particle_hash(a),
                particle_child_seed(a, b, i % 3, b >> 5),
                particle_item_seed(a, b % 9),
                bits(random.f())
            )
            .as_bytes(),
        );
    }
    const CHANNELS: [f32; 10] = [0.0, 1.0, 0.5, -0.25, 1.5, 0.999, 255.0, 1e20, -1e20, 0.0039];
    for _ in 0..12 {
        let a = CHANNELS[(next() % 10) as usize];
        let r = CHANNELS[(next() % 10) as usize];
        let g = CHANNELS[(next() % 10) as usize];
        let b = CHANNELS[(next() % 10) as usize];
        out.extend_from_slice(format!("colour {}\n", particle_color(a, r, g, b)).as_bytes());
    }
    {
        let mut tables = Vec::new();
        for i in 0..514 {
            add_u32(&mut tables, particle_noise_permutation()[i] as u32);
            for value in particle_noise_gradients()[i] {
                add_f32(&mut tables, value);
            }
        }
        out.extend_from_slice(format!("noise tables {}\n", crc_of(&tables)).as_bytes());
    }
    for _ in 0..40 {
        let x = place() * 5.0;
        let y = place();
        let z = place() * 0.125;
        let v = PVec::new(x, y, z);
        let frequency = amount() + 0.0625;
        let octaves = (next() % 4) as i32;
        out.extend_from_slice(
            format!(
                "noise {} {}\n",
                bits(particle_noise3(v)),
                bits(particle_fractal_sum3(v, frequency, octaves))
            )
            .as_bytes(),
        );
    }

    let file = made_up_particles_file(&state);
    let mut lib = ParticleLibrary::default();
    lib.load(&file);
    dump_particle_library(&lib, &mut out);
    out
}

/// The graphics card's records for a library: its tables, then a player built
/// for every group and effect (some freed again on the way, so that ranges are
/// used twice), commands, and a made-up piece of level to collide with and rays
/// into it.
fn dump_particle_gpu(lib: &ParticleLibrary, state: &Cell<u32>, out: &mut Vec<u8>) {
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let sane = |scale: f32| ((next() % 401) as i32 - 200) as f32 / scale;
    let tables = build_particle_tables(lib);
    {
        let (mut defs, mut actions, mut noise) = (Vec::new(), Vec::new(), Vec::new());
        for &v in &tables.defs {
            add_u32(&mut defs, v);
        }
        for &v in tables.actions.iter().flatten() {
            add_u32(&mut actions, v);
        }
        for &v in &tables.noise_perm {
            add_u32(&mut noise, v as u32);
        }
        for &v in tables.noise_grad.iter().flatten() {
            add_f32(&mut noise, v);
        }
        out.extend_from_slice(
            format!(
                "tables defs {} actions {} noise {}\n",
                crc_of(&defs),
                crc_of(&actions),
                crc_of(&noise)
            )
            .as_bytes(),
        );
    }
    let mut alloc = ParticleAllocators::default();
    let mut live: Vec<ParticlePlayerLayout> = Vec::new();
    let count = lib.group_count() + lib.effect_count() + 1;
    for n in 0..count {
        let mut name = if n < lib.group_count() {
            lib.group_at(n).name.clone()
        } else if n + 1 < count {
            lib.effect_at(n - lib.group_count()).name.clone()
        } else {
            "no such thing".to_string()
        };
        if n % 3 == 1 {
            name = name.replace('\\', "/").to_ascii_uppercase();
        }
        let mut writes = Vec::new();
        let made = build_particle_player(
            lib,
            &name,
            particle_hash(n as u32 + 7),
            &mut alloc,
            &mut writes,
        );
        let l = made.clone().unwrap_or_default();
        let (mut w, mut batches) = (Vec::new(), Vec::new());
        for write in &writes {
            add_u32(&mut w, write.buffer);
            add_u32(&mut w, write.dword);
            add_u32(&mut w, write.value);
        }
        for batch in &l.batches {
            for v in [
                batch.def,
                batch.slot_first,
                batch.slots,
                batch.item,
                batch.kind,
            ] {
                add_u32(&mut batches, v);
            }
        }
        out.extend_from_slice(b"player ");
        escape(&name, out);
        out.extend_from_slice(
            format!(
                "{}{}",
                if made.is_some() { " made " } else { " none " },
                l.player
            )
            .as_bytes(),
        );
        for v in [
            l.emitter_first,
            l.emitter_count,
            l.main_emitters,
            l.action_state_first,
            l.action_state_count,
            l.item_first,
            l.item_count,
            l.pool_first,
            l.pool_count,
            l.slot_first,
            l.slot_count,
        ] {
            out.extend_from_slice(format!(" {v}").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "{} batches {} writes {}\n",
                if l.collides { " collides" } else { " free" },
                crc_of(&batches),
                crc_of(&w)
            )
            .as_bytes(),
        );
        if let Some(made) = made {
            live.push(made);
        }
        if !live.is_empty() && next() % 3 == 0 {
            let gone = (next() as usize) % live.len();
            free_particle_player(&mut alloc, &live[gone]);
            live.remove(gone);
        }
    }
    free_particle_player(&mut alloc, &ParticlePlayerLayout::default());
    out.extend_from_slice(b"sizes");
    for ranges in [
        &alloc.players,
        &alloc.emitters,
        &alloc.action_states,
        &alloc.items,
        &alloc.pools,
        &alloc.slots,
    ] {
        out.extend_from_slice(format!(" {}", ranges.size()).as_bytes());
    }
    out.push(b'\n');

    let mut commands = Vec::new();
    for _ in 0..3 {
        let player = next() % 100;
        let ops = next() % 32;
        let ms = next() % 1000;
        let mut m = [0.0f32; 16];
        for v in &mut m {
            *v = sane(16.0);
        }
        let x = sane(8.0);
        let y = sane(8.0);
        let z = sane(8.0);
        pack_particle_command(player, ops, ms, &m, PVec::new(x, y, z), &mut commands);
    }
    let mut packed = Vec::new();
    for &v in commands.iter().flatten() {
        add_u32(&mut packed, v);
    }
    out.extend_from_slice(format!("commands {}\n", crc_of(&packed)).as_bytes());

    // Two pieces of level, the second after the first in the tables; rays into the
    // first.
    let mut collision = ParticleCollisionTables::default();
    let mut regions = [
        ParticleCollisionRegion::default(),
        ParticleCollisionRegion::default(),
    ];
    for region in &mut regions {
        const CELL_SIZES: [f32; 3] = [2.0, 0.5, 4.0];
        region.min_x = sane(16.0);
        region.min_z = sane(16.0);
        region.cell_size = CELL_SIZES[(next() % 3) as usize];
        region.dim_x = 1 + next() % 6;
        region.dim_z = 1 + next() % 6;
        let triangles = next() % 40;
        for _ in 0..triangles {
            let mut corners = [0.0f32; 9];
            for v in &mut corners {
                *v = sane(16.0);
            }
            region.triangles.push(corners);
        }
        append_collision_region(region, &mut collision);
    }
    {
        let mut all = Vec::new();
        for &v in &collision.regions {
            add_u32(&mut all, v);
        }
        for &v in collision.cells.iter().flatten() {
            add_u32(&mut all, v);
        }
        for &v in &collision.cell_tris {
            add_u32(&mut all, v);
        }
        for &v in collision.tris.iter().flatten() {
            add_f32(&mut all, v);
        }
        out.extend_from_slice(
            format!(
                "collision regions {} cells {} in cells {} corners {} {}\n",
                collision.regions.len(),
                collision.cells.len(),
                collision.cell_tris.len(),
                collision.tris.len(),
                crc_of(&all)
            )
            .as_bytes(),
        );
    }
    const WAYS: [[f32; 3]; 6] = [
        [0.0, -1.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        [0.6, -0.8, 0.0],
        [0.0, -0.6, 0.8],
    ];
    for _ in 0..60 {
        let x = sane(16.0);
        let y = sane(16.0);
        let z = sane(16.0);
        let way = WAYS[(next() % 6) as usize];
        let range = (next() % 400) as f32 / 8.0;
        match region_ray_pick(
            &regions[0],
            PVec::new(x, y, z),
            PVec::new(way[0], way[1], way[2]),
            range,
        ) {
            Some((hit, normal)) => {
                let mut n = Vec::new();
                add_pvec(&mut n, normal);
                out.extend_from_slice(format!("ray {} {}\n", bits(hit), crc_of(&n)).as_bytes());
            }
            None => out.extend_from_slice(b"ray none\n"),
        }
    }
}

/// A video (.ogm, or any Ogg file with a Theora stream): what it is, the
/// picture at each step of a play through and a little into the second, at
/// times out of order and held at the end, then with the video as its own
/// alpha; and the same file damaged in six ways (bits flipped, cut short, a
/// stretch zeroed or taken out), opened and played at made-up times.
fn dump_video(path: &str) -> Vec<u8> {
    let mut out = String::new();
    let original = std::fs::read(path).unwrap_or_default();
    fn describe(video: &TheoraVideo, out: &mut String) {
        out.push_str(&format!(
            "size {} {} surface {} {} fps {:016x} duration {}\n",
            video.width(),
            video.height(),
            video.surface_width(),
            video.surface_height(),
            video.fps().to_bits(),
            video.duration_ms()
        ));
    }
    fn step(video: &mut TheoraVideo, time: u32, looped: bool, out: &mut String) {
        let changed = video.update(time, looped);
        out.push_str(&format!(
            "at {} {} {}",
            time,
            i32::from(looped),
            i32::from(changed)
        ));
        if changed {
            out.push(' ');
            out.push_str(&crc_of(video.bgra()));
        }
        out.push('\n');
    }
    {
        let mut video = TheoraVideo::new();
        match video.open(&original) {
            Err(error) => out.push_str(&format!("error {error}\n")),
            Ok(()) => {
                out.push_str(&format!("opened {}\n", crc_of(video.bgra())));
                describe(&video, &mut out);
                let duration = video.duration_ms();
                // A play through and a little into the second: every 40 ms, or as many times
                // that as keeps it to 600 steps.
                let mut step_ms = 40u32;
                while duration.wrapping_add(400) / step_ms > 600 {
                    step_ms = step_ms.wrapping_mul(2);
                }
                let mut t = 0u32;
                while t <= duration.wrapping_add(400) {
                    step(&mut video, t, true, &mut out);
                    t = t.wrapping_add(step_ms);
                }
                // Out of order, and held at the end.
                step(&mut video, duration / 2, true, &mut out);
                step(&mut video, duration / 4, false, &mut out);
                step(&mut video, duration.wrapping_mul(3), false, &mut out);
                step(&mut video, 0, false, &mut out);
                step(&mut video, duration, true, &mut out);
                // Its own alpha.
                out.push_str(&format!("alpha {}", i32::from(video.open_alpha(&original))));
                out.push_str(&format!(" {}\n", crc_of(video.bgra())));
                step(&mut video, duration / 3, true, &mut out);
                step(&mut video, duration / 5, true, &mut out);
            }
        }
    }
    let state = Cell::new(
        (original.len() as u32)
            .wrapping_mul(2654435761)
            .wrapping_add(1),
    );
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    for variant in 0..6 {
        if original.is_empty() {
            break;
        }
        let mut bytes = original.clone();
        let size = bytes.len() as u32;
        let kind = next() % 4;
        if kind == 0 {
            let count = next() % 8 + 1;
            for _ in 0..count {
                let at = (next() % size) as usize;
                let bit = next() % 8;
                bytes[at] ^= 1u8 << bit;
            }
        } else if kind == 1 {
            let to = (next() % size) as usize;
            bytes.truncate(to);
        } else {
            let at = (next() % size) as usize;
            let mut length = (next() % 20000) as usize;
            if length > bytes.len() - at {
                length = bytes.len() - at;
            }
            if kind == 2 {
                bytes[at..at + length].fill(0);
            } else {
                bytes.drain(at..at + length);
            }
        }
        let mut video = TheoraVideo::new();
        out.push_str(&format!("damaged {variant} {kind}"));
        if let Err(error) = video.open(&bytes) {
            out.push_str(&format!(" error {error}\n"));
            continue;
        }
        out.push_str(&format!(" {}\n", crc_of(video.bgra())));
        describe(&video, &mut out);
        for _ in 0..10 {
            let time = next() % (video.duration_ms().wrapping_add(500));
            let looped = next() & 1 != 0;
            step(&mut video, time, looped, &mut out);
        }
        // The whole video as the damaged one's alpha.
        out.push_str(&format!("alpha {}", i32::from(video.open_alpha(&original))));
        out.push_str(&format!(" {}\n", crc_of(video.bgra())));
        let time = next() % (video.duration_ms().wrapping_add(500));
        step(&mut video, time, true, &mut out);
    }
    out.into_bytes()
}

fn dump_particles_gpu(path: &str) -> Vec<u8> {
    let mut lib = ParticleLibrary::default();
    lib.load(&std::fs::read(path).unwrap_or_default());
    let state = Cell::new((lib.effect_count() * 31 + lib.group_count()) as u32);
    let mut out = Vec::new();
    dump_particle_gpu(&lib, &state, &mut out);
    out
}

fn dump_particle_gpu_seed(seed: &str) -> Vec<u8> {
    let state = Cell::new(seed.parse::<u32>().unwrap_or(0));
    let next = || {
        state.set(state.get().wrapping_mul(1664525).wrapping_add(1013904223));
        state.get() >> 8
    };
    let mut out = Vec::new();
    // Ranges taken and given back at random, and how large a pool of children comes
    // out.
    let mut ranges = RangeAllocator::default();
    let mut taken: Vec<(u32, u32)> = Vec::new();
    for _ in 0..80 {
        if !taken.is_empty() && next() % 5 < 2 {
            let (first, count) = taken.remove((next() as usize) % taken.len());
            ranges.free(first, count);
            out.extend_from_slice(format!("freed, size {}\n", ranges.size()).as_bytes());
        } else {
            let count = next() % 9;
            let at = ranges.allocate(count);
            if count != 0 {
                taken.push((at, count));
            }
            out.extend_from_slice(
                format!("range {count} at {at} size {}\n", ranges.size()).as_bytes(),
            );
        }
    }
    const MAXIMA: [u32; 10] = [0, 1, 3, 16, 100, 124, 1000, 16384, 65536, 70000];
    for _ in 0..12 {
        let parent = MAXIMA[(next() % 10) as usize];
        let child = MAXIMA[(next() % 10) as usize];
        out.extend_from_slice(format!("pool {}\n", particle_pool_size(parent, child)).as_bytes());
    }
    let file = made_up_particles_file(&state);
    let mut lib = ParticleLibrary::default();
    lib.load(&file);
    dump_particle_gpu(&lib, &state, &mut out);
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let (Some("sndenv"), Some(path), Some(library)) =
        (args.get(1).map(String::as_str), args.get(2), args.get(3))
    {
        let _ = std::io::stdout().write_all(&dump_sound_environment_geometry(path, library));
        return;
    }
    let out = match (args.get(1).map(String::as_str), args.get(2)) {
        (Some("ini"), Some(path)) => dump_ini(path),
        (Some("archive"), Some(path)) => dump_archive(path),
        (Some("text"), Some(path)) => dump_text(path),
        (Some("json"), Some(path)) => dump_json(path),
        (Some("console"), Some(path)) => dump_console(path),
        (Some("scheduler"), Some(seed)) => dump_scheduler(seed),
        (Some("save"), Some(path)) => dump_save(path),
        (Some("lanims"), Some(path)) => dump_lanims(path),
        (Some("dds"), Some(path)) => dump_dds(path),
        (Some("thm"), Some(path)) => dump_thm(path),
        (Some("texture"), Some(seed)) => dump_texture(seed),
        (Some("enhance"), Some(path)) => dump_enhance(path),
        (Some("enhancer"), Some(seed)) => dump_enhancer(seed),
        (Some("gamemtl"), Some(path)) => dump_game_materials(path),
        (Some("senv"), Some(path)) => dump_sound_environments(path),
        (Some("oggs"), Some(path)) => dump_ogg_params(path),
        (Some("sounds"), Some(path)) => dump_sounds(path),
        (Some("levelspawn"), Some(path)) => dump_level_spawn(path),
        (Some("psstatic"), Some(path)) => dump_static_particles(path),
        (Some("allspawn"), Some(path)) => dump_all_spawn(path),
        (Some("mesh"), Some(seed)) => dump_mesh(seed),
        (Some("shaders"), Some(path)) => dump_shaders(path),
        (Some("ogf"), Some(path)) => dump_ogf(path),
        (Some("motions"), Some(path)) => dump_motions(path),
        (Some("details"), Some(path)) => dump_details(path),
        (Some("vfs"), Some(path)) => dump_vfs(path),
        (Some("texconv"), Some(seed)) => dump_texture_conversion(seed),
        (Some("textures"), Some(path)) => dump_textures(path),
        (Some("level"), Some(seed)) => dump_level_seed(seed),
        (Some("levels"), Some(path)) => dump_levels(path),
        (Some("levelai"), Some(path)) => dump_level_ai(path),
        (Some("gct"), Some(path)) => dump_gct(path),
        (Some("gamegraph"), Some(path)) => dump_game_graph_file(path),
        (Some("aigraphs"), Some(path)) => dump_ai_graphs(path),
        (Some("aigraph"), Some(seed)) => dump_ai_graph_seed(seed),
        (Some("weathers"), Some(path)) => dump_weather_of(path),
        (Some("weather"), Some(seed)) => dump_weather_seed(seed),
        (Some("planner"), Some(seed)) => dump_planner_seed(seed),
        (Some("particles"), Some(path)) => dump_particles(path),
        (Some("particle"), Some(seed)) => dump_particle_seed(seed),
        (Some("particlesgpu"), Some(path)) => dump_particles_gpu(path),
        (Some("video"), Some(path)) => dump_video(path),
        (Some("particlegpu"), Some(seed)) => dump_particle_gpu_seed(seed),
        (Some("items"), Some(folder)) => dump_items(folder),
        (Some("item"), Some(seed)) => dump_item_seed(seed),
        (Some("trades"), Some(folder)) => dump_trades(folder),
        (Some("trade"), Some(seed)) => dump_trade_seed(seed),
        (Some("upgrades"), Some(folder)) => dump_upgrades(folder),
        (Some("upgrade"), Some(seed)) => dump_upgrade_seed(seed),
        (Some("detectors"), Some(folder)) => dump_detectors(folder),
        (Some("detector"), Some(seed)) => dump_detector_seed(seed),
        (Some("combats"), Some(folder)) => dump_combats(folder),
        (Some("combat"), Some(seed)) => dump_combat_seed(seed),
        (Some("ppe"), Some(path)) => dump_post_process(path),
        (Some("envelope"), Some(seed)) => dump_post_process_seed(seed),
        (Some("zones"), Some(path)) => dump_server_entities(path),
        (Some("zone"), Some(seed)) => dump_server_entity_seed(seed),
        (Some("walks"), Some(path)) => dump_walk(path),
        (Some("walk"), Some(seed)) => dump_walk_seed(seed),
        (Some("shape"), Some(seed)) => dump_shape_seed(seed),
        (Some("news"), Some(seed)) => dump_news_seed(seed),
        (Some("xml"), Some(path)) => dump_xml(path),
        (Some("xmltext"), Some(seed)) => dump_xml_seed(seed),
        (Some("anomalies"), Some(folder)) => dump_zones(folder),
        (Some("anomaly"), Some(seed)) => dump_zone_seed(seed),
        (Some("weapons"), Some(folder)) => dump_weapons(folder),
        (Some("weapon"), Some(seed)) => dump_weapon_seed(seed),
        (Some("actors"), Some(folder)) => dump_actors(folder),
        (Some("actor"), Some(seed)) => dump_actor_seed(seed),
        (Some("world"), Some(seed)) => dump_world_seed(seed),
        (Some("grenades"), Some(folder)) => dump_grenades(folder),
        (Some("grenade"), Some(seed)) => dump_grenade_seed(seed),
        (Some("huds"), Some(folder)) => dump_huds(folder),
        (Some("hud"), Some(seed)) => dump_hud_seed(seed),
        (Some("characters"), Some(folder)) => dump_characters(folder),
        (Some("character"), Some(seed)) => dump_character_seed(seed),
        (Some("dialogs"), Some(folder)) => dump_dialogs(folder),
        (Some("dialog"), Some(seed)) => dump_dialog_seed(seed),
        (Some("tasks"), Some(folder)) => dump_tasks(folder),
        (Some("task"), Some(seed)) => dump_task_seed(seed),
        (Some("uicores"), Some(folder)) => dump_ui_cores(folder),
        (Some("uicore"), Some(seed)) => dump_ui_core_seed(seed),
        (Some("bindings"), Some(folder)) => dump_bindings(folder),
        (Some("binding"), Some(seed)) => dump_binding_seed(seed),
        (Some("window"), Some(seed)) => dump_window_seed(seed),
        (Some("control"), Some(seed)) => dump_control_seed(seed),
        (Some("layouts"), Some(folder)) => dump_layouts(folder),
        (Some("uidialog"), Some(seed)) => dump_ui_dialog_seed(seed),
        (Some("messageboxes"), Some(folder)) => dump_message_boxes(folder),
        (Some("keybindings"), Some(folder)) => dump_key_bindings(folder),
        (Some("keybinding"), Some(seed)) => dump_key_binding_seed(seed),
        (Some("dragdrops"), Some(folder)) => dump_drag_drops(folder),
        (Some("dragdrop"), Some(seed)) => dump_drag_drop_seed(seed),
        (Some("messageswnds"), Some(folder)) => dump_messages_wnds(folder),
        (Some("messageswnd"), Some(seed)) => dump_messages_seed(seed),
        (Some("mainhuds"), Some(folder)) => dump_main_huds(folder),
        (Some("mainhud"), Some(seed)) => dump_main_hud_seed(seed),
        (Some("talkwnds"), Some(folder)) => dump_talk_wnds(folder),
        (Some("talkwnd"), Some(seed)) => dump_dialog_seed_with(seed, true),
        (Some("mainmenus"), Some(folder)) => dump_main_menus(folder),
        (Some("mainmenu"), Some(seed)) => dump_main_menu_seed(seed),
        (Some("sequences"), Some(folder)) => dump_sequences(folder),
        (Some("sequence"), Some(seed)) => dump_sequence_seed(seed),
        (Some("pdas"), Some(folder)) => dump_pdas(folder),
        (Some("pda"), Some(seed)) => dump_pda_seed(seed),
        (Some("actormenus"), Some(folder)) => dump_actor_menus(folder),
        (Some("actormenu"), Some(seed)) => dump_actor_menu_seed(seed),
        (Some("gameuis"), Some(folder)) => dump_game_uis(folder),
        (Some("gameui"), Some(seed)) => dump_game_ui_seed(seed),
        (Some("convert"), Some(seed)) => dump_convert_seed(seed),
        (Some("conversion"), Some(folder)) => dump_convert_install(folder),
        _ => {
            eprintln!(
                "usage: noolith-parity <what> <file>   (see the top of noolith-parity/src/main.rs)"
            );
            std::process::exit(2);
        }
    };
    // A reader that stops early, like `head`, is not an error.
    if let Err(error) = std::io::stdout().write_all(&out)
        && error.kind() != std::io::ErrorKind::BrokenPipe
    {
        eprintln!("noolith-parity: {error}");
        std::process::exit(1);
    }
}
