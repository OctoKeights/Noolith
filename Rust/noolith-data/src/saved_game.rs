//! Saved games: Noolith's own format for now (JSON), named as the games name
//! theirs ("<name>.scop" in Call of Pripyat, "<name>.sav" in Shadow of
//! Chernobyl and Clear Sky), in a folder per game, so that the games' own Load
//! and Save dialogs list and show them (`CSavedGameWrapper`: level, game time,
//! health). The port of `Converter/NoolithData/src/SavedGame.cpp`.
//!
//! What's kept so far is the level, where the player stands and looks, the
//! game's clock and difficulty, and the player's inventory, money and
//! condition. The A-Life objects and the scripts' own data (X-Ray's save
//! packets) come later.

use crate::file_io::write_file_atomic;
use crate::json::{Json, json_escape, parse_json};
use crate::paths::wildcard_match;
use crate::text::{format_g, from_game_bytes};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct SavedGame {
    pub version: i32,
    /// Such as "cop_original".
    pub game: String,
    /// Such as "zaton".
    pub level: String,
    /// The player in Unreal space (cm, degrees): where the feet are and where the
    /// view looks.
    pub position: [f64; 3],
    pub yaw: f64,
    pub pitch: f64,
    /// The game's clock: X-Ray's game time (ms since 1 January of year 1) and the
    /// time of day (s).
    pub game_time: u64,
    pub time_of_day: f64,
    /// The weather playing, if known.
    pub weather: String,
    /// From `gd_novice` to `gd_master`.
    pub difficulty: i32,
    pub actor_health: f64,
    /// When it was saved, such as "2026-11-08 06:35:01".
    pub real_time: String,
    /// The player's inventory and condition (`game::Actor`'s JSON), as a JSON
    /// object.
    pub actor: String,
    /// The items in the levels (`game::World`'s JSON), as a JSON object.
    pub world: String,
    /// Full script engine & A-Life state (`SavedGame` v2 JSON object), empty in v1 saves.
    pub engine: String,
}

impl Default for SavedGame {
    fn default() -> SavedGame {
        SavedGame {
            version: 1,
            game: String::new(),
            level: String::new(),
            position: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            game_time: 0,
            time_of_day: 9.0 * 3600.0,
            weather: String::new(),
            difficulty: 1,
            actor_health: 1.0,
            real_time: String::new(),
            actor: String::new(),
            world: String::new(),
            engine: String::new(),
        }
    }
}

/// Writes a number as the C++ stream wrote it (17 significant digits).
fn number(value: f64) -> String {
    format_g(value, 17)
}

impl SavedGame {
    pub fn to_json(&self) -> String {
        let mut o = String::from("{\n");
        let version = if !self.engine.is_empty() && self.version < 2 {
            2
        } else {
            self.version
        };
        o += &format!("  \"noolithSave\": {version},\n");
        o += &format!("  \"game\": \"{}\",\n", json_escape(&self.game));
        o += &format!("  \"level\": \"{}\",\n", json_escape(&self.level));
        o += &format!(
            "  \"position\": [{}, {}, {}],\n",
            number(self.position[0]),
            number(self.position[1]),
            number(self.position[2])
        );
        o += &format!("  \"yaw\": {},\n", number(self.yaw));
        o += &format!("  \"pitch\": {},\n", number(self.pitch));
        o += &format!("  \"gameTime\": {},\n", self.game_time);
        o += &format!("  \"timeOfDay\": {},\n", number(self.time_of_day));
        o += &format!("  \"weather\": \"{}\",\n", json_escape(&self.weather));
        o += &format!("  \"difficulty\": {},\n", self.difficulty);
        o += &format!("  \"actorHealth\": {},\n", number(self.actor_health));
        let has_tail = !self.actor.is_empty() || !self.world.is_empty() || !self.engine.is_empty();
        o += &format!(
            "  \"realTime\": \"{}\"{}",
            json_escape(&self.real_time),
            if has_tail { ",\n" } else { "\n" }
        );
        if !self.actor.is_empty() {
            o += &format!(
                "  \"actor\": {}{}",
                self.actor,
                if self.world.is_empty() && self.engine.is_empty() {
                    "\n"
                } else {
                    ",\n"
                }
            );
        }
        if !self.world.is_empty() {
            o += &format!(
                "  \"world\": {}{}",
                self.world,
                if self.engine.is_empty() { "\n" } else { ",\n" }
            );
        }
        if !self.engine.is_empty() {
            o += &format!("  \"engine\": {}\n", self.engine);
        }
        o += "}\n";
        o
    }

