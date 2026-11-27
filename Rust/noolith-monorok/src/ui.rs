//! Immediate-over-retained UI driver on `monorok::ui::UiTree` and
//! `monorok::ui::SpriteBatcher`.
//!
//! Replaces Bevy's `bevy::ui_widgets` (`ui.rs` on `bevy-last`) with Monorok's
//! accessible Flexbox `UiTree` (`AccessRole::{Panel, Heading, Button, Slider,
//! Label}`), automatic hover highlighting, click activation, continuous slider
//! dragging, and textured/solid progress quads on `SpriteBatcher`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use monorok::core::{Vec2, Vec4};
use monorok::input::{InputEvent, MouseButton};
use monorok::ui::{AccessRole, FlexDirection, Sprite, SpriteBatcher, UiNodeId, UiStyle, UiTree};

use crate::LevelChoice;
use crate::menu::Page;

/// High-level UI interaction emitted by buttons, checkboxes, sliders, and text inputs.
#[derive(Clone, Debug, PartialEq)]
pub enum UiAction {
    SwitchPage(Page),
    StartLevel(LevelChoice),
    OpenGameMainMenu {
        game: String,
        game_dir: PathBuf,
    },
    ConvertGame(String),
    FocusFolderBox(bool),
    SubmitFolderBox,
    ToggleBoolSetting(&'static str),
    DragFloatSetting {
        name: &'static str,
        min: f32,
        max: f32,
        integer: bool,
    },
    OpenSettingsOverlay,
    CloseSettingsOverlay,
    ReturnToMenu,
    QuitApp,
}

/// Maps rendered `UiNodeId`s for the current frame to their interactive actions
/// and tracks active slider drags.
#[derive(Debug, Default)]
pub struct UiDriver {
    bindings: BTreeMap<UiNodeId, UiAction>,
    active_drag: Option<UiNodeId>,
    pub scroll_offset: usize,
}

impl UiDriver {
    pub fn begin_frame(&mut self, tree: &mut UiTree) {
        tree.clear();
        self.bindings.clear();
    }

    pub fn bind(&mut self, id: UiNodeId, action: UiAction) {
        self.bindings.insert(id, action);
    }

