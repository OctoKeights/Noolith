//! The game's exports (`ScriptExportsGame.cpp`, begun): `game.CTime`
//! (`xrTime`), `game.time` and `game.get_game_time`.

use crate::engine_class::ScriptClass;
use crate::exports::{QUIET, quiet};
use crate::game_time::{generate_time, split_time};
use crate::state::{Lua, RustFunction, Stack, Value};
use noolith_data::cpp::f64_to_i32;

/// `xrTime` (`game.CTime`): a game time in ms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct XrTime(pub u64);

impl ScriptClass for XrTime {}

impl XrTime {
    /// `InventoryUtilities::GetTimeAsString`, in the formats the PDA shows.
    pub fn time_to_string(self, mode: i32) -> String {
        let (_, _, _, h, mi, s, ms) = split_time(self.0);
        match mode {
            0 => format!("{h:02}"),
            1 => format!("{h:02}:{mi:02}"),
            2 => format!("{h:02}:{mi:02}:{s:02}"),
            _ => format!("{h:02}:{mi:02}:{s:02} {ms:03}"),
        }
    }

    /// `InventoryUtilities::GetDateAsString`.
    pub fn date_to_string(self, mode: i32) -> String {
        let (y, mo, d, ..) = split_time(self.0);
        match mode {
            2 => format!("{y:04}"),
            1 => format!("{mo:02}.{y:04}"),
            _ => format!("{d:02}.{mo:02}.{y:04}"),
        }
    }

    pub fn diff_sec(self, o: XrTime) -> f32 {
        if self > o {
            (self.0 - o.0) as f32 / 1000.0
        } else {
            -((o.0 - self.0) as f32) / 1000.0
        }
    }
}

/// Returns an int argument as luabind hands it to a function taking one, then
/// as the unsigned number the time's arithmetic makes of it.
fn part(stack: &Stack, index: i32) -> u32 {
    f64_to_i32(stack.number_lenient(index)) as u32
}

fn this(stack: &Stack) -> Result<XrTime, String> {
    stack.get::<XrTime>(1).map_err(|_| QUIET.to_string())
}

fn other(stack: &Stack) -> Result<XrTime, String> {
    stack.get::<XrTime>(2).map_err(|_| QUIET.to_string())
}

fn set(stack: &mut Stack, value: XrTime) -> Result<i32, String> {
    stack.put(1, value).map_err(|_| QUIET.to_string())?;
    Ok(0)
}

/// Makes a function a member of a table of the globals (luabind's `module(L,
/// "game")`), making the table if it isn't there.
pub(crate) fn namespace_function(
    lua: &mut Lua,
    namespace: &str,
    name: &str,
    function: RustFunction,
) {
    lua.register("__noolith_new", function);
    move_into_namespace(lua, namespace, "__noolith_new", name);
}

/// Moves a global into a table of the globals under a name.
pub(crate) fn move_into_namespace(lua: &mut Lua, namespace: &str, global: &str, name: &str) {
    let _ = lua.run_str(&format!("local t = rawget(_G, \"{namespace}\") if t == nil then t = {{}} rawset(_G, \"{namespace}\", t) end t[\"{name}\"] = rawget(_G, \"{global}\") rawset(_G, \"{global}\", nil)"));
}

