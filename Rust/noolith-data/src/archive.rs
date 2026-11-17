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

use crate::compression::{crc32, lzhuf_decompress, lzo1x_decompress, trivial_decrypt, XrKey};
use crate::text::{from_game_bytes, lower};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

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
    pub fn is_directory(&self) -> bool {
        self.name.ends_with('\\')
    }
}

/// How an archive's file table was stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableEncoding {
    Plain,
    EncryptedWorldwide,
    EncryptedRussian,
}

impl TableEncoding {
    pub fn as_str(self) -> &'static str {
        match self {
            TableEncoding::Plain => "plain",
            TableEncoding::EncryptedWorldwide => "encrypted (worldwide key)",
            TableEncoding::EncryptedRussian => "encrypted (russian key)",
        }
    }
}

/// An open archive: its file table, and its files on request.
pub struct Archive {
    path: PathBuf,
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

fn read_u16(p: &[u8]) -> u16 {
    u16::from_le_bytes([p[0], p[1]])
}

fn read_u32(p: &[u8]) -> u32 {
    u32::from_le_bytes([p[0], p[1], p[2], p[3]])
}

/// Trims spaces, tabs, line ends and quotes, as the header's values need.
fn trim_value(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\r', '\n', '"'])
}

/// Parses a decoded file table. Returns `None` if it doesn't look like a valid
/// table.
fn parse_table(table: &[u8], archive_size: u64) -> Option<Vec<ArchiveEntry>> {
    let mut entries = Vec::new();
    let mut o = 0usize;
    while o + 2 <= table.len() {
        let record_size = read_u16(&table[o..]) as usize;
        // A record: u32 size_real, u32 size_compr, u32 crc, name and u32 offset.
        if record_size < 16 || o + 2 + record_size > table.len() {
            return None;
        }
        let r = &table[o + 2..o + 2 + record_size];
        let name_length = record_size - 16;
        let entry = ArchiveEntry {
            size_real: read_u32(r),
            size_compressed: read_u32(&r[4..]),
            crc: read_u32(&r[8..]),
            name: lower(&from_game_bytes(&r[12..12 + name_length])).replace('/', "\\"),
            offset: read_u32(&r[12 + name_length..]),
        };
        if !entry.is_directory()
            && entry.offset as u64 + entry.size_compressed as u64 > archive_size
        {
            return None;
        }
        entries.push(entry);
        o += 2 + record_size;
    }
    (!entries.is_empty()).then_some(entries)
}

#[derive(Clone, Copy, Default)]
struct Found {
    found: bool,
    compressed: bool,
    offset: u64,
    size: u32,
}

impl Archive {
    /// Opens the archive and reads its file table.
    pub fn open(path: &Path) -> Result<Archive, String> {
        let shown = path.display();
        let mut file = File::open(path).map_err(|_| format!("cannot open {shown}"))?;
        let size = file
            .metadata()
            .map_err(|_| format!("cannot open {shown}"))?
            .len();

        // As `open_chunk` does (xrCore/LocatorAPI.cpp), each chunk is found from the
        // start of the file, so the header counts wherever it is.
        let (mut header, mut table) = (Found::default(), Found::default());
        let mut pos = 0u64;
        while pos + 8 <= size && !(header.found && table.found) {
            let mut head = [0u8; 8];
            if file.seek(SeekFrom::Start(pos)).is_err() || file.read_exact(&mut head).is_err() {
                break;
            }
            let kind = read_u32(&head);
            let chunk_size = read_u32(&head[4..]);
            let id = kind & !COMPRESSED_FLAG;
            pos += 8;
            if pos + chunk_size as u64 > size {
                break;
            }
            let chunk = Found {
                found: true,
                compressed: kind & COMPRESSED_FLAG != 0,
                offset: pos,
                size: chunk_size,
            };
            if id == HEADER_CHUNK && !header.found {
                header = chunk;
            } else if id == TABLE_CHUNK && !table.found {
                table = chunk;
            }
            pos += chunk_size as u64;
        }
        if !table.found {
            return Err(format!("no file table found in {shown}"));
        }

        let mut read_chunk = |chunk: &Found| -> Result<Vec<u8>, String> {
            let mut raw = vec![0u8; chunk.size as usize];
            file.seek(SeekFrom::Start(chunk.offset))
                .and_then(|_| file.read_exact(&mut raw))
                .map_err(|_| format!("read error in {shown}"))?;
            Ok(raw)
        };
        let header_text = if header.found {
            from_game_bytes(&read_chunk(&header)?)
        } else {
            String::new()
        };
        let raw = read_chunk(&table)?;

        // Shadow of Chernobyl's original archives have no header and a scrambled table.
        let may_be_encrypted = header_text.is_empty();
        for attempt in [
            TableEncoding::Plain,
            TableEncoding::EncryptedWorldwide,
            TableEncoding::EncryptedRussian,
        ] {
            if attempt != TableEncoding::Plain && !may_be_encrypted {
                break;
            }
            let mut data = raw.clone();
            match attempt {
                TableEncoding::EncryptedWorldwide => trivial_decrypt(&mut data, XrKey::Worldwide),
                TableEncoding::EncryptedRussian => trivial_decrypt(&mut data, XrKey::Russian),
                TableEncoding::Plain => {}
            }
            if table.compressed {
                let cap = size.min(table.size as u64 * MAX_TABLE_EXPANSION) as usize;
                match lzhuf_decompress(&data, cap) {
                    Some(decoded) => data = decoded,
                    None => continue,
                }
            }
            if let Some(entries) = parse_table(&data, size) {
                return Ok(Archive {
                    path: path.to_path_buf(),
                    file: Mutex::new(file),
                    size,
                    header: header_text,
                    encoding: attempt,
                    entries,
                });
            }
        }
        Err(format!("cannot read the file table of {shown}"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn size(&self) -> u64 {
        self.size
    }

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

    fn header_value(&self, key: &str) -> String {
        for line in self.header.split('\n') {
            if let Some(eq) = line.find('=') {
                if lower(trim_value(&line[..eq])) == key {
                    return trim_value(&line[eq + 1..]).to_string();
                }
            }
        }
        String::new()
    }

    /// Returns the header's `entry_point`, such as `$fs_root$\gamedata\`, or empty
    /// if it is absent.
    pub fn entry_point(&self) -> String {
        self.header_value("entry_point")
    }

    /// Returns false when the header says `auto_load = false` (multiplayer map
    /// archives).
    pub fn auto_load(&self) -> bool {
        let value = lower(&self.header_value("auto_load"));
        value.is_empty() || value == "true" || value == "on" || value == "1"
    }

    /// Reads and decompresses one file. The game never checks the CRC
    /// (`CLocatorAPI::r_open`), so a mismatch doesn't fail: the second value says
    /// whether it matched.
    pub fn read(&self, entry: &ArchiveEntry) -> Result<(Vec<u8>, bool), String> {
        if entry.is_directory() {
            return Ok((Vec::new(), true));
        }
        let mut stored = vec![0u8; entry.size_compressed as usize];
        {
            let mut file = self
                .file
                .lock()
                .map_err(|_| format!("read error: {}", entry.name))?;
            file.seek(SeekFrom::Start(entry.offset as u64))
                .and_then(|_| file.read_exact(&mut stored))
                .map_err(|_| format!("read error: {}", entry.name))?;
        }
        let data = if entry.size_compressed == entry.size_real {
            stored
        } else {
            lzo1x_decompress(&stored, entry.size_real as usize)
                .ok_or_else(|| format!("decompression failed: {}", entry.name))?
        };
        let matches = crc32(&data) == entry.crc;
        Ok((data, matches))
    }
}

/// Returns true for file names X-Ray treats as archives (`*.db*`, `*.xdb*`),
/// excluding Windows thumbnail caches.
pub fn is_archive_file_name(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()).map(lower) else {
        return false;
    };
    if name == "thumbs.db" || name.len() < 3 {
        return false;
    }
    let Some(dot) = name.rfind('.') else {
        return false;
    };
    let extension = &name[dot + 1..];
    // db, db0..db9, dba..dbz, db10..; xdb, xdb0..
    let suffix_ok = |s: &str| s.len() <= 2 && s.bytes().all(|c| c.is_ascii_alphanumeric());
    if let Some(suffix) = extension.strip_prefix("db") {
        return suffix_ok(suffix);
    }
    if let Some(suffix) = extension.strip_prefix("xdb") {
        return suffix_ok(suffix);
    }
    false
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
