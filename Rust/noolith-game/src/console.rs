//! Developer console command parsing, `noolith.Test` unattended run plans, tab
//! completion, and `.ntex` texture auditing: the plain-Rust part of Unreal's
//! `NoolithTestRunner.cpp`, `NoolithTestBootstrap.cpp` and the console commands
//! across `Source/Noolith/` (on the `unreal-last` branch).

use std::path::{Path, PathBuf};

use noolith_data::game_install::GameInstall;
use noolith_data::texture::{PixelFormat, TextureKind, read_ntex};

use crate::games::{list_game_levels, list_levels};
use crate::installs;
use crate::progress::{LogLevel, Progress};
use crate::settings::all_settings;

/// Help entry for one console command (`FAutoConsoleCommand` in Unreal).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandHelp {
    pub name: &'static str,
    pub usage: &'static str,
    pub summary: &'static str,
}

/// Every built-in console command supported by the Bevy front end.
pub const COMMANDS: &[CommandHelp] = &[
    CommandHelp {
        name: "help",
        usage: "help [filter]",
        summary: "list console commands and noolith.* settings (optionally matching filter)",
    },
    CommandHelp {
        name: "clear",
        usage: "clear",
        summary: "clear the console log",
    },
    CommandHelp {
        name: "quit",
        usage: "quit",
        summary: "close Noolith",
    },
    CommandHelp {
        name: "noolith.Levels",
        usage: "noolith.Levels",
        summary: "list converted games and their levels, and installed games not yet converted",
    },
    CommandHelp {
        name: "noolith.ListLevels",
        usage: "noolith.ListLevels",
        summary: "list the converted levels for the active game",
    },
    CommandHelp {
        name: "noolith.LoadLevel",
        usage: "noolith.LoadLevel [game] <level>",
        summary: "load a converted level (converting outdated game data first if needed)",
    },
    CommandHelp {
        name: "noolith.MainMenu",
        usage: "noolith.MainMenu [game|on|off]",
        summary: "open or close a game's own scripted main menu",
    },
    CommandHelp {
        name: "noolith.DetectGames",
        usage: "noolith.DetectGames",
        summary: "list S.T.A.L.K.E.R. installs found through GOG, Steam, Epic and added folders",
    },
    CommandHelp {
        name: "noolith.Convert",
        usage: "noolith.Convert <name|folder|all> [glb] [enhance=0] [level=<name>] [steps=...]",
        summary: "convert a game install into ConvertedData/<name> in the background",
    },
    CommandHelp {
        name: "noolith.AddGame",
        usage: "noolith.AddGame <folder>",
        summary: "add a game folder the stores don't know about",
    },
    CommandHelp {
        name: "noolith.RemoveGame",
        usage: "noolith.RemoveGame <folder>",
        summary: "forget a game folder added with noolith.AddGame",
    },
    CommandHelp {
        name: "noolith.Fly",
        usage: "noolith.Fly [0|1]",
        summary: "toggle flying (Space/E up, Ctrl/Q down, Shift faster)",
    },
    CommandHelp {
        name: "noolith.Noclip",
        usage: "noolith.Noclip [0|1]",
        summary: "toggle flying through walls",
    },
    CommandHelp {
        name: "noolith.Goto",
        usage: "noolith.Goto <x> <y> <z> [yaw] [pitch]",
        summary: "fly to X-Ray coordinates (metres, y up) and look by degrees",
    },
    CommandHelp {
        name: "noolith.Time",
        usage: "noolith.Time [hh:mm]",
        summary: "show or set the game time of day, e.g. noolith.Time 21:30",
    },
    CommandHelp {
        name: "noolith.Weather",
        usage: "noolith.Weather [name]",
        summary: "switch weather, or list the active game's weathers",
    },
    CommandHelp {
        name: "noolith.PlaySound",
        usage: "noolith.PlaySound <path>",
        summary: "play a game sound 2 m in front of the player",
    },
    CommandHelp {
        name: "noolith.SoundEnv",
        usage: "noolith.SoundEnv",
        summary: "show the sound environment (reverb preset) and surface underfoot",
    },
    CommandHelp {
        name: "noolith.ShowTexture",
        usage: "noolith.ShowTexture [path] [alpha]",
        summary: "show a converted .ntex texture on screen (no path or 'off' hides it)",
    },
    CommandHelp {
        name: "noolith.TestTextures",
        usage: "noolith.TestTextures [filter]",
        summary: "check every converted .ntex texture in the active game and report failures",
    },
    CommandHelp {
        name: "noolith.SpawnModel",
        usage: "noolith.SpawnModel <path>",
        summary: "place a converted static .nmesh model 3 m in front of the player",
    },
    CommandHelp {
        name: "noolith.SpawnCharacter",
        usage: "noolith.SpawnCharacter <model> [motion]",
        summary: "place an animated model 3 m in front of the player",
    },
    CommandHelp {
        name: "noolith.PlayMotion",
        usage: "noolith.PlayMotion <motion>",
        summary: "play a motion on animated models spawned with noolith.SpawnCharacter",
    },
    CommandHelp {
        name: "noolith.PlayParticles",
        usage: "noolith.PlayParticles <name>",
        summary: "play a particle effect or group 4 m in front of the camera",
    },
    CommandHelp {
        name: "noolith.ClearCache",
        usage: "noolith.ClearCache",
        summary: "release cached runtime models, sounds, UI textures and particles",
    },
    CommandHelp {
        name: "noolith.Lua",
        usage: "noolith.Lua <code>",
        summary: "run Lua in the active game's script engine",
    },
    CommandHelp {
        name: "noolith.CheckScripts",
        usage: "noolith.CheckScripts [run]",
        summary: "compile every script of the game (with 'run': execute top-level too)",
    },
    CommandHelp {
        name: "noolith.ScriptReport",
        usage: "noolith.ScriptReport",
        summary: "report active script state and unported engine functions used so far",
    },
    CommandHelp {
        name: "noolith.ScriptProfileNow",
        usage: "noolith.ScriptProfileNow [seconds]",
        summary: "profile the game's scripts while playing and save folded stacks",
    },
    CommandHelp {
        name: "noolith.ALifeReport",
        usage: "noolith.ALifeReport",
        summary: "report A-Life objects, squads, online entities and actor position",
    },
    CommandHelp {
        name: "noolith.ResetScripts",
        usage: "noolith.ResetScripts",
        summary: "restart the script engine so every script loads fresh",
    },
    CommandHelp {
        name: "noolith.Key",
        usage: "noolith.Key <key>",
        summary: "press a key by X-Ray's name (I, P, 1, F1, ESCAPE, RETURN)",
    },
    CommandHelp {
        name: "noolith.UiQuads",
        usage: "noolith.UiQuads",
        summary: "log the game UI's quads this frame, grouped by texture",
    },
    CommandHelp {
        name: "noolith.Shot",
        usage: "noolith.Shot [seconds] [name]",
        summary: "save a screenshot (now or after seconds) into Screenshots/",
    },
    CommandHelp {
        name: "noolith.Later",
        usage: "noolith.Later <seconds> <command...>",
        summary: "run a console command after <seconds>",
    },
    CommandHelp {
        name: "noolith.EndPlay",
        usage: "noolith.EndPlay [seconds] [quit]",
        summary: "return to Noolith's menu (or quit) after [seconds]",
    },
    CommandHelp {
        name: "noolith.Test",
        usage: "noolith.Test <game|all> [level|all] [reconvert] [noplay] [shot[=s]] [cmd=[s:]<c>] [endplay[=s]] [quit]",
        summary: "convert if needed, load each level, run commands/screenshots and return or quit",
    },
];

