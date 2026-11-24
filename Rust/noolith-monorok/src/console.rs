//! Interactive developer console and on-screen debug texture viewer on Monorok:
//! port of Unreal's runtime `noolith.*` console commands (`Source/Noolith/`,
//! `NoolithTestBootstrap.cpp`, `NoolithDebugHUD.cpp` on `unreal-last`) and
//! `console.rs` (on `bevy-last`).

use std::collections::VecDeque;
use std::path::PathBuf;

use monorok::EngineAssetStore;
use monorok::core::{Vec2, Vec4};
use monorok::input::InputEvent;
use monorok::ui::{FlexDirection, Sprite, SpriteBatcher, UiNodeId, UiStyle, UiTree};
use noolith_data::texture_enhance::decode_ntex;
use noolith_game::console::{
    COMMANDS, audit_textures, complete_prefix, longest_common_prefix, parse_end_play, parse_later,
    parse_shot, parse_test_args, split_command,
};
use noolith_game::games::{list_game_levels, list_levels, unconverted};
use noolith_game::installs::{self, ConvertRequest};
use noolith_game::materials::texture_key;
use noolith_game::settings::{all_settings, setting};

use crate::menu::MenuState;
use crate::shell::Shell;
use crate::test_run::{PendingShots, TestSequence, start_test_sequence};
use crate::ui::{self, add_column, add_heading, add_label};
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
    pub texture_id: u32,
}

/// Immediate host actions requested by console commands during `step_console`.
#[derive(Clone, Debug, PartialEq)]
pub enum ConsoleEffect {
    LoadLevel(LevelChoice),
    ReturnToMenu,
    QuitApp,
    TeleportCamera([f32; 3], Option<(f32, f32)>),
    TimeCommand(String),
    WeatherCommand(String),
    SpawnStaticModel(String),
    SpawnCharacter(String, String),
    PlayMotion(String),
    ClearRuntimeCache,
}

#[derive(Debug, Default)]
pub struct ConsoleState {
    pub open: bool,
    lines: VecDeque<(String, ConsoleTone)>,
    history: Vec<String>,
    history_cursor: Option<usize>,
    pub draft: String,
    pending: VecDeque<String>,
    pending_on_play: VecDeque<String>,
    later: Vec<(f32, String)>,
    end_play: Option<(f32, bool)>,
    pub shown_texture: Option<ShownTexture>,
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

