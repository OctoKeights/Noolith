// Mirrors `noolith-script`'s `cfg(has_luajit)` detection so `noolith-monorok`
// enables its LuaJIT script/actor integration whenever LuaJIT is linked (or
// `NOOLITH_LUAJIT_EXTERNAL=1` is set for lint checks), and still compiles
// cleanly in headless environments where LuaJIT isn't present.
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=NOOLITH_LUAJIT_LIB_DIR");
    println!("cargo:rerun-if-env-changed=NOOLITH_LUAJIT_EXTERNAL");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(has_luajit)");

    let external = std::env::var("NOOLITH_LUAJIT_EXTERNAL").is_ok_and(|v| v == "1");
    if let Ok(dir) = std::env::var("NOOLITH_LUAJIT_LIB_DIR") {
        let folder = Path::new(&dir);
        let found = ["luajit", "lua51", "luajit-5.1"].into_iter().any(|name| {
            folder.join(format!("lib{name}.a")).exists()
                || folder.join(format!("{name}.lib")).exists()
        });
        if found || external {
            println!("cargo:rustc-cfg=has_luajit");
        }
        return;
    }

    if external {
        println!("cargo:rustc-cfg=has_luajit");
        return;
    }

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_arch == "x86_64" && target_env == "msvc" {
        let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
        let luajit = manifest.join("../../ThirdParty/LuaJIT");
        if luajit.join("src/ljamalg.c").is_file() && luajit.join("lib/Win64/lj_vm.lib").is_file() {
            println!("cargo:rustc-cfg=has_luajit");
        }
    }
}
