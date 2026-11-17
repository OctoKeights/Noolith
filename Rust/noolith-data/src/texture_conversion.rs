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

use crate::file_io::write_file_atomic;
use crate::game_install::Edition;
use crate::json::{json_escape, merge_index_entries};
use crate::ltx::Ltx;
use crate::parallel::parallel_for;
use crate::paths::{normalize_game_path, path_from_utf8, wildcard_match};
use crate::text::{format_g, from_game_bytes, strtof, to_game_bytes, to_utf8};
use crate::texture::{
    NTEX_VERSION, TextureImage, TextureKind, TextureParams, TextureRole, guess_texture_role,
    is_srgb_role, read_dds, read_thm, write_ntex,
};
use crate::texture_enhance::{TextureEnhanceOptions, enhance_texture};
use crate::vfs::{Vfs, VfsFile};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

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

/// Reads textures.ltx files (\[association\] for detail textures, and
/// \[specification\] for bump and material).
fn apply_textures_ltx(
    text: &[u8],
    key_prefix: &str,
    params: &mut BTreeMap<String, TextureParams>,
    count: &mut usize,
) {
    // The C++ reads the file as UTF-8 text, in bytes: here those bytes, each as a
    // char.
    let ltx = Ltx::new(&from_game_bytes(to_utf8(text).as_bytes()));
    if let Some(assoc) = ltx.find("association") {
        for (name, value) in assoc {
            // "detail\detail_grnd_grass, 5.000000 usage[diffuse_or_bump]".
            let p = params
                .entry(format!("{key_prefix}{}", texture_key(name)))
                .or_default();
            let comma = value.find(',');
            p.detail_name = key_from_texture_name(&value[..comma.unwrap_or(value.len())]);
            if let Some(comma) = comma {
                p.detail_scale = strtof(&value[comma + 1..]).0;
            }
            for usage in ["diffuse_or_bump", "bump", "diffuse"] {
                if value.contains(&format!("usage[{usage}]")) {
                    p.detail_usage = usage.to_string();
                    break;
                }
            }
            *count += 1;
        }
    }
    if let Some(spec) = ltx.find("specification") {
        for (name, value) in spec {
            // "bump_mode[use:wood\wood_board1_bump], material[2.00]".
            let p = params
                .entry(format!("{key_prefix}{}", texture_key(name)))
                .or_default();
            if let Some(found) = value.find("bump_mode[use:") {
                let start = found + "bump_mode[use:".len();
                let end = value[start..]
                    .find(']')
                    .map_or(value.len(), |end| start + end);
                p.bump_name = key_from_texture_name(&value[start..end]);
            }
            if let Some(mat) = value.find("material[") {
                p.material = Some(strtof(&value[mat + 9..]).0);
            }
            *count += 1;
        }
    }
}

struct Converted {
    key: String,
    file: String,
    /// The pixel data is released after writing.
    info: TextureImage,
    role: TextureRole,
    /// The key of its parameters in the map, if it has any.
    params: Option<String>,
}

