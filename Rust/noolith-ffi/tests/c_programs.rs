//! The C programs of tests/c, built with the system's C compiler against the static library and
//! run: what they print through the interface has to be what the Rust gives directly.
//! (Skipped, saying so, where there is no `cc`, no static library next to the tests, or no
//! LuaJIT named by NOOLITH_LUAJIT_LIB_DIR.)

use noolith_data::ini::Ini;
use noolith_data::text::to_game_bytes;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The static library cargo built beside this test (target/<profile>/libnoolith_ffi.a).
fn library() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let profile = exe.parent()?.parent()?;
    let lib = profile.join("libnoolith_ffi.a");
    lib.exists().then_some(lib)
}

/// LuaJIT's static library, which a program using the script engine links itself (the library
/// doesn't carry it): NOOLITH_LUAJIT_LIB_DIR's.
fn luajit() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var("NOOLITH_LUAJIT_LIB_DIR").ok()?);
    ["libluajit.a", "liblua51.a", "libluajit-5.1.a"].iter().map(|name| dir.join(name)).find(|path| path.exists())
}

/// Builds tests/c/<name>.c (or .cpp) with LuaJIT, which every program linking the library links
/// (the library calls it and doesn't carry it); None (and why, printed) if it can't be built
/// here.
fn build(name: &str) -> Option<PathBuf> {
    let Some(lua) = luajit() else {
        eprintln!("skipped: NOOLITH_LUAJIT_LIB_DIR names no LuaJIT library");
        return None;
    };
    build_with(name, &[lua])
}

fn build_with(name: &str, extra: &[PathBuf]) -> Option<PathBuf> {
    static BUILT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = BUILT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let Some(lib) = library() else {
        eprintln!("skipped: no libnoolith_ffi.a beside the tests");
        return None;
    };
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = std::env::temp_dir().join(format!("noolith-ffi-{name}-{}-{n}", std::process::id()));
    // A .c is built as C99, a .cpp as C++17 (the Unreal modules' use of the header).
    let cpp = here.join("tests/c").join(format!("{name}.cpp"));
    let (compiler, standard, source) = if cpp.exists() { ("c++", "-std=c++17", cpp) } else { ("cc", "-std=c99", here.join("tests/c").join(format!("{name}.c"))) };
    let made = Command::new(compiler)
        .args([standard, "-Wall", "-Wextra", "-Werror", "-I"])
        .arg(here.join("include"))
        .arg(source)
        .arg(&lib)
        .args(extra)
        .args(["-lpthread", "-ldl", "-lm", "-o"])
        .arg(&out)
        .status();
    match made {
        Ok(status) if status.success() => Some(out),
        Ok(status) => panic!("{name}.c did not build: {status}"),
        Err(error) => {
            eprintln!("skipped: no C compiler ({error})");
            None
        }
    }
}

fn run(program: &Path, args: &[&str]) -> Vec<u8> {
    let output = Command::new(program).args(args).output().expect("the program runs");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    output.stdout
}

/// What `noolith-parity ini` prints of a file.
fn dump(path: &str) -> Vec<u8> {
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
    let ini = Ini::load_file(path);
    let mut out = format!("sections {}\n", ini.sections().len()).into_bytes();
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

fn folder(files: &[(&str, &[u8])]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("noolith-ffi-files-{}-{}", std::process::id(), files[0].1.len()));
    let _ = std::fs::remove_dir_all(&dir);
    for (name, bytes) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    dir
}

