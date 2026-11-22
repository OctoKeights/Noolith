//! The install-time pipeline: converts everything Noolith needs from one game
//! install. The port of `Converter/NoolithData/src/Conversion.cpp`.
//!
//! The output layout under `<out>` (normally
//! `<Noolith>/ConvertedData/<soc|cs|cop>_<original|ee>/`):
//!
//! ```text
//! manifest.json               game, edition, and per step: converter version,
//!                             complete or not, counts (written first as
//!                             "inProgress", last when the run is over)
//! textures.json, *.ntex       textures (see texture_conversion)
//! models.json, meshes/**.nmesh
//!                             models (see ogf and mesh)
//! animations.json, **.nanim   skeletal animations (see animation)
//! levels/<name>/...           levels (see level)
//! config(s)/**, scripts/**    configs, UI layouts, text and Lua scripts,
//!                             re-encoded as UTF-8
//! sounds/**, spawns/**, ai/** copied unchanged (sound .ogg, spawn and AI
//!                             graphs)
//! levels/<name>/level.(ai|game|spawn|...)
//!                             per-level gameplay data, copied unchanged
//! ```

use crate::animation::{MotionError, XRAY_ANIMATION_FPS, read_motions, write_nanim};
use crate::cpp::f64_to_u64;
use crate::file_io::{WriteError, message, write_file_atomic};
use crate::game_install::{Edition, GameInstall, identify_install};
use crate::json::{json_escape, parse_json, read_text_file, write_index};
use crate::level::{LevelError, list_levels, read_level, write_level};
use crate::mesh::{
    BlendMode, MATERIAL_ADDITIVE, MATERIAL_MODULATE, Mesh, MeshMaterial, write_glb, write_nmesh,
};
use crate::ogf::{BonePhysics, OgfError, OgfModelInfo, read_ogf, read_ogf_physics};
use crate::parallel::{parallel_map, thread_count};
use crate::paths::{path_from_utf8, path_to_utf8, slashes, wildcard_match};
use crate::text::{format_g, game_to_utf8, to_utf8};
use crate::texture_conversion::{TextureConversionOptions, TextureError, convert_textures};
use crate::texture_enhance::GpuTextureFn;
use crate::vfs::{Vfs, VfsError, VfsFile};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt::{self, Display, Write};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{self, AtomicUsize};
use std::sync::{Arc, Mutex, PoisonError};

/// Why a file, a step or the whole conversion failed. The messages are those of
/// what failed.
#[derive(Debug)]
pub enum ConvertError {
    /// A file could not be read from the install.
    Vfs(VfsError),
    Ogf(OgfError),
    Motion(MotionError),
    Level(LevelError),
    Texture(TextureError),
    /// A converted file, an index or the manifest could not be written.
    Write(WriteError),
    /// The output folder could not be made.
    CreateFolder {
        path: PathBuf,
        source: io::Error,
    },
}

impl Display for ConvertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConvertError::Vfs(error) => error.fmt(f),
            ConvertError::Ogf(error) => error.fmt(f),
            ConvertError::Motion(error) => error.fmt(f),
            ConvertError::Level(error) => error.fmt(f),
            ConvertError::Texture(error) => error.fmt(f),
            ConvertError::Write(error) => error.fmt(f),
            ConvertError::CreateFolder { path, source } => {
                write!(f, "{}: {}", path_to_utf8(path), message(source))
            }
        }
    }
}

impl std::error::Error for ConvertError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ConvertError::Vfs(error) => Some(error),
            ConvertError::Ogf(error) => Some(error),
            ConvertError::Motion(error) => Some(error),
            ConvertError::Level(error) => Some(error),
            ConvertError::Texture(error) => Some(error),
            ConvertError::Write(error) => Some(error),
            ConvertError::CreateFolder { source, .. } => Some(source),
        }
    }
}

macro_rules! convert_error_from {
    ($($error:ident => $variant:ident),* $(,)?) => {
        $(impl From<$error> for ConvertError {
            fn from(error: $error) -> ConvertError {
                ConvertError::$variant(error)
            }
        })*
    };
}

convert_error_from! {
    VfsError => Vfs,
    OgfError => Ogf,
    MotionError => Motion,
    LevelError => Level,
    TextureError => Texture,
    WriteError => Write,
}

/// For the callers that still report errors as text.
impl From<ConvertError> for String {
    fn from(error: ConvertError) -> String {
        error.to_string()
    }
}

/// A file or level that could not be converted, as its step's report names it:
/// "name: reason".
struct ItemError {
    name: String,
    error: ConvertError,
}

impl Display for ItemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.name, self.error)
    }
}

/// Returns a function that names a failure after `name`.
fn named(name: &str) -> impl FnOnce(ConvertError) -> ItemError + '_ {
    move |error| ItemError {
        name: name.to_string(),
        error,
    }
}

pub const CONVERTER_VERSION: &str = "0.4.3";
/// The physics.json layout version. The Unreal side converts the physics step
/// again when it is older.
pub const PHYSICS_VERSION: i32 = 1;

// The conversion's steps, as bits of [`ConversionOptions::steps`].
pub const STEP_TEXTURES: u32 = 1 << 0;
pub const STEP_MODELS: u32 = 1 << 1;
pub const STEP_ANIMATIONS: u32 = 1 << 2;
pub const STEP_LEVELS: u32 = 1 << 3;
pub const STEP_TEXT: u32 = 1 << 4;
pub const STEP_COPY: u32 = 1 << 5;
/// The skeletons' bone shapes, joints and masses (physics.json).
pub const STEP_PHYSICS: u32 = 1 << 6;
pub const STEP_ALL: u32 = 0xFFFF_FFFF;
/// The steps a game's data needs before it is usable.
pub const STEP_REQUIRED: u32 = STEP_TEXTURES
    | STEP_MODELS
    | STEP_ANIMATIONS
    | STEP_PHYSICS
    | STEP_LEVELS
    | STEP_TEXT
    | STEP_COPY;

struct StepInfo {
    step: u32,
    name: &'static str,
    minimum_version: &'static str,
}

const STEPS: [StepInfo; 7] = [
    StepInfo {
        step: STEP_TEXTURES,
        name: "textures",
        minimum_version: "0.4.0",
    },
    // 0.4.1: blend modes from the table of the games' shaders.
    StepInfo {
        step: STEP_MODELS,
        name: "models",
        minimum_version: "0.4.1",
    },
    StepInfo {
        step: STEP_ANIMATIONS,
        name: "animations",
        minimum_version: "0.4.0",
    },
    StepInfo {
        step: STEP_PHYSICS,
        name: "physics",
        minimum_version: "0.4.0",
    },
    // 0.4.1: blend modes from the table of the games' shaders.
    StepInfo {
        step: STEP_LEVELS,
        name: "levels",
        minimum_version: "0.4.1",
    },
    StepInfo {
        step: STEP_TEXT,
        name: "text",
        minimum_version: "0.4.0",
    },
    // 0.4.2: the UI fonts' character tables (textures\ui\*.ini). 0.4.3: game.graph.
    StepInfo {
        step: STEP_COPY,
        name: "copy",
        minimum_version: "0.4.3",
    },
];