/// A tokenized console command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedLine {
    /// Command word as typed (without leading/trailing whitespace).
    pub command: String,
    /// Exact trimmed remainder after `command` (preserving quotes and spaces).
    pub raw_args: String,
    /// Whitespace-separated arguments with `"..."` quotes unwrapped.
    pub args: Vec<String>,
}

/// Tokenizes one console line. Returns `None` for blank or comment (`#`, `;`) lines.
pub fn split_command(line: &str) -> Option<ParsedLine> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
        return None;
    }
    let split_at = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    let command = trimmed[..split_at].to_owned();
    let raw_args = trimmed[split_at..].trim().to_owned();
    let args = split_words(&raw_args);
    Some(ParsedLine {
        command,
        raw_args,
        args,
    })
}

/// Splits `text` on whitespace while keeping `"..."` segments together.
pub fn split_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut had_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                had_quotes = true;
            }
            '\\' if in_quotes && chars.peek() == Some(&'"') => {
                current.push(chars.next().unwrap_or('"'));
            }
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() || had_quotes {
                    words.push(std::mem::take(&mut current));
                    had_quotes = false;
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() || had_quotes {
        words.push(current);
    }
    words
}

/// Matching command and setting names (sorted, canonical casing) for `Tab`
/// completion on the first word of the console input.
pub fn complete_prefix(prefix: &str) -> Vec<&'static str> {
    let lower = prefix.trim().to_ascii_lowercase();
    let mut matches: Vec<&'static str> = COMMANDS
        .iter()
        .map(|cmd| cmd.name)
        .chain(all_settings().map(|s| s.name))
        .filter(|name| name.to_ascii_lowercase().starts_with(&lower))
        .collect();
    matches.sort_by_key(|name| name.to_ascii_lowercase());
    matches.dedup();
    matches
}

