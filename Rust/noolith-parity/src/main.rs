//! The Rust half of the parity check: prints what the Rust port makes of a game file in the
//! same form as the C++ tool (`Converter/Tests/NoolithParityDump.cpp`), so the two outputs can
//! be compared byte for byte. `Rust/parity.sh` runs both over a converted game.
//!
//!   noolith-parity ini <file.ltx>      every section and line of an ini loaded from that file

use noolith_data::text::to_game_bytes;
use noolith_data::Ini;
use std::io::Write;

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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = match (args.get(1).map(String::as_str), args.get(2)) {
        (Some("ini"), Some(path)) => dump_ini(path),
        _ => {
            eprintln!("usage: noolith-parity ini <file.ltx>");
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
