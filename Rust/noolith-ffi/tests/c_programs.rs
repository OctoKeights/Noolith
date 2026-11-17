//! The C programs of tests/c, built with the system's C compiler against the
//! static library and run. What they print through the interface has to be what
//! the Rust gives directly. They are skipped, saying so, where there is no
//! `cc`, no static library next to the tests, or no LuaJIT named by
//! `NOOLITH_LUAJIT_LIB_DIR`.
//!
//! `cargo test` builds the crate as an rlib for the tests, not as the static
//! library, so the tests build that themselves first (`cargo build -p
//! noolith-ffi`, in the tests' profile). Otherwise they would link one left
//! from an earlier build.

mod layout;

use noolith_data::ini::Ini;
use noolith_data::text::to_game_bytes;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Returns the static library beside this test
/// (target/<profile>/libnoolith_ffi.a), built again first so that it is the
/// sources' (once for all the tests).
fn library() -> Option<PathBuf> {
    static BUILT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let exe = std::env::current_exe().ok()?;
    let profile = exe.parent()?.parent()?;
    let built = *BUILT.get_or_init(|| {
        let mut cargo = Command::new(env!("CARGO"));
        cargo
            .args(["build", "-q", "-p", "noolith-ffi", "--lib"])
            .current_dir(env!("CARGO_MANIFEST_DIR"));
        if profile.file_name().is_some_and(|name| name == "release") {
            cargo.arg("--release");
        }
        if let Some(target) = profile.parent() {
            cargo.env("CARGO_TARGET_DIR", target);
        }
        match cargo.status() {
            Ok(status) if status.success() => true,
            Ok(status) => panic!("cargo build -p noolith-ffi failed: {status}"),
            Err(error) => {
                eprintln!("skipped: cargo didn't run ({error})");
                false
            }
        }
    });
    let lib = profile.join("libnoolith_ffi.a");
    (built && lib.exists()).then_some(lib)
}

/// Returns `NOOLITH_LUAJIT_LIB_DIR`'s LuaJIT static library. A program using
/// the script engine links it itself, as the library doesn't carry it.
fn luajit() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var("NOOLITH_LUAJIT_LIB_DIR").ok()?);
    ["libluajit.a", "liblua51.a", "libluajit-5.1.a"]
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.exists())
}

/// Builds tests/c/<name>.c (or .cpp) with LuaJIT, which every program linking
/// the library links (the library calls it and doesn't carry it). Returns None,
/// printing why, if it can't be built here.
fn build(name: &str) -> Option<Built> {
    let Some(lua) = luajit() else {
        eprintln!("skipped: NOOLITH_LUAJIT_LIB_DIR names no LuaJIT library");
        return None;
    };
    build_with(name, &[lua])
}

/// A program built for a test, removed again when the test is done with it
/// (each is tens of megabytes).
struct Built(PathBuf);

impl std::ops::Deref for Built {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Built {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn build_with(name: &str, extra: &[PathBuf]) -> Option<Built> {
    static BUILT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = BUILT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let Some(lib) = library() else {
        eprintln!("skipped: no libnoolith_ffi.a beside the tests");
        return None;
    };
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = std::env::temp_dir().join(format!("noolith-ffi-{name}-{}-{n}", std::process::id()));
    // A .c is built as C99 and a .cpp as C++17, as the Unreal modules use the
    // header.
    let cpp = here.join("tests/c").join(format!("{name}.cpp"));
    let (compiler, standard, source) = if cpp.exists() {
        ("c++", "-std=c++17", cpp)
    } else {
        (
            "cc",
            "-std=c99",
            here.join("tests/c").join(format!("{name}.c")),
        )
    };
    let made = Command::new(compiler)
        .args([standard, "-Wall", "-Wextra", "-Wpedantic", "-Werror", "-I"])
        .arg(here.join("include"))
        .arg(source)
        .arg(&lib)
        .args(extra)
        .args(["-lpthread", "-ldl", "-lm", "-o"])
        .arg(&out)
        .status();
    match made {
        Ok(status) if status.success() => Some(Built(out)),
        Ok(status) => panic!("{name}.c did not build: {status}"),
        Err(error) => {
            eprintln!("skipped: no C compiler ({error})");
            None
        }
    }
}

fn run(program: &Path, args: &[&str]) -> Vec<u8> {
    let output = Command::new(program)
        .args(args)
        .output()
        .expect("the program runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// Returns what `noolith-parity ini` prints of a file.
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
    let dir = std::env::temp_dir().join(format!(
        "noolith-ffi-files-{}-{}",
        std::process::id(),
        files[0].1.len()
    ));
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
    for name in [
        "main.ltx",
        "inc/a.ltx",
        "inc/b.ltx",
        "broken.ltx",
        "empty.ltx",
        "missing.ltx",
    ] {
        let path = dir.join(name).to_string_lossy().into_owned();
        let through = run(&program, &[&path]);
        assert_eq!(
            String::from_utf8_lossy(&through),
            String::from_utf8_lossy(&dump(&path)),
            "{name}"
        );
        assert_eq!(through, dump(&path), "{name}");
    }
    // The games' own, where the workspace has them (`NOOLITH_FFI_GAMES` names
    // folders to look in).
    if let Ok(games) = std::env::var("NOOLITH_FFI_GAMES") {
        let mut count = 0;
        for game in games.split(':').filter(|g| !g.is_empty()) {
            let mut stack = vec![PathBuf::from(game)];
            while let Some(dir) = stack.pop() {
                for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        stack.push(path);
                    } else if path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("ltx"))
                    {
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
    let expected = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/c/ini_host.expected"),
    )
    .unwrap();
    assert_eq!(printed, expected);
}

#[test]
fn the_header_from_cpp_as_unreal_uses_it() {
    let Some(program) = build("ini_cpp") else {
        return;
    };
    let dir = folder(&[(
        "models/light.ltx",
        b"[light_base]\ncolor = 1,0.5,0.25\nrange = 30\n",
    )]);
    let text = "#include \"models\\light.ltx\"\n[torch_definition]:light_base\ncolor_r2 = 0.9, 0.8, 0.7\nspot_texture = internal\\internal_light_attclip\n";
    let printed = String::from_utf8(run(&program, &[text, &dir.to_string_lossy()])).unwrap();
    assert_eq!(
        printed,
        "color_r2 = 0.9,0.8,0.7\ncolor = 1,0.5,0.25\nrange = 30\nspot_texture = internal\\internal_light_attclip\nmissing: none\n"
    );
}

/// Makes a small made-up game: a binder, a section using it and alife.ltx's
/// start date.
fn tiny_game() -> PathBuf {
    folder(&[
        ("configs/alife.ltx", b"[alife]\nstart_date = 12.05.2012\n"),
        ("configs/system.ltx", b"[dummy]\nclass = O_DUMMY\nscript_binding = test.bind\n"),
        ("scripts/_g.script", b"function printf(fmt, ...) log(string.format(fmt, ...)) end\n"),
        ("scripts/hello.script", b"log(\"hello's top level\")\nfunction hi() log(\"hi called\") end\nfunction fails() error(\"it failed\") end\n"),
        ("scripts/broken.script", b"function broken( log(1) end\n"),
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
    let Some(program) = build("engine") else {
        return;
    };
    let printed = String::from_utf8(run(&program, &[&tiny_game().to_string_lossy()])).unwrap();
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/c/engine.expected");
    // `NOOLITH_FFI_BLESS=1` writes what was printed as what's expected. Please read
    // it before committing.
    if std::env::var_os("NOOLITH_FFI_BLESS").is_some() {
        std::fs::write(&file, &printed).unwrap();
    }
    assert_eq!(printed, std::fs::read_to_string(&file).unwrap());
}

/// The harness over the interface against the Rust harness, on the games of
/// `NOOLITH_FFI_HARNESS` ("<converted game folder>=<level>", several joined
/// with ';'), with the timings cut.
///
/// Please name games that repeat themselves from run to run (Shadow of
/// Chernobyl). Clear Sky's and Call of Pripyat's scripts draw in an order
/// LuaJIT's allocator decides, so neither harness repeats itself there.
#[test]
fn the_harness_over_the_interface_is_the_rust_one() {
    let Ok(games) = std::env::var("NOOLITH_FFI_HARNESS") else {
        eprintln!("skipped: NOOLITH_FFI_HARNESS names no games");
        return;
    };
    let exe = std::env::current_exe().unwrap();
    let rust = exe
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("noolith-script-harness");
    if !rust.exists() {
        eprintln!(
            "skipped: no noolith-script-harness beside the tests (cargo build --release -p noolith-script)"
        );
        return;
    }
    let Some(program) = build("harness") else {
        return;
    };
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
        let args = [
            folder,
            level,
            "2",
            "--quiet",
            "--assume-sounds",
            "--seed",
            "12345",
            "--lua",
            "return level.name(), #alife():actor():name()",
        ];
        let through = cut(run(&program, &args));
        let direct = cut(run(&rust, &args));
        assert_eq!(through, direct, "{game}");
        eprintln!("{game}: {} lines the same", through.lines().count());
    }
}

/// The player's game through the interface (tests/c/player.cpp) on the games of
/// `NOOLITH_FFI_PLAYER` ("<converted game folder>=<level>", joined with ';').
/// What every game has to give is checked, and the numbers, which depend on the
/// game, are printed.
#[test]
fn the_players_game_through_the_interface() {
    let Ok(games) = std::env::var("NOOLITH_FFI_PLAYER") else {
        eprintln!("skipped: NOOLITH_FFI_PLAYER names no games");
        return;
    };
    let Some(program) = build("player") else {
        return;
    };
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
            "world: own 1, taken 1, taken one again 0, thrown 1; lying medkit(test:1, ",
            "world json read back 1",
            "main menu 1 active 1 cursor 1 mouse taken 1",
            "then active 0",
            "key kESCAPE 1, game time 1",
            ": counted 1, by id 1, sane 1",
            "after the engine: actor 1",
            "attached to the next 1",
            "done",
        ] {
            assert!(
                printed.contains(wanted),
                "{game}: no \"{wanted}\" in:\n{printed}"
            );
        }
        assert!(!printed.contains("lua failed"), "{game}:\n{printed}");
        // A hit hurts.
        let health = |line: &str| {
            printed
                .lines()
                .find(|l| l.starts_with(line))
                .and_then(|l| l.split("health ").nth(1))
                .and_then(|h| h.split(' ').next())
                .and_then(|h| h.parse::<f32>().ok())
        };
        assert!(health("hit:") < health("new game:"), "{game}:\n{printed}");
        eprintln!("{game}:\n{printed}");
    }
}

/// Returns what tests/c/combat.c prints, done with the data crate directly.
fn combat_direct(system: &str, gamemtl: &str) -> String {
    use noolith_data::game::combat::{
        ArmorFormula, BoneProtections, EntityCondition, HitType, random_int, seed_game_random,
    };
    use noolith_data::game::weapon::{BallisticsConfig, Bullet, Impact, Shot};
    use noolith_data::game_materials::GameMaterialLibrary;
    use noolith_data::text::format_g;
    use std::fmt::Write;
    let g = |v: f32| format_g(f64::from(v), 6);
    let mut out = String::new();
    seed_game_random(7);
    let ini = Ini::load_file(system);
    let mut library = GameMaterialLibrary::default();
    library.load(&std::fs::read(gamemtl).unwrap()).unwrap();
    writeln!(
        out,
        "materials {} pairs {}",
        library.materials().len(),
        library.pairs().len()
    )
    .unwrap();
    let index = |name: &str| library.index_of(name).map_or(-1, |i| i as i32);
    for name in [
        "materials\\earth",
        "creatures\\human",
        "OBJECTS\\BULLET",
        "no such",
    ] {
        let i = index(name);
        write!(out, "{name}: {i}").unwrap();
        if i >= 0 {
            let m = &library.materials()[i as usize];
            write!(
                out,
                " id {} name {} flags {:08x} shoot {} density {} flotation {}",
                m.id,
                m.name,
                m.flags,
                g(m.shoot_factor),
                g(m.density_factor),
                g(m.flotation)
            )
            .unwrap();
        }
        out.push('\n');
    }
    let (bullet_material, earth) = (index("objects\\bullet"), index("materials\\earth"));
    let pair = library.pair(bullet_material as usize, earth as usize);
    for kind in 0..5 {
        write!(out, "pair list {kind}:").unwrap();
        match pair {
            Some(p) => {
                let list = [
                    &p.step_sounds,
                    &p.breaking_sounds,
                    &p.collide_sounds,
                    &p.collide_particles,
                    &p.collide_marks,
                ][kind];
                if let Some(first) = list.first() {
                    write!(out, " first {first}").unwrap();
                }
                writeln!(out, " ({})", list.len()).unwrap();
            }
            None => writeln!(out, " (-1)").unwrap(),
        }
    }
    let p0 = &library.pairs()[0];
    writeln!(
        out,
        "pair 0: {} {}, id {} at {}",
        p0.mtl0,
        p0.mtl1,
        p0.mtl1,
        library.index_of_id(p0.mtl1).map_or(-1, |i| i as i32)
    )
    .unwrap();

    let shot = Shot {
        origin: [0.0, 1.0, 0.0],
        direction: [0.0, 0.0, 1.0],
        speed: 400.0,
        power: 0.5,
        impulse: 100.0,
        max_distance: 300.0,
        armor_piercing: 0.1,
        pierce: 1.0,
        air_resistance: 0.03,
        kind: HitType::FireWound,
        who: 0,
        weapon: 0xFFFF,
        tracer: false,
        ricochet: false,
        explosive: false,
        magnetic_beam: false,
        aim_bullet: false,
        wallmark_size: 0.0,
        tracer_color: 0,
        shot_number: 0,
    };
    let config = BallisticsConfig {
        gravity: 9.81,
        air_resistance_k: 1.0,
        min_bullet_speed: 3.0,
        collision_energy_min: 0.8,
        collision_energy_max: 2.0,
        hit_probability_max_dist: 50.0,
        tracer_width: 0.01,
        tracer_length_max: 225.0,
        tracer_length_min: 0.0,
        time_factor: 1.0,
        shadow_of_chernobyl: false,
    };
    let mut bullet = Bullet::new(&shot, &config);
    for f in 0..5 {
        let (flying, a, b) = bullet.advance(1.0 / 60.0);
        writeln!(
            out,
            "frame {f}: {} from {} {} {} to {} {} {}",
            flying as i32,
            g(a[0]),
            g(a[1]),
            g(a[2]),
            g(b[0]),
            g(b[1]),
            g(b[2])
        )
        .unwrap();
    }
    let impact = |what: &str, i: &Impact, out: &mut String| {
        writeln!(
            out,
            "{what}: power {} impulse {} stopped {} ricochet {} pierced {} passed {}",
            g(i.power),
            g(i.impulse),
            i.stopped as i32,
            i.ricochet as i32,
            i.pierced as i32,
            i.passed as i32
        )
        .unwrap()
    };
    let (point, normal) = ([0.0, 0.95, 10.0], [0.0, 0.0, -1.0]);
    let on_earth = bullet.hit_surface(&point, &normal, library.materials().get(earth as usize));
    impact("earth", &on_earth, &mut out);
    writeln!(
        out,
        "hits actor {}, done {}",
        bullet.hits_actor(0.5, 0.5, 1.0, 20.0) as i32,
        bullet.done() as i32
    )
    .unwrap();
    let mut second = Bullet::new(&shot, &config);
    let body = second.hit_surface(
        &point,
        &normal,
        library.materials().get(index("creatures\\human") as usize),
    );
    impact("body", &body, &mut out);
    let hit = second.make_hit(&body, "bip01_spine");
    writeln!(
        out,
        "hit kind {} power {} impulse {} ap {} bone {} who {} aim {} wound {}",
        hit.kind as i32,
        g(hit.power),
        g(hit.impulse),
        g(hit.armor_piercing),
        hit.bone,
        hit.who,
        hit.aim_bullet as i32,
        hit.add_wound as i32
    )
    .unwrap();

    let mut stalker = EntityCondition::default();
    stalker.load(&ini, "stalker");
    if let Some(bones) = ini.read_string("stalker", "bones_protection_sect") {
        let mut armor = BoneProtections::default();
        armor.formula = ArmorFormula::Npc;
        armor.load(&ini, bones);
        stalker.bone_armor = Some(std::rc::Rc::new(armor));
    }
    let body_material = if ini
        .read_string("stalker", "class")
        .is_some_and(|c| c == "AI_STL_S" || c == "AI_STL")
    {
        "creatures\\human"
    } else {
        "creatures\\medium"
    };
    writeln!(
        out,
        "stalker 1 body {body_material} health {} alive {}",
        g(stalker.health),
        stalker.alive() as i32
    )
    .unwrap();
    stalker.apply_hit(&hit, None, None);
    writeln!(
        out,
        "hit: killed {} health {} last hitter {}",
        (!stalker.alive()) as i32,
        g(stalker.health),
        stalker.last_hitter
    )
    .unwrap();
    let alive = stalker.alive();
    stalker.update(10.0);
    writeln!(
        out,
        "10 s on: killed {} health {}",
        (alive && !stalker.alive()) as i32,
        g(stalker.health)
    )
    .unwrap();
    stalker.health = 0.0;
    writeln!(
        out,
        "set dead: alive {}, hit then 0",
        stalker.alive() as i32
    )
    .unwrap();
    writeln!(out, "no section 0").unwrap();
    let (a, b, c) = (random_int(10), random_int(10), random_int(1));
    writeln!(out, "random {a} {b} {c}").unwrap();
    out
}

/// The materials, a bullet and a person's condition through the interface are
/// the data crate's, on the games of `NOOLITH_FFI_GAMES` that have a
/// gamemtl.xr.
#[test]
fn combat_through_the_interface_is_the_rusts() {
    let Ok(games) = std::env::var("NOOLITH_FFI_GAMES") else {
        eprintln!("skipped: NOOLITH_FFI_GAMES names no games");
        return;
    };
    let Some(program) = build("combat") else {
        return;
    };
    let mut compared = 0;
    for root in games.split(':').filter(|g| !g.is_empty()) {
        let mut folders: Vec<PathBuf> = std::fs::read_dir(root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        folders.push(PathBuf::from(root));
        for folder in folders {
            let gamemtl = folder.join("gamemtl.xr");
            let Some(system) = ["configs", "config"]
                .iter()
                .map(|c| folder.join(c).join("system.ltx"))
                .find(|p| p.exists())
            else {
                continue;
            };
            if !gamemtl.exists() {
                continue;
            }
            let (system, gamemtl) = (
                system.to_string_lossy().into_owned(),
                gamemtl.to_string_lossy().into_owned(),
            );
            let through =
                String::from_utf8_lossy(&run(&program, &[&system, &gamemtl])).into_owned();
            assert_eq!(
                through,
                combat_direct(&system, &gamemtl),
                "{}",
                folder.display()
            );
            compared += 1;
        }
    }
    eprintln!("{compared} games' combat the same through the interface");
}

/// Returns what tests/c/video.c prints of a video, done with the data crate
/// directly.
fn video_direct(file: &Path, alpha: Option<&Path>) -> String {
    use noolith_data::video::TheoraVideo;
    use std::fmt::Write;
    let surface = |video: &TheoraVideo| {
        let hash = video.bgra().iter().fold(14695981039346656037u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(1099511628211)
        });
        format!(" {} {hash:016x}\n", video.bgra().len())
    };
    let bytes = std::fs::read(file).unwrap_or_default();
    let mut out = String::new();
    let mut video = TheoraVideo::new();
    if let Err(error) = video.open(&bytes) {
        writeln!(out, "not a video: {error}").unwrap();
        video = TheoraVideo::new();
        match video.open(&bytes[..bytes.len() / 3]) {
            Ok(()) => out += "cut short opens\n",
            Err(error) => {
                writeln!(out, "cut short: {error}").unwrap();
                return out;
            }
        }
    }
    if let Some(alpha) = alpha {
        let opened = video.open_alpha(&std::fs::read(alpha).unwrap_or_default());
        writeln!(out, "alpha {}", opened as i32).unwrap();
        if !opened {
            out += "alpha: not an alpha video of the same size\n";
        }
    }
    let duration = video.duration_ms();
    writeln!(
        out,
        "{} x {} on {} x {}, {:.6} fps, {duration} ms",
        video.width(),
        video.height(),
        video.surface_width(),
        video.surface_height(),
        video.fps()
    )
    .unwrap();
    out += "first:";
    out += &surface(&video);
    for looped in [true, false] {
        for step in 0..12u32 {
            let t = step * (duration / 5 + 37);
            let changed = video.update(t, looped);
            write!(
                out,
                "{} {t}: {}",
                if looped { "looped" } else { "held" },
                changed as i32
            )
            .unwrap();
            out += &surface(&video);
        }
    }
    out + "done\n"
}

/// Videos through the interface are the data crate's: theora-rs's test videos
/// (each alone, each with itself as its alpha, and with one of another size), a
/// file that isn't one, and the games' .ogm files under `NOOLITH_FFI_GAMES`.
#[test]
fn videos_through_the_interface_are_the_rusts() {
    let Some(program) = build("video") else {
        return;
    };
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let data = here.join("../theora-rs/tests/data");
    let mut videos: Vec<PathBuf> = std::fs::read_dir(&data)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "ogv"))
        .collect();
    videos.sort();
    let moving = data.join("moving.ogv");
    let mut runs: Vec<(PathBuf, Option<PathBuf>)> =
        videos.iter().map(|v| (v.clone(), None)).collect();
    runs.extend(videos.iter().map(|v| (v.clone(), Some(v.clone()))));
    runs.push((moving.clone(), Some(data.join("p444.ogv"))));
    runs.push((data.join("make.sh"), None));
    if let Ok(games) = std::env::var("NOOLITH_FFI_GAMES") {
        for game in games.split(':').filter(|g| !g.is_empty()) {
            let mut stack = vec![PathBuf::from(game)];
            while let Some(dir) = stack.pop() {
                for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        stack.push(path);
                    } else if path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("ogm"))
                        && !path.to_string_lossy().contains("#alpha")
                    {
                        let alpha =
                            PathBuf::from(path.to_string_lossy().replace(".ogm", "#alpha.ogm"));
                        runs.push((path.clone(), alpha.exists().then_some(alpha)));
                    }
                }
            }
        }
    }
    for (video, alpha) in &runs {
        let mut args = vec![video.to_string_lossy().into_owned()];
        args.extend(alpha.iter().map(|a| a.to_string_lossy().into_owned()));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let through = String::from_utf8_lossy(&run(&program, &args)).into_owned();
        assert_eq!(through, video_direct(video, alpha.as_deref()), "{args:?}");
    }
    eprintln!("{} videos the same through the interface", runs.len());
}

