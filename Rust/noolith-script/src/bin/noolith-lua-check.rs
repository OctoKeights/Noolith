//! Compiles every `.script` file under the given folders with LuaJIT through
//! the Rust engine, and says how many don't parse. A first check of the games'
//! scripts against the new engine.
//!
//!     noolith-lua-check <scripts folder>...
//!     noolith-lua-check --run <scripts folder>...
//!
//! With `--run`, each folder's scripts are also run as namespaces in one state
//! (in name order, `_g.script` first), to see how many get through their top
//! level with what the engine has so far, and what the others miss most.

#[cfg(has_luajit)]
fn main() {
    use noolith_script::Lua;
    use std::path::{Path, PathBuf};

    fn collect(folder: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect(&path, out);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("script"))
            {
                out.push(path);
            }
        }
    }

    let mut folders: Vec<String> = std::env::args().skip(1).collect();
    let run = folders.first().is_some_and(|a| a == "--run");
    if run {
        folders.remove(0);
    }
    if folders.is_empty() {
        eprintln!("usage: noolith-lua-check <scripts folder>...");
        std::process::exit(2);
    }
    let mut lua = Lua::new();
    let mut failed_any = false;
    for folder in &folders {
        let mut files = Vec::new();
        collect(Path::new(folder), &mut files);
        files.sort();
        let mut failed = 0;
        for file in &files {
            let Ok(code) = std::fs::read(file) else {
                continue;
            };
            let name = format!(
                "@{}",
                file.file_name().and_then(|n| n.to_str()).unwrap_or("?")
            );
            if let Err(error) = lua.check(&code, &name) {
                failed += 1;
                if failed <= 5 {
                    println!("  {error}");
                }
            }
        }
        println!("{folder}: {} scripts, {failed} don't compile", files.len());
        failed_any |= failed > 0;
        if run {
            // One engine per game, over the folder the scripts are in: the placeholders for
            // what isn't ported, then `_g` first, as the engine loads it before anything
            // else, then every script's top level.
            let host = noolith_script::engine::DiskHost::default();
            let lines = host.lines.clone();
            let data_dir = Path::new(folder)
                .parent()
                .map_or_else(|| ".".to_string(), |p| p.to_string_lossy().into_owned());
            let mut engine = noolith_script::Engine::new(Box::new(host), &data_dir);
            if !engine.start() {
                for line in lines
                    .borrow()
                    .iter()
                    .filter(|l| l.0 == noolith_script::LogLevel::Error)
                    .take(6)
                {
                    println!("  the start: {}", line.1.lines().next().unwrap_or(""));
                }
            }
            let mut ran = 0;
            let mut reasons: std::collections::BTreeMap<String, usize> =
                std::collections::BTreeMap::new();
            for name in engine.script_names() {
                if engine.compile_script(&name).is_err() {
                    continue;
                }
                if name == "_g" {
                    ran += 1;
                    continue;
                }
                match engine.run_script(&name) {
                    Ok(()) => ran += 1,
                    Err(error) => {
                        // The reason without the place: "attempt to call global 'x' (a nil value)".
                        let first = error.lines().next().unwrap_or("");
                        let reason = first.split(": ").last().unwrap_or(first).to_string();
                        *reasons.entry(reason).or_default() += 1;
                    }
                }
            }
            println!(
                "  {} engine functions asked for that aren't ported",
                engine.missing_api().len()
            );
            println!("  {ran} of {} run their top level", files.len() - failed);
            let mut reasons: Vec<(String, usize)> = reasons.into_iter().collect();
            reasons.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            for (reason, count) in reasons.iter().take(8) {
                println!("  {count:4}  {reason}");
            }
        }
    }
    std::process::exit(if failed_any { 1 } else { 0 });
}

#[cfg(not(has_luajit))]
fn main() {
    eprintln!("built without LuaJIT: set NOOLITH_LUAJIT_LIB_DIR and build again");
    std::process::exit(2);
}
