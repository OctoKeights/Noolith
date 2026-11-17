//! A read-only view over a game install that resolves a path like
//! `textures\act\act_arm_1.dds` to its bytes, whether the file is in an archive
//! or loose in gamedata\. The port of
//! `Converter/NoolithData/src/VirtualFileSystem.cpp` (OpenXRay
//! `xrCore/LocatorAPI.cpp`).
//!
//! The mount order follows X-Ray: archives in the order fsgame.ltx names their
//! folders (within a folder, in plain suffix order), then loose files. Later
//! mounts override earlier ones.

use crate::archive::{Archive, ArchiveEntry, is_archive_file_name};
use crate::file_io::{for_each_directory_entry, is_directory, is_regular_file, message};
use crate::game_install::GameInstall;
use crate::paths::{
    compare_paths, lexically_normal, lexically_relative, normalize_game_path, path_to_utf8,
};
use crate::text::{from_game_bytes, lower, to_game_bytes};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Where a file's bytes are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VfsSource {
    /// In an archive: indices into [`Vfs::archives`] and that archive's entries.
    Archive { archive: usize, entry: usize },
    /// Loose on disk.
    Loose(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VfsFile {
    /// Normalized, and relative to gamedata\.
    pub path: String,
    pub source: VfsSource,
    pub size: u64,
}

/// Returns the sort key for archive suffixes: db0 < db9 < dba (Shadow of
/// Chernobyl, hex-style) and db9 < db10 (Enhanced Editions).
fn archive_sort_key(path: &Path) -> (String, i64) {
    let name = lower(
        &path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    );
    let dot = name.rfind('.').unwrap_or(0);
    let stem = &name[..dot];
    let extension = &name[dot + 1..];
    let kind = if extension.starts_with('x') { 3 } else { 2 };
    let suffix = extension.get(kind..).unwrap_or("");
    let mut order = -1i64; // plain ".db" first
    if !suffix.is_empty() {
        if suffix.bytes().all(|c| c.is_ascii_digit()) {
            order = suffix.parse().unwrap_or(1000);
        } else if suffix.len() == 1 {
            order = 10 + (i64::from(suffix.as_bytes()[0]) - i64::from(b'a'));
        } else {
            order = 1000;
        }
    }
    (
        format!("{stem}.{}", extension.get(..kind).unwrap_or(extension)),
        order,
    )
}

fn archives_in(dir: &Path, recursive: bool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if !is_directory(dir) {
        return found;
    }
    // A folder that can't be listed (fully) only loses its own archives.
    let _ = for_each_directory_entry(dir, recursive, &mut |path| {
        if is_regular_file(path) && is_archive_file_name(path) {
            found.push(path.to_path_buf());
        }
    });
    let parent = |p: &Path| p.parent().map(Path::to_path_buf).unwrap_or_default();
    found.sort_by(|a, b| {
        compare_paths(&parent(a), &parent(b))
            .then_with(|| archive_sort_key(a).cmp(&archive_sort_key(b)))
    });
    found
}

/// Converts an archive header's `entry_point` into a prefix relative to
/// gamedata\.
fn entry_point_prefix(entry_point: &str) -> String {
    let entry_point = normalize_game_path(entry_point);
    // `CLocatorAPI::LoadArchive`: a bare "gamedata" means $fs_root$\gamedata\.
    if entry_point == "gamedata" || entry_point == "gamedata\\" {
        return String::new();
    }
    for alias in ["$fs_root$\\gamedata\\", "$game_data$\\", "$fs_root$\\"] {
        if let Some(rest) = entry_point.strip_prefix(alias) {
            return rest.to_string();
        }
    }
    if let Some(rest) = entry_point.strip_prefix("$game_levels$\\") {
        return format!("levels\\{rest}");
    }
    entry_point
}

struct FsgamePath {
    /// Such as "$arch_dir_levels$".
    alias: String,
    path: PathBuf,
    recurse: bool,
}

fn trim_fsgame(text: &str) -> &str {
    text.trim_matches(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
}

/// `CLocatorAPI::_initialize`: fsgame.ltx's lines "$alias$ = recurse | notify |
/// root | add | ...", in file order. The root is $fs_root$ (the folder
/// fsgame.ltx is in) or an alias defined above it, and `add` is appended to it.
/// Lines starting with ';' are comments, and lines with fewer than three fields
/// are skipped (X-Ray asserts on them).
fn read_fsgame(install: &GameInstall) -> Vec<FsgamePath> {
    let mut paths = Vec::new();
    if install.fsgame.as_os_str().is_empty() || !is_regular_file(&install.fsgame) {
        return paths;
    }
    let text = from_game_bytes(&std::fs::read(&install.fsgame).unwrap_or_default());
    let mut resolved: BTreeMap<String, PathBuf> = BTreeMap::new();
    resolved.insert(
        "$fs_root$".to_string(),
        install
            .fsgame
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default(),
    );
    for line in text.split('\n') {
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        let Some(eq) = line.find('=') else { continue };
        let alias = lower(trim_fsgame(&line[..eq]));
        let mut rest = &line[eq + 1..];
        if let Some(comment) = rest.find(';') {
            rest = &rest[..comment];
        }
        let fields: Vec<&str> = rest.split('|').map(trim_fsgame).collect();
        if alias.is_empty() || fields.len() < 3 {
            continue;
        }
        // A root that isn't an alias X-Ray would treat as a literal folder, which is
        // not something an install has.
        let Some(root) = resolved.get(&lower(fields[2])) else {
            continue;
        };
        let mut add = fields.get(3).copied().unwrap_or("").replace('\\', "/");
        while add.ends_with('/') {
            add.pop(); // "gamedata\" names the folder itself
        }
        // The file's bytes are the folder's name in UTF-8.
        let add = String::from_utf8_lossy(&to_game_bytes(&add)).into_owned();
        let path = if add.is_empty() {
            root.clone()
        } else {
            root.join(add)
        };
        let recurse = matches!(lower(fields[0]).as_str(), "true" | "yes" | "on" | "1");
        resolved
            .entry(alias.clone())
            .or_insert_with(|| path.clone());
        paths.push(FsgamePath {
            alias,
            path,
            recurse,
        });
    }
    paths
}

/// Returns a file's modification time as the C++ printed it into the
/// fingerprint: the count of its standard library's file clock. Fingerprints
/// are kept with the converted data, so the number has to stay the one the C++
/// converter wrote.
fn file_time_count(data: &std::fs::Metadata) -> Option<String> {
    #[cfg(windows)]
    {
        // MSVC: 100 ns ticks since 1601, which is what Windows keeps.
        use std::os::windows::fs::MetadataExt;
        Some(data.last_write_time().to_string())
    }
    #[cfg(unix)]
    {
        // libstdc++: nanoseconds since 2174-01-01, 6437664000 s after Unix time's
        // start.
        use std::os::unix::fs::MetadataExt;
        let nanoseconds = i128::from(data.mtime()) * 1_000_000_000 + i128::from(data.mtime_nsec());
        Some(((nanoseconds - 6_437_664_000i128 * 1_000_000_000) as i64).to_string())
    }
    #[cfg(not(any(windows, unix)))]
    {
        let time = data
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?;
        Some(time.as_nanos().to_string())
    }
}

/// The mounted files of one install.
pub struct Vfs {
    install: GameInstall,
    archives: Vec<Archive>,
    files: BTreeMap<String, VfsFile>,
    warnings: Vec<String>,
    crc_mismatches: Mutex<BTreeSet<String>>,
}

impl Vfs {
    /// Mounts the install. Returns an error if it has no game data at all.
    pub fn new(install: &GameInstall) -> Result<Vfs, String> {
        let mut vfs = Vfs {
            install: install.clone(),
            archives: Vec::new(),
            files: BTreeMap::new(),
            warnings: Vec::new(),
            crc_mismatches: Mutex::new(BTreeSet::new()),
        };
        for path in Vfs::archives_in_mount_order(install) {
            let archive = match Archive::open(&path) {
                Ok(archive) => archive,
                Err(error) => {
                    vfs.warnings.push(error);
                    continue;
                }
            };
            if !archive.auto_load() {
                continue; // e.g. multiplayer map packs; the game only loads them on demand
            }
            let prefix = entry_point_prefix(&archive.entry_point());
            let index = vfs.archives.len();
            for (entry_index, entry) in archive.entries().iter().enumerate() {
                if entry.is_directory() {
                    continue;
                }
                let name = format!("{prefix}{}", entry.name);
                let file = VfsFile {
                    path: name.clone(),
                    source: VfsSource::Archive {
                        archive: index,
                        entry: entry_index,
                    },
                    size: u64::from(entry.size_real),
                };
                vfs.files.insert(name, file);
            }
            vfs.archives.push(archive);
        }

        // Loose files in gamedata\ override archives, which is how mods and the
        // Enhanced Editions' videos are shipped.
        let gamedata = Vfs::game_data_folder(install);
        if is_directory(&gamedata) {
            let base = std::fs::canonicalize(&gamedata);
            let files = &mut vfs.files;
            let listed = for_each_directory_entry(&gamedata, true, &mut |path| {
                if !is_regular_file(path) {
                    return;
                }
                // `std::filesystem::relative`: both are resolved first, so a link is named by
                // where it leads.
                let (Ok(full), Ok(base)) = (std::fs::canonicalize(path), base.as_ref()) else {
                    return;
                };
                let relative = lexically_relative(&full, base);
                if relative.as_os_str().is_empty() {
                    return;
                }
                let name =
                    normalize_game_path(&from_game_bytes(path_to_utf8(&relative).as_bytes()));
                let size = std::fs::metadata(path)
                    .map(|data| data.len())
                    .unwrap_or(u64::MAX);
                files.insert(
                    name.clone(),
                    VfsFile {
                        path: name,
                        source: VfsSource::Loose(path.to_path_buf()),
                        size,
                    },
                );
            });
            if let Err(error) = listed {
                vfs.warnings.push(format!(
                    "cannot list all of {}: {}",
                    path_to_utf8(&gamedata),
                    message(&error)
                ));
            }
        }

        if vfs.archives.is_empty() && vfs.files.is_empty() {
            return Err(format!(
                "no game data found in {}",
                path_to_utf8(&install.root)
            ));
        }
        Ok(vfs)
    }

    pub fn install(&self) -> &GameInstall {
        &self.install
    }

    /// Returns the mounted archives, in mount order.
    pub fn archives(&self) -> &[Archive] {
        &self.archives
    }

    /// Returns the archives that could not be opened (unreadable, unknown format).
    /// The rest are mounted.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Returns all resolved files, sorted by path.
    pub fn files(&self) -> &BTreeMap<String, VfsFile> {
        &self.files
    }

    pub fn find(&self, path: &str) -> Option<&VfsFile> {
        self.files.get(&normalize_game_path(path))
    }

    /// Returns the archive and table entry of a file that is in an archive.
    pub fn archive_entry(&self, file: &VfsFile) -> Option<(&Archive, &ArchiveEntry)> {
        match file.source {
            VfsSource::Archive { archive, entry } => {
                let archive = self.archives.get(archive)?;
                Some((archive, archive.entries().get(entry)?))
            }
            VfsSource::Loose(_) => None,
        }
    }

    /// Reads a file. A file whose data does not match its archive's CRC is still
    /// returned, and its path is recorded for [`Vfs::crc_mismatches`].
    pub fn read(&self, file: &VfsFile) -> Result<Vec<u8>, String> {
        let (data, matches) = self.read_checked(file)?;
        if !matches {
            self.crc_mismatches
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .insert(file.path.clone());
        }
        Ok(data)
    }

    /// Reads a file, and tells whether its data matches its archive's CRC (always,
    /// for a loose file). Nothing is recorded.
    pub fn read_checked(&self, file: &VfsFile) -> Result<(Vec<u8>, bool), String> {
        let loose = match &file.source {
            VfsSource::Archive { .. } => {
                let (archive, entry) = self
                    .archive_entry(file)
                    .ok_or_else(|| format!("read error: {}", file.path))?;
                return archive.read(entry);
            }
            VfsSource::Loose(path) => path,
        };
        let opened = std::fs::File::open(loose)
            .map_err(|_| format!("cannot open {}", path_to_utf8(loose)))?;
        // The size is the one the file had when the install was mounted.
        let mut data = Vec::new();
        let read = opened.take(file.size).read_to_end(&mut data);
        if read.is_err() || data.len() as u64 != file.size {
            return Err(format!("cannot read {}", path_to_utf8(loose)));
        }
        Ok((data, true))
    }

    /// Returns the paths of the files read so far whose data did not match their
    /// archive's CRC, sorted.
    pub fn crc_mismatches(&self) -> Vec<String> {
        self.crc_mismatches
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .cloned()
            .collect()
    }

    /// Returns the install's archives in the order the game mounts them: the
    /// folders fsgame.ltx names ($arch_dir$, $arch_dir_levels$, $game_arch_mp$,
    /// ...), in its order, each searched as its line says (with or without
    /// subfolders).
    pub fn archives_in_mount_order(install: &GameInstall) -> Vec<PathBuf> {
        let mut order = Vec::new();
        // An archive is registered once (`CLocatorAPI::ProcessArchive`).
        let mut seen = BTreeSet::new();
        let mut append = |found: Vec<PathBuf>| {
            for path in found {
                if seen.insert(lower(&path_to_utf8(&lexically_normal(&path)))) {
                    order.push(path);
                }
            }
        };
        let root = &install.root;
        // The root's own archives first, as Shadow of Chernobyl's engine scans it
        // whatever fsgame.ltx says.
        append(archives_in(root, false));
        let paths = read_fsgame(install);
        if !paths.is_empty() {
            for path in &paths {
                append(archives_in(&path.path, path.recurse));
            }
        } else {
            // With no fsgame.ltx to follow, the three games' folders in their fsgame.ltx
            // order. Clear Sky's languages folder holds alternative localisations, and
            // isn't mounted by the game.
            for dir in ["mp", "levels", "resources", "localization", "patches"] {
                append(archives_in(&root.join(dir), false));
            }
        }
        // Noolith's own place for extra archives, last so that they override the
        // game's.
        append(archives_in(&root.join("mods"), true));
        order
    }

    /// Returns the folder the install's loose files are in: fsgame.ltx's
    /// $game_data$ (gamedata\).
    pub fn game_data_folder(install: &GameInstall) -> PathBuf {
        for path in read_fsgame(install) {
            if path.alias == "$game_data$" {
                return path.path;
            }
        }
        install.root.join("gamedata")
    }

    /// Returns a fingerprint of everything the converter reads from an install: its
    /// fsgame.ltx, its archives in mount order and its loose gamedata\ files, each
    /// by name, size and modification time. It changes when the game is patched, a
    /// mod is added or removed, or a file is edited, and it does not depend on
    /// where the install is. Returns empty if the install cannot be read.
    pub fn source_fingerprint(install: &GameInstall) -> String {
        // FNV-1a over each source file's name, size and modification time. Names are
        // relative to the install (lower-case), so the same files give the same
        // fingerprint wherever they are found.
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut add = |text: &str| {
            for &byte in text.as_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
            hash ^= 0xff; // separator: "ab"+"c" and "a"+"bc" differ
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        };
        let mut add_file = |path: &Path, name: &str| {
            let data = std::fs::metadata(path).ok();
            add(name);
            add(&data
                .as_ref()
                .filter(|data| data.is_file())
                .map(|data| data.len().to_string())
                .unwrap_or_else(|| "-".to_string()));
            add(&data
                .as_ref()
                .and_then(file_time_count)
                .unwrap_or_else(|| "-".to_string()));
        };
        let relative = |path: &Path| lower(&path_to_utf8(&lexically_relative(path, &install.root)));

        if !install.fsgame.as_os_str().is_empty() {
            add_file(&install.fsgame, &relative(&install.fsgame));
        }
        for archive in Vfs::archives_in_mount_order(install) {
            add_file(&archive, &relative(&archive));
        }
        let gamedata = Vfs::game_data_folder(install);
        if is_directory(&gamedata) {
            let mut loose: Vec<(String, PathBuf)> = Vec::new();
            let listed = for_each_directory_entry(&gamedata, true, &mut |path| {
                if is_regular_file(path) {
                    loose.push((relative(path), path.to_path_buf()));
                }
            });
            if listed.is_err() {
                // A partial listing would give a fingerprint that changes by itself.
                return String::new();
            }
            loose.sort_by(|a, b| {
                a.0.as_bytes()
                    .cmp(b.0.as_bytes())
                    .then_with(|| compare_paths(&a.1, &b.1))
            });
            for (name, path) in &loose {
                add_file(path, name);
            }
        }
        format!("{hash:016x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compression::crc32;
    use crate::file_io::{test_folder, write_file_atomic};
    use crate::game_install::{Game, identify_install};

    /// Makes an archive holding one file (`CLocatorAPI`'s layout: data, file table,
    /// header), with the header first or after the table.
    fn test_archive(
        name: &str,
        content: &str,
        header: &str,
        header_first: bool,
        crc_xor: u32,
    ) -> Vec<u8> {
        let mut db: Vec<u8> = Vec::new();
        let put_header = |db: &mut Vec<u8>| {
            db.extend_from_slice(&666u32.to_le_bytes());
            db.extend_from_slice(&(header.len() as u32).to_le_bytes());
            db.extend_from_slice(header.as_bytes());
        };
        if header_first {
            put_header(&mut db);
        }
        db.extend_from_slice(&0u32.to_le_bytes()); // chunk 0: file data
        db.extend_from_slice(&(content.len() as u32).to_le_bytes());
        let offset = db.len() as u32;
        db.extend_from_slice(content.as_bytes());
        db.extend_from_slice(&1u32.to_le_bytes()); // chunk 1: plain file table
        db.extend_from_slice(&((2 + 16 + name.len()) as u32).to_le_bytes());
        db.extend_from_slice(&((16 + name.len()) as u16).to_le_bytes());
        db.extend_from_slice(&(content.len() as u32).to_le_bytes());
        db.extend_from_slice(&(content.len() as u32).to_le_bytes());
        db.extend_from_slice(&(crc32(content.as_bytes()) ^ crc_xor).to_le_bytes());
        db.extend_from_slice(name.as_bytes());
        db.extend_from_slice(&offset.to_le_bytes());
        if !header_first {
            put_header(&mut db);
        }
        db
    }

    fn write_test_archive(file: &Path, name: &str, content: &str) {
        let header = "[header]\nauto_load = true\nentry_point = $fs_root$\\gamedata\\\n";
        write_file_atomic(file, &test_archive(name, content, header, true, 0)).unwrap();
    }

    #[test]
    fn archive_suffix_order() {
        let key = |name: &str| archive_sort_key(Path::new(name));
        assert!(
            key("gamedata.db") < key("gamedata.db0") && key("gamedata.db9") < key("gamedata.dba")
        );
        assert!(key("resources.db9") < key("resources.db10") && key("x.xdb1") < key("x.xdb2"));
        assert_eq!(key("Gamedata.DBB"), ("gamedata.db".to_string(), 11));
    }

    #[test]
    fn entry_points() {
        assert_eq!(entry_point_prefix("gamedata"), "");
        assert_eq!(entry_point_prefix("$fs_root$\\gamedata\\"), "");
        assert_eq!(entry_point_prefix("$game_data$\\Textures\\"), "textures\\");
        assert_eq!(
            entry_point_prefix("$game_levels$/l01_escape/"),
            "levels\\l01_escape\\"
        );
        assert_eq!(entry_point_prefix("$fs_root$\\mp\\"), "mp\\");
    }

    /// An archive with its header after the file table, "entry_point = gamedata"
    /// and a file whose CRC is wrong.
    #[test]
    fn header_after_the_table_and_a_wrong_crc() {
        let root = test_folder("vfs_archive");
        let content = "[a]\nb = c\n";
        let header = "[header]\nauto_load = true\nentry_point = gamedata\n";
        write_file_atomic(
            &root.join("gamedata.db0"),
            &test_archive("configs\\x.ltx", content, header, false, 1),
        )
        .unwrap();

        let install = GameInstall {
            root: root.clone(),
            ..GameInstall::default()
        };
        let vfs = Vfs::new(&install).unwrap();
        let file = vfs.find("configs\\x.ltx").unwrap();
        assert_eq!(vfs.archives()[0].entry_point(), "gamedata");
        assert_eq!(
            vfs.read_checked(file).unwrap(),
            (content.as_bytes().to_vec(), false)
        );
        assert!(vfs.crc_mismatches().is_empty());
        assert_eq!(vfs.read(file).unwrap(), content.as_bytes());
        assert_eq!(vfs.crc_mismatches(), ["configs\\x.ltx"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Anomaly: recognised by its launcher, with its version from the update notes,
    /// and its archives mounted in fsgame.ltx's order (db\ and its subfolders), so
    /// that db\patches\ overrides db\configs\.
    #[test]
    fn anomaly_install() {
        let root = test_folder("vfs_anomaly");
        let fsgame = "; comment\n\
            $app_data_root$   = true  | false | $fs_root$  | appdata\\\n\
            $arch_dir$        = false | false | $fs_root$  | db\\\n\
            $arch_dir_configs$ = false | false | $arch_dir$ | configs\\\n\
            $arch_dir_patches$ = false | true  | $arch_dir$ | patches\\\n\
            $game_data$       = true  | true  | $fs_root$  | gamedata\\\n";
        write_file_atomic(&root.join("fsgame.ltx"), fsgame.as_bytes()).unwrap();
        write_file_atomic(&root.join("AnomalyLauncher.exe"), b"").unwrap();
        write_file_atomic(&root.join("changes151to152.txt"), b"").unwrap();
        write_file_atomic(&root.join("changes152to153.txt"), b"").unwrap();
        write_test_archive(
            &root.join("db").join("configs").join("configs.db0"),
            "configs\\x.ltx",
            "base",
        );
        write_test_archive(
            &root.join("db").join("patches").join("fix.db0"),
            "configs\\x.ltx",
            "patched",
        );
        write_test_archive(&root.join("db").join("files.db0"), "files\\y.txt", "y");
        write_test_archive(
            &root.join("db").join("unlisted").join("skip.db0"),
            "configs\\z.ltx",
            "z",
        ); // no fsgame.ltx line

        let install = identify_install(&root).unwrap();
        assert!(
            install.game == Game::Anomaly
                && install.patch == "1.5.3"
                && install.name() == "anomaly"
        );
        let order: Vec<String> = Vfs::archives_in_mount_order(&install)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        // In fsgame.ltx's order, with folders it doesn't name left out.
        assert_eq!(order, ["files.db0", "configs.db0", "fix.db0"]);
        let vfs = Vfs::new(&install).unwrap();
        // A later archive (patches) overrides an earlier one.
        assert_eq!(
            vfs.read(vfs.find("configs\\x.ltx").unwrap()).unwrap(),
            b"patched"
        );
        assert!(vfs.find("files/Y.TXT").is_some() && vfs.find("configs\\z.ltx").is_none());
        assert_eq!(
            Vfs::game_data_folder(&install),
            install.root.join("gamedata")
        );

        // A loose file overrides them all, and extra archives in mods\ come after the
        // game's.
        write_file_atomic(
            &root.join("gamedata").join("Configs").join("X.ltx"),
            b"loose",
        )
        .unwrap();
        write_test_archive(
            &root.join("mods").join("deep").join("mod.db"),
            "files\\y.txt",
            "modded",
        );
        let vfs = Vfs::new(&install).unwrap();
        let file = vfs.find("configs\\x.ltx").unwrap();
        assert!(
            matches!(file.source, VfsSource::Loose(_))
                && file.size == 5
                && vfs.archive_entry(file).is_none()
        );
        assert_eq!(vfs.read_checked(file).unwrap(), (b"loose".to_vec(), true));
        assert_eq!(
            vfs.read(vfs.find("files\\y.txt").unwrap()).unwrap(),
            b"modded"
        );
        assert!(vfs.warnings().is_empty() && vfs.archives().len() == 4);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn no_data_and_a_broken_archive() {
        let root = test_folder("vfs_empty");
        let install = GameInstall {
            root: root.clone(),
            ..GameInstall::default()
        };
        assert!(
            Vfs::new(&install)
                .err()
                .unwrap()
                .starts_with("no game data found in ")
        );
        // Without an fsgame.ltx, the games' own folders. An archive that can't be read
        // is a warning, and the rest are mounted.
        write_file_atomic(&root.join("resources").join("broken.db"), b"not an archive").unwrap();
        write_test_archive(&root.join("patches").join("xpatch_01.db"), "a.txt", "a");
        write_test_archive(&root.join("languages").join("other.db"), "b.txt", "b");
        let vfs = Vfs::new(&install).unwrap();
        assert!(vfs.warnings().len() == 1 && vfs.archives().len() == 1);
        assert!(vfs.find("a.txt").is_some() && vfs.find("b.txt").is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fingerprint() {
        let root = test_folder("vfs_fingerprint");
        let install = GameInstall {
            root: root.join("game"),
            ..GameInstall::default()
        };
        let file = install
            .root
            .join("gamedata")
            .join("configs")
            .join("test.ltx");
        write_file_atomic(&file, b"[section]\nkey = value\n").unwrap();
        let before = Vfs::source_fingerprint(&install);
        // 16 hex digits, and the same twice.
        assert!(before.len() == 16 && before == Vfs::source_fingerprint(&install));
        write_file_atomic(&file, b"[section]\nkey = modded value\n").unwrap();
        let after = Vfs::source_fingerprint(&install);
        assert!(!after.is_empty() && after != before); // an edited loose file changes it

        // The same files somewhere else give the same fingerprint.
        let moved = GameInstall {
            root: root.join("moved"),
            ..GameInstall::default()
        };
        std::fs::rename(&install.root, &moved.root).unwrap();
        assert_eq!(Vfs::source_fingerprint(&moved), after);
        let _ = std::fs::remove_dir_all(&root);
    }
}
