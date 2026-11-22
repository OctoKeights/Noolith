//! Noolith's settings overlay in a level: `F10` (or the corner's `Settings`
//! button, or `Escape` in a level with no scripts) opens Noolith's renderer
//! and world settings over the level, and `Escape`, `F10` or `Back to the game`
//! closes them again. In a scripted level `Escape` opens the game's own pause
//! menu instead (`game.rs` / `game_ui`).
//!
//! Settings the level is drawn with (path tracing, lamps, shininess, the
//! terrain's detail) apply when it closes; the grass's as they change.

use bevy::prelude::*;
use bevy::ui_widgets::{Activate, observe};

use crate::console::ConsoleState;
use crate::scripts::Scripts;
use crate::shell::Shell;
use crate::{AppState, menu, ui};

/// Whether Noolith's settings overlay is open.
#[derive(Resource, Default)]
pub struct GameMenu {
    pub open: bool,
}

/// Asks for Noolith's settings overlay to open (from the corner button).
#[derive(Message)]
pub struct OpenSettingsMenu;

/// The menu on screen.
#[derive(Component)]
struct GameMenuRoot;

/// Asks for the menu to close, from its button.
#[derive(Message)]
struct CloseMenu;

pub struct GameMenuPlugin;

impl Plugin for GameMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameMenu>()
            .add_message::<OpenSettingsMenu>()
            .add_message::<CloseMenu>()
            .add_systems(Update, open_or_close.run_if(in_state(AppState::Playing)))
            .add_systems(OnExit(AppState::Playing), |mut menu: ResMut<GameMenu>| {
                menu.open = false;
            });
    }
}

/// `F10` (or `Escape` when the level has no scripts) opens the settings menu,
/// and `Escape`, `F10` or its Back button closes it.
#[allow(clippy::too_many_arguments)]
fn open_or_close(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    console: Option<Res<ConsoleState>>,
    mut opens: MessageReader<OpenSettingsMenu>,
    mut closes: MessageReader<CloseMenu>,
    mut menu: ResMut<GameMenu>,
    scripts: Option<NonSend<Scripts>>,
    shell: Res<Shell>,
    roots: Query<Entity, With<GameMenuRoot>>,
) {
    let console_open = console.is_some_and(|c| c.open);
    let escape = !console_open && keys.just_pressed(KeyCode::Escape);
    let f10 = !console_open && keys.just_pressed(KeyCode::F10);
    let open_requested = opens.read().count() > 0;
    let close_requested = closes.read().count() > 0;
    if menu.open && (escape || f10 || close_requested) {
        for root in &roots {
            commands.entity(root).despawn();
        }
        menu.open = false;
    } else if !menu.open && (f10 || open_requested || (escape && scripts.is_none())) {
        spawn_menu(&mut commands, &shell);
        menu.open = true;
    }
}

fn spawn_menu(commands: &mut Commands, shell: &Shell) {
    let mut area = None;
    commands
        .spawn((
            GameMenuRoot,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                padding: UiRect::axes(px(60), px(40)),
                flex_direction: FlexDirection::Column,
                ..default()
            },
            BackgroundColor(Color::BLACK.with_alpha(0.75)),
            GlobalZIndex(500),
            DespawnOnExit(AppState::Playing),
        ))
        .with_children(|root| {
            root.spawn(Node {
                column_gap: px(12),
                margin: UiRect::bottom(px(20)),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|row| {
                row.spawn(ui::label("NOOLITH", 28.0, ui::ACCENT));
                row.spawn((
                    ui::button("Back to the game", 13.0, Some(200.0)),
                    observe(|_: On<Activate>, mut closes: MessageWriter<CloseMenu>| {
                        closes.write(CloseMenu);
                    }),
                ));
                row.spawn((
                    ui::button("Launcher", 13.0, Some(160.0)),
                    observe(|_: On<Activate>, mut next: ResMut<NextState<AppState>>| {
                        next.set(AppState::Menu);
                    }),
                ));
                row.spawn(ui::label("Escape or F10: back to the game", 9.0, ui::DIM));
            });
            area = Some(root.spawn(ui::scroll_column()).id());
        });
    if let Some(area) = area {
        menu::build_settings_page(commands, area, shell);
    }
}