/// Saved games through the interface: what tests/c/saved_game.c prints is
/// tests/c/saved_game.expected, and the file it writes is the data crate's.
#[test]
fn saved_games_through_the_interface() {
    use noolith_data::saved_game::SavedGame;
    let Some(program) = build("saved_game") else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("noolith-ffi-saves-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let printed = run(&program, &[&dir.to_string_lossy()]);
    let expected =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/c/saved_game.expected"))
            .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&printed),
        String::from_utf8_lossy(&expected)
    );
    assert_eq!(printed, expected);
    let save = SavedGame {
        version: 1,
        game: "cop_original".into(),
        level: "zaton".into(),
        position: [1234.5, -0.1, 1e-7],
        yaw: 359.99,
        pitch: -12.25,
        game_time: 63428985600000,
        time_of_day: 45296.75,
        weather: "w\u{e0}rm \"rain\"\\".into(),
        difficulty: 3,
        actor_health: 0.4321,
        real_time: "2026-11-17 10:11:12".into(),
        actor: "{\"money\": 5000, \"items\": [\"wpn_pm\"]}".into(),
        world: "{\"taken\": []}".into(),
    };
    assert_eq!(
        std::fs::read_to_string(dir.join("zaton_1.scop")).unwrap(),
        save.to_json()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Returns what tests/c/weather.c prints of a game's config folder, done with
/// the data crate directly.
fn weather_direct(config_dir: &str) -> String {
    use noolith_data::text::format_g;
    use noolith_data::weather::{
        WEATHER_DAY_LENGTH, WeatherConfigs, WeatherCycle, WeatherMix, WeatherVec3, parse_game_time,
        pick_dynamic_weather, weather_hour_changed,
    };
    use std::fmt::Write;
    let g = |v: f32| format_g(f64::from(v), 9);
    let v3 = |name: &str, v: WeatherVec3| format!(" {name} {} {} {}", g(v.x), g(v.y), g(v.z));
    let mix = |m: &WeatherMix| {
        let mut o = format!(" t {}", g(m.time));
        for (name, v) in [
            ("sun", m.sun_color),
            ("dir", m.sun_dir),
            ("hemi", m.hemi_color),
            ("amb", m.ambient_color),
            ("sky", m.sky_color),
            ("fog", m.fog_color),
        ] {
            o += &v3(name, v);
        }
        let c = m.clouds_color;
        write!(
            o,
            " fog {} {} {} {} far {} rain {} rot {} {} clouds {} {} {} {} az {} blend {}",
            g(m.fog_density),
            g(m.fog_distance),
            g(m.fog_near),
            g(m.fog_far),
            g(m.far_plane),
            g(m.rain_density),
            g(m.sky_rotation),
            g(m.clouds_rotation),
            g(c.x),
            g(c.y),
            g(c.z),
            g(c.w),
            g(m.sun_azimuth),
            g(m.blend)
        )
        .unwrap();
        writeln!(
            o,
            " sky {}|{} clouds {}|{} ambient {}",
            m.sky_texture[0], m.sky_texture[1], m.clouds_texture[0], m.clouds_texture[1], m.ambient
        )
        .unwrap();
        o
    };
    let configs = WeatherConfigs::new(config_dir);
    let graph = configs.dynamic_weather_graph();
    let names = configs.names();
    let mut out = format!("weathers {}:", names.len());
    for name in &names {
        write!(out, " {name}").unwrap();
    }
    let clock = configs.clock();
    writeln!(
        out,
        "\nclock 1: x{} from {}",
        g(clock.time_factor),
        g(clock.start_time)
    )
    .unwrap();
    write!(out, "dynamic {}:", (!graph.is_empty()) as i32).unwrap();
    for i in 0..=8 {
        write!(
            out,
            " {}",
            pick_dynamic_weather(&graph, i as f32 / 8.0).unwrap_or("")
        )
        .unwrap();
    }
    let h = |a: f32, b: f32| weather_hour_changed(a, b) as i32;
    writeln!(
        out,
        "\nhour changed {} {} {} {}",
        h(3599.0, 3600.0),
        h(3600.0, 7199.5),
        h(86399.0, 0.5),
        h(10.0, 10.0)
    )
    .unwrap();
    for time in [
        "9:00:00", "21:30", "0:0", "24:00", "1:2:3:4", "x:00", "12", "",
    ] {
        let parsed = parse_game_time(time);
        writeln!(
            out,
            "time \"{time}\": {} {}",
            parsed.is_some() as i32,
            g(parsed.unwrap_or(-1.0))
        )
        .unwrap();
    }
    let mut cycle = WeatherCycle::default();
    out += "empty cycle: weather 0 evaluated 0\nno such weather 0\n";
    for (i, name) in names.iter().enumerate() {
        let keys = configs.load(name);
        writeln!(
            out,
            "{name}: set {}, {} hours, name {}",
            (!keys.is_empty()) as i32,
            keys.len(),
            if keys.is_empty() {
                cycle.name().to_string()
            } else {
                name.clone()
            }
        )
        .unwrap();
        if keys.is_empty() {
            continue;
        }
        cycle.set_weather(name, keys, true);
        let mut last = WeatherMix::default();
        for step in 0..9 {
            let t = step as f32 * 9700.0 + 1234.5;
            last = cycle.evaluate(t);
            write!(out, " at {}:", g(t)).unwrap();
            out += &mix(&last);
        }
        writeln!(out, " ambient {}:", last.ambient).unwrap();
        for channel in configs.ambient_channels(&last.ambient) {
            write!(
                out,
                "  channel {} sounds, {}..{} m, {} {} {} {}:",
                channel.sounds.len(),
                g(channel.min_distance),
                g(channel.max_distance),
                channel.period[0],
                channel.period[1],
                channel.period[2],
                channel.period[3]
            )
            .unwrap();
            for sound in &channel.sounds {
                write!(out, " {sound}").unwrap();
            }
            out.push('\n');
        }
        let next = &names[(i + 1) % names.len()];
        let keys = configs.load(next);
        writeln!(out, " turning to {next} {}", (!keys.is_empty()) as i32).unwrap();
        cycle.set_weather(next, keys, false);
        for step in 0..6 {
            let mut t = 80000.0 + step as f32 * 1500.0;
            if t >= WEATHER_DAY_LENGTH {
                t -= WEATHER_DAY_LENGTH;
            }
            write!(out, " at {}:", g(t)).unwrap();
            out += &mix(&cycle.evaluate(t));
        }
        cycle.invalidate();
        out += " invalidated, noon:";
        out += &mix(&cycle.evaluate(43200.0));
    }
    out + "done\n"
}

/// The weather through the interface is the data crate's, on a made-up game and
/// the games of `NOOLITH_FFI_GAMES`.
#[test]
fn the_weather_through_the_interface_is_the_rusts() {
    let Some(program) = build("weather") else {
        return;
    };
    let made_up = folder(&[
        ("configs/alife.ltx", b"[alife]\ntime_factor = 6\nstart_time = 05:30:00\n"),
        ("configs/environment/weathers/default_clear.ltx", b"[00:00:00]\nsky_color = 0.1, 0.1, 0.2\nfog_distance = 300\nambient = night\nsky_texture = sky\\night\n[12:00:00]\nsky_color = 0.8, 0.8, 1\nfog_distance = 900\nfog_density = 0.3\nambient = day\nsky_texture = sky\\day\nsun_color = 1, 0.9, 0.8\n"),
        ("configs/environment/weathers/default_rain.ltx", b"[06:00:00]\nrain_density = 0.7\nfog_distance = 150\nambient = day\n"),
        ("configs/environment/dynamic_weather_graphs.ltx", b"[dynamic_default]\nclear = 0.6\nrain = 0.4\nfog = 1\n"),
        ("configs/environment/ambients.ltx", b"[day]\nsound_channels = birds\n[night]\nsound_channels = birds, wind\n"),
        ("configs/environment/sound_channels.ltx", b"[birds]\nsounds = ambient\\bird1, ambient\\bird2\nsound_dist = 5, 40\nsound_period = 1000, 2000, 3000, 4000 ; seconds\n[wind]\nsounds = ambient\\wind\n"),
    ]);
    let mut dirs = vec![made_up.join("configs")];
    if let Ok(games) = std::env::var("NOOLITH_FFI_GAMES") {
        for root in games.split(':').filter(|g| !g.is_empty()) {
            let mut folders: Vec<PathBuf> = std::fs::read_dir(root)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .collect();
            folders.sort();
            for folder in folders {
                dirs.extend(
                    ["configs", "config"]
                        .iter()
                        .map(|c| folder.join(c))
                        .find(|p| p.join("system.ltx").exists()),
                );
            }
        }
    }
    for (i, dir) in dirs.iter().enumerate() {
        let dir = dir.to_string_lossy().into_owned();
        let through = String::from_utf8_lossy(&run(&program, &[&dir])).into_owned();
        let direct = weather_direct(&dir);
        assert_eq!(through, direct, "{dir}");
        if i == 0 {
            for wanted in [
                "weathers 2: default_clear default_rain\n",
                "clock 1: x6 from 19800\n",
                "dynamic 1: default_clear default_clear",
                " default_rain default_rain\n",
                "channel 2 sounds, 5..40 m, 1000000 2000000 3000000 4000000: ambient\\bird1 ambient\\bird2\n",
                "  channel 1 sounds",
                " turning to default_rain 1\n",
            ] {
                assert!(through.contains(wanted), "no \"{wanted}\" in:\n{through}");
            }
        }
    }
    eprintln!(
        "{} games' weather the same through the interface",
        dirs.len()
    );
}

/// Returns what tests/c/sound.c prints decoding sounds, done with the data
/// crate directly.
fn sounds_direct(files: &[PathBuf]) -> String {
    use noolith_data::sound::decode_ogg;
    use noolith_data::text::format_g;
    use std::fmt::Write;
    let g = |v: f32| format_g(f64::from(v), 9);
    let mut out = String::new();
    for file in files {
        match decode_ogg(&std::fs::read(file).unwrap_or_default()) {
            Err(error) => writeln!(out, "error: {error}").unwrap(),
            Ok(s) => {
                let hash = s
                    .samples
                    .iter()
                    .flat_map(|v| v.to_le_bytes())
                    .fold(14695981039346656037u64, |h, b| {
                        (h ^ u64::from(b)).wrapping_mul(1099511628211)
                    });
                let p = s.params;
                writeln!(out, "{} channels {} Hz {} samples ({}) {hash:016x}; from file {}, {}..{} m, volume {}, type {}, ai {}", s.channels, s.sample_rate, s.samples.len(), s.samples.len(), p.from_file as i32, g(p.min_dist), g(p.max_dist), g(p.base_volume), p.game_type, g(p.max_ai_dist)).unwrap();
            }
        }
    }
    out + "done\n"
}

/// Returns what tests/c/sound.c prints of reverb presets and a level's
/// geometry, done directly.
fn environments_direct(library_file: &Path, geometry_file: Option<&Path>) -> String {
    use noolith_data::mesh::to_unreal;
    use noolith_data::sound_environment::{
        SoundEnvironmentGeometry, SoundEnvironmentLibrary, to_reverb,
    };
    use noolith_data::text::format_g;
    use std::fmt::Write;
    let g = |v: f32| format_g(f64::from(v), 9);
    let mut library = SoundEnvironmentLibrary::default();
    if let Err(error) = library.load(&std::fs::read(library_file).unwrap_or_default()) {
        return format!("error: {error}\ndone\n");
    }
    let mut out = format!("presets {}\n", library.environments().len());
    for i in 0..=library.environments().len() {
        let Some(e) = library.environments().get(i) else {
            writeln!(out, "{i}: none").unwrap();
            continue;
        };
        let found = library.index_of(&e.name).map_or(-1, |i| i as i32);
        writeln!(
            out,
            "{i}: {} ({found}) {} {} {} {} {} {} {} {} {} {} {} {}",
            e.name,
            g(e.room),
            g(e.room_hf),
            g(e.room_rolloff_factor),
            g(e.decay_time),
            g(e.decay_hf_ratio),
            g(e.reflections),
            g(e.reflections_delay),
            g(e.reverb),
            g(e.reverb_delay),
            g(e.environment_size),
            g(e.environment_diffusion),
            g(e.air_absorption_hf)
        )
        .unwrap();
        let r = to_reverb(e);
        writeln!(
            out,
            "   reverb {} {} {} {} {} {} {} {} {} {} {} {} {}",
            r.silent as i32,
            g(r.density),
            g(r.diffusion),
            g(r.gain),
            g(r.gain_hf),
            g(r.decay_time),
            g(r.decay_hf_ratio),
            g(r.reflections_gain),
            g(r.reflections_delay),
            g(r.late_gain),
            g(r.late_delay),
            g(r.air_absorption_gain_hf),
            g(r.room_rolloff_factor)
        )
        .unwrap();
    }
    writeln!(
        out,
        "no such preset {}",
        library.index_of("no such preset").map_or(-1, |i| i as i32)
    )
    .unwrap();
    if let Some(geometry_file) = geometry_file {
        let mut geometry = SoundEnvironmentGeometry::default();
        match geometry.load(&std::fs::read(geometry_file).unwrap_or_default(), &library) {
            Err(error) => writeln!(out, "error: {error}").unwrap(),
            Ok(()) => {
                write!(out, "triangles {}:", geometry.triangle_count()).unwrap();
                for x in (-1..=22).step_by(3) {
                    for z in (-1..=22).step_by(3) {
                        for y in (0..=8).step_by(2) {
                            let at = to_unreal(x as f32 + 0.25, y as f32 + 0.5, z as f32 + 0.75);
                            write!(
                                out,
                                " {}",
                                geometry.query([at.x, at.y, at.z]).map_or(-1, |i| i as i32)
                            )
                            .unwrap();
                        }
                    }
                }
                out.push('\n');
            }
        }
    }
    out + "done\n"
}

/// Sounds through the interface are the data crate's: tests/data/tone.ogg
/// (ffmpeg's sine, 0.4 s, stereo, libvorbis q0, with no X-Ray comment), a file
/// that isn't a sound, and one sound in a hundred of the games under
/// `NOOLITH_FFI_GAMES`.
#[test]
fn sounds_through_the_interface_are_the_rusts() {
    let Some(program) = build("sound") else {
        return;
    };
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![
        here.join("tests/data/tone.ogg"),
        here.join("tests/c/sound.c"),
    ];
    if let Ok(games) = std::env::var("NOOLITH_FFI_GAMES") {
        let mut found = Vec::new();
        for game in games.split(':').filter(|g| !g.is_empty()) {
            let mut stack = vec![PathBuf::from(game)];
            while let Some(dir) = stack.pop() {
                for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        stack.push(path);
                    } else if path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("ogg"))
                    {
                        found.push(path);
                    }
                }
            }
        }
        found.sort();
        files.extend(found.into_iter().step_by(100));
    }
    for batch in files.chunks(50) {
        let mut args = vec!["decode".to_string()];
        args.extend(batch.iter().map(|f| f.to_string_lossy().into_owned()));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let through = String::from_utf8_lossy(&run(&program, &args)).into_owned();
        assert_eq!(through, sounds_direct(batch));
    }
    eprintln!("{} sounds the same through the interface", files.len());
}