/// Longest case-insensitive common prefix among completion candidates, taking
/// its characters from the first candidate.
pub fn longest_common_prefix<'a>(candidates: &[&'a str]) -> &'a str {
    let Some(&first) = candidates.first() else {
        return "";
    };
    let mut end = first.len();
    for &other in &candidates[1..] {
        let mut shared = 0;
        for (a, b) in first[..end].chars().zip(other.chars()) {
            if a.eq_ignore_ascii_case(&b) {
                shared += a.len_utf8();
            } else {
                break;
            }
        }
        end = shared;
    }
    &first[..end]
}

/// Parses `noolith.Later <seconds> <command...>` (`NoolithTestBootstrap.cpp`).
pub fn parse_later(raw_args: &str) -> Result<(f32, String), &'static str> {
    let trimmed = raw_args.trim();
    let Some(split) = trimmed.find(char::is_whitespace) else {
        return Err("Usage: noolith.Later <seconds> <command...>");
    };
    let Ok(seconds) = trimmed[..split].parse::<f32>() else {
        return Err("Usage: noolith.Later <seconds> <command...>");
    };
    let command = trimmed[split..].trim();
    if command.is_empty() || !seconds.is_finite() {
        return Err("Usage: noolith.Later <seconds> <command...>");
    }
    Ok((seconds.max(0.0), command.to_owned()))
}

/// Parsed arguments for `noolith.Shot [seconds] [name]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShotArgs {
    pub delay: f32,
    pub name: Option<String>,
}

/// Parses `noolith.Shot [seconds] [name]` (`NoolithTestBootstrap.cpp`).
pub fn parse_shot(args: &[String]) -> ShotArgs {
    let Some(first) = args.first() else {
        return ShotArgs::default();
    };
    if let Ok(seconds) = first.parse::<f32>()
        && seconds.is_finite()
        && seconds >= 0.0
    {
        ShotArgs {
            delay: seconds,
            name: args.get(1).cloned().filter(|s| !s.is_empty()),
        }
    } else {
        ShotArgs {
            delay: 0.0,
            name: Some(first.clone()).filter(|s| !s.is_empty()),
        }
    }
}

/// Parsed arguments for `noolith.EndPlay [seconds] [quit]`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EndPlayArgs {
    pub delay: f32,
    pub quit: bool,
}

/// Parses `noolith.EndPlay [seconds] [quit]` (`NoolithTestRunner.cpp`).
pub fn parse_end_play(args: &[String]) -> EndPlayArgs {
    let mut out = EndPlayArgs::default();
    for arg in args {
        if arg.eq_ignore_ascii_case("quit") {
            out.quit = true;
        } else if let Ok(seconds) = arg.parse::<f32>()
            && seconds.is_finite()
        {
            out.delay = seconds.max(0.0);
        }
    }
    out
}

