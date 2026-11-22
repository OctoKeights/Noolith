//! Reads X-Ray's `.db` and `.xdb` archives, of every S.T.A.L.K.E.R. edition.
//! The port of `Converter/NoolithData/src/Archive.cpp` (OpenXRay
//! `xrCore/LocatorAPI.cpp`).
//!
//! The layout is a sequence of chunks, each `{u32 id (bit 31 = compressed), u32
//! size, data}`:
//! - Chunk 666: an optional ini header (`entry_point`, `auto_load`), absent in
//!   Shadow of Chernobyl's original archives.
//! - Chunk 0: the file data.
//! - Chunk 1: the file table, LZHuf-compressed, and scrambled in Shadow of
//!   Chernobyl's original archives.
//!
//! Files inside are stored raw or LZO1X-compressed.

use crate::compression::{XrKey, crc32, lzhuf_decompress, lzo1x_decompress, trivial_decrypt};
use crate::paths::normalize_game_path;
use crate::text::{from_game_bytes, lower};
use std::fmt;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
#[cfg(not(any(unix, windows)))]
use std::sync::{Mutex, PoisonError};

/// Why an archive, or a file in it, could not be read. The messages are the
/// C++'s.
#[derive(Debug)]
pub enum ArchiveError {
    /// The archive file could not be opened.
    Open { path: PathBuf, source: io::Error },
    /// It has no file table (chunk 1).
    NoTable(PathBuf),
    /// Its header or file table could not be read.
    Read { path: PathBuf, source: io::Error },
    /// None of the ways the games store a file table gives one that makes sense.
    UnknownTable(PathBuf),
    /// A file's data could not be read. The name is the entry's.
    ReadFile { name: String, source: io::Error },
    /// A file's data did not decompress.
    Decompress { name: String },
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArchiveError::Open { path, .. } => write!(f, "cannot open {}", path.display()),
            ArchiveError::NoTable(path) => write!(f, "no file table found in {}", path.display()),
            ArchiveError::Read { path, .. } => write!(f, "read error in {}", path.display()),
            ArchiveError::UnknownTable(path) => {
                write!(f, "cannot read the file table of {}", path.display())
            }
            ArchiveError::ReadFile { name, .. } => write!(f, "read error: {name}"),
            ArchiveError::Decompress { name } => write!(f, "decompression failed: {name}"),
        }
    }
}

impl std::error::Error for ArchiveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ArchiveError::Open { source, .. }
            | ArchiveError::Read { source, .. }
            | ArchiveError::ReadFile { source, .. } => Some(source),
            ArchiveError::NoTable(_)
            | ArchiveError::UnknownTable(_)
            | ArchiveError::Decompress { .. } => None,
        }
    }
}

/// For the callers that still report errors as text.
impl From<ArchiveError> for String {
    fn from(error: ArchiveError) -> String {
        error.to_string()
    }
}

/// A file (or folder) in an archive's table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArchiveEntry {
    /// Lower case, with '\\' separators, relative to the archive's entry point. A
    /// game string.
    pub name: String,
    pub size_real: u32,
    pub size_compressed: u32,
    /// CRC-32 of the uncompressed data.
    pub crc: u32,
    /// Absolute offset in the archive file.
    pub offset: u32,
}

impl ArchiveEntry {
    /// Returns true for a folder's entry, which has no data.
    pub fn is_directory(&self) -> bool {
        self.name.ends_with('\\')
    }

    /// Returns true if the entry's data reaches past the end of an archive of
    /// `archive_size` bytes. A folder's never does.
    fn overruns(&self, archive_size: u64) -> bool {
        !self.is_directory()
            && u64::from(self.offset) + u64::from(self.size_compressed) > archive_size
    }
}

/// A file's data as read from an archive.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileData {
    pub data: Vec<u8>,
    /// Whether the data matches the CRC in the archive's table. The game never
    /// checks it (`CLocatorAPI::r_open`), so a mismatch is not an error.
    pub crc_matches: bool,
}

/// How an archive's file table was stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableEncoding {
    Plain,
    EncryptedWorldwide,
    EncryptedRussian,
}