/// Reverb presets and a level's sound environment geometry through the
/// interface are the data crate's: made-up ones, and senvironment.xr of the
/// games under `NOOLITH_FFI_GAMES`.
#[test]
fn sound_environments_through_the_interface_are_the_rusts() {
    let Some(program) = build("sound") else {
        return;
    };
    fn chunk(id: u32, data: &[u8]) -> Vec<u8> {
        let mut out = id.to_le_bytes().to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }
    fn preset(version: u32, name: &str, room: f32, size: f32) -> Vec<u8> {
        let mut out = version.to_le_bytes().to_vec();
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        for value in [
            room, -500.0, 0.0, 2.0, 0.5, -1000.0, 0.02, 100.0, 0.03, size, 0.9, -5.0,
        ] {
            out.extend_from_slice(&f32::to_le_bytes(value));
        }
        out
    }
    let library = [
        chunk(0, &preset(4, "identity", -10000.0, 7.5)),
        chunk(1, &preset(2, "too_old", 0.0, 1.0)),
        chunk(2, &preset(4, "Cave", -1000.0, 2.0)),
        chunk(3, &preset(4, "field", -3000.0, 50.0)),
    ]
    .concat();
    // A floor 2 m up and 20 m square, with a cave above and a field below, and a
    // higher triangle over one corner facing down, as in the data crate's own test.
    let vertices: [[f32; 3]; 7] = [
        [0.0, 2.0, 0.0],
        [20.0, 2.0, 0.0],
        [20.0, 2.0, 20.0],
        [0.0, 2.0, 20.0],
        [0.0, 6.0, 0.0],
        [5.0, 6.0, 0.0],
        [0.0, 6.0, 5.0],
    ];
    let triangles: [[u32; 4]; 4] = [
        [0, 2, 1, 1 << 16],
        [0, 3, 2, 1 << 16],
        [4, 5, 6, 1 << 16],
        [0, 1, 99, 0],
    ];
    let mut geometry = Vec::new();
    for value in [4u32, vertices.len() as u32, triangles.len() as u32] {
        geometry.extend_from_slice(&value.to_le_bytes());
    }
    geometry.extend_from_slice(&[0u8; 24]);
    for value in vertices.iter().flatten() {
        geometry.extend_from_slice(&value.to_le_bytes());
    }
    for index in triangles.iter().flatten() {
        geometry.extend_from_slice(&index.to_le_bytes());
    }
    let snd_env = [chunk(0, b"cave\0field\0unknown\0"), chunk(1, &geometry)].concat();
    let dir = folder(&[
        ("senvironment.xr", &library),
        ("level.snd_env", &snd_env),
        ("names_only.snd_env", &chunk(0, b"cave\0")),
        ("broken.xr", &chunk(0, &preset(4, "cut", 0.0, 1.0)[..20])),
    ]);
    let mut runs: Vec<(PathBuf, Option<PathBuf>)> = vec![
        (dir.join("senvironment.xr"), Some(dir.join("level.snd_env"))),
        (
            dir.join("senvironment.xr"),
            Some(dir.join("names_only.snd_env")),
        ),
        (dir.join("broken.xr"), None),
    ];
    if let Ok(games) = std::env::var("NOOLITH_FFI_GAMES") {
        for root in games.split(':').filter(|g| !g.is_empty()) {
            let mut folders: Vec<PathBuf> = std::fs::read_dir(root)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .collect();
            folders.sort();
            runs.extend(
                folders
                    .iter()
                    .map(|f| f.join("senvironment.xr"))
                    .filter(|f| f.exists())
                    .map(|f| (f, Some(dir.join("level.snd_env")))),
            );
        }
    }
    for (i, (library, geometry)) in runs.iter().enumerate() {
        let mut args = vec![
            "environments".to_string(),
            library.to_string_lossy().into_owned(),
        ];
        args.extend(geometry.iter().map(|g| g.to_string_lossy().into_owned()));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let through = String::from_utf8_lossy(&run(&program, &args)).into_owned();
        assert_eq!(
            through,
            environments_direct(library, geometry.as_deref()),
            "{args:?}"
        );
        if i == 0 {
            for wanted in [
                "presets 3\n",
                "1: Cave (1) ",
                "3: none\n",
                "no such preset -1\n",
                "triangles 3: ",
            ] {
                assert!(through.contains(wanted), "no \"{wanted}\" in:\n{through}");
            }
            // The cave above the floor, the field never (nothing is below the floor), and
            // the high triangle's back over its corner.
            let line = through
                .lines()
                .find(|l| l.starts_with("triangles"))
                .unwrap();
            assert!(
                line.contains(" 1") && line.contains(" 2") && line.contains(" -1"),
                "{line}"
            );
        }
    }
    eprintln!(
        "{} sound environments the same through the interface",
        runs.len()
    );
}

