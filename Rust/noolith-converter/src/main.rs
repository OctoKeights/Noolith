//! NoolithConverter: the command-line front end for noolith-data, and the port
//! of `Converter/NoolithConverter/main.cpp`.
//!
//! Commands:
//!
//! ```text
//! detect                     find installs (GOG, Steam, Epic)
//! identify <game-folder>     show which game and edition a folder holds
//! archives <game-folder>     list the archives and how each is stored
//! list <game-folder> [pattern]
//!                            list the game's files after patches are applied
//! index <out-dir> [game-folder...]
//!                            write a .tsv file index per install (by default,
//!                            of every install found)
//! extract <game-folder> <pattern> <out-dir>
//!                            write the matching files to a folder
//! verify <game-folder> [pattern]
//!                            read every matching file and check its CRC
//! textures <game-folder> <out-dir> [pattern]
//!                            convert textures to .ntex and textures.json
//! convert <game-folder> <out-dir> [options]
//!                            the full install-time conversion (see `usage`)
//! levels <game-folder>       list the levels in an install
//! ```
//!
//! It prints what the C++ program prints, byte for byte (apart from the seconds
//! a run took), and ends with the same exit code.

use noolith_data::archive::Archive;
use noolith_data::conversion::{
    convert_install, ConversionOptions, STEP_ANIMATIONS, STEP_COPY, STEP_LEVELS, STEP_MODELS,
    STEP_PHYSICS, STEP_TEXT, STEP_TEXTURES,
};
use noolith_data::file_io::{message, write_file_atomic};
use noolith_data::level::list_levels;
use noolith_data::paths::{lexically_relative, path_from_utf8, path_to_utf8, wildcard_match};
use noolith_data::text::{from_game_bytes, is_space, to_game_bytes};
use noolith_data::texture_conversion::{convert_textures, TextureConversionOptions};
use noolith_data::{
    find_installs, identify_install, Game, GameInstall, Store, Vfs, VfsFile, VfsSource,
};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Instant;

/// Text to print, as bytes. The C++ program writes the games' own names as
/// their files have them (Windows-1251 or UTF-8), and the disk's names as
/// UTF-8. Here a game string holds its bytes as chars, so each piece is added
/// by its kind.
#[derive(Default)]
struct Text(Vec<u8>);

impl Text {
    fn new() -> Text {
        Text::default()
    }

    /// Adds Unicode text: this program's own words, and names from the disk.
    fn s(mut self, text: &str) -> Text {
        self.0.extend_from_slice(text.as_bytes());
        self
    }

    /// Adds a game string: a game file's name, or what was typed on the command
    /// line.
    fn g(mut self, text: &str) -> Text {
        self.0.extend_from_slice(&to_game_bytes(text));
        self
    }

    /// Adds an error's message: as a game string, unless it has a character no game
    /// string has (a name from the disk in another alphabet).
    fn m(self, text: &str) -> Text {
        if text.chars().all(|c| (c as u32) < 256) {
            self.g(text)
        } else {
            self.s(text)
        }
    }
}

/// The standard output, kept in a buffer, as lists run to hundreds of thousands
/// of lines.
static OUT: LazyLock<Mutex<std::io::BufWriter<std::io::Stdout>>> =
    LazyLock::new(|| Mutex::new(std::io::BufWriter::new(std::io::stdout())));

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn out(text: Text) {
    let _ = lock(&OUT).write_all(&text.0);
}

fn flush() {
    let _ = lock(&OUT).flush();
}

/// Writes to the standard error, after what was printed before it.
fn err(text: Text) {
    flush();
    let _ = std::io::stderr().write_all(&text.0);
}

/// `printf("%-Ns")`: spaces after the text up to a width counted in bytes.
fn left(text: &str, width: usize) -> String {
    format!("{text}{}", " ".repeat(width.saturating_sub(text.len())))
}

fn megabytes(bytes: u64) -> f64 {
    bytes as f64 / 1_048_576.0
}

fn usage() -> i32 {
    err(Text::new().s("NoolithConverter - reads S.T.A.L.K.E.R. game data (all editions)\n\
\n\
Usage:\n\
\x20 NoolithConverter detect\n\
\x20 NoolithConverter identify <game-folder>\n\
\x20 NoolithConverter archives <game-folder>\n\
\x20 NoolithConverter list     <game-folder> [pattern]\n\
\x20 NoolithConverter index    <out-dir> [game-folder...]\n\
\x20 NoolithConverter extract  <game-folder> <pattern> <out-dir>\n\
\x20 NoolithConverter verify   <game-folder> [pattern]\n\
\x20 NoolithConverter textures <game-folder> <out-dir> [pattern]\n\
\x20 NoolithConverter convert  <game-folder> <out-dir> [--steps textures,models,animations,physics,levels,text,copy]\n\
\x20                           [--level <name>]... [--pattern <pattern>] [--glb] [--no-enhance] [--threads N]\n\
\x20 NoolithConverter levels   <game-folder>\n\
\n\
Patterns use * and ?, e.g. \"levels\\zaton\\*\" or \"*.ogf\". Matching ignores case.\n"));
    2
}