const MANIFEST_VERSION: i32 = 2;

/// Returns the step's name in manifest.json and on the command line
/// ("textures", ...).
pub fn step_name(step: u32) -> Option<&'static str> {
    STEPS
        .iter()
        .find(|info| info.step == step)
        .map(|info| info.name)
}

/// Returns the step for a name, or 0.
pub fn step_from_name(name: &str) -> u32 {
    STEPS
        .iter()
        .find(|info| info.name == name)
        .map_or(0, |info| info.step)
}

/// Returns the oldest converter version whose output of a step this version
/// still uses as it is. A step's entry is raised when the step's output
/// changes, so that only that step is out of date afterwards.
pub fn step_minimum_version(step: u32) -> &'static str {
    STEPS
        .iter()
        .find(|info| info.step == step)
        .map_or(CONVERTER_VERSION, |info| info.minimum_version)
}

/// What `progress` is called with: the step's name, the items done, and how
/// many there are.
pub type ConversionProgress<'a> = dyn Fn(&str, usize, usize) + Sync + 'a;

pub struct ConversionOptions<'a> {
    pub steps: u32,
    /// Limits models, animations, text and copies to matching game paths.
    pub pattern: String,
    /// Empty for every level.
    pub levels: Vec<String>,
    /// Also writes .glb copies of models and level cells.
    pub write_glb: bool,
    /// A 2x upscale with a subtle sharpening and contrast on textures (see
    /// [`crate::texture_enhance`]).
    pub enhance_textures: bool,
    /// Optionally does that on the graphics card.
    pub gpu_textures: Option<Arc<GpuTextureFn>>,
    pub threads: usize,
    pub progress: Option<&'a ConversionProgress<'a>>,
}