/// Returns what tests/c/details.c prints of a level.details, done with the data
/// crate directly.
fn details_direct(file: &Path) -> String {
    use noolith_data::details::DetailData;
    use noolith_data::text::format_g;
    use std::fmt::Write;
    let g = |v: f32| format_g(f64::from(v), 9);
    let fnv = |bytes: &[u8]| {
        bytes.iter().fold(14695981039346656037u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(1099511628211)
        })
    };
    let mut d = DetailData::default();
    if let Err(error) = d.load(&std::fs::read(file).unwrap_or_default()) {
        return format!("error: {error}\ndone\n");
    }
    let count = d.objects().len();
    let mut out = format!("objects {count}\n");
    for i in 0..=count {
        let Some(o) = d.objects().get(i) else {
            writeln!(out, "{i}: none").unwrap();
            continue;
        };
        writeln!(
            out,
            "{i}: {} {} flags {} scale {}..{}, {} vertices {} indices",
            o.shader,
            o.texture,
            o.flags,
            g(o.min_scale),
            g(o.max_scale),
            o.vertices.len(),
            o.indices.len()
        )
        .unwrap();
        let nmesh = d.object_nmesh(i, "levels/test/build_details");
        writeln!(out, "   nmesh {} {:016x}", nmesh.len(), fnv(&nmesh)).unwrap();
    }
    out += "no such nmesh 0\n";
    let dither: Vec<i32> = d.dither_matrix().iter().flatten().copied().collect();
    let sum: i64 = dither
        .iter()
        .enumerate()
        .map(|(i, &v)| i64::from(v) * (i as i64 + 1))
        .sum();
    writeln!(
        out,
        "dither {} {} {} {sum}",
        dither[0], dither[1], dither[16]
    )
    .unwrap();
    let Some((min_x, min_y, max_x, max_y)) = d.slot_range() else {
        return out + "no slots\ndone\n";
    };
    writeln!(out, "slots {min_x}..{max_x} x {min_y}..{max_y}").unwrap();
    for sy in min_y - 1..=max_y + 1 {
        for sx in min_x - 1..=max_x + 1 {
            let slot = d.get_slot(sx, sy);
            let (bottom, top) = d.slot_height(sx, sy);
            write!(
                out,
                "slot {sx} {sy}: {} empty {} height {}..{}",
                slot.is_some() as i32,
                d.slot_empty(sx, sy) as i32,
                g(bottom),
                g(top)
            )
            .unwrap();
            if let Some(s) = slot {
                write!(
                    out,
                    " xr {} {} y {} {} ids {} {} {} {} light {} {} alpha",
                    s.xr_x,
                    s.xr_z,
                    g(s.y_base),
                    g(s.y_height),
                    s.id[0],
                    s.id[1],
                    s.id[2],
                    s.id[3],
                    g(s.sun),
                    g(s.hemi)
                )
                .unwrap();
                for a in s.alpha.iter().flatten() {
                    write!(out, " {}", g(*a)).unwrap();
                }
            }
            out.push('\n');
            for (density, height_scale) in [(0.3f32, 1.0f32), (1.0, 1.5)] {
                let mut calls = 0;
                let mut ground = |x: f32, _y: f32, top: f32, bottom: f32| {
                    calls += 1;
                    if (x / 100.0) as i32 % 7 == 0 {
                        None
                    } else {
                        Some(bottom + (top - bottom) * 0.25 + x * 0.001)
                    }
                };
                let mut instances = Vec::new();
                d.generate_slot(sx, sy, density, height_scale, &mut ground, &mut instances);
                for i in &instances {
                    writeln!(
                        out,
                        "  {} at {} {} {} yaw {} scale {} light {} {}",
                        i.object,
                        g(i.position[0]),
                        g(i.position[1]),
                        g(i.position[2]),
                        g(i.yaw),
                        g(i.scale),
                        g(i.sun),
                        g(i.hemi)
                    )
                    .unwrap();
                }
                writeln!(
                    out,
                    " density {}: {} placed, {calls} asked",
                    g(density),
                    instances.len()
                )
                .unwrap();
            }
        }
    }
    out + "done\n"
}

/// A level's details through the interface are the data crate's. The made-up
/// level.details has three objects (and a slot naming a fourth) and a 3 x 2
/// grid offset from the origin, with empty, full and partly dense slots. Files
/// that aren't one are tried too.
#[test]
fn details_through_the_interface_are_the_rusts() {
    let Some(program) = build("details") else {
        return;
    };
    fn chunk(id: u32, data: &[u8]) -> Vec<u8> {
        let mut out = id.to_le_bytes().to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }
    fn object(shader: &str, texture: &str, flags: u32, scale: (f32, f32)) -> Vec<u8> {
        let mut o = Vec::new();
        for text in [shader, texture] {
            o.extend_from_slice(text.as_bytes());
            o.push(0);
        }
        o.extend_from_slice(&flags.to_le_bytes());
        o.extend_from_slice(&scale.0.to_le_bytes());
        o.extend_from_slice(&scale.1.to_le_bytes());
        let vertices: [[f32; 5]; 4] = [
            [-0.3, 0.0, 0.0, 0.0, 1.0],
            [0.3, 0.0, 0.0, 1.0, 1.0],
            [0.3, 0.6, 0.1, 1.0, 0.0],
            [-0.3, 0.6, 0.1, 0.0, 0.0],
        ];
        let indices: [u16; 6] = [0, 1, 2, 0, 2, 9];
        o.extend_from_slice(&(vertices.len() as u32).to_le_bytes());
        o.extend_from_slice(&(indices.len() as u32).to_le_bytes());
        for v in vertices.iter().flatten() {
            o.extend_from_slice(&v.to_le_bytes());
        }
        for i in indices {
            o.extend_from_slice(&i.to_le_bytes());
        }
        o
    }
    // lo: y_base (12 bits, 0.2 m from -200), y_height (8 bits, 0.1 m), and ids 0
    // and 1 (6 bits each). hi: ids 2 and 3, sun and hemi (4 bits each). Then four
    // 16-bit density palettes.
    fn slot(
        y_base: u32,
        y_height: u32,
        ids: [u32; 4],
        light: (u32, u32),
        palette: [u16; 4],
    ) -> Vec<u8> {
        let lo = y_base | (y_height << 12) | (ids[0] << 20) | (ids[1] << 26);
        let hi = ids[2] | (ids[3] << 6) | (light.0 << 12) | (light.1 << 16);
        let mut s = lo.to_le_bytes().to_vec();
        s.extend_from_slice(&hi.to_le_bytes());
        for p in palette {
            s.extend_from_slice(&p.to_le_bytes());
        }
        s
    }
    let mut header = Vec::new();
    // The version, the objects, the offset in x and z and the size in x and z.
    for value in [3u32, 3, 1, 2, 3, 2] {
        header.extend_from_slice(&value.to_le_bytes());
    }
    let objects = [
        chunk(0, &object("details\\blend", "build_details", 0, (0.5, 1.5))),
        chunk(
            1,
            &object("details\\set", "detail\\detail_grass", 1, (1.0, 1.0)),
        ),
        chunk(2, &object("details\\blend", "unused", 0, (1.0, 2.0))),
    ]
    .concat();
    let slots = [
        slot(1010, 20, [0, 1, 63, 63], (15, 8), [0xFFFF, 0x1234, 0, 0]),
        slot(1000, 5, [63, 63, 63, 63], (0, 0), [0, 0, 0, 0]),
        slot(
            1020,
            30,
            [1, 0, 2, 63],
            (7, 15),
            [0x0F0F, 0xFFFF, 0x8888, 0xFFFF],
        ),
        slot(1005, 0, [0, 63, 63, 63], (3, 3), [0x00F0, 0, 0, 0]),
        slot(990, 255, [5, 1, 63, 63], (15, 15), [0xFFFF, 0xF000, 0, 0]),
        slot(
            1000,
            10,
            [0, 0, 0, 0],
            (1, 2),
            [0x0001, 0x0010, 0x0100, 0x1000],
        ),
    ]
    .concat();
    let file = [chunk(0, &header), chunk(1, &objects), chunk(2, &slots)].concat();
    let mut version_2 = file.clone();
    version_2[8] = 2;
    let dir = folder(&[
        ("level.details", &file),
        ("cut.details", &file[..file.len() - 9]),
        ("version_2.details", &version_2),
        (
            "no_slots.details",
            &[chunk(0, &header), chunk(1, &objects)].concat(),
        ),
    ]);
    for name in [
        "level.details",
        "cut.details",
        "version_2.details",
        "no_slots.details",
        "missing.details",
    ] {
        let path = dir.join(name);
        let through =
            String::from_utf8_lossy(&run(&program, &[&path.to_string_lossy()])).into_owned();
        assert_eq!(through, details_direct(&path), "{name}");
        if name == "level.details" {
            for wanted in [
                "objects 3\n",
                "3: none\n",
                "slots -2..-1 x -1..1\n",
                " placed, ",
            ] {
                assert!(through.contains(wanted), "no \"{wanted}\" in:\n{through}");
            }
            assert!(
                through.lines().filter(|l| l.starts_with("  ")).count() > 50,
                "{through}"
            );
        }
    }
}

/// Returns what tests/c/lanims.c prints: noolith-parity's lanims dump, and the
/// checks after it.
fn lanims_direct(file: &Path) -> String {
    use noolith_data::light_animations::LightAnimationLibrary;
    use std::fmt::Write;
    let bits = |v: f32| format!("{:08x}", v.to_bits());
    let mut library = LightAnimationLibrary::default();
    if !library.load(&std::fs::read(file).unwrap_or_default()) {
        return "not light animations\n".to_string();
    }
    let mut out = format!("items {}\n", library.items().len());
    for item in library.items() {
        writeln!(
            out,
            "{} {} {} {}",
            item.name,
            bits(item.fps),
            item.frame_count,
            item.keys.len()
        )
        .unwrap();
        for (frame, color) in &item.keys {
            writeln!(out, " {frame} {color:08x}").unwrap();
        }
        out += " at";
        for step in -2..40 {
            write!(out, " {:08x}", item.calculate(step as f32 * 0.37)).unwrap();
        }
        let rgba = item.color(1.5);
        writeln!(
            out,
            "\n color {} {} {} {}",
            bits(rgba[0]),
            bits(rgba[1]),
            bits(rgba[2]),
            bits(rgba[3])
        )
        .unwrap();
    }
    // Every name is found again, at its own index or at an earlier one with the
    // same name.
    out + "none -1, out of range ffffffff 0 1\n"
}

/// Light animations through the interface are the data crate's: a made-up
/// lanims.xr (an old one, whose colours are kept blue first, and a new one), a
/// file that isn't one, and the games' under `NOOLITH_FFI_GAMES`.
#[test]
fn light_animations_through_the_interface_are_the_rusts() {
    let Some(program) = build("lanims") else {
        return;
    };
    fn chunk(id: u32, data: &[u8]) -> Vec<u8> {
        let mut out = id.to_le_bytes().to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }
    fn item(name: &str, fps: f32, frames: u32, keys: &[(u32, u32)]) -> Vec<u8> {
        let mut common = name.as_bytes().to_vec();
        common.push(0);
        common.extend_from_slice(&fps.to_le_bytes());
        common.extend_from_slice(&frames.to_le_bytes());
        let mut k = (keys.len() as u32).to_le_bytes().to_vec();
        for (frame, color) in keys {
            k.extend_from_slice(&frame.to_le_bytes());
            k.extend_from_slice(&color.to_le_bytes());
        }
        [chunk(1, &common), chunk(2, &k)].concat()
    }
    let items = [
        chunk(
            0,
            &item(
                "Flicker",
                10.0,
                20,
                &[(0, 0xFF102030), (5, 0x80FFFFFF), (19, 0x00000000)],
            ),
        ),
        chunk(1, &item("steady", 0.0, 0, &[])),
        chunk(2, &item("one", 30.0, 60, &[(30, 0xFFAA5500)])),
        chunk(3, &item("flicker", 5.0, 3, &[(1, 0x12345678)])),
    ]
    .concat();
    let new = [chunk(0, &1u16.to_le_bytes()), chunk(1, &items)].concat();
    let old = [chunk(0, &0u16.to_le_bytes()), chunk(1, &items)].concat();
    let dir = folder(&[
        ("new.xr", &new),
        ("old.xr", &old),
        ("none.xr", &chunk(0, &1u16.to_le_bytes())),
    ]);
    let mut files = vec![dir.join("new.xr"), dir.join("old.xr"), dir.join("none.xr")];
    if let Ok(games) = std::env::var("NOOLITH_FFI_GAMES") {
        for root in games.split(':').filter(|g| !g.is_empty()) {
            let mut folders: Vec<PathBuf> = std::fs::read_dir(root)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .collect();
            folders.sort();
            files.extend(
                folders
                    .iter()
                    .map(|f| f.join("lanims.xr"))
                    .filter(|f| f.exists()),
            );
        }
    }
    for file in &files {
        let through =
            String::from_utf8_lossy(&run(&program, &[&file.to_string_lossy()])).into_owned();
        assert_eq!(through, lanims_direct(file), "{}", file.display());
    }
    eprintln!(
        "{} light animation files the same through the interface",
        files.len()
    );
}