/// Target coordinates for `noolith.Goto`: X-Ray position (metres, y up) and
/// optional yaw/pitch in degrees (the same convention as `--camera`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GotoTarget {
    pub position: [f32; 3],
    pub yaw_deg: Option<f32>,
    pub pitch_deg: Option<f32>,
}

/// Parses `noolith.Goto <x> <y> <z> [yaw] [pitch]` (or comma-separated
/// `<x,y,z[,yaw,pitch]>`).
pub fn parse_goto(args: &[String]) -> Option<GotoTarget> {
    let parts: Vec<f32> = args
        .iter()
        .flat_map(|arg| arg.split(','))
        .filter(|part| !part.is_empty())
        .map(str::parse::<f32>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if parts.len() < 3 || parts.iter().any(|v| !v.is_finite()) {
        return None;
    }
    Some(GotoTarget {
        position: [parts[0], parts[1], parts[2]],
        yaw_deg: parts.get(3).copied(),
        pitch_deg: parts.get(4).copied(),
    })
}

/// One command queued for a `noolith.Test` level run (`cmd=[seconds:]<command>`).
#[derive(Clone, Debug, PartialEq)]
pub struct TimedCommand {
    pub delay: f32,
    pub command: String,
}

/// Parsed `noolith.Test` specification (`NoolithTestRunner.cpp`).
#[derive(Clone, Debug, PartialEq)]
pub struct TestSpec {
    pub game: String,
    /// Specific level name, `"all"`, or empty when `play` is false.
    pub level: String,
    pub reconvert: bool,
    pub play: bool,
    pub shot_delay: Option<f32>,
    pub end_play_delay: Option<f32>,
    pub quit_at_end: bool,
    pub commands: Vec<TimedCommand>,
}

/// Parses `cmd=[seconds:]<command>` with `+` expanded to spaces
/// (`NoolithTestRunner.cpp:395-406`).
pub fn parse_test_cmd_option(body: &str) -> Option<TimedCommand> {
    let expanded = body.replace('+', " ");
    let (delay, command) = match expanded.split_once(':') {
        Some((head, rest))
            if !head.is_empty()
                && head
                    .parse::<f32>()
                    .is_ok_and(|seconds| seconds.is_finite() && seconds >= 0.0) =>
        {
            (head.parse::<f32>().unwrap_or(0.0).max(0.0), rest.trim())
        }
        _ => (0.0, expanded.trim()),
    };
    (!command.is_empty()).then(|| TimedCommand {
        delay,
        command: command.to_owned(),
    })
}

/// Parses the arguments of `noolith.Test` or `--test` (`NoolithTestRunner.cpp`).
pub fn parse_test_args(args: &[String]) -> Result<TestSpec, String> {
    let mut game = String::new();
    let mut level = String::new();
    let mut reconvert = false;
    let mut play = true;
    let mut shot_delay = None;
    let mut end_play_delay = None;
    let mut quit_at_end = false;
    let mut commands = Vec::new();

    for raw in args {
        let lower = raw.to_ascii_lowercase();
        if lower == "reconvert" {
            reconvert = true;
        } else if lower == "noplay" {
            play = false;
        } else if lower == "quit" {
            quit_at_end = true;
        } else if lower == "shot" {
            shot_delay = Some(5.0);
        } else if let Some(rest) = lower.strip_prefix("shot=") {
            let seconds = rest.parse::<f32>().unwrap_or(5.0);
            shot_delay = Some(if seconds.is_finite() {
                seconds.max(0.5)
            } else {
                5.0
            });
        } else if lower == "endplay" {
            end_play_delay = Some(3.0);
        } else if let Some(rest) = lower.strip_prefix("endplay=") {
            let seconds = rest.parse::<f32>().unwrap_or(3.0);
            end_play_delay = Some(if seconds.is_finite() {
                seconds.max(0.5)
            } else {
                3.0
            });
        } else if lower.starts_with("cmd=") {
            if let Some(cmd) = parse_test_cmd_option(&raw[4..]) {
                commands.push(cmd);
            }
        } else if game.is_empty() {
            game = lower;
        } else if level.is_empty() {
            level = lower;
        } else {
            return Err(format!("unknown noolith.Test option '{raw}'"));
        }
    }

    if game.is_empty() {
        return Err(
            "Usage: noolith.Test <game|all> [level|all] [reconvert] [noplay] [shot[=s]] \
             [cmd=[s:]<c>] [endplay[=s]] [quit]"
                .to_owned(),
        );
    }
    if level.is_empty() && play {
        level = "all".to_owned();
    }

    Ok(TestSpec {
        game,
        level,
        reconvert,
        play,
        shot_delay,
        end_play_delay,
        quit_at_end,
        commands,
    })
}

/// Concrete games and `(game, level)` pairs resolved from a [`TestSpec`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TestTargets {
    /// Games requested (in execution order).
    pub games: Vec<String>,
    /// `(game, level)` pairs to load when `spec.play` is true.
    pub levels: Vec<(String, String)>,
}

