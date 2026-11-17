//! The converter through the C interface: finding and identifying the games' installs
//! (noolith_data::game_install), converting one (noolith_data::conversion over its virtual file
//! system), and the state of converted data (manifest.json). What Unreal's
//! NoolithConversion.cpp and NoolithAssetSubsystem.cpp ask the converter. Paths are UTF-8.

use crate::{guard, NoolithStr};
use noolith_data::conversion::{
    convert_install, converted_from, read_data_status, step_from_name, step_name,
    ConversionOptions, ConversionReport, DataState, CONVERTER_VERSION, PHYSICS_VERSION,
};
use noolith_data::game_install::{
    find_installs, identify_install, Edition, Game, GameInstall, Store,
};
use noolith_data::texture::NtexMip;
use noolith_data::texture_enhance::{GpuTextureFn, GpuTextureJob, GpuTextureResult};
use noolith_data::vfs::Vfs;
use std::ffi::c_void;
use std::path::Path;
use std::sync::Arc;

/// An install found (lives for the call it is handed to).
#[repr(C)]
pub struct NoolithGameInstall {
    /// the folder
    pub root: NoolithStr,
    /// its converted data's folder name: "cop_original", "soc_ee", "anomaly"
    pub name: NoolithStr,
    /// NOOLITH_GAME_*
    pub game: i32,
    /// NOOLITH_EDITION_*
    pub edition: i32,
    /// NOOLITH_STORE_*
    pub store: i32,
    /// "Call of Pripyat", "Enhanced Edition", "GOG"
    pub game_name: NoolithStr,
    pub edition_name: NoolithStr,
    pub store_name: NoolithStr,
    /// "1.6.02" (Anomaly "1.5.3") when the files say, else empty
    pub patch: NoolithStr,
    /// its fsgame.ltx
    pub fsgame: NoolithStr,
}

pub type NoolithEachInstall =
    Option<unsafe extern "C" fn(user: *mut c_void, install: *const NoolithGameInstall)>;

unsafe fn hand_install(install: &GameInstall, each: NoolithEachInstall, user: *mut c_void) {
    let Some(each) = each else { return };
    let root = install.root.to_string_lossy().into_owned();
    let name = install.name();
    let fsgame = install.fsgame.to_string_lossy().into_owned();
    let out = NoolithGameInstall {
        root: NoolithStr::of(root.as_bytes()),
        name: NoolithStr::of(name.as_bytes()),
        game: match install.game {
            Game::ShadowOfChernobyl => 0,
            Game::ClearSky => 1,
            Game::CallOfPripyat => 2,
            Game::Anomaly => 3,
        },
        edition: match install.edition {
            Edition::Original => 0,
            Edition::Enhanced => 1,
        },
        store: match install.store {
            Store::Unknown => 0,
            Store::Gog => 1,
            Store::Steam => 2,
            Store::Epic => 3,
        },
        game_name: NoolithStr::of(install.game.as_str().as_bytes()),
        edition_name: NoolithStr::of(install.edition.as_str().as_bytes()),
        store_name: NoolithStr::of(install.store.as_str().as_bytes()),
        patch: NoolithStr::of(install.patch.as_bytes()),
        fsgame: NoolithStr::of(fsgame.as_bytes()),
    };
    each(user, &out);
}

/// The installs GOG, Steam and Epic know of (FindInstalls), each handed to `each`; how many.
///
/// # Safety
/// `each` null or callable with `user`.
#[no_mangle]
pub unsafe extern "C" fn noolith_find_installs(
    each: NoolithEachInstall,
    user: *mut c_void,
) -> usize {
    guard(0, || {
        let installs = find_installs();
        for install in &installs {
            hand_install(install, each, user);
        }
        Ok(installs.len())
    })
}

/// The game in a folder, handed to `each`; false if it isn't one Noolith knows (Shadow of
/// Chernobyl, Clear Sky, Call of Pripyat or Anomaly).
///
/// # Safety
/// `folder` as [`NoolithStr::bytes`]; `each` null or callable with `user`.
#[no_mangle]
pub unsafe extern "C" fn noolith_identify_install(
    folder: NoolithStr,
    each: NoolithEachInstall,
    user: *mut c_void,
) -> bool {
    guard(false, || {
        let Some(install) = identify_install(Path::new(&folder.path())) else {
            return Ok(false);
        };
        hand_install(&install, each, user);
        Ok(true)
    })
}