/// Registers the game's exports ported so far.
pub fn register_game(lua: &mut Lua) -> Result<(), String> {
    lua.class::<XrTime>("CTime")
        .constant("DateToDay", 0.0)
        .constant("DateToMonth", 1.0)
        .constant("DateToYear", 2.0)
        .constant("TimeToHours", 0.0)
        .constant("TimeToMinutes", 1.0)
        .constant("TimeToSeconds", 2.0)
        .constant("TimeToMilisecs", 3.0)
        // `CTime()` and `CTime(another)`.
        .constructor(|s| Ok(s.get::<XrTime>(2).unwrap_or_default()))
        .function("__lt", |s| {
            quiet((|s: &mut Stack| {
                let (a, b) = (this(s)?, other(s)?);
                s.push_bool(a < b);
                Ok(1)
            })(s))
        })
        .function("__le", |s| {
            quiet((|s: &mut Stack| {
                let (a, b) = (this(s)?, other(s)?);
                s.push_bool(a <= b);
                Ok(1)
            })(s))
        })
        .function("__eq", |s| {
            quiet((|s: &mut Stack| {
                let (a, b) = (this(s)?, other(s)?);
                s.push_bool(a == b);
                Ok(1)
            })(s))
        })
        .function("__add", |s| {
            quiet((|s: &mut Stack| {
                let (a, b) = (this(s)?, other(s)?);
                s.push_object(XrTime(a.0.wrapping_add(b.0))).map(|()| 1)
            })(s))
        })
        .function("__sub", |s| {
            quiet((|s: &mut Stack| {
                let (a, b) = (this(s)?, other(s)?);
                s.push_object(XrTime(a.0.saturating_sub(b.0))).map(|()| 1)
            })(s))
        })
        .function("diffSec", |s| {
            quiet((|s: &mut Stack| {
                let (a, b) = (this(s)?, other(s)?);
                s.push_number(f64::from(a.diff_sec(b)));
                Ok(1)
            })(s))
        })
        .function("add", |s| {
            quiet((|s: &mut Stack| {
                let (a, b) = (this(s)?, other(s)?);
                set(s, XrTime(a.0.wrapping_add(b.0)))
            })(s))
        })
        .function("sub", |s| {
            quiet((|s: &mut Stack| {
                let (a, b) = (this(s)?, other(s)?);
                set(s, XrTime(a.0.saturating_sub(b.0)))
            })(s))
        })
        .function("setHMS", |s| {
            quiet((|s: &mut Stack| {
                this(s)?;
                let time = generate_time(1, 1, 1, part(s, 2), part(s, 3), part(s, 4), 0);
                set(s, XrTime(time))
            })(s))
        })
        .function("setHMSms", |s| {
            quiet((|s: &mut Stack| {
                this(s)?;
                let time = generate_time(1, 1, 1, part(s, 2), part(s, 3), part(s, 4), part(s, 5));
                set(s, XrTime(time))
            })(s))
        })
        .function("set", |s| {
            quiet((|s: &mut Stack| {
                this(s)?;
                let time = generate_time(
                    part(s, 2),
                    part(s, 3),
                    part(s, 4),
                    part(s, 5),
                    part(s, 6),
                    part(s, 7),
                    part(s, 8),
                );
                set(s, XrTime(time))
            })(s))
        })
        .function("get", |s| {
            quiet((|s: &mut Stack| {
                // (year, month, day, hours, minutes, seconds, ms) come back, whatever was
                // passed.
                let (y, mo, d, h, mi, sec, ms) = split_time(this(s)?.0);
                for value in [y, mo, d, h, mi, sec, ms] {
                    s.push_number(f64::from(value));
                }
                Ok(7)
            })(s))
        })
        .function("dateToString", |s| {
            quiet((|s: &mut Stack| {
                let text = this(s)?.date_to_string(f64_to_i32(s.number_lenient(2)));
                s.push(&Value::Str(text));
                Ok(1)
            })(s))
        })
        .function("timeToString", |s| {
            quiet((|s: &mut Stack| {
                let text = this(s)?.time_to_string(f64_to_i32(s.number_lenient(2)));
                s.push(&Value::Str(text));
                Ok(1)
            })(s))
        })
        .register()?;
    move_into_namespace(lua, "game", "CTime", "CTime");
    namespace_function(lua, "game", "time", |s| {
        let now = s.core().map_or(0, |core| core.host().game_time());
        s.push_number((now & 0xFFFF_FFFF) as f64);
        Ok(1)
    });
    namespace_function(lua, "game", "get_game_time", |s| {
        let now = s.core().map_or(0, |core| core.host().game_time());
        s.push_object(XrTime(now)).map(|()| 1)
    });
    register_game_rest(lua)
}

// ---- actor_stats, xr_sound_impl, the console, the file system and saved games
// ----

use crate::engine::Core;
use noolith_data::ini::Ini;
use noolith_data::saved_game::{SavedGame, list_saved_games, saved_game_extension};
use noolith_data::text::lower;
use std::cell::{Cell, RefCell};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// What these exports keep in the engine between calls.
#[derive(Default)]
pub struct Kept {
    /// `xr_sound_impl`: people asked to say something since their last update.
    sound_asked: RefCell<BTreeSet<u16>>,
    /// `xr_sound_impl`: script_sound.ltx, once looked for.
    sound_themes: RefCell<Option<Ini>>,
    sound_themes_read: Cell<bool>,
    /// The files the file system found, by path (the converted name). A file found
    /// is described once, as `CLocatorAPI` keeps one description per file.
    fs_files: RefCell<BTreeMap<String, FsFile>>,
}

fn text(stack: &Stack, index: i32) -> Option<String> {
    match stack.value(index) {
        Value::Str(s) => Some(s),
        _ => None,
    }
}

fn int(stack: &Stack, index: i32) -> i32 {
    f64_to_i32(stack.number_lenient(index))
}

fn unsigned(stack: &Stack, index: i32) -> u32 {
    (stack.number_lenient(index) as i64) as u32
}

fn push_text(stack: &mut Stack, value: &str) -> Result<i32, String> {
    stack.push(&Value::Str(value.to_string()));
    Ok(1)
}

