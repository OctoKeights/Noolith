//! Saved games through the C interface (`noolith_data::saved_game`): Noolith's
//! own format, named as the games name theirs. Unreal's NoolithGameUi.cpp saves
//! and loads them.

use crate::{Kept, NoolithEachStr, NoolithStr, guard};
use noolith_data::saved_game::{SavedGame, last_saved_game, saved_game_extension};
use std::ffi::c_void;
use std::path::Path;

/// A saved game's contents (`noolith_data`'s `SavedGame`).
#[repr(C)]
pub struct NoolithSavedGame {
    pub version: i32,
    /// The game, such as "cop_original".
    pub game: NoolithStr,
    /// The level, such as "zaton".
    pub level: NoolithStr,
    /// The player in Unreal space (cm and degrees): where the feet are and where
    /// the view looks.
    pub position: [f64; 3],
    pub yaw: f64,
    pub pitch: f64,
    /// X-Ray's game time (ms since 1 January of year 1) and the time of day in
    /// seconds.
    pub game_time: u64,
    pub time_of_day: f64,
    pub weather: NoolithStr,
    /// From `gd_novice` to `gd_master`.
    pub difficulty: i32,
    pub actor_health: f64,
    /// When it was saved, such as "2026-11-08 06:35:01".
    pub real_time: NoolithStr,
    /// The player (`noolith_game_actor_json`), empty for none.
    pub actor: NoolithStr,
    /// The items in the levels (`noolith_game_world_json`), empty for none.
    pub world: NoolithStr,
}

/// The text of a saved game read, which the `NoolithSavedGame` filled in points
/// into.
pub struct NoolithSavedGameText {
    kept: Kept,
}

/// Writes a new saved game's values: version 1, nine in the morning, the second
/// difficulty and full health, with no text.
///
/// # Safety
/// `save` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_saved_game_init(save: *mut NoolithSavedGame) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if let Some(save) = save.as_mut() {
            let defaults = SavedGame::default();
            *save = NoolithSavedGame {
                version: defaults.version,
                game: NoolithStr::EMPTY,
                level: NoolithStr::EMPTY,
                position: defaults.position,
                yaw: defaults.yaw,
                pitch: defaults.pitch,
                game_time: defaults.game_time,
                time_of_day: defaults.time_of_day,
                weather: NoolithStr::EMPTY,
                difficulty: defaults.difficulty,
                actor_health: defaults.actor_health,
                real_time: NoolithStr::EMPTY,
                actor: NoolithStr::EMPTY,
                world: NoolithStr::EMPTY,
            };
        }
    }
}

/// Writes a saved game through a file beside it, so a failed write leaves the
/// old one. Returns false, with the reason, if it couldn't be written.
///
/// # Safety
/// `path` and the save's text as [`NoolithStr::bytes`]; `save` is readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_saved_game_write(
    path: NoolithStr,
    save: *const NoolithSavedGame,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let s = save.as_ref().ok_or("no saved game")?;
            let file = path.path();
            let save = SavedGame {
                version: s.version,
                game: s.game.game(),
                level: s.level.game(),
                position: s.position,
                yaw: s.yaw,
                pitch: s.pitch,
                game_time: s.game_time,
                time_of_day: s.time_of_day,
                weather: s.weather.game(),
                difficulty: s.difficulty,
                actor_health: s.actor_health,
                real_time: s.real_time.game(),
                actor: s.actor.game(),
                world: s.world.game(),
            };
            if save.write(Path::new(&file)) {
                Ok(true)
            } else {
                Err(format!("cannot write {file}"))
            }
        })
    }
}

/// Reads a saved game into `out`, whose text then lives in the handle returned
/// until it is freed. Returns null, with the reason, if the file isn't a saved
/// game Noolith can load.
///
/// # Safety
/// `path` as [`NoolithStr::bytes`]; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_saved_game_read(
    path: NoolithStr,
    out: *mut NoolithSavedGame,
) -> *mut NoolithSavedGameText {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let out = out.as_mut().ok_or("nowhere to read into")?;
            let file = path.path();
            let mut save = SavedGame::default();
            if !save.read(Path::new(&file)) {
                return Err(format!("{file} isn't a saved game Noolith can load"));
            }
            let text = Box::new(NoolithSavedGameText {
                kept: Kept::default(),
            });
            let [game, level, weather, real_time, actor, world] = text.kept.keep([
                &save.game,
                &save.level,
                &save.weather,
                &save.real_time,
                &save.actor,
                &save.world,
            ]);
            *out = NoolithSavedGame {
                version: save.version,
                game,
                level,
                position: save.position,
                yaw: save.yaw,
                pitch: save.pitch,
                game_time: save.game_time,
                time_of_day: save.time_of_day,
                weather,
                difficulty: save.difficulty,
                actor_health: save.actor_health,
                real_time,
                actor,
                world,
            };
            Ok(Box::into_raw(text))
        })
    }
}

/// # Safety
/// `text` is null or a handle from `noolith_saved_game_read`, not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_saved_game_text_free(text: *mut NoolithSavedGameText) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !text.is_null() {
            drop(Box::from_raw(text));
        }
    }
}

/// Returns the saved games' extension for a game: ".scop" for Call of Pripyat
/// and Anomaly, otherwise ".sav". The text lives for ever.
///
/// # Safety
/// `game` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_saved_game_extension(game: NoolithStr) -> NoolithStr {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(NoolithStr::EMPTY, || {
            Ok(NoolithStr::of(
                saved_game_extension(&game.game()).as_bytes(),
            ))
        })
    }
}

/// Gives the newest saved game in a folder with an extension to `each`: its
/// name without the extension, as on disk (UTF-8). Returns false if there is
/// none.
///
/// # Safety
/// `folder` and `extension` as [`NoolithStr::bytes`]; `each` is null or
/// callable with `user`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_saved_game_last(
    folder: NoolithStr,
    extension: NoolithStr,
    each: NoolithEachStr,
    user: *mut c_void,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let name = last_saved_game(Path::new(&folder.path()), &extension.game());
            if name.is_empty() {
                return Ok(false);
            }
            if let Some(each) = each {
                each(user, NoolithStr::of(name.as_bytes()));
            }
            Ok(true)
        })
    }
}
