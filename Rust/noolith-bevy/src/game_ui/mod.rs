//! The games' own UI in Bevy: the HUD, inventory, PDA, talk, trade, dead-body
//! and stash search, tutorials, saved games and scripted main menu. The port
//! of `SNoolithGameUi` and `UNoolithGameUiSubsystem` (NoolithGameUi.cpp, on the
//! `unreal-last` branch).

pub mod render;

use bevy::prelude::*;

pub struct GameUiPlugin;

impl Plugin for GameUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(render::GameUiRenderPlugin);
    }
}