/// Registers a table of plain functions as a global (the C++ makes
/// `xr_sound_impl` with `lua_newtable`).
fn register_actor_stats(lua: &mut Lua) {
    // Shadow of Chernobyl's `actor_stats` (`CActorStatisticMgr`, and
    // `add_human_to_top_list` for the ranking).
    namespace_function(lua, "actor_stats", "add_points", |s| {
        let (section, detail, count, points) = (
            text(s, 1).unwrap_or_default(),
            text(s, 2).unwrap_or_default(),
            int(s, 3),
            int(s, 4),
        );
        if let Some(core) = s.core() {
            // `SStatSectionData::AddData`: the count, and its points at the price given.
            let mut statistics = core.actor_statistics.borrow_mut();
            let d = statistics
                .entry(section)
                .or_default()
                .entry(detail)
                .or_default();
            d.0 = d.0.wrapping_add(count);
            d.1 = d.1.wrapping_add(count.wrapping_mul(points));
        }
        Ok(0)
    });
    namespace_function(lua, "actor_stats", "get_points", |s| {
        // `GetSectionPoints`: "totals" adds up every section.
        let key = text(s, 1).unwrap_or_default();
        let mut total = 0i32;
        if let Some(core) = s.core() {
            for (name, details) in core.actor_statistics.borrow().iter() {
                if key == "totals" || *name == key {
                    for d in details.values() {
                        total = total.wrapping_add(d.1);
                    }
                }
            }
        }
        s.push_number(f64::from(total));
        Ok(1)
    });
    namespace_function(lua, "actor_stats", "add_to_ranking", |s| {
        let id = int(s, 1) as u16;
        if let Some(core) = s.core() {
            core.ranking.borrow_mut().insert(id);
        }
        Ok(0)
    });
    namespace_function(lua, "actor_stats", "remove_from_ranking", |s| {
        let id = int(s, 1) as u16;
        if let Some(core) = s.core() {
            core.ranking.borrow_mut().remove(&id);
        }
        Ok(0)
    });
}

/// `lua_isnumber` and `lua_tointeger` of a person's id.
fn person(stack: &Stack, index: i32) -> Option<u16> {
    match stack.value(index) {
        Value::Number(n) => Some(f64_to_i32(n) as u16),
        Value::Str(_) => {
            let n = stack.number_lenient(index);
            (n != 0.0).then(|| f64_to_i32(n) as u16)
        }
        _ => None,
    }
}

// Clear Sky Enhanced Edition's `xr_sound_impl`: its engine took over
// xr_sound.script's work (the themes of script_sound.ltx, who says what, the
// looped sounds), and its scripts call it.
//
// People's sounds aren't played yet, so a sound asked for ends at the person's
// next update (the scripts waiting on `sound_end` and `theme_end` go on),
// nothing counts as playing, the looped sounds do nothing, and the saves hold
// nothing of it.
fn register_sound_impl(lua: &mut Lua) {
    // `set_sound_play_impl(npc, npc_id, actor, sound, faction, point)`: the sound
    // object it plays (none yet).
    namespace_function(lua, "xr_sound_impl", "set_sound_play_impl", |s| {
        let sound = match s.value(4) {
            Value::Str(sound) => Some(sound),
            Value::Number(_) => Some(s.describe(4)),
            _ => None,
        };
        if let (Some(core), Some(id), Some(sound)) = (s.core(), person(s, 2), sound)
            && sound != "nil"
        {
            core.kept.sound_asked.borrow_mut().insert(id);
        }
        s.push(&Value::Nil);
        Ok(1)
    });
    // `update_impl(npc, npc_id)`: -1 for nothing to tell, 0 when the theme ended
    // (and its sound), and 1 when a sound ended.
    namespace_function(lua, "xr_sound_impl", "update_impl", |s| {
        let ended = match (s.core(), person(s, 2)) {
            (Some(core), Some(id)) => core.kept.sound_asked.borrow_mut().remove(&id),
            _ => false,
        };
        s.push_number(if ended { 0.0 } else { -1.0 });
        Ok(1)
    });
    // `destroy_npc_sound_impl(npc_id)`: the person is gone.
    namespace_function(lua, "xr_sound_impl", "destroy_npc_sound_impl", |s| {
        if let (Some(core), Some(id)) = (s.core(), person(s, 1)) {
            core.kept.sound_asked.borrow_mut().remove(&id);
        }
        Ok(0)
    });
    // `start_game_callback_impl`: a new game.
    namespace_function(lua, "xr_sound_impl", "start_game_callback_impl", |s| {
        if let Some(core) = s.core() {
            core.kept.sound_asked.borrow_mut().clear();
        }
        Ok(0)
    });
    // `theme_exists(name)`: a theme of script_sound.ltx (its sections).
    namespace_function(lua, "xr_sound_impl", "theme_exists", |s| {
        let name = match s.value(1) {
            Value::Str(name) => Some(name),
            Value::Number(_) => Some(s.describe(1)),
            _ => None,
        };
        let exists = s.core().is_some_and(|core| {
            if !core.kept.sound_themes_read.replace(true) {
                *core.kept.sound_themes.borrow_mut() =
                    Some(core.open_config("misc\\script_sound.ltx"));
            }
            let themes = core.kept.sound_themes.borrow();
            matches!((&*themes, &name), (Some(themes), Some(name)) if themes.section_exist(name))
        });
        s.push_bool(exists);
        Ok(1)
    });
    // `sound_exists(npc or npc_id)`: whether it is saying something.
    namespace_function(lua, "xr_sound_impl", "sound_exists", |s| {
        s.push_bool(false);
        Ok(1)
    });
    for name in [
        "init_npc_sound_impl",
        "load_sound_impl",
        "stop_sounds_by_id_impl",
        "reset_sound",
        "reset_theme",
        "play_sound_looped_impl",
        "stop_sound_looped_impl",
        "set_volume_sound_looped_impl",
        "play_all_sound_looped_impl",
        "actor_save_impl",
        "actor_load_impl",
        "save_npc_impl",
        "load_npc_impl",
    ] {
        namespace_function(lua, "xr_sound_impl", name, |_| Ok(0));
    }
}