    /// Reads a saved game from its text. Returns false if the text isn't a saved
    /// game (or is one from a newer Noolith).
    pub fn from_json(&mut self, text: &str) -> bool {
        let Some(root) = parse_json(text).filter(|root| root.is_object()) else {
            return false;
        };
        let version = root.number_or("noolithSave", 0.0) as i32;
        if !(1..=2).contains(&version) {
            return false;
        }
        self.version = version;
        self.game = root.string_or("game", "");
        self.level = root.string_or("level", "");
        if let Some(position) = root
            .find("position")
            .map(|p| p.array())
            .filter(|items| items.len() == 3)
        {
            for (i, item) in position.iter().enumerate() {
                self.position[i] = if let Json::Number(n) = item.value {
                    n
                } else {
                    0.0
                };
            }
        }
        self.yaw = root.number_or("yaw", 0.0);
        self.pitch = root.number_or("pitch", 0.0);
        // Game time is a 64-bit count of ms, which a double holds exactly up to 2^53
        // (285,000 years).
        self.game_time = root.number_or("gameTime", 0.0) as u64;
        self.time_of_day = root.number_or("timeOfDay", 9.0 * 3600.0);
        self.weather = root.string_or("weather", "");
        self.difficulty = root.number_or("difficulty", 1.0) as i32;
        self.actor_health = root.number_or("actorHealth", 1.0);
        self.real_time = root.string_or("realTime", "");
        // The actor's object as it was written (its text, for `game::Actor`'s reader).
        let object_text = |name: &str| {
            root.find(name)
                .filter(|value| value.is_object())
                .and_then(|value| text.get(value.span.clone()))
                .unwrap_or_default()
                .to_string()
        };
        self.actor = object_text("actor");
        self.world = object_text("world");
        self.engine = object_text("engine");
        !self.level.is_empty()
    }

    pub fn write(&self, file: &Path) -> bool {
        write_file_atomic(file, self.to_json().as_bytes()).is_ok()
    }

    pub fn read(&mut self, file: &Path) -> bool {
        match std::fs::read(file) {
            Ok(bytes) => self.from_json(&String::from_utf8_lossy(&bytes)),
            Err(_) => false,
        }
    }
}

/// A file in the saves folder as the load dialog lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedGameFile {
    /// With the extension, such as "zaton_1.scop".
    pub name: String,
    pub size: u64,
    /// Seconds since 1970 (UTC).
    pub modified: i64,
}

/// Returns the saved games' extension for a game: ".scop" for "cop_original",
/// and ".sav" for the others.
pub fn saved_game_extension(game: &str) -> &'static str {
    if game.starts_with("cop") || game.starts_with("anomaly") {
        ".scop"
    } else {
        ".sav"
    }
}

/// Returns the files in a folder matching a mask ("*.scop", "name.dds", "*"),
/// newest first.
pub fn list_saved_games(folder: &Path, mask: &str) -> Vec<SavedGameFile> {
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return files;
    };
    for entry in entries {
        let Ok(entry) = entry else { break };
        let Ok(data) = std::fs::metadata(entry.path()) else {
            continue;
        };
        if !data.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        // The mask is matched against the name's bytes, as the C++ had them.
        if !mask.is_empty()
            && mask != "*"
            && !wildcard_match(mask, &from_game_bytes(name.as_bytes()))
        {
            continue;
        }
        let modified = match data
            .modified()
            .map(|time| time.duration_since(std::time::UNIX_EPOCH))
        {
            Ok(Ok(since)) => since.as_secs() as i64,
            Ok(Err(before)) => -(before.duration().as_secs_f64().ceil() as i64),
            Err(_) => 0,
        };
        files.push(SavedGameFile {
            name,
            size: data.len(),
            modified,
        });
    }
    files.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.name.as_bytes().cmp(b.name.as_bytes()))
    });
    files
}

