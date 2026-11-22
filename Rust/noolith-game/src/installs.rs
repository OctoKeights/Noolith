//! Finding the installed games and converting one: the port of what Unreal's
//! NoolithConversion.cpp did (`noolith.DetectGames`, `noolith.AddGame`,
//! `noolith.Convert`, the data root), and of the check `noolith.LoadLevel`
//! made in NoolithAssetSubsystem.cpp before loading a level (both on the
//! `unreal-last` branch). The converter itself is `noolith-data`'s, and the
//! front end can supply a `GpuTextureFn` so BC1/BC3/BC4/BC5 textures are
//! upscaled, sharpened and compressed on the graphics card.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use noolith_data::conversion::{
    ConversionOptions, DataState, DataStatus, PHYSICS_VERSION, STEP_ALL, STEP_ANIMATIONS,
    STEP_PHYSICS, STEP_REQUIRED, convert_install, converted_from, read_data_status, step_from_name,
    step_name,
};
use noolith_data::game_install::{Game, GameInstall, find_installs, identify_install};
use noolith_data::texture_enhance::GpuTextureFn;
use noolith_data::vfs::Vfs;

use crate::progress::{LogLevel, Progress};
use crate::settings::{Settings, atof, same_path};

/// "Call of Pripyat - Original 1.6.02 (GOG)", or "Anomaly 1.5.3 (unknown)"
/// (`Describe`).
pub fn describe(install: &GameInstall) -> String {
    let mut text = if install.game == Game::Anomaly {
        "Anomaly".to_owned()
    } else {
        format!("{} - {}", install.game, install.edition)
    };
    if !install.patch.is_empty() {
        text.push(' ');
        text.push_str(&install.patch);
    }
    format!("{text} ({})", install.store)
}

/// The stores' installs, then those in the folders the player added that the
/// stores don't know (`Detect`). A folder that can't be read just isn't listed.
pub fn detect(folders: &[String]) -> Vec<GameInstall> {
    let mut installs = find_installs();
    for folder in folders {
        if let Some(install) = identify_install(Path::new(folder))
            && !installs
                .iter()
                .any(|known| same_path(&known.root, &install.root))
        {
            installs.push(install);
        }
    }
    installs
}

/// The installs' names ("cop_original", "anomaly"), each once
/// (`NoolithDetectGameNames`).
pub fn installed_names(installs: &[GameInstall]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for install in installs {
        let name = install.name();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Adds a game folder the stores don't know (`NoolithAddGameFolder`): it has
/// to hold a game Noolith knows. Gives the game's name, or why not. The
/// settings aren't written: that is the caller's.
pub fn add_game_folder(settings: &mut Settings, folder: &str) -> Result<String, String> {
    let trimmed = folder.trim().trim_matches('"');
    let folder = std::path::absolute(trimmed).unwrap_or_else(|_| PathBuf::from(trimmed));
    if trimmed.is_empty() || !folder.is_dir() {
        return Err(format!("there is no folder {}", folder.display()));
    }
    let Some(install) = identify_install(&folder) else {
        return Err(format!(
            "{} isn't a S.T.A.L.K.E.R. game Noolith knows (Shadow of Chernobyl, Clear Sky, \
             Call of Pripyat or Anomaly)",
            folder.display()
        ));
    };
    settings.add_game_folder(&folder.to_string_lossy());
    Ok(install.name())
}

/// Where converted data lives when the player hasn't said
/// (`NoolithDefaultDataRoot`): a `ConvertedData` folder next to the game or
/// above it (the repository's, when it runs from its build folder), else the
/// user's data folder.
pub fn default_data_root() -> PathBuf {
    let mut starts = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(folder) = exe.parent()
    {
        starts.push(folder.to_path_buf());
    }
    if let Ok(folder) = std::env::current_dir() {
        starts.push(folder);
    }
    default_data_root_from(&starts, user_data_folder())
}

/// [`default_data_root`] from the folders to look up from and the user's data
/// folder.
pub fn default_data_root_from(starts: &[PathBuf], user: Option<PathBuf>) -> PathBuf {
    for start in starts {
        for folder in start.ancestors() {
            let data = folder.join("ConvertedData");
            if data.is_dir() {
                return data;
            }
        }
    }
    match user {
        Some(user) => user.join("ConvertedData"),
        None => PathBuf::from("ConvertedData"),
    }
}

/// `%LOCALAPPDATA%\Noolith` on Windows, `$XDG_DATA_HOME/noolith` (or
/// `~/.local/share/noolith`) elsewhere.
fn user_data_folder() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    if cfg!(windows) {
        Some(PathBuf::from(var("LOCALAPPDATA")?).join("Noolith"))
    } else if let Some(data) = var("XDG_DATA_HOME") {
        Some(PathBuf::from(data).join("noolith"))
    } else {
        Some(
            PathBuf::from(var("HOME")?)
                .join(".local")
                .join("share")
                .join("noolith"),
        )
    }
}

/// The installs to convert for a target (`noolith.Convert <name|folder|all>`):
/// a game folder, a name or "all", one install per name (a game from both GOG
/// and Steam once). Or why there are none.
pub fn select(target: &str, installs: &[GameInstall]) -> Result<Vec<GameInstall>, String> {
    let folder = Path::new(target);
    if !target.is_empty() && folder.is_dir() {
        return identify_install(folder)
            .map(|install| vec![install])
            .ok_or_else(|| format!("{target} is not a recognised S.T.A.L.K.E.R. install."));
    }
    let mut selected: Vec<GameInstall> = Vec::new();
    for install in installs {
        let name = install.name();
        if (target.eq_ignore_ascii_case("all") || target.eq_ignore_ascii_case(&name))
            && !selected.iter().any(|chosen| chosen.name() == name)
        {
            selected.push(install.clone());
        }
    }
    if selected.is_empty() {
        return Err(format!(
            "no install called '{target}'. The Install page lists them, or give a game folder."
        ));
    }
    Ok(selected)
}

/// What a conversion is asked to do (`noolith.Convert`'s options).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConvertRequest {
    pub steps: u32,
    /// Empty for every level.
    pub levels: Vec<String>,
    pub write_glb: bool,
    pub enhance_textures: bool,
}