/// Resolves `"all"` or a named game/level against `data_root` and detected
/// `installs` (`FNoolithTestRunner::Start` in `NoolithTestRunner.cpp`).
pub fn resolve_test_targets(
    spec: &TestSpec,
    data_root: &Path,
    detected: &[GameInstall],
) -> Result<TestTargets, String> {
    let mut games = Vec::new();
    if spec.game == "all" {
        for name in installs::installed_names(detected) {
            if !games.contains(&name) {
                games.push(name);
            }
        }
        for (converted, _) in list_levels(data_root) {
            if !games.contains(&converted) {
                games.push(converted);
            }
        }
        if games.is_empty() {
            return Err(format!(
                "no S.T.A.L.K.E.R. installs or converted games found in {}",
                data_root.display()
            ));
        }
    } else {
        games.push(spec.game.clone());
    }

    let mut levels = Vec::new();
    if spec.play {
        for game in &games {
            let game_dir = data_root.join(game);
            if spec.level == "all" {
                for level in list_game_levels(&game_dir) {
                    levels.push((game.clone(), level));
                }
            } else {
                levels.push((game.clone(), spec.level.clone()));
            }
        }
    }
    Ok(TestTargets { games, levels })
}

/// Result of `noolith.TestTextures` (`NoolithAssetSubsystem.cpp:807`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextureAudit {
    pub loaded: usize,
    pub failed: usize,
    pub skipped: usize,
    pub failures: Vec<String>,
}

impl TextureAudit {
    pub fn summary(&self) -> String {
        format!(
            "{} loaded, {} failed, {} skipped (cube/volume)",
            self.loaded, self.failed, self.skipped
        )
    }
}

fn collect_ntex_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_ntex_files(&path, out);
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ntex"))
        {
            out.push(path);
        }
    }
}

fn mip_bytes(format: PixelFormat, width: u32, height: u32) -> u64 {
    let blocks = u64::from(width.div_ceil(4)) * u64::from(height.div_ceil(4));
    let pixels = u64::from(width) * u64::from(height);
    match format {
        PixelFormat::Bc1 | PixelFormat::Bc4 => blocks * 8,
        PixelFormat::Bc2 | PixelFormat::Bc3 | PixelFormat::Bc5 | PixelFormat::Bc7 => blocks * 16,
        PixelFormat::Rgba8 | PixelFormat::Bgra8 => pixels * 4,
        PixelFormat::G8 => pixels,
        PixelFormat::Rgba16F => pixels * 8,
        PixelFormat::Unknown => 0,
    }
}

