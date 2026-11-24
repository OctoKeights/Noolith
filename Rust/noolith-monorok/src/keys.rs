//! Monorok's keys, mouse buttons, and typed character events as X-Ray knows
//! them: the DirectInput (`DIK_*`) codes its bindings, scripts and UI are
//! written for. The port of `XrayKeyName` and `DikOf` in NoolithGameUi.cpp
//! (on `unreal-last`) and `keys.rs` (on `bevy-last`).
//!
//! Monorok v0.2's physical `KeyCode` covers movement and modifier keys
//! (`W/A/S/D/E/F/Q`, `Space`, `ShiftLeft`, `ControlLeft`, `Escape`), while OS
//! `WM_CHAR` delivers the remaining ASCII keys (`1`..`0`, `R`, `I`, `P`, `L`,
//! `G`, `` ` ``, `Enter`, `Tab`, `Backspace`, etc.) through
//! `InputEvent::TextInput(char)`. Both map cleanly to X-Ray's DirectInput
//! codes here so weapon slots, reload, torch, inventory, PDA, and the
//! developer console work right away in Pass 1.

use monorok::input::{KeyCode, MouseButton};
use noolith_data::ui::input::key_code_from_name;

/// X-Ray's `DIK_<name>` of a Monorok [`KeyCode`].
fn key_name(key: KeyCode) -> &'static str {
    match key {
        KeyCode::Escape => "ESCAPE",
        KeyCode::Space => "SPACE",
        KeyCode::ShiftLeft => "LSHIFT",
        KeyCode::ControlLeft => "LCONTROL",
        KeyCode::KeyW => "W",
        KeyCode::KeyA => "A",
        KeyCode::KeyS => "S",
        KeyCode::KeyD => "D",
        KeyCode::KeyE => "E",
        KeyCode::KeyF => "F",
        KeyCode::KeyQ => "Q",
    }
}

/// X-Ray's `DIK_<name>` for a `WM_CHAR` / `InputEvent::TextInput` character
/// whose physical key isn't yet in `monorok_input::KeyCode`.
fn char_key_name(ch: char) -> Option<&'static str> {
    Some(match ch.to_ascii_uppercase() {
        '\r' | '\n' => "RETURN",
        '\u{0008}' => "BACK",
        '\t' => "TAB",
        '`' | '~' => "GRAVE",
        ',' | '<' => "COMMA",
        '.' | '>' => "PERIOD",
        '/' | '?' => "SLASH",
        ';' | ':' => "SEMICOLON",
        '\'' | '"' => "APOSTROPHE",
        '[' | '{' => "LBRACKET",
        ']' | '}' => "RBRACKET",
        '\\' | '|' => "BACKSLASH",
        '-' | '_' => "MINUS",
        '=' | '+' => "EQUALS",
        '0' | ')' => "0",
        '1' | '!' => "1",
        '2' | '@' => "2",
        '3' | '#' => "3",
        '4' | '$' => "4",
        '5' | '%' => "5",
        '6' | '^' => "6",
        '7' | '&' => "7",
        '8' | '*' => "8",
        '9' | '(' => "9",
        'B' => "B",
        'C' => "C",
        'G' => "G",
        'H' => "H",
        'I' => "I",
        'J' => "J",
        'K' => "K",
        'L' => "L",
        'M' => "M",
        'N' => "N",
        'O' => "O",
        'P' => "P",
        'R' => "R",
        'T' => "T",
        'U' => "U",
        'V' => "V",
        'X' => "X",
        'Y' => "Y",
        'Z' => "Z",
        _ => return None,
    })
}

/// A Monorok [`KeyCode`]'s DirectInput code.
#[must_use]
pub fn dik_of_key(key: KeyCode) -> i32 {
    key_code_from_name(key_name(key))
}

/// A `TextInput(char)` character's DirectInput code, for keys not already
/// delivered as [`KeyCode`] press/release pairs (`0` if unmapped or covered by
/// [`KeyCode`]).
#[must_use]
pub fn dik_of_char(ch: char) -> i32 {
    char_key_name(ch).map_or(0, key_code_from_name)
}

/// A mouse button's DirectInput code (`MOUSE1` is left), or `0`.
#[must_use]
pub fn dik_of_button(button: MouseButton) -> i32 {
    key_code_from_name(match button {
        MouseButton::Left => "MOUSE1",
        MouseButton::Right => "MOUSE2",
        MouseButton::Middle => "MOUSE3",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monorok_keys_and_chars_map_to_direct_input_codes() {
        assert_eq!(dik_of_key(KeyCode::Escape), 0x01);
        assert_eq!(dik_of_key(KeyCode::ControlLeft), 0x1D);
        assert_eq!(dik_of_key(KeyCode::Space), 0x39);
        assert_eq!(dik_of_key(KeyCode::KeyW), key_code_from_name("W"));
        assert_eq!(dik_of_key(KeyCode::KeyF), key_code_from_name("F"));

        assert_eq!(dik_of_char('1'), 0x02);
        assert_eq!(dik_of_char('0'), 0x0B);
        assert_eq!(dik_of_char('r'), 0x13);
        assert_eq!(dik_of_char('`'), 0x29);
        assert_eq!(dik_of_char('l'), key_code_from_name("L"));
        // Movement keys covered by `KeyCode` don't double-fire through `dik_of_char`.
        assert_eq!(dik_of_char('w'), 0);
        assert_eq!(dik_of_char(' '), 0);

        assert_eq!(dik_of_button(MouseButton::Left), 0x100);
        assert_eq!(dik_of_button(MouseButton::Right), 0x101);
        assert_eq!(dik_of_button(MouseButton::Middle), 0x102);
    }
}
