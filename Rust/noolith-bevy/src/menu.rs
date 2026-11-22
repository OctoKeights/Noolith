//! Noolith's own menu: Play (every converted level of every game, and each
//! game's own scripted Main menu), Install games (find and convert the
//! installed games, or add a game folder), Settings (Noolith's settings, saved
//! as they change) and Quit. The port of `SNoolithMainMenu` (Unreal's
//! NoolithMenuGameMode.cpp, on the `unreal-last` branch).

use std::path::PathBuf;

use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::EditableText;
use bevy::ui::{Checked, InteractionDisabled};
use bevy::ui_widgets::{Activate, SliderValue, ValueChange, observe};
use noolith_data::conversion::DataState;
use noolith_game::games::list_levels;
use noolith_game::installs::{self, ConvertRequest};
use noolith_game::settings::{SETTINGS, Setting};

use crate::game_ui::{GameUiState, LoadedSave, OpenGameMainMenu};
use crate::loading::LevelChoice;
use crate::shell::{Installed, Shell};
use crate::{AppState, ui};

/// The page on show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Play,
    Install,
    Settings,
}

#[derive(Resource, Default)]
struct MenuState {
    page: Page,
    /// The page is built again in the next frame.
    rebuild: bool,
    /// The Install page looks for installed games again when it's built.
    rescan: bool,
    /// The result of the last "Add folder".
    folder_message: String,
}

/// Root node of Noolith's launcher UI, hidden while a game's own scripted main
/// menu is on screen.
#[derive(Component)]
pub struct MenuRoot;

/// Where the page goes.
#[derive(Component)]
struct PageArea;

/// The Install page's folder box.
#[derive(Component)]
pub(crate) struct FolderBox;

/// An installed game's state on the Install page, and its button.
#[derive(Component)]
struct InstallRow {
    game_dir: PathBuf,
}

#[derive(Component)]
struct InstallStatus;

#[derive(Component)]
struct ConvertButton;

/// A setting's value beside its slider.
#[derive(Component)]
struct SettingValue(&'static Setting);

/// How often the Install page's states are read again from the data.
#[derive(Resource)]
struct StatusTimer(Timer);

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuState>()
            .insert_resource(StatusTimer(Timer::from_seconds(1.0, TimerMode::Repeating)))
            .add_systems(OnEnter(AppState::Menu), spawn_menu)
            .add_systems(
                Update,
                (
                    sync_menu_visibility,
                    build_page,
                    update_install_rows,
                    add_folder_on_enter,
                )
                    .run_if(in_state(AppState::Menu)),
            )
            // In the main menu and in a level's.
            .add_systems(Update, update_setting_values);
    }
}

/// Marks Noolith's menu to rescan installed games and rebuild its active page
/// (`noolith.AddGame`, `noolith.RemoveGame`).
pub fn request_rescan(world: &mut World) {
    if let Some(mut state) = world.get_resource_mut::<MenuState>() {
        state.rescan = true;
        state.rebuild = true;
    }
}

fn sync_menu_visibility(
    game_ui: Option<Res<GameUiState>>,
    mut roots: Query<&mut Node, With<MenuRoot>>,
) {
    let wanted = if game_ui.is_some_and(|ui| ui.menu_active) {
        Display::None
    } else {
        Display::Flex
    };
    for mut node in &mut roots {
        if node.display != wanted {
            node.display = wanted;
        }
    }
}

fn spawn_menu(mut commands: Commands, mut state: ResMut<MenuState>) {
    commands.remove_resource::<LoadedSave>();
    state.rebuild = true;
    commands.spawn((Camera2d, DespawnOnExit(AppState::Menu)));
    commands
        .spawn((
            MenuRoot,
            Node {
                width: percent(100),
                height: percent(100),
                padding: UiRect::axes(px(60), px(50)),
                ..default()
            },
            BackgroundColor(ui::BACKGROUND),
            DespawnOnExit(AppState::Menu),
        ))
        .with_children(|root| {
            // The title and the page buttons.
            root.spawn(Node {
                flex_direction: FlexDirection::Column,
                margin: UiRect::right(px(60)),
                ..default()
            })
            .with_children(|left| {
                left.spawn(ui::label("NOOLITH", 48.0, ui::ACCENT));
                left.spawn((
                    ui::label(
                        "S.T.A.L.K.E.R. on Bevy - a non-commercial fan project",
                        11.0,
                        ui::DIM,
                    ),
                    Node {
                        margin: UiRect::bottom(px(40)),
                        ..default()
                    },
                ));
                for (label, page) in [
                    ("Play", Page::Play),
                    ("Install games", Page::Install),
                    ("Settings", Page::Settings),
                ] {
                    left.spawn((
                        Node {
                            margin: UiRect::vertical(px(4)),
                            ..default()
                        },
                        children![(
                            ui::button(label, 16.0, Some(260.0)),
                            observe(move |_: On<Activate>, mut state: ResMut<MenuState>| {
                                state.page = page;
                                state.rebuild = true;
                                // Games installed since the last look.
                                state.rescan = page == Page::Install;
                            }),
                        )],
                    ));
                }
                left.spawn((
                    Node {
                        margin: UiRect::top(px(30)),
                        ..default()
                    },
                    children![(
                        ui::button("Quit", 16.0, Some(260.0)),
                        observe(
                            |_: On<Activate>,
                             shell: Res<Shell>,
                             mut exit: MessageWriter<AppExit>| {
                                shell.save_settings();
                                exit.write(AppExit::Success);
                            }
                        ),
                    )],
                ));
            });
            // The page.
            root.spawn((PageArea, ui::scroll_column()));
        });
}