/// .ntex textures through the interface decode as the data crate decodes them:
/// each pixel format at an odd size with made-up data (so the block formats
/// decode whatever their bits say), each role, and files that don't decode.
#[test]
fn textures_through_the_interface_are_the_rusts() {
    use noolith_data::texture::{NtexMip, PixelFormat, TextureImage, TextureRole, write_ntex};
    use noolith_data::texture_enhance::decode_ntex;
    let Some(program) = build("texture") else {
        return;
    };
    let mut state = 0x9E37_79B9u32;
    let mut noise = |n: usize| -> Vec<u8> {
        (0..n)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
            .collect()
    };
    let roles = [
        TextureRole::Diffuse,
        TextureRole::Bump,
        TextureRole::BumpError,
        TextureRole::Lightmap,
        TextureRole::Mask,
        TextureRole::Detail,
        TextureRole::Sky,
        TextureRole::Ui,
        TextureRole::Normal,
    ];
    let formats = [
        (PixelFormat::Bc1, 8),
        (PixelFormat::Bc2, 16),
        (PixelFormat::Bc3, 16),
        (PixelFormat::Bc4, 8),
        (PixelFormat::Bc5, 16),
        (PixelFormat::Bc7, 16),
        (PixelFormat::Bgra8, 4),
        (PixelFormat::Rgba8, 4),
        (PixelFormat::G8, 1),
        (PixelFormat::Rgba16F, 8),
    ];
    let (width, height) = (13u32, 6u32);
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for (i, (format, unit)) in formats.iter().enumerate() {
        let blocks = matches!(
            format,
            PixelFormat::Bc1
                | PixelFormat::Bc2
                | PixelFormat::Bc3
                | PixelFormat::Bc4
                | PixelFormat::Bc5
                | PixelFormat::Bc7
        );
        let size = if blocks {
            width.div_ceil(4) * height.div_ceil(4) * unit
        } else {
            width * height * unit
        } as usize;
        let mut data = noise(size);
        if *format == PixelFormat::Rgba16F {
            // Halves that are numbers: 0..1 and a few beyond.
            for half in data.as_chunks_mut::<2>().0 {
                half[1] &= 0x3F;
            }
        }
        let image = TextureImage {
            format: *format,
            width,
            height,
            mips: vec![NtexMip {
                width,
                height,
                depth: 1,
                reserved: 0,
                data_size: size as u64,
            }],
            data,
            has_alpha: i % 2 == 0,
            ..TextureImage::default()
        };
        files.push((
            format!("{format:?}.ntex"),
            write_ntex(&image, roles[i % roles.len()]),
        ));
    }
    let good = files[6].1.clone();
    let with = |at: usize, value: u32| {
        let mut bad = good.clone();
        bad[at..at + 4].copy_from_slice(&value.to_le_bytes());
        bad
    };
    files.push(("short.ntex".into(), good[..63].to_vec()));
    files.push(("magic.ntex".into(), with(0, 1)));
    files.push(("cube.ntex".into(), with(12, 1)));
    files.push(("no_mips.ntex".into(), with(32, 0)));
    files.push(("truncated.ntex".into(), good[..good.len() - 1].to_vec()));
    files.push(("role.ntex".into(), with(40, 99)));
    let dir = folder(
        &files
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect::<Vec<_>>(),
    );
    let paths: Vec<String> = files
        .iter()
        .map(|(name, _)| dir.join(name).to_string_lossy().into_owned())
        .collect();
    let args: Vec<&str> = paths.iter().map(String::as_str).collect();
    let through = String::from_utf8_lossy(&run(&program, &args)).into_owned();
    let mut direct = String::new();
    for (_, bytes) in &files {
        match decode_ntex(bytes) {
            Err(error) => direct += &format!("error: {error}\n"),
            Ok(t) => {
                let hash = t.bgra.iter().fold(14695981039346656037u64, |h, &b| {
                    (h ^ u64::from(b)).wrapping_mul(1099511628211)
                });
                direct += &format!(
                    "{} x {} role {} srgb {} alpha {}, {} bytes {hash:016x}\n",
                    t.width,
                    t.height,
                    t.role as i32,
                    t.srgb as i32,
                    t.has_alpha as i32,
                    t.bgra.len()
                );
            }
        }
    }
    direct += "done\n";
    assert_eq!(through, direct);
    // All but the half floats, which aren't decoded to 8 bits.
    assert_eq!(
        through.matches("13 x 6 role").count(),
        formats.len() - 1,
        "{through}"
    );
}

/// Returns what tests/c/spawn.c prints, done with the data crate directly.
fn spawn_direct(mode: &str, file: Option<&Path>) -> String {
    use noolith_data::level_spawn::{
        read_level_spawn, read_static_particles, xray_angles_to_unreal, xray_matrix_to_unreal,
    };
    use noolith_data::text::format_g;
    use std::fmt::Write;
    let floats = |name: &str, v: &[f32]| {
        let mut o = format!(" {name}");
        for x in v {
            write!(o, " {}", format_g(f64::from(*x), 9)).unwrap();
        }
        o
    };
    let mut out = String::new();
    if mode == "angles" {
        let angles: [[f32; 3]; 5] = [
            [0.0, 0.0, 0.0],
            [0.5, 1.25, -0.75],
            [-1.5, 3.0, 0.1],
            [std::f32::consts::PI, -2.0, 6.0],
            [0.0001, -0.0002, 0.0003],
        ];
        let positions: [[f32; 3]; 2] = [[0.0, 0.0, 0.0], [12.5, -3.25, 100.0]];
        for a in &angles {
            for p in &positions {
                out += &floats("angles", &xray_angles_to_unreal(a, p));
                out.push('\n');
            }
        }
        let matrix: [f32; 16] = std::array::from_fn(|i| (i * 7 % 11) as f32 * 0.25 - 1.0);
        out += &floats("matrix", &xray_matrix_to_unreal(&matrix));
        return out + "\ndone\n";
    }
    let bytes = std::fs::read(file.unwrap()).unwrap_or_default();
    if mode == "spawn" {
        let objects = read_level_spawn(&bytes);
        writeln!(out, "objects {}", objects.len()).unwrap();
        for (i, o) in objects.iter().enumerate() {
            let hash = o.state.iter().fold(14695981039346656037u64, |h, &b| {
                (h ^ u64::from(b)).wrapping_mul(1099511628211)
            });
            write!(
                out,
                "{i}: {} {} v{} id {} parent {}",
                o.section, o.name, o.version, o.id, o.parent
            )
            .unwrap();
            out += &floats("at", &o.position);
            out += &floats("angles", &o.angles);
            out += &floats("transform", &o.transform);
            write!(
                out,
                " state {} {hash:016x} strings {}:",
                o.state.len(),
                o.strings.len()
            )
            .unwrap();
            for text in &o.strings {
                write!(out, " [{text}]").unwrap();
            }
            out.push('\n');
        }
        writeln!(out, "{}: none", objects.len()).unwrap();
    } else {
        let particles = read_static_particles(&bytes);
        writeln!(out, "particles {}", particles.len()).unwrap();
        for (i, p) in particles.iter().enumerate() {
            write!(out, "{i}: {}", p.effect).unwrap();
            out += &floats("transform", &p.transform);
            out.push('\n');
        }
        writeln!(out, "{}: none", particles.len()).unwrap();
    }
    out + "done\n"
}

/// A level's spawn and static particles through the interface are the data
/// crate's: X-Ray's angles as transforms, files that aren't either, and the
/// levels under `NOOLITH_FFI_GAMES`.
#[test]
fn the_level_spawn_through_the_interface_is_the_rusts() {
    let Some(program) = build("spawn") else {
        return;
    };
    let latin1 = |bytes: Vec<u8>| bytes.iter().map(|&b| b as char).collect::<String>();
    assert_eq!(
        latin1(run(&program, &["angles"])),
        spawn_direct("angles", None)
    );
    let dir = folder(&[(
        "garbage",
        b"\x01\x00\x00\x00\x40\x00\x00\x00not a level at all",
    )]);
    let mut runs = vec![
        ("spawn", dir.join("garbage")),
        ("particles", dir.join("garbage")),
        ("spawn", dir.join("missing")),
    ];
    if let Ok(games) = std::env::var("NOOLITH_FFI_GAMES") {
        let mut files = Vec::new();
        for game in games.split(':').filter(|g| !g.is_empty()) {
            let mut stack = vec![PathBuf::from(game)];
            while let Some(dir) = stack.pop() {
                for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        stack.push(path);
                    } else if path.file_name().is_some_and(|n| n == "level.spawn") {
                        files.push(("spawn", path));
                    } else if path.file_name().is_some_and(|n| n == "level.ps_static") {
                        files.push(("particles", path));
                    }
                }
            }
        }
        files.sort();
        runs.extend(files);
    }
    let mut objects = 0;
    for (mode, file) in &runs {
        let through = latin1(run(&program, &[mode, &file.to_string_lossy()]));
        assert_eq!(
            through,
            spawn_direct(mode, Some(file)),
            "{}",
            file.display()
        );
        objects += through.lines().count();
    }
    eprintln!(
        "{} files, {objects} lines the same through the interface",
        runs.len()
    );
}

/// Returns what tests/c/game_graph.c prints, done with the data crate directly.
fn game_graph_direct(file: &Path) -> String {
    use noolith_data::ai_graph::GameGraph;
    use noolith_data::text::format_g;
    use std::fmt::Write;
    let g = |v: f32| format_g(f64::from(v), 9);
    let graph = match GameGraph::read(&std::fs::read(file).unwrap_or_default()) {
        Ok(graph) => graph,
        Err(error) => return format!("error: {error}\ndone\n"),
    };
    let mut out = format!(
        "version {} vertices {}\n",
        graph.version(),
        graph.vertex_count()
    );
    for level in graph.levels().values() {
        writeln!(
            out,
            "level {} {} {} at {} {} {}",
            level.id,
            level.name,
            level.section,
            g(level.offset[0]),
            g(level.offset[1]),
            g(level.offset[2])
        )
        .unwrap();
    }
    for (i, v) in graph.vertices().iter().enumerate() {
        let (l, p) = (v.level_point, v.game_point);
        writeln!(
            out,
            "{i}: {} {} {} / {} {} {} level {} vertex {} types {} {} {} {} edges {} deaths {}",
            g(l[0]),
            g(l[1]),
            g(l[2]),
            g(p[0]),
            g(p[1]),
            g(p[2]),
            v.level_id,
            v.level_vertex_id,
            v.vertex_types[0],
            v.vertex_types[1],
            v.vertex_types[2],
            v.vertex_types[3],
            v.edge_count,
            v.death_point_count
        )
        .unwrap();
    }
    writeln!(out, "{}: none", graph.vertices().len()).unwrap();
    out + "done\n"
}

/// The game graph through the interface is the data crate's, on files that
/// aren't one and the games' game.graph under `NOOLITH_FFI_GAMES`.
#[test]
fn the_game_graph_through_the_interface_is_the_rusts() {
    let Some(program) = build("game_graph") else {
        return;
    };
    let dir = folder(&[
        (
            "garbage.graph",
            b"\x08\x00\x00\x00\x02\x00\x00\x00not a graph",
        ),
        ("empty.graph", b""),
    ]);
    let mut files = vec![dir.join("garbage.graph"), dir.join("empty.graph")];
    if let Ok(games) = std::env::var("NOOLITH_FFI_GAMES") {
        for root in games.split(':').filter(|g| !g.is_empty()) {
            let mut folders: Vec<PathBuf> = std::fs::read_dir(root)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .collect();
            folders.sort();
            files.extend(
                folders
                    .iter()
                    .map(|f| f.join("game.graph"))
                    .filter(|f| f.exists()),
            );
        }
    }
    let latin1 = |bytes: Vec<u8>| bytes.iter().map(|&b| b as char).collect::<String>();
    for file in &files {
        let through = latin1(run(&program, &[&file.to_string_lossy()]));
        assert_eq!(through, game_graph_direct(file), "{}", file.display());
    }
    eprintln!("{} game graphs the same through the interface", files.len());
}

/// The HUD's motion variants through the interface are the data crate's.
#[test]
fn the_huds_motion_variants() {
    use noolith_data::game::player_hud::PlayerHud;
    let Some(program) = build("hud") else { return };
    let motions = ["anm_idle", "anm_shots", ""];
    let through = String::from_utf8(run(&program, &motions)).unwrap();
    let direct: String = motions
        .iter()
        .map(|m| {
            format!(
                "{m}:{}\n",
                PlayerHud::motion_variants(m)
                    .iter()
                    .map(|v| format!(" {v}"))
                    .collect::<String>()
            )
        })
        .collect();
    assert_eq!(through, direct);
    assert!(
        through.starts_with("anm_idle: anm_idle anm_idle0 anm_idle1 "),
        "{through}"
    );
}

