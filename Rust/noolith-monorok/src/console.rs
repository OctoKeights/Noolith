//! Interactive developer console and on-screen debug texture viewer on Monorok:
//! port of Unreal's runtime `noolith.*` console commands (`Source/Noolith/`,
//! `NoolithTestBootstrap.cpp`, `NoolithDebugHUD.cpp` on `unreal-last`) and
//! `console.rs` (on `bevy-last`).

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

use monorok::EngineAssetStore;
use monorok::core::{Vec2, Vec4};
use monorok::input::InputEvent;
use monorok::ui::{FlexDirection, Sprite, SpriteBatcher, UiNodeId, UiStyle, UiTree};
use noolith_data::texture_enhance::decode_ntex;
use noolith_data::ui::input::key_code_from_name;
use noolith_game::console::{
    COMMANDS, audit_textures, complete_prefix, longest_common_prefix, parse_end_play, parse_goto,
    parse_later, parse_shot, parse_test_args, split_command,
};
use noolith_game::game_ui::{UiCommand, parse_console_command};
use noolith_game::games::{list_game_levels, list_levels, unconverted};
use noolith_game::installs::{self, ConvertRequest};
use noolith_game::materials::texture_key;
use noolith_game::settings::{all_settings, setting};

use crate::menu::MenuState;
use crate::shell::Shell;
use crate::test_run::{PendingShots, TestSequence, start_test_sequence};
use crate::ui::{add_column, add_heading, add_label};
use crate::{AppState, LevelChoice, choice, log_info, log_warn};

const MAX_LOG_LINES: usize = 200;
const MAX_HISTORY: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsoleTone {
    Echo,
    Info,
    Warn,
}

#[derive(Clone, Debug)]
pub struct ShownTexture {
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub alpha: bool,
    pub texture_id: u32,
}

/// Immediate host actions requested by console commands during `ConsoleState::step`.
#[derive(Clone, Debug, PartialEq)]
pub enum ConsoleEffect {
    LoadLevel(LevelChoice),
    ReturnToMenu,
    QuitApp,
    MainMenu(Option<String>),
    SetFly(Option<bool>),
    SetNoclip(Option<bool>),
    TeleportCamera([f32; 3], Option<(f32, f32)>),
    ShowPosition,
    TimeCommand(String),
    WeatherCommand(String),
    PlaySound(String),
    SoundEnv,
    SpawnStaticModel(String),
    SpawnCharacter(String, String),
    PlayMotion(String),
    PlayParticles(String),
    ClearRuntimeCache,
    RunLua(String),
    CheckScripts(bool),
    ScriptReport,
    ScriptProfileNow(f32),
    ALifeReport,
    ResetScripts,
    PressKey(i32),
    UiQuads,
    UiCommand(UiCommand),
}

#[derive(Debug, Default)]
pub struct ConsoleState {
    pub open: bool,
    lines: VecDeque<(String, ConsoleTone)>,
    history: Vec<String>,
    history_cursor: Option<usize>,
    saved_draft: String,
    pub draft: String,
    pending: VecDeque<String>,
    pending_on_play: VecDeque<String>,
    later: Vec<(f32, String)>,
    end_play: Option<(f32, bool)>,
    pub shown_texture: Option<ShownTexture>,
}

fn resolve_ntex_path(game_dir: &Path, raw: &str) -> Option<(String, PathBuf)> {
    let key = texture_key(raw)?;
    let direct = game_dir.join(format!("{key}.ntex"));
    if direct.is_file() {
        return Some((key, direct));
    }
    if !key.starts_with("textures/") {
        let under = game_dir.join(format!("textures/{key}.ntex"));
        if under.is_file() {
            return Some((format!("textures/{key}"), under));
        }
    }
    Some((key, direct))
}

impl ConsoleState {
    pub fn log(&mut self, tone: ConsoleTone, message: impl Into<String>) {
        let text = message.into();
        for line in text.lines() {
            if self.lines.len() >= MAX_LOG_LINES {
                self.lines.pop_front();
            }
            self.lines.push_back((line.to_owned(), tone));
        }
    }

    pub fn clear_lines(&mut self) {
        self.lines.clear();
    }

    #[must_use]
    pub fn lines(&self) -> &VecDeque<(String, ConsoleTone)> {
        &self.lines
    }

    pub fn queue(&mut self, command: impl Into<String>) {
        let cmd = command.into();
        if !cmd.trim().is_empty() {
            self.pending.push_back(cmd);
        }
    }

    pub fn queue_on_play(&mut self, command: impl Into<String>) {
        let cmd = command.into();
        if !cmd.trim().is_empty() {
            self.pending_on_play.push_back(cmd);
        }
    }

