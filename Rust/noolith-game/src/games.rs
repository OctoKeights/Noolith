//! The converted games and their levels, and how their names are shown: the
//! port of `FNoolithLevelMenu::ListLevels` (Unreal's NoolithLevelMenu.cpp) and
//! of the loading screen's titles (NoolithLoadingScreen.cpp), both on the
//! `unreal-last` branch.

use std::path::Path;

/// The names of the folders in `folder`, sorted as Unreal sorted `FString`s
/// (ignoring case).
fn folders(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// Every converted level under the data root, as (game, level) in lower case:
/// each game folder's `levels/<name>` that has a `level.json`.
pub fn list_levels(data_root: &Path) -> Vec<(String, String)> {
    let mut levels = Vec::new();
    for game in folders(data_root) {
        for level in list_game_levels(&data_root.join(&game)) {
            levels.push((game.to_lowercase(), level));
        }
    }
    levels
}

/// Every converted level in one game folder (`<game_dir>/levels/<name>` with a
/// `level.json`), in lower case (`noolith.ListLevels`).
pub fn list_game_levels(game_dir: &Path) -> Vec<String> {
    let game_levels = game_dir.join("levels");
    folders(&game_levels)
        .into_iter()
        .filter(|level| game_levels.join(level).join("level.json").is_file())
        .map(|level| level.to_lowercase())
        .collect()
}

/// The installed games (by name) with no folder under the data root yet.
pub fn unconverted(data_root: &Path, installed: &[String]) -> Vec<String> {
    let games = folders(data_root);
    installed
        .iter()
        .filter(|name| !games.iter().any(|game| game.eq_ignore_ascii_case(name)))
        .cloned()
        .collect()
}

/// "Call of Pripyat - Enhanced Edition" for "cop_ee", "Anomaly" for
/// "anomaly" (`GameTitle`).
pub fn game_title(game: &str) -> String {
    let (short, edition) = game.split_once('_').unwrap_or((game, ""));
    let mut title = match short {
        "soc" => "Shadow of Chernobyl".to_owned(),
        "cs" => "Clear Sky".to_owned(),
        "cop" => "Call of Pripyat".to_owned(),
        "anomaly" => "Anomaly".to_owned(),
        _ => game.to_owned(),
    };
    if edition == "ee" {
        title.push_str(" - Enhanced Edition");
    }
    title
}

/// "Jupiter Underground" for "jupiter_underground" (`LevelTitle`).
pub fn level_title(level: &str) -> String {
    let mut title = String::new();
    let mut start = true;
    for c in level.chars() {
        if c == '_' {
            title.push(' ');
            start = true;
        } else if start {
            title.extend(c.to_uppercase());
            start = false;
        } else {
            title.push(c);
        }
    }
    title
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        assert_eq!(game_title("cop_ee"), "Call of Pripyat - Enhanced Edition");
        assert_eq!(game_title("soc_original"), "Shadow of Chernobyl");
        assert_eq!(game_title("anomaly"), "Anomaly");
        assert_eq!(game_title("mine"), "mine");
        assert_eq!(level_title("jupiter_underground"), "Jupiter Underground");
        assert_eq!(level_title("l01_escape"), "L01 Escape");
    }

    #[test]
    fn levels_and_games_not_converted() {
        let root = std::env::temp_dir().join(format!("noolith-game-levels-{}", std::process::id()));
        for (game, level, json) in [
            ("cop_original", "zaton", true),
            ("cop_original", "Jupiter", true),
            ("cop_original", "half_done", false),
            ("Anomaly", "l11_hospital", true),
        ] {
            let folder = root.join(game).join("levels").join(level);
            std::fs::create_dir_all(&folder).unwrap();
            if json {
                std::fs::write(folder.join("level.json"), "{}").unwrap();
            }
        }
        assert_eq!(
            list_levels(&root),
            [
                ("anomaly".to_owned(), "l11_hospital".to_owned()),
                ("cop_original".to_owned(), "jupiter".to_owned()),
                ("cop_original".to_owned(), "zaton".to_owned()),
            ]
        );
        let installed = ["anomaly".to_owned(), "soc_original".to_owned()];
        assert_eq!(unconverted(&root, &installed), ["soc_original"]);
        assert!(list_levels(&root.join("nothing")).is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