/// The install converted data was made from (manifest.json names it), if it is still there,
/// handed to `each`; false if not.
///
/// # Safety
/// `data_dir` as [`NoolithStr::bytes`]; `each` null or callable with `user`.
#[no_mangle]
pub unsafe extern "C" fn noolith_converted_from(
    data_dir: NoolithStr,
    each: NoolithEachInstall,
    user: *mut c_void,
) -> bool {
    guard(false, || {
        let Some(install) = converted_from(Path::new(&data_dir.path())) else {
            return Ok(false);
        };
        hand_install(&install, each, user);
        Ok(true)
    })
}

/// The state of converted data.
#[repr(C)]
pub struct NoolithDataStatus {
    /// NOOLITH_DATA_*
    pub state: i32,
    /// the required steps that need converting again (NOOLITH_STEP_*)
    pub outdated_steps: u32,
    /// the version that made it, when it is complete (lives for the call)
    pub converter: NoolithStr,
    /// a step was converted from the install as it was before a change
    pub source_changed: bool,
}

pub type NoolithEachDataStatus =
    Option<unsafe extern "C" fn(user: *mut c_void, status: *const NoolithDataStatus)>;

/// Converted data's state (manifest.json): current only when every required step ran
/// completely at a version this build accepts, and, with check_source, from the install as it
/// is now (the one the manifest names, if it is still there). Handed to `each`.
///
/// # Safety
/// `data_dir` as [`NoolithStr::bytes`]; `each` null or callable with `user`.
#[no_mangle]
pub unsafe extern "C" fn noolith_data_status(
    data_dir: NoolithStr,
    check_source: bool,
    each: NoolithEachDataStatus,
    user: *mut c_void,
) {
    guard((), || {
        let dir = data_dir.path();
        let dir = Path::new(&dir);
        let fingerprint = if check_source {
            converted_from(dir)
                .map(|install| Vfs::source_fingerprint(&install))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let status = read_data_status(dir, &fingerprint);
        if let Some(each) = each {
            let out = NoolithDataStatus {
                state: match status.state {
                    DataState::Missing => 0,
                    DataState::Outdated => 1,
                    DataState::Current => 2,
                },
                outdated_steps: status.outdated_steps,
                converter: NoolithStr::of(status.converter.as_bytes()),
                source_changed: status.source_changed,
            };
            each(user, &out);
        }
        Ok(())
    })
}

/// A step's name ("textures", "models", ...) for its bit; empty if it is none. Lives for ever.
#[no_mangle]
pub extern "C" fn noolith_step_name(step: u32) -> NoolithStr {
    step_name(step).map_or(NoolithStr::EMPTY, |name| NoolithStr::of(name.as_bytes()))
}

/// A step's bit for its name; 0 if it is none.
///
/// # Safety
/// `name` as [`NoolithStr::bytes`].
#[no_mangle]
pub unsafe extern "C" fn noolith_step_from_name(name: NoolithStr) -> u32 {
    guard(0, || Ok(step_from_name(&name.game())))
}

/// The converter's version ("0.4.3"), which converted data records. Lives for ever.
#[no_mangle]
pub extern "C" fn noolith_converter_version() -> NoolithStr {
    NoolithStr::of(CONVERTER_VERSION.as_bytes())
}

/// physics.json's version this build writes (older needs converting again).
#[no_mangle]
pub extern "C" fn noolith_physics_version() -> i32 {
    PHYSICS_VERSION
}

/// A texture for the graphics card to enhance: its decoded top mip and what to make of it.
#[repr(C)]
pub struct NoolithGpuTextureJob {
    pub width: u32,
    pub height: u32,
    /// width x height RGBA8 as stored (sRGB stays sRGB)
    pub rgba: *const u8,
    /// integer upscale
    pub scale: u32,
    /// sharpen and contrast apply (colour textures only)
    pub colour: bool,
    pub sharpen: f32,
    pub contrast: f32,
    /// NOOLITH_PIXEL_BC1, _BC3, _BC4 or _BC5
    pub format: u32,
    /// mips to make, from the upscaled top down
    pub mip_count: u32,
}

/// A mip of an .ntex.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NoolithNtexMip {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub reserved: u32,
    /// bytes, all faces and slices
    pub data_size: u64,
}

/// What the graphics card made of a job, for the core to keep.
pub struct NoolithGpuTextureResult {
    result: GpuTextureResult,
}

