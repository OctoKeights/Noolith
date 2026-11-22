//! The look of Noolith's own screens: the menu, the loading screen and the
//! level's overlay. Unreal drew them with Slate's stock widgets in the menu's
//! colours (NoolithMenuGameMode.cpp, NoolithLoadingScreen.cpp on the
//! `unreal-last` branch); here they are Bevy UI's headless widgets
//! (`bevy::ui_widgets`: buttons, sliders, check boxes and text boxes) with
//! the same colours, styled by the systems of [`UiStylePlugin`].

use bevy::input_focus::tab_navigation::TabIndex;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{EditableText, TextCursorStyle};
use bevy::ui::{Checked, InteractionDisabled, Pressed};
use bevy::ui_widgets::{
    Button, Checkbox, Slider, SliderDragState, SliderRange, SliderThumb, SliderValue, TextInput,
    TrackClick,
};

/// The menu's background (Slate's `FLinearColor`s are linear).
pub const BACKGROUND: Color = Color::linear_rgb(0.02, 0.025, 0.02);
/// The loading screen's darker one.
pub const LOADING_BACKGROUND: Color = Color::linear_rgb(0.015, 0.017, 0.014);
/// Titles, headings, the bar.
pub const ACCENT: Color = Color::linear_rgb(0.85, 0.65, 0.25);
/// Notes and values.
pub const DIM: Color = Color::linear_rgb(0.65, 0.65, 0.65);
/// The loading screen's subtitle and time left.
pub const LOADING_DIM: Color = Color::linear_rgb(0.55, 0.55, 0.52);
pub const TEXT: Color = Color::linear_rgb(0.9, 0.9, 0.9);
const BUTTON: Color = Color::linear_rgb(0.035, 0.038, 0.035);
const BUTTON_HOVERED: Color = Color::linear_rgb(0.07, 0.075, 0.068);
const BUTTON_PRESSED: Color = Color::linear_rgb(0.16, 0.12, 0.04);
const BUTTON_DISABLED: Color = Color::linear_rgb(0.02, 0.022, 0.02);
const EDGE: Color = Color::linear_rgb(0.1, 0.1, 0.1);
const TRACK: Color = Color::linear_rgb(0.08, 0.08, 0.08);

/// A Slate font size (points at 96 dots an inch) as Bevy's pixels.
pub fn font(points: f32) -> TextFont {
    TextFont {
        font_size: FontSize::Px(points * 4.0 / 3.0),
        ..default()
    }
}

/// A line of text.
pub fn label(text: impl Into<String>, points: f32, colour: Color) -> impl Bundle {
    (Text::new(text), font(points), TextColor(colour))
}

/// A button with a label, `width` wide or as wide as its label.
#[derive(Component)]
pub struct MenuButton;

pub fn button(text: impl Into<String>, points: f32, width: Option<f32>) -> impl Bundle {
    styled_button(text, points, width, TEXT)
}

/// A button whose label is drawn in the menu's accent colour (`Main menu` on
/// the Play page).
pub fn accent_button(text: impl Into<String>, points: f32, width: Option<f32>) -> impl Bundle {
    styled_button(text, points, width, ACCENT)
}

fn styled_button(
    text: impl Into<String>,
    points: f32,
    width: Option<f32>,
    colour: Color,
) -> impl Bundle {
    (
        Button,
        MenuButton,
        Hovered::default(),
        TabIndex(0),
        Node {
            width: width.map_or(Val::Auto, px),
            padding: UiRect::axes(px(12), px(6)),
            border: UiRect::all(px(1)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(px(3)),
            ..default()
        },
        BackgroundColor(BUTTON),
        BorderColor::all(EDGE),
        children![label(text, points, colour)],
    )
}

/// A slider (Slate's `SSlider`).
#[derive(Component)]
pub struct MenuSlider;

#[derive(Component)]
struct MenuSliderThumb;

pub fn slider(min: f32, max: f32, value: f32, width: f32) -> impl Bundle {
    (
        Slider {
            track_click: TrackClick::Snap,
            ..default()
        },
        MenuSlider,
        SliderValue(value),
        SliderRange::new(min, max),
        Hovered::default(),
        TabIndex(0),
        Node {
            width: px(width),
            height: px(16),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![
            (
                Node {
                    height: px(4),
                    border_radius: BorderRadius::all(px(2)),
                    ..default()
                },
                BackgroundColor(TRACK),
            ),
            (
                // The thumb's place, short of the end by the thumb's width.
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    right: px(10),
                    top: px(0),
                    bottom: px(0),
                    ..default()
                },
                children![(
                    MenuSliderThumb,
                    SliderThumb,
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(10),
                        height: px(16),
                        left: percent(0),
                        border_radius: BorderRadius::all(px(2)),
                        ..default()
                    },
                    BackgroundColor(ACCENT),
                )],
            ),
        ],
    )
}