/// Each type of the header is one thing: no opaque handle has the name of a
/// struct. C lets a struct's typedef be declared again, so the compiler
/// wouldn't say.
#[test]
fn the_headers_types_have_names_of_their_own() {
    let header =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("include/noolith.h"))
            .unwrap();
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    for line in header.lines().map(str::trim) {
        let name = if let Some(rest) = line
            .strip_prefix("typedef struct ")
            .filter(|r| r.ends_with(';'))
        {
            rest.split(' ').next().map(str::to_string)
        } else {
            line.strip_prefix("} ")
                .filter(|r| r.ends_with(';'))
                .map(|rest| rest.trim_end_matches(';').to_string())
        };
        if let Some(name) = name {
            *seen.entry(name).or_default() += 1;
        }
    }
    let twice: Vec<_> = seen
        .iter()
        .filter(|&(_, &n)| n > 1)
        .map(|(name, _)| name.clone())
        .collect();
    assert!(twice.is_empty(), "declared twice: {twice:?}");
    assert!(seen.len() > 40);
}

/// Returns what tests/c/zone.c prints of a level's zones, done with the data
/// crate directly.
fn zones_direct(system: &str, level_spawn: &Path) -> String {
    use noolith_data::game::anomaly::{Zone, ZoneFrame, ZoneLiftKind, ZoneObject, zone_kind_of};
    use noolith_data::game::combat::seed_game_random;
    use noolith_data::game::server_entities::{ZoneSpawnState, read_zone_spawn_state};
    use noolith_data::level_spawn::read_level_spawn;
    use noolith_data::text::{format_g, lower};
    use std::fmt::Write;
    let g = |v: f32| format_g(f64::from(v), 9);
    let v3 = |v: &[f32; 3]| format!(" {} {} {}", g(v[0]), g(v[1]), g(v[2]));
    let frame = |f: &ZoneFrame| {
        let mut o = String::new();
        for h in &f.hits {
            writeln!(
                o,
                "  hit {}: kind {} power {} impulse {} ap {} bone [{}] who {}{}",
                h.id,
                h.hit.kind as i32,
                g(h.hit.power),
                g(h.hit.impulse),
                g(h.hit.armor_piercing),
                h.hit.bone,
                h.hit.who,
                v3(&h.hit.direction)
            )
            .unwrap();
        }
        for p in &f.pulls {
            writeln!(
                o,
                "  pull {}: {} {}{}",
                p.id,
                g(p.velocity),
                g(p.impulse),
                v3(&p.direction)
            )
            .unwrap();
        }
        for l in &f.lifts {
            let kind = match l.kind {
                ZoneLiftKind::Raise => 0,
                ZoneLiftKind::Release => 1,
                ZoneLiftKind::Throw => 2,
            };
            writeln!(
                o,
                "  lift {kind} {}: {} {} {}{}{}",
                l.id,
                g(l.strength),
                l.time,
                g(l.impulse),
                v3(&l.target),
                v3(&l.direction)
            )
            .unwrap();
        }
        for e in &f.effects {
            writeln!(
                o,
                "  effect [{}] [{}] on {} at{}",
                e.particles,
                e.sound,
                e.object,
                v3(&e.position)
            )
            .unwrap();
        }
        for p in &f.object_particles {
            writeln!(
                o,
                "  object particles {} [{}] {}",
                p.id, p.particles, p.start as i32
            )
            .unwrap();
        }
        for a in &f.artefacts {
            writeln!(
                o,
                "  artefact [{}] {} [{}] [{}]{}{}",
                a.section,
                g(a.impulse),
                a.particles,
                a.sound,
                v3(&a.position),
                v3(&a.direction)
            )
            .unwrap();
        }
        for x in &f.gravity {
            writeln!(o, "  gravity {} {}", x.id, x.on as i32).unwrap();
        }
        for x in &f.speed_limits {
            writeln!(o, "  speed limit {} {}", x.id, g(x.speed)).unwrap();
        }
        for id in &f.entered {
            writeln!(o, "  entered {id}").unwrap();
        }
        for id in &f.left {
            writeln!(o, "  left {id}").unwrap();
        }
        writeln!(
            o,
            "  animation [{}] idle changed {} wind {} stopped {} light {} state {}",
            f.animation,
            f.idle_changed as i32,
            g(f.wind),
            f.wind_stopped as i32,
            f.blowout_light_started as i32,
            f.state_changed as i32
        )
        .unwrap();
        o
    };
    let info = |z: &Zone, spawn: &ZoneSpawnState| {
        let s = z.settings();
        format!(
            " kind {} state {} enabled {} on {} radius {} power {} time {} at{}{} visual [{}] [{}] [{}] idle [{}] [{}] off [{}] [{}] light [{}] {}\n",
            s.kind as i32,
            z.state() as i32,
            z.enabled() as i32,
            z.is_on() as i32,
            g(z.radius()),
            g(z.max_power()),
            g(z.time()),
            v3(&z.position()),
            v3(&z.centre()),
            spawn.visual,
            z.startup_animation(),
            z.attack_animation(),
            s.idle_particles,
            s.idle_sound,
            s.disabled_particles,
            s.disabled_sound,
            s.idle_light_animation,
            g(s.light_height)
        )
    };
    seed_game_random(7);
    let ini = Ini::load_file(system);
    let mut out = String::new();
    let (mut zones, mut of_kind) = (0, [0; 9]);
    for o in read_level_spawn(&std::fs::read(level_spawn).unwrap()) {
        if zones >= 12 {
            break;
        }
        let position = [
            o.position[1] / 100.0,
            o.position[2] / 100.0,
            o.position[0] / 100.0,
        ];
        let section = lower(&o.section);
        let Some((kind, entity)) = zone_kind_of(ini.read_string(&section, "class").unwrap_or(""))
        else {
            continue;
        };
        let mut spawn = ZoneSpawnState::default();
        if !read_zone_spawn_state(&o.state, o.version, entity, &mut spawn) {
            continue;
        }
        let mut z = Zone::default();
        if !z.setup(&ini, &section, kind, &spawn, &position, &o.angles) {
            continue;
        }
        let k = z.settings().kind as usize;
        of_kind[k] += 1;
        if of_kind[k] > 2 {
            continue;
        }
        zones += 1;
        write!(out, "zone {}:{}", o.section, info(&z, &spawn)).unwrap();
        let c = z.centre();
        let camera = [c[0] + 4.0, c[1] + 1.5, c[2]];
        let mut f = ZoneFrame::default();
        for n in 0..40 {
            let p = [c[0] + 3.0 - 0.1 * n as f32, c[1], c[2]];
            let mut objects = vec![ZoneObject {
                id: 0,
                position: p,
                centre: p,
                radius: 0.9,
                mass: 80.0,
                speed: 1.0,
                creature: true,
                alive: true,
                actor: true,
                artefact: false,
                bolt: false,
                physics: false,
            }];
            let b = [c[0] + 0.5, c[1], c[2] + 0.5];
            objects.push(ZoneObject {
                id: 77,
                position: b,
                centre: b,
                radius: 0.4,
                mass: 20.0,
                speed: 0.0,
                creature: false,
                alive: false,
                actor: false,
                artefact: false,
                bolt: false,
                physics: true,
            });
            if (10..15).contains(&n) {
                objects.push(ZoneObject {
                    id: 50,
                    position: c,
                    centre: c,
                    radius: 0.05,
                    mass: 0.1,
                    speed: 4.0,
                    creature: false,
                    alive: false,
                    actor: false,
                    artefact: false,
                    bolt: true,
                    physics: true,
                });
            }
            f = ZoneFrame::default();
            z.update(0.1, &objects, &camera, &mut f);
            writeln!(out, " frame {n}:").unwrap();
            out += &frame(&f);
            if n % 10 == 9 {
                let (blowout, color, range) = match z.blowout_light() {
                    Some((color, range)) => (1, color, range),
                    None => (0, [0.0; 3], 0.0),
                };
                write!(out, "  blowout light {blowout} {}{}", g(range), v3(&color)).unwrap();
                let (idle, range, height) = match z.idle_light() {
                    Some((r, h)) => (1, r, h),
                    None => (0, range, 0.0),
                };
                writeln!(
                    out,
                    " idle light {idle} {} {} effector {} fade {}",
                    g(range),
                    g(height),
                    g(z.effector_factor(&camera, 0.25)),
                    g(z.campfire_fade())
                )
                .unwrap();
            }
        }
        let _ = f;
        let mut f = ZoneFrame::default();
        z.bullet_hit(&c, &mut f);
        out += " bullet:\n";
        out += &frame(&f);
        let mut f = ZoneFrame::default();
        z.turn_off(&mut f);
        out += " off:\n";
        out += &frame(&f);
        let mut f = ZoneFrame::default();
        z.turn_on(&mut f);
        out += " on:\n";
        out += &frame(&f);
        write!(out, " after:{}", info(&z, &spawn)).unwrap();
    }
    writeln!(out, "zones {zones}").unwrap();
    out + "done\n"
}