fn describe(g: &GameInstall) -> String {
    let mut s = if g.game == Game::Anomaly {
        g.game.as_str().to_string()
    } else {
        format!("{} - {}", g.game.as_str(), g.edition.as_str())
    };
    if !g.patch.is_empty() {
        s += &format!(" {}", g.patch);
    }
    if g.store != Store::Unknown {
        // A folder given by hand has no store to name.
        s += &format!(" ({})", g.store.as_str());
    }
    s
}

fn require_install(folder: &str) -> Result<GameInstall, String> {
    identify_install(&path_from_utf8(folder))
        .ok_or_else(|| format!("not a recognised S.T.A.L.K.E.R. install: {folder}"))
}

/// `std::filesystem::relative`: `path` as seen from `base`, both resolved first
/// (a link is named by where it leads). Empty when either cannot be.
fn relative(path: &Path, base: &Path) -> PathBuf {
    match (std::fs::canonicalize(path), std::fs::canonicalize(base)) {
        (Ok(path), Ok(base)) => lexically_relative(&path, &base),
        _ => PathBuf::new(),
    }
}

/// Where a file comes from: its archive or its loose file, from the install's
/// folder.
fn source_of(vfs: &Vfs, f: &VfsFile) -> String {
    let path = match &f.source {
        VfsSource::Archive { archive, .. } => vfs.archives()[*archive].path(),
        VfsSource::Loose(path) => path,
    };
    path_to_utf8(&relative(path, &vfs.install().root))
}

/// A file's line in a list: its path, size, CRC (archives have one) and source.
fn file_line(vfs: &Vfs, path: &str, f: &VfsFile) -> Text {
    let crc = vfs
        .archive_entry(f)
        .map_or("-".to_string(), |(_, entry)| format!("{:08x}", entry.crc));
    Text::new()
        .g(path)
        .s(&format!("\t{}\t{crc}\t{}\n", f.size, source_of(vfs, f)))
}

fn print_warnings(vfs: &Vfs) {
    for w in vfs.warnings() {
        err(Text::new().s("warning: ").m(w).s("\n"));
    }
}

fn cmd_detect() -> Result<i32, String> {
    let installs = find_installs();
    if installs.is_empty() {
        out(Text::new().s("No installs found through GOG, Steam or Epic. Pass a game folder to the other commands instead.\n"));
        return Ok(1);
    }
    for g in &installs {
        out(Text::new().s(&format!("{}\n    {}\n", describe(g), path_to_utf8(&g.root))));
    }
    Ok(0)
}

fn cmd_identify(folder: &str) -> Result<i32, String> {
    let g = require_install(folder)?;
    out(Text::new().s(&describe(&g)).s("\n"));
    Ok(0)
}

fn cmd_archives(folder: &str) -> Result<i32, String> {
    let g = require_install(folder)?;
    out(Text::new().s(&describe(&g)).s("\n"));
    for p in Vfs::archives_in_mount_order(&g) {
        let rel = left(&path_to_utf8(&relative(&p, &g.root)), 36);
        match Archive::open(&p) {
            Ok(a) => {
                let files = a.entries().iter().filter(|e| !e.is_directory()).count();
                let entry_point = a.entry_point();
                out(Text::new()
                    .s(&format!(
                        "  {rel} {files:>7} files  {} ",
                        left(a.encoding().as_str(), 26)
                    ))
                    .g(if entry_point.is_empty() {
                        "(no header)"
                    } else {
                        &entry_point
                    })
                    .s(if a.auto_load() {
                        "\n"
                    } else {
                        "  [not auto-loaded]\n"
                    }));
            }
            Err(error) => out(Text::new().s(&format!("  {rel} ERROR: ")).m(&error).s("\n")),
        }
    }
    Ok(0)
}

fn cmd_list(folder: &str, pattern: &str) -> Result<i32, String> {
    let vfs = Vfs::new(&require_install(folder)?)?;
    print_warnings(&vfs);
    for (path, f) in vfs.files() {
        if pattern.is_empty() || wildcard_match(pattern, path) {
            out(file_line(&vfs, path, f));
        }
    }
    Ok(0)
}

