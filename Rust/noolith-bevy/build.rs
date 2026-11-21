// Links LuaJIT for the games' script engine (`noolith-script`), which is
// built without one of its own here (`NOOLITH_LUAJIT_EXTERNAL`, set in
// .cargo/config.toml): the program links it once.
//
// On Windows x64 it is built from the repository's copy
// (`ThirdParty/LuaJIT`: the amalgamated sources, with the interpreter that
// LuaJIT's own tools made in `lib/Win64/lj_vm.lib`), as Unreal's NoolithScript
// module and the C++ script harness built it. That copy's interpreter is for
// Windows only, so elsewhere `NOOLITH_LUAJIT_LIB_DIR` names the folder with a
// static library of OpenXRay's LuaJIT at the commit
// `ThirdParty/LuaJIT/README.md` names (`.github/workflows/bevy.yml` builds
// one; `Converter/ScriptHarness/README.md` says how), and `noolith-script`
// links that itself. It may be set on Windows too, for another LuaJIT.

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=NOOLITH_LUAJIT_LIB_DIR");
    println!("cargo:rerun-if-changed=build.rs");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("no manifest folder"));
    let luajit = manifest.join("../../ThirdParty/LuaJIT");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if std::env::var("NOOLITH_LUAJIT_LIB_DIR").is_ok() {
        // `noolith-script` links that one itself.
    } else if target_os == "windows" && target_arch == "x86_64" && target_env == "msvc" {
        build_ours(&luajit);
    } else {
        // Checking the code needs no LuaJIT; a program does, and its link says
        // which symbols are missing.
        println!(
            "cargo:warning=NOOLITH_LUAJIT_LIB_DIR is not set: the game won't link without LuaJIT \
             (see Rust/noolith-bevy/build.rs)"
        );
    }
}

/// The repository's LuaJIT, for Windows x64: ljamalg.c with the interpreter
/// of lib/Win64/lj_vm.lib, compiled as the C++ script harness compiles it.
fn build_ours(luajit: &Path) {
    let source = luajit.join("src");
    let amalgamated = source.join("ljamalg.c");
    println!("cargo:rerun-if-changed={}", amalgamated.display());
    cc::Build::new()
        .file(&amalgamated)
        .include(&source)
        .warnings(false)
        .flag("/fp:precise")
        .opt_level(2)
        .compile("noolith_luajit");
    println!(
        "cargo:rustc-link-search=native={}",
        luajit.join("lib/Win64").display()
    );
    println!("cargo:rustc-link-lib=static=lj_vm");
}
