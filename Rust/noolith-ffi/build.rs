// The script engine's part of the interface is built only where noolith-script
// has LuaJIT to call: with NOOLITH_LUAJIT_LIB_DIR (LuaJIT linked into the
// programs built here) or with NOOLITH_LUAJIT_EXTERNAL=1 (Unreal's build, where
// the program linking the library has LuaJIT). See noolith-script/build.rs.
fn main() {
    println!("cargo:rerun-if-env-changed=NOOLITH_LUAJIT_LIB_DIR");
    println!("cargo:rerun-if-env-changed=NOOLITH_LUAJIT_EXTERNAL");
    println!("cargo:rustc-check-cfg=cfg(has_luajit)");
    let lib = std::env::var("NOOLITH_LUAJIT_LIB_DIR").is_ok();
    let external = std::env::var("NOOLITH_LUAJIT_EXTERNAL").is_ok_and(|v| v == "1");
    if lib || external {
        println!("cargo:rustc-cfg=has_luajit");
    } else {
        println!(
            "cargo:warning=neither NOOLITH_LUAJIT_LIB_DIR nor NOOLITH_LUAJIT_EXTERNAL is set: noolith-ffi is built without the script engine"
        );
    }
}