fn cmd_index(out_dir: &str, folders: &[String]) -> Result<i32, String> {
    let mut installs = Vec::new();
    if folders.is_empty() {
        installs = find_installs();
    } else {
        for f in folders {
            installs.push(require_install(f)?);
        }
    }
    if installs.is_empty() {
        err(Text::new().s("No installs found. Pass game folders explicitly.\n"));
        return Ok(1);
    }

    let out_dir = path_from_utf8(out_dir);
    std::fs::create_dir_all(&out_dir)
        .map_err(|error| format!("{}: {}", path_to_utf8(&out_dir), message(&error)))?;
    for g in &installs {
        let vfs = Vfs::new(g)?;
        print_warnings(&vfs);
        let file = out_dir.join(format!("{}.tsv", g.name()));
        let mut tsv = Text::new().s("path\tsize\tcrc32\tsource\n");
        for (path, f) in vfs.files() {
            tsv.0.extend_from_slice(&file_line(&vfs, path, f).0);
        }
        write_file_atomic(&file, &tsv.0)?;
        out(Text::new().s(&format!(
            "{}: {} files from {} archives -> {}\n",
            describe(g),
            vfs.files().len(),
            vfs.archives().len(),
            path_to_utf8(&file)
        )));
    }
    Ok(0)
}

fn cmd_extract(folder: &str, pattern: &str, out_dir: &str) -> Result<i32, String> {
    let vfs = Vfs::new(&require_install(folder)?)?;
    print_warnings(&vfs);
    let mut count = 0usize;
    for (path, f) in vfs.files() {
        if !wildcard_match(pattern, path) {
            continue;
        }
        let file = path_from_utf8(out_dir).join(path_from_utf8(&path.replace('\\', "/")));
        write_file_atomic(&file, &vfs.read(f)?)?;
        count += 1;
    }
    out(Text::new()
        .s(&format!("Extracted {count} files to "))
        .g(out_dir)
        .s("\n"));
    Ok(if count != 0 { 0 } else { 1 })
}

fn cmd_verify(folder: &str, pattern: &str) -> Result<i32, String> {
    let vfs = Vfs::new(&require_install(folder)?)?;
    print_warnings(&vfs);
    let (mut ok, mut failed, mut bytes) = (0usize, 0usize, 0u64);
    let start = Instant::now();
    for (path, f) in vfs.files() {
        if !pattern.is_empty() && !wildcard_match(pattern, path) {
            continue;
        }
        let read = vfs.read_checked(f).and_then(|(data, crc_matches)| {
            bytes += data.len() as u64;
            if crc_matches {
                Ok(())
            } else {
                Err("CRC mismatch (the game reads it anyway)".to_string())
            }
        });
        match read {
            Ok(()) => ok += 1,
            Err(error) => {
                err(Text::new().s("FAILED ").g(path).s(": ").m(&error).s("\n"));
                failed += 1;
            }
        }
    }
    let secs = start.elapsed().as_secs_f64();
    out(Text::new().s(&format!(
        "{ok} files OK, {failed} failed, {:.1} MB in {secs:.1} s\n",
        megabytes(bytes)
    )));
    Ok(if failed != 0 { 1 } else { 0 })
}

fn cmd_textures(folder: &str, out_dir: &str, pattern: &str) -> Result<i32, String> {
    let vfs = Vfs::new(&require_install(folder)?)?;
    print_warnings(&vfs);
    out(Text::new().s(&describe(vfs.install())).s("\n"));

    let last_percent = Mutex::new(-1i32);
    let progress = |done: usize, total: usize| {
        let percent = (done * 100 / total.max(1)) as i32;
        let mut last = lock(&last_percent);
        if percent != *last {
            *last = percent;
            out(Text::new().s(&format!(
                "\r  converting textures: {percent}% ({done}/{total})"
            )));
            flush();
        }
    };
    let mut options = TextureConversionOptions {
        progress: Some(&progress),
        ..TextureConversionOptions::default()
    };
    if !pattern.is_empty() {
        options.pattern = pattern.to_string();
    }

    let start = Instant::now();
    let r = convert_textures(&vfs, &path_from_utf8(out_dir), &options)?;
    let secs = start.elapsed().as_secs_f64();

    out(Text::new().s("\n"));
    out(Text::new().s(&format!(
        "  {} converted, {} failed, {:.1} MB -> {:.1} MB in {secs:.1} s\n",
        r.converted,
        r.failed,
        megabytes(r.bytes_in),
        megabytes(r.bytes_out)
    )));
    out(Text::new().s(&format!(
        "  texture parameters: {} from textures.ltx, {} from .thm files\n",
        r.params_from_ltx, r.params_from_thm
    )));
    let mut line = Text::new().s("  source formats:");
    for (name, n) in &r.source_formats {
        line = line.s(&format!(" {name}={n}"));
    }
    line = line.s("\n  roles:");
    for (name, n) in &r.roles {
        line = line.s(&format!(" {name}={n}"));
    }
    out(line.s("\n"));
    for error in r.errors.iter().take(20) {
        err(Text::new().s("  FAILED ").m(error).s("\n"));
    }
    if r.errors.len() > 20 {
        err(Text::new().s(&format!("  ... and {} more\n", r.errors.len() - 20)));
    }
    Ok(if r.failed != 0 { 1 } else { 0 })
}

