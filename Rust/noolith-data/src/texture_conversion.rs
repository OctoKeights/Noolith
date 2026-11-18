//! Converts every texture of an install into Noolith `.ntex` files, plus a
//! `textures.json` index. The port of
//! `Converter/NoolithData/src/TextureConversion.cpp`.
//!
//! The output layout (forward slashes, lower case, extension replaced):
//!
//! ```text
//! <out>/textures/wood/wood_board1.ntex
//! <out>/levels/zaton/lmap#1_1.ntex
//! <out>/textures.json   one entry per texture, keyed by game path without
//!                       extension (such as "textures/wood/wood_board1"),
//!                       with format, role and the bump, detail and material
//!                       parameters from .thm files and textures.ltx
//! ```

use crate::file_io::{WriteError, write_file_atomic};
use crate::game_install::Edition;
use crate::json::{json_escape, merge_index_entries};
use crate::ltx::Ltx;
use crate::parallel::parallel_map;
use crate::paths::{normalize_game_path, path_from_utf8, wildcard_match};
use crate::text::{format_g, from_game_bytes, strtof, to_game_bytes, to_utf8};
use crate::texture::{
    DdsError, NTEX_VERSION, TextureImage, TextureKind, TextureParams, TextureRole,
    guess_texture_role, is_srgb_role, read_dds, read_thm, write_ntex,
};
use crate::texture_enhance::{EnhanceError, TextureEnhanceOptions, enhance_texture};
use crate::vfs::{Vfs, VfsError, VfsFile};
use std::collections::BTreeMap;
use std::fmt::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

/// Why a texture, or the textures' run, could not be converted. The messages
/// are those of what failed.
#[derive(Debug)]
pub enum TextureError {
    /// A file could not be read from the install.
    Vfs(VfsError),
    Dds(DdsError),
    Enhance(EnhanceError),
    /// A .ntex file or the index could not be written.
    Write(WriteError),
}

impl fmt::Display for TextureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TextureError::Vfs(error) => error.fmt(f),
            TextureError::Dds(error) => error.fmt(f),
            TextureError::Enhance(error) => error.fmt(f),
            TextureError::Write(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for TextureError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            TextureError::Vfs(error) => Some(error),
            TextureError::Dds(error) => Some(error),
            TextureError::Enhance(error) => Some(error),
            TextureError::Write(error) => Some(error),
        }
    }
}

impl From<VfsError> for TextureError {
    fn from(error: VfsError) -> TextureError {
        TextureError::Vfs(error)
    }
}

impl From<DdsError> for TextureError {
    fn from(error: DdsError) -> TextureError {
        TextureError::Dds(error)
    }
}

impl From<EnhanceError> for TextureError {
    fn from(error: EnhanceError) -> TextureError {
        TextureError::Enhance(error)
    }
}

impl From<WriteError> for TextureError {
    fn from(error: WriteError) -> TextureError {
        TextureError::Write(error)
    }
}

/// For the callers that still report errors as text.
impl From<TextureError> for String {
    fn from(error: TextureError) -> String {
        error.to_string()
    }
}

/// What `progress` is called with: how many textures are done, and how many
/// there are.
pub type ProgressFn<'a> = dyn Fn(usize, usize) + Sync + 'a;

pub struct TextureConversionOptions<'a> {
    /// Which game files to convert (wildcards).
    pub pattern: String,
    /// A 2x upscale with a subtle sharpening and contrast (see
    /// [`crate::texture_enhance`]).
    pub enhance: TextureEnhanceOptions,
    /// 0 for the hardware's concurrency.
    pub threads: usize,
    pub progress: Option<&'a ProgressFn<'a>>,
}

