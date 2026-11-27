//! Noolith's settings overlay in a level: `Escape` (in a level without active
//! scripts) or the top-right `Settings` button opens Noolith's renderer and
//! world settings over the level, and `Escape` or `Back to the game` closes
//! them again. Port of `game_menu.rs` (on `bevy-last`).

use monorok::ui::{AccessRole, FlexDirection, SpriteBatcher, UiNodeId, UiStyle, UiTree};

use crate::menu;
use crate::shell::Shell;
use crate::ui::{UiAction, UiDriver, add_button, add_column, add_heading, add_label, add_row};

#[derive(Debug, Default)]
pub struct GameMenu {
    pub open: bool,
}

pub fn build_in_level_overlay(
    tree: &mut UiTree,
    driver: &mut UiDriver,
    _batcher: &mut SpriteBatcher,
    menu_state: &GameMenu,
    level_label: &str,
    shell: &Shell,
    _viewport: (u32, u32),
) {
    if !menu_state.open {
        // Minimal top-right corner pill (`<game> / <level>` + `Settings`) using an
        // invisible flex spacer so nothing stretches across the sky or overlaps the
        // top-left radar bezel.
        tree.set_root_style(UiStyle {
            direction: FlexDirection::Column,
            padding: 10.0,
            ..UiStyle::default()
        });
        let top_row = add_row(tree, UiNodeId(0), 26.0, 8.0);
        let _spacer = tree.add_child(
            top_row,
            AccessRole::Panel,
            "Viewport3D_Spacer",
            UiStyle {
                flex_grow: 1.0,
                ..UiStyle::default()
            },
            false,
        );
        let pill_w = (level_label.chars().count() as f32 * 10.6 + 24.0).clamp(180.0, 520.0);
        let _lbl = tree.add_child(
            top_row,
            AccessRole::Label,
            level_label,
            UiStyle {
                fixed_width: Some(pill_w),
                fixed_height: Some(24.0),
                ..UiStyle::default()
            },
            false,
        );
        add_button(
            tree,
            driver,
            top_row,
            "Settings",
            Some(96.0),
            24.0,
            UiAction::OpenSettingsOverlay,
        );
        return;
    }

    tree.set_root_style(UiStyle {
        direction: FlexDirection::Column,
        padding: 40.0,
        gap: 12.0,
        ..UiStyle::default()
    });
    let header = add_row(tree, UiNodeId(0), 34.0, 12.0);
    add_heading(tree, header, "NOOLITH");
    add_button(
        tree,
        driver,
        header,
        "Back to the game",
        Some(190.0),
        30.0,
        UiAction::CloseSettingsOverlay,
    );
    add_button(
        tree,
        driver,
        header,
        "Launcher",
        Some(140.0),
        30.0,
        UiAction::ReturnToMenu,
    );
    add_label(tree, header, "Escape: back to the game", 22.0);

    let area = add_column(tree, UiNodeId(0), None, 0.0, 8.0);
    menu::build_settings_page(tree, driver, area, shell);
}
