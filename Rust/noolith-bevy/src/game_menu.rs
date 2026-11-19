//! Noolith's menu in a level: Escape opens Noolith's settings over the level,
//! with the way back to the main menu, and Escape (or Back to the game)
//! closes them again. The camera stays still while it's open. Settings the
//! level is drawn with (path tracing, lamps, shininess, the terrain's detail)
//! apply when it closes; the grass's as they change.
//!
//! Unreal had no such menu (its console, and the level picker in the
//! corner); the games' own pause menu comes with their UI, stage 7 of
//! `docs/BEVY_FRONT_END.md`.

use bevy::camera_controller::free_camera::FreeCameraState;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, observe};

use crate::shell::Shell;
use crate::{AppState, menu, ui};

/// Whether the menu is open.
#[derive(Resource, Default)]
pub struct GameMenu {
    pub open: bool,
}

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
            .add_message::<CloseMenu>()
            .add_systems(Update, open_or_close.run_if(in_state(AppState::Playing)))
            .add_systems(OnExit(AppState::Playing), |mut menu: ResMut<GameMenu>| {
                menu.open = false;
            });
    }
}

/// Escape opens the menu, and Escape or its Back button closes it.
fn open_or_close(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut closes: MessageReader<CloseMenu>,
    mut menu: ResMut<GameMenu>,
    shell: Res<Shell>,
    roots: Query<Entity, With<GameMenuRoot>>,
    mut cameras: Query<&mut FreeCameraState>,
) {
    let escape = keys.just_pressed(KeyCode::Escape);
    let close = closes.read().count() > 0;
    if menu.open && (escape || close) {
        for root in &roots {
            commands.entity(root).despawn();
        }
        menu.open = false;
    } else if !menu.open && escape {
        spawn_menu(&mut commands, &shell);
        menu.open = true;
    } else {
        return;
    }
    // The camera stays still, and lets go of the cursor, while it's open.
    for mut camera in &mut cameras {
        camera.enabled = !menu.open;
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
                    ui::button("Main menu", 13.0, Some(160.0)),
                    observe(|_: On<Activate>, mut next: ResMut<NextState<AppState>>| {
                        next.set(AppState::Menu);
                    }),
                ));
                row.spawn(ui::label("Escape: back to the game", 9.0, ui::DIM));
            });
            area = Some(root.spawn(ui::scroll_column()).id());
        });
    if let Some(area) = area {
        menu::build_settings_page(commands, area, shell);
    }
}