fn cmd_levels(folder: &str) -> Result<i32, String> {
    let vfs = Vfs::new(&require_install(folder)?)?;
    for name in list_levels(&vfs) {
        out(Text::new().g(&name).s("\n"));
    }
    Ok(0)
}

/// `std::stoul` in base 10: spaces, a sign, then digits (what follows them is
/// left alone). The error is the one the C++ build's library gives.
fn stoul(text: &str) -> Result<u64, String> {
    let mut chars = text.chars().skip_while(|&c| is_space(c)).peekable();
    let negative = match chars.peek() {
        Some('-') => {
            chars.next();
            true
        }
        Some('+') => {
            chars.next();
            false
        }
        _ => false,
    };
    let mut value = 0u64;
    let mut digits = 0;
    let mut too_large = false;
    while let Some(digit) = chars.peek().and_then(|c| c.to_digit(10)) {
        match value
            .checked_mul(10)
            .and_then(|v| v.checked_add(u64::from(digit)))
        {
            Some(v) => value = v,
            None => too_large = true,
        }
        digits += 1;
        chars.next();
    }
    if digits == 0 || too_large {
        return Err("stoul".to_string());
    }
    Ok(if negative {
        value.wrapping_neg()
    } else {
        value
    })
}

fn cmd_convert(args: &[String]) -> Result<i32, String> {
    if args.len() < 3 {
        return Ok(usage());
    }
    let mut options = ConversionOptions::default();
    let mut i = 3;
    while i < args.len() {
        let a = args[i].as_str();
        let mut next = || -> Result<String, String> {
            if i + 1 >= args.len() {
                return Err(format!("{a} needs a value"));
            }
            i += 1;
            Ok(args[i].clone())
        };
        match a {
            "--glb" => options.write_glb = true,
            "--no-enhance" => options.enhance_textures = false,
            "--pattern" => options.pattern = next()?,
            "--level" => options.levels.push(next()?),
            "--threads" => options.threads = stoul(&next()?)? as u32 as usize,
            "--steps" => {
                options.steps = 0;
                for step in next()?.split(',') {
                    options.steps |= match step {
                        "textures" => STEP_TEXTURES,
                        "models" => STEP_MODELS,
                        "animations" => STEP_ANIMATIONS,
                        "physics" => STEP_PHYSICS,
                        "levels" => STEP_LEVELS,
                        "text" => STEP_TEXT,
                        "copy" => STEP_COPY,
                        "" => 0,
                        _ => return Err(format!("unknown step: {step}")),
                    };
                }
            }
            _ => return Err(format!("unknown option: {a}")),
        }
        i += 1;
    }

    let vfs = Vfs::new(&require_install(&args[1])?)?;
    print_warnings(&vfs);
    out(Text::new()
        .s(&describe(vfs.install()))
        .s(" -> ")
        .g(&args[2])
        .s("\n"));

    // The step being told of, and the last percentage printed for it.
    let told: Mutex<(String, i32)> = Mutex::new((String::new(), -1));
    let progress = |step: &str, done: usize, total: usize| {
        let percent = (done * 100 / total.max(1)) as i32;
        let mut told = lock(&told);
        if step != told.0 {
            if !told.0.is_empty() {
                out(Text::new().s("\n"));
            }
            told.0 = step.to_string();
            told.1 = -1;
        }
        if percent != told.1 {
            told.1 = percent;
            out(Text::new().s(&format!("\r  {step}: {percent}% ({done}/{total})")));
            flush();
        }
    };
    options.progress = Some(&progress);

    let report = convert_install(&vfs, &path_from_utf8(&args[2]), &options)?;
    out(Text::new().s("\n"));
    let mut failed = 0usize;
    for (name, s) in &report.steps {
        out(Text::new().s(&format!(
            "  {} {:>6} converted, {:>4} failed, {:>8.1} MB\n",
            left(name, 11),
            s.converted,
            s.failed,
            megabytes(s.bytes_out)
        )));
        for error in s.errors.iter().take(10) {
            err(Text::new().s("    ").m(error).s("\n"));
        }
        if s.errors.len() > 10 {
            err(Text::new().s(&format!("    ... and {} more\n", s.errors.len() - 10)));
        }
        failed += s.failed;
    }
    for file in &report.warnings {
        err(Text::new()
            .s("  warning: CRC mismatch (used anyway, as the game does): ")
            .g(file)
            .s("\n"));
    }
    out(Text::new().s(&format!("  done in {:.1} s\n", report.seconds)));
    Ok(if failed != 0 { 1 } else { 0 })
}