/// The zones of the levels through the interface are the data crate's, on the
/// games' levels under `NOOLITH_FFI_GAMES`: placed from level.spawn with the
/// game's system.ltx, run forty frames with made-up objects coming near, hit by
/// a bullet, and switched off and on.
#[test]
fn zones_through_the_interface_are_the_rusts() {
    let Ok(games) = std::env::var("NOOLITH_FFI_GAMES") else {
        eprintln!("skipped: NOOLITH_FFI_GAMES names no games");
        return;
    };
    let Some(program) = build("zone") else { return };
    let latin1 = |bytes: Vec<u8>| bytes.iter().map(|&b| b as char).collect::<String>();
    let (mut levels, mut zones) = (0, 0);
    for root in games.split(':').filter(|g| !g.is_empty()) {
        let mut folders: Vec<PathBuf> = std::fs::read_dir(root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        folders.sort();
        for game in folders {
            let Some(system) = ["configs", "config"]
                .iter()
                .map(|c| game.join(c).join("system.ltx"))
                .find(|p| p.exists())
            else {
                continue;
            };
            let mut spawns: Vec<PathBuf> = std::fs::read_dir(game.join("levels"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path().join("level.spawn"))
                .filter(|p| p.exists())
                .collect();
            spawns.sort();
            for spawn in spawns {
                let system = system.to_string_lossy().into_owned();
                let through = latin1(run(&program, &[&system, &spawn.to_string_lossy()]));
                assert_eq!(
                    through,
                    zones_direct(&system, &spawn),
                    "{}",
                    spawn.display()
                );
                levels += 1;
                zones += through.lines().filter(|l| l.starts_with("zone ")).count();
            }
        }
    }
    eprintln!("{levels} levels, {zones} zones the same through the interface");
}

/// Returns what tests/c/particles.c prints of a particles.xr, done with the
/// data crate directly.
fn particles_direct(file: &Path) -> String {
    use noolith_data::particles::{
        PVec, ParticleEffectDef, ParticleLibrary, ParticlePlayer, ParticleRayPick,
    };
    use noolith_data::particles_gpu::{ParticleCollisionRegion, region_ray_pick};
    use noolith_data::text::format_g;
    use std::fmt::Write;
    use std::sync::Arc;
    let g = |v: f32| format_g(f64::from(v), 9);
    let mut library = ParticleLibrary::default();
    library.load(&std::fs::read(file).unwrap_or_default());
    let collides = |name: &str| {
        let one = |e: &str| {
            !e.is_empty()
                && library
                    .find_effect(e)
                    .is_some_and(|d| d.flags & ParticleEffectDef::COLLISION != 0)
        };
        match library.find_group(name) {
            Some(group) => group.items.iter().any(|i| {
                [
                    &i.effect,
                    &i.on_play_child,
                    &i.on_birth_child,
                    &i.on_dead_child,
                ]
                .iter()
                .any(|e| one(e))
            }),
            None => one(name),
        }
    };
    let looped = |name: &str| match library.find_effect(name) {
        Some(e) => e.flags & ParticleEffectDef::TIME_LIMIT == 0,
        None => library
            .find_group(name)
            .is_some_and(|group| group.time_limit <= 0.0),
    };
    let exists =
        |name: &str| library.find_group(name).is_some() || library.find_effect(name).is_some();
    let play = |name: &str, out: &mut String| {
        write!(
            out,
            "{name}: exists {} looped {} collides {}",
            exists(name) as i32,
            looped(name) as i32,
            collides(name) as i32
        )
        .unwrap();
        let mut player = ParticlePlayer::new();
        if !player.create(&library, name, 7) {
            out.push_str(" no player\n");
            return;
        }
        if collides(name) {
            let floor: [[f32; 9]; 2] = [
                [-20.0, -1.0, -20.0, -20.0, -1.0, 20.0, 20.0, -1.0, 20.0],
                [-20.0, -1.0, -20.0, 20.0, -1.0, 20.0, 20.0, -1.0, -20.0],
            ];
            let region = Arc::new(ParticleCollisionRegion {
                min_x: -20.0,
                min_z: -20.0,
                cell_size: 2.0,
                dim_x: 20,
                dim_z: 20,
                triangles: floor.to_vec(),
            });
            let pick: ParticleRayPick =
                Arc::new(move |s, d, range| region_ray_pick(&region, s, d, range));
            player.set_ray_pick(Some(pick));
        }
        let mut m = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        player.update_parent(&m, PVec::default());
        player.play();
        out.push('\n');
        for f in 0..60 {
            m[12] = 0.05 * f as f32;
            player.update_parent(&m, PVec::new(1.5, 0.0, 0.0));
            if f == 30 {
                player.stop(true);
            }
            player.on_frame(33);
            if f % 10 == 9 {
                let (mut hash, mut count) = (14695981039346656037u64, 0usize);
                let mut bytes = |b: &[u8]| {
                    for &x in b {
                        hash = (hash ^ u64::from(x)).wrapping_mul(1099511628211);
                    }
                };
                player.for_each_effect(&mut |effect, _| {
                    let index = library.index_of(effect.def()).unwrap_or(usize::MAX) as u32;
                    for p in effect.particles() {
                        let s = effect.sprite(p);
                        count += 1;
                        bytes(&index.to_le_bytes());
                        bytes(&s.mode.to_le_bytes());
                        for v in [s.pos, s.dir, s.t, s.r] {
                            for x in [v.x, v.y, v.z] {
                                bytes(&x.to_le_bytes());
                            }
                        }
                        for x in [s.rx, s.ry, s.sina, s.cosa].iter().chain(&s.uv).chain(&[
                            p.r(),
                            p.g(),
                            p.b(),
                            p.a(),
                        ]) {
                            bytes(&x.to_le_bytes());
                        }
                    }
                });
                writeln!(
                    out,
                    "  {f}: playing {}, {count} sprites ({count}) {hash:016x}",
                    player.is_playing() as i32
                )
                .unwrap();
            }
        }
    };
    let (effects, groups) = (library.effect_count(), library.group_count());
    let mut out = format!("effects {effects} groups {groups}\n");
    for i in 0..effects {
        let d = library.effect_at(i);
        writeln!(
            out,
            "{i}: {} [{}] [{}] {:08x} {} {} found {}",
            d.name,
            d.shader,
            d.texture,
            d.flags,
            d.max_particles,
            g(d.time_limit),
            library.find_effect_index(&d.name).map_or(-1, |i| i as i32)
        )
        .unwrap();
    }
    writeln!(out, "{effects}: none").unwrap();
    for i in (0..effects).step_by(37) {
        let name = library.effect_at(i).name.clone();
        play(&name, &mut out);
    }
    for i in (0..groups).step_by(11) {
        let group = library.group_at(i);
        write!(out, "group {i} limit {} ", g(group.time_limit)).unwrap();
        let name = group.name.clone();
        play(&name, &mut out);
    }
    play("no such effect", &mut out);
    out + "done\n"
}

/// Particle effects on the CPU through the interface are the data crate's: a
/// file that isn't one, and the games' particles.xr under `NOOLITH_FFI_GAMES`,
/// with some of each played for two seconds.
#[test]
fn particles_through_the_interface_are_the_rusts() {
    let Some(program) = build("particles") else {
        return;
    };
    let dir = folder(&[(
        "garbage.xr",
        b"\x03\x00\x00\x00\x10\x00\x00\x00not particles at all",
    )]);
    let mut files = vec![dir.join("garbage.xr")];
    if let Ok(games) = std::env::var("NOOLITH_FFI_GAMES") {
        for root in games.split(':').filter(|g| !g.is_empty()) {
            let mut folders: Vec<PathBuf> = std::fs::read_dir(root)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .collect();
            folders.sort();
            files.extend(
                folders
                    .iter()
                    .map(|f| f.join("particles.xr"))
                    .filter(|f| f.exists()),
            );
        }
    }
    let latin1 = |bytes: Vec<u8>| bytes.iter().map(|&b| b as char).collect::<String>();
    for file in &files {
        let through = latin1(run(&program, &[&file.to_string_lossy()]));
        assert_eq!(through, particles_direct(file), "{}", file.display());
    }
    eprintln!(
        "{} particle libraries the same through the interface",
        files.len()
    );
}

/// Returns what tests/c/gpu.c prints, done with the data crate directly: the
/// same scenario, with `FNoolithGpuParticles`'s bookkeeping written out step by
/// step.
fn gpu_direct(file: &Path) -> String {
    use noolith_data::particles::{PVec, ParticleLibrary};
    use noolith_data::particles_gpu::*;
    use std::fmt::Write;
    fn fnv(bytes: &[u8]) -> u64 {
        bytes.iter().fold(14695981039346656037u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(1099511628211)
        })
    }
    fn u32s(v: &[u32]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_le_bytes()).collect()
    }
    fn f32s(v: &[f32]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_le_bytes()).collect()
    }
    #[derive(Default)]
    struct Frame {
        frame: u64,
        force: bool,
        tables: Option<ParticleTables>,
        regions: Option<ParticleCollisionTables>,
        players: Vec<u32>,
        effects: Vec<u32>,
        children: Vec<u32>,
        commands: Vec<[u32; 4]>,
        writes: Vec<[u32; 4]>,
    }
    let print = |what: &str, ran: bool, f: &Frame, alloc: &ParticleAllocators, out: &mut String| {
        let list = |name: &str, bytes: Vec<u8>, count: usize| {
            format!(" {name} {count} {:016x}", fnv(&bytes))
        };
        let t = f.tables.clone().unwrap_or_default();
        write!(
            out,
            "{what}: ran {} frame {} force {} tables {}",
            ran as i32,
            f.frame,
            f.force as i32,
            f.tables.is_some() as i32
        )
        .unwrap();
        *out += &list("defs", u32s(&t.defs), t.defs.len());
        *out += &list("actions", u32s(&t.actions.concat()), t.actions.len());
        *out += &list(
            "perm",
            t.noise_perm.iter().flat_map(|x| x.to_le_bytes()).collect(),
            t.noise_perm.len(),
        );
        *out += &list("grad", f32s(&t.noise_grad.concat()), t.noise_grad.len());
        let r = f.regions.clone().unwrap_or_default();
        write!(out, " regions {}", f.regions.is_some() as i32).unwrap();
        *out += &list("regions", u32s(&r.regions), r.regions.len());
        *out += &list("cells", u32s(&r.cells.concat()), r.cells.len());
        *out += &list("cell_tris", u32s(&r.cell_tris), r.cell_tris.len());
        *out += &list("tris", f32s(&r.tris.concat()), r.tris.len());
        *out += "\n ";
        *out += &list("players", u32s(&f.players), f.players.len());
        *out += &list("effects", u32s(&f.effects), f.effects.len());
        *out += &list("children", u32s(&f.children), f.children.len());
        *out += &list("commands", u32s(&f.commands.concat()), f.commands.len());
        *out += &list("writes", u32s(&f.writes.concat()), f.writes.len());
        writeln!(
            out,
            "\n sizes {} {} {} {} {} {}",
            alloc.emitters.size(),
            alloc.action_states.size(),
            alloc.slots.size(),
            alloc.players.size(),
            alloc.items.size(),
            alloc.pools.size()
        )
        .unwrap();
    };
    let dedup = |writes: &[[u32; 4]]| -> Vec<[u32; 4]> {
        let mut last = std::collections::HashMap::new();
        for (i, w) in writes.iter().enumerate() {
            last.insert((w[0], w[1]), i);
        }
        writes
            .iter()
            .enumerate()
            .filter(|(i, w)| last[&(w[0], w[1])] == *i)
            .map(|(_, w)| *w)
            .collect()
    };
    let emitters_of = |l: &ParticlePlayerLayout, f: &mut Frame| {
        for e in 0..l.emitter_count {
            if e < l.main_emitters {
                &mut f.effects
            } else {
                &mut f.children
            }
            .push(l.emitter_first + e);
        }
    };
    let mut library = ParticleLibrary::default();
    library.load(&std::fs::read(file).unwrap_or_default());
    let mut out = String::from("no library: 0\n");
    let mut alloc = ParticleAllocators::default();
    let tables = Frame {
        frame: 1,
        tables: Some(build_particle_tables(&library)),
        ..Frame::default()
    };
    print("tables", true, &tables, &alloc, &mut out);

    let mut names: Vec<String> = [5usize, 40, 300]
        .iter()
        .map(|&i| {
            if i < library.effect_count() {
                library.effect_at(i).name.clone()
            } else {
                String::new()
            }
        })
        .collect();
    names.extend([3usize, 53].iter().map(|&i| {
        if i < library.group_count() {
            library.group_at(i).name.clone()
        } else {
            String::new()
        }
    }));
    let mut writes: Vec<[u32; 4]> = Vec::new();
    let mut live: Vec<ParticlePlayerLayout> = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let mut w = Vec::new();
        let Some(l) = build_particle_player(&library, name, 100 + i as u32, &mut alloc, &mut w)
        else {
            writeln!(out, "{name}: none").unwrap();
            continue;
        };
        writes.extend(w.iter().map(|w| [w.buffer, w.dword, w.value, 0]));
        write!(
            out,
            "{name}: player {} emitters {}+{} main {} slots {}+{} collides {} batches {}:",
            l.player,
            l.emitter_first,
            l.emitter_count,
            l.main_emitters,
            l.slot_first,
            l.slot_count,
            l.collides as i32,
            l.batches.len()
        )
        .unwrap();
        for b in &l.batches {
            write!(
                out,
                " ({} {} {} {} {})",
                b.def, b.slot_first, b.slots, b.item, b.kind
            )
            .unwrap();
        }
        out += " created 2\n";
        live.push(l);
    }
    out += "missing: 0\n";
    let floor = vec![
        [-20.0, -1.0, -20.0, -20.0, -1.0, 20.0, 20.0, -1.0, 20.0],
        [-20.0, -1.0, -20.0, 20.0, -1.0, 20.0, 20.0, -1.0, -20.0],
    ];
    let region = ParticleCollisionRegion {
        min_x: -20.0,
        min_z: -20.0,
        cell_size: 2.0,
        dim_x: 20,
        dim_z: 20,
        triangles: floor,
    };
    let m = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 3.0, 0.5, -2.0, 1.0,
    ];
    let players: Vec<u32> = live.iter().map(|l| l.player).collect();
    // First: every player commanded, with regions for the second and the fourth.
    let mut f = Frame {
        frame: 2,
        ..Frame::default()
    };
    let mut regions = vec![(players[1], region.clone()), (players[3], region.clone())];
    let mut t = ParticleCollisionTables::default();
    for (index, (player, r)) in regions.iter().enumerate() {
        append_collision_region(r, &mut t);
        let l = live.iter().find(|l| l.player == *player).unwrap();
        for e in 0..l.main_emitters {
            writes.push([
                W_EMITTERS,
                (l.emitter_first + e) * EMITTER_DWORDS + E_REGION,
                index as u32,
                0,
            ]);
        }
    }
    for l in &live {
        if l.collides && !regions.iter().any(|(p, _)| *p == l.player) {
            for e in 0..l.main_emitters {
                writes.push([
                    W_EMITTERS,
                    (l.emitter_first + e) * EMITTER_DWORDS + E_REGION,
                    NONE,
                    0,
                ]);
            }
        }
    }
    f.regions = Some(t);
    for l in &live {
        pack_particle_command(
            l.player,
            CMD_UPDATE_PARENT | CMD_PLAY | CMD_ON_FRAME,
            33,
            &m,
            PVec::new(1.0, 2.0, 3.0),
            &mut f.commands,
        );
        f.players.push(l.player);
        emitters_of(l, &mut f);
    }
    f.writes = dedup(&writes);
    print("first", true, &f, &alloc, &mut out);

    // Second: a frame for the first, a deferred stop and a frame for the third, the
    // second destroyed (and its region), and the fourth's region taken away.
    let mut f = Frame {
        frame: 3,
        ..Frame::default()
    };
    let mut writes: Vec<[u32; 4]> = Vec::new();
    let at = live.iter().position(|l| l.player == players[1]).unwrap();
    let gone = live.remove(at);
    free_particle_player(&mut alloc, &gone);
    regions.clear();
    for l in &live {
        if l.collides {
            for e in 0..l.main_emitters {
                writes.push([
                    W_EMITTERS,
                    (l.emitter_first + e) * EMITTER_DWORDS + E_REGION,
                    NONE,
                    0,
                ]);
            }
        }
    }
    f.regions = Some(ParticleCollisionTables::default());
    let zero = [0.0f32; 16];
    pack_particle_command(
        players[0],
        CMD_ON_FRAME,
        16,
        &zero,
        PVec::default(),
        &mut f.commands,
    );
    pack_particle_command(
        players[2],
        CMD_STOP | CMD_STOP_DEFERRED | CMD_ON_FRAME,
        20,
        &zero,
        PVec::default(),
        &mut f.commands,
    );
    for p in [players[0], players[2]] {
        f.players.push(p);
        emitters_of(live.iter().find(|l| l.player == p).unwrap(), &mut f);
    }
    f.writes = dedup(&writes);
    print("second", true, &f, &alloc, &mut out);
    writeln!(out, "destroyed created 0, slots {}", alloc.slots.size()).unwrap();

    // A new player in the freed ranges, then everything drawn.
    let mut w = Vec::new();
    let again = build_particle_player(&library, &names[1], 9, &mut alloc, &mut w).unwrap();
    writeln!(
        out,
        "again: player {} emitters {} slots {}",
        again.player, again.emitter_first, again.slot_first
    )
    .unwrap();
    let mut f = Frame {
        frame: 4,
        force: true,
        ..Frame::default()
    };
    f.players.push(again.player);
    live.push(again);
    for l in &live {
        emitters_of(l, &mut f);
    }
    f.writes = dedup(
        &w.iter()
            .map(|w| [w.buffer, w.dword, w.value, 0])
            .collect::<Vec<_>>(),
    );
    print("forced", true, &f, &alloc, &mut out);
    print(
        "nothing",
        false,
        &Frame {
            frame: 5,
            ..Frame::default()
        },
        &alloc,
        &mut out,
    );
    out + "done\n"
}

