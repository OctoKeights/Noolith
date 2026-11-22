//! A read-only view over a game install that resolves a path like
//! `textures\act\act_arm_1.dds` to its bytes, whether the file is in an archive
//! or loose in gamedata\. The port of
//! `Converter/NoolithData/src/VirtualFileSystem.cpp` (OpenXRay
//! `xrCore/LocatorAPI.cpp`).
//!
//! The mount order follows X-Ray: archives in the order fsgame.ltx names their
//! folders (within a folder, in plain suffix order), then loose files. Later
//! mounts override earlier ones.

use crate::archive::{Archive, ArchiveEntry, ArchiveError, FileData, is_archive_file_name};
use crate::file_io::{for_each_directory_entry, is_directory, is_regular_file, message};
use crate::game_install::GameInstall;
use crate::paths::{
    compare_paths, lexically_normal, lexically_relative, normalize_game_path, path_to_utf8,
};
use crate::text::{from_game_bytes, lower, to_game_bytes, to_utf8, utf8_to_cp1251};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// Why an install could not be mounted, or a file in it read. The messages are
/// the C++'s.
#[derive(Debug)]
pub enum VfsError {
    /// The install has no archives and no loose files. The path is its root.
    NoGameData(PathBuf),
    /// A file in an archive could not be read.
    Archive(ArchiveError),
    /// A file's archive or table entry is not among the mounted ones. The path
    /// is the file's.
    MissingEntry(String),
    /// A loose file could not be opened.
    Open { path: PathBuf, source: io::Error },
    /// A loose file could not be read, or is shorter than it was when the
    /// install was mounted.
    Read { path: PathBuf, source: io::Error },
}

impl fmt::Display for VfsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VfsError::NoGameData(root) => write!(f, "no game data found in {}", root.display()),
            VfsError::Archive(error) => error.fmt(f),
            VfsError::MissingEntry(path) => write!(f, "read error: {path}"),
            VfsError::Open { path, .. } => write!(f, "cannot open {}", path.display()),
            VfsError::Read { path, .. } => write!(f, "cannot read {}", path.display()),
        }
    }
}

impl std::error::Error for VfsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            VfsError::Archive(error) => Some(error),
            VfsError::Open { source, .. } | VfsError::Read { source, .. } => Some(source),
            VfsError::NoGameData(_) | VfsError::MissingEntry(_) => None,
        }
    }
}

impl From<ArchiveError> for VfsError {
    fn from(error: ArchiveError) -> VfsError {
        VfsError::Archive(error)
    }
}

/// For the callers that still report errors as text.
impl From<VfsError> for String {
    fn from(error: VfsError) -> String {
        error.to_string()
    }
}

/// Where a file's bytes are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VfsSource {
    /// In an archive: indices into [`Vfs::archives`] and that archive's entries.
    Archive { archive: usize, entry: usize },
    /// Loose on disk.
    Loose(PathBuf),
}

/// A file of the install, as the game sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VfsFile {
    /// Normalized, and relative to gamedata\.
    pub path: String,
    pub source: VfsSource,
    pub size: u64,
}

/// The order archives with the same name are mounted in: the name with its
/// suffix replaced by "db" or "xdb", then the suffix's place.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ArchiveOrder {
    name: String,
    suffix: i64,
}

/// Returns where an archive goes among those of its folder: db0 < db9 < dba
/// (Shadow of Chernobyl, hex-style) and db9 < db10 (Enhanced Editions).
fn archive_order(path: &Path) -> ArchiveOrder {
    let name = lower(&path.file_name().unwrap_or_default().to_string_lossy());
    let (stem, extension) = name
        .rsplit_once('.')
        .unwrap_or(("", name.get(1..).unwrap_or_default()));
    let kind_length = if extension.starts_with('x') { 3 } else { 2 };
    let (kind, suffix) = extension
        .split_at_checked(kind_length)
        .unwrap_or((extension, ""));
    let order = match suffix.as_bytes() {
        [] => -1, // plain ".db" first
        digits if digits.iter().all(u8::is_ascii_digit) => suffix.parse().unwrap_or(1000),
        &[letter] => 10 + (i64::from(letter) - i64::from(b'a')),
        _ => 1000,
    };
    ArchiveOrder {
        name: format!("{stem}.{kind}"),
        suffix: order,
    }
}

/// Returns the folder a file is in (empty for a bare name).
fn folder_of(path: &Path) -> &Path {
    path.parent().unwrap_or(Path::new(""))
}

