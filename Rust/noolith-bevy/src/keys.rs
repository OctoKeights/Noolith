//! Bevy's keys and mouse buttons as X-Ray knows them: the DirectInput codes
//! its bindings, scripts and UI are written for. The port of `XrayKeyName`
//! and `DikOf` in NoolithGameUi.cpp (on the `unreal-last` branch); the codes
//! themselves are the core's (`noolith_data::ui::input`).

use bevy::prelude::{KeyCode, MouseButton};
use noolith_data::ui::input::key_code_from_name;

/// X-Ray's name of a key (DIK_<name>), for the keys Unreal's front end knew.
fn key_name(key: KeyCode) -> Option<&'static str> {
    Some(match key {
        KeyCode::Escape => "ESCAPE",
        KeyCode::Enter => "RETURN",
        KeyCode::Space => "SPACE",
        KeyCode::Backspace => "BACK",
        KeyCode::Tab => "TAB",
        KeyCode::ArrowUp => "UP",
        KeyCode::ArrowDown => "DOWN",
        KeyCode::ArrowLeft => "LEFT",
        KeyCode::ArrowRight => "RIGHT",
        KeyCode::Home => "HOME",
        KeyCode::End => "END",
        KeyCode::PageUp => "PRIOR",
        KeyCode::PageDown => "NEXT",
        KeyCode::Insert => "INSERT",
        KeyCode::Delete => "DELETE",
        KeyCode::ShiftLeft => "LSHIFT",
        KeyCode::ShiftRight => "RSHIFT",
        KeyCode::ControlLeft => "LCONTROL",
        KeyCode::ControlRight => "RCONTROL",
        KeyCode::AltLeft => "LMENU",
        KeyCode::AltRight => "RMENU",
        KeyCode::CapsLock => "CAPITAL",
        KeyCode::Backquote => "GRAVE",
        KeyCode::Comma => "COMMA",
        KeyCode::Period => "PERIOD",
        KeyCode::Slash => "SLASH",
        KeyCode::Semicolon => "SEMICOLON",
        KeyCode::Quote => "APOSTROPHE",
        KeyCode::BracketLeft => "LBRACKET",
        KeyCode::BracketRight => "RBRACKET",
        KeyCode::Backslash => "BACKSLASH",
        KeyCode::Minus => "MINUS",
        KeyCode::Equal => "EQUALS",
        KeyCode::Pause => "PAUSE",
        KeyCode::NumLock => "NUMLOCK",
        KeyCode::ScrollLock => "SCROLL",
        KeyCode::NumpadMultiply => "MULTIPLY",
        KeyCode::NumpadAdd => "ADD",
        KeyCode::NumpadSubtract => "SUBTRACT",
        KeyCode::NumpadDecimal => "DECIMAL",
        KeyCode::NumpadDivide => "DIVIDE",
        KeyCode::Digit0 => "0",
        KeyCode::Digit1 => "1",
        KeyCode::Digit2 => "2",
        KeyCode::Digit3 => "3",
        KeyCode::Digit4 => "4",
        KeyCode::Digit5 => "5",
        KeyCode::Digit6 => "6",
        KeyCode::Digit7 => "7",
        KeyCode::Digit8 => "8",
        KeyCode::Digit9 => "9",
        KeyCode::Numpad0 => "NUMPAD0",
        KeyCode::Numpad1 => "NUMPAD1",
        KeyCode::Numpad2 => "NUMPAD2",
        KeyCode::Numpad3 => "NUMPAD3",
        KeyCode::Numpad4 => "NUMPAD4",
        KeyCode::Numpad5 => "NUMPAD5",
        KeyCode::Numpad6 => "NUMPAD6",
        KeyCode::Numpad7 => "NUMPAD7",
        KeyCode::Numpad8 => "NUMPAD8",
        KeyCode::Numpad9 => "NUMPAD9",
        KeyCode::F1 => "F1",
        KeyCode::F2 => "F2",
        KeyCode::F3 => "F3",
        KeyCode::F4 => "F4",
        KeyCode::F5 => "F5",
        KeyCode::F6 => "F6",
        KeyCode::F7 => "F7",
        KeyCode::F8 => "F8",
        KeyCode::F9 => "F9",
        KeyCode::F10 => "F10",
        KeyCode::F11 => "F11",
        KeyCode::F12 => "F12",
        KeyCode::KeyA => "A",
        KeyCode::KeyB => "B",
        KeyCode::KeyC => "C",
        KeyCode::KeyD => "D",
        KeyCode::KeyE => "E",
        KeyCode::KeyF => "F",
        KeyCode::KeyG => "G",
        KeyCode::KeyH => "H",
        KeyCode::KeyI => "I",
        KeyCode::KeyJ => "J",
        KeyCode::KeyK => "K",
        KeyCode::KeyL => "L",
        KeyCode::KeyM => "M",
        KeyCode::KeyN => "N",
        KeyCode::KeyO => "O",
        KeyCode::KeyP => "P",
        KeyCode::KeyQ => "Q",
        KeyCode::KeyR => "R",
        KeyCode::KeyS => "S",
        KeyCode::KeyT => "T",
        KeyCode::KeyU => "U",
        KeyCode::KeyV => "V",
        KeyCode::KeyW => "W",
        KeyCode::KeyX => "X",
        KeyCode::KeyY => "Y",
        KeyCode::KeyZ => "Z",
        _ => return None,
    })
}