/// The finished mip chain: the top mip's size, the mips, and their blocks (mip-major, as in
/// .ntex), all copied.
///
/// # Safety
/// `result` the one the callback was given; `mips` `mip_count` readable; `data` as
/// [`NoolithStr::bytes`].
#[no_mangle]
pub unsafe extern "C" fn noolith_gpu_texture_result_set(
    result: *mut NoolithGpuTextureResult,
    width: u32,
    height: u32,
    mips: *const NoolithNtexMip,
    mip_count: usize,
    data: NoolithStr,
) {
    if let Some(r) = result.as_mut() {
        let mips = if mips.is_null() {
            &[][..]
        } else {
            std::slice::from_raw_parts(mips, mip_count)
        };
        r.result = GpuTextureResult {
            width,
            height,
            mips: mips
                .iter()
                .map(|m| NtexMip {
                    width: m.width,
                    height: m.height,
                    depth: m.depth,
                    reserved: m.reserved,
                    data_size: m.data_size,
                })
                .collect(),
            data: data.bytes().to_vec(),
        };
    }
}

/// The front end's side of a conversion: called from the converter's worker threads (progress
/// one at a time; gpu_texture from several at once). A null entry means none.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NoolithConversionHost {
    pub user: *mut c_void,
    /// a step's progress: done of total
    pub progress: Option<
        unsafe extern "C" fn(user: *mut c_void, step: NoolithStr, done: usize, total: usize),
    >,
    /// a texture enhanced on the graphics card: true with the result set, false for the CPU
    /// to do it
    pub gpu_texture: Option<
        unsafe extern "C" fn(
            user: *mut c_void,
            job: *const NoolithGpuTextureJob,
            result: *mut NoolithGpuTextureResult,
        ) -> bool,
    >,
}

/// The host's table, which its user promises may be called from the converter's threads.
struct ThreadHost(NoolithConversionHost);
unsafe impl Send for ThreadHost {}
unsafe impl Sync for ThreadHost {}

/// What to convert.
#[repr(C)]
pub struct NoolithConversionOptions {
    /// NOOLITH_STEP_* (NOOLITH_STEP_ALL)
    pub steps: u32,
    /// models, animations, text and copying limited to matching game paths ("*": all)
    pub pattern: NoolithStr,
    /// only these levels (none: every level)
    pub levels: *const NoolithStr,
    pub level_count: usize,
    /// .glb copies of models and level cells too
    pub write_glb: bool,
    /// textures upscaled twice with a subtle sharpen and contrast
    pub enhance_textures: bool,
    /// 0: as many as the machine has
    pub threads: u32,
}

/// The defaults: every step, every file and level, textures enhanced, no .glb.
///
/// # Safety
/// `options` null or writable.
#[no_mangle]
pub unsafe extern "C" fn noolith_conversion_options_init(options: *mut NoolithConversionOptions) {
    if let Some(o) = options.as_mut() {
        let d = ConversionOptions::default();
        *o = NoolithConversionOptions {
            steps: d.steps,
            pattern: NoolithStr::of(b"*"),
            levels: std::ptr::null(),
            level_count: 0,
            write_glb: d.write_glb,
            enhance_textures: d.enhance_textures,
            threads: 0,
        };
    }
}

/// A conversion's report.
pub struct NoolithConversionReport {
    report: ConversionReport,
    vfs_warnings: Vec<String>,
}

/// One step's part of a report (lives for the call).
#[repr(C)]
pub struct NoolithStepReport {
    /// "textures", "models", ...
    pub name: NoolithStr,
    pub converted: usize,
    pub failed: usize,
    pub bytes_out: u64,
    pub errors: *const NoolithStr,
    pub error_count: usize,
}

pub type NoolithEachStepReport =
    Option<unsafe extern "C" fn(user: *mut c_void, step: *const NoolithStepReport)>;

