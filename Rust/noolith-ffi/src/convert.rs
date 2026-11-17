//! The converter through the C interface: finding and identifying the games'
//! installs (`noolith_data::game_install`), converting one
//! (`noolith_data::conversion` over its virtual file system) and the state of
//! converted data (manifest.json). This is what Unreal's NoolithConversion.cpp
//! and NoolithAssetSubsystem.cpp ask of the converter. Paths are UTF-8.

use crate::{NoolithStr, guard};
use noolith_data::conversion::{
    CONVERTER_VERSION, ConversionOptions, ConversionReport, DataState, PHYSICS_VERSION,
    convert_install, converted_from, read_data_status, step_from_name, step_name,
};
use noolith_data::game_install::{
    Edition, Game, GameInstall, Store, find_installs, identify_install,
};
use noolith_data::texture::NtexMip;
use noolith_data::texture_enhance::{GpuTextureFn, GpuTextureJob, GpuTextureResult};
use noolith_data::vfs::Vfs;
use std::ffi::c_void;
use std::path::Path;
use std::sync::Arc;

/// An install found. It lives for the call it is handed to.
#[repr(C)]
pub struct NoolithGameInstall {
    /// The install's folder.
    pub root: NoolithStr,
    /// Its converted data's folder name, such as "cop_original", "soc_ee" or
    /// "anomaly".
    pub name: NoolithStr,
    /// One of `NOOLITH_GAME_*`.
    pub game: i32,
    /// One of `NOOLITH_EDITION_*`.
    pub edition: i32,
    /// One of `NOOLITH_STORE_*`.
    pub store: i32,
    /// Names such as "Call of Pripyat", "Enhanced Edition" and "GOG".
    pub game_name: NoolithStr,
    pub edition_name: NoolithStr,
    pub store_name: NoolithStr,
    /// The patch, such as "1.6.02" (Anomaly's "1.5.3"), when the files say.
    /// Otherwise empty.
    pub patch: NoolithStr,
    /// Its fsgame.ltx.
    pub fsgame: NoolithStr,
}

pub type NoolithEachInstall =
    Option<unsafe extern "C" fn(user: *mut c_void, install: *const NoolithGameInstall)>;

unsafe fn hand_install(install: &GameInstall, each: NoolithEachInstall, user: *mut c_void) {
    // SAFETY: the callers pass the host's own function and its `user`.
    unsafe {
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
}

/// Gives each install that GOG, Steam and Epic know of to `each`
/// (`FindInstalls`). Returns how many.
///
/// # Safety
/// `each` is null or callable with `user`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_find_installs(
    each: NoolithEachInstall,
    user: *mut c_void,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            let installs = find_installs();
            for install in &installs {
                hand_install(install, each, user);
            }
            Ok(installs.len())
        })
    }
}

/// Gives the game in a folder to `each`. Returns false if it isn't one Noolith
/// knows (Shadow of Chernobyl, Clear Sky, Call of Pripyat or Anomaly).
///
/// # Safety
/// `folder` as [`NoolithStr::bytes`]; `each` is null or callable with `user`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_identify_install(
    folder: NoolithStr,
    each: NoolithEachInstall,
    user: *mut c_void,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let Some(install) = identify_install(Path::new(&folder.path())) else {
                return Ok(false);
            };
            hand_install(&install, each, user);
            Ok(true)
        })
    }
}

/// Gives the install that converted data was made from, as manifest.json names
/// it, to `each` if it is still there. Returns false if not.
///
/// # Safety
/// `data_dir` as [`NoolithStr::bytes`]; `each` is null or callable with `user`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_converted_from(
    data_dir: NoolithStr,
    each: NoolithEachInstall,
    user: *mut c_void,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let Some(install) = converted_from(Path::new(&data_dir.path())) else {
                return Ok(false);
            };
            hand_install(&install, each, user);
            Ok(true)
        })
    }
}

/// The state of converted data.
#[repr(C)]
pub struct NoolithDataStatus {
    /// One of `NOOLITH_DATA_*`.
    pub state: i32,
    /// The required steps that need converting again (`NOOLITH_STEP_*`).
    pub outdated_steps: u32,
    /// The version that made it, when it is complete. It lives for the call.
    pub converter: NoolithStr,
    /// True if a step was converted from the install as it was before a change.
    pub source_changed: bool,
}

pub type NoolithEachDataStatus =
    Option<unsafe extern "C" fn(user: *mut c_void, status: *const NoolithDataStatus)>;