    pub fn queue_later(&mut self, seconds: f32, command: impl Into<String>) {
        let cmd = command.into();
        if !cmd.trim().is_empty() {
            self.later.push((seconds.max(0.0), cmd));
        }
    }

    pub fn flush_on_play(&mut self) {
        while let Some(cmd) = self.pending_on_play.pop_front() {
            self.pending.push_back(cmd);
        }
    }

    fn submit_draft(&mut self) {
        let submitted = self.draft.trim().to_owned();
        self.draft.clear();
        self.saved_draft.clear();
        self.history_cursor = None;
        if !submitted.is_empty() {
            if self.history.last() != Some(&submitted) {
                if self.history.len() >= MAX_HISTORY {
                    self.history.remove(0);
                }
                self.history.push(submitted.clone());
            }
            self.log(ConsoleTone::Echo, format!("> {submitted}"));
            self.queue(submitted);
        }
    }

    /// Processes keyboard input for toggling (`` ` `` / `~` / `KeyCode::Backquote`),
    /// `ArrowUp` / `ArrowDown` command history recall, typing, Tab completion,
    /// Backspace/Delete editing, and Enter submission.
    pub fn handle_input(&mut self, events: &[InputEvent]) {
        use monorok::input::KeyCode;

        let mut toggled_by_key = false;
        let mut handled_tab = false;
        let mut handled_enter = false;
        let mut handled_erase = false;
        for ev in events {
            match *ev {
                InputEvent::KeyPressed(KeyCode::Backquote) => {
                    self.open = !self.open;
                    self.history_cursor = None;
                    toggled_by_key = true;
                }
                InputEvent::TextInput('`' | '~') if !toggled_by_key => {
                    self.open = !self.open;
                    self.history_cursor = None;
                }
                InputEvent::KeyPressed(KeyCode::Escape) if self.open => {
                    self.open = false;
                    self.history_cursor = None;
                }
                InputEvent::KeyPressed(KeyCode::ArrowUp)
                    if self.open && !self.history.is_empty() =>
                {
                    match self.history_cursor {
                        None => {
                            self.saved_draft = self.draft.clone();
                            let idx = self.history.len() - 1;
                            self.history_cursor = Some(idx);
                            self.draft.clone_from(&self.history[idx]);
                        }
                        Some(idx) if idx > 0 => {
                            self.history_cursor = Some(idx - 1);
                            self.draft.clone_from(&self.history[idx - 1]);
                        }
                        Some(_) => {}
                    }
                }
                InputEvent::KeyPressed(KeyCode::ArrowDown) if self.open => {
                    if let Some(idx) = self.history_cursor {
                        if idx + 1 < self.history.len() {
                            self.history_cursor = Some(idx + 1);
                            self.draft.clone_from(&self.history[idx + 1]);
                        } else {
                            self.history_cursor = None;
                            self.draft = std::mem::take(&mut self.saved_draft);
                        }
                    }
                }
                InputEvent::KeyPressed(KeyCode::Tab) if self.open => {
                    self.complete_draft();
                    handled_tab = true;
                }
                InputEvent::TextInput('\t') if self.open && !handled_tab => {
                    self.complete_draft();
                }
                InputEvent::KeyPressed(KeyCode::Enter | KeyCode::NumpadEnter) if self.open => {
                    self.submit_draft();
                    handled_enter = true;
                }
                InputEvent::TextInput('\r' | '\n') if self.open && !handled_enter => {
                    self.submit_draft();
                }
                InputEvent::KeyPressed(KeyCode::Backspace | KeyCode::Delete) if self.open => {
                    self.draft.pop();
                    self.history_cursor = None;
                    handled_erase = true;
                }
                InputEvent::TextInput('\u{0008}') if self.open && !handled_erase => {
                    self.draft.pop();
                    self.history_cursor = None;
                }
                InputEvent::TextInput(ch)
                    if self.open && !ch.is_control() && !matches!(ch, '`' | '~') =>
                {
                    self.draft.push(ch);
                    self.history_cursor = None;
                }
                _ => {}
            }
        }
    }

    pub fn complete_draft(&mut self) {
        let prefix = self.draft.trim();
        let matches = complete_prefix(prefix);
        if matches.is_empty() {
            return;
        }
        if matches.len() == 1 {
            self.draft = format!("{} ", matches[0]);
        } else {
            let lcp = longest_common_prefix(&matches);
            if lcp.len() > prefix.len() {
                self.draft = lcp.to_owned();
            }
            self.log(ConsoleTone::Info, matches.join("  "));
        }
    }