/// Converts the textures of an install that match `options.pattern` into
/// `out_root`. A texture that cannot be converted is counted and named in the
/// report. What stops the whole run (a parameter file that cannot be read, or
/// the index that cannot be written) is the error.
pub fn convert_textures(
    vfs: &Vfs,
    out_root: &Path,
    options: &TextureConversionOptions,
) -> Result<TextureConversionReport, String> {
    let mut report = TextureConversionReport::default();

    // 1. Texture parameters: textures.ltx first, then .thm files (more specific) on
    //    top.
    let mut params: BTreeMap<String, TextureParams> = BTreeMap::new();
    for (path, file) in vfs.files() {
        if !wildcard_match("*textures.ltx", path) {
            continue;
        }
        let data = vfs.read(file)?;
        // Names in textures\textures.ltx are relative to textures\, and those in
        // levels\x\textures.ltx to that level.
        let dir = &path[..path.rfind('\\').map_or(0, |slash| slash + 1)];
        apply_textures_ltx(
            &data,
            &texture_key(dir),
            &mut params,
            &mut report.params_from_ltx,
        );
    }
    for (path, file) in vfs.files() {
        if !wildcard_match("*.thm", path) {
            continue;
        }
        if let Some(mut thm) = read_thm(&vfs.read(file)?) {
            if !thm.bump_name.is_empty() {
                thm.bump_name = key_from_texture_name(&thm.bump_name);
            }
            if !thm.detail_name.is_empty() {
                thm.detail_name = key_from_texture_name(&thm.detail_name);
            }
            let p = params.entry(texture_key(path)).or_default();
            if thm.thm_type.is_some() {
                p.thm_type = thm.thm_type;
            }
            if !thm.bump_name.is_empty() {
                p.bump_name = thm.bump_name;
            }
            if !thm.detail_name.is_empty() {
                p.detail_name = thm.detail_name;
                p.detail_scale = thm.detail_scale;
            }
            if thm.material.is_some() {
                p.material = thm.material;
            }
            report.params_from_thm += 1;
        }
    }

    // 2. Convert in parallel.
    let work: Vec<&VfsFile> = vfs
        .files()
        .iter()
        .filter(|(path, _)| wildcard_match("*.dds", path) && wildcard_match(&options.pattern, path))
        .map(|(_, file)| file)
        .collect();

    let results: Vec<Mutex<Option<Result<Converted, String>>>> =
        (0..work.len()).map(|_| Mutex::new(None)).collect();
    let done = AtomicUsize::new(0);
    let bytes_in = AtomicU64::new(0);
    let bytes_out = AtomicU64::new(0);
    let enhanced = AtomicUsize::new(0);
    let progress_mutex = Mutex::new(());
    let params = &params;

    let convert = |file: &VfsFile| -> Result<Converted, String> {
        let dds = vfs.read(file)?;
        let mut image = read_dds(&dds)?;
        let key = texture_key(&file.path);
        let mut found = params.contains_key(&key).then(|| key.clone());
        if found.is_none() && key.starts_with("levels/") {
            // Level textures are found by their name relative to textures\ too (X-Ray looks
            // in $level$ first): "levels/zaton/terrain/terrain_zaton" has its textures.ltx
            // entry as "terrain\terrain_zaton".
            if let Some(slash) = key[7..].find('/') {
                let by_name = format!("textures/{}", &key[7 + slash + 1..]);
                found = params.contains_key(&by_name).then_some(by_name);
            }
        }
        let role = guess_texture_role(
            &file.path,
            found.as_ref().and_then(|found| params.get(found)),
            image.kind,
        );
        let name = format!("{key}.ntex");
        if enhance_texture(&mut image, role, &options.enhance)? {
            enhanced.fetch_add(1, Ordering::SeqCst);
        }

        let ntex = write_ntex(&image, role);
        write_file_atomic(&out_root.join(path_from_utf8(&name)), &ntex)?;

        bytes_in.fetch_add(dds.len() as u64, Ordering::SeqCst);
        bytes_out.fetch_add(ntex.len() as u64, Ordering::SeqCst);
        image.data = Vec::new();
        Ok(Converted {
            key,
            file: name,
            info: image,
            role,
            params: found,
        })
    };
    parallel_for(work.len(), options.threads, |i| {
        let file = work[i];
        let result = convert(file).map_err(|error| format!("{}: {error}", file.path));
        *results[i]
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(result);
        let n = done.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some(progress) = options.progress {
            let _lock = progress_mutex
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            progress(n, work.len());
        }
        Ok(())
    })?;

    // 3. Index.
    let results: Vec<Result<Converted, String>> = results
        .into_iter()
        .map(|slot| {
            slot.into_inner()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .unwrap_or_else(|| Err(String::new()))
        })
        .collect();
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
    report.bytes_in = bytes_in.into_inner();
    report.bytes_out = bytes_out.into_inner();
    report.enhanced = enhanced.into_inner();

    let mut entries: BTreeMap<String, String> = BTreeMap::new();
    for (key, c) in &index {
        let im = &c.info;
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
            json += &format!(", \"depth\": {}", im.depth);
        }
        json += &format!(
            ", \"mips\": {}, \"role\": \"{}\", \"srgb\": {}, \"alpha\": {}",
            im.mips.len(),
            c.role.name(),
            is_srgb_role(c.role),
            im.has_alpha
        );
        if let Some(p) = c.params.as_ref().and_then(|found| params.get(found)) {
            if !p.bump_name.is_empty() {
                json += &format!(
                    ", \"bump\": \"{}\"",
                    json_escape(&game_to_utf8(&p.bump_name))
                );
            }
            if !p.detail_name.is_empty() {
                json += &format!(
                    ", \"detail\": \"{}\", \"detailScale\": {}",
                    json_escape(&game_to_utf8(&p.detail_name)),
                    format_float(p.detail_scale)
                );
            }
            if !p.detail_usage.is_empty() {
                json += &format!(", \"detailUsage\": \"{}\"", p.detail_usage);
            }
            if let Some(material) = p.material {
                json += &format!(", \"material\": {}", format_float(material));
            }
        }
        json += "}";
        entries.insert(game_to_utf8(key), json);
    }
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

    let g = vfs.install();
    let mut json = format!(
        "{{\n  \"format\": \"noolith-textures\",\n  \"version\": {NTEX_VERSION},\n  \"game\": \"{}\",\n  \"edition\": \"{}\",\n  \"textures\": {{",
        g.game.short(),
        if g.edition == Edition::Enhanced {
            "enhanced"
        } else {
            "original"
        }
    );
    let mut first = true;
    for (key, entry) in &entries {
        json += if first { "\n" } else { ",\n" };
        json += &format!("    \"{}\": {entry}", json_escape(key));
        first = false;
    }
    json += "\n  }\n}\n";
    write_file_atomic(&index_path, json.as_bytes())?;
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
        let mut count = 0;
        apply_textures_ltx(text, "textures/", &mut params, &mut count);
        assert_eq!(count, 4);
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