/// Gives converted data's state (manifest.json) to `each`. Data is current only
/// when every required step ran completely at a version this build accepts.
/// With `check_source`, it must also come from the install as it is now (the
/// one the manifest names, if it is still there).
///
/// # Safety
/// `data_dir` as [`NoolithStr::bytes`]; `each` is null or callable with `user`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_data_status(
    data_dir: NoolithStr,
    check_source: bool,
    each: NoolithEachDataStatus,
    user: *mut c_void,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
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
}

/// Returns a step's name ("textures", "models" and so on) for its bit, or an
/// empty name. The text lives for ever.
#[unsafe(no_mangle)]
pub extern "C" fn noolith_step_name(step: u32) -> NoolithStr {
    step_name(step).map_or(NoolithStr::EMPTY, |name| NoolithStr::of(name.as_bytes()))
}

/// Returns a step's bit for its name, or 0.
///
/// # Safety
/// `name` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_step_from_name(name: NoolithStr) -> u32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { guard(0, || Ok(step_from_name(&name.game()))) }
}

/// Returns the converter's version ("0.4.3"), which converted data records. The
/// text lives for ever.
#[unsafe(no_mangle)]
pub extern "C" fn noolith_converter_version() -> NoolithStr {
    NoolithStr::of(CONVERTER_VERSION.as_bytes())
}

/// Returns the version of physics.json this build writes. Older files need
/// converting again.
#[unsafe(no_mangle)]
pub extern "C" fn noolith_physics_version() -> i32 {
    PHYSICS_VERSION
}

/// A texture for the graphics card to enhance: its decoded top mip and what to
/// make of it.
#[repr(C)]
pub struct NoolithGpuTextureJob {
    pub width: u32,
    pub height: u32,
    /// Width x height RGBA8 as stored. sRGB stays sRGB.
    pub rgba: *const u8,
    /// The integer upscale.
    pub scale: u32,
    /// True if sharpen and contrast apply (colour textures only).
    pub colour: bool,
    pub sharpen: f32,
    pub contrast: f32,
    /// `NOOLITH_PIXEL_BC1`, `_BC3`, `_BC4` or `_BC5`.
    pub format: u32,
    /// The mips to make, from the upscaled top down.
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
    /// Its size in bytes, all faces and slices.
    pub data_size: u64,
}

/// What the graphics card made of a job, for the core to keep.
pub struct NoolithGpuTextureResult {
    result: GpuTextureResult,
}

/// Sets the finished mip chain: the top mip's size, the mips and their blocks
/// (mip-major, as in .ntex). Everything is copied.
///
/// # Safety
/// `result` is the one the callback was given; `mips` has `mip_count` readable
/// entries; `data` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_gpu_texture_result_set(
    result: *mut NoolithGpuTextureResult,
    width: u32,
    height: u32,
    mips: *const NoolithNtexMip,
    mip_count: usize,
    data: NoolithStr,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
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
}

/// The front end's side of a conversion. The converter calls it from its worker
/// threads: `progress` one call at a time, `gpu_texture` from several threads
/// at once. A null entry means none.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NoolithConversionHost {
    pub user: *mut c_void,
    /// A step's progress: done of total.
    pub progress: Option<
        unsafe extern "C" fn(user: *mut c_void, step: NoolithStr, done: usize, total: usize),
    >,
    /// Enhances a texture on the graphics card. Returns true with the result set,
    /// or false to leave it to the CPU.
    pub gpu_texture: Option<
        unsafe extern "C" fn(
            user: *mut c_void,
            job: *const NoolithGpuTextureJob,
            result: *mut NoolithGpuTextureResult,
        ) -> bool,
    >,
}

/// The host's table, which its user promises may be called from the converter's
/// threads.
struct ThreadHost(NoolithConversionHost);
// SAFETY: noolith.h asks the host for functions that may be called from the
// converter's threads, and `user` only goes back to them.
unsafe impl Send for ThreadHost {}
// SAFETY: as for `Send`: the host's functions may be called from several
// threads at once.
unsafe impl Sync for ThreadHost {}

/// What to convert.
#[repr(C)]
pub struct NoolithConversionOptions {
    /// `NOOLITH_STEP_*` flags (`NOOLITH_STEP_ALL` for everything).
    pub steps: u32,
    /// Limits models, animations, text and copying to matching game paths ("*" for
    /// all).
    pub pattern: NoolithStr,
    /// Only these levels (none for every level).
    pub levels: *const NoolithStr,
    pub level_count: usize,
    /// Also writes .glb copies of models and level cells.
    pub write_glb: bool,
    /// Upscales textures twice with a subtle sharpen and contrast.
    pub enhance_textures: bool,
    /// The number of threads. 0 uses as many as the machine has.
    pub threads: u32,
}

