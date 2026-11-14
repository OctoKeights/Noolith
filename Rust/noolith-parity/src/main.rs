//! The Rust half of the parity check: prints what the Rust port makes of a game file in the
//! same form as the C++ tool (`Converter/Tests/NoolithParityDump.cpp`), so the two outputs can
//! be compared byte for byte. `Rust/parity.sh` runs both over a converted game.
//!
//!   noolith-parity ini <file.ltx>      every section and line of an ini loaded from that file
//!   noolith-parity archive <file.db>   an archive's header and file table, and every file read:
//!                                      the CRC of what came out and whether it's the table's
//!   noolith-parity vfs <install>       what the install is, its archives in mount order, and
//!                                      every file of its virtual file system: where it comes
//!                                      from and the CRC of what reading it gives

use noolith_data::archive::Archive;
use noolith_data::compression::crc32;
use noolith_data::paths::{lexically_relative, path_to_utf8};
use noolith_data::text::to_game_bytes;
use noolith_data::{identify_install, Ini, Vfs, VfsSource};
use std::io::Write;
use std::path::Path;

fn escape(text: &str, out: &mut Vec<u8>) {
    for b in to_game_bytes(text) {
        match b {
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\\' => out.extend_from_slice(b"\\\\"),
            _ => out.push(b),
        }
    }
}

fn dump_ini(path: &str) -> Vec<u8> {
    let ini = Ini::load_file(path);
    let mut out = Vec::new();
    out.extend_from_slice(format!("sections {}\n", ini.section_count()).as_bytes());
    for section in ini.sections() {
        out.push(b'[');
        escape(&section.name, &mut out);
        out.extend_from_slice(format!("] {}\n", section.data.len()).as_bytes());
        for item in &section.data {
            escape(&item.name, &mut out);
            if item.has_value {
                out.push(b'=');
                escape(&item.value, &mut out);
            }
            out.push(b'\n');
        }
    }
    out
}

fn dump_archive(path: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let Ok(archive) = Archive::open(std::path::Path::new(path)) else {
        out.extend_from_slice(b"cannot be opened\n");
        return out;
    };
    out.extend_from_slice(format!("encoding {}\n", archive.encoding().as_str()).as_bytes());
    out.extend_from_slice(b"header ");
    escape(archive.header_text(), &mut out);
    out.extend_from_slice(b"\nentry_point ");
    escape(&archive.entry_point(), &mut out);
    out.extend_from_slice(format!("\nauto_load {}\n", archive.auto_load() as u8).as_bytes());
    out.extend_from_slice(format!("entries {}\n", archive.entries().len()).as_bytes());
    for entry in archive.entries() {
        escape(&entry.name, &mut out);
        out.extend_from_slice(format!("\t{}\t{}\t{:08x}\t{}\t", entry.size_real, entry.size_compressed, entry.crc, entry.offset).as_bytes());
        match archive.read(entry) {
            Ok((data, matches)) => out.extend_from_slice(format!("{:08x} {}\n", crc32(&data), matches as u8).as_bytes()),
            Err(_) => out.extend_from_slice(b"unreadable\n"),
        }
    }
    out
}

fn dump_vfs(folder: &str) -> Vec<u8> {
    let Some(install) = identify_install(Path::new(folder)) else { return b"not an install\n".to_vec() };
    let relative = |path: &Path| path_to_utf8(&lexically_relative(path, &install.root));
    let mut out = Vec::new();
    let line = |out: &mut Vec<u8>, text: String| {
        out.extend_from_slice(text.as_bytes());
        out.push(b'\n');
    };
    line(&mut out, format!("install {}", install.name()));
    line(&mut out, format!("game {} ({})", install.game.as_str(), install.game.short()));
    line(&mut out, format!("edition {}", install.edition.as_str()));
    line(&mut out, format!("store {}", install.store.as_str()));
    line(&mut out, format!("patch {}", install.patch));
    line(&mut out, format!("fsgame {}", relative(&install.fsgame)));
    line(&mut out, format!("gamedata {}", relative(&Vfs::game_data_folder(&install))));
    let order = Vfs::archives_in_mount_order(&install);
    line(&mut out, format!("mount order {}", order.len()));
    for path in &order {
        line(&mut out, relative(path));
    }
    match Vfs::new(&install) {
        Ok(vfs) => {
            line(&mut out, format!("archives {}", vfs.archives().len()));
            for archive in vfs.archives() {
                line(&mut out, relative(archive.path()));
            }
            line(&mut out, format!("warnings {}", vfs.warnings().len()));
            for warning in vfs.warnings() {
                line(&mut out, warning.clone());
            }
            line(&mut out, format!("files {}", vfs.files().len()));
            for (path, file) in vfs.files() {
                escape(path, &mut out);
                let source = match &file.source {
                    VfsSource::Archive { archive, .. } => relative(vfs.archives()[*archive].path()),
                    VfsSource::Loose(loose) => format!("loose {}", relative(loose)),
                };
                out.extend_from_slice(format!("\t{}\t{}", file.size, source).as_bytes());
                match vfs.read(file) {
                    Ok(data) => line(&mut out, format!("\t{:08x}", crc32(&data))),
                    Err(_) => line(&mut out, "\tunreadable".to_string()),
                }
            }
            let mismatches = vfs.crc_mismatches();
            line(&mut out, format!("crc mismatches {}", mismatches.len()));
            for path in &mismatches {
                escape(path, &mut out);
                out.push(b'\n');
            }
        }
        Err(_) => line(&mut out, "no game data".to_string()),
    }
    line(&mut out, format!("fingerprint {}", Vfs::source_fingerprint(&install)));
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = match (args.get(1).map(String::as_str), args.get(2)) {
        (Some("ini"), Some(path)) => dump_ini(path),
        (Some("archive"), Some(path)) => dump_archive(path),
        (Some("vfs"), Some(path)) => dump_vfs(path),
        _ => {
            eprintln!("usage: noolith-parity ini <file.ltx> | archive <file.db> | vfs <install folder>");
            std::process::exit(2);
        }
    };
    // (A reader that stops early, like `head`, is not an error.)
    if let Err(error) = std::io::stdout().write_all(&out) {
        if error.kind() != std::io::ErrorKind::BrokenPipe {
            eprintln!("noolith-parity: {error}");
            std::process::exit(1);
        }
    }
}