impl Default for ConversionOptions<'_> {
    fn default() -> Self {
        ConversionOptions {
            steps: STEP_ALL,
            pattern: "*".to_string(),
            levels: Vec::new(),
            write_glb: false,
            enhance_textures: true,
            gpu_textures: None,
            threads: 0,
            progress: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepReport {
    pub converted: usize,
    pub failed: usize,
    pub bytes_out: u64,
    pub errors: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConversionReport {
    /// Such as "textures" or "models".
    pub steps: BTreeMap<String, StepReport>,
    /// Such as archive files whose CRC doesn't match (read anyway, as the game
    /// does).
    pub warnings: Vec<String>,
    pub seconds: f64,
}

/// The state of converted data (`<out>/manifest.json`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DataState {
    /// Never converted, or no step finished.
    #[default]
    Missing,
    /// A required step is missing, was limited to some files or levels, was
    /// interrupted, or was made by a converter older than [`step_minimum_version`].
    Outdated,
    Current,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataStatus {
    pub state: DataState,
    /// The required steps that need converting again.
    pub outdated_steps: u32,
    /// The version that made the data, when it is complete.
    pub converter: String,
    /// True if a step was converted from the install as it was before a change.
    pub source_changed: bool,
}

impl Default for DataStatus {
    fn default() -> Self {
        DataStatus {
            state: DataState::Missing,
            outdated_steps: STEP_REQUIRED,
            converter: String::new(),
            source_changed: false,
        }
    }
}

fn replace_extension(path: &str, ext: &str) -> String {
    let dot = path.rfind('.');
    let slash = path.rfind(['\\', '/']);
    match (dot, slash) {
        (None, _) => format!("{path}{ext}"),
        (Some(dot), Some(slash)) if dot < slash => format!("{path}{ext}"),
        (Some(dot), _) => format!("{}{ext}", &path[..dot]),
    }
}

/// Writes a number as a C++ stream writes a float or a double.
fn number(value: f64) -> String {
    format_g(value, 6)
}

fn matching<'a>(vfs: &'a Vfs, patterns: &[&str], filter: &str) -> Vec<&'a VfsFile> {
    vfs.files()
        .iter()
        .filter(|(path, _)| {
            wildcard_match(filter, path)
                && patterns.iter().any(|pattern| wildcard_match(pattern, path))
        })
        .map(|(_, file)| file)
        .collect()
}

fn all_files(options: &ConversionOptions) -> bool {
    options.pattern == "*"
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A file's entry in its step's index: its key and its JSON.
type IndexEntry = (String, String);

/// Runs `work(i)` for i in `0..count` on `threads` threads (0 for one per
/// core), counting the items converted (with the bytes they made) and those
/// that fail (with why). Returns the index entries of the items that made one,
/// by key.
fn parallel<E, F>(
    count: usize,
    threads: usize,
    step: &str,
    options: &ConversionOptions,
    report: &mut StepReport,
    work: F,
) -> BTreeMap<String, String>
where
    E: Display,
    F: Fn(usize) -> Result<(u64, Option<IndexEntry>), E> + Sync,
{
    let done = AtomicUsize::new(0);
    let shared = Mutex::new(std::mem::take(report));
    // Nothing a worker gives back stops the others.
    let entries = parallel_map(count, threads, |i| {
        let entry = match work(i) {
            Ok((bytes, entry)) => {
                let mut report = lock(&shared);
                report.converted += 1;
                report.bytes_out += bytes;
                entry
            }
            Err(error) => {
                let mut report = lock(&shared);
                report.failed += 1;
                report.errors.push(error.to_string());
                None
            }
        };
        let n = done.fetch_add(1, atomic::Ordering::SeqCst) + 1;
        if let Some(progress) = options.progress {
            let _lock = lock(&shared);
            progress(step, n, count);
        }
        entry
    });
    *report = shared.into_inner().unwrap_or_else(PoisonError::into_inner);
    report.errors.sort();
    entries
        .into_iter()
        .flatten()
        .filter(|(key, _)| !key.is_empty())
        .collect()
}

fn blend_name(m: &MeshMaterial) -> &'static str {
    if m.blend == BlendMode::Masked {
        return "masked";
    }
    if m.blend == BlendMode::Translucent {
        return if m.flags & MATERIAL_ADDITIVE != 0 {
            "additive"
        } else if m.flags & MATERIAL_MODULATE != 0 {
            "modulate"
        } else {
            "translucent"
        };
    }
    "opaque"
}

// ---- manifest.json ----

/// Orders two versions ("0.4.1"), part by part, a missing part counting as 0
/// and anything but digits in a part as nothing.
fn compare_versions(a: &str, b: &str) -> Ordering {
    let part = |text: &str| {
        text.bytes().fold(0u64, |x, c| {
            let digit = if c.is_ascii_digit() {
                u64::from(c - b'0')
            } else {
                0
            };
            x.wrapping_mul(10).wrapping_add(digit)
        })
    };
    let (mut ours, mut theirs) = (a.split('.').map(part), b.split('.').map(part));
    loop {
        match (ours.next(), theirs.next()) {
            (None, None) => return Ordering::Equal,
            (x, y) => match x.unwrap_or(0).cmp(&y.unwrap_or(0)) {
                Ordering::Equal => {}
                different => return different,
            },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ManifestStep {
    /// The version that ran the step.
    converter: String,
    /// True for every file and level, not limited to a pattern or some levels.
    complete: bool,
    /// The install's source fingerprint it was converted from (empty for from
    /// before fingerprints).
    source: String,
    converted: u64,
    failed: u64,
    bytes: u64,
}

type ManifestSteps = BTreeMap<String, ManifestStep>;

/// Returns the steps recorded in `<out_root>/manifest.json`, and whether there
/// is such a file. Returns nothing if there is none, or it can't be read.
fn read_manifest_steps(out_root: &Path) -> (ManifestSteps, bool) {
    let mut steps = ManifestSteps::new();
    let text = read_text_file(&out_root.join("manifest.json"));
    if text.is_empty() {
        return (steps, false);
    }
    let Some(root) = parse_json(&text) else {
        return (steps, true);
    };
    if !root.is_object() || root.string_or("format", "") != "noolith-converted-data" {
        return (steps, true);
    }
    let Some(list) = root.find("steps").filter(|list| list.is_object()) else {
        return (steps, true);
    };
    // Version 1 (no "manifestVersion") has one "converter" for the run, which
    // converted the steps it lists.
    let per_step = root.number_or("manifestVersion", 1.0) >= 2.0;
    let run_version = root.string_or("converter", "");
    for (name, entry) in list.members() {
        if !entry.is_object() || step_from_name(name) == 0 {
            continue;
        }
        let step = ManifestStep {
            converter: if per_step {
                entry.string_or("converter", "")
            } else {
                run_version.clone()
            },
            complete: if per_step {
                entry.bool_or("complete", false)
            } else {
                true
            },
            source: entry.string_or("sourceFingerprint", ""),
            converted: f64_to_u64(entry.number_or("converted", 0.0)),
            failed: f64_to_u64(entry.number_or("failed", 0.0)),
            bytes: f64_to_u64(entry.number_or("bytes", 0.0)),
        };
        steps.insert(name.clone(), step);
    }
    (steps, true)
}

/// Returns whether a step was converted from the install as it was before a
/// change: both fingerprints are known and different.
fn source_differs(step: &ManifestStep, source_fingerprint: &str) -> bool {
    !source_fingerprint.is_empty() && !step.source.is_empty() && step.source != source_fingerprint
}

/// Returns the required steps that aren't recorded as complete at a version
/// this converter accepts, from the install as it is now (`source_fingerprint`;
/// empty for not compared), and whether one was converted from the install as
/// it was before a change.
fn outdated_steps(steps: &ManifestSteps, source_fingerprint: &str) -> (u32, bool) {
    let mut outdated = 0;
    let mut source_changed = false;
    for info in &STEPS {
        match steps.get(info.name) {
            Some(step)
                if step.complete
                    && compare_versions(&step.converter, info.minimum_version).is_ge()
                    && compare_versions(&step.converter, CONVERTER_VERSION).is_le() =>
            {
                if source_differs(step, source_fingerprint) {
                    outdated |= info.step;
                    if info.step & STEP_REQUIRED != 0 {
                        source_changed = true;
                    }
                }
            }
            _ => outdated |= info.step,
        }
    }
    (outdated & STEP_REQUIRED, source_changed)
}

fn write_manifest(
    out_root: &Path,
    vfs: &Vfs,
    steps: &ManifestSteps,
    source_fingerprint: &str,
    in_progress: bool,
    seconds: f64,
) -> Result<(), WriteError> {
    let g = vfs.install();
    let current = !in_progress && outdated_steps(steps, source_fingerprint).0 == 0;
    // Writing to a String can't fail.
    let mut json = format!(
        "{{\n  \"format\": \"noolith-converted-data\",\n  \"manifestVersion\": {MANIFEST_VERSION},\n"
    );
    // Only complete, current data names a converter (older builds compare just
    // this).
    if current {
        let _ = writeln!(json, "  \"converter\": \"{CONVERTER_VERSION}\",");
    }
    let edition = if g.edition == Edition::Enhanced {
        "enhanced"
    } else {
        "original"
    };
    let _ = write!(
        json,
        "  \"inProgress\": {in_progress},\n  \"game\": \"{}\",\n  \"edition\": \"{edition}\",\n  \"patch\": \"{}\",\n  \"store\": \"{}\",\n  \"source\": \"{}\",\n  \"seconds\": {},\n  \"steps\": {{",
        g.game.short(),
        json_escape(&g.patch),
        g.store.as_str(),
        json_escape(&path_to_utf8(&g.root)),
        number(seconds)
    );
    for (i, (name, s)) in steps.iter().enumerate() {
        let separator = if i == 0 { "\n" } else { ",\n" };
        let _ = write!(
            json,
            "{separator}    \"{name}\": {{\"converter\": \"{}\", \"complete\": {}",
            json_escape(&s.converter),
            s.complete
        );
        if !s.source.is_empty() {
            let _ = write!(
                json,
                ", \"sourceFingerprint\": \"{}\"",
                json_escape(&s.source)
            );
        }
        let _ = write!(
            json,
            ", \"converted\": {}, \"failed\": {}, \"bytes\": {}}}",
            s.converted, s.failed, s.bytes
        );
    }
    json += "\n  }\n}\n";
    write_file_atomic(&out_root.join("manifest.json"), json.as_bytes())
}

/// Reads `<out_root>/manifest.json`. Manifests from before per-step versions
/// (no "manifestVersion") count each step they list as made by their
/// "converter", completely.
///
/// `source_fingerprint` is the install's [`Vfs::source_fingerprint`] now, or
/// empty not to compare. Each step records the fingerprint it was converted
/// from, and one that differs makes the step outdated (a patch or a mod changed
/// the game's files). Steps recorded before fingerprints existed are taken as
/// converted from the install as it is.
pub fn read_data_status(out_root: &Path, source_fingerprint: &str) -> DataStatus {
    let mut status = DataStatus::default();
    let (steps, found) = read_manifest_steps(out_root);
    (status.outdated_steps, status.source_changed) = outdated_steps(&steps, source_fingerprint);
    status.state = if !found || steps.is_empty() {
        DataState::Missing
    } else if status.outdated_steps != 0 {
        DataState::Outdated
    } else {
        DataState::Current
    };
    if status.state == DataState::Current {
        // The version that made it: the newest step (they are all accepted by this
        // version).
        for (name, s) in &steps {
            if step_from_name(name) & STEP_REQUIRED != 0
                && (status.converter.is_empty()
                    || compare_versions(&s.converter, &status.converter).is_gt())
            {
                status.converter = s.converter.clone();
            }
        }
    }
    status
}

/// Returns the install that `<out_root>/manifest.json` says the data was
/// converted from ("source"), if that folder is still a recognised install.
pub fn converted_from(out_root: &Path) -> Option<GameInstall> {
    let root = parse_json(&read_text_file(&out_root.join("manifest.json")))?;
    if !root.is_object() || root.string_or("format", "") != "noolith-converted-data" {
        return None;
    }
    let source = root.string_or("source", "");
    if source.is_empty() {
        return None;
    }
    identify_install(Path::new(&source))
}

/// Returns a model's entry in models.json.
fn model_entry(rel: &str, mesh: &Mesh, info: &OgfModelInfo) -> String {
    // Writing to a String can't fail.
    let mut j = format!(
        "{{\"file\": \"{}.nmesh\", \"type\": {}, \"vertices\": {}, \"triangles\": {}, \"bones\": {}, \"skinned\": {}",
        json_escape(&game_to_utf8(rel)),
        info.kind.0,
        mesh.vertices.len(),
        mesh.triangle_count(),
        mesh.bones.len(),
        !mesh.skin.is_empty()
    );
    if !info.motion_refs.is_empty() {
        let _ = write!(
            j,
            ", \"motions\": \"{}\"",
            json_escape(&game_to_utf8(&slashes(&info.motion_refs)))
        );
    }
    j += ", \"materials\": [";
    for (m, material) in mesh.materials.iter().enumerate() {
        let _ = write!(
            j,
            "{}{{\"shader\": \"{}\", \"textures\": \"{}\", \"blend\": \"{}\"}}",
            if m != 0 { ", " } else { "" },
            json_escape(&game_to_utf8(&slashes(&material.shader))),
            json_escape(&game_to_utf8(&material.textures)),
            blend_name(material)
        );
    }
    j += "]";
    if !info.user_data.is_empty() {
        let _ = write!(
            j,
            ", \"userData\": \"{}\"",
            json_escape(&game_to_utf8(&info.user_data))
        );
    }
    j += "}";
    j
}

fn convert_model_bytes(
    raw: &[u8],
    f: &VfsFile,
    out_root: &Path,
    options: &ConversionOptions,
) -> Result<(u64, Option<IndexEntry>), ConvertError> {
    let (mesh, info) = read_ogf(raw)?;
    let rel = slashes(&replace_extension(&f.path, ""));
    let nmesh = write_nmesh(&mesh);
    write_file_atomic(
        &out_root.join(path_from_utf8(&format!("{rel}.nmesh"))),
        &nmesh,
    )?;
    let mut bytes = nmesh.len() as u64;
    if options.write_glb {
        let glb = write_glb(&mesh);
        write_file_atomic(&out_root.join(path_from_utf8(&format!("{rel}.glb"))), &glb)?;
        bytes += glb.len() as u64;
    }
    let entry = model_entry(&rel, &mesh, &info);
    Ok((bytes, Some((game_to_utf8(&rel), entry))))
}

/// Converts a model to .nmesh (and .glb, if asked), and returns the bytes
/// written and its index entry.
fn convert_model(
    vfs: &Vfs,
    f: &VfsFile,
    out_root: &Path,
    options: &ConversionOptions,
) -> Result<(u64, Option<IndexEntry>), ConvertError> {
    let raw = vfs.read(f)?;
    convert_model_bytes(&raw, f, out_root, options)
}

pub fn convert_models(
    vfs: &Vfs,
    out_root: &Path,
    options: &ConversionOptions,
) -> Result<StepReport, ConvertError> {
    let mut report = StepReport::default();
    // Level-embedded models (breakables) are converted too. They live under
    // levels\<name>\meshes.
    let files = matching(
        vfs,
        &["meshes\\*.ogf", "levels\\*\\meshes\\*.ogf"],
        &options.pattern,
    );
    let entries = parallel(
        files.len(),
        options.threads,
        "models",
        options,
        &mut report,
        |i| convert_model(vfs, files[i], out_root, options).map_err(named(&files[i].path)),
    );
    write_index(
        &out_root.join("models.json"),
        "noolith-models",
        1.0,
        "",
        "models",
        entries,
        !all_files(options),
    )?;
    Ok(report)
}

/// Converts a motion set to .nanim, and returns the bytes written and its index
/// entry.
fn convert_animation(
    vfs: &Vfs,
    f: &VfsFile,
    out_root: &Path,
) -> Result<(u64, Option<IndexEntry>), ConvertError> {
    let set = read_motions(&vfs.read(f)?)?;
    let rel = slashes(&replace_extension(&f.path, ""));
    let data = write_nanim(&set);
    write_file_atomic(
        &out_root.join(path_from_utf8(&format!("{rel}.nanim"))),
        &data,
    )?;
    let motions: Vec<String> = set
        .motions
        .iter()
        .map(|motion| format!("\"{}\"", json_escape(&game_to_utf8(&motion.name))))
        .collect();
    let entry = format!(
        "{{\"file\": \"{}.nanim\", \"tracks\": {}, \"motions\": [{}]}}",
        json_escape(&game_to_utf8(&rel)),
        set.tracks.len(),
        motions.join(", ")
    );
    Ok((data.len() as u64, Some((game_to_utf8(&rel), entry))))
}

pub fn convert_animations(
    vfs: &Vfs,
    out_root: &Path,
    options: &ConversionOptions,
) -> Result<StepReport, ConvertError> {
    let mut report = StepReport::default();
    let files = matching(vfs, &["meshes\\*.omf"], &options.pattern);
    let entries = parallel(
        files.len(),
        options.threads,
        "animations",
        options,
        &mut report,
        |i| convert_animation(vfs, files[i], out_root).map_err(named(&files[i].path)),
    );
    let fps = format!("  \"fps\": {},\n", number(f64::from(XRAY_ANIMATION_FPS)));
    write_index(
        &out_root.join("animations.json"),
        "noolith-animations",
        2.0,
        &fps,
        "sets",
        entries,
        !all_files(options),
    )?;
    Ok(report)
}

/// A number for physics.json, which has no NaN or infinity: those are 0.
fn finite(v: f32) -> String {
    number(f64::from(if v.is_finite() { v } else { 0.0 }))
}

/// A list of numbers for physics.json.
fn finite_list(v: &[f32]) -> String {
    let numbers: Vec<String> = v.iter().map(|&v| finite(v)).collect();
    format!("[{}]", numbers.join(", "))
}

/// Returns a bone's entry in physics.json: its names and material, its shape
/// (a box, sphere or cylinder), its joint and its mass.
fn bone_physics_entry(p: &BonePhysics) -> String {
    // Writing to a String can't fail.
    let mut j = format!(
        "{{\"name\": \"{}\", \"parent\": \"{}\", \"material\": \"{}\", \"shape\": {}, \"shapeFlags\": {}",
        json_escape(&game_to_utf8(&p.name)),
        json_escape(&game_to_utf8(&p.parent)),
        json_escape(&game_to_utf8(&slashes(&p.material))),
        p.shape_type,
        p.shape_flags
    );
    match p.shape_type {
        1 => {
            let _ = write!(
                j,
                ", \"box\": {{\"rotation\": {}, \"center\": {}, \"half\": {}}}",
                finite_list(&p.box_rotation),
                finite_list(&p.box_center),
                finite_list(&p.box_half)
            );
        }
        2 => {
            let _ = write!(
                j,
                ", \"sphere\": {{\"center\": {}, \"radius\": {}}}",
                finite_list(&p.sphere_center),
                finite(p.sphere_radius)
            );
        }
        3 => {
            let _ = write!(
                j,
                ", \"cylinder\": {{\"center\": {}, \"direction\": {}, \"height\": {}, \"radius\": {}}}",
                finite_list(&p.cylinder_center),
                finite_list(&p.cylinder_direction),
                finite(p.cylinder_height),
                finite(p.cylinder_radius)
            );
        }
        _ => {}
    }
    let limits: Vec<String> = p.limits.iter().map(|limit| finite_list(limit)).collect();
    let _ = write!(
        j,
        ", \"joint\": {}, \"limits\": [{}]",
        p.joint_type,
        limits.join(", ")
    );
    let _ = write!(
        j,
        ", \"spring\": {}, \"damping\": {}, \"ikFlags\": {}, \"breakForce\": {}, \"breakTorque\": {}, \"friction\": {}, \"mass\": {}, \"centerOfMass\": {}}}",
        finite(p.spring),
        finite(p.damping),
        p.ik_flags,
        finite(p.break_force),
        finite(p.break_torque),
        finite(p.friction),
        finite(p.mass),
        finite_list(&p.center_of_mass)
    );
    j
}

fn convert_physics_bytes(
    data: &[u8],
    f: &VfsFile,
) -> Result<(u64, Option<IndexEntry>), ConvertError> {
    let bones = read_ogf_physics(data)?;
    if bones.is_empty() {
        return Ok((data.len() as u64, None));
    }
    let entries: Vec<String> = bones
        .iter()
        .map(|bone| format!("\n      {}", bone_physics_entry(bone)))
        .collect();
    let key = game_to_utf8(&slashes(&replace_extension(&f.path, "")));
    Ok((
        data.len() as u64,
        Some((key, format!("[{}]", entries.join(",")))),
    ))
}

/// Reads a model's bones' physics, and returns the bytes read and its index
/// entry (none for a model without a skeleton).
fn convert_model_physics(
    vfs: &Vfs,
    f: &VfsFile,
) -> Result<(u64, Option<IndexEntry>), ConvertError> {
    let data = vfs.read(f)?;
    convert_physics_bytes(&data, f)
}

fn record_outcome(
    report: &mut StepReport,
    outcome: Result<(u64, Option<IndexEntry>), String>,
) -> Option<IndexEntry> {
    match outcome {
        Ok((bytes, entry)) => {
            report.converted += 1;
            report.bytes_out += bytes;
            entry
        }
        Err(error) => {
            report.failed += 1;
            report.errors.push(error);
            None
        }
    }
}

/// Converts models and their physics in a single pass over the `.ogf` files so
/// each archive entry is read and decompressed once.
fn convert_models_and_physics(
    vfs: &Vfs,
    out_root: &Path,
    options: &ConversionOptions,
) -> Result<(StepReport, StepReport), ConvertError> {
    let files = matching(
        vfs,
        &["meshes\\*.ogf", "levels\\*\\meshes\\*.ogf"],
        &options.pattern,
    );
    let done = AtomicUsize::new(0);
    let shared = Mutex::new((StepReport::default(), StepReport::default()));
    let pairs = parallel_map(files.len(), options.threads, |i| {
        let f = files[i];
        let fail = |e: ConvertError| format!("{}: {e}", f.path);
        let (model_res, phys_res) = match vfs.read(f) {
            Ok(raw) => (
                convert_model_bytes(&raw, f, out_root, options).map_err(fail),
                convert_physics_bytes(&raw, f).map_err(fail),
            ),
            Err(error) => {
                let text = format!("{}: {error}", f.path);
                (Err(text.clone()), Err(text))
            }
        };
        let mut reports = lock(&shared);
        let m = record_outcome(&mut reports.0, model_res);
        let p = record_outcome(&mut reports.1, phys_res);
        let n = done.fetch_add(1, atomic::Ordering::SeqCst) + 1;
        if let Some(progress) = options.progress {
            progress("models", n, files.len());
        }
        (m, p)
    });
    let (mut models_report, mut physics_report) =
        shared.into_inner().unwrap_or_else(PoisonError::into_inner);
    models_report.errors.sort();
    physics_report.errors.sort();
    let mut model_entries = BTreeMap::new();
    let mut physics_entries = BTreeMap::new();
    for (m, p) in pairs {
        if let Some((k, v)) = m.filter(|(k, _)| !k.is_empty()) {
            model_entries.insert(k, v);
        }
        if let Some((k, v)) = p.filter(|(k, _)| !k.is_empty()) {
            physics_entries.insert(k, v);
        }
    }
    let merge = !all_files(options);
    write_index(
        &out_root.join("models.json"),
        "noolith-models",
        1.0,
        "",
        "models",
        model_entries,
        merge,
    )?;
    write_index(
        &out_root.join("physics.json"),
        "noolith-physics",
        f64::from(PHYSICS_VERSION),
        "",
        "models",
        physics_entries,
        merge,
    )?;
    Ok((models_report, physics_report))
}

/// Writes physics.json: for every skeleton model, its bones' shapes, joints and
/// masses. X-Ray builds a model's physics shell from these (loose props, doors,
/// hanging lamps, bodies).
pub fn convert_physics(
    vfs: &Vfs,
    out_root: &Path,
    options: &ConversionOptions,
) -> Result<StepReport, ConvertError> {
    let mut report = StepReport::default();
    let files = matching(
        vfs,
        &["meshes\\*.ogf", "levels\\*\\meshes\\*.ogf"],
        &options.pattern,
    );
    let entries = parallel(
        files.len(),
        options.threads,
        "physics",
        options,
        &mut report,
        |i| convert_model_physics(vfs, files[i]).map_err(named(&files[i].path)),
    );
    write_index(
        &out_root.join("physics.json"),
        "noolith-physics",
        f64::from(PHYSICS_VERSION),
        "",
        "models",
        entries,
        !all_files(options),
    )?;
    Ok(report)
}

pub fn convert_levels(
    vfs: &Vfs,
    out_root: &Path,
    options: &ConversionOptions,
) -> Result<StepReport, ConvertError> {
    let mut report = StepReport::default();
    let names = if options.levels.is_empty() {
        list_levels(vfs)
    } else {
        options.levels.clone()
    };
    // Each level holds its geometry in memory while it's built (a few GB for the
    // biggest ones), so at most two are converted at once. They share the cores for
    // their own encoding work.
    let cores = thread_count(options.threads);
    let at_once = cores.min(2);
    let per_level = (cores / at_once).max(1);
    let warnings: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let convert = |name: &str| -> Result<(u64, Option<IndexEntry>), ConvertError> {
        let level = read_level(vfs, name, 10000.0, per_level)?;
        let written = write_level(&level, out_root, options.write_glb, per_level)?;
        lock(&warnings).extend(
            level
                .warnings
                .iter()
                .map(|warning| format!("{name}: {warning}")),
        );
        Ok((written.bytes, None))
    };
    parallel(names.len(), at_once, "levels", options, &mut report, |i| {
        convert(&names[i]).map_err(named(&names[i]))
    });
    let mut warnings = warnings
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    warnings.sort();
    report.errors.extend(warnings);
    Ok(report)
}

/// Copies a text file as UTF-8 (a file that isn't text as it is), and returns
/// the bytes written.
fn convert_text_file(vfs: &Vfs, f: &VfsFile, out_root: &Path) -> Result<u64, ConvertError> {
    let raw = vfs.read(f)?;
    // The extension as the system's paths have it: where a backslash is not a
    // separator, the whole game path is one name.
    let ext = path_from_utf8(&f.path)
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy().to_ascii_lowercase()))
        .unwrap_or_default();
    let is_text = matches!(ext.as_str(), ".ltx" | ".xml" | ".script" | ".txt" | ".lua");
    let out = out_root.join(path_from_utf8(&slashes(&f.path)));
    if !is_text {
        write_file_atomic(&out, &raw)?;
        return Ok(raw.len() as u64);
    }
    let mut text = to_utf8(&raw);
    if ext == ".xml" {
        // The XML declaration still says windows-1251 in the originals.
        const OLD: &[u8] = b"encoding=\"windows-1251\"";
        let head = text.as_bytes()[..text.len().min(200)].to_ascii_lowercase();
        if let Some(pos) = head.windows(OLD.len()).position(|window| window == OLD) {
            text.replace_range(pos..pos + OLD.len(), "encoding=\"utf-8\"");
        }
    }
    write_file_atomic(&out, text.as_bytes())?;
    Ok(text.len() as u64)
}

pub fn convert_text(
    vfs: &Vfs,
    out_root: &Path,
    options: &ConversionOptions,
) -> Result<StepReport, ConvertError> {
    let mut report = StepReport::default();
    let files = matching(
        vfs,
        &["config\\*", "configs\\*", "scripts\\*"],
        &options.pattern,
    );
    parallel(
        files.len(),
        options.threads,
        "text",
        options,
        &mut report,
        |i| convert_text_file(vfs, files[i], out_root).map(|bytes| (bytes, None)),
    );
    Ok(report)
}

/// The game files copied as they are: the graphs, spawns, sounds, videos and
/// level data the game reads at run time.
const RAW_FILES: [&str; 24] = [
    "game.graph",
    "sounds\\*",
    "spawns\\*",
    "ai\\*",
    "anims\\*",
    "*.ogm",
    "*.mp4",
    "*.xr",
    "textures\\ui\\*.ini",
    "levels\\*\\level.ai",
    "levels\\*\\level.game",
    "levels\\*\\level.spawn",
    "levels\\*\\level.gct",
    "levels\\*\\level.graph",
    "levels\\*\\level.ltx",
    "levels\\*\\level.ps_static",
    "levels\\*\\level.snd_static",
    "levels\\*\\level.env_mod",
    "levels\\*\\level.snd_env",
    "levels\\*\\level.fog_vol",
    "levels\\*\\level.details",
    "levels\\*\\level.hom",
    "levels\\*\\level.som",
    "levels\\*\\level_rs.spawn",
];

pub fn copy_raw(
    vfs: &Vfs,
    out_root: &Path,
    options: &ConversionOptions,
) -> Result<StepReport, ConvertError> {
    let mut report = StepReport::default();
    let files = matching(vfs, &RAW_FILES, &options.pattern);
    let copy = |f: &VfsFile| -> Result<(u64, Option<IndexEntry>), ConvertError> {
        let raw = vfs.read(f)?;
        write_file_atomic(&out_root.join(path_from_utf8(&slashes(&f.path))), &raw)?;
        Ok((raw.len() as u64, None))
    };
    parallel(
        files.len(),
        options.threads,
        "copy",
        options,
        &mut report,
        |i| copy(files[i]),
    );
    Ok(report)
}

/// Runs the chosen steps. manifest.json keeps the other steps' entries from
/// earlier runs, so data only counts as current once every required step has
/// run completely at this version. Runs limited to a pattern or to some levels
/// merge their entries into the existing models.json, textures.json,
/// animations.json and physics.json.
///
/// A file or a level that cannot be converted is counted and named in its
/// step's report. What stops the whole run (the output folder or an index that
/// cannot be written) is the error.
pub fn convert_install(
    vfs: &Vfs,
    out_root: &Path,
    options: &ConversionOptions,
) -> Result<ConversionReport, ConvertError> {
    let start = std::time::Instant::now();
    std::fs::create_dir_all(out_root).map_err(|source| ConvertError::CreateFolder {
        path: out_root.to_path_buf(),
        source,
    })?;
    let mut run = ConversionRun::start(vfs, out_root, options)?;
    if options.steps & STEP_TEXTURES != 0 {
        let textures = convert_texture_step(vfs, out_root, options)?;
        run.record(STEP_TEXTURES, textures)?;
    }
    let both_ogf = (options.steps & (STEP_MODELS | STEP_PHYSICS)) == (STEP_MODELS | STEP_PHYSICS);
    let mut pending_physics = None;
    if both_ogf {
        let (models, physics) = convert_models_and_physics(vfs, out_root, options)?;
        run.record(STEP_MODELS, models)?;
        pending_physics = Some(physics);
    }
    type Step = fn(&Vfs, &Path, &ConversionOptions) -> Result<StepReport, ConvertError>;
    let steps: [(u32, Step); 6] = [
        (STEP_MODELS, convert_models),
        (STEP_ANIMATIONS, convert_animations),
        (STEP_PHYSICS, convert_physics),
        (STEP_LEVELS, convert_levels),
        (STEP_TEXT, convert_text),
        (STEP_COPY, copy_raw),
    ];
    for (step, convert) in steps {
        if both_ogf && step == STEP_MODELS {
            continue;
        }
        if step == STEP_PHYSICS
            && let Some(physics) = pending_physics.take()
        {
            run.record(STEP_PHYSICS, physics)?;
            continue;
        }
        if options.steps & step != 0 {
            run.record(step, convert(vfs, out_root, options)?)?;
        }
    }
    run.report.warnings = vfs.crc_mismatches();
    run.report.seconds = start.elapsed().as_secs_f64();
    run.finish()?;
    Ok(run.report)
}

/// A conversion while its steps run: the manifest as it was and as it is now,
/// which is written again after each step.
struct ConversionRun<'a> {
    vfs: &'a Vfs,
    out_root: &'a Path,
    options: &'a ConversionOptions<'a>,
    /// What the install is made of now. Each step this run converts records it
    /// (`read_data_status`).
    fingerprint: String,
    previous: ManifestSteps,
    manifest: ManifestSteps,
    report: ConversionReport,
}

impl<'a> ConversionRun<'a> {
    /// Takes the steps this run redoes out of the manifest first. Until a step
    /// has finished, its files are a mix of old and new, and an interrupted run
    /// must not leave the data looking current.
    fn start(
        vfs: &'a Vfs,
        out_root: &'a Path,
        options: &'a ConversionOptions<'a>,
    ) -> Result<ConversionRun<'a>, WriteError> {
        let fingerprint = Vfs::source_fingerprint(vfs.install());
        let (previous, _) = read_manifest_steps(out_root);
        let mut manifest = previous.clone();
        for info in &STEPS {
            if options.steps & info.step != 0 {
                manifest.remove(info.name);
            }
        }
        write_manifest(out_root, vfs, &manifest, &fingerprint, true, 0.0)?;
        Ok(ConversionRun {
            vfs,
            out_root,
            options,
            fingerprint,
            previous,
            manifest,
            report: ConversionReport::default(),
        })
    }

    /// Records a finished step in the report and the manifest. A step limited
    /// to a pattern or to some levels completes the data only if it was complete
    /// at this version before (its other files are still there, and its index
    /// was merged).
    fn record(&mut self, step: u32, s: StepReport) -> Result<(), WriteError> {
        let name = step_name(step).unwrap_or_default();
        let limited =
            !all_files(self.options) || (step == STEP_LEVELS && !self.options.levels.is_empty());
        let complete = !limited
            || self.previous.get(name).is_some_and(|before| {
                before.complete
                    && before.converter == CONVERTER_VERSION
                    && !source_differs(before, &self.fingerprint)
            });
        self.manifest.insert(
            name.to_string(),
            ManifestStep {
                converter: CONVERTER_VERSION.to_string(),
                complete,
                source: self.fingerprint.clone(),
                converted: s.converted as u64,
                failed: s.failed as u64,
                bytes: s.bytes_out,
            },
        );
        self.report.steps.insert(name.to_string(), s);
        write_manifest(
            self.out_root,
            self.vfs,
            &self.manifest,
            &self.fingerprint,
            true,
            0.0,
        )
    }

    /// Writes the manifest as finished.
    fn finish(&self) -> Result<(), WriteError> {
        write_manifest(
            self.out_root,
            self.vfs,
            &self.manifest,
            &self.fingerprint,
            false,
            self.report.seconds,
        )
    }
}