/// Returns the archives in a folder (and its subfolders, if `recursive`), in
/// the order the game mounts them: by folder, then by [`archive_order`].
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
    // By suffix, then (keeping that order within a folder) by folder.
    found.sort_by_cached_key(|path| archive_order(path));
    found.sort_by(|a, b| compare_paths(folder_of(a), folder_of(b)));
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
    if let Some(rest) = ["$fs_root$\\gamedata\\", "$game_data$\\", "$fs_root$\\"]
        .into_iter()
        .find_map(|alias| entry_point.strip_prefix(alias))
    {
        return rest.to_string();
    }
    match entry_point.strip_prefix("$game_levels$\\") {
        Some(rest) => format!("levels\\{rest}"),
        None => entry_point,
    }
}

/// A folder fsgame.ltx names.
#[derive(Clone, Debug)]
struct FsgamePath {
    /// Such as "$arch_dir_levels$".
    alias: String,
    path: PathBuf,
    recurse: bool,
}

fn trim_fsgame(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\r', '\n'])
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
    let fs_root = install.fsgame.parent().unwrap_or(Path::new(""));
    let mut resolved = BTreeMap::from([("$fs_root$".to_string(), fs_root.to_path_buf())]);
    for line in text.split('\n') {
        if line.starts_with(';') {
            continue;
        }
        let Some((alias, fields)) = line.split_once('=') else {
            continue;
        };
        let alias = lower(trim_fsgame(alias));
        let fields = fields.split_once(';').map_or(fields, |(fields, _)| fields);
        let fields: Vec<&str> = fields.split('|').map(trim_fsgame).collect();
        let [recurse, _notify, root, add @ ..] = fields.as_slice() else {
            continue;
        };
        if alias.is_empty() {
            continue;
        }
        // A root that isn't an alias X-Ray would treat as a literal folder, which is
        // not something an install has.
        let Some(root) = resolved.get(&lower(root)) else {
            continue;
        };
        // "gamedata\" names the folder itself. The file's bytes are the folder's name
        // in UTF-8.
        let add = add.first().copied().unwrap_or_default().replace('\\', "/");
        let add = to_utf8(&to_game_bytes(add.trim_end_matches('/')));
        let path = if add.is_empty() {
            root.clone()
        } else {
            root.join(add)
        };
        let recurse = matches!(lower(recurse).as_str(), "true" | "yes" | "on" | "1");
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

/// FNV-1a over a list of texts, each ended by a separator byte so that "ab"
/// then "c" and "a" then "bc" differ.
struct Fingerprint(u64);

impl Fingerprint {
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    const SEPARATOR: u8 = 0xff;

    fn new() -> Fingerprint {
        Fingerprint(0xcbf2_9ce4_8422_2325)
    }

    fn add_byte(&mut self, byte: u8) {
        self.0 ^= u64::from(byte);
        self.0 = self.0.wrapping_mul(Fingerprint::PRIME);
    }

    fn add(&mut self, text: &str) {
        text.bytes().for_each(|byte| self.add_byte(byte));
        self.add_byte(Fingerprint::SEPARATOR);
    }

    /// Adds a file by name, size and modification time ("-" for what can't be
    /// had).
    fn add_file(&mut self, path: &Path, name: &str) {
        let data = std::fs::metadata(path).ok();
        let size = data
            .as_ref()
            .filter(|data| data.is_file())
            .map(|data| data.len().to_string());
        let time = data.as_ref().and_then(file_time_count);
        self.add(name);
        self.add(size.as_deref().unwrap_or("-"));
        self.add(time.as_deref().unwrap_or("-"));
    }
}

/// The mounted files of one install.
///
/// ```no_run
/// use noolith_data::game_install::identify_install;
/// use noolith_data::vfs::Vfs;
/// use std::path::Path;
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let root = Path::new("C:/Games/S.T.A.L.K.E.R.");
/// let install = identify_install(root).ok_or("not a game Noolith knows")?;
/// let vfs = Vfs::new(&install)?;
/// if let Some(file) = vfs.find("config\\system.ltx") {
///     let data = vfs.read(file)?;
///     println!("{} bytes", data.len());
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct Vfs {
    install: GameInstall,
    archives: Vec<Archive>,
    files: BTreeMap<String, VfsFile>,
    warnings: Vec<String>,
    crc_mismatches: Mutex<BTreeSet<String>>,
}

impl Vfs {
    /// Mounts the install. Returns an error if it has no game data at all.
    pub fn new(install: &GameInstall) -> Result<Vfs, VfsError> {
        let mut vfs = Vfs {
            install: install.clone(),
            archives: Vec::new(),
            files: BTreeMap::new(),
            warnings: Vec::new(),
            crc_mismatches: Mutex::new(BTreeSet::new()),
        };
        for path in Vfs::archives_in_mount_order(install) {
            match Archive::open(&path) {
                Ok(archive) => vfs.mount_archive(archive),
                Err(error) => vfs.warnings.push(error.to_string()),
            }
        }
        // Loose files in gamedata\ override archives, which is how mods and the
        // Enhanced Editions' videos are shipped.
        vfs.mount_loose_files(&Vfs::game_data_folder(install));
        if vfs.archives.is_empty() && vfs.files.is_empty() {
            return Err(VfsError::NoGameData(install.root.clone()));
        }
        Ok(vfs)
    }

    /// Adds an archive's files over those mounted before it.
    fn mount_archive(&mut self, archive: Archive) {
        if !archive.auto_load() {
            return; // e.g. multiplayer map packs; the game only loads them on demand
        }
        let prefix = entry_point_prefix(archive.entry_point());
        let index = self.archives.len();
        let files = archive
            .entries()
            .iter()
            .enumerate()
            .filter(|(_, entry)| !entry.is_directory())
            .map(|(entry_index, entry)| VfsFile {
                path: format!("{prefix}{}", entry.name),
                source: VfsSource::Archive {
                    archive: index,
                    entry: entry_index,
                },
                size: u64::from(entry.size_real),
            });
        for file in files {
            self.files.insert(file.path.clone(), file);
        }
        self.archives.push(archive);
    }

    /// Adds the loose files in `gamedata` over the archives' files.
    fn mount_loose_files(&mut self, gamedata: &Path) {
        if !is_directory(gamedata) {
            return;
        }
        let base = std::fs::canonicalize(gamedata).ok();
        let files = &mut self.files;
        let listed = for_each_directory_entry(gamedata, true, &mut |path| {
            if !is_regular_file(path) {
                return;
            }
            // `std::filesystem::relative`: both are resolved first, so a link is named by
            // where it leads.
            let (Ok(full), Some(base)) = (std::fs::canonicalize(path), &base) else {
                return;
            };
            let relative = lexically_relative(&full, base);
            if relative.as_os_str().is_empty() {
                return;
            }
            let name = normalize_game_path(&from_game_bytes(&utf8_to_cp1251(
                path_to_utf8(&relative).as_bytes(),
            )));
            let size = std::fs::metadata(path).map_or(u64::MAX, |data| data.len());
            let file = VfsFile {
                path: name.clone(),
                source: VfsSource::Loose(path.to_path_buf()),
                size,
            };
            files.insert(name, file);
        });
        if let Err(error) = listed {
            self.warnings.push(format!(
                "cannot list all of {}: {}",
                path_to_utf8(gamedata),
                message(&error)
            ));
        }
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

    /// Returns the file at a game path, in any case and with either separator.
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
    pub fn read(&self, file: &VfsFile) -> Result<Vec<u8>, VfsError> {
        let FileData { data, crc_matches } = self.read_checked(file)?;
        if !crc_matches {
            self.crc_mismatches
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(file.path.clone());
        }
        Ok(data)
    }

    /// Reads a file, and tells whether its data matches its archive's CRC (always,
    /// for a loose file). Nothing is recorded.
    pub fn read_checked(&self, file: &VfsFile) -> Result<FileData, VfsError> {
        match &file.source {
            VfsSource::Archive { .. } => {
                let (archive, entry) = self
                    .archive_entry(file)
                    .ok_or_else(|| VfsError::MissingEntry(file.path.clone()))?;
                Ok(archive.read(entry)?)
            }
            VfsSource::Loose(path) => Ok(FileData {
                data: read_loose(path, file.size)?,
                crc_matches: true,
            }),
        }
    }

    /// Returns the paths of the files read so far whose data did not match their
    /// archive's CRC, sorted.
    pub fn crc_mismatches(&self) -> Vec<String> {
        self.crc_mismatches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }

    /// Returns the install's archives in the order the game mounts them: the
    /// folders fsgame.ltx names ($arch_dir$, $arch_dir_levels$, $game_arch_mp$,
    /// ...), in its order, each searched as its line says (with or without
    /// subfolders).
    pub fn archives_in_mount_order(install: &GameInstall) -> Vec<PathBuf> {
        let root = &install.root;
        // The root's own archives first, as Shadow of Chernobyl's engine scans it
        // whatever fsgame.ltx says.
        let mut folders = vec![(root.clone(), false)];
        let fsgame = read_fsgame(install);
        if fsgame.is_empty() {
            // With no fsgame.ltx to follow, the three games' folders in their fsgame.ltx
            // order. Clear Sky's languages folder holds alternative localisations, and
            // isn't mounted by the game.
            folders.extend(
                ["mp", "levels", "resources", "localization", "patches"]
                    .map(|folder| (root.join(folder), false)),
            );
        } else {
            folders.extend(fsgame.into_iter().map(|path| (path.path, path.recurse)));
        }
        // Noolith's own place for extra archives, last so that they override the
        // game's.
        folders.push((root.join("mods"), true));

        // An archive is registered once (`CLocatorAPI::ProcessArchive`).
        let mut seen = BTreeSet::new();
        folders
            .iter()
            .flat_map(|(folder, recursive)| archives_in(folder, *recursive))
            .filter(|path| seen.insert(lower(&path_to_utf8(&lexically_normal(path)))))
            .collect()
    }

    /// Returns the folder the install's loose files are in: fsgame.ltx's
    /// $game_data$ (gamedata\).
    pub fn game_data_folder(install: &GameInstall) -> PathBuf {
        read_fsgame(install)
            .into_iter()
            .find(|path| path.alias == "$game_data$")
            .map_or_else(|| install.root.join("gamedata"), |path| path.path)
    }

    /// Returns a fingerprint of everything the converter reads from an install: its
    /// fsgame.ltx, its archives in mount order and its loose gamedata\ files, each
    /// by name, size and modification time. It changes when the game is patched, a
    /// mod is added or removed, or a file is edited, and it does not depend on
    /// where the install is. Returns empty if the install cannot be read.
    pub fn source_fingerprint(install: &GameInstall) -> String {
        // Names are relative to the install (lower-case), so the same files give the
        // same fingerprint wherever they are found.
        let relative = |path: &Path| lower(&path_to_utf8(&lexically_relative(path, &install.root)));
        let mut fingerprint = Fingerprint::new();
        if !install.fsgame.as_os_str().is_empty() {
            fingerprint.add_file(&install.fsgame, &relative(&install.fsgame));
        }
        for archive in Vfs::archives_in_mount_order(install) {
            fingerprint.add_file(&archive, &relative(&archive));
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
                fingerprint.add_file(path, name);
            }
        }
        format!("{:016x}", fingerprint.0)
    }
}

/// Reads a loose file, which has to have at least the size it had when the
/// install was mounted. Only that much of it is read.
fn read_loose(path: &Path, size: u64) -> Result<Vec<u8>, VfsError> {
    let opened = std::fs::File::open(path).map_err(|source| VfsError::Open {
        path: path.to_path_buf(),
        source,
    })?;
    let mut data = Vec::new();
    let read = opened.take(size).read_to_end(&mut data).and_then(|_| {
        if data.len() as u64 == size {
            Ok(())
        } else {
            Err(io::ErrorKind::UnexpectedEof.into())
        }
    });
    read.map_err(|source| VfsError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(data)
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
        let key = |name: &str| archive_order(Path::new(name));
        assert!(
            key("gamedata.db") < key("gamedata.db0") && key("gamedata.db9") < key("gamedata.dba")
        );
        assert!(key("resources.db9") < key("resources.db10") && key("x.xdb1") < key("x.xdb2"));
        assert_eq!(
            key("Gamedata.DBB"),
            ArchiveOrder {
                name: "gamedata.db".to_string(),
                suffix: 11
            }
        );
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
            FileData {
                data: content.as_bytes().to_vec(),
                crc_matches: false
            }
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
        assert_eq!(
            vfs.read_checked(file).unwrap(),
            FileData {
                data: b"loose".to_vec(),
                crc_matches: true
            }
        );
        assert_eq!(
            vfs.read(vfs.find("files\\y.txt").unwrap()).unwrap(),
            b"modded"
        );
        // A loose Russian-named file overrides an archived CP1251 file in any case.
        let ru_archived = from_game_bytes(b"configs\\\xF2\xE5\xF1\xF2.ltx");
        write_test_archive(
            &root.join("mods").join("ru.db"),
            &ru_archived,
            "archived_ru",
        );
        write_file_atomic(
            &root.join("gamedata").join("configs").join("Тест.ltx"),
            b"loose_ru",
        )
        .unwrap();
        let vfs = Vfs::new(&install).unwrap();
        assert_eq!(
            vfs.read(vfs.find(&ru_archived).unwrap()).unwrap(),
            b"loose_ru"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn no_data_and_a_broken_archive() {
        let root = test_folder("vfs_empty");
        let install = GameInstall {
            root: root.clone(),
            ..GameInstall::default()
        };
        let error = Vfs::new(&install).unwrap_err();
        assert!(
            matches!(&error, VfsError::NoGameData(found) if *found == root)
                && error.to_string().starts_with("no game data found in ")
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
