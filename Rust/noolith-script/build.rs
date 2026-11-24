// Links LuaJIT. `NOOLITH_LUAJIT_LIB_DIR` names the folder with the static
// library (libluajit.a, or luajit.lib or lua51.lib on Windows). It is linked
// with `-bundle` so downstream binaries link LuaJIT once.
//
// With `NOOLITH_LUAJIT_EXTERNAL=1` and no `NOOLITH_LUAJIT_LIB_DIR`, the engine
// is built and no LuaJIT is linked: used by Clippy in CI where nothing links.
// On Windows x64 MSVC without either variable, the repository's amalgamated
// `ThirdParty/LuaJIT` is compiled directly with `cl.exe` and `lib.exe` (no
// third-party `cc` crate needed). Elsewhere without LuaJIT, the crate builds
// empty so core tests still run.
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=NOOLITH_LUAJIT_LIB_DIR");
    println!("cargo:rerun-if-env-changed=NOOLITH_LUAJIT_EXTERNAL");
    println!("cargo:rustc-check-cfg=cfg(has_luajit)");
    let external = std::env::var("NOOLITH_LUAJIT_EXTERNAL").is_ok_and(|v| v == "1");
    if let Ok(dir) = std::env::var("NOOLITH_LUAJIT_LIB_DIR") {
        let folder = Path::new(&dir);
        let name = ["luajit", "lua51", "luajit-5.1"].into_iter().find(|name| {
            folder.join(format!("lib{name}.a")).exists()
                || folder.join(format!("{name}.lib")).exists()
        });
        if let Some(name) = name {
            println!("cargo:rustc-link-search=native={dir}");
            println!("cargo:rustc-link-lib=static:-bundle={name}");
            if std::env::var("CARGO_CFG_UNIX").is_ok() {
                println!("cargo:rustc-link-lib=dylib=dl");
                println!("cargo:rustc-link-lib=dylib=m");
            }
            println!("cargo:rustc-cfg=has_luajit");
            return;
        }
        if external {
            println!("cargo:rustc-cfg=has_luajit");
            return;
        }
        println!(
            "cargo:warning=no LuaJIT library in {dir}: noolith-script is built without LuaJIT (empty)"
        );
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
        if build_windows_msvc_luajit(&luajit) {
            println!("cargo:rustc-cfg=has_luajit");
            return;
        }
    }

    println!(
        "cargo:warning=NOOLITH_LUAJIT_LIB_DIR is not set: noolith-script is built without LuaJIT (empty)"
    );
}

fn build_windows_msvc_luajit(luajit: &Path) -> bool {
    let source = luajit.join("src");
    let amalgamated = source.join("ljamalg.c");
    let vm_dir = luajit.join("lib/Win64");
    if !amalgamated.is_file() || !vm_dir.join("lj_vm.lib").is_file() {
        return false;
    }
    println!("cargo:rerun-if-changed={}", amalgamated.display());
    let Ok(out_dir) = std::env::var("OUT_DIR").map(PathBuf::from) else {
        return false;
    };
    let obj_path = out_dir.join("ljamalg.obj");
    let lib_path = out_dir.join("noolith_luajit.lib");

    if !lib_path.is_file() && !compile_with_msvc(&source, &amalgamated, &obj_path, &lib_path) {
        return false;
    }

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-search=native={}", vm_dir.display());
    println!("cargo:rustc-link-lib=static:-bundle=noolith_luajit");
    println!("cargo:rustc-link-lib=static:-bundle=lj_vm");
    true
}

fn compile_with_msvc(source: &Path, amalgamated: &Path, obj_path: &Path, lib_path: &Path) -> bool {
    // Try `cl.exe` directly on PATH first (e.g. Developer Command Prompt).
    if run_cl_and_lib(
        Path::new("cl.exe"),
        Path::new("lib.exe"),
        &[],
        source,
        amalgamated,
        obj_path,
        lib_path,
    ) {
        return true;
    }
    // Otherwise locate Visual Studio + Windows SDK via `vswhere.exe`.
    let pf86 =
        std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| "C:\\Program Files (x86)".into());
    let vswhere = Path::new(&pf86).join("Microsoft Visual Studio\\Installer\\vswhere.exe");
    let Ok(out) = Command::new(vswhere)
        .args([
            "-latest",
            "-products",
            "*",
            "-requires",
            "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
            "-property",
            "installationPath",
        ])
        .output()
    else {
        return false;
    };
    let vs_root = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    let msvc_versions = vs_root.join("VC\\Tools\\MSVC");
    let Some(msvc_dir) = newest_subdir(&msvc_versions) else {
        return false;
    };
    let bin_dir = msvc_dir.join("bin\\Hostx64\\x64");
    let cl = bin_dir.join("cl.exe");
    let lib = bin_dir.join("lib.exe");
    if !cl.is_file() || !lib.is_file() {
        return false;
    }
    let mut includes = vec![msvc_dir.join("include")];
    let kits_inc = Path::new(&pf86).join("Windows Kits\\10\\Include");
    if let Some(sdk_ver) = newest_subdir(&kits_inc) {
        for sub in ["ucrt", "um", "shared"] {
            let dir = sdk_ver.join(sub);
            if dir.is_dir() {
                includes.push(dir);
            }
        }
    }
    run_cl_and_lib(
        &cl,
        &lib,
        &includes,
        source,
        amalgamated,
        obj_path,
        lib_path,
    )
}

fn newest_subdir(parent: &Path) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(parent)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs.pop()
}

fn run_cl_and_lib(
    cl: &Path,
    lib: &Path,
    extra_includes: &[PathBuf],
    source: &Path,
    amalgamated: &Path,
    obj_path: &Path,
    lib_path: &Path,
) -> bool {
    let mut cmd = Command::new(cl);
    cmd.arg("/nologo")
        .arg("/c")
        .arg("/O2")
        .arg("/MD")
        .arg("/fp:precise")
        .arg("/W0")
        .arg(format!("/I{}", source.display()));
    for inc in extra_includes {
        cmd.arg(format!("/I{}", inc.display()));
    }
    cmd.arg(format!("/Fo{}", obj_path.display()))
        .arg(amalgamated);
    if !cmd.status().is_ok_and(|s| s.success()) {
        return false;
    }
    Command::new(lib)
        .arg("/nologo")
        .arg(format!("/OUT:{}", lib_path.display()))
        .arg(obj_path)
        .status()
        .is_ok_and(|s| s.success())
}
