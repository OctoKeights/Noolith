//! Compiles every `.script` file under the given folders with LuaJIT through the Rust engine
//! and says how many don't parse. A first check of the games' scripts against the new engine.
//!
//!   noolith-lua-check <scripts folder>...

#[cfg(has_luajit)]
fn main() {
    use noolith_script::Lua;
    use std::path::{Path, PathBuf};

    fn collect(folder: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect(&path, out);
            } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("script")) {
                out.push(path);
            }
        }
    }

    let folders: Vec<String> = std::env::args().skip(1).collect();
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
            let Ok(code) = std::fs::read(file) else { continue };
            let name = format!("@{}", file.file_name().and_then(|n| n.to_str()).unwrap_or("?"));
            if let Err(error) = lua.check(&code, &name) {
                failed += 1;
                if failed <= 5 {
                    println!("  {error}");
                }
            }
        }
        println!("{folder}: {} scripts, {failed} don't compile", files.len());
        failed_any |= failed > 0;
    }
    std::process::exit(if failed_any { 1 } else { 0 });
}

#[cfg(not(has_luajit))]
fn main() {
    eprintln!("built without LuaJIT: set NOOLITH_LUAJIT_LIB_DIR and build again");
    std::process::exit(2);
}