#[test]
fn a_config_through_the_interface_is_the_rusts() {
    let Some(program) = build("ini") else { return };
    let dir = folder(&[
        ("main.ltx", b"; a config\r\n#include \"inc\\*.ltx\"\r\n[base]\r\ninherited = from base\r\nown = base's\r\n[child]:base\r\nown = child's ; comment\r\nnone\r\nempty =\r\n\"quoted\" = \"a, b\"\r\n"),
        ("inc/a.ltx", b"[included]\nk = \xe0\xe1\xe2 cp1251\nlist = a, b , c\n"),
        ("inc/b.ltx", b"[Included]\nmore = 1\n[other]\nback\\slash = x\\y\n"),
        ("broken.ltx", b"[unclosed\nline without section = 1\n[s]\n= no name\n"),
        ("empty.ltx", b""),
    ]);
    for name in ["main.ltx", "inc/a.ltx", "inc/b.ltx", "broken.ltx", "empty.ltx", "missing.ltx"] {
        let path = dir.join(name).to_string_lossy().into_owned();
        let through = run(&program, &[&path]);
        assert_eq!(String::from_utf8_lossy(&through), String::from_utf8_lossy(&dump(&path)), "{name}");
        assert_eq!(through, dump(&path), "{name}");
    }
    // The games' own, where the workspace has them (NOOLITH_FFI_GAMES: folders to look in).
    if let Ok(games) = std::env::var("NOOLITH_FFI_GAMES") {
        let mut count = 0;
        for game in games.split(':').filter(|g| !g.is_empty()) {
            let mut stack = vec![PathBuf::from(game)];
            while let Some(dir) = stack.pop() {
                for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        stack.push(path);
                    } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ltx")) {
                        let path = path.to_string_lossy().into_owned();
                        assert_eq!(run(&program, &[&path]), dump(&path), "{path}");
                        count += 1;
                    }
                }
            }
        }
        eprintln!("{count} of the games' configs the same through the interface");
    }
}

#[test]
fn a_config_read_through_the_hosts_files() {
    let Some(program) = build("ini") else { return };
    let dir = folder(&[
        ("main.ltx", b"#include \"a.ltx\"\n#include \"sub\\*.ltx\"\n#include \"missing.ltx\"\n[base]\ninherited = 1\n[child]:base\nown = 2\nnone\n"),
        ("a.ltx", b"[a]\nx = from a\n"),
        ("sub/b.ltx", b"[b]\ny = from b\n"),
    ]);
    let printed = String::from_utf8(run(&program, &["--host", &dir.to_string_lossy()])).unwrap();
    let expected = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/c/ini_host.expected")).unwrap();
    assert_eq!(printed, expected);
}

#[test]
fn the_header_from_cpp_as_unreal_uses_it() {
    let Some(program) = build("ini_cpp") else { return };
    let dir = folder(&[("models/light.ltx", b"[light_base]\ncolor = 1,0.5,0.25\nrange = 30\n")]);
    let text = "#include \"models\\light.ltx\"\n[torch_definition]:light_base\ncolor_r2 = 0.9, 0.8, 0.7\nspot_texture = internal\\internal_light_attclip\n";
    let printed = String::from_utf8(run(&program, &[text, &dir.to_string_lossy()])).unwrap();
    assert_eq!(printed, "color_r2 = 0.9,0.8,0.7\ncolor = 1,0.5,0.25\nrange = 30\nspot_texture = internal\\internal_light_attclip\nmissing: none\n");
}

/// A small made-up game: a binder, a section using it, alife.ltx's start date.
fn tiny_game() -> PathBuf {
    folder(&[
        ("configs/alife.ltx", b"[alife]\nstart_date = 12.05.2012\n"),
        ("configs/system.ltx", b"[dummy]\nclass = O_DUMMY\nscript_binding = test.bind\n"),
        ("scripts/_g.script", b"function printf(fmt, ...) log(string.format(fmt, ...)) end\n"),
        (
            "scripts/test.script",
            b"class \"binder\" (object_binder)\n\
function binder:__init(obj) super(obj) end\n\
function binder:net_spawn(se) log(\"net_spawn \" .. self.object:name()) return object_binder.net_spawn(self, se) end\n\
function binder:update(dt) log(\"update \" .. dt) object_binder.update(self, dt) end\n\
function binder:net_destroy() log(\"net_destroy \" .. self.object:name()) object_binder.net_destroy(self) end\n\
function bind(obj) obj:bind_object(binder(obj)) end\n",
        ),
    ])
}

