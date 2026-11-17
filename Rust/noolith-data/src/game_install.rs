//! Finding and identifying S.T.A.L.K.E.R. installs (any store, any edition),
//! and S.T.A.L.K.E.R. Anomaly, the standalone game built on Call of Pripyat's
//! engine and data formats. The port of
//! `Converter/NoolithData/src/GameInstall.cpp`.

use crate::file_io::{for_each_directory_entry, is_directory};
use crate::text::lower;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Game {
    ShadowOfChernobyl,
    ClearSky,
    #[default]
    CallOfPripyat,
    /// S.T.A.L.K.E.R. Anomaly (the X-Ray Monolith engine): Call of Pripyat's
    /// formats, with all three games' levels.
    Anomaly,
}

impl Game {
    pub fn as_str(self) -> &'static str {
        match self {
            Game::ShadowOfChernobyl => "Shadow of Chernobyl",
            Game::ClearSky => "Clear Sky",
            Game::CallOfPripyat => "Call of Pripyat",
            Game::Anomaly => "Anomaly",
        }
    }

    /// Returns "soc", "cs", "cop" or "anomaly".
    pub fn short(self) -> &'static str {
        match self {
            Game::ShadowOfChernobyl => "soc",
            Game::ClearSky => "cs",
            Game::CallOfPripyat => "cop",
            Game::Anomaly => "anomaly",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Edition {
    /// The 2007-2010 releases at their final patches.
    #[default]
    Original,
    /// The 2025 Enhanced Editions (Legends of the Zone Trilogy).
    Enhanced,
}

impl Edition {
    pub fn as_str(self) -> &'static str {
        match self {
            Edition::Enhanced => "Enhanced Edition",
            Edition::Original => "Original",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Store {
    #[default]
    Unknown,
    Gog,
    Steam,
    Epic,
}

impl Store {
    pub fn as_str(self) -> &'static str {
        match self {
            Store::Gog => "GOG",
            Store::Steam => "Steam",
            Store::Epic => "Epic",
            Store::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameInstall {
    pub root: PathBuf,
    pub game: Game,
    pub edition: Edition,
    pub store: Store,
    /// Such as "1.6.02" (Anomaly: "1.5.3") when it can be determined from the
    /// files, or else empty.
    pub patch: String,
    /// The install's fsgame.ltx (fsgame_<game>.ltx in the Enhanced Editions).
    pub fsgame: PathBuf,
}

impl GameInstall {
    /// Returns the install's converted data folder name: "soc_original", "cop_ee",
    /// ... or "anomaly".
    pub fn name(&self) -> String {
        // Anomaly has one edition. The games have their 2007-2010 originals and the
        // 2025 Enhanced Editions.
        if self.game == Game::Anomaly {
            return self.game.short().to_string();
        }
        format!(
            "{}{}",
            self.game.short(),
            if self.edition == Edition::Enhanced {
                "_ee"
            } else {
                "_original"
            }
        )
    }
}

fn file_name_lower(path: &Path) -> String {
    lower(
        &path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
    )
}

fn detect_store(root: &Path) -> Store {
    let mut found = Store::Unknown;
    let _ = for_each_directory_entry(root, false, &mut |path| {
        let name = file_name_lower(path);
        if found != Store::Unknown {
            return;
        }
        if name.starts_with("goggame-") || name == "galaxyconfig.json" {
            found = Store::Gog;
        } else if name == "steam_api.dll" || name == "steam_api64.dll" || name == "steam_appid.txt"
        {
            found = Store::Steam;
        } else if name == ".egstore" {
            found = Store::Epic;
        }
    });
    if found != Store::Unknown {
        return found;
    }
    if root.join("bin").join("steam_api.dll").exists() {
        return Store::Steam;
    }
    // Steam installs live under ...\steamapps\common\<game>.
    let parent = root.parent();
    let grandparent = parent.and_then(Path::parent);
    if parent.map(file_name_lower).as_deref() == Some("common")
        && grandparent.map(file_name_lower).as_deref() == Some("steamapps")
    {
        return Store::Steam;
    }
    Store::Unknown
}

/// Returns the newest version Anomaly's update notes reach:
/// "changes152to153.txt" gives "1.5.3".
fn anomaly_version(root: &Path) -> String {
    let mut best = String::new();
    let mut best_number = -1i32;
    let Ok(entries) = std::fs::read_dir(root) else {
        return best;
    };
    for entry in entries {
        let Ok(entry) = entry else { break };
        let name = entry.file_name().to_string_lossy().into_owned();
        let name = name.as_bytes();
        let Some(to) = name.windows(2).position(|pair| pair == b"to") else {
            continue;
        };
        if !name.starts_with(b"changes") || name.len() < to + 2 + 3 + 4 {
            continue;
        }
        let digits = &name[to + 2..to + 5];
        if !digits.iter().all(u8::is_ascii_digit) {
            continue;
        }
        let number = digits
            .iter()
            .fold(0i32, |sum, digit| sum * 10 + i32::from(digit - b'0'));
        if number > best_number {
            best_number = number;
            best = format!(
                "{}.{}.{}",
                digits[0] as char, digits[1] as char, digits[2] as char
            );
        }
    }
    best
}

/// `std::filesystem::weakly_canonical` for a folder that exists: its absolute
/// path with links followed, in the form the player would write it.
fn canonical(path: &Path) -> PathBuf {
    let Ok(full) = std::fs::canonicalize(path) else {
        return path.to_path_buf();
    };
    plain_windows_path(full)
}

/// Windows gives canonical paths in its "\\?\" form, and the rest of the
/// program (and the C++) names them the ordinary way.
#[cfg(windows)]
fn plain_windows_path(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        if rest.as_bytes().get(1) == Some(&b':') {
            return PathBuf::from(rest.to_string());
        }
    }
    path
}

#[cfg(not(windows))]
fn plain_windows_path(path: PathBuf) -> PathBuf {
    path
}

/// Identifies the game and edition from the files in a folder. Returns nothing
/// if it isn't a recognised S.T.A.L.K.E.R. install. The store is set from
/// store-specific files when present.
pub fn identify_install(root_in: &Path) -> Option<GameInstall> {
    if !is_directory(root_in) {
        return None;
    }
    let root = canonical(root_in);
    let exists = |parts: &[&str]| {
        parts
            .iter()
            .fold(root.clone(), |path, part| path.join(part))
            .exists()
    };
    let mut install = GameInstall {
        root: root.clone(),
        ..GameInstall::default()
    };

    // Enhanced Editions: a 64-bit xrEngine.exe in the root, with a per-game
    // fsgame_<id>.ltx.
    if exists(&["xrEngine.exe"])
        || exists(&["fsgame_soc.ltx"])
        || exists(&["fsgame_cs.ltx"])
        || exists(&["fsgame_cop.ltx"])
    {
        install.edition = Edition::Enhanced;
        if exists(&["fsgame_soc.ltx"]) {
            install.game = Game::ShadowOfChernobyl;
        } else if exists(&["fsgame_cs.ltx"]) {
            install.game = Game::ClearSky;
        } else if exists(&["fsgame_cop.ltx"]) {
            install.game = Game::CallOfPripyat;
        } else {
            return None;
        }
        install.fsgame = root.join(format!("fsgame_{}.ltx", install.game.short()));
        install.store = detect_store(&root);
        return Some(install);
    }

    if !exists(&["fsgame.ltx"]) {
        return None;
    }
    install.edition = Edition::Original;
    install.fsgame = root.join("fsgame.ltx");

    // Anomaly: its launcher, or its engine builds in bin\ (AnomalyDX11.exe and the
    // others). Its version is the newest of the changes<from>to<to>.txt notes
    // shipped in the root ("1.5.3").
    if exists(&["AnomalyLauncher.exe"])
        || exists(&["bin", "AnomalyDX11.exe"])
        || exists(&["bin", "AnomalyDX11AVX.exe"])
        || exists(&["bin", "AnomalyDX9.exe"])
    {
        install.game = Game::Anomaly;
        install.patch = anomaly_version(&root);
        install.store = detect_store(&root);
        return Some(install);
    }

    // Shadow of Chernobyl's original: archives gamedata.db* in the root, and the
    // XR_3DA.exe launcher.
    if exists(&["bin", "XR_3DA.exe"]) || exists(&["gamedata.db0"]) {
        install.game = Game::ShadowOfChernobyl;
        if exists(&["gamedata.dbd"]) {
            install.patch = "1.0006".to_string();
        }
    }
    // Call of Pripyat's original: the Stalker-COP.exe launcher or the DX11
    // renderer. Clear Sky shipped without either.
    else if exists(&["Stalker-COP.exe"])
        || exists(&["bin", "xrRender_R4.dll"])
        || exists(&["patches", "xpatch_02.db"])
        || exists(&["patches", "xpatch_01.db"])
    {
        install.game = Game::CallOfPripyat;
        if exists(&["patches", "xpatch_02.db"]) {
            install.patch = "1.6.02".to_string();
        }
    } else if exists(&["resources", "configs.db"]) || exists(&["bin", "xrEngine.exe"]) {
        install.game = Game::ClearSky;
        if exists(&["patches", "xpatch_10.db"]) {
            install.patch = "1.5.10".to_string();
        }
    } else {
        return None;
    }
    install.store = detect_store(&root);
    Some(install)
}

/// Returns the quoted text after a quoted key in a launcher's file, from `from`
/// on: the C++'s `"key"\s*"([^"]+)"` (Steam's libraryfolders.vdf) or, with a
/// colon, `"key"\s*:\s*"([^"]+)"` (an Epic manifest). Gives the text and where
/// the match ended.
#[cfg_attr(not(windows), allow(dead_code))]
fn quoted_value(text: &[u8], key: &str, colon: bool, from: usize) -> Option<(Vec<u8>, usize)> {
    let quoted = format!("\"{key}\"");
    let quoted = quoted.as_bytes();
    let space = |c: u8| matches!(c, b' ' | b'\t' | b'\n' | b'\x0B' | b'\x0C' | b'\r');
    let mut start = from;
    while start + quoted.len() <= text.len() {
        let at = start
            + text[start..]
                .windows(quoted.len())
                .position(|part| part == quoted)?;
        let mut pos = at + quoted.len();
        let skip = |pos: &mut usize| {
            while *pos < text.len() && space(text[*pos]) {
                *pos += 1;
            }
        };
        skip(&mut pos);
        let mut matched = true;
        if colon {
            matched = text.get(pos) == Some(&b':');
            pos += 1;
            skip(&mut pos);
        }
        if matched && text.get(pos) == Some(&b'"') {
            let begin = pos + 1;
            if let Some(length) = text[begin..].iter().position(|&c| c == b'"') {
                if length > 0 {
                    return Some((text[begin..begin + length].to_vec(), begin + length + 1));
                }
            }
        }
        start = at + 1;
    }
    None
}

/// Returns a path as a launcher's file writes it (backslashes doubled) as a
/// path.
#[cfg_attr(not(windows), allow(dead_code))]
fn launcher_path(escaped: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(escaped).replace("\\\\", "\\"))
}

/// Returns the library folders Steam's libraryfolders.vdf names.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn steam_libraries(vdf: &[u8]) -> Vec<PathBuf> {
    let mut libraries = Vec::new();
    let mut from = 0;
    while let Some((path, end)) = quoted_value(vdf, "path", false, from) {
        libraries.push(launcher_path(&path));
        from = end;
    }
    libraries
}

/// Returns the folder an Epic Games Launcher manifest (*.item) installs to.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn epic_install_location(manifest: &[u8]) -> Option<PathBuf> {
    quoted_value(manifest, "InstallLocation", true, 0).map(|(path, _)| launcher_path(&path))
}

/// A registry key as `reg export` writes it: its full name and its text values.
#[cfg(any(windows, noolith_check_windows, test))]
#[derive(Debug, Default, PartialEq)]
struct RegistryKey {
    name: String,
    values: Vec<(String, String)>,
}

#[cfg(any(windows, noolith_check_windows, test))]
impl RegistryKey {
    /// Returns a text value by its name, whatever its case.
    fn value(&self, name: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Returns the name of a key directly under `root`, if this is one.
    fn child_of(&self, root: &str) -> Option<&str> {
        let head = self.name.get(..root.len())?;
        let rest = self.name[root.len()..].strip_prefix('\\')?;
        (head.eq_ignore_ascii_case(root) && !rest.is_empty() && !rest.contains('\\'))
            .then_some(rest)
    }
}

/// Reads a `.reg` file as `reg export` writes it (UTF-16 with a byte order
/// mark): its keys in order, each with its text (`REG_SZ`) values. Values of
/// other kinds are left out.
#[cfg(any(windows, noolith_check_windows, test))]
fn parse_reg_export(bytes: &[u8]) -> Vec<RegistryKey> {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .collect();
    let text = String::from_utf16_lossy(units.strip_prefix(&[0xFEFF]).unwrap_or(&units));
    let mut keys: Vec<RegistryKey> = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            keys.push(RegistryKey {
                name: name.to_string(),
                values: Vec::new(),
            });
        } else if let (Some(key), Some(value)) = (keys.last_mut(), reg_string_value(line)) {
            key.values.push(value);
        }
    }
    keys
}