    /// Advances `noolith.Later` and `noolith.EndPlay` timers and executes all
    /// queued console commands.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        dt: f32,
        state: AppState,
        active_choice: Option<&LevelChoice>,
        scripts_game: Option<(&str, &Path)>,
        shell: &mut Shell,
        menu: &mut MenuState,
        shots: &mut PendingShots,
        test_seq: &mut Option<TestSequence>,
        assets: &mut EngineAssetStore,
    ) -> Vec<ConsoleEffect> {
        let mut effects = Vec::new();

        if state == AppState::Playing {
            self.flush_on_play();
        }

        if !self.later.is_empty() {
            let mut ready = Vec::new();
            self.later.retain_mut(|(rem, cmd)| {
                *rem -= dt;
                if *rem <= 0.0 {
                    ready.push(std::mem::take(cmd));
                    false
                } else {
                    true
                }
            });
            for cmd in ready {
                self.queue(cmd);
            }
        }

        if let Some((ref mut rem, quit)) = self.end_play {
            *rem -= dt;
            if *rem <= 0.0 {
                self.end_play = None;
                effects.push(if quit {
                    ConsoleEffect::QuitApp
                } else {
                    ConsoleEffect::ReturnToMenu
                });
            }
        }

        while let Some(raw) = self.pending.pop_front() {
            self.execute_one(
                &raw,
                state,
                active_choice,
                scripts_game,
                shell,
                menu,
                shots,
                test_seq,
                assets,
                &mut effects,
            );
        }

        effects
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn execute_one(
        &mut self,
        raw: &str,
        _state: AppState,
        active_choice: Option<&LevelChoice>,
        scripts_game: Option<(&str, &Path)>,
        shell: &mut Shell,
        menu: &mut MenuState,
        shots: &mut PendingShots,
        test_seq: &mut Option<TestSequence>,
        assets: &mut EngineAssetStore,
        effects: &mut Vec<ConsoleEffect>,
    ) {
        let Some(parsed) = split_command(raw) else {
            return;
        };
        let name = parsed.command.as_str();
        let rest = parsed.raw_args.as_str();

        let active_game_info = || -> Option<(String, PathBuf)> {
            if let Some(ch) = active_choice {
                return Some((ch.game.clone(), ch.game_dir.clone()));
            }
            scripts_game.map(|(g, d)| (g.to_owned(), d.to_path_buf()))
        };

        // Check if `name` is a setting (`noolith.*` in `SETTINGS`).
        if let Some(spec) = setting(name) {
            if let Some(first) = parsed.args.first() {
                let parsed_val = match first.to_ascii_lowercase().as_str() {
                    "on" | "true" => Some(1.0),
                    "off" | "false" => Some(0.0),
                    _ => first.parse::<f32>().ok().filter(|v| v.is_finite()),
                };
                if let Some(v) = parsed_val {
                    shell.settings.set(spec.name, v);
                    shell
                        .load_times
                        .set_enabled(shell.settings.is_on("noolith.LoadTimes"));
                    shell.save_settings();
                    let actual = shell.settings.get(spec.name);
                    let msg = format!("{} = {actual} ({})", spec.name, spec.label);
                    log_info!("{msg}");
                    self.log(ConsoleTone::Info, msg);
                } else {
                    self.log(
                        ConsoleTone::Warn,
                        format!(
                            "Usage: {} <number> (range {}..{})",
                            spec.name, spec.min, spec.max
                        ),
                    );
                }
            } else {
                let val = shell.settings.get(spec.name);
                let range = if spec.toggle {
                    format!("0|1, default {}", spec.default)
                } else {
                    format!("{}..{}, default {}", spec.min, spec.max, spec.default)
                };
                let msg = format!("{} = {val} ({}; {range})", spec.name, spec.label);
                log_info!("{msg}");
                self.log(ConsoleTone::Info, msg);
            }
            return;
        }

        match name.to_ascii_lowercase().as_str() {
            "noolith.help" | "help" | "?" => {
                let needle = parsed
                    .args
                    .first()
                    .map_or("", String::as_str)
                    .trim()
                    .to_ascii_lowercase();
                let mut count = 0usize;
                for cmd in COMMANDS {
                    if needle.is_empty()
                        || cmd.name.to_ascii_lowercase().contains(&needle)
                        || cmd.summary.to_ascii_lowercase().contains(&needle)
                    {
                        self.log(
                            ConsoleTone::Info,
                            format!("  {:<28} - {}", cmd.usage, cmd.summary),
                        );
                        count += 1;
                    }
                }
                for spec in all_settings() {
                    if needle.is_empty()
                        || spec.name.to_ascii_lowercase().contains(&needle)
                        || spec.label.to_ascii_lowercase().contains(&needle)
                    {
                        self.log(
                            ConsoleTone::Info,
                            format!(
                                "  {:<28} = {} ({})",
                                spec.name,
                                shell.settings.get(spec.name),
                                spec.label
                            ),
                        );
                        count += 1;
                    }
                }
                if count == 0 {
                    self.log(
                        ConsoleTone::Info,
                        format!("No commands or settings matching '{rest}'."),
                    );
                }
            }
            "noolith.clear" | "clear" | "cls" => self.clear_lines(),
            "noolith.quit" | "quit" | "exit" => effects.push(ConsoleEffect::QuitApp),
            "noolith.menu" => effects.push(ConsoleEffect::ReturnToMenu),
            "noolith.mainmenu" => {
                let arg = parsed.args.first().cloned();
                effects.push(ConsoleEffect::MainMenu(arg));
            }
            "noolith.dataroot" => {
                let trimmed = rest.trim().trim_matches('"');
                if !trimmed.is_empty() {
                    shell.data_root = PathBuf::from(trimmed);
                    menu.request_rescan();
                }
                let msg = format!("noolith.DataRoot = {}", shell.data_root.display());
                log_info!("{msg}");
                self.log(ConsoleTone::Info, msg);
            }
            "noolith.settings" => {
                for spec in all_settings() {
                    let val = shell.settings.get(spec.name);
                    self.log(ConsoleTone::Info, format!("{} = {val}", spec.name));
                }
            }
            "noolith.savesettings" => {
                shell.save_settings();
                self.log(ConsoleTone::Info, "Saved Settings.ini");
            }
            "noolith.resetsettings" => {
                shell.settings = noolith_game::settings::Settings::new();
                shell.save_settings();
                self.log(ConsoleTone::Info, "Reset settings to defaults");
            }
            "noolith.levels" => {
                let converted = list_levels(&shell.data_root);
                let mut by_game: BTreeMap<String, Vec<String>> = BTreeMap::new();
                for (g, l) in converted {
                    by_game.entry(g).or_default().push(l);
                }
                if by_game.is_empty() {
                    self.log(
                        ConsoleTone::Info,
                        format!("No converted levels in {}.", shell.data_root.display()),
                    );
                } else {
                    for (g, lvls) in &by_game {
                        self.log(
                            ConsoleTone::Info,
                            format!("  {g} ({}): {}", lvls.len(), lvls.join(", ")),
                        );
                    }
                }
                let detected =
                    installs::installed_names(&installs::detect(shell.settings.game_folders()));
                let missing = unconverted(&shell.data_root, &detected);
                if !missing.is_empty() {
                    self.log(
                        ConsoleTone::Info,
                        format!("Installed, not yet converted: {}", missing.join(", ")),
                    );
                }
            }
            "noolith.listlevels" => {
                if !rest.is_empty() {
                    let dir = shell.game_dir(rest);
                    let lvls = list_game_levels(&dir);
                    for l in &lvls {
                        self.log(ConsoleTone::Info, format!("  {l}"));
                    }
                    self.log(
                        ConsoleTone::Info,
                        format!("{} levels in {} ({rest})", lvls.len(), dir.display()),
                    );
                } else if let Some((game, game_dir)) = active_game_info() {
                    let lvls = list_game_levels(&game_dir);
                    for l in &lvls {
                        self.log(ConsoleTone::Info, format!("  {l}"));
                    }
                    self.log(
                        ConsoleTone::Info,
                        format!("{} levels in {} ({game})", lvls.len(), game_dir.display()),
                    );
                } else {
                    let items = list_levels(&shell.data_root);
                    if items.is_empty() {
                        self.log(ConsoleTone::Info, "No converted levels found.");
                    } else {
                        for (g, l) in items {
                            self.log(ConsoleTone::Info, format!("{g} {l}"));
                        }
                    }
                }
            }
            "noolith.detectgames" | "noolith.listgames" => {
                let found = installs::detect(shell.settings.game_folders());
                if found.is_empty() {
                    self.log(
                        ConsoleTone::Info,
                        "Noolith: no S.T.A.L.K.E.R. installs found (add one with noolith.AddGame <folder>).",
                    );
                } else {
                    for inst in &found {
                        self.log(
                            ConsoleTone::Info,
                            format!(
                                "  {:<16} {} — {}",
                                inst.name(),
                                installs::describe(inst),
                                inst.root.display()
                            ),
                        );
                    }
                }
            }
            "noolith.addgame" => {
                let folder = if parsed.args.len() == 1 {
                    parsed.args[0].as_str()
                } else {
                    rest.trim()
                };
                if folder.is_empty() {
                    self.log(ConsoleTone::Warn, "Usage: noolith.AddGame <folder>");
                    return;
                }
                match installs::add_game_folder(&mut shell.settings, folder) {
                    Ok(game_name) => {
                        shell.save_settings();
                        menu.request_rescan();
                        let msg = format!(
                            "Noolith: added {folder} as {game_name}. Convert it with: noolith.Convert {game_name}"
                        );
                        shell.report(&msg, false);
                        self.log(ConsoleTone::Info, msg);
                    }
                    Err(err) => {
                        let msg = format!("Noolith: {err}");
                        shell.report(&msg, true);
                        self.log(ConsoleTone::Warn, msg);
                    }
                }
            }
            "noolith.removegame" => {
                let folder = if parsed.args.len() == 1 {
                    parsed.args[0].as_str()
                } else {
                    rest.trim()
                };
                if folder.is_empty() {
                    self.log(ConsoleTone::Warn, "Usage: noolith.RemoveGame <folder>");
                    return;
                }
                if shell.settings.remove_game_folder(folder) {
                    shell.save_settings();
                    menu.request_rescan();
                    self.log(ConsoleTone::Info, format!("Noolith: removed {folder}"));
                } else {
                    self.log(
                        ConsoleTone::Warn,
                        format!("Noolith: {folder} wasn't in the added game folders"),
                    );
                }
            }
            "noolith.convert" => {
                let Some(target) = parsed.args.first() else {
                    self.log(
                        ConsoleTone::Warn,
                        "Usage: noolith.Convert <name|folder|all> [glb] [enhance=0] [level=<name>] [steps=...]",
                    );
                    return;
                };
                let (req, warnings) =
                    ConvertRequest::from_words(parsed.args[1..].iter().map(String::as_str));
                for w in warnings {
                    self.log(ConsoleTone::Warn, format!("Noolith: {w}"));
                }
                if shell.convert(target, req) {
                    self.log(ConsoleTone::Info, format!("Converting {target}..."));
                }
            }
            "noolith.loadlevel" => match (parsed.args.first(), parsed.args.get(1)) {
                (Some(g), Some(l)) => {
                    effects.push(ConsoleEffect::LoadLevel(choice(g, l, &shell.data_root)));
                }
                (Some(l), None) => {
                    if let Some((cur_game, cur_dir)) = active_game_info() {
                        effects.push(ConsoleEffect::LoadLevel(LevelChoice {
                            game: cur_game,
                            game_dir: cur_dir,
                            level: l.to_ascii_lowercase(),
                        }));
                    } else {
                        self.log(
                            ConsoleTone::Warn,
                            "Usage: noolith.LoadLevel <game> <level> (no game is open yet)",
                        );
                    }
                }
                _ => self.log(ConsoleTone::Warn, "Usage: noolith.LoadLevel [game] <level>"),
            },
            "noolith.fly" => {
                let want = parsed.args.first().map(|a| {
                    a != "0" && !a.eq_ignore_ascii_case("off") && !a.eq_ignore_ascii_case("false")
                });
                effects.push(ConsoleEffect::SetFly(want));
            }
            "noolith.noclip" => {
                let want = parsed.args.first().map(|a| {
                    a != "0" && !a.eq_ignore_ascii_case("off") && !a.eq_ignore_ascii_case("false")
                });
                effects.push(ConsoleEffect::SetNoclip(want));
            }
            "noolith.goto" => match parse_goto(&parsed.args) {
                Some(target) => {
                    let angles = match (target.yaw_deg, target.pitch_deg) {
                        (Some(y), Some(p)) => Some((y, p)),
                        (Some(y), None) => Some((y, 0.0)),
                        _ => None,
                    };
                    effects.push(ConsoleEffect::TeleportCamera(target.position, angles));
                }
                None => {
                    if parsed.args.is_empty() {
                        effects.push(ConsoleEffect::ShowPosition);
                    } else {
                        self.log(
                            ConsoleTone::Warn,
                            "Usage: noolith.Goto <x> <y> <z> [yaw] [pitch]",
                        );
                    }
                }
            },
            "noolith.later" => match parse_later(rest) {
                Ok((secs, inner)) => {
                    self.queue_later(secs, inner.clone());
                    self.log(
                        ConsoleTone::Info,
                        format!("Noolith: in {secs:.1} s -> {inner}"),
                    );
                }
                Err(err) => self.log(ConsoleTone::Warn, err),
            },
            "noolith.endplay" => {
                let args = parse_end_play(&parsed.args);
                if args.delay <= 0.0 {
                    effects.push(if args.quit {
                        ConsoleEffect::QuitApp
                    } else {
                        ConsoleEffect::ReturnToMenu
                    });
                } else {
                    self.end_play = Some((args.delay, args.quit));
                    let action = if args.quit { "quitting" } else { "ending play" };
                    self.log(
                        ConsoleTone::Info,
                        format!("Noolith: {action} in {:.1} s", args.delay),
                    );
                }
            }
            "noolith.shot" => {
                let args = parse_shot(&parsed.args);
                let filename = match args.name {
                    Some(name) => {
                        let p = PathBuf::from(&name);
                        if p.extension().is_some() {
                            if p.parent().is_some_and(|d| !d.as_os_str().is_empty()) {
                                p
                            } else {
                                PathBuf::from("Screenshots").join(p)
                            }
                        } else {
                            PathBuf::from("Screenshots").join(format!("{name}.png"))
                        }
                    }
                    None => {
                        let stamp = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_or(0, |d| d.as_secs());
                        let prefix = active_choice.map_or_else(
                            || "menu".to_owned(),
                            |c| format!("{}_{}", c.game, c.level),
                        );
                        PathBuf::from("Screenshots").join(format!("{prefix}_{stamp}.png"))
                    }
                };
                shots.enqueue(filename.clone(), args.delay, false);
                self.log(
                    ConsoleTone::Info,
                    format!("Noolith: screenshot -> {}", filename.display()),
                );
            }
            "noolith.test" => match parse_test_args(&parsed.args) {
                Ok(spec) => match start_test_sequence(spec, shell) {
                    Ok((seq, summary)) => {
                        log_info!("{summary}");
                        self.log(ConsoleTone::Info, summary);
                        *test_seq = Some(seq);
                    }
                    Err(err) => {
                        log_warn!("Noolith: {err}");
                        self.log(ConsoleTone::Warn, format!("Noolith: {err}"));
                    }
                },
                Err(err) => self.log(ConsoleTone::Warn, err),
            },
            "noolith.showtexture" => {
                let clear = parsed.args.is_empty()
                    || parsed.args[0].eq_ignore_ascii_case("off")
                    || parsed.args[0].eq_ignore_ascii_case("none")
                    || parsed.args[0] == "0";
                if clear {
                    self.shown_texture = None;
                    return;
                }
                let Some((_, game_dir)) = active_game_info() else {
                    self.log(
                        ConsoleTone::Warn,
                        "noolith.ShowTexture needs an active game or loaded level.",
                    );
                    return;
                };
                let Some((label, path)) = resolve_ntex_path(&game_dir, &parsed.args[0]) else {
                    self.log(
                        ConsoleTone::Warn,
                        "Usage: noolith.ShowTexture <path> [alpha]",
                    );
                    return;
                };
                let alpha = parsed
                    .args
                    .get(1)
                    .is_some_and(|a| a.eq_ignore_ascii_case("alpha") || a == "1");
                match std::fs::read(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|b| decode_ntex(&b).map_err(|e| e.to_string()))
                {
                    Ok(decoded) => {
                        let rgba: Vec<u8> = decoded
                            .bgra
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .flat_map(|p| [p[2], p[1], p[0], if alpha { p[3] } else { 255 }])
                            .collect();
                        let tex_id =
                            assets.register_rgba8_texture(decoded.width, decoded.height, rgba);
                        let msg = format!(
                            "Noolith: showing {label} ({}x{}{})",
                            decoded.width,
                            decoded.height,
                            if alpha { ", alpha" } else { "" }
                        );
                        self.shown_texture = Some(ShownTexture {
                            label,
                            width: decoded.width,
                            height: decoded.height,
                            alpha,
                            texture_id: tex_id,
                        });
                        self.log(ConsoleTone::Info, msg);
                    }
                    Err(err) => self.log(
                        ConsoleTone::Warn,
                        format!("Texture {}: {err}", path.display()),
                    ),
                }
            }
            "noolith.hidetexture" => self.shown_texture = None,
            "noolith.testtextures" | "noolith.audittextures" => {
                let Some((_, game_dir)) = active_game_info() else {
                    self.log(
                        ConsoleTone::Warn,
                        "noolith.TestTextures needs an active game or loaded level.",
                    );
                    return;
                };
                let filter = parsed.args.first().map_or("", String::as_str);
                let audit = audit_textures(&game_dir, filter, Some(&shell.progress));
                if audit.loaded == 0 && audit.failed == 0 && audit.skipped == 0 {
                    self.log(
                        ConsoleTone::Warn,
                        format!("No matching .ntex files in {}.", game_dir.display()),
                    );
                } else {
                    let tone = if audit.failed > 0 {
                        ConsoleTone::Warn
                    } else {
                        ConsoleTone::Info
                    };
                    let msg = format!("Noolith: {}", audit.summary());
                    log_info!("{msg}");
                    self.log(tone, msg);
                }
            }
            "noolith.time" => {
                effects.push(ConsoleEffect::TimeCommand(
                    parsed
                        .args
                        .first()
                        .cloned()
                        .unwrap_or_else(|| rest.to_owned()),
                ));
            }
            "noolith.weather" => {
                effects.push(ConsoleEffect::WeatherCommand(
                    parsed
                        .args
                        .first()
                        .cloned()
                        .unwrap_or_else(|| rest.to_owned()),
                ));
            }
            "noolith.playsound" => {
                if let Some(snd) = parsed.args.first() {
                    effects.push(ConsoleEffect::PlaySound(snd.clone()));
                } else {
                    self.log(ConsoleTone::Warn, "Usage: noolith.PlaySound <path>");
                }
            }
            "noolith.soundenv" => {
                effects.push(ConsoleEffect::SoundEnv);
            }
            "noolith.spawnmodel" => {
                if let Some(model) = parsed.args.first() {
                    effects.push(ConsoleEffect::SpawnStaticModel(model.clone()));
                } else {
                    self.log(ConsoleTone::Warn, "Usage: noolith.SpawnModel <path>");
                }
            }
            "noolith.spawncharacter" => {
                if let Some(first) = parsed.args.first() {
                    let motion = parsed.args.get(1).cloned().unwrap_or_default();
                    effects.push(ConsoleEffect::SpawnCharacter(first.clone(), motion));
                } else {
                    self.log(
                        ConsoleTone::Warn,
                        "Usage: noolith.SpawnCharacter <model> [motion]",
                    );
                }
            }
            "noolith.playmotion" => {
                if let Some(motion) = parsed.args.first() {
                    effects.push(ConsoleEffect::PlayMotion(motion.clone()));
                } else {
                    self.log(ConsoleTone::Warn, "Usage: noolith.PlayMotion <motion>");
                }
            }
            "noolith.playparticles" => {
                if let Some(effect) = parsed.args.first() {
                    effects.push(ConsoleEffect::PlayParticles(effect.clone()));
                } else {
                    self.log(ConsoleTone::Warn, "Usage: noolith.PlayParticles <name>");
                }
            }
            "noolith.clearcache" => {
                effects.push(ConsoleEffect::ClearRuntimeCache);
            }
            "noolith.lua" => {
                if rest.is_empty() {
                    self.log(ConsoleTone::Warn, "Usage: noolith.Lua <code>");
                } else {
                    effects.push(ConsoleEffect::RunLua(rest.to_owned()));
                }
            }
            "noolith.checkscripts" => {
                let run_top = parsed
                    .args
                    .first()
                    .is_some_and(|a| a.eq_ignore_ascii_case("run"));
                effects.push(ConsoleEffect::CheckScripts(run_top));
            }
            "noolith.scriptreport" => {
                effects.push(ConsoleEffect::ScriptReport);
            }
            "noolith.scriptprofilenow" => {
                let secs = parsed
                    .args
                    .first()
                    .and_then(|s| s.parse::<f32>().ok())
                    .filter(|s| s.is_finite())
                    .map_or(10.0, |s| s.max(1.0));
                effects.push(ConsoleEffect::ScriptProfileNow(secs));
            }
            "noolith.alifereport" => {
                effects.push(ConsoleEffect::ALifeReport);
            }
            "noolith.resetscripts" => {
                effects.push(ConsoleEffect::ResetScripts);
            }
            "noolith.key" => {
                let Some(raw_key) = parsed.args.first() else {
                    self.log(ConsoleTone::Warn, "Usage: noolith.Key <key>");
                    return;
                };
                let upper = raw_key.to_ascii_uppercase();
                let stripped = upper.strip_prefix("DIK_").unwrap_or(&upper);
                let dik = key_code_from_name(stripped);
                if dik == 0 {
                    self.log(ConsoleTone::Warn, format!("Unknown X-Ray key '{raw_key}'."));
                } else {
                    effects.push(ConsoleEffect::PressKey(dik));
                }
            }
            "noolith.uiquads" => {
                effects.push(ConsoleEffect::UiQuads);
            }
            _ => {
                if let Some(ui_cmd) = parse_console_command(raw) {
                    effects.push(ConsoleEffect::UiCommand(ui_cmd));
                } else {
                    let msg = format!("Unknown command '{name}' (type 'help' to list commands).");
                    log_warn!("Noolith: {msg}");
                    self.log(ConsoleTone::Warn, msg);
                }
            }
        }
    }

    pub fn build_console_ui(
        &self,
        tree: &mut UiTree,
        batcher: &mut SpriteBatcher,
        viewport: (u32, u32),
    ) {
        if let Some(ref shown) = self.shown_texture {
            let max_side = 256.0_f32;
            let scale = (max_side / (shown.width.max(shown.height).max(1) as f32)).min(1.0);
            let w = (shown.width as f32 * scale).max(32.0);
            let h = (shown.height as f32 * scale).max(32.0);
            let x = (viewport.0 as f32 - w - 20.0).max(12.0);
            batcher.push(Sprite {
                position: Vec2::new(x, 48.0),
                size: Vec2::new(w, h),
                uv_min: Vec2::ZERO,
                uv_max: Vec2::ONE,
                tint: Vec4::new(1.0, 1.0, 1.0, 1.0),
                layer: 8,
                z_order: 10,
                atlas_texture_id: shown.texture_id,
                ..Sprite::default()
            });
        }

        if !self.open {
            return;
        }
        tree.set_root_style(UiStyle {
            direction: FlexDirection::Column,
            padding: 12.0,
            gap: 4.0,
            ..UiStyle::default()
        });
        let col = add_column(tree, UiNodeId(0), None, 0.0, 4.0);
        add_heading(tree, col, "NOOLITH CONSOLE");
        let recent: Vec<&(String, ConsoleTone)> = self.lines.iter().rev().take(10).collect();
        for (line, _) in recent.into_iter().rev() {
            add_label(tree, col, line.clone(), 18.0);
        }
        add_label(tree, col, format!("> {}_", self.draft), 22.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn console_executes_settings_later_fly_key_and_tab_completion() {
        let mut console = ConsoleState {
            draft: "noolith.LoadT".to_owned(),
            ..ConsoleState::default()
        };
        console.complete_draft();
        assert_eq!(console.draft, "noolith.LoadTimes ");

        let mut shell = Shell::new(None, PathBuf::from("/tmp/noolith_test_data"));
        let mut menu = MenuState::default();
        let mut shots = PendingShots::default();
        let mut seq = None;
        let mut assets = EngineAssetStore::default();

        console.queue("noolith.Exposure 1.5");
        console.queue("noolith.Fly on");
        console.queue("noolith.Key DIK_F5");
        console.queue("noolith.Later 0.5 noolith.Quit");
        let fx0 = console.step(
            0.1,
            AppState::Playing,
            None,
            None,
            &mut shell,
            &mut menu,
            &mut shots,
            &mut seq,
            &mut assets,
        );
        assert_eq!(
            fx0,
            vec![
                ConsoleEffect::SetFly(Some(true)),
                ConsoleEffect::PressKey(key_code_from_name("F5")),
            ]
        );
        assert!((shell.settings.get("noolith.Exposure") - 1.5).abs() < 1e-5);

        let fx1 = console.step(
            0.6,
            AppState::Playing,
            None,
            None,
            &mut shell,
            &mut menu,
            &mut shots,
            &mut seq,
            &mut assets,
        );
        assert_eq!(fx1, vec![ConsoleEffect::QuitApp]);
    }

    #[test]
    fn console_handles_physical_keys_toggle_suppression_and_history_arrows() {
        use monorok::input::KeyCode;

        let mut console = ConsoleState::default();
        // Win32 sends both `KeyPressed(Backquote)` and `TextInput('`')` in one frame.
        console.handle_input(&[
            InputEvent::KeyPressed(KeyCode::Backquote),
            InputEvent::TextInput('`'),
        ]);
        assert!(console.open);
        assert!(console.draft.is_empty());

        for ch in "noolith.Fly on".chars() {
            console.handle_input(&[InputEvent::TextInput(ch)]);
        }
        console.handle_input(&[InputEvent::KeyPressed(KeyCode::Enter)]);
        assert!(console.draft.is_empty());

        for ch in "noolith.Noclip on".chars() {
            console.handle_input(&[InputEvent::TextInput(ch)]);
        }
        console.handle_input(&[InputEvent::KeyPressed(KeyCode::NumpadEnter)]);

        console.handle_input(&[InputEvent::TextInput('x')]);
        console.handle_input(&[InputEvent::KeyPressed(KeyCode::ArrowUp)]);
        assert_eq!(console.draft, "noolith.Noclip on");
        console.handle_input(&[InputEvent::KeyPressed(KeyCode::ArrowUp)]);
        assert_eq!(console.draft, "noolith.Fly on");
        console.handle_input(&[InputEvent::KeyPressed(KeyCode::ArrowDown)]);
        assert_eq!(console.draft, "noolith.Noclip on");
        console.handle_input(&[InputEvent::KeyPressed(KeyCode::ArrowDown)]);
        assert_eq!(console.draft, "x");
        console.handle_input(&[InputEvent::KeyPressed(KeyCode::Backspace)]);
        assert!(console.draft.is_empty());
    }
}