impl Default for ConvertRequest {
    fn default() -> Self {
        ConvertRequest {
            steps: STEP_ALL,
            levels: Vec::new(),
            write_glb: false,
            enhance_textures: true,
        }
    }
}

impl ConvertRequest {
    /// A conversion of some steps only.
    pub fn steps(steps: u32) -> ConvertRequest {
        ConvertRequest {
            steps,
            ..ConvertRequest::default()
        }
    }

    /// From `noolith.Convert`'s option words: `glb`, `enhance=0`,
    /// `level=<name>` and `steps=textures,models,...`. What isn't understood
    /// comes back as warnings, and is ignored.
    pub fn from_words<'a>(
        words: impl IntoIterator<Item = &'a str>,
    ) -> (ConvertRequest, Vec<String>) {
        let mut request = ConvertRequest::default();
        let mut warnings = Vec::new();
        for word in words {
            let lower = word.to_ascii_lowercase();
            if lower == "glb" {
                request.write_glb = true;
            } else if lower == "enhance=0" {
                request.enhance_textures = false;
            } else if lower.starts_with("level=") {
                request.levels.push(word[6..].to_owned());
            } else if let Some(steps) = lower.strip_prefix("steps=") {
                request.steps = 0;
                for step in steps.split(',').filter(|step| !step.is_empty()) {
                    match step_from_name(step) {
                        0 => warnings.push(format!("Unknown step '{step}' ignored")),
                        bit => request.steps |= bit,
                    }
                }
            } else {
                warnings.push(format!("Unknown option '{word}' ignored"));
            }
        }
        (request, warnings)
    }
}

/// The names of the required steps among `steps`, as `steps=` takes them
/// ("textures,models"; `NoolithGetOutdatedSteps`).
pub fn step_names(steps: u32) -> String {
    let mut names = Vec::new();
    let mut bit = 1u32;
    while bit != 0 && bit <= STEP_REQUIRED {
        if steps & bit != 0
            && let Some(name) = step_name(bit)
        {
            names.push(name);
        }
        bit <<= 1;
    }
    names.join(",")
}

/// Converts one install into `out_dir`, with its progress and report in
/// `progress` (`ConvertOne`). True if every item converted.
pub fn convert_one(
    install: &GameInstall,
    out_dir: &Path,
    request: &ConvertRequest,
    progress: &Progress,
) -> bool {
    convert_one_with_gpu(install, out_dir, request, None, progress)
}