/// A check box (Slate's `SCheckBox`). Insert [`Checked`] to show it ticked.
#[derive(Component)]
pub struct MenuCheckbox;

#[derive(Component)]
struct MenuCheckMark;

pub fn checkbox() -> impl Bundle {
    (
        Checkbox,
        MenuCheckbox,
        Hovered::default(),
        TabIndex(0),
        Node {
            width: px(18),
            height: px(18),
            border: UiRect::all(px(2)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(px(3)),
            ..default()
        },
        BorderColor::all(DIM),
        children![(
            MenuCheckMark,
            Node {
                width: px(8),
                height: px(8),
                border_radius: BorderRadius::all(px(1)),
                ..default()
            },
            BackgroundColor(Color::NONE),
        )],
    )
}

/// A one-line text box (Slate's `SEditableTextBox`).
pub fn text_input(points: f32) -> impl Bundle {
    (
        TextInput,
        EditableText {
            allow_newlines: false,
            ..default()
        },
        TextLayout::no_wrap(),
        font(points),
        TextColor(TEXT),
        TextCursorStyle::default(),
        TabIndex(0),
        Node {
            flex_grow: 1.0,
            padding: UiRect::axes(px(8), px(4)),
            border: UiRect::all(px(1)),
            ..default()
        },
        BorderColor::all(EDGE),
        BackgroundColor(TRACK),
    )
}

/// A scrolling column, for a page longer than the window.
pub fn scroll_column() -> impl Bundle {
    (
        bevy::ui_widgets::ScrollArea,
        Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            overflow: Overflow::scroll_y(),
            ..default()
        },
    )
}

/// The widgets' colours as they're hovered, pressed, ticked or disabled.
pub struct UiStylePlugin;

impl Plugin for UiStylePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (style_buttons, style_sliders, style_checkboxes));
    }
}

/// A button's state, its colour and its label.
type ButtonParts = (
    &'static Hovered,
    Has<Pressed>,
    Has<InteractionDisabled>,
    &'static mut BackgroundColor,
    &'static Children,
);

/// A slider's place, value, range and state.
type SliderParts = (
    Entity,
    &'static SliderValue,
    &'static SliderRange,
    &'static Hovered,
    &'static SliderDragState,
);

/// A slider whose value, range or state changed.
type ChangedSlider = (
    Or<(
        Changed<SliderValue>,
        Changed<SliderRange>,
        Changed<Hovered>,
        Changed<SliderDragState>,
    )>,
    With<MenuSlider>,
);

fn style_buttons(
    mut buttons: Query<ButtonParts, With<MenuButton>>,
    mut texts: Query<&mut TextColor>,
) {
    for (hovered, pressed, disabled, mut background, children) in &mut buttons {
        let colour = match (disabled, pressed, hovered.0) {
            (true, _, _) => BUTTON_DISABLED,
            (false, true, _) => BUTTON_PRESSED,
            (false, false, true) => BUTTON_HOVERED,
            _ => BUTTON,
        };
        if background.0 != colour {
            background.0 = colour;
        }
        for child in children {
            if let Ok(mut text) = texts.get_mut(*child) {
                let colour = if disabled { DIM } else { TEXT };
                if text.0 != colour {
                    text.0 = colour;
                }
            }
        }
    }
}

fn style_sliders(
    sliders: Query<SliderParts, ChangedSlider>,
    children: Query<&Children>,
    mut thumbs: Query<(&mut Node, &mut BackgroundColor), With<MenuSliderThumb>>,
) {
    for (slider, value, range, hovered, drag) in &sliders {
        for child in children.iter_descendants(slider) {
            if let Ok((mut node, mut colour)) = thumbs.get_mut(child) {
                node.left = percent(range.thumb_position(value.0) * 100.0);
                colour.0 = if hovered.0 || drag.dragging {
                    ACCENT.lighter(0.15)
                } else {
                    ACCENT
                };
            }
        }
    }
}

fn style_checkboxes(
    mut boxes: Query<(&Hovered, Has<Checked>, &Children, &mut BorderColor), With<MenuCheckbox>>,
    mut marks: Query<&mut BackgroundColor, With<MenuCheckMark>>,
) {
    for (hovered, checked, children, mut border) in &mut boxes {
        *border = BorderColor::all(if hovered.0 { TEXT } else { DIM });
        for child in children {
            if let Ok(mut mark) = marks.get_mut(*child) {
                mark.0 = if checked { ACCENT } else { Color::NONE };
            }
        }
    }
}
