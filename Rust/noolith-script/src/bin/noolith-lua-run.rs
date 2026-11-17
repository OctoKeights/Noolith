//! Runs a Lua file through the Rust script engine (its globals: the standard
//! libraries, the class system and the engine's exports so far) and prints what
//! it returns. `Rust/parity-lua.sh` uses it to compare the Rust engine with the
//! C++ one on the same file.
//!
//!     noolith-lua-run <file.lua> [game folder [level [seed]]]
//!
//! With a game folder, the engine is started on the game and a new game is
//! made, as the C++ harness does before its `--new-game-lua`. The seed is the
//! harness's `--seed`.

#[cfg(has_luajit)]
fn main() {
    use noolith_script::{Lua, Value};

    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: noolith-lua-run <file.lua>");
        std::process::exit(2);
    };
    let code = match std::fs::read(&path) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{path}: {error}");
            std::process::exit(2);
        }
    };
    // With a game folder, the file runs in an engine started on that game, as the
    // C++ harness runs it. Without one, it runs in an engine with no game under it.
    let mut engine;
    let mut bare;
    let lua: &mut Lua = match std::env::args().nth(2) {
        Some(game) => {
            let host = noolith_script::engine::DiskHost::default();
            host.assume_sounds.set(true);
            let lines = host.lines.clone();
            engine = noolith_script::Engine::new(Box::new(host), &game);
            engine.start();
            if let Some(level) = std::env::args().nth(3) {
                engine.set_level_name(&level);
            }
            if let Some(seed) = std::env::args()
                .nth(4)
                .and_then(|seed| seed.parse::<u32>().ok())
            {
                let _ = engine.lua().run_str(&format!("math.randomseed({seed})"));
            }
            if let Err(error) = engine.start_game() {
                eprintln!("the new game: {error}");
            }
            let all = std::env::var_os("NOOLITH_LUA_LOG").is_some();
            for line in lines
                .borrow()
                .iter()
                .filter(|l| all || l.0 == noolith_script::LogLevel::Error)
            {
                eprintln!("the start: {}", line.1.lines().next().unwrap_or(""));
            }
            engine.lua()
        }
        None => {
            bare = noolith_script::Engine::new(
                Box::new(noolith_script::engine::DiskHost::default()),
                "no game",
            );
            bare.lua()
        }
    };
    match lua.run(&code, "=console") {
        Ok(values) => {
            for value in values {
                match value {
                    Value::Nil => println!("nil"),
                    Value::Bool(b) => println!("{b}"),
                    Value::Number(n) => println!("{n}"),
                    Value::Str(s) => println!("{s}"),
                    Value::Other(kind) => println!("<{kind}>"),
                }
            }
        }
        Err(error) => {
            println!("error: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(has_luajit))]
fn main() {
    eprintln!("built without LuaJIT: set NOOLITH_LUAJIT_LIB_DIR and build again");
    std::process::exit(2);
}