impl TableEncoding {
    /// Every encoding, in the order an unknown table is tried with them.
    const ALL: [TableEncoding; 3] = [
        TableEncoding::Plain,
        TableEncoding::EncryptedWorldwide,
        TableEncoding::EncryptedRussian,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            TableEncoding::Plain => "plain",
            TableEncoding::EncryptedWorldwide => "encrypted (worldwide key)",
            TableEncoding::EncryptedRussian => "encrypted (russian key)",
        }
    }

    /// The key the table was scrambled with, if it was.
    fn key(self) -> Option<XrKey> {
        match self {
            TableEncoding::Plain => None,
            TableEncoding::EncryptedWorldwide => Some(XrKey::Worldwide),
            TableEncoding::EncryptedRussian => Some(XrKey::Russian),
        }
    }
}

impl fmt::Display for TableEncoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// An open archive: its file table, and its files on request.
#[derive(Debug)]
pub struct Archive {
    path: PathBuf,
    #[cfg(any(unix, windows))]
    file: File,
    #[cfg(not(any(unix, windows)))]
    file: Mutex<File>,
    size: u64,
    header: String,
    encoding: TableEncoding,
    entries: Vec<ArchiveEntry>,
}

const COMPRESSED_FLAG: u32 = 0x8000_0000;
const HEADER_CHUNK: u32 = 666;
const TABLE_CHUNK: u32 = 1;
/// A real file table never expands more than about 15 times. The cap stops a
/// wrong key decoding garbage.
const MAX_TABLE_EXPANSION: u64 = 64;

/// Trims spaces, tabs, line ends and quotes, as the header's values need.
fn trim_value(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\r', '\n', '"'])
}

/// Splits a little-endian u32 off the front of `bytes`.
fn split_u32(bytes: &[u8]) -> Option<(u32, &[u8])> {
    let (value, rest) = bytes.split_first_chunk::<4>()?;
    Some((u32::from_le_bytes(*value), rest))
}

/// Reads one record of a file table: u32 size_real, u32 size_compr, u32 crc,
/// the name and u32 offset. Returns `None` if it is too short to be one.
fn parse_record(record: &[u8]) -> Option<ArchiveEntry> {
    let (size_real, rest) = split_u32(record)?;
    let (size_compressed, rest) = split_u32(rest)?;
    let (crc, rest) = split_u32(rest)?;
    let (name, offset) = rest.split_last_chunk::<4>()?;
    Some(ArchiveEntry {
        name: normalize_game_path(&from_game_bytes(name)),
        size_real,
        size_compressed,
        crc,
        offset: u32::from_le_bytes(*offset),
    })
}

/// Parses a decoded file table: records, each after its u16 size. Returns
/// `None` if it doesn't look like a valid table.
fn parse_table(table: &[u8], archive_size: u64) -> Option<Vec<ArchiveEntry>> {
    let mut entries = Vec::new();
    let mut rest = table;
    while let Some((record_size, after)) = rest.split_first_chunk::<2>() {
        let (record, after) =
            after.split_at_checked(usize::from(u16::from_le_bytes(*record_size)))?;
        let entry = parse_record(record).filter(|entry| !entry.overruns(archive_size))?;
        entries.push(entry);
        rest = after;
    }
    (!entries.is_empty()).then_some(entries)
}

/// Where a chunk's data is in the archive file.
#[derive(Clone, Copy, Debug)]
struct ChunkPlace {
    compressed: bool,
    offset: u64,
    size: u32,
}

/// Finds the header (chunk 666) and the file table (chunk 1), as `open_chunk`
/// does (xrCore/LocatorAPI.cpp): each from the start of the file, so the header
/// counts wherever it is. A chunk that runs past the end, or a read that fails,
/// ends the search.
fn find_chunks(file: &mut File, size: u64) -> (Option<ChunkPlace>, Option<ChunkPlace>) {
    let (mut header, mut table) = (None, None);
    let mut position = 0u64;
    while position + 8 <= size && (header.is_none() || table.is_none()) {
        let mut head = [[0u8; 4]; 2];
        if file.seek(SeekFrom::Start(position)).is_err()
            || file.read_exact(head.as_flattened_mut()).is_err()
        {
            break;
        }
        let [kind, chunk_size] = head.map(u32::from_le_bytes);
        position += 8;
        if position + u64::from(chunk_size) > size {
            break;
        }
        let chunk = ChunkPlace {
            compressed: kind & COMPRESSED_FLAG != 0,
            offset: position,
            size: chunk_size,
        };
        match kind & !COMPRESSED_FLAG {
            HEADER_CHUNK => {
                header.get_or_insert(chunk);
            }
            TABLE_CHUNK => {
                table.get_or_insert(chunk);
            }
            _ => {}
        }
        position += u64::from(chunk_size);
    }
    (header, table)
}