/// Writes the defaults: every step, every file and level, textures enhanced and
/// no .glb.
///
/// # Safety
/// `options` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_conversion_options_init(options: *mut NoolithConversionOptions) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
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
}

/// A conversion's report.
pub struct NoolithConversionReport {
    report: ConversionReport,
    vfs_warnings: Vec<String>,
}

/// One step's part of a report. It lives for the call.
#[repr(C)]
pub struct NoolithStepReport {
    /// The step's name: "textures", "models" and so on.
    pub name: NoolithStr,
    pub converted: usize,
    pub failed: usize,
    pub bytes_out: u64,
    pub errors: *const NoolithStr,
    pub error_count: usize,
}

pub type NoolithEachStepReport =
    Option<unsafe extern "C" fn(user: *mut c_void, step: *const NoolithStepReport)>;

/// Converts the game in a folder into `out_dir`. Anything that can't be
/// converted is counted and named in its step's report. Returns null, with the
/// reason, if the whole run stops: no such game, or an output or index that
/// can't be written.
///
/// # Safety
/// `install_root` and `out_dir` as [`NoolithStr::bytes`]; `options` is null
/// (the defaults) or readable; `host` is null or readable, with functions
/// callable from other threads.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_convert(
    install_root: NoolithStr,
    out_dir: NoolithStr,
    options: *const NoolithConversionOptions,
    host: *const NoolithConversionHost,
) -> *mut NoolithConversionReport {
    guard(std::ptr::null_mut(), || {
        // SAFETY: the callers keep to the `# Safety` section above: the two
        // paths are readable, and `options` and `host` are null or readable.
        let (root, out_dir, mut o, host) = unsafe {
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
            (
                install_root.path(),
                out_dir.path(),
                o,
                host.as_ref().copied(),
            )
        };
        let install = identify_install(Path::new(&root))
            .ok_or_else(|| format!("{root} isn't a S.T.A.L.K.E.R. game Noolith knows"))?;
        let vfs = Vfs::new(&install)?;
        let host = Arc::new(ThreadHost(host.unwrap_or(NoolithConversionHost {
            user: std::ptr::null_mut(),
            progress: None,
            gpu_texture: None,
        })));
        let progress_host = Arc::clone(&host);
        let progress = move |step: &str, done: usize, total: usize| {
            if let Some(progress) = progress_host.0.progress {
                // A callback can't unwind into the converter, as it is C.
                // SAFETY: one of the host's functions, given its own `user` and arguments that
                // outlive the call.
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
                // SAFETY: one of the host's functions, given its own `user` and arguments that
                // outlive the call.
                unsafe { call(gpu_host.0.user, &j, &mut result) }.then_some(result.result)
            });
            o.gpu_textures = Some(gpu);
        }
        let report = convert_install(&vfs, Path::new(&out_dir), &o)?;
        Ok(Box::into_raw(Box::new(NoolithConversionReport {
            report,
            vfs_warnings: vfs.warnings().to_vec(),
        })))
    })
}

/// # Safety
/// `report` null or a handle from `noolith_convert`, not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_conversion_report_free(report: *mut NoolithConversionReport) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !report.is_null() {
            drop(Box::from_raw(report));
        }
    }
}

/// Returns how long it took, in seconds.
///
/// # Safety
/// `report` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_conversion_report_seconds(
    report: *const NoolithConversionReport,
) -> f64 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0.0, || {
            Ok(report.as_ref().map_or(0.0, |r| r.report.seconds))
        })
    }
}

/// Gives each step that ran to `each`, by name. Returns how many items failed
/// in all.
///
/// # Safety
/// `report` is a live handle or null; `each` is null or callable with `user`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_conversion_report_each_step(
    report: *const NoolithConversionReport,
    each: NoolithEachStepReport,
    user: *mut c_void,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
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
}

/// Gives the run's warnings to `each`: first the file system's own (what it
/// couldn't read of the install), then archived files whose CRC doesn't match,
/// which are read anyway as the game does. Returns how many.
///
/// # Safety
/// `report` is a live handle or null; `each` is null or callable with `user`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_conversion_report_each_warning(
    report: *const NoolithConversionReport,
    each: crate::NoolithEachStr,
    user: *mut c_void,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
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
}