/// A key's DIK code, or 0 for a key X-Ray has none for.
pub fn dik_of_key(key: KeyCode) -> i32 {
    key_name(key).map_or(0, key_code_from_name)
}

/// A mouse button's code as X-Ray's bindings have it (MOUSE1 is the left),
/// or 0.
pub fn dik_of_button(button: MouseButton) -> i32 {
    key_code_from_name(match button {
        MouseButton::Left => "MOUSE1",
        MouseButton::Right => "MOUSE2",
        MouseButton::Middle => "MOUSE3",
        MouseButton::Back => "MOUSE4",
        MouseButton::Forward => "MOUSE5",
        MouseButton::Other(_) => return 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_are_direct_inputs() {
        assert_eq!(dik_of_key(KeyCode::Escape), 0x01);
        assert_eq!(dik_of_key(KeyCode::Digit1), 0x02);
        assert_eq!(dik_of_key(KeyCode::Digit0), 0x0B);
        assert_eq!(dik_of_key(KeyCode::KeyR), 0x13);
        assert_eq!(dik_of_key(KeyCode::ControlLeft), 0x1D);
        assert_eq!(dik_of_key(KeyCode::Backquote), 0x29);
        assert_eq!(dik_of_key(KeyCode::F12), 0x58);
        assert_eq!(dik_of_key(KeyCode::Numpad7), 0x47);
        assert_eq!(dik_of_key(KeyCode::PageDown), 0xD1);
        assert_eq!(dik_of_key(KeyCode::F24), 0);
        assert_eq!(dik_of_button(MouseButton::Left), 0x100);
        assert_eq!(dik_of_button(MouseButton::Forward), 0x104);
        assert_eq!(dik_of_button(MouseButton::Other(7)), 0);
    }

    #[test]
    fn every_named_key_has_a_code() {
        // A name the core doesn't know would be a key that silently does nothing.
        let keys = [
            KeyCode::Enter,
            KeyCode::Space,
            KeyCode::Backspace,
            KeyCode::Tab,
            KeyCode::ArrowUp,
            KeyCode::ArrowDown,
            KeyCode::ArrowLeft,
            KeyCode::ArrowRight,
            KeyCode::Home,
            KeyCode::End,
            KeyCode::PageUp,
            KeyCode::Insert,
            KeyCode::Delete,
            KeyCode::ShiftLeft,
            KeyCode::ShiftRight,
            KeyCode::ControlRight,
            KeyCode::AltLeft,
            KeyCode::AltRight,
            KeyCode::CapsLock,
            KeyCode::Comma,
            KeyCode::Period,
            KeyCode::Slash,
            KeyCode::Semicolon,
            KeyCode::Quote,
            KeyCode::BracketLeft,
            KeyCode::BracketRight,
            KeyCode::Backslash,
            KeyCode::Minus,
            KeyCode::Equal,
            KeyCode::Pause,
            KeyCode::NumLock,
            KeyCode::ScrollLock,
            KeyCode::NumpadMultiply,
            KeyCode::NumpadAdd,
            KeyCode::NumpadSubtract,
            KeyCode::NumpadDecimal,
            KeyCode::NumpadDivide,
            KeyCode::Numpad0,
            KeyCode::Numpad9,
            KeyCode::F1,
            KeyCode::F10,
            KeyCode::F11,
            KeyCode::KeyA,
            KeyCode::KeyZ,
        ];
        for key in keys {
            assert_ne!(dik_of_key(key), 0, "{key:?}");
        }
    }
}