/// Decodes a file table stored with `encoding`. Returns `None` if that gives no
/// table that makes sense.
fn decode_table(
    raw: &[u8],
    table: ChunkPlace,
    encoding: TableEncoding,
    archive_size: u64,
) -> Option<Vec<ArchiveEntry>> {
    let mut data = raw.to_vec();
    if let Some(key) = encoding.key() {
        trivial_decrypt(&mut data, key);
    }
    if table.compressed {
        let cap = archive_size.min(u64::from(table.size) * MAX_TABLE_EXPANSION);
        data = lzhuf_decompress(&data, usize::try_from(cap).unwrap_or(usize::MAX))?;
    }
    parse_table(&data, archive_size)
}

impl Archive {
    /// Opens the archive and reads its file table.
    ///
    /// ```no_run
    /// use noolith_data::archive::Archive;
    /// use std::path::Path;
    /// # fn main() -> Result<(), noolith_data::archive::ArchiveError> {
    /// let archive = Archive::open(Path::new("gamedata.db0"))?;
    /// for entry in archive.entries() {
    ///     println!("{} {}", entry.name, entry.size_real);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn open(path: &Path) -> Result<Archive, ArchiveError> {
        let open_error = |source| ArchiveError::Open {
            path: path.to_path_buf(),
            source,
        };
        let mut file = File::open(path).map_err(open_error)?;
        let size = file.metadata().map_err(open_error)?.len();
        let (header, Some(table)) = find_chunks(&mut file, size) else {
            return Err(ArchiveError::NoTable(path.to_path_buf()));
        };

        let mut read_chunk = |chunk: ChunkPlace| -> Result<Vec<u8>, ArchiveError> {
            let mut raw = vec![0u8; chunk.size as usize];
            file.seek(SeekFrom::Start(chunk.offset))
                .and_then(|_| file.read_exact(&mut raw))
                .map_err(|source| ArchiveError::Read {
                    path: path.to_path_buf(),
                    source,
                })?;
            Ok(raw)
        };
        let header = match header {
            Some(chunk) => from_game_bytes(&read_chunk(chunk)?),
            None => String::new(),
        };
        let raw = read_chunk(table)?;

        // Shadow of Chernobyl's original archives have no header and a scrambled table.
        let encodings: &[TableEncoding] = if header.is_empty() {
            &TableEncoding::ALL
        } else {
            &[TableEncoding::Plain]
        };
        let (encoding, entries) = encodings
            .iter()
            .find_map(|&encoding| {
                decode_table(&raw, table, encoding, size).map(|entries| (encoding, entries))
            })
            .ok_or_else(|| ArchiveError::UnknownTable(path.to_path_buf()))?;
        Ok(Archive {
            path: path.to_path_buf(),
            #[cfg(any(unix, windows))]
            file,
            #[cfg(not(any(unix, windows)))]
            file: Mutex::new(file),
            size,
            header,
            encoding,
            entries,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The archive file's size in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// The file table, in its order.
    pub fn entries(&self) -> &[ArchiveEntry] {
        &self.entries
    }

    pub fn encoding(&self) -> TableEncoding {
        self.encoding
    }

    /// Returns the raw ini text of chunk 666, or empty if it is absent.
    pub fn header_text(&self) -> &str {
        &self.header
    }

    /// Returns the value of the header's first line that sets `key` (lower case),
    /// or empty if there is none.
    fn header_value(&self, key: &str) -> &str {
        self.header
            .split('\n')
            .filter_map(|line| line.split_once('='))
            .find(|(name, _)| lower(trim_value(name)) == key)
            .map_or("", |(_, value)| trim_value(value))
    }

    /// Returns the header's `entry_point`, such as `$fs_root$\gamedata\`, or empty
    /// if it is absent.
    pub fn entry_point(&self) -> &str {
        self.header_value("entry_point")
    }

    /// Returns false when the header says `auto_load = false` (multiplayer map
    /// archives).
    pub fn auto_load(&self) -> bool {
        matches!(
            lower(self.header_value("auto_load")).as_str(),
            "" | "true" | "on" | "1"
        )
    }

    /// Reads and decompresses one file. The game never checks the CRC
    /// (`CLocatorAPI::r_open`), so a mismatch doesn't fail: the result says
    /// whether it matched.
    pub fn read(&self, entry: &ArchiveEntry) -> Result<FileData, ArchiveError> {
        if entry.is_directory() {
            return Ok(FileData {
                data: Vec::new(),
                crc_matches: true,
            });
        }
        let mut stored = vec![0u8; entry.size_compressed as usize];
        self.read_exact_at(&mut stored, u64::from(entry.offset))
            .map_err(|source| ArchiveError::ReadFile {
                name: entry.name.clone(),
                source,
            })?;
        let data = if entry.size_compressed == entry.size_real {
            stored
        } else {
            lzo1x_decompress(&stored, entry.size_real as usize).ok_or_else(|| {
                ArchiveError::Decompress {
                    name: entry.name.clone(),
                }
            })?
        };
        let crc_matches = crc32(&data) == entry.crc;
        Ok(FileData { data, crc_matches })
    }

    /// Reads `buf.len()` bytes starting at `offset` without serializing concurrent
    /// readers on platforms with positional file reads.
    fn read_exact_at(&self, buf: &mut [u8], offset: u64) -> io::Result<()> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileExt;
            self.file.read_exact_at(buf, offset)
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::FileExt;
            let mut rest = buf;
            let mut at = offset;
            while !rest.is_empty() {
                let n = self.file.seek_read(rest, at)?;
                if n == 0 {
                    return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
                }
                rest = &mut rest[n..];
                at += n as u64;
            }
            Ok(())
        }
        #[cfg(not(any(unix, windows)))]
        {
            let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
            file.seek(SeekFrom::Start(offset))?;
            file.read_exact(buf)
        }
    }
}