/// A `"name"="text"` line of a `.reg` file, unescaped. `@` names a key's
/// default value, which is given here with an empty name.
#[cfg(any(windows, noolith_check_windows, test))]
fn reg_string_value(line: &str) -> Option<(String, String)> {
    let (name, rest) = match line.strip_prefix('@') {
        Some(rest) => (String::new(), rest),
        None => reg_quoted(line)?,
    };
    let (value, rest) = reg_quoted(rest.strip_prefix('=')?)?;
    rest.trim().is_empty().then_some((name, value))
}

/// The quoted string at the start of `text`, unescaped, and what follows it.
#[cfg(any(windows, noolith_check_windows, test))]
fn reg_quoted(text: &str) -> Option<(String, &str)> {
    let inner = text.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = inner.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &inner[i + 1..])),
            '\\' => out.push(chars.next()?.1),
            c => out.push(c),
        }
    }
    None
}

/// Where the stores keep their games, from Windows' registry and the launchers'
/// own files.
#[cfg(any(windows, noolith_check_windows))]
mod stores {
    use super::*;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Returns a registry key and every key under it, or nothing when the key
    /// isn't there. They are read with `reg export`, whose file is UTF-16, so
    /// that a path in any alphabet comes through.
    fn export(key: &str) -> Vec<RegistryKey> {
        static RUNS: AtomicU32 = AtomicU32::new(0);
        let file = std::env::temp_dir().join(format!(
            "noolith-registry-{}-{}.reg",
            std::process::id(),
            RUNS.fetch_add(1, Ordering::Relaxed)
        ));
        let reg = std::env::var_os("SystemRoot")
            .map(|root| PathBuf::from(root).join("System32").join("reg.exe"))
            .unwrap_or_else(|| PathBuf::from("reg.exe"));
        let mut command = Command::new(reg);
        command
            .arg("export")
            .arg(key)
            .arg(&file)
            .arg("/y")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW, so that no console flashes up over the game.
            command.creation_flags(0x0800_0000);
        }
        let exported = command.status().is_ok_and(|status| status.success());
        let bytes = if exported {
            std::fs::read(&file).unwrap_or_default()
        } else {
            Vec::new()
        };
        let _ = std::fs::remove_file(&file);
        parse_reg_export(&bytes)
    }

    /// Returns a text value of a registry key, or empty if it isn't there.
    fn reg_string(key: &str, value: &str) -> String {
        export(key)
            .iter()
            .find(|k| k.name.eq_ignore_ascii_case(key))
            .and_then(|k| k.value(value))
            .unwrap_or_default()
            .to_string()
    }

    fn add_candidate(out: &mut Vec<PathBuf>, path: PathBuf) {
        if !path.as_os_str().is_empty() {
            out.push(path);
        }
    }

    /// GOG Galaxy: HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<id>\path.
    pub fn find_gog(out: &mut Vec<PathBuf>) {
        for root in [
            "HKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\GOG.com\\Games",
            "HKEY_LOCAL_MACHINE\\SOFTWARE\\GOG.com\\Games",
        ] {
            for key in export(root) {
                if key.child_of(root).is_some() {
                    add_candidate(out, PathBuf::from(key.value("path").unwrap_or_default()));
                }
            }
        }
    }

    /// Steam: every library in libraryfolders.vdf, and every folder under
    /// steamapps\common.
    pub fn find_steam(out: &mut Vec<PathBuf>) {
        let mut steam = reg_string("HKEY_CURRENT_USER\\Software\\Valve\\Steam", "SteamPath");
        if steam.is_empty() {
            steam = reg_string(
                "HKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\Valve\\Steam",
                "InstallPath",
            );
        }
        if steam.is_empty() {
            return;
        }
        let steam = PathBuf::from(steam);
        let vdf =
            std::fs::read(steam.join("steamapps").join("libraryfolders.vdf")).unwrap_or_default();
        let mut libraries = vec![steam];
        libraries.extend(steam_libraries(&vdf));
        for library in libraries {
            let _ = for_each_directory_entry(
                &library.join("steamapps").join("common"),
                false,
                &mut |path| {
                    if is_directory(path) {
                        add_candidate(out, path.to_path_buf());
                    }
                },
            );
        }
    }

    /// Epic: %ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item (JSON with
    /// `InstallLocation`).
    pub fn find_epic(out: &mut Vec<PathBuf>) {
        let Some(program_data) = std::env::var_os("ProgramData") else {
            return;
        };
        let manifests = PathBuf::from(program_data)
            .join("Epic")
            .join("EpicGamesLauncher")
            .join("Data")
            .join("Manifests");
        let _ = for_each_directory_entry(&manifests, false, &mut |path| {
            let extension = path
                .extension()
                .map(|e| lower(&e.to_string_lossy()))
                .unwrap_or_default();
            if extension != "item" {
                return;
            }
            let json = std::fs::read(path).unwrap_or_default();
            if let Some(location) = epic_install_location(&json) {
                add_candidate(out, location);
            }
        });
    }
}