/// Converts the textures as a step: with the run's threads, pattern and
/// progress, and the enhance pass if it is on.
fn convert_texture_step(
    vfs: &Vfs,
    out_root: &Path,
    options: &ConversionOptions,
) -> Result<StepReport, ConvertError> {
    let told = |done: usize, total: usize| {
        if let Some(progress) = options.progress {
            progress("textures", done, total);
        }
    };
    let mut t = TextureConversionOptions {
        threads: options.threads,
        ..TextureConversionOptions::default()
    };
    t.enhance.enabled = options.enhance_textures;
    t.enhance.gpu = options.gpu_textures.clone();
    if !all_files(options) {
        t.pattern = options.pattern.clone();
    }
    if options.progress.is_some() {
        t.progress = Some(&told);
    }
    let r = convert_textures(vfs, out_root, &t)?;
    Ok(StepReport {
        converted: r.converted,
        failed: r.failed,
        bytes_out: r.bytes_out,
        errors: r.errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(compare_versions("0.4.1", "0.4.1"), Ordering::Equal);
        assert_eq!(compare_versions("0.4.1", "0.4.10"), Ordering::Less);
        assert_eq!(compare_versions("0.5", "0.4.9"), Ordering::Greater);
        assert_eq!(compare_versions("0.4", "0.4.0"), Ordering::Equal);
        assert_eq!(compare_versions("", "0.0.1"), Ordering::Less);
        assert_eq!(compare_versions("1.x", "1.0"), Ordering::Equal);
    }

    #[test]
    fn steps() {
        assert_eq!(step_name(STEP_PHYSICS), Some("physics"));
        assert_eq!(step_name(STEP_TEXTURES | STEP_MODELS), None);
        assert_eq!(step_from_name("copy"), STEP_COPY);
        assert_eq!(step_from_name("nothing"), 0);
        assert_eq!(step_minimum_version(STEP_COPY), "0.4.3");
        assert_eq!(step_minimum_version(0), CONVERTER_VERSION);
        assert_eq!(
            STEPS.iter().fold(0, |all, info| all | info.step),
            STEP_REQUIRED
        );
    }

    #[test]
    fn extensions() {
        assert_eq!(replace_extension("meshes\\a\\b.ogf", ""), "meshes\\a\\b");
        assert_eq!(
            replace_extension("meshes\\a.b\\c", ".x"),
            "meshes\\a.b\\c.x"
        );
        assert_eq!(replace_extension("plain", ".x"), "plain.x");
        assert_eq!(slashes("a\\b\\c"), "a/b/c");
    }

    /// manifest.json: data is current only when every step ran completely at this
    /// version, from the install as it is (`TestManifest` of the C++ tests).
    #[test]
    fn manifest() {
        let root =
            std::env::temp_dir().join(format!("noolith_manifest_test_rust_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let config = root
            .join("game")
            .join("gamedata")
            .join("configs")
            .join("test.ltx");
        write_file_atomic(&config, b"[section]\nkey = value\n").unwrap();
        let install = GameInstall {
            root: root.join("game"),
            ..GameInstall::default()
        };
        let vfs = Vfs::new(&install).unwrap();
        let out = root.join("out");
        let status = |fingerprint: &str| read_data_status(&out, fingerprint);

        assert_eq!(status("").state, DataState::Missing);

        // One step is not all of them, all of them are, and some files on top change
        // nothing.
        let mut options = ConversionOptions {
            enhance_textures: false,
            steps: STEP_TEXT,
            ..ConversionOptions::default()
        };
        convert_install(&vfs, &out, &options).unwrap();
        assert!(
            status("").state == DataState::Outdated
                && status("").outdated_steps == STEP_REQUIRED & !STEP_TEXT
                && out.join("configs").join("test.ltx").exists()
        );
        options.steps = STEP_ALL;
        let report = convert_install(&vfs, &out, &options).unwrap();
        assert!(
            report.steps.len() == 7
                && report.steps["text"]
                    == StepReport {
                        converted: 1,
                        failed: 0,
                        bytes_out: 22,
                        errors: Vec::new()
                    }
        );
        assert!(
            status("").state == DataState::Current && status("").converter == CONVERTER_VERSION
        );
        options.steps = STEP_MODELS;
        options.pattern = "meshes\\dynamics\\*".to_string();
        convert_install(&vfs, &out, &options).unwrap();
        assert_eq!(status("").state, DataState::Current);

        // The install changes (a patch, a mod), and every step was converted from it as
        // it was.
        let before = Vfs::source_fingerprint(&install);
        assert!(before.len() == 16 && before == Vfs::source_fingerprint(&install));
        assert_eq!(status(&before).state, DataState::Current);
        write_file_atomic(&config, b"[section]\nkey = modded value\n").unwrap();
        let after = Vfs::source_fingerprint(&install);
        assert!(!after.is_empty() && after != before);
        assert!(
            status(&after).state == DataState::Outdated
                && status(&after).source_changed
                && status(&after).outdated_steps == STEP_REQUIRED
        );
        assert!(status("").state == DataState::Current && !status("").source_changed);
        {
            let changed = Vfs::new(&install).unwrap();
            // Still limited to meshes\dynamics\*, so the rest of the step is from before.
            convert_install(&changed, &out, &options).unwrap();
            assert!(
                status(&after).state == DataState::Outdated
                    && status(&after).outdated_steps & STEP_MODELS != 0
            );
            options.steps = STEP_ALL;
            options.pattern = "*".to_string();
            convert_install(&changed, &out, &options).unwrap();
            assert!(status(&after).state == DataState::Current && !status(&after).source_changed);
            assert_eq!(status(&before).state, DataState::Outdated);
            assert!(read_text_file(&out.join("configs").join("test.ltx")).contains("modded"));
        }
        // The test folder isn't a recognised install.
        assert!(converted_from(&out).is_none());

        // An interrupted run: the steps it was redoing are out until they finish.
        let in_progress = format!(
            "{{\"format\": \"noolith-converted-data\", \"manifestVersion\": 2, \"inProgress\": true, \"steps\": {{\"text\": {{\"converter\": \"{CONVERTER_VERSION}\", \"complete\": true}}}}}}"
        );
        write_file_atomic(&out.join("manifest.json"), in_progress.as_bytes()).unwrap();
        assert_eq!(status("").state, DataState::Outdated);

        // Manifests from before per-step versions.
        let old_manifest = |version: &str, all_steps: bool| {
            let names = [
                "animations",
                "copy",
                "levels",
                "models",
                "physics",
                "text",
                "textures",
            ];
            let steps: Vec<String> = names
                .iter()
                .filter(|&&name| all_steps || name == "text")
                .map(|name| {
                    format!("\"{name}\": {{\"converted\": 1, \"failed\": 0, \"bytes\": 1}}")
                })
                .collect();
            let text = format!(
                "{{\"format\": \"noolith-converted-data\", \"converter\": \"{version}\", \"steps\": {{{}}}}}",
                steps.join(", ")
            );
            write_file_atomic(&out.join("manifest.json"), text.as_bytes()).unwrap();
            read_data_status(&out, "")
        };
        let old = old_manifest("0.4.0", true);
        assert!(
            old.state == DataState::Outdated
                && old.outdated_steps == STEP_MODELS | STEP_LEVELS | STEP_COPY
        );
        assert!(
            old_manifest(CONVERTER_VERSION, true).state == DataState::Current
                && old_manifest(CONVERTER_VERSION, false).state == DataState::Outdated
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Text is written as UTF-8, with the XML declaration saying so, and everything
    /// else as it is.
    #[test]
    fn text_and_copies() {
        let root =
            std::env::temp_dir().join(format!("noolith_text_test_rust_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let gamedata = root.join("game").join("gamedata");
        write_file_atomic(
            &gamedata.join("configs").join("ui.xml"),
            b"<?xml version=\"1.0\" Encoding=\"Windows-1251\"?><w>\xcf\xf0</w>",
        )
        .unwrap();
        write_file_atomic(&gamedata.join("configs").join("raw.bin"), b"\xcf\xf0").unwrap();
        write_file_atomic(&gamedata.join("scripts").join("a.script"), b"-- \xcf\xf0\n").unwrap();
        write_file_atomic(&gamedata.join("sounds").join("a.ogg"), b"\xcf\xf0").unwrap();
        write_file_atomic(&gamedata.join("meshes").join("bad.ogf"), b"junk").unwrap();
        let install = GameInstall {
            root: root.join("game"),
            ..GameInstall::default()
        };
        let vfs = Vfs::new(&install).unwrap();
        let out = root.join("out");
        let told = Mutex::new(Vec::new());
        let progress = |step: &str, done: usize, total: usize| {
            lock(&told).push(format!("{step} {done}/{total}"))
        };
        let options = ConversionOptions {
            steps: STEP_TEXT | STEP_COPY | STEP_MODELS,
            progress: Some(&progress),
            ..ConversionOptions::default()
        };
        let report = convert_install(&vfs, &out, &options).unwrap();

        assert_eq!(
            std::fs::read(out.join("configs").join("ui.xml")).unwrap(),
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><w>\u{41f}\u{440}</w>".as_bytes()
        );
        assert_eq!(
            std::fs::read(out.join("configs").join("raw.bin")).unwrap(),
            b"\xcf\xf0"
        );
        assert_eq!(
            std::fs::read(out.join("scripts").join("a.script")).unwrap(),
            "-- \u{41f}\u{440}\n".as_bytes()
        );
        assert_eq!(
            std::fs::read(out.join("sounds").join("a.ogg")).unwrap(),
            b"\xcf\xf0"
        );
        assert_eq!(
            report.steps["text"],
            StepReport {
                converted: 3,
                failed: 0,
                bytes_out: 49 + 2 + 8,
                errors: Vec::new()
            }
        );
        assert_eq!(
            report.steps["copy"],
            StepReport {
                converted: 1,
                failed: 0,
                bytes_out: 2,
                errors: Vec::new()
            }
        );
        // A model that cannot be read is counted and named, and the index is written
        // without it.
        assert_eq!(
            report.steps["models"],
            StepReport {
                converted: 0,
                failed: 1,
                bytes_out: 0,
                errors: vec!["meshes\\bad.ogf: missing chunk: OGF_HEADER".to_string()]
            }
        );
        assert_eq!(
            read_text_file(&out.join("models.json")),
            "{\n  \"format\": \"noolith-models\",\n  \"version\": 1,\n  \"models\": {\n  }\n}\n"
        );
        let mut told = told.into_inner().unwrap();
        told.sort();
        assert_eq!(
            told,
            ["copy 1/1", "models 1/1", "text 1/3", "text 2/3", "text 3/3"]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn what_is_out_of_date() {
        let step = |converter: &str, complete: bool, source: &str| ManifestStep {
            converter: converter.to_string(),
            complete,
            source: source.to_string(),
            ..ManifestStep::default()
        };
        let mut steps = ManifestSteps::new();
        assert_eq!(outdated_steps(&steps, ""), (STEP_REQUIRED, false));
        for info in &STEPS {
            steps.insert(info.name.to_string(), step(CONVERTER_VERSION, true, "abc"));
        }
        assert_eq!(outdated_steps(&steps, ""), (0, false));
        assert_eq!(outdated_steps(&steps, "abc"), (0, false));
        assert_eq!(outdated_steps(&steps, "other"), (STEP_REQUIRED, true));
        // Too old for one step, good enough for another, from a newer converter, and
        // not whole.
        steps.insert("models".to_string(), step("0.4.0", true, ""));
        steps.insert("textures".to_string(), step("0.4.0", true, ""));
        steps.insert("text".to_string(), step("9.0", true, ""));
        steps.insert("copy".to_string(), step(CONVERTER_VERSION, false, ""));
        assert_eq!(
            outdated_steps(&steps, "abc"),
            (STEP_MODELS | STEP_TEXT | STEP_COPY, false)
        );
    }
}