fn heading(page: &mut ChildSpawnerCommands, text: &str) {
    page.spawn((
        ui::label(text, 20.0, ui::ACCENT),
        Node {
            margin: UiRect::bottom(px(12)),
            ..default()
        },
    ));
}

fn build_page(
    mut commands: Commands,
    mut state: ResMut<MenuState>,
    shell: Res<Shell>,
    mut installed: ResMut<Installed>,
    area: Single<Entity, With<PageArea>>,
) {
    if !state.rebuild {
        return;
    }
    state.rebuild = false;
    let area = *area;
    commands.entity(area).despawn_children();
    match state.page {
        Page::Play => build_play_page(&mut commands, area, &shell),
        Page::Install => {
            let names = installed.names(&shell, state.rescan);
            state.rescan = false;
            build_install_page(&mut commands, area, &shell, &names, &state.folder_message);
        }
        Page::Settings => build_settings_page(&mut commands, area, &shell),
    }
}

/// Every converted level, by game; a level's button loads it.
fn build_play_page(commands: &mut Commands, area: Entity, shell: &Shell) {
    let levels = list_levels(&shell.data_root);
    commands.entity(area).with_children(|page| {
        heading(page, "Play");
        if levels.is_empty() {
            page.spawn(ui::label(
                "No converted games yet. Convert one under Install games.",
                12.0,
                ui::DIM,
            ));
        }
        // The levels by game, in the list's order.
        let mut games: Vec<(String, Vec<String>)> = Vec::new();
        for (game, level) in levels {
            match games.last_mut() {
                Some((last, levels)) if *last == game => levels.push(level),
                _ => games.push((game, vec![level])),
            }
        }
        for (game, levels) in games {
            let game_dir = shell.game_dir(&game);
            let has_scripts = game_dir.join("scripts").is_dir();
            page.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: px(10),
                margin: UiRect::new(px(0), px(0), px(14), px(4)),
                ..default()
            })
            .with_children(|header| {
                header.spawn(ui::label(game.clone(), 14.0, ui::TEXT));
                if has_scripts {
                    let (menu_game, menu_dir) = (game.clone(), game_dir.clone());
                    header.spawn((
                        ui::accent_button("Main menu", 12.0, None),
                        observe(
                            move |_: On<Activate>,
                                  shell: Res<Shell>,
                                  mut open: MessageWriter<OpenGameMainMenu>| {
                                shell.save_settings();
                                open.write(OpenGameMainMenu {
                                    game: menu_game.clone(),
                                    game_dir: menu_dir.clone(),
                                });
                            },
                        ),
                    ));
                }
            });
            page.spawn(Node {
                flex_wrap: FlexWrap::Wrap,
                column_gap: px(6),
                row_gap: px(6),
                ..default()
            })
            .with_children(|row| {
                for level in levels {
                    let (game, game_dir) = (game.clone(), game_dir.clone());
                    row.spawn((
                        ui::button(level.clone(), 12.0, None),
                        observe(
                            move |_: On<Activate>,
                                  mut commands: Commands,
                                  shell: Res<Shell>,
                                  mut next: ResMut<NextState<AppState>>| {
                                shell.save_settings();
                                commands.insert_resource(LevelChoice {
                                    game: game.clone(),
                                    game_dir: game_dir.clone(),
                                    level: level.clone(),
                                });
                                next.set(AppState::Loading);
                            },
                        ),
                    ));
                }
            });
        }
    });
}