/// Returns true for file names X-Ray treats as archives (`*.db*`, `*.xdb*`),
/// excluding Windows thumbnail caches.
pub fn is_archive_file_name(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()).map(lower) else {
        return false;
    };
    if name == "thumbs.db" {
        return false;
    }
    let Some((_, extension)) = name.rsplit_once('.') else {
        return false;
    };
    // db, db0..db9, dba..dbz, db10..; xdb, xdb0..
    extension
        .strip_prefix("db")
        .or_else(|| extension.strip_prefix("xdb"))
        .is_some_and(|suffix| {
            suffix.len() <= 2 && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_file_names() {
        for yes in [
            "gamedata.db0",
            "gamedata.dbb",
            "resources.db10",
            "mp_map.xdb",
            "x.xdb2",
            "PATCHES.DB",
        ] {
            assert!(is_archive_file_name(Path::new(yes)), "{yes}");
        }
        for no in [
            "Thumbs.db",
            "gamedata.dbxyz",
            "readme.txt",
            "db",
            "a.xdbabc",
            "noext",
        ] {
            assert!(!is_archive_file_name(Path::new(no)), "{no}");
        }
    }

    #[test]
    fn a_file_table() {
        // One file record and one folder record.
        let mut table = Vec::new();
        let mut record = |name: &[u8], real: u32, compressed: u32, crc: u32, offset: u32| {
            table.extend_from_slice(&((16 + name.len()) as u16).to_le_bytes());
            table.extend_from_slice(&real.to_le_bytes());
            table.extend_from_slice(&compressed.to_le_bytes());
            table.extend_from_slice(&crc.to_le_bytes());
            table.extend_from_slice(name);
            table.extend_from_slice(&offset.to_le_bytes());
        };
        record(b"Config/System.ltx", 100, 40, 0xDEAD_BEEF, 8);
        record(b"config\\", 0, 0, 0, 0);
        let entries = parse_table(&table, 1000).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries[0],
            ArchiveEntry {
                name: "config\\system.ltx".into(),
                size_real: 100,
                size_compressed: 40,
                crc: 0xDEAD_BEEF,
                offset: 8
            }
        );
        assert!(entries[1].is_directory() && !entries[0].is_directory());
        // A file past the end of the archive, a cut record and an empty table aren't
        // tables.
        assert!(parse_table(&table, 40).is_none());
        assert!(parse_table(&table[..table.len() - 3], 1000).is_none());
        assert!(parse_table(&[], 1000).is_none());
    }
}
