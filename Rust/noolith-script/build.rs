// Links LuaJIT. `NOOLITH_LUAJIT_LIB_DIR` names the folder with the static
// library (libluajit.a, or luajit.lib or lua51.lib on Windows). It is linked
// into the programs built here, but not bundled into a static library built on
// this crate (noolith-ffi), so a program linking that library links LuaJIT
// once, its own.
//
// With `NOOLITH_LUAJIT_EXTERNAL=1` and no `NOOLITH_LUAJIT_LIB_DIR`, the engine
// is built and no LuaJIT is linked: the program linking it has one. Unreal's
// build sets it, as its NoolithScript module compiles LuaJIT and exports its
// API. Without either, the crate builds with nothing in it, so the rest of the
// workspace still builds and tests where LuaJIT isn't to hand.
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-env-changed=NOOLITH_LUAJIT_LIB_DIR");
    println!("cargo:rerun-if-env-changed=NOOLITH_LUAJIT_EXTERNAL");
    println!("cargo:rustc-check-cfg=cfg(has_luajit)");
    let external = std::env::var("NOOLITH_LUAJIT_EXTERNAL").is_ok_and(|v| v == "1");
    let Ok(dir) = std::env::var("NOOLITH_LUAJIT_LIB_DIR") else {
        if external {
            println!("cargo:rustc-cfg=has_luajit");
        } else {
            println!(
                "cargo:warning=NOOLITH_LUAJIT_LIB_DIR is not set: noolith-script is built without LuaJIT (empty)"
            );
        }
        return;
    };
    let folder = Path::new(&dir);
    let name = ["luajit", "lua51", "luajit-5.1"].into_iter().find(|name| {
        folder.join(format!("lib{name}.a")).exists() || folder.join(format!("{name}.lib")).exists()
    });
    let Some(name) = name else {
        if external {
            println!("cargo:rustc-cfg=has_luajit");
        } else {
            println!(
                "cargo:warning=no LuaJIT library in {dir}: noolith-script is built without LuaJIT (empty)"
            );
        }
        return;
    };
    println!("cargo:rustc-link-search=native={dir}");
    println!("cargo:rustc-link-lib=static:-bundle={name}");
    if std::env::var("CARGO_CFG_UNIX").is_ok() {
        println!("cargo:rustc-link-lib=dylib=dl");
        println!("cargo:rustc-link-lib=dylib=m");
    }
    println!("cargo:rustc-cfg=has_luajit");
}