/// Checks every `.ntex` file under `game_dir` (optionally matching `filter`,
/// case-insensitive), reporting progress and failures to `progress`.
pub fn audit_textures(game_dir: &Path, filter: &str, progress: Option<&Progress>) -> TextureAudit {
    let mut files = Vec::new();
    collect_ntex_files(game_dir, &mut files);
    let filter_lower = filter.trim().to_ascii_lowercase();
    let matching: Vec<(PathBuf, String)> = files
        .into_iter()
        .filter_map(|path| {
            let rel = path
                .strip_prefix(game_dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            (filter_lower.is_empty() || rel.to_ascii_lowercase().contains(&filter_lower))
                .then_some((path, rel))
        })
        .collect();

    let mut audit = TextureAudit::default();
    let task = progress.map(|p| p.begin("Testing textures"));
    let total = matching.len() as i64;
    for (idx, (path, rel)) in matching.iter().enumerate() {
        if let (Some(p), Some(id)) = (progress, task) {
            p.update(id, "textures", idx as i64, total);
        }
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                audit.failed += 1;
                let msg = format!("{rel}: {error}");
                if let Some(p) = progress {
                    p.log(LogLevel::Warning, &format!("  FAILED {msg}"));
                }
                audit.failures.push(msg);
                continue;
            }
        };
        let ntex = match read_ntex(&bytes) {
            Ok(ntex) => ntex,
            Err(error) => {
                audit.failed += 1;
                let msg = format!("{rel}: {error}");
                if let Some(p) = progress {
                    p.log(LogLevel::Warning, &format!("  FAILED {msg}"));
                }
                audit.failures.push(msg);
                continue;
            }
        };
        let img = &ntex.image;
        if img.kind != TextureKind::Texture2D {
            audit.skipped += 1;
            continue;
        }
        if img.format == PixelFormat::Unknown || img.mips.is_empty() {
            audit.failed += 1;
            let msg = format!("{rel}: unsupported format or empty mip chain");
            if let Some(p) = progress {
                p.log(LogLevel::Warning, &format!("  FAILED {msg}"));
            }
            audit.failures.push(msg);
            continue;
        }
        let mut expected = 0u64;
        let mut ok = true;
        for (level, mip) in img.mips.iter().enumerate() {
            let w = (img.width >> level).max(1);
            let h = (img.height >> level).max(1);
            let size = mip_bytes(img.format, w, h);
            if (mip.width, mip.height) != (w, h) || mip.data_size != size {
                ok = false;
                break;
            }
            expected += size;
        }
        if !ok || expected != img.data.len() as u64 {
            audit.failed += 1;
            let msg = format!("{rel}: mip table size mismatch");
            if let Some(p) = progress {
                p.log(LogLevel::Warning, &format!("  FAILED {msg}"));
            }
            audit.failures.push(msg);
        } else {
            audit.loaded += 1;
        }
    }
    if let (Some(p), Some(id)) = (progress, task) {
        p.update(id, "textures", total, total);
        p.end(id, &audit.summary(), audit.failed == 0);
    }
    audit
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::texture::{NtexMip, TextureImage, TextureRole, write_ntex};

    #[test]
    fn splits_commands_preserving_raw_tail_and_quotes() {
        assert_eq!(split_command("   "), None);
        assert_eq!(split_command("# comment"), None);

        let lua = split_command("  noolith.Lua   return 2 + 2  ").unwrap();
        assert_eq!(lua.command, "noolith.Lua");
        assert_eq!(lua.raw_args, "return 2 + 2");
        assert_eq!(lua.args, ["return", "2", "+", "2"]);

        let quoted =
            split_command(r#"noolith.AddGame "C:\Program Files\S.T.A.L.K.E.R. Anomaly""#).unwrap();
        assert_eq!(quoted.args, [r"C:\Program Files\S.T.A.L.K.E.R. Anomaly"]);
    }

    #[test]
    fn tab_completion_covers_commands_and_settings() {
        let matches = complete_prefix("noolith.gpu");
        assert!(matches.contains(&"noolith.GpuParticles"));
        assert!(matches.contains(&"noolith.GpuTextures"));
        assert_eq!(longest_common_prefix(&matches), "noolith.Gpu");

        let single = complete_prefix("noolith.scriptreport");
        assert_eq!(single, ["noolith.ScriptReport"]);
    }

    #[test]
    fn parses_later_shot_endplay_and_goto() {
        assert_eq!(
            parse_later("2.5 noolith.Time 21:30").unwrap(),
            (2.5, "noolith.Time 21:30".to_owned())
        );
        assert!(parse_later("2.5").is_err());

        assert_eq!(
            parse_shot(&["3".into(), "zaton_night".into()]),
            ShotArgs {
                delay: 3.0,
                name: Some("zaton_night".into()),
            }
        );
        assert_eq!(
            parse_shot(&["custom_name".into()]),
            ShotArgs {
                delay: 0.0,
                name: Some("custom_name".into()),
            }
        );

        assert_eq!(
            parse_end_play(&["4".into(), "QUIT".into()]),
            EndPlayArgs {
                delay: 4.0,
                quit: true,
            }
        );

        assert_eq!(
            parse_goto(&[
                "-69".into(),
                "-4".into(),
                "455".into(),
                "90".into(),
                "-10".into()
            ]),
            Some(GotoTarget {
                position: [-69.0, -4.0, 455.0],
                yaw_deg: Some(90.0),
                pitch_deg: Some(-10.0),
            })
        );
        assert_eq!(
            parse_goto(&["1,2,3".into()]),
            Some(GotoTarget {
                position: [1.0, 2.0, 3.0],
                yaw_deg: None,
                pitch_deg: None,
            })
        );
    }

    #[test]
    fn parses_noolith_test_options_and_timed_commands() {
        let args: Vec<String> = [
            "cop_original",
            "zaton",
            "reconvert",
            "shot=4",
            "cmd=1.5:noolith.Time+21:30",
            "cmd=noolith.Weather+default_rain",
            "endplay=6",
            "quit",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let spec = parse_test_args(&args).unwrap();
        assert_eq!(spec.game, "cop_original");
        assert_eq!(spec.level, "zaton");
        assert!(spec.reconvert && spec.play && spec.quit_at_end);
        assert_eq!(spec.shot_delay, Some(4.0));
        assert_eq!(spec.end_play_delay, Some(6.0));
        assert_eq!(
            spec.commands,
            [
                TimedCommand {
                    delay: 1.5,
                    command: "noolith.Time 21:30".to_owned(),
                },
                TimedCommand {
                    delay: 0.0,
                    command: "noolith.Weather default_rain".to_owned(),
                },
            ]
        );

        let noplay = parse_test_args(&["all".into(), "noplay".into()]).unwrap();
        assert!(!noplay.play);
        assert_eq!(noplay.level, "");
    }

    #[test]
    fn audits_converted_ntex_textures() {
        let dir = std::env::temp_dir().join(format!("noolith-tex-audit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("textures/wood")).unwrap();
        std::fs::create_dir_all(dir.join("textures/sky")).unwrap();

        let valid = TextureImage {
            format: PixelFormat::Rgba8,
            kind: TextureKind::Texture2D,
            width: 2,
            height: 2,
            depth: 1,
            faces: 1,
            has_alpha: false,
            mips: vec![
                NtexMip {
                    width: 2,
                    height: 2,
                    depth: 1,
                    reserved: 0,
                    data_size: 16,
                },
                NtexMip {
                    width: 1,
                    height: 1,
                    depth: 1,
                    reserved: 0,
                    data_size: 4,
                },
            ],
            data: vec![255; 20],
            ..TextureImage::default()
        };
        let bytes = write_ntex(&valid, TextureRole::Diffuse);
        std::fs::write(dir.join("textures/wood/board.ntex"), &bytes).unwrap();

        let mut cube = valid.clone();
        cube.kind = TextureKind::Cube;
        cube.faces = 6;
        for mip in &mut cube.mips {
            mip.data_size *= 6;
        }
        cube.data = vec![128; 120];
        let bytes = write_ntex(&cube, TextureRole::Sky);
        std::fs::write(dir.join("textures/sky/sky_cube.ntex"), &bytes).unwrap();

        std::fs::write(dir.join("textures/wood/corrupt.ntex"), b"bad").unwrap();

        let audit = audit_textures(&dir, "", None);
        assert_eq!(audit.loaded, 1);
        assert_eq!(audit.skipped, 1);
        assert_eq!(audit.failed, 1);
        assert!(audit.failures[0].contains("textures/wood/corrupt.ntex"));

        let filtered = audit_textures(&dir, "board", None);
        assert_eq!(filtered.loaded, 1);
        assert_eq!(filtered.failed, 0);
        assert_eq!(filtered.skipped, 0);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
