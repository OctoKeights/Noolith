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

impl std::fmt::Display for Game {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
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

impl std::fmt::Display for Edition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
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

impl std::fmt::Display for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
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
        match (self.game, self.edition) {
            (Game::Anomaly, _) => self.game.short().to_string(),
            (game, Edition::Enhanced) => format!("{}_ee", game.short()),
            (game, Edition::Original) => format!("{}_original", game.short()),
        }
    }
}

fn file_name_lower(path: &Path) -> String {
    lower(&path.file_name().unwrap_or_default().to_string_lossy())
}

/// The store a file in a game's folder shows the game is from.
fn store_of_file(name: &str) -> Option<Store> {
    match name {
        "galaxyconfig.json" => Some(Store::Gog),
        _ if name.starts_with("goggame-") => Some(Store::Gog),
        "steam_api.dll" | "steam_api64.dll" | "steam_appid.txt" => Some(Store::Steam),
        ".egstore" => Some(Store::Epic),
        _ => None,
    }
}

fn detect_store(root: &Path) -> Store {
    let mut found = None;
    let _ = for_each_directory_entry(root, false, &mut |path| {
        if found.is_none() {
            found = store_of_file(&file_name_lower(path));
        }
    });
    if let Some(store) = found {
        return store;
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

/// Returns the three digits of the version an Anomaly update note reaches:
/// "changes152to153.txt" gives "153".
fn anomaly_note_version(name: &[u8]) -> Option<[u8; 3]> {
    let to = name.windows(2).position(|pair| pair == b"to")?;
    if !name.starts_with(b"changes") || name.len() < to + 2 + 3 + 4 {
        return None;
    }
    let digits: [u8; 3] = name[to + 2..to + 5].try_into().ok()?;
    digits.iter().all(u8::is_ascii_digit).then_some(digits)
}

/// Returns the newest version Anomaly's update notes reach:
/// "changes152to153.txt" gives "1.5.3".
fn anomaly_version(root: &Path) -> String {
    let Ok(entries) = std::fs::read_dir(root) else {
        return String::new();
    };
    entries
        .map_while(Result::ok)
        .filter_map(|entry| anomaly_note_version(entry.file_name().to_string_lossy().as_bytes()))
        .max()
        .map(|digits| digits.map(char::from))
        .map_or_else(String::new, |[major, minor, patch]| {
            format!("{major}.{minor}.{patch}")
        })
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
    if let Some(rest) = text.strip_prefix(r"\\?\")
        && rest.as_bytes().get(1) == Some(&b':')
    {
        return PathBuf::from(rest.to_string());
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
pub fn identify_install(folder: &Path) -> Option<GameInstall> {
    if !is_directory(folder) {
        return None;
    }
    let root = canonical(folder);
    let exists = |parts: &[&str]| root.join(parts.iter().collect::<PathBuf>()).exists();
    let mut install = GameInstall {
        root: root.clone(),
        ..GameInstall::default()
    };

    // Enhanced Editions: a 64-bit xrEngine.exe in the root, with a per-game
    // fsgame_<id>.ltx.
    let enhanced = [Game::ShadowOfChernobyl, Game::ClearSky, Game::CallOfPripyat]
        .into_iter()
        .map(|game| (game, format!("fsgame_{}.ltx", game.short())))
        .find(|(_, fsgame)| exists(&[fsgame.as_str()]));
    if enhanced.is_some() || exists(&["xrEngine.exe"]) {
        let (game, fsgame) = enhanced?;
        install.edition = Edition::Enhanced;
        install.game = game;
        install.fsgame = root.join(fsgame);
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

    let (game, final_patch) = original_game(exists)?;
    install.game = game;
    if exists(final_patch.file) {
        install.patch = final_patch.version.to_string();
    }
    install.store = detect_store(&root);
    Some(install)
}

/// A patch's version, and a file it adds that shows it is installed.
struct Patch {
    file: &'static [&'static str],
    version: &'static str,
}

/// Identifies one of the original (2007-2010) games by its files, and gives its
/// final patch.
fn original_game(exists: impl Fn(&[&str]) -> bool) -> Option<(Game, Patch)> {
    // Shadow of Chernobyl's original: archives gamedata.db* in the root, and the
    // XR_3DA.exe launcher.
    if exists(&["bin", "XR_3DA.exe"]) || exists(&["gamedata.db0"]) {
        let patch = Patch {
            file: &["gamedata.dbd"],
            version: "1.0006",
        };
        return Some((Game::ShadowOfChernobyl, patch));
    }
    // Call of Pripyat's original: the Stalker-COP.exe launcher or the DX11
    // renderer. Clear Sky shipped without either.
    if exists(&["Stalker-COP.exe"])
        || exists(&["bin", "xrRender_R4.dll"])
        || exists(&["patches", "xpatch_02.db"])
        || exists(&["patches", "xpatch_01.db"])
    {
        let patch = Patch {
            file: &["patches", "xpatch_02.db"],
            version: "1.6.02",
        };
        return Some((Game::CallOfPripyat, patch));
    }
    if exists(&["resources", "configs.db"]) || exists(&["bin", "xrEngine.exe"]) {
        let patch = Patch {
            file: &["patches", "xpatch_10.db"],
            version: "1.5.10",
        };
        return Some((Game::ClearSky, patch));
    }
    None
}

/// Returns the quoted text after a quoted key in a launcher's file, from `from`
/// on: the C++'s `"key"\s*"([^"]+)"` (Steam's libraryfolders.vdf) or, with a
/// colon, `"key"\s*:\s*"([^"]+)"` (an Epic manifest). Gives the text and where
/// the match ended.
#[cfg(any(windows, noolith_check_windows, test))]
fn quoted_value<'a>(
    text: &'a [u8],
    key: &str,
    colon: bool,
    from: usize,
) -> Option<(&'a [u8], usize)> {
    let quoted = format!("\"{key}\"");
    let quoted = quoted.as_bytes();
    // `\s`: what C's `isspace` counts.
    let skip_space = |at: usize| {
        at + text
            .get(at..)
            .unwrap_or_default()
            .iter()
            .take_while(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\x0B' | b'\x0C' | b'\r'))
            .count()
    };
    let mut start = from;
    while let Some(found) = text
        .get(start..)?
        .windows(quoted.len())
        .position(|part| part == quoted)
    {
        let at = start + found;
        start = at + 1;
        let mut position = skip_space(at + quoted.len());
        if colon {
            if text.get(position) != Some(&b':') {
                continue;
            }
            position = skip_space(position + 1);
        }
        if text.get(position) != Some(&b'"') {
            continue;
        }
        let value = &text[position + 1..];
        if let Some(length) = value.iter().position(|&byte| byte == b'"')
            && length > 0
        {
            return Some((&value[..length], position + 1 + length + 1));
        }
    }
    None
}

/// Returns a path as a launcher's file writes it (backslashes doubled) as a
/// path.
#[cfg(any(windows, noolith_check_windows, test))]
fn launcher_path(escaped: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(escaped).replace("\\\\", "\\"))
}

/// Returns the library folders Steam's libraryfolders.vdf names.
#[cfg(any(windows, noolith_check_windows, test))]
fn steam_libraries(vdf: &[u8]) -> Vec<PathBuf> {
    let mut libraries = Vec::new();
    let mut from = 0;
    while let Some((path, end)) = quoted_value(vdf, "path", false, from) {
        libraries.push(launcher_path(path));
        from = end;
    }
    libraries
}

/// Returns the folder an Epic Games Launcher manifest (*.item) installs to.
#[cfg(any(windows, noolith_check_windows, test))]
fn epic_install_location(manifest: &[u8]) -> Option<PathBuf> {
    quoted_value(manifest, "InstallLocation", true, 0).map(|(path, _)| launcher_path(path))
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

    /// GOG Galaxy: HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<id>\path.
    fn gog_folders() -> Vec<PathBuf> {
        [
            "HKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\GOG.com\\Games",
            "HKEY_LOCAL_MACHINE\\SOFTWARE\\GOG.com\\Games",
        ]
        .into_iter()
        .flat_map(|root| {
            export(root)
                .into_iter()
                .filter(move |key| key.child_of(root).is_some())
        })
        .map(|key| PathBuf::from(key.value("path").unwrap_or_default()))
        .collect()
    }

    /// Steam: every library in libraryfolders.vdf, and every folder under
    /// steamapps\common.
    fn steam_folders() -> Vec<PathBuf> {
        let mut steam = reg_string("HKEY_CURRENT_USER\\Software\\Valve\\Steam", "SteamPath");
        if steam.is_empty() {
            steam = reg_string(
                "HKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\Valve\\Steam",
                "InstallPath",
            );
        }
        if steam.is_empty() {
            return Vec::new();
        }
        let steam = PathBuf::from(steam);
        let vdf =
            std::fs::read(steam.join("steamapps").join("libraryfolders.vdf")).unwrap_or_default();
        let mut libraries = vec![steam];
        libraries.extend(steam_libraries(&vdf));
        let mut folders = Vec::new();
        for library in libraries {
            let _ = for_each_directory_entry(
                &library.join("steamapps").join("common"),
                false,
                &mut |path| {
                    if is_directory(path) {
                        folders.push(path.to_path_buf());
                    }
                },
            );
        }
        folders
    }

    /// Epic: %ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item (JSON with
    /// `InstallLocation`).
    fn epic_folders() -> Vec<PathBuf> {
        let Some(program_data) = std::env::var_os("ProgramData") else {
            return Vec::new();
        };
        let manifests = PathBuf::from(program_data)
            .join("Epic")
            .join("EpicGamesLauncher")
            .join("Data")
            .join("Manifests");
        let mut folders = Vec::new();
        let _ = for_each_directory_entry(&manifests, false, &mut |path| {
            let is_item = path
                .extension()
                .is_some_and(|extension| lower(&extension.to_string_lossy()) == "item");
            if is_item
                && let Some(location) =
                    epic_install_location(&std::fs::read(path).unwrap_or_default())
            {
                folders.push(location);
            }
        });
        folders
    }

    /// The installs the stores know of, as [`super::find_installs`] gives them.
    pub fn installs() -> Vec<GameInstall> {
        /// Returns the folders a store keeps its games in.
        type Finder = fn() -> Vec<PathBuf>;
        let sources: [(Store, Finder); 3] = [
            (Store::Gog, gog_folders),
            (Store::Steam, steam_folders),
            (Store::Epic, epic_folders),
        ];
        let mut seen = std::collections::BTreeSet::new();
        sources
            .into_iter()
            .flat_map(|(store, folders)| folders().into_iter().map(move |folder| (store, folder)))
            .filter(|(_, folder)| !folder.as_os_str().is_empty())
            .filter_map(|(store, folder)| {
                identify_install(&folder).map(|install| GameInstall { store, ..install })
            })
            .filter(|install| seen.insert(lower(&crate::paths::path_to_utf8(&install.root))))
            .collect()
    }
}

/// Finds installs through GOG Galaxy, Steam and the Epic Games Launcher, with
/// duplicate folders removed. Windows only: an empty list elsewhere.
pub fn find_installs() -> Vec<GameInstall> {
    #[cfg(any(windows, noolith_check_windows))]
    {
        stores::installs()
    }
    #[cfg(not(any(windows, noolith_check_windows)))]
    {
        Vec::new()
    }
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