/// Converts the game in a folder into out_dir. What can't be converted of it is counted and
/// named in its step's report; null (and why) when the whole run stops (no such game, or the
/// output or an index that can't be written).
///
/// # Safety
/// `install_root` and `out_dir` as [`NoolithStr::bytes`]; `options` null (the defaults) or
/// readable; `host` null or readable, its functions callable from other threads.
#[no_mangle]
pub unsafe extern "C" fn noolith_convert(
    install_root: NoolithStr,
    out_dir: NoolithStr,
    options: *const NoolithConversionOptions,
    host: *const NoolithConversionHost,
) -> *mut NoolithConversionReport {
    guard(std::ptr::null_mut(), || {
        let root = install_root.path();
        let install = identify_install(Path::new(&root))
            .ok_or_else(|| format!("{root} isn't a S.T.A.L.K.E.R. game Noolith knows"))?;
        let vfs = Vfs::new(&install)?;
        let mut o = ConversionOptions::default();
        if let Some(given) = options.as_ref() {
            o.steps = given.steps;
            let pattern = given.pattern.game();
            o.pattern = if pattern.is_empty() {
                "*".to_string()
            } else {
                pattern
            };
            if !given.levels.is_null() {
                o.levels = std::slice::from_raw_parts(given.levels, given.level_count)
                    .iter()
                    .map(|l| l.game())
                    .collect();
            }
            o.write_glb = given.write_glb;
            o.enhance_textures = given.enhance_textures;
            o.threads = given.threads as usize;
        }
        let host = Arc::new(ThreadHost(host.as_ref().copied().unwrap_or(
            NoolithConversionHost {
                user: std::ptr::null_mut(),
                progress: None,
                gpu_texture: None,
            },
        )));
        let progress_host = Arc::clone(&host);
        let progress = move |step: &str, done: usize, total: usize| {
            if let Some(progress) = progress_host.0.progress {
                // (A callback can't unwind into the converter: it is C.)
                unsafe {
                    progress(
                        progress_host.0.user,
                        NoolithStr::of(step.as_bytes()),
                        done,
                        total,
                    )
                };
            }
        };
        if host.0.progress.is_some() {
            o.progress = Some(&progress);
        }
        if host.0.gpu_texture.is_some() {
            let gpu_host = Arc::clone(&host);
            let gpu: Arc<GpuTextureFn> = Arc::new(move |job: &GpuTextureJob| {
                let call = gpu_host.0.gpu_texture?;
                let j = NoolithGpuTextureJob {
                    width: job.width,
                    height: job.height,
                    rgba: job.rgba.as_ptr(),
                    scale: job.scale,
                    colour: job.colour,
                    sharpen: job.sharpen,
                    contrast: job.contrast,
                    format: job.format as u32,
                    mip_count: job.mip_count,
                };
                let mut result = NoolithGpuTextureResult {
                    result: GpuTextureResult::default(),
                };
                unsafe { call(gpu_host.0.user, &j, &mut result) }.then_some(result.result)
            });
            o.gpu_textures = Some(gpu);
        }
        let report = convert_install(&vfs, Path::new(&out_dir.path()), &o)?;
        Ok(Box::into_raw(Box::new(NoolithConversionReport {
            report,
            vfs_warnings: vfs.warnings().to_vec(),
        })))
    })
}

/// # Safety
/// `report` null or a handle from `noolith_convert`, not used again.
#[no_mangle]
pub unsafe extern "C" fn noolith_conversion_report_free(report: *mut NoolithConversionReport) {
    if !report.is_null() {
        drop(Box::from_raw(report));
    }
}

/// How long it took, s.
///
/// # Safety
/// `report` a live handle or null.
#[no_mangle]
pub unsafe extern "C" fn noolith_conversion_report_seconds(
    report: *const NoolithConversionReport,
) -> f64 {
    guard(0.0, || {
        Ok(report.as_ref().map_or(0.0, |r| r.report.seconds))
    })
}

/// Each step that ran, by name; how many items failed in all.
///
/// # Safety
/// `report` a live handle or null; `each` null or callable with `user`.
#[no_mangle]
pub unsafe extern "C" fn noolith_conversion_report_each_step(
    report: *const NoolithConversionReport,
    each: NoolithEachStepReport,
    user: *mut c_void,
) -> usize {
    guard(0, || {
        let Some(r) = report.as_ref() else {
            return Ok(0);
        };
        let mut failed = 0;
        for (name, step) in &r.report.steps {
            failed += step.failed;
            if let Some(each) = each {
                let errors: Vec<NoolithStr> = step
                    .errors
                    .iter()
                    .map(|e| NoolithStr::of(e.as_bytes()))
                    .collect();
                let out = NoolithStepReport {
                    name: NoolithStr::of(name.as_bytes()),
                    converted: step.converted,
                    failed: step.failed,
                    bytes_out: step.bytes_out,
                    errors: if errors.is_empty() {
                        std::ptr::null()
                    } else {
                        errors.as_ptr()
                    },
                    error_count: errors.len(),
                };
                each(user, &out);
            }
        }
        Ok(failed)
    })
}

/// The run's warnings (archived files whose CRC doesn't match, read anyway as the game does),
/// after the file system's own (what it couldn't read of the install); how many.
///
/// # Safety
/// `report` a live handle or null; `each` null or callable with `user`.
#[no_mangle]
pub unsafe extern "C" fn noolith_conversion_report_each_warning(
    report: *const NoolithConversionReport,
    each: crate::NoolithEachStr,
    user: *mut c_void,
) -> usize {
    guard(0, || {
        let Some(r) = report.as_ref() else {
            return Ok(0);
        };
        let all: Vec<&String> = r.vfs_warnings.iter().chain(&r.report.warnings).collect();
        if let Some(each) = each {
            for w in &all {
                each(user, NoolithStr::of(w.as_bytes()));
            }
        }
        Ok(all.len())
    })
}