/// `CConsole` as the scripts see it: there is one, the engine's.
pub struct ConsoleHandle;

impl ScriptClass for ConsoleHandle {}

/// Returns whether the console has a variable the scripts ask for by name. One
/// it doesn't have is reported.
fn known(core: &Core, name: Option<&str>) -> bool {
    if name.is_some_and(|name| core.with_console(|console| console.has(name))) {
        return true;
    }
    core.report_missing(&format!("console variable {}", name.unwrap_or("?")));
    false
}

fn register_console(lua: &mut Lua) -> Result<(), String> {
    fn execute(stack: &mut Stack) -> Result<i32, String> {
        let command = text(stack, 2).unwrap_or_default();
        if let Some(core) = stack.core() {
            core.execute_console(&command);
        }
        Ok(0)
    }
    lua.class::<ConsoleHandle>("CConsole")
        .function("execute", execute)
        .function("execute_script", execute)
        .function("execute_deferred", execute)
        .function("show", |_| Ok(0))
        .function("hide", |_| Ok(0))
        .function("get_float", |s| {
            let name = text(s, 2);
            let value = s
                .core()
                .filter(|core| known(core, name.as_deref()))
                .map_or(0.0, |core| {
                    core.with_console(|console| console.get_float(name.as_deref().unwrap_or("")))
                });
            s.push_number(f64::from(value));
            Ok(1)
        })
        .function("get_integer", |s| {
            let name = text(s, 2);
            let value = s
                .core()
                .filter(|core| known(core, name.as_deref()))
                .map_or(0, |core| {
                    core.with_console(|console| console.get_int(name.as_deref().unwrap_or("")))
                });
            s.push_number(f64::from(value));
            Ok(1)
        })
        .function("get_bool", |s| {
            let name = text(s, 2);
            let value = s
                .core()
                .filter(|core| known(core, name.as_deref()))
                .is_some_and(|core| {
                    core.with_console(|console| console.get_bool(name.as_deref().unwrap_or("")))
                });
            s.push_bool(value);
            Ok(1)
        })
        .function("get_string", |s| {
            let name = text(s, 2);
            let value = s
                .core()
                .filter(|core| known(core, name.as_deref()))
                .map_or_else(String::new, |core| {
                    core.with_console(|console| console.get_string(name.as_deref().unwrap_or("")))
                });
            push_text(s, &value)
        })
        .function("get_token", |s| {
            let name = text(s, 2);
            let value = s
                .core()
                .filter(|core| known(core, name.as_deref()))
                .map_or_else(String::new, |core| {
                    core.with_console(|console| console.get_token(name.as_deref().unwrap_or("")))
                });
            push_text(s, &value)
        })
        .register()?;
    // `IsDynamicMusic`: the `g_dynamic_music` option (`psActorFlags`'
    // `AF_DYNAMIC_MUSIC`).
    lua.register("IsDynamicMusic", |s| {
        let on = s
            .core()
            .is_some_and(|core| core.with_console(|console| console.get_bool("g_dynamic_music")));
        s.push_bool(on);
        Ok(1)
    });
    lua.register("get_console", |s| s.push_object(ConsoleHandle).map(|()| 1));
    Ok(())
}