fn run(args: &[String]) -> Result<i32, String> {
    let Some(cmd) = args.first() else {
        return Ok(usage());
    };
    let arg = |i: usize| args.get(i).map_or("", String::as_str);

    match (cmd.as_str(), args.len()) {
        ("detect", _) => cmd_detect(),
        ("identify", 2) => cmd_identify(&args[1]),
        ("archives", 2) => cmd_archives(&args[1]),
        ("list", 2 | 3) => cmd_list(&args[1], arg(2)),
        ("index", 2..) => cmd_index(&args[1], &args[2..]),
        ("extract", 4) => cmd_extract(&args[1], &args[2], &args[3]),
        ("verify", 2 | 3) => cmd_verify(&args[1], arg(2)),
        ("textures", 3 | 4) => cmd_textures(&args[1], &args[2], arg(3)),
        ("convert", _) => cmd_convert(args),
        ("levels", 2) => cmd_levels(&args[1]),
        _ => Ok(usage()),
    }
}

/// The command line as game strings: its bytes where the system's text is
/// bytes, and its UTF-8 elsewhere, as the C++ program takes it.
fn arguments() -> Vec<String> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        std::env::args_os()
            .skip(1)
            .map(|a| from_game_bytes(a.as_bytes()))
            .collect()
    }
    #[cfg(not(unix))]
    {
        std::env::args_os()
            .skip(1)
            .map(|a| from_game_bytes(a.to_string_lossy().as_bytes()))
            .collect()
    }
}

/// Tells the console that what is printed is UTF-8.
#[cfg(windows)]
fn utf8_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetConsoleOutputCP(code_page: u32) -> i32;
    }
    const CP_UTF8: u32 = 65001;
    // SAFETY: a call of the Windows API that takes a number and changes only the
    // console.
    unsafe {
        SetConsoleOutputCP(CP_UTF8);
    }
}

#[cfg(not(windows))]
fn utf8_console() {}

fn main() {
    utf8_console();
    let code = match run(&arguments()) {
        Ok(code) => code,
        Err(error) => {
            err(Text::new().s("error: ").m(&error).s("\n"));
            1
        }
    };
    flush();
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_stoul_reads_them() {
        assert_eq!(stoul("8"), Ok(8));
        assert_eq!(stoul(" \t+12 threads"), Ok(12));
        assert_eq!(stoul("-1"), Ok(u64::MAX));
        assert_eq!(stoul("18446744073709551615"), Ok(u64::MAX));
        assert_eq!(stoul("18446744073709551616"), Err("stoul".to_string()));
        assert_eq!(stoul("x"), Err("stoul".to_string()));
        assert_eq!(stoul(""), Err("stoul".to_string()));
    }

    #[test]
    fn what_an_install_is_called() {
        let mut g = GameInstall {
            game: Game::Anomaly,
            patch: "1.5.3".to_string(),
            ..GameInstall::default()
        };
        assert_eq!(describe(&g), "Anomaly 1.5.3");
        g.game = Game::CallOfPripyat;
        g.patch.clear();
        assert_eq!(
            describe(&g),
            format!("{} - {}", g.game.as_str(), g.edition.as_str())
        );
        assert_eq!(left("ab", 5), "ab   ");
        assert_eq!(left("abcdef", 5), "abcdef");
    }

    #[test]
    fn text_by_its_kind() {
        // A game string's chars are bytes, Unicode text is UTF-8, and a message is told
        // apart.
        assert_eq!(Text::new().g("\u{f2}x").0, [0xf2, b'x']);
        assert_eq!(Text::new().s("\u{f2}x").0, [0xc3, 0xb2, b'x']);
        assert_eq!(Text::new().m("\u{f2}").0, [0xf2]);
        assert_eq!(Text::new().m("\u{442}").0, [0xd1, 0x82]);
    }
}