/// Finds installs through GOG Galaxy, Steam and the Epic Games Launcher, with
/// duplicate folders removed. Windows only: an empty list elsewhere.
pub fn find_installs() -> Vec<GameInstall> {
    #[allow(unused_mut)]
    let mut result = Vec::new();
    #[cfg(any(windows, noolith_check_windows))]
    {
        /// Adds the folders a store keeps its games in.
        type Finder = fn(&mut Vec<PathBuf>);
        let sources: [(Store, Finder); 3] = [
            (Store::Gog, stores::find_gog),
            (Store::Steam, stores::find_steam),
            (Store::Epic, stores::find_epic),
        ];
        let mut seen = std::collections::BTreeSet::new();
        for (store, find) in sources {
            let mut candidates = Vec::new();
            find(&mut candidates);
            for candidate in candidates {
                let Some(mut install) = identify_install(&candidate) else {
                    continue;
                };
                if !seen.insert(lower(&crate::paths::path_to_utf8(&install.root))) {
                    continue;
                }
                install.store = store;
                result.push(install);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_registry_export_gives_its_keys_and_text_values() {
        let text = "Windows Registry Editor Version 5.00\r\n\r\n\
            [HKEY_LOCAL_MACHINE\\SOFTWARE\\GOG.com\\Games]\r\n\r\n\
            [HKEY_LOCAL_MACHINE\\SOFTWARE\\GOG.com\\Games\\1207660413]\r\n\
            \"gameName\"=\"A game\"\r\n\
            \"PATH\"=\"C:\\\\Games\\\\Сталкер \\\"ТЧ\\\"\"\r\n\
            \"dependsOn\"=hex(7):00,00\r\n\
            \"count\"=dword:00000001\r\n\
            @=\"default\"\r\n\r\n\
            [HKEY_LOCAL_MACHINE\\SOFTWARE\\GOG.com\\Games\\1207660413\\deeper]\r\n\
            \"path\"=\"D:\\\\elsewhere\"\r\n";
        let mut bytes = vec![0xFF, 0xFE];
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let keys = parse_reg_export(&bytes);
        assert_eq!(keys.len(), 3);
        let root = "hkey_local_machine\\software\\gog.com\\games";
        let children: Vec<&str> = keys.iter().filter_map(|k| k.child_of(root)).collect();
        assert_eq!(children, ["1207660413"]);
        let game = &keys[1];
        assert_eq!(game.value("path"), Some("C:\\Games\\Сталкер \"ТЧ\""));
        assert_eq!(game.value(""), Some("default"));
        assert_eq!(game.value("count"), None);
        assert_eq!(game.values.len(), 3);
        assert_eq!(keys[2].value("path"), Some("D:\\elsewhere"));
        assert!(parse_reg_export(&[]).is_empty());
    }
    use crate::file_io::{test_folder, write_file_atomic};

    #[test]
    fn the_three_games_and_anomaly() {
        let root = test_folder("installs");
        assert!(identify_install(&root.join("missing")).is_none());
        assert!(identify_install(&root).is_none()); // no fsgame.ltx

        let soc = root.join("soc");
        write_file_atomic(&soc.join("fsgame.ltx"), b"").unwrap();
        assert!(identify_install(&soc).is_none()); // an fsgame.ltx alone is no game
        write_file_atomic(&soc.join("gamedata.db0"), b"").unwrap();
        write_file_atomic(&soc.join("gamedata.dbd"), b"").unwrap();
        let install = identify_install(&soc).unwrap();
        assert!(
            install.game == Game::ShadowOfChernobyl
                && install.patch == "1.0006"
                && install.name() == "soc_original"
        );
        assert!(install.fsgame.ends_with("fsgame.ltx") && install.store == Store::Unknown);

        let cs = root.join("steamapps").join("common").join("cs");
        write_file_atomic(&cs.join("fsgame.ltx"), b"").unwrap();
        write_file_atomic(&cs.join("resources").join("configs.db"), b"").unwrap();
        write_file_atomic(&cs.join("patches").join("xpatch_10.db"), b"").unwrap();
        let install = identify_install(&cs).unwrap();
        assert!(
            install.game == Game::ClearSky
                && install.patch == "1.5.10"
                && install.store == Store::Steam
                && install.name() == "cs_original"
        );

        let cop = root.join("cop");
        write_file_atomic(&cop.join("fsgame.ltx"), b"").unwrap();
        write_file_atomic(&cop.join("Stalker-COP.exe"), b"").unwrap();
        write_file_atomic(&cop.join("patches").join("xpatch_02.db"), b"").unwrap();
        write_file_atomic(&cop.join("goggame-1207660573.info"), b"").unwrap();
        let install = identify_install(&cop).unwrap();
        assert!(
            install.game == Game::CallOfPripyat
                && install.patch == "1.6.02"
                && install.store == Store::Gog
        );
        assert_eq!(
            (
                install.game.as_str(),
                install.edition.as_str(),
                install.store.as_str()
            ),
            ("Call of Pripyat", "Original", "GOG")
        );

        let ee = root.join("ee");
        write_file_atomic(&ee.join("xrEngine.exe"), b"").unwrap();
        assert!(identify_install(&ee).is_none()); // the engine without a game's fsgame
        write_file_atomic(&ee.join("fsgame_cs.ltx"), b"").unwrap();
        write_file_atomic(&ee.join(".egstore").join("x"), b"").unwrap();
        let install = identify_install(&ee).unwrap();
        assert!(
            install.game == Game::ClearSky
                && install.edition == Edition::Enhanced
                && install.store == Store::Epic
        );
        assert!(install.name() == "cs_ee" && install.fsgame.ends_with("fsgame_cs.ltx"));

        // Anomaly is recognised by its launcher, with its version from the update
        // notes.
        let anomaly = root.join("anomaly");
        write_file_atomic(&anomaly.join("fsgame.ltx"), b"").unwrap();
        write_file_atomic(&anomaly.join("AnomalyLauncher.exe"), b"").unwrap();
        write_file_atomic(&anomaly.join("changes151to152.txt"), b"").unwrap();
        write_file_atomic(&anomaly.join("changes152to153.txt"), b"").unwrap();
        write_file_atomic(&anomaly.join("changes.txt"), b"").unwrap();
        let install = identify_install(&anomaly).unwrap();
        assert!(
            install.game == Game::Anomaly
                && install.patch == "1.5.3"
                && install.name() == "anomaly"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_launchers_files() {
        let vdf = b"\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"label\"\t\t\"\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Games\"\n\t}\n\t\"path\" 5 \"path\"\"\"\n}\n";
        assert_eq!(
            steam_libraries(vdf),
            [
                PathBuf::from("C:\\Program Files (x86)\\Steam"),
                PathBuf::from("D:\\Games")
            ]
        );
        let item = b"{\n\t\"AppName\": \"x\",\n\t\"InstallLocation\" : \"E:\\\\Epic\\\\Stalker\",\n\t\"InstallLocation\": \"second\"\n}";
        assert_eq!(
            epic_install_location(item),
            Some(PathBuf::from("E:\\Epic\\Stalker"))
        );
        assert_eq!(
            epic_install_location(b"{\"InstallLocation\" \"no colon\"}"),
            None
        );
    }
}