// The file system (`CLocatorAPI`): the game's path aliases over the converted
// data folder.
//
// The converter keeps the game's folders. Sounds (.ogg) and anims (.anm, .ppe)
// are copied as they are, textures (.dds) become .ntex files and models (.ogf)
// .nmesh, and their motions (.omf) .nanim, next to where they were. A file
// asked for by its game name is found by the name it has now.

/// `fs_file`: a file's description.
#[derive(Clone, Default)]
pub struct FsFile {
    pub name: String,
    pub size_real: u32,
    pub size_compressed: u32,
    pub modif: u32,
}

impl ScriptClass for FsFile {}

/// `FS_item` (xrGame/fs_registrator_script.cpp).
#[derive(Clone, Default)]
pub struct FsItem {
    pub name: String,
    pub size: u32,
    pub modif: u32,
}

impl ScriptClass for FsItem {}

#[derive(Clone, Default)]
pub struct FsFileListEx {
    pub items: Vec<FsItem>,
}

impl ScriptClass for FsFileListEx {}

#[derive(Clone, Default)]
pub struct FsFileList {
    pub names: Vec<String>,
}

impl ScriptClass for FsFileList {}

/// The scripts' FS: there is one, the engine's.
pub struct FsHandle;

impl ScriptClass for FsHandle {}

/// C's `struct tm`, as far as its first nine fields, which every C library has
/// in this order.
#[repr(C)]
struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    mday: i32,
    mon: i32,
    year: i32,
    wday: i32,
    yday: i32,
    isdst: i32,
    rest: [u64; 4],
}

unsafe extern "C" {
    #[cfg_attr(windows, link_name = "_localtime64")]
    fn localtime(time: *const i64) -> *const Tm;
}

/// `std::localtime` of a file's time: (seconds, minutes, hours, day, month from
/// 0, years since 1900, weekday).
fn local_time(time: u32) -> Option<(i32, i32, i32, i32, i32, i32, i32)> {
    let t = i64::from(time);
    // SAFETY: `localtime` reads the time it is given, and its result is copied out
    // before anything else calls it (the engine runs on one thread).
    let tm = unsafe { localtime(&t).as_ref() }?;
    Some((tm.sec, tm.min, tm.hour, tm.mday, tm.mon, tm.year, tm.wday))
}

impl FsItem {
    /// `std::asctime`'s text.
    fn modif_text(&self) -> String {
        const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        local_time(self.modif).map_or_else(
            String::new,
            |(sec, min, hour, mday, mon, year, wday)| {
                format!(
                    "{} {} {:2} {:02}:{:02}:{:02} {}\n",
                    DAYS[wday.rem_euclid(7) as usize],
                    MONTHS[mon.rem_euclid(12) as usize],
                    mday,
                    hour,
                    min,
                    sec,
                    1900 + year
                )
            },
        )
    }

    fn modif_digits(&self) -> String {
        local_time(self.modif).map_or_else(String::new, |(_, min, hour, mday, mon, year, _)| {
            format!(
                "{:02}/{:02}/{:4} {:02}:{:02}",
                mday,
                mon + 1,
                year + 1900,
                hour,
                min
            )
        })
    }
}

impl Core {
    /// Returns the folder a path alias of the game stands for ("" for one that
    /// isn't known).
    pub fn fs_root(&self, alias: Option<&str>) -> String {
        let d = self.data_dir();
        match alias.unwrap_or("") {
            "$game_sounds$" => format!("{d}/sounds/"),
            "$game_config$" => format!("{}/", self.config_dir()),
            "$game_scripts$" => format!("{d}/scripts/"),
            "$game_textures$" => format!("{d}/textures/"),
            "$game_meshes$" => format!("{d}/meshes/"),
            "$game_levels$" => format!("{d}/levels/"),
            "$game_spawn$" => format!("{d}/spawns/"),
            "$game_anims$" => format!("{d}/anims/"),
            "$game_saves$" => self.saves_root(),
            "$app_data_root$" => {
                let ad = self.host().appdata_dir();
                if ad.is_empty() {
                    format!("{d}/")
                } else {
                    let mut ad = ad.replace('\\', "/");
                    if !ad.ends_with('/') {
                        ad.push('/');
                    }
                    ad
                }
            }
            "$game_data$" | "$fs_root$" => format!("{d}/"),
            _ => String::new(),
        }
    }

    pub fn saves_root(&self) -> String {
        let mut dir = self.host().saves_dir();
        if dir.is_empty() {
            dir = format!("{}/saves", self.data_dir());
        }
        dir = dir.replace('\\', "/");
        if !dir.ends_with('/') {
            dir.push('/');
        }
        dir
    }