    /// Processes keyboard input for toggling (`` ` `` / `~`), typing, Tab
    /// completion, and Enter submission.
    pub fn handle_input(&mut self, events: &[InputEvent]) {
        for ev in events {
            match *ev {
                InputEvent::TextInput('`' | '~') => {
                    self.open = !self.open;
                    self.history_cursor = None;
                }
                InputEvent::KeyPressed(monorok::input::KeyCode::Escape) if self.open => {
                    self.open = false;
                }
                InputEvent::TextInput('\t') if self.open => {
                    self.complete_draft();
                }
                InputEvent::TextInput('\r' | '\n') if self.open => {
                    let submitted = self.draft.trim().to_owned();
                    self.draft.clear();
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
                InputEvent::TextInput('\u{0008}') if self.open => {
                    self.draft.pop();
                }
                InputEvent::TextInput(ch) if self.open && !ch.is_control() => {
                    self.draft.push(ch);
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
        shell: &mut Shell,
        menu: &mut MenuState,
        shots: &mut PendingShots,
        test_seq: &mut Option<TestSequence>,
        assets: &mut EngineAssetStore,
    ) -> Vec<ConsoleEffect> {
        let mut effects = Vec::new();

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

        // Check if `name` is a setting (`noolith.*` in `SETTINGS`).
        if let Some(spec) = setting(name) {
            if rest.is_empty() {
                let val = shell.settings.get(spec.name);
                let msg = format!("{} = {val} ({})", spec.name, spec.label);
                log_info!("{msg}");
                self.log(ConsoleTone::Info, msg);
            } else if let Ok(v) = rest.parse::<f32>() {
                shell.settings.set(spec.name, v);
                shell.save_settings();
                let actual = shell.settings.get(spec.name);
                let msg = format!("{} = {actual}", spec.name);
                log_info!("{msg}");
                self.log(ConsoleTone::Info, msg);
            } else {
                self.log(
                    ConsoleTone::Warn,
                    format!("{}: invalid number '{rest}'", spec.name),
                );
            }
            return;
        }

        match name.to_ascii_lowercase().as_str() {
            "noolith.help" | "help" => {
                for cmd in COMMANDS {
                    self.log(ConsoleTone::Info, format!("{}: {}", cmd.usage, cmd.summary));
                }
            }
            "noolith.clear" | "clear" => self.clear_lines(),
            "noolith.quit" | "quit" | "exit" => effects.push(ConsoleEffect::QuitApp),
            "noolith.menu" => effects.push(ConsoleEffect::ReturnToMenu),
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
            "noolith.listlevels" => {
                let items = if rest.is_empty() {
                    list_levels(&shell.data_root)
                        .into_iter()
                        .map(|(g, l)| format!("{g} {l}"))
                        .collect::<Vec<_>>()
                } else {
                    list_game_levels(&shell.game_dir(rest))
                };
                if items.is_empty() {
                    self.log(ConsoleTone::Info, "No converted levels found.");
                } else {
                    for item in items {
                        self.log(ConsoleTone::Info, item);
                    }
                }
            }
            "noolith.levels" | "noolith.detectgames" | "noolith.listgames" => {
                let found = installs::detect(shell.settings.game_folders());
                for inst in &found {
                    self.log(
                        ConsoleTone::Info,
                        format!("{}: {}", inst.name(), inst.root.display()),
                    );
                }
                let names = installs::installed_names(&found);
                for missing in unconverted(&shell.data_root, &names) {
                    self.log(ConsoleTone::Info, format!("unconverted: {missing}"));
                }
            }
            "noolith.addgame" => match installs::add_game_folder(&mut shell.settings, rest) {
                Ok(game_name) => {
                    shell.save_settings();
                    menu.request_rescan();
                    self.log(ConsoleTone::Info, format!("Added {game_name}"));
                }
                Err(err) => self.log(ConsoleTone::Warn, err),
            },
            "noolith.removegame" => {
                if shell.settings.remove_game_folder(rest) {
                    shell.save_settings();
                    menu.request_rescan();
                    self.log(ConsoleTone::Info, format!("Removed {rest}"));
                } else {
                    self.log(ConsoleTone::Warn, format!("Folder not listed: {rest}"));
                }
            }
            "noolith.convert" => {
                let mut words = parsed.args.iter().map(String::as_str);
                let target = words.next().unwrap_or("all");
                let (req, warnings) = ConvertRequest::from_words(words);
                for w in warnings {
                    self.log(ConsoleTone::Warn, w);
                }
                if shell.convert(target, req) {
                    self.log(ConsoleTone::Info, format!("Converting {target}..."));
                }
            }
            "noolith.loadlevel" => {
                let mut parts = rest.split_whitespace();
                match (parts.next(), parts.next()) {
                    (Some(g), Some(l)) => {
                        effects.push(ConsoleEffect::LoadLevel(choice(g, l, &shell.data_root)));
                    }
                    (Some(l), None) if active_choice.is_some() => {
                        if let Some(cur) = active_choice {
                            effects.push(ConsoleEffect::LoadLevel(LevelChoice {
                                game: cur.game.clone(),
                                game_dir: cur.game_dir.clone(),
                                level: l.to_owned(),
                            }));
                        }
                    }
                    _ => self.log(ConsoleTone::Warn, "usage: noolith.LoadLevel <game> <level>"),
                }
            }
            "noolith.later" => match parse_later(rest) {
                Ok((secs, inner)) => self.queue_later(secs, inner),
                Err(err) => self.log(ConsoleTone::Warn, err),
            },
            "noolith.endplay" => {
                let args = parse_end_play(&parsed.args);
                self.end_play = Some((args.delay, args.quit));
            }
            "noolith.shot" => {
                let args = parse_shot(&parsed.args);
                let filename = args.name.map_or_else(
                    || PathBuf::from("Screenshots/shot.png"),
                    |s| {
                        if s.ends_with(".png") {
                            PathBuf::from(s)
                        } else {
                            PathBuf::from(format!("Screenshots/{s}.png"))
                        }
                    },
                );
                shots.enqueue(filename.clone(), args.delay, false);
                self.log(
                    ConsoleTone::Info,
                    format!("Queued screenshot {}", filename.display()),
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
                        self.log(ConsoleTone::Warn, err);
                    }
                },
                Err(err) => self.log(ConsoleTone::Warn, err),
            },
            "noolith.goto" => match noolith_game::console::parse_goto(&parsed.args) {
                Some(target) => {
                    let angles = match (target.yaw_deg, target.pitch_deg) {
                        (Some(y), Some(p)) => Some((y, p)),
                        (Some(y), None) => Some((y, 0.0)),
                        _ => None,
                    };
                    effects.push(ConsoleEffect::TeleportCamera(target.position, angles));
                }
                None => self.log(
                    ConsoleTone::Warn,
                    "usage: noolith.Goto <x> <y> <z> [yaw] [pitch]",
                ),
            },
            "noolith.showtexture" => {
                if rest.is_empty() || rest.eq_ignore_ascii_case("off") {
                    self.shown_texture = None;
                    return;
                }
                let Some(cur) = active_choice else {
                    self.log(ConsoleTone::Warn, "Load a level or game first.");
                    return;
                };
                let tex_arg = parsed.args.first().map_or(rest, String::as_str);
                let Some(key) = texture_key(tex_arg) else {
                    self.log(ConsoleTone::Warn, "Invalid texture name.");
                    return;
                };
                let path = cur.game_dir.join(format!("{key}.ntex"));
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
                            .flat_map(|p| [p[2], p[1], p[0], p[3]])
                            .collect();
                        let tex_id =
                            assets.register_rgba8_texture(decoded.width, decoded.height, rgba);
                        let msg = format!(
                            "{key}: {}x{} ({:?})",
                            decoded.width, decoded.height, decoded.role
                        );
                        self.shown_texture = Some(ShownTexture {
                            label: msg.clone(),
                            width: decoded.width,
                            height: decoded.height,
                            texture_id: tex_id,
                        });
                        self.log(ConsoleTone::Info, msg);
                    }
                    Err(err) => self.log(ConsoleTone::Warn, format!("{}: {err}", path.display())),
                }
            }
            "noolith.hidetexture" => self.shown_texture = None,
            "noolith.testtextures" | "noolith.audittextures" => {
                let Some(cur) = active_choice else {
                    self.log(ConsoleTone::Warn, "Load a level or game first.");
                    return;
                };
                let audit = audit_textures(&cur.game_dir, rest, Some(&shell.progress));
                let msg = format!("Textures: {}", audit.summary());
                log_info!("Noolith: {msg}");
                self.log(ConsoleTone::Info, msg);
            }
            "noolith.time" => {
                effects.push(ConsoleEffect::TimeCommand(rest.to_owned()));
            }
            "noolith.weather" => {
                effects.push(ConsoleEffect::WeatherCommand(rest.to_owned()));
            }
            "noolith.spawnmodel" => {
                if rest.is_empty() {
                    self.log(ConsoleTone::Warn, "usage: noolith.SpawnModel <path>");
                } else {
                    effects.push(ConsoleEffect::SpawnStaticModel(rest.to_owned()));
                }
            }
            "noolith.spawncharacter" => {
                if let Some(first) = parsed.args.first() {
                    let motion = parsed.args.get(1).cloned().unwrap_or_default();
                    effects.push(ConsoleEffect::SpawnCharacter(first.clone(), motion));
                } else {
                    self.log(
                        ConsoleTone::Warn,
                        "usage: noolith.SpawnCharacter <model> [motion]",
                    );
                }
            }
            "noolith.playmotion" => {
                if rest.is_empty() {
                    self.log(ConsoleTone::Warn, "usage: noolith.PlayMotion <motion>");
                } else {
                    effects.push(ConsoleEffect::PlayMotion(rest.to_owned()));
                }
            }
            "noolith.clearcache" => {
                effects.push(ConsoleEffect::ClearRuntimeCache);
            }
            _ => {
                let msg = format!("Unknown command: {name}");
                log_warn!("Noolith: {msg}");
                self.log(ConsoleTone::Warn, msg);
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
            });
        }

        if !self.open {
            return;
        }
        let panel_h = (viewport.1 as f32 * 0.48).clamp(220.0, 460.0);
        ui::push_solid_quad(
            batcher,
            [0.0, 0.0, viewport.0 as f32, panel_h],
            [0.02, 0.025, 0.03, 0.90],
            10,
            0,
        );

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
    fn console_executes_settings_later_and_tab_completion() {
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
        console.queue("noolith.Later 0.5 noolith.Quit");
        let fx0 = console.step(
            0.1,
            AppState::Menu,
            None,
            &mut shell,
            &mut menu,
            &mut shots,
            &mut seq,
            &mut assets,
        );
        assert!(fx0.is_empty());
        assert!((shell.settings.get("noolith.Exposure") - 1.5).abs() < 1e-5);

        let fx1 = console.step(
            0.6,
            AppState::Menu,
            None,
            &mut shell,
            &mut menu,
            &mut shots,
            &mut seq,
            &mut assets,
        );
        assert_eq!(fx1, vec![ConsoleEffect::QuitApp]);
    }
}