/// The installed games with their state and a Convert button, and the box to
/// add a game folder the stores don't know.
fn build_install_page(
    commands: &mut Commands,
    area: Entity,
    shell: &Shell,
    installed: &[String],
    folder_message: &str,
) {
    commands.entity(area).with_children(|page| {
        heading(page, "Install games");
        page.spawn((
            ui::label(
                "Your S.T.A.L.K.E.R. games found through GOG, Steam and Epic, and the game folders \
                 you added. Converting reads the game's own files and builds Noolith's data from \
                 them; nothing of the games is shipped with Noolith. Progress shows on screen.",
                11.0,
                ui::DIM,
            ),
            Node {
                margin: UiRect::bottom(px(12)),
                max_width: px(900),
                ..default()
            },
        ));
        // A folder the stores don't know about (S.T.A.L.K.E.R. Anomaly, a copy
        // elsewhere): typed or pasted in.
        page.spawn(ui::label(
            "Add a game folder, e.g. C:\\- Anomaly",
            10.0,
            ui::DIM,
        ));
        page.spawn(Node {
            column_gap: px(8),
            margin: UiRect::vertical(px(6)),
            max_width: px(900),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|row| {
            row.spawn((FolderBox, ui::text_input(12.0)));
            row.spawn((
                ui::button("Add folder", 12.0, None),
                observe(|_: On<Activate>, mut commands: Commands| {
                    commands.run_system_cached(add_folder);
                }),
            ));
        });
        if !folder_message.is_empty() {
            page.spawn((
                ui::label(folder_message, 11.0, ui::DIM),
                Node {
                    margin: UiRect::bottom(px(12)),
                    ..default()
                },
            ));
        }
        if installed.is_empty() {
            page.spawn(ui::label("No S.T.A.L.K.E.R. games found.", 12.0, ui::TEXT));
        }
        for game in installed {
            let game_dir = shell.game_dir(game);
            page.spawn((
                InstallRow { game_dir },
                Node {
                    max_width: px(900),
                    margin: UiRect::vertical(px(4)),
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|row| {
                row.spawn((
                    ui::label(game.clone(), 14.0, ui::TEXT),
                    Node {
                        flex_grow: 1.0,
                        ..default()
                    },
                ));
                row.spawn((
                    InstallStatus,
                    ui::label("", 12.0, ui::DIM),
                    Node {
                        margin: UiRect::horizontal(px(12)),
                        ..default()
                    },
                ));
                let target = game.clone();
                row.spawn((
                    ConvertButton,
                    ui::button("Convert", 12.0, None),
                    observe(move |_: On<Activate>, shell: Res<Shell>| {
                        shell.convert(&target, ConvertRequest::default());
                    }),
                ));
            });
        }
    });
}

/// "Add folder", or Enter in the folder box: the folder is added if it holds
/// a game, then the page lists it (`AddFolder`).
fn add_folder(
    mut boxes: Query<&mut EditableText, With<FolderBox>>,
    mut shell: ResMut<Shell>,
    mut state: ResMut<MenuState>,
) {
    let Ok(mut text) = boxes.single_mut() else {
        return;
    };
    let folder = text.value().to_string();
    match installs::add_game_folder(&mut shell.settings, &folder) {
        Ok(name) => {
            shell.save_settings();
            state.folder_message = format!("Added {name}.");
            text.clear();
        }
        Err(error) => {
            let mut chars = error.chars();
            let first = chars.next().map(|c| c.to_uppercase().collect::<String>());
            state.folder_message = format!("{}{}.", first.unwrap_or_default(), chars.as_str());
        }
    }
    state.rebuild = true;
    state.rescan = true;
}

fn add_folder_on_enter(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<bevy::input_focus::InputFocus>,
    boxes: Query<(), With<FolderBox>>,
) {
    if keys.just_pressed(KeyCode::Enter) && focus.get().is_some_and(|entity| boxes.contains(entity))
    {
        commands.run_system_cached(add_folder);
    }
}

/// The Install page's rows, with their state texts and buttons.
#[derive(SystemParam)]
struct InstallRowParts<'w, 's> {
    rows: Query<'w, 's, (&'static InstallRow, &'static Children)>,
    added: Query<'w, 's, (), Added<InstallRow>>,
    statuses: Query<'w, 's, &'static mut Text, With<InstallStatus>>,
    buttons: Query<'w, 's, (Entity, &'static Children), With<ConvertButton>>,
    labels: Query<'w, 's, &'static mut Text, Without<InstallStatus>>,
}

/// The Install page's states, read again every second: "converting...",
/// "converted", "converted by an older version - convert again" or "not
/// converted", and the buttons off while a conversion runs.
fn update_install_rows(
    mut commands: Commands,
    time: Res<Time>,
    mut timer: ResMut<StatusTimer>,
    shell: Res<Shell>,
    parts: InstallRowParts,
) {
    let due = timer.0.tick(time.delta()).just_finished();
    if !due && parts.added.is_empty() {
        return;
    }
    let InstallRowParts {
        rows,
        mut statuses,
        buttons,
        mut labels,
        ..
    } = parts;
    let converting = shell.is_converting();
    for (row, children) in &rows {
        let state = installs::data_status(&row.game_dir, false).state;
        let status = if converting {
            "converting..."
        } else {
            match state {
                DataState::Current => "converted",
                DataState::Outdated => "converted by an older version - convert again",
                DataState::Missing => "not converted",
            }
        };
        let action = if state == DataState::Missing {
            "Convert"
        } else {
            "Convert again"
        };
        for child in children {
            if let Ok(mut text) = statuses.get_mut(*child)
                && text.0 != status
            {
                text.0 = status.to_owned();
            }
            if let Ok((button, button_children)) = buttons.get(*child) {
                if converting {
                    commands.entity(button).insert(InteractionDisabled);
                } else {
                    commands.entity(button).remove::<InteractionDisabled>();
                }
                for label in button_children {
                    if let Ok(mut text) = labels.get_mut(*label)
                        && text.0 != action
                    {
                        text.0 = action.to_owned();
                    }
                }
            }
        }
    }
}

/// Every setting with its slider or check box, saved as it changes. In the
/// main menu, and over a level (`game_menu.rs`).
pub fn build_settings_page(commands: &mut Commands, area: Entity, shell: &Shell) {
    commands.entity(area).with_children(|page| {
        heading(page, "Settings");
        for setting in SETTINGS {
            let name = setting.name;
            page.spawn(Node {
                align_items: AlignItems::Center,
                margin: UiRect::vertical(px(6)),
                ..default()
            })
            .with_children(|row| {
                row.spawn((
                    ui::label(setting.label, 13.0, ui::TEXT),
                    Node {
                        width: px(240),
                        ..default()
                    },
                ));
                if setting.toggle {
                    let mut checkbox = row.spawn((
                        ui::checkbox(),
                        observe(
                            move |change: On<ValueChange<bool>>,
                                  mut commands: Commands,
                                  mut shell: ResMut<Shell>| {
                                shell
                                    .settings
                                    .set(name, if change.value { 1.0 } else { 0.0 });
                                shell.save_settings();
                                if shell.settings.is_on(name) {
                                    commands.entity(change.source).insert(Checked);
                                } else {
                                    commands.entity(change.source).remove::<Checked>();
                                }
                            },
                        ),
                    ));
                    if shell.settings.is_on(name) {
                        checkbox.insert(Checked);
                    }
                } else {
                    row.spawn((
                        ui::slider(setting.min, setting.max, shell.settings.get(name), 320.0),
                        observe(
                            move |change: On<ValueChange<f32>>,
                                  mut commands: Commands,
                                  mut shell: ResMut<Shell>| {
                                shell.settings.set(name, change.value);
                                let value = shell.settings.get(name);
                                commands.entity(change.source).insert(SliderValue(value));
                                // Saved when the slider is let go.
                                if change.is_final {
                                    shell.save_settings();
                                }
                            },
                        ),
                    ));
                    row.spawn((
                        SettingValue(setting),
                        ui::label("", 12.0, ui::DIM),
                        Node {
                            margin: UiRect::horizontal(px(12)),
                            ..default()
                        },
                    ));
                }
            });
        }
        page.spawn((
            ui::label(
                "Settings are saved as they change. In a level, F10 opens them; \
                 the level's own apply when you go back to it.",
                11.0,
                ui::DIM,
            ),
            Node {
                margin: UiRect::top(px(12)),
                ..default()
            },
        ));
    });
}

/// "0.30", or "as in the game" for the game's own time speed.
fn setting_text(setting: &Setting, value: f32) -> String {
    if setting.name == "noolith.TimeFactor" && value < 0.0 {
        "as in the game".to_owned()
    } else {
        format!("{value:.2}")
    }
}

fn update_setting_values(shell: Res<Shell>, mut values: Query<(&mut Text, &SettingValue)>) {
    for (mut text, value) in &mut values {
        let wanted = setting_text(value.0, shell.settings.get(value.0.name));
        if text.0 != wanted {
            text.0 = wanted;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_values() {
        let time = noolith_game::settings::setting("noolith.TimeFactor").unwrap();
        assert_eq!(setting_text(time, -1.0), "as in the game");
        assert_eq!(setting_text(time, 600.0), "600.00");
    }
}