/// Returns the newest saved game's name (without the extension) for an
/// extension, or "".
pub fn last_saved_game(folder: &Path, extension: &str) -> String {
    let files = list_saved_games(folder, &format!("*{extension}"));
    let Some(first) = files.first() else {
        return String::new();
    };
    let length = first.name.len().saturating_sub(extension.len());
    String::from_utf8_lossy(&first.name.as_bytes()[..length]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_io::test_folder;
    use std::time::Duration;

    #[test]
    fn saved_games() {
        let dir = test_folder("saves");
        let mut save = SavedGame {
            game: "cop_original".into(),
            level: "jupiter".into(),
            ..SavedGame::default()
        };
        save.position[0] = 1.5;
        save.position[2] = -300.25;
        save.yaw = 90.0;
        save.game_time = 63_478_627_200_123;
        save.time_of_day = 21.5 * 3600.0;
        save.weather = "default_rain".into();
        save.actor = "{\"money\": 2500, \"items\": [{\"section\": \"medkit\"}]}".into();
        // Extensions as the games name them.
        assert_eq!(
            (
                saved_game_extension("cop_original"),
                saved_game_extension("soc_ee"),
                saved_game_extension("anomaly")
            ),
            (".scop", ".sav", ".scop")
        );
        assert!(save.write(&dir.join("first.scop")));
        let mut read = SavedGame::default();
        assert!(read.read(&dir.join("first.scop")));
        assert_eq!(read, save); // read back as written, the actor's part too
        assert!(
            !read.from_json("{\"other\": 1}")
                && !read.from_json("[]")
                && !read.from_json("{\"noolithSave\": 3, \"level\": \"x\"}")
        );
        assert!(!SavedGame::default().from_json("{\"noolithSave\": 1}")); // no level
        let mut v2 = save.clone();
        v2.version = 2;
        v2.engine = "{\"objects\": []}".into();
        let mut read_v2 = SavedGame::default();
        assert!(read_v2.from_json(&v2.to_json()) && read_v2 == v2);

        // The text is the C++'s, number for number.
        let expected = "{\n  \"noolithSave\": 1,\n  \"game\": \"cop_original\",\n  \"level\": \"jupiter\",\n  \"position\": [1.5, 0, -300.25],\n  \"yaw\": 90,\n  \"pitch\": 0,\n  \"gameTime\": 63478627200123,\n  \"timeOfDay\": 77400,\n  \"weather\": \"default_rain\",\n  \"difficulty\": 1,\n  \"actorHealth\": 1,\n  \"realTime\": \"\",\n  \"actor\": {\"money\": 2500, \"items\": [{\"section\": \"medkit\"}]}\n}\n";
        assert_eq!(save.to_json(), expected);
        save.world = "{\"items\": []}".into();
        assert!(
            save.to_json()
                .ends_with("\"medkit\"}]},\n  \"world\": {\"items\": []}\n}\n")
        );
        save.actor.clear();
        assert!(
            save.to_json()
                .ends_with("\"realTime\": \"\",\n  \"world\": {\"items\": []}\n}\n")
        );
        save.world.clear();
        assert!(save.to_json().ends_with("\"realTime\": \"\"\n}\n"));

        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        save.level = "zaton".into();
        assert!(save.write(&dir.join("second.scop")));
        // The newest by time written. It is set, so that the test doesn't depend on the
        // clock's resolution.
        let second = std::fs::metadata(dir.join("second.scop"))
            .unwrap()
            .modified()
            .unwrap();
        std::fs::File::options()
            .write(true)
            .open(dir.join("first.scop"))
            .unwrap()
            .set_modified(second - Duration::from_secs(3600))
            .unwrap();
        let files = list_saved_games(&dir, "*.SCOP");
        assert!(
            files.len() == 2
                && files[0].name == "second.scop"
                && files[0].modified - files[1].modified == 3600
                && files[1].size > 100
        );
        assert_eq!(list_saved_games(&dir, "*").len(), 3);
        assert_eq!(list_saved_games(&dir, "first.*").len(), 1);
        assert_eq!(last_saved_game(&dir, ".scop"), "second"); // the last one by name
        assert_eq!(last_saved_game(&dir, ".sav"), "");
        assert!(list_saved_games(&dir.join("missing"), "*").is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