/// Converts one install into `out_dir`, using `gpu_textures` when supplied to
/// upscale, sharpen and compress BC1/BC3/BC4/BC5 textures on the GPU.
pub fn convert_one_with_gpu(
    install: &GameInstall,
    out_dir: &Path,
    request: &ConvertRequest,
    gpu_textures: Option<Arc<GpuTextureFn>>,
    progress: &Progress,
) -> bool {
    progress.log(
        LogLevel::Info,
        &format!(
            "Noolith: converting {} from {} into {}",
            describe(install),
            install.root.display(),
            out_dir.display()
        ),
    );
    let task = progress.begin(&format!("Converting {}", install.name()));
    // Called from worker threads, one at a time.
    let update = |step: &str, done: usize, total: usize| {
        progress.update(task, step, done as i64, total as i64);
    };
    let options = ConversionOptions {
        steps: request.steps,
        levels: request.levels.clone(),
        write_glb: request.write_glb,
        enhance_textures: request.enhance_textures,
        gpu_textures,
        progress: Some(&update),
        ..ConversionOptions::default()
    };
    let vfs = match Vfs::new(install) {
        Ok(vfs) => vfs,
        Err(error) => {
            progress.end(task, &format!("failed: {error}"), false);
            return false;
        }
    };
    for warning in vfs.warnings() {
        progress.log(LogLevel::Warning, &format!("  {warning}"));
    }
    let report = match convert_install(&vfs, out_dir, &options) {
        Ok(report) => report,
        Err(error) => {
            progress.end(task, &format!("failed: {error}"), false);
            return false;
        }
    };
    let mut failed = 0;
    for (name, step) in &report.steps {
        progress.log(
            LogLevel::Info,
            &format!(
                "  {name:<11} {:>6} converted, {:>4} failed, {:>8.1} MB",
                step.converted,
                step.failed,
                step.bytes_out as f64 / 1_048_576.0
            ),
        );
        for error in step.errors.iter().take(20) {
            progress.log(LogLevel::Warning, &format!("    {error}"));
        }
        if step.errors.len() > 20 {
            progress.log(
                LogLevel::Warning,
                &format!("    ... and {} more", step.errors.len() - 20),
            );
        }
        failed += step.failed;
    }
    if let Some(first) = report.warnings.first() {
        // Archived files whose CRC doesn't match: used anyway, as the game does.
        progress.log(
            LogLevel::Warning,
            &format!(
                "  {} archived files have a wrong CRC (used anyway), e.g. {first}",
                report.warnings.len()
            ),
        );
    }
    let failures = if failed > 0 {
        format!(" ({failed} items failed, see the log)")
    } else {
        String::new()
    };
    progress.end(
        task,
        &format!("done in {:.0}s{failures}", report.seconds),
        failed == 0,
    );
    failed == 0
}

/// Converted data's state (`ReadGameDataStatus`): current only when every
/// required step ran completely at a version this build accepts and, with
/// `check_source`, from the install as it is now (the one the manifest names,
/// if it is still there).
pub fn data_status(game_dir: &Path, check_source: bool) -> DataStatus {
    let fingerprint = if check_source {
        converted_from(game_dir)
            .map(|install| Vfs::source_fingerprint(&install))
            .unwrap_or_default()
    } else {
        String::new()
    };
    read_data_status(game_dir, &fingerprint)
}

/// What has to be converted before a level of a game loads, as
/// `noolith.LoadLevel` worked it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeforeLoading {
    /// The data is current.
    Nothing,
    /// Data missing, made by an older converter, or from the install before a
    /// patch or a mod changed it: the steps to convert again (every step when
    /// it is missing), and whether the install changed.
    Convert { steps: u32, source_changed: bool },
    /// Current data from before a part existed or changed: animation sets
    /// without their partitions (animations.json version 1), or no bone
    /// physics (physics.json missing or older). Those steps again.
    Refresh { steps: u32 },
}

/// The version near the top of a converted index (only its start is read:
/// physics.json is large). -1 when the file is missing, 0 when it has none.
fn json_version(path: &Path) -> f64 {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(path) else {
        return -1.0;
    };
    let mut head = Vec::new();
    if file.take(256).read_to_end(&mut head).is_err() {
        return -1.0;
    }
    let head = String::from_utf8_lossy(&head);
    match head.find("\"version\":") {
        Some(at) => atof(&head[at + 10..]),
        None => 0.0,
    }
}

