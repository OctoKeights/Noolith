//! Noolith's own launcher menu on Monorok's Flexbox `UiTree`: Play (every
//! converted level of every game, and each game's own scripted Main menu),
//! Install games (find and convert installed games, or add a game folder),
//! Settings (Noolith's settings, saved as they change) and Quit. Port of
//! `SNoolithMainMenu` (Unreal's NoolithMenuGameMode.cpp, on `unreal-last`) and
//! `menu.rs` (on `bevy-last`).

use monorok::ui::{FlexDirection, SpriteBatcher, UiNodeId, UiStyle, UiTree};
use noolith_data::conversion::DataState;
use noolith_game::games::list_levels;
use noolith_game::installs;
use noolith_game::settings::{SETTINGS, Setting};

use crate::LevelChoice;
use crate::shell::{Installed, Shell};
use crate::ui::{
    UiAction, UiDriver, add_button, add_column, add_heading, add_label, add_row, add_slider,
};

/// The launcher page on show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Play,
    Install,
    Settings,
}

#[derive(Clone, Debug)]
pub struct CachedGameLevels {
    pub game: String,
    pub levels: Vec<String>,
    pub has_scripts: bool,
}

#[derive(Debug, Default)]
pub struct MenuState {
    pub page: Page,
    pub rescan: bool,
    pub folder_input: String,
    pub folder_focused: bool,
    pub folder_message: String,
    cached_games: Option<Vec<CachedGameLevels>>,
    was_converting: bool,
}

impl MenuState {
    pub fn request_rescan(&mut self) {
        self.rescan = true;
        self.cached_games = None;
    }

    fn play_games(&mut self, shell: &Shell) -> &[CachedGameLevels] {
        let converting = shell.is_converting();
        if (self.was_converting && !converting) || self.rescan {
            self.cached_games = None;
        }
        self.was_converting = converting;
        self.cached_games.get_or_insert_with(|| {
            let levels = list_levels(&shell.data_root);
            let mut grouped: Vec<(String, Vec<String>)> = Vec::new();
            for (game, level) in levels {
                match grouped.last_mut() {
                    Some((last, list)) if *last == game => list.push(level),
                    _ => grouped.push((game, vec![level])),
                }
            }
            grouped
                .into_iter()
                .map(|(game, levels)| {
                    let has_scripts = shell.game_dir(&game).join("scripts").is_dir();
                    CachedGameLevels {
                        game,
                        levels,
                        has_scripts,
                    }
                })
                .collect()
        })
    }

    pub fn submit_folder(&mut self, shell: &mut Shell) {
        let trimmed = self.folder_input.trim().to_owned();
        if trimmed.is_empty() {
            return;
        }
        match installs::add_game_folder(&mut shell.settings, &trimmed) {
            Ok(name) => {
                shell.save_settings();
                self.folder_message = format!("Found {name} in {trimmed}");
                self.folder_input.clear();
                self.rescan = true;
                self.cached_games = None;
            }
            Err(problem) => {
                self.folder_message = problem;
            }
        }
    }
}

fn is_whole_setting(spec: &Setting) -> bool {
    !spec.toggle
        && (spec.max - spec.min) >= 20.0
        && spec.min.fract() == 0.0
        && spec.max.fract() == 0.0
        && spec.default.fract() == 0.0
}

pub fn format_setting_value(spec: &Setting, value: f32) -> String {
    if spec.toggle {
        if value >= 0.5 {
            "ON".to_owned()
        } else {
            "OFF".to_owned()
        }
    } else if is_whole_setting(spec) {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.2}")
    }
}

/// Renders Noolith's launcher screen into `tree` and `batcher`.
pub fn build_launcher_ui(
    tree: &mut UiTree,
    driver: &mut UiDriver,
    _batcher: &mut SpriteBatcher,
    state: &mut MenuState,
    shell: &Shell,
    installed: &mut Installed,
    _viewport: (u32, u32),
) {
    tree.set_root_style(UiStyle {
        direction: FlexDirection::Row,
        padding: 40.0,
        gap: 36.0,
        ..UiStyle::default()
    });

    let left = add_column(tree, UiNodeId(0), Some(260.0), 0.0, 8.0);
    add_heading(tree, left, "NOOLITH");
    add_label(tree, left, "S.T.A.L.K.E.R. ON MONOROK", 22.0);
    for (label, page) in [
        ("Play", Page::Play),
        ("Install games", Page::Install),
        ("Settings", Page::Settings),
    ] {
        let prefix = if state.page == page { "> " } else { "" };
        add_button(
            tree,
            driver,
            left,
            format!("{prefix}{label}"),
            Some(240.0),
            34.0,
            UiAction::SwitchPage(page),
        );
    }
    add_button(
        tree,
        driver,
        left,
        "Quit",
        Some(240.0),
        34.0,
        UiAction::QuitApp,
    );

    let area = add_column(tree, UiNodeId(0), None, 0.0, 8.0);
    match state.page {
        Page::Play => build_play_page(tree, driver, area, state, shell),
        Page::Install => {
            let names = installed.names(shell, state.rescan);
            state.rescan = false;
            build_install_page(tree, driver, area, shell, &names, state);
        }
        Page::Settings => build_settings_page(tree, driver, area, shell),
    }
}