#[test]
fn the_script_engine_and_its_host_table() {
    let Some(program) = build("engine") else { return };
    let printed = String::from_utf8(run(&program, &[&tiny_game().to_string_lossy()])).unwrap();
    let expected = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/c/engine.expected")).unwrap();
    assert_eq!(printed, expected);
}

/// The harness over the interface against the Rust harness, on the games of NOOLITH_FFI_HARNESS
/// ("<converted game folder>=<level>", several joined with ';'), timings cut. Name games that
/// repeat themselves run to run (Shadow of Chernobyl): Clear Sky's and Call of Pripyat's
/// scripts draw in an order LuaJIT's allocator decides, so neither harness repeats itself there.
#[test]
fn the_harness_over_the_interface_is_the_rust_one() {
    let Ok(games) = std::env::var("NOOLITH_FFI_HARNESS") else {
        eprintln!("skipped: NOOLITH_FFI_HARNESS names no games");
        return;
    };
    let exe = std::env::current_exe().unwrap();
    let rust = exe.parent().unwrap().parent().unwrap().join("noolith-script-harness");
    if !rust.exists() {
        eprintln!("skipped: no noolith-script-harness beside the tests (cargo build --release -p noolith-script)");
        return;
    }
    let Some(program) = build("harness") else { return };
    let cut = |bytes: Vec<u8>| -> String {
        String::from_utf8_lossy(&bytes)
            .lines()
            .map(|line| match line.rfind(" (") {
                Some(at) if line.ends_with(" s)") => line[..at].to_string(),
                _ => line.to_string(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    for game in games.split(';').filter(|g| !g.is_empty()) {
        let (folder, level) = game.split_once('=').expect("<folder>=<level>");
        let args = [folder, level, "2", "--quiet", "--assume-sounds", "--seed", "12345", "--lua", "return level.name(), #alife():actor():name()"];
        let through = cut(run(&program, &args));
        let direct = cut(run(&rust, &args));
        assert_eq!(through, direct, "{game}");
        eprintln!("{game}: {} lines the same", through.lines().count());
    }
}

/// The player's game through the interface (tests/c/player.cpp) on the games of
/// NOOLITH_FFI_PLAYER ("<converted game folder>=<level>", joined with ';'): what every game has
/// to give is checked; the numbers, which depend on the game, are printed.
#[test]
fn the_players_game_through_the_interface() {
    let Ok(games) = std::env::var("NOOLITH_FFI_PLAYER") else {
        eprintln!("skipped: NOOLITH_FFI_PLAYER names no games");
        return;
    };
    let Some(program) = build("player") else { return };
    for game in games.split(';').filter(|g| !g.is_empty()) {
        let (folder, level) = game.split_once('=').expect("<folder>=<level>");
        let printed = String::from_utf8_lossy(&run(&program, &[folder, level])).into_owned();
        for wanted in [
            "game open 1, actor before 0",
            "system.ltx actor section 1",
            "start 1, new game 1",
            "actor 1",
            "actor object 1",
            ", read back 1, the same 1",
            "world json read back 1",
            "main menu 1 active 1 cursor 1 mouse taken 1",
            "then active 0",
            "key kESCAPE 1, game time 1",
            "after the engine: actor 1",
            "attached to the next 1",
            "done",
        ] {
            assert!(printed.contains(wanted), "{game}: no \"{wanted}\" in:\n{printed}");
        }
        assert!(!printed.contains("lua failed"), "{game}:\n{printed}");
        // A hit hurts.
        let health = |line: &str| printed.lines().find(|l| l.starts_with(line)).and_then(|l| l.split("health ").nth(1)).and_then(|h| h.split(' ').next()).and_then(|h| h.parse::<f32>().ok());
        assert!(health("hit:") < health("new game:"), "{game}:\n{printed}");
        eprintln!("{game}:\n{printed}");
    }
}