    /// Finds a file. A file found is described once, and one that isn't there is
    /// looked for again next time.
    fn fs_find(&self, path: &str, name: Option<&str>) -> Option<FsFile> {
        let converted = converted_name(path);
        if let Some(file) = self.kept.fs_files.borrow().get(&converted) {
            return Some(file.clone());
        }
        if !self.host().file_exists(&converted) {
            return None;
        }
        let file = FsFile {
            name: name.unwrap_or("").to_string(),
            ..FsFile::default()
        };
        self.kept
            .fs_files
            .borrow_mut()
            .insert(converted, file.clone());
        Some(file)
    }

    /// Reads the file of a saved game by its name (without an extension). Returns
    /// `None` if it isn't one.
    pub fn read_saved_game(&self, name: &str) -> Option<SavedGame> {
        if name.is_empty() {
            return None;
        }
        let dir = self.data_dir().trim_end_matches(['/', '\\']);
        let game = Path::new(dir)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let file = format!(
            "{}{}{}",
            self.saves_root(),
            name,
            saved_game_extension(&game)
        );
        let mut save = SavedGame::default();
        save.read(Path::new(&file)).then_some(save)
    }
}

fn join(root: &str, alias: Option<&str>, file: Option<&str>) -> String {
    let relative = file.unwrap_or("").replace('\\', "/");
    let relative = if alias == Some("$game_saves$") {
        relative
    } else {
        noolith_data::paths::normalize_game_path(&relative).replace('\\', "/")
    };
    format!("{root}{relative}")
}

/// Returns the name the converter gave a file of the game
/// (".../textures/act/act_body.dds" becomes ".../textures/act/act_body.ntex").
pub fn converted_name(path: &str) -> String {
    const RENAMED: [(&str, &str); 3] = [(".dds", ".ntex"), (".ogf", ".nmesh"), (".omf", ".nanim")];
    let Some(dot) = path.rfind('.') else {
        return path.to_string();
    };
    if path[dot..].contains('/') {
        return path.to_string();
    }
    let extension = lower(&path[dot..]);
    RENAMED
        .iter()
        .find(|r| r.0 == extension)
        .map_or_else(|| path.to_string(), |r| format!("{}{}", &path[..dot], r.1))
}

fn without_extension(name: &str) -> String {
    name.rfind('.').map_or(name, |dot| &name[..dot]).to_string()
}