    /// Evaluates cursor hover, mouse clicks, and continuous slider drags against
    /// `tree` (after `tree.compute_layout(width, height)`), returning triggered
    /// `(action, normalized_slider_t)` pairs.
    pub fn process_input(
        &mut self,
        tree: &mut UiTree,
        cursor_px: (f32, f32),
        mouse_left_down: bool,
        events: &[InputEvent],
        viewport: (u32, u32),
    ) -> Vec<(UiAction, f32)> {
        tree.compute_layout(viewport.0 as f32, viewport.1 as f32);
        let pt = Vec2::new(cursor_px.0, cursor_px.1);
        let hovered = tree.hit_test(pt);
        tree.set_focused_node(hovered);

        let mut triggered = Vec::new();
        let mut clicked = false;
        for ev in events {
            match *ev {
                InputEvent::MouseButtonPressed(MouseButton::Left) => clicked = true,
                InputEvent::MouseButtonReleased(MouseButton::Left) => self.active_drag = None,
                InputEvent::MouseScrolled { delta_y } => {
                    if delta_y < -0.1 {
                        self.scroll_offset = self.scroll_offset.saturating_add(2);
                    } else if delta_y > 0.1 {
                        self.scroll_offset = self.scroll_offset.saturating_sub(2);
                    }
                }
                _ => {}
            }
        }
        if !mouse_left_down {
            self.active_drag = None;
        }

        if clicked {
            if let Some(id) = hovered {
                if let Some(action) = self.bindings.get(&id).cloned() {
                    if matches!(action, UiAction::DragFloatSetting { .. }) {
                        self.active_drag = Some(id);
                    } else {
                        triggered.push((action, 0.0));
                    }
                }
            } else {
                triggered.push((UiAction::FocusFolderBox(false), 0.0));
            }
        }

        if let Some(drag_id) = self.active_drag
            && let (Some(rect), Some(action)) =
                (tree.rect(drag_id), self.bindings.get(&drag_id).cloned())
        {
            let t = ((pt.x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
            triggered.push((action, t));
        }

        triggered
    }
}

/// Applies keyboard text-entry events (`TextInput`, Backspace/Delete,
/// Enter/NumpadEnter, Escape) to a single-line editable string. Returns
/// `Some(true)` on Enter, `Some(false)` on Escape, or `None` otherwise.
pub fn apply_text_box_events(buffer: &mut String, events: &[InputEvent]) -> Option<bool> {
    use monorok::input::KeyCode;

    let mut result = None;
    let mut handled_erase = false;
    for ev in events {
        match *ev {
            InputEvent::KeyPressed(KeyCode::Escape) => result = Some(false),
            InputEvent::KeyPressed(KeyCode::Enter | KeyCode::NumpadEnter)
            | InputEvent::TextInput('\r' | '\n') => result = Some(true),
            InputEvent::KeyPressed(KeyCode::Backspace | KeyCode::Delete) => {
                buffer.pop();
                handled_erase = true;
            }
            InputEvent::TextInput('\u{0008}') if !handled_erase => {
                buffer.pop();
            }
            InputEvent::TextInput(ch) if !ch.is_control() => {
                buffer.push(ch);
            }
            _ => {}
        }
    }
    result
}

pub fn add_heading(tree: &mut UiTree, parent: UiNodeId, text: impl Into<String>) -> UiNodeId {
    tree.add_child(
        parent,
        AccessRole::Heading,
        text,
        UiStyle {
            fixed_height: Some(32.0),
            ..UiStyle::default()
        },
        false,
    )
}

pub fn add_label(
    tree: &mut UiTree,
    parent: UiNodeId,
    text: impl Into<String>,
    height: f32,
) -> UiNodeId {
    tree.add_child(
        parent,
        AccessRole::Label,
        text,
        UiStyle {
            fixed_height: Some(height),
            ..UiStyle::default()
        },
        false,
    )
}

pub fn add_button(
    tree: &mut UiTree,
    driver: &mut UiDriver,
    parent: UiNodeId,
    label: impl Into<String>,
    width: Option<f32>,
    height: f32,
    action: UiAction,
) -> UiNodeId {
    let id = tree.add_child(
        parent,
        AccessRole::Button,
        label,
        UiStyle {
            fixed_width: width,
            fixed_height: Some(height),
            ..UiStyle::default()
        },
        true,
    );
    driver.bind(id, action);
    id
}

pub fn add_slider(
    tree: &mut UiTree,
    driver: &mut UiDriver,
    parent: UiNodeId,
    label: impl Into<String>,
    width: f32,
    action: UiAction,
) -> UiNodeId {
    let id = tree.add_child(
        parent,
        AccessRole::Slider,
        label,
        UiStyle {
            fixed_width: Some(width),
            fixed_height: Some(26.0),
            ..UiStyle::default()
        },
        true,
    );
    driver.bind(id, action);
    id
}

pub fn add_row(tree: &mut UiTree, parent: UiNodeId, height: f32, gap: f32) -> UiNodeId {
    tree.add_child(
        parent,
        AccessRole::Panel,
        "Viewport3D_Row",
        UiStyle {
            direction: FlexDirection::Row,
            fixed_height: Some(height),
            gap,
            ..UiStyle::default()
        },
        false,
    )
}

pub fn add_column(
    tree: &mut UiTree,
    parent: UiNodeId,
    width: Option<f32>,
    padding: f32,
    gap: f32,
) -> UiNodeId {
    tree.add_child(
        parent,
        AccessRole::Panel,
        "Viewport3D_Col",
        UiStyle {
            direction: FlexDirection::Column,
            fixed_width: width,
            padding,
            gap,
            flex_grow: 1.0,
            ..UiStyle::default()
        },
        false,
    )
}

/// Pushes a solid untextured colour quad (`u32::MAX` selects Monorok's built-in
/// white tile) onto `SpriteBatcher`.
pub fn push_solid_quad(
    batcher: &mut SpriteBatcher,
    rect: [f32; 4],
    rgba: [f32; 4],
    layer: i16,
    z_order: i32,
) {
    batcher.push(Sprite {
        position: Vec2::new(rect[0], rect[1]),
        size: Vec2::new(rect[2], rect[3]),
        uv_min: Vec2::ZERO,
        uv_max: Vec2::ONE,
        tint: Vec4::new(rgba[0], rgba[1], rgba[2], rgba[3]),
        layer,
        z_order,
        atlas_texture_id: u32::MAX,
        ..Sprite::default()
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_click_and_slider_drag_emit_bound_actions() {
        let mut tree = UiTree::new(1.0);
        let mut driver = UiDriver::default();
        driver.begin_frame(&mut tree);
        let col = add_column(&mut tree, UiNodeId(0), Some(300.0), 10.0, 6.0);
        let _btn = add_button(
            &mut tree,
            &mut driver,
            col,
            "Quit",
            Some(200.0),
            30.0,
            UiAction::QuitApp,
        );
        let _sld = add_slider(
            &mut tree,
            &mut driver,
            col,
            "Exposure",
            200.0,
            UiAction::DragFloatSetting {
                name: "noolith.Exposure",
                min: -4.0,
                max: 4.0,
                integer: false,
            },
        );

        let click_btn = driver.process_input(
            &mut tree,
            (50.0, 20.0),
            true,
            &[InputEvent::MouseButtonPressed(MouseButton::Left)],
            (1280, 720),
        );
        assert_eq!(click_btn, vec![(UiAction::QuitApp, 0.0)]);

        let drag_slider = driver.process_input(
            &mut tree,
            (110.0, 58.0),
            true,
            &[InputEvent::MouseButtonPressed(MouseButton::Left)],
            (1280, 720),
        );
        assert_eq!(drag_slider.len(), 1);
        assert!(matches!(
            drag_slider[0].0,
            UiAction::DragFloatSetting {
                name: "noolith.Exposure",
                ..
            }
        ));
        assert!((drag_slider[0].1 - 0.5).abs() < 0.05);
    }

    #[test]
    fn text_box_handles_typing_backspace_and_enter() {
        let mut buf = String::from("C:/GOG");
        let res = apply_text_box_events(
            &mut buf,
            &[
                InputEvent::KeyPressed(monorok::input::KeyCode::Backspace),
                InputEvent::TextInput('g'),
                InputEvent::KeyPressed(monorok::input::KeyCode::Enter),
            ],
        );
        assert_eq!(buf, "C:/GOg");
        assert_eq!(res, Some(true));
    }
}