impl Default for TextureConversionOptions<'_> {
    fn default() -> Self {
        TextureConversionOptions {
            pattern: "*.dds".to_string(),
            enhance: TextureEnhanceOptions::default(),
            threads: 0,
            progress: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextureConversionReport {
    pub converted: usize,
    pub failed: usize,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub params_from_thm: usize,
    pub params_from_ltx: usize,
    /// "DXT5" to its count.
    pub source_formats: BTreeMap<String, usize>,
    /// "diffuse" to its count.
    pub roles: BTreeMap<String, usize>,
    /// The textures upscaled and sharpened.
    pub enhanced: usize,
    /// "path: reason".
    pub errors: Vec<String>,
}

/// Returns the path without its file extension.
pub fn strip_extension(path: &str) -> &str {
    let dot = path.rfind('.');
    let slash = path.rfind(['\\', '/']);
    match (dot, slash) {
        (None, _) => path,
        (Some(dot), Some(slash)) if dot < slash => path,
        (Some(dot), _) => &path[..dot],
    }
}

/// Turns "textures\wood\wood_board1.dds" into "textures/wood/wood_board1".
pub fn texture_key(game_path: &str) -> String {
    strip_extension(&normalize_game_path(game_path)).replace('\\', "/")
}

/// Texture names inside textures.ltx and .thm files are relative to textures\.
fn key_from_texture_name(name: &str) -> String {
    let mut n = normalize_game_path(name);
    if !n.starts_with("textures\\") && !n.starts_with("levels\\") {
        n = format!("textures\\{n}");
    }
    texture_key(&n)
}

fn format_float(v: f32) -> String {
    format_g(f64::from(v), 6)
}

/// Returns a game string (bytes as chars) as Unicode text (`ToUtf8`).
fn game_to_utf8(text: &str) -> String {
    to_utf8(&to_game_bytes(text))
}

/// Reads a textures.ltx file (\[association\] for detail textures, and
/// \[specification\] for bump and material) into `params`, and returns how many
/// lines it read.
fn apply_textures_ltx(
    text: &[u8],
    key_prefix: &str,
    params: &mut BTreeMap<String, TextureParams>,
) -> usize {
    // The C++ reads the file as UTF-8 text, in bytes: here those bytes, each as a
    // char.
    let ltx = Ltx::new(&from_game_bytes(to_utf8(text).as_bytes()));
    let key = |name: &str| format!("{key_prefix}{}", texture_key(name));
    let mut count = 0;
    for (name, value) in ltx.find("association").into_iter().flatten() {
        // "detail\detail_grnd_grass, 5.000000 usage[diffuse_or_bump]".
        let p = params.entry(key(name)).or_default();
        count += 1;
        let (detail, scale) = match value.split_once(',') {
            Some((detail, scale)) => (detail, Some(scale)),
            None => (value.as_str(), None),
        };
        p.detail_name = key_from_texture_name(detail);
        if let Some(scale) = scale {
            p.detail_scale = strtof(scale).0;
        }
        if let Some(usage) = ["diffuse_or_bump", "bump", "diffuse"]
            .into_iter()
            .find(|usage| value.contains(&format!("usage[{usage}]")))
        {
            p.detail_usage = usage.to_string();
        }
    }
    for (name, value) in ltx.find("specification").into_iter().flatten() {
        // "bump_mode[use:wood\wood_board1_bump], material[2.00]".
        let p = params.entry(key(name)).or_default();
        count += 1;
        if let Some((_, bump)) = value.split_once("bump_mode[use:") {
            p.bump_name =
                key_from_texture_name(bump.split_once(']').map_or(bump, |(bump, _)| bump));
        }
        if let Some((_, material)) = value.split_once("material[") {
            p.material = Some(strtof(material).0);
        }
    }
    count
}

/// Puts a .thm file's parameters over what textures.ltx gave, where the .thm
/// file has them (it is more specific). Its texture names are relative to
/// textures\.
fn apply_thm(p: &mut TextureParams, thm: TextureParams) {
    if thm.thm_type.is_some() {
        p.thm_type = thm.thm_type;
    }
    if !thm.bump_name.is_empty() {
        p.bump_name = key_from_texture_name(&thm.bump_name);
    }
    if !thm.detail_name.is_empty() {
        p.detail_name = key_from_texture_name(&thm.detail_name);
        p.detail_scale = thm.detail_scale;
    }
    if thm.material.is_some() {
        p.material = thm.material;
    }
}

/// Every texture's parameters, by key: textures.ltx first, then .thm files on
/// top.
struct ParamsIndex {
    params: BTreeMap<String, TextureParams>,
    from_ltx: usize,
    from_thm: usize,
}

impl ParamsIndex {
    fn read(vfs: &Vfs) -> Result<ParamsIndex, VfsError> {
        let mut index = ParamsIndex {
            params: BTreeMap::new(),
            from_ltx: 0,
            from_thm: 0,
        };
        for (path, file) in vfs.files() {
            if !wildcard_match("*textures.ltx", path) {
                continue;
            }
            let data = vfs.read(file)?;
            // Names in textures\textures.ltx are relative to textures\, and those in
            // levels\x\textures.ltx to that level.
            let dir = path.rfind('\\').map_or("", |slash| &path[..=slash]);
            index.from_ltx += apply_textures_ltx(&data, &texture_key(dir), &mut index.params);
        }
        for (path, file) in vfs.files() {
            if !wildcard_match("*.thm", path) {
                continue;
            }
            if let Some(thm) = read_thm(&vfs.read(file)?) {
                apply_thm(index.params.entry(texture_key(path)).or_default(), thm);
                index.from_thm += 1;
            }
        }
        Ok(index)
    }

    /// Returns the key a texture's parameters are under, if it has any. Level
    /// textures are found by their name relative to textures\ too (X-Ray looks
    /// in $level$ first): "levels/zaton/terrain/terrain_zaton" has its
    /// textures.ltx entry as "terrain\terrain_zaton".
    fn key_of(&self, key: &str) -> Option<String> {
        if self.params.contains_key(key) {
            return Some(key.to_string());
        }
        let (_, in_level) = key.strip_prefix("levels/")?.split_once('/')?;
        let by_name = format!("textures/{in_level}");
        self.params.contains_key(&by_name).then_some(by_name)
    }
}

/// A converted texture, as its index entry needs it.
struct Converted {
    key: String,
    file: String,
    /// The pixel data is released after writing.
    info: TextureImage,
    role: TextureRole,
    /// The key of its parameters in the map, if it has any.
    params: Option<String>,
    bytes_in: u64,
    bytes_out: u64,
}

/// Converts one texture to `<out_root>/<key>.ntex`. A texture that is
/// enhanced counts in `enhanced`, even if it then can't be written.
fn convert_texture(
    vfs: &Vfs,
    file: &VfsFile,
    params: &ParamsIndex,
    out_root: &Path,
    options: &TextureConversionOptions,
    enhanced: &AtomicUsize,
) -> Result<Converted, TextureError> {
    let dds = vfs.read(file)?;
    let mut image = read_dds(&dds)?;
    let key = texture_key(&file.path);
    let found = params.key_of(&key);
    let role = guess_texture_role(
        &file.path,
        found.as_ref().and_then(|found| params.params.get(found)),
        image.kind,
    );
    let name = format!("{key}.ntex");
    if enhance_texture(&mut image, role, &options.enhance)? {
        enhanced.fetch_add(1, Ordering::SeqCst);
    }
    let ntex = write_ntex(&image, role);
    write_file_atomic(&out_root.join(path_from_utf8(&name)), &ntex)?;
    image.data = Vec::new();
    Ok(Converted {
        key,
        file: name,
        info: image,
        role,
        params: found,
        bytes_in: dds.len() as u64,
        bytes_out: ntex.len() as u64,
    })
}

/// Returns a texture's entry in textures.json.
fn index_entry(c: &Converted, params: &ParamsIndex) -> String {
    let im = &c.info;
    // Writing to a String can't fail.
    let mut json = format!(
        "{{\"file\": \"{}\", \"format\": \"{}\", \"source\": \"{}\", \"kind\": \"{}\", \"width\": {}, \"height\": {}",
        json_escape(&game_to_utf8(&c.file)),
        im.format.name(),
        im.source_format,
        im.kind.name(),
        im.width,
        im.height
    );
    if im.kind == TextureKind::Volume {
        let _ = write!(json, ", \"depth\": {}", im.depth);
    }
    let _ = write!(
        json,
        ", \"mips\": {}, \"role\": \"{}\", \"srgb\": {}, \"alpha\": {}",
        im.mips.len(),
        c.role.name(),
        is_srgb_role(c.role),
        im.has_alpha
    );
    if let Some(p) = c.params.as_ref().and_then(|found| params.params.get(found)) {
        if !p.bump_name.is_empty() {
            let _ = write!(
                json,
                ", \"bump\": \"{}\"",
                json_escape(&game_to_utf8(&p.bump_name))
            );
        }
        if !p.detail_name.is_empty() {
            let _ = write!(
                json,
                ", \"detail\": \"{}\", \"detailScale\": {}",
                json_escape(&game_to_utf8(&p.detail_name)),
                format_float(p.detail_scale)
            );
        }
        if !p.detail_usage.is_empty() {
            let _ = write!(json, ", \"detailUsage\": \"{}\"", p.detail_usage);
        }
        if let Some(material) = p.material {
            let _ = write!(json, ", \"material\": {}", format_float(material));
        }
    }
    json += "}";
    json
}

/// Writes textures.json: the format, version, game and edition, and the
/// entries by key.
fn write_textures_index(
    path: &Path,
    vfs: &Vfs,
    entries: &BTreeMap<String, String>,
) -> Result<(), WriteError> {
    let g = vfs.install();
    let edition = if g.edition == Edition::Enhanced {
        "enhanced"
    } else {
        "original"
    };
    let mut json = format!(
        "{{\n  \"format\": \"noolith-textures\",\n  \"version\": {NTEX_VERSION},\n  \"game\": \"{}\",\n  \"edition\": \"{edition}\",\n  \"textures\": {{",
        g.game.short(),
    );
    for (i, (key, entry)) in entries.iter().enumerate() {
        let separator = if i == 0 { "\n" } else { ",\n" };
        let _ = write!(json, "{separator}    \"{}\": {entry}", json_escape(key));
    }
    json += "\n  }\n}\n";
    write_file_atomic(path, json.as_bytes())
}

/// Converts the textures of an install that match `options.pattern` into
/// `out_root`. A texture that cannot be converted is counted and named in the
/// report. What stops the whole run (a parameter file that cannot be read, or
/// the index that cannot be written) is the error.
pub fn convert_textures(
    vfs: &Vfs,
    out_root: &Path,
    options: &TextureConversionOptions,
) -> Result<TextureConversionReport, TextureError> {
    let params = ParamsIndex::read(vfs)?;
    let mut report = TextureConversionReport {
        params_from_ltx: params.from_ltx,
        params_from_thm: params.from_thm,
        ..TextureConversionReport::default()
    };

    // Convert in parallel.
    let work: Vec<&VfsFile> = vfs
        .files()
        .iter()
        .filter(|(path, _)| wildcard_match("*.dds", path) && wildcard_match(&options.pattern, path))
        .map(|(_, file)| file)
        .collect();
    let done = AtomicUsize::new(0);
    let enhanced = AtomicUsize::new(0);
    let progress_mutex = Mutex::new(());
    let results = parallel_map(work.len(), options.threads, |i| {
        let file = work[i];
        let result = convert_texture(vfs, file, &params, out_root, options, &enhanced)
            .map_err(|error| format!("{}: {error}", file.path));
        let n = done.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some(progress) = options.progress {
            let _lock = progress_mutex
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            progress(n, work.len());
        }
        result
    });

    // The index.
    let mut index: BTreeMap<&str, &Converted> = BTreeMap::new();
    for result in &results {
        match result {
            Err(error) => {
                report.errors.push(error.clone());
                report.failed += 1;
            }
            Ok(converted) => {
                index.insert(&converted.key, converted);
                report.converted += 1;
                report.bytes_in += converted.bytes_in;
                report.bytes_out += converted.bytes_out;
                *report
                    .source_formats
                    .entry(converted.info.source_format.clone())
                    .or_default() += 1;
                *report
                    .roles
                    .entry(converted.role.name().to_string())
                    .or_default() += 1;
            }
        }
    }
    report.enhanced = enhanced.into_inner();
    let mut entries: BTreeMap<String, String> = index
        .iter()
        .map(|(key, c)| (game_to_utf8(key), index_entry(c, &params)))
        .collect();
    // A run limited to a pattern keeps the other textures of the existing index.
    let index_path = out_root.join("textures.json");
    if options.pattern != "*" && options.pattern != "*.dds" {
        merge_index_entries(
            &index_path,
            "noolith-textures",
            f64::from(NTEX_VERSION),
            "textures",
            &mut entries,
        );
    }
    write_textures_index(&index_path, vfs, &entries)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(
            texture_key("Textures\\Wood\\wood_board1.DDS"),
            "textures/wood/wood_board1"
        );
        assert_eq!(
            texture_key("levels/zaton/lmap#1_1"),
            "levels/zaton/lmap#1_1"
        );
        assert_eq!(strip_extension("a.b\\c"), "a.b\\c");
        assert_eq!(strip_extension("a.b\\c.d.e"), "a.b\\c.d");
        assert_eq!(
            key_from_texture_name("Wood\\wood_board1_bump"),
            "textures/wood/wood_board1_bump"
        );
        assert_eq!(
            key_from_texture_name("levels\\zaton\\terrain"),
            "levels/zaton/terrain"
        );
    }

    #[test]
    fn textures_ltx() {
        let text = b"[association]\nwood\\wood_board1 = detail\\detail_wood, 5.5 usage[diffuse_or_bump]\nprop\\x = detail\\d2\n\
            [specification]\nwood\\wood_board1 = bump_mode[use:wood\\wood_board1_bump], material[2.25]\nprop\\y = bump_mode[use:prop\\y_bump\n";
        let mut params = BTreeMap::new();
        assert_eq!(apply_textures_ltx(text, "textures/", &mut params), 4);
        let board = &params["textures/wood/wood_board1"];
        assert_eq!(
            (
                board.detail_name.as_str(),
                board.detail_scale,
                board.detail_usage.as_str()
            ),
            ("textures/detail/detail_wood", 5.5, "diffuse_or_bump")
        );
        assert_eq!(
            (board.bump_name.as_str(), board.material),
            ("textures/wood/wood_board1_bump", Some(2.25))
        );
        assert_eq!(
            (
                params["textures/prop/x"].detail_name.as_str(),
                params["textures/prop/x"].detail_scale
            ),
            ("textures/detail/d2", 0.0)
        );
        // No closing bracket: the name runs to the end of the line.
        assert_eq!(params["textures/prop/y"].bump_name, "textures/prop/y_bump");
    }
}