fn register_file_system(lua: &mut Lua) -> Result<(), String> {
    lua.class::<FsFile>("fs_file")
        .property(
            "name",
            |s| {
                let v = s.with(1, |f: &FsFile| f.name.clone())?;
                push_text(s, &v)
            },
            None,
        )
        .property(
            "size_real",
            |s| {
                let v = s.with(1, |f: &FsFile| f.size_real)?;
                s.push_number(f64::from(v));
                Ok(1)
            },
            None,
        )
        .property(
            "size_compressed",
            |s| {
                let v = s.with(1, |f: &FsFile| f.size_compressed)?;
                s.push_number(f64::from(v));
                Ok(1)
            },
            None,
        )
        .property(
            "modif",
            |s| {
                let v = s.with(1, |f: &FsFile| f.modif)?;
                s.push_number(f64::from(v));
                Ok(1)
            },
            None,
        )
        .register()?;
    lua.class::<FsHandle>("FS")
        .constant("FS_sort_by_name_up", 0.0)
        .constant("FS_sort_by_name_down", 1.0)
        .constant("FS_sort_by_size_up", 2.0)
        .constant("FS_sort_by_size_down", 3.0)
        .constant("FS_sort_by_modif_up", 4.0)
        .constant("FS_sort_by_modif_down", 5.0)
        .constant("FS_ListFiles", 1.0)
        .constant("FS_ListFolders", 2.0)
        .constant("FS_ClampExt", 4.0)
        .constant("FS_RootOnly", 8.0)
        .function("exist", |s| {
            // `exist(alias, file)` or `exist(path)`: the file's description, or nil.
            let Some(core) = s.core() else { return Ok(0) };
            let found = if s.top() >= 3 {
                let (alias, file) = (text(s, 2), text(s, 3));
                let root = core.fs_root(alias.as_deref());
                if root.is_empty() {
                    core.report_missing(&format!(
                        "FS path alias {}",
                        alias.as_deref().unwrap_or("?")
                    ));
                    None
                } else {
                    core.fs_find(
                        &join(&root, alias.as_deref(), file.as_deref()),
                        file.as_deref(),
                    )
                }
            } else {
                let path = text(s, 2);
                core.fs_find(
                    &path.as_deref().unwrap_or("").replace('\\', "/"),
                    path.as_deref(),
                )
            };
            match found {
                Some(file) => s.push_object(file).map(|()| 1),
                None => {
                    s.push(&Value::Nil);
                    Ok(1)
                }
            }
        })
        .function("update_path", |s| {
            // `update_path(alias, file)`: where the file is, by the name the converter gave
            // it.
            let Some(core) = s.core() else { return Ok(0) };
            let (alias, file) = (text(s, 2), text(s, 3));
            let path = converted_name(&join(
                &core.fs_root(alias.as_deref()),
                alias.as_deref(),
                file.as_deref(),
            ));
            push_text(s, &path)
        })
        .function("file_list_open_ex", |s| {
            // `file_list_open_ex(alias, flags, mask)`: the files of a folder
            // (`FS_ListFiles`; `FS_ClampExt` drops the extensions), with their sizes and
            // times, for the load and save dialogs.
            let Some(core) = s.core() else { return Ok(0) };
            let (alias, flags, mask) = (text(s, 2), unsigned(s, 3), text(s, 4));
            let mut list = FsFileListEx::default();
            let root = core.fs_root(alias.as_deref());
            if !root.is_empty() && flags & 1 != 0 {
                for f in list_saved_games(Path::new(&root), mask.as_deref().unwrap_or("*")) {
                    list.items.push(FsItem {
                        name: if flags & 4 != 0 {
                            without_extension(&f.name)
                        } else {
                            f.name.clone()
                        },
                        size: f.size as u32,
                        modif: f.modified as u32,
                    });
                }
            }
            s.push_object(list).map(|()| 1)
        })
        .function("file_list_open", |s| {
            // `file_list_open(alias, flags)` or `file_list_open(alias, folder, flags)`.
            let Some(core) = s.core() else { return Ok(0) };
            let alias = text(s, 2);
            let (folder, flags) = if s.top() >= 4 {
                (text(s, 3), unsigned(s, 4))
            } else {
                (None, unsigned(s, 3))
            };
            let mut list = FsFileList::default();
            let mut root = core.fs_root(alias.as_deref());
            if !root.is_empty() && flags & 1 != 0 {
                if let Some(folder) = folder.filter(|folder| !folder.is_empty()) {
                    root = format!("{}/", join(&root, alias.as_deref(), Some(&folder)));
                }
                for f in list_saved_games(Path::new(&root), "*") {
                    list.names.push(if flags & 4 != 0 {
                        without_extension(&f.name)
                    } else {
                        f.name
                    });
                }
            }
            s.push_object(list).map(|()| 1)
        })
        .function("file_delete", |s| {
            // `file_delete(alias, file)` or `file_delete(path)`: only in the saves folder,
            // as the converted data stays as converted.
            let Some(core) = s.core() else { return Ok(0) };
            let saves = core.saves_root();
            let path = if s.top() >= 3 {
                let (alias, file) = (text(s, 2), text(s, 3).unwrap_or_default());
                if alias.as_deref() != Some("$game_saves$") || file.is_empty() {
                    return Ok(0);
                }
                join(&saves, alias.as_deref(), Some(&file))
            } else {
                let path = text(s, 2).unwrap_or_default().replace('\\', "/");
                if !path.starts_with(&saves) {
                    return Ok(0);
                }
                path
            };
            let _ = std::fs::remove_file(&path);
            core.kept.fs_files.borrow_mut().remove(&path);
            Ok(0)
        })
        .register()?;
    lua.class::<FsItem>("FS_item")
        .method("NameFull", |this, s| push_text(s, &this.name))
        .method("NameShort", |this, s| push_text(s, &this.name))
        .method("Size", |this, s| {
            s.push_number(f64::from(this.size));
            Ok(1)
        })
        .method("ModifDigitOnly", |this, s| {
            push_text(s, &this.modif_digits())
        })
        .method("Modif", |this, s| push_text(s, &this.modif_text()))
        .register()?;
    lua.class::<FsFileListEx>("FS_file_list_ex")
        .method("Size", |this, s| {
            s.push_number(this.items.len() as f64);
            Ok(1)
        })
        .method("GetAt", |this, s| {
            let item = this
                .items
                .get(unsigned(s, 2) as usize)
                .cloned()
                .unwrap_or_default();
            s.push_object(item).map(|()| 1)
        })
        .method("Sort", |this, s| {
            match unsigned(s, 2) {
                0 => this
                    .items
                    .sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes())),
                1 => this
                    .items
                    .sort_by(|a, b| b.name.as_bytes().cmp(a.name.as_bytes())),
                2 => this.items.sort_by_key(|a| a.size),
                3 => this.items.sort_by_key(|a| Reverse(a.size)),
                4 => this.items.sort_by_key(|a| a.modif),
                _ => this.items.sort_by_key(|a| Reverse(a.modif)),
            }
            Ok(0)
        })
        .register()?;
    lua.class::<FsFileList>("FS_file_list")
        .method("Size", |this, s| {
            s.push_number(this.names.len() as f64);
            Ok(1)
        })
        .method("GetAt", |this, s| {
            let name = this
                .names
                .get(unsigned(s, 2) as usize)
                .cloned()
                .unwrap_or_default();
            push_text(s, &name)
        })
        .method("Free", |this, _| {
            this.names.clear();
            Ok(0)
        })
        .register()?;
    lua.register("getFS", |s| s.push_object(FsHandle).map(|()| 1));
    Ok(())
}