/// The graphics card's particle players through the interface: the scenario of
/// tests/c/gpu.c against the data crate, on the games' particles.xr under
/// `NOOLITH_FFI_GAMES`.
#[test]
fn gpu_particles_through_the_interface_are_the_rusts() {
    let Ok(games) = std::env::var("NOOLITH_FFI_GAMES") else {
        eprintln!("skipped: NOOLITH_FFI_GAMES names no games");
        return;
    };
    let Some(program) = build("gpu") else { return };
    let latin1 = |bytes: Vec<u8>| bytes.iter().map(|&b| b as char).collect::<String>();
    let mut compared = 0;
    for root in games.split(':').filter(|g| !g.is_empty()) {
        let mut folders: Vec<PathBuf> = std::fs::read_dir(root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        folders.sort();
        for file in folders
            .iter()
            .map(|f| f.join("particles.xr"))
            .filter(|f| f.exists())
        {
            let through = latin1(run(&program, &[&file.to_string_lossy()]));
            assert_eq!(through, gpu_direct(&file), "{}", file.display());
            compared += 1;
        }
    }
    eprintln!("{compared} games' GPU particle frames the same through the interface");
}

/// The header's `NOOLITH_GPU_*` numbers are the data crate's. The shader
/// repeats them too.
#[test]
fn the_headers_gpu_numbers_are_the_data_crates() {
    use noolith_data::particles_gpu::*;
    let header =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("include/noolith.h"))
            .unwrap();
    let value = |name: &str| -> u32 {
        let line = header
            .lines()
            .find(|l| l.starts_with(&format!("#define NOOLITH_GPU_{name} ")))
            .unwrap_or_else(|| panic!("no NOOLITH_GPU_{name}"));
        let v = line
            .split_whitespace()
            .nth(2)
            .unwrap()
            .trim_end_matches('u');
        if let Some(hex) = v.strip_prefix("0x") {
            u32::from_str_radix(hex, 16).unwrap()
        } else {
            v.parse().unwrap()
        }
    };
    for (name, v) in [
        ("EMITTER_DWORDS", EMITTER_DWORDS),
        ("PLAYER_DWORDS", PLAYER_DWORDS),
        ("ITEM_DWORDS", ITEM_DWORDS),
        ("POOL_DWORDS", POOL_DWORDS),
        ("DEF_DWORDS", DEF_DWORDS),
        ("ACTION_VECS", ACTION_VECS),
        ("PARTICLE_VECS", PARTICLE_VECS),
        ("RENDER_TEXELS", RENDER_TEXELS),
        ("RENDER_WIDTH", RENDER_WIDTH),
        ("NONE", NONE),
        ("CMD_UPDATE_PARENT", CMD_UPDATE_PARENT),
        ("CMD_STOP", CMD_STOP),
        ("CMD_STOP_DEFERRED", CMD_STOP_DEFERRED),
        ("CMD_PLAY", CMD_PLAY),
        ("CMD_ON_FRAME", CMD_ON_FRAME),
        ("W_EMITTERS", W_EMITTERS),
        ("W_ACTION_STATES", W_ACTIONSTATES),
        ("W_PLAYERS", W_PLAYERS),
        ("W_ITEMS", W_ITEMS),
        ("W_POOLS", W_POOLS),
    ] {
        assert_eq!(value(name), v, "NOOLITH_GPU_{name}");
    }
}

/// Returns what tests/c/convert.c prints, done with the data crate directly.
fn convert_direct(args: &[&str]) -> String {
    use noolith_data::conversion::{
        CONVERTER_VERSION, ConversionOptions, DataState, PHYSICS_VERSION, convert_install,
        converted_from, read_data_status, step_from_name, step_name,
    };
    use noolith_data::game_install::{GameInstall, identify_install};
    use noolith_data::vfs::Vfs;
    use std::fmt::Write;
    let install = |i: &GameInstall| {
        format!(
            "  {}: game {} edition {} store {} ({}, {}, {}) patch [{}] root {} fsgame {}\n",
            i.name(),
            i.game as i32,
            i.edition as i32,
            i.store as i32,
            i.game.as_str(),
            i.edition.as_str(),
            i.store.as_str(),
            i.patch,
            i.root.to_string_lossy(),
            i.fsgame.to_string_lossy()
        )
    };
    let mut out = String::new();
    match args[0] {
        "identify" => {
            for folder in &args[1..] {
                writeln!(out, "{folder}:").unwrap();
                match identify_install(Path::new(folder)) {
                    Some(i) => out += &install(&i),
                    None => out += "  none\n",
                }
            }
        }
        "status" => {
            let dir = Path::new(args[1]);
            let fingerprint = if args[2] == "1" {
                converted_from(dir)
                    .map(|i| Vfs::source_fingerprint(&i))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let s = read_data_status(dir, &fingerprint);
            let state = match s.state {
                DataState::Missing => 0,
                DataState::Outdated => 1,
                DataState::Current => 2,
            };
            writeln!(
                out,
                "  state {state} outdated {:08x} converter [{}] source changed {}",
                s.outdated_steps, s.converter, s.source_changed as i32
            )
            .unwrap();
            let from = converted_from(dir);
            if let Some(i) = &from {
                out += &install(i);
            }
            writeln!(out, "converted from {}", from.is_some() as i32).unwrap();
        }
        "steps" => {
            for b in 0..9 {
                let name = step_name(1 << b).unwrap_or("");
                writeln!(out, "step {b} [{name}] back {}", step_from_name(name)).unwrap();
            }
            writeln!(
                out,
                "unknown {}, version [{CONVERTER_VERSION}], physics {PHYSICS_VERSION}",
                step_from_name("no such step")
            )
            .unwrap();
            let o = ConversionOptions::default();
            writeln!(
                out,
                "options steps {:08x} pattern [{}] levels {} glb {} enhance {} threads {}",
                o.steps,
                o.pattern,
                o.levels.len(),
                o.write_glb as i32,
                o.enhance_textures as i32,
                o.threads
            )
            .unwrap();
        }
        _ => {
            let root = args[1];
            let Some(i) = identify_install(Path::new(root)) else {
                return format!("failed: {root} isn't a S.T.A.L.K.E.R. game Noolith knows\ndone\n");
            };
            let vfs = match Vfs::new(&i) {
                Ok(vfs) => vfs,
                Err(error) => return format!("failed: {error}\ndone\n"),
            };
            let calls = std::sync::atomic::AtomicUsize::new(0);
            let progress = |_: &str, _: usize, _: usize| {
                calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            };
            let parsed = args[3].strip_prefix("0x").map_or_else(
                || args[3].parse().unwrap(),
                |hex| u32::from_str_radix(hex, 16).unwrap(),
            );
            let o = ConversionOptions {
                steps: parsed,
                pattern: args.get(4).map_or("*".to_string(), |p| p.to_string()),
                threads: 2,
                progress: Some(&progress),
                ..ConversionOptions::default()
            };
            match convert_install(&vfs, Path::new(args[2]), &o) {
                Err(error) => return format!("failed: {error}\ndone\n"),
                Ok(r) => {
                    let mut failed = 0;
                    for (name, step) in &r.steps {
                        failed += step.failed;
                        writeln!(
                            out,
                            "  {name}: {} converted, {} failed, {} bytes, {} errors",
                            step.converted,
                            step.failed,
                            step.bytes_out,
                            step.errors.len()
                        )
                        .unwrap();
                        for e in step.errors.iter().take(3) {
                            writeln!(out, "    {e}").unwrap();
                        }
                    }
                    let warnings = vfs.warnings().len() + r.warnings.len();
                    writeln!(
                        out,
                        "failed {failed}, warnings {warnings} ({warnings}), seconds 1, progress {}",
                        (calls.load(std::sync::atomic::Ordering::SeqCst) > 0) as i32
                    )
                    .unwrap();
                }
            }
        }
    }
    out + "done\n"
}

/// Returns the files of a folder, relative, with their bytes. manifest.json is
/// left out, as it holds times.
fn tree(root: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().is_some_and(|n| n != "manifest.json") {
                out.insert(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    std::fs::read(&path).unwrap(),
                );
            }
        }
    }
    out
}

/// The converter through the interface is the data crate's: made-up installs
/// identified, the steps, the state of data that's missing, and conversions
/// that stop. With `NOOLITH_FFI_INSTALLS` (install folders joined with ';'),
/// each one's text is converted both ways into folders that come out the same.
#[test]
fn the_converter_through_the_interface_is_the_rusts() {
    let Some(program) = build("convert") else {
        return;
    };
    let dir = folder(&[
        ("soc/fsgame.ltx", b""),
        ("soc/gamedata.db0", b""),
        ("soc/gamedata.dbd", b""),
        ("steamapps/common/cs/fsgame.ltx", b""),
        ("steamapps/common/cs/resources/configs.db", b""),
        ("steamapps/common/cs/patches/xpatch_10.db", b""),
        ("cop/fsgame.ltx", b""),
        ("cop/Stalker-COP.exe", b""),
        ("cop/goggame-1207660573.info", b""),
        ("ee/xrEngine.exe", b""),
        ("ee/fsgame_cs.ltx", b""),
        ("ee/.egstore/x", b""),
        ("not_a_game/readme.txt", b"no game here"),
    ]);
    let d = |p: &str| dir.join(p).to_string_lossy().into_owned();
    let (soc, cs, cop, ee, none) = (
        d("soc"),
        d("steamapps/common/cs"),
        d("cop"),
        d("ee"),
        d("not_a_game"),
    );
    let out = d("out");
    let runs: Vec<Vec<&str>> = vec![
        vec!["identify", &soc, &cs, &cop, &ee, &none],
        vec!["steps"],
        vec!["status", &none, "1"],
        vec!["run", &none, &out, "0x10"],
        vec!["run", &soc, &out, "0x10"],
    ];
    for args in &runs {
        let through = String::from_utf8_lossy(&run(&program, args)).into_owned();
        assert_eq!(through, convert_direct(args), "{args:?}");
    }
    let Ok(installs) = std::env::var("NOOLITH_FFI_INSTALLS") else {
        eprintln!("skipped converting: NOOLITH_FFI_INSTALLS names no installs");
        return;
    };
    for install in installs.split(';').filter(|i| !i.is_empty()) {
        let (a, b) = (dir.join("through"), dir.join("direct"));
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
        let (a_text, b_text) = (
            a.to_string_lossy().into_owned(),
            b.to_string_lossy().into_owned(),
        );
        let through = String::from_utf8_lossy(&run(&program, &["run", install, &a_text, "0x10"]))
            .into_owned();
        assert_eq!(
            through,
            convert_direct(&["run", install, &b_text, "0x10"]),
            "{install}"
        );
        let (ta, tb) = (tree(&a), tree(&b));
        assert!(
            !ta.is_empty() && ta.keys().eq(tb.keys()) && ta == tb,
            "{install}: the folders differ"
        );
        for data in [&a_text, &b_text] {
            let status =
                String::from_utf8_lossy(&run(&program, &["status", data, "1"])).into_owned();
            assert_eq!(status, convert_direct(&["status", data, "1"]), "{install}");
        }
        eprintln!("{install}: {} files the same\n{through}", ta.len());
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }
}

/// The header's structs are laid out by the C++ compiler as the Rust lays them
/// out. The script engine's and the player's game's are checked only where
/// those are built (with LuaJIT).
#[test]
fn the_headers_structs_are_laid_out_as_the_rusts() {
    let Some(program) = build("layout") else {
        return;
    };
    let rust = layout::rust_layout();
    let built: std::collections::BTreeSet<&str> = rust
        .lines()
        .filter_map(|l| l.split(" size ").next().filter(|_| l.contains(" size ")))
        .collect();
    let cpp = String::from_utf8(run(&program, &[])).unwrap();
    let header =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("include/noolith.h"))
            .unwrap();
    let defined = header
        .lines()
        .filter(|l| l.starts_with("typedef struct ") && !l.ends_with(';'))
        .count();
    assert_eq!(
        cpp.lines().filter(|l| l.contains(" size ")).count(),
        defined,
        "a struct of the header isn't in tests/c/layout.cpp: run tests/layout/generate.py"
    );
    let cpp: String = cpp
        .lines()
        .filter(|l| built.contains(l.split(['.', ' ']).next().unwrap()))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(cpp, rust);
    eprintln!(
        "{} structs, {} lines the same",
        built.len(),
        rust.lines().count()
    );
}

/// Every function the library exports is declared in the header, and every one
/// the header declares is exported.
#[test]
fn the_header_declares_what_the_library_exports() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let names = |text: &str, marker: &str| -> std::collections::BTreeSet<String> {
        text.match_indices(marker)
            .map(|(at, _)| {
                text[at + marker.len()..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect::<String>()
            })
            .map(|rest| format!("noolith_{rest}"))
            .collect()
    };
    let mut exported = std::collections::BTreeSet::new();
    for entry in std::fs::read_dir(here.join("src")).unwrap().flatten() {
        let text = std::fs::read_to_string(entry.path()).unwrap();
        exported.extend(names(&text, "extern \"C\" fn noolith_"));
    }
    let header = std::fs::read_to_string(here.join("include/noolith.h")).unwrap();
    let declared: std::collections::BTreeSet<String> = names(&header, " noolith_")
        .into_iter()
        .chain(names(&header, "*noolith_"))
        .filter(|name| header.contains(&format!("{name}(")))
        .filter(|name| name != "noolith_str")
        .collect();
    let missing: Vec<_> = exported.difference(&declared).collect();
    let extra: Vec<_> = declared.difference(&exported).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "not in the header: {missing:?}; not exported: {extra:?}"
    );
}