/// What to convert before loading a level of the game in `game_dir`.
pub fn before_loading(game_dir: &Path) -> BeforeLoading {
    let status = data_status(game_dir, true);
    if status.state != DataState::Current {
        // Outdated data: only the steps whose output changed since (or that
        // didn't finish).
        let steps = if status.state == DataState::Outdated
            && !step_names(status.outdated_steps).is_empty()
        {
            status.outdated_steps & STEP_REQUIRED
        } else {
            STEP_ALL
        };
        return BeforeLoading::Convert {
            steps,
            source_changed: status.source_changed,
        };
    }
    let mut steps = 0;
    let animations = json_version(&game_dir.join("animations.json"));
    if (0.0..2.0).contains(&animations) {
        steps |= STEP_ANIMATIONS;
    }
    if json_version(&game_dir.join("models.json")) >= 0.0
        && json_version(&game_dir.join("physics.json")) < f64::from(PHYSICS_VERSION)
    {
        steps |= STEP_PHYSICS;
    }
    if steps == 0 {
        BeforeLoading::Nothing
    } else {
        BeforeLoading::Refresh { steps }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::conversion::{STEP_LEVELS, STEP_MODELS, STEP_TEXTURES};
    use noolith_data::game_install::{Edition, Store};

    fn install(game: Game, edition: Edition, store: Store, patch: &str) -> GameInstall {
        GameInstall {
            root: PathBuf::from(format!("/games/{}{}", game.short(), store)),
            game,
            edition,
            store,
            patch: patch.to_owned(),
            ..GameInstall::default()
        }
    }

    #[test]
    fn descriptions() {
        let cop = install(Game::CallOfPripyat, Edition::Original, Store::Gog, "1.6.02");
        assert_eq!(describe(&cop), "Call of Pripyat - Original 1.6.02 (GOG)");
        let anomaly = install(Game::Anomaly, Edition::Original, Store::Unknown, "");
        assert_eq!(describe(&anomaly), "Anomaly (unknown)");
    }

    #[test]
    fn one_install_per_name() {
        let installs = [
            install(Game::CallOfPripyat, Edition::Original, Store::Gog, ""),
            install(Game::CallOfPripyat, Edition::Original, Store::Steam, ""),
            install(Game::ShadowOfChernobyl, Edition::Enhanced, Store::Steam, ""),
        ];
        assert_eq!(installed_names(&installs), ["cop_original", "soc_ee"]);
        let all = select("all", &installs).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].store, Store::Gog);
        assert_eq!(
            select("SOC_EE", &installs).unwrap()[0].game,
            Game::ShadowOfChernobyl
        );
        assert!(
            select("cs_original", &installs)
                .unwrap_err()
                .contains("'cs_original'")
        );
    }

    #[test]
    fn convert_options() {
        let (request, warnings) =
            ConvertRequest::from_words(["glb", "level=Zaton", "steps=textures,bogus,models", "x"]);
        assert!(request.write_glb && request.enhance_textures);
        assert_eq!(request.levels, ["Zaton"]);
        assert_eq!(request.steps, STEP_TEXTURES | STEP_MODELS);
        assert_eq!(
            warnings,
            ["Unknown step 'bogus' ignored", "Unknown option 'x' ignored"]
        );
        let (request, _) = ConvertRequest::from_words(["ENHANCE=0"]);
        assert!(!request.enhance_textures);
        assert_eq!(request.steps, STEP_ALL);
        assert_eq!(
            step_names(STEP_TEXTURES | STEP_LEVELS | (1 << 30)),
            "textures,levels"
        );
    }

    #[test]
    fn the_data_root_is_found_above() {
        let base = std::env::temp_dir().join(format!("noolith-game-root-{}", std::process::id()));
        let deep = base
            .join("Rust")
            .join("noolith-bevy")
            .join("target")
            .join("release");
        std::fs::create_dir_all(&deep).unwrap();
        let user = Some(PathBuf::from("/user/Noolith"));
        assert_eq!(
            default_data_root_from(std::slice::from_ref(&deep), user.clone()),
            PathBuf::from("/user/Noolith/ConvertedData")
        );
        std::fs::create_dir_all(base.join("ConvertedData")).unwrap();
        assert_eq!(
            default_data_root_from(&[deep], user),
            base.join("ConvertedData")
        );
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn what_a_level_needs_converted_first() {
        let dir = std::env::temp_dir().join(format!("noolith-game-before-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Nothing converted: everything.
        assert_eq!(
            before_loading(&dir),
            BeforeLoading::Convert {
                steps: STEP_ALL,
                source_changed: false
            }
        );
        std::fs::write(
            dir.join("animations.json"),
            "{\"version\": 1, \"sets\": []}",
        )
        .unwrap();
        assert_eq!(json_version(&dir.join("animations.json")), 1.0);
        assert_eq!(json_version(&dir.join("physics.json")), -1.0);
        std::fs::write(dir.join("models.json"), "{\"models\": []}").unwrap();
        assert_eq!(json_version(&dir.join("models.json")), 0.0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