fn build_play_page(
    tree: &mut UiTree,
    driver: &mut UiDriver,
    area: UiNodeId,
    state: &mut MenuState,
    shell: &Shell,
) {
    add_heading(tree, area, "Play");
    let games = state.play_games(shell).to_vec();
    if games.is_empty() {
        add_label(
            tree,
            area,
            "No converted games yet. Convert one under Install games.",
            24.0,
        );
        return;
    }

    for entry in games {
        let game = entry.game;
        let game_dir = shell.game_dir(&game);
        let header = add_row(tree, area, 30.0, 10.0);
        add_label(tree, header, &game, 26.0);
        if entry.has_scripts {
            add_button(
                tree,
                driver,
                header,
                "Main menu",
                Some(130.0),
                28.0,
                UiAction::OpenGameMainMenu {
                    game: game.clone(),
                    game_dir: game_dir.clone(),
                },
            );
        }

        for chunk in entry.levels.chunks(5) {
            let row = add_row(tree, area, 30.0, 6.0);
            for level in chunk {
                add_button(
                    tree,
                    driver,
                    row,
                    level.clone(),
                    Some(156.0),
                    28.0,
                    UiAction::StartLevel(LevelChoice {
                        game: game.clone(),
                        game_dir: game_dir.clone(),
                        level: level.clone(),
                    }),
                );
            }
        }
    }
}

fn build_install_page(
    tree: &mut UiTree,
    driver: &mut UiDriver,
    area: UiNodeId,
    shell: &Shell,
    names: &[String],
    state: &MenuState,
) {
    add_heading(tree, area, "Install games");
    let converting = shell.is_converting();
    if names.is_empty() {
        add_label(
            tree,
            area,
            "No installed S.T.A.L.K.E.R. or Anomaly folder detected yet.",
            24.0,
        );
    }
    for name in names {
        let status = installs::data_status(&shell.game_dir(name), false);
        let state_label = match status.state {
            DataState::Current => "Ready",
            DataState::Outdated => "Needs update",
            DataState::Missing => "Not converted",
        };
        let btn_label = if converting {
            "Converting..."
        } else if status.state == DataState::Missing {
            "Convert"
        } else {
            "Reconvert"
        };
        let row = add_row(tree, area, 32.0, 12.0);
        add_label(tree, row, format!("{name} ({state_label})"), 28.0);
        if !converting {
            add_button(
                tree,
                driver,
                row,
                btn_label,
                Some(140.0),
                28.0,
                UiAction::ConvertGame(name.clone()),
            );
        }
    }

    let folder_row = add_row(tree, area, 32.0, 8.0);
    let cursor = if state.folder_focused { "_" } else { "" };
    let shown = if state.folder_input.is_empty() && !state.folder_focused {
        "Click to type game folder path...".to_owned()
    } else {
        format!("{}{cursor}", state.folder_input)
    };
    add_button(
        tree,
        driver,
        folder_row,
        shown,
        Some(460.0),
        28.0,
        UiAction::FocusFolderBox(true),
    );
    add_button(
        tree,
        driver,
        folder_row,
        "Add folder",
        Some(130.0),
        28.0,
        UiAction::SubmitFolderBox,
    );
    if !state.folder_message.is_empty() {
        add_label(tree, area, &state.folder_message, 22.0);
    }
}

pub fn build_settings_page(
    tree: &mut UiTree,
    driver: &mut UiDriver,
    area: UiNodeId,
    shell: &Shell,
) {
    add_heading(tree, area, "Settings");
    let skip = driver.scroll_offset.min(SETTINGS.len().saturating_sub(12));
    for spec in SETTINGS.iter().skip(skip).take(14) {
        let val = shell.settings.get(spec.name);
        let formatted = format_setting_value(spec, val);
        let row = add_row(tree, area, 28.0, 10.0);
        if spec.toggle {
            let mark = if val >= 0.5 { "[X]" } else { "[ ]" };
            add_button(
                tree,
                driver,
                row,
                format!("{mark} {}", spec.label),
                Some(340.0),
                26.0,
                UiAction::ToggleBoolSetting(spec.name),
            );
        } else {
            add_slider(
                tree,
                driver,
                row,
                format!("{}: {formatted}", spec.label),
                340.0,
                UiAction::DragFloatSetting {
                    name: spec.name,
                    min: spec.min,
                    max: spec.max,
                    integer: is_whole_setting(spec),
                },
            );
        }
    }
}