/// A saved game as the load dialog shows it (`CSavedGameWrapper`).
#[derive(Default)]
pub struct SavedGameWrapper {
    save: SavedGame,
}

impl ScriptClass for SavedGameWrapper {}

fn register_saved_games(lua: &mut Lua) -> Result<(), String> {
    lua.class::<SavedGameWrapper>("CSavedGameWrapper")
        .constructor(|s| {
            let name = text(s, 2).unwrap_or_default();
            Ok(SavedGameWrapper {
                save: s
                    .core()
                    .and_then(|core| core.read_saved_game(&name))
                    .unwrap_or_default(),
            })
        })
        .method("game_time", |this, s| {
            s.push_object(XrTime(this.save.game_time)).map(|()| 1)
        })
        .method("level_id", |_, s| {
            s.push_number(0.0);
            Ok(1)
        })
        .method("level_name", |this, s| push_text(s, &this.save.level))
        .method("actor_health", |this, s| {
            s.push_number(f64::from(this.save.actor_health as f32));
            Ok(1)
        })
        .register()?;
    lua.register("valid_saved_game", |s| {
        let name = text(s, 1).unwrap_or_default();
        let valid = s
            .core()
            .is_some_and(|core| core.read_saved_game(&name).is_some());
        s.push_bool(valid);
        Ok(1)
    });
    Ok(())
}

/// Registers the rest of `ExportGame`, which needs no UI.
pub(crate) fn register_game_rest(lua: &mut Lua) -> Result<(), String> {
    // `game.translate_string`: the string table's text of an id (the id itself if
    // it has none).
    namespace_function(lua, "game", "translate_string", |s| {
        let id = s.string_lenient(1);
        let text = match s.core() {
            Some(core) => core.ui_context().borrow().strings.translate(&id),
            None => id,
        };
        s.push(&Value::Str(text));
        Ok(1)
    });
    namespace_function(lua, "game", "setDisableAllInput", |s| {
        if let Some(core) = s.core() {
            core.host().set_input_enabled(!s.boolean(1));
        }
        Ok(0)
    });
    register_csee_globals(lua);
    register_sound_impl(lua);
    register_actor_stats(lua);
    register_console(lua)?;
    register_file_system(lua)?;
    register_saved_games(lua)
}

/// Clear Sky Enhanced Edition (`mtb-*`) globals: `MTB_SetSaveMarker`, platform
/// constants, and achievement hooks.
fn register_csee_globals(lua: &mut Lua) {
    let _ = lua.run_str(
        "rawset(_G, 'MTB_SetSaveMarker', function(p, is_save, check, prefix) \
            local fn = rawget(_G, 'set_save_marker') \
            if fn ~= nil then return fn(p, is_save and 'save' or 'load', check, prefix) end \
        end) \
        rawset(_G, 'platform_ids', { \
            PLATFORM_WIN64 = 0, PLATFORM_ORBIS = 1, PLATFORM_PROSPERO = 2, \
            PLATFORM_DURANGO = 3, PLATFORM_GDK = 4, PLATFORM_GDK_1440 = 5, \
            PLATFORM_GDK_4K = 6, PLATFORM_NX64 = 7 \
        })",
    );
    for name in [
        "inc_achievement_counter",
        "unlock_trophy",
        "set_current_user",
        "CPPLog",
    ] {
        lua.register(name, |_| Ok(0));
    }
    for name in [
        "get_achievement_counter",
        "get_achievement_bytes",
        "get_achievement_state",
        "get_achievement_type",
        "get_platform_id",
    ] {
        lua.register(name, |s| {
            s.push_number(0.0);
            Ok(1)
        });
    }
    for name in [
        "check_achievement_mask",
        "get_achievement_mask",
        "is_trophy_unlocked",
        "check_achievement_unlocked",
        "is_using_4k_movies",
        "is_next_gen",
        "is_switch_in_TV",
    ] {
        lua.register(name, |s| {
            s.push_bool(false);
            Ok(1)
        });
    }
    for name in [
        "get_achievement_visible",
        "Is_EULA_accepted",
        "Is_Lang_Chosen",
    ] {
        lua.register(name, |s| {
            s.push_bool(true);
            Ok(1)
        });
    }
    for name in [
        "get_achievement_name",
        "get_achievement_description",
        "get_achievement_icon",
    ] {
        lua.register(name, |s| push_text(s, ""));
    }
}
