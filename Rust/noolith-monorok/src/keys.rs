//! Monorok's physical keys and mouse buttons as X-Ray knows them: the
//! DirectInput (`DIK_*`) codes its bindings, scripts, and UI are written for.
//! Port of `XrayKeyName` and `DikOf` in `NoolithGameUi.cpp` (on `unreal-last`)
//! and `keys.rs` (on `bevy-last`).

use monorok::input::{KeyCode, MouseButton};
use noolith_data::ui::input::key_code_from_name;

/// Every physical [`KeyCode`] exposed by `monorok-input`, polled for press,
/// hold, and release transitions in `game.rs` and `game_ui.rs`.
pub const ALL_KEY_CODES: &[KeyCode] = &[
    KeyCode::KeyA,
    KeyCode::KeyB,
    KeyCode::KeyC,
    KeyCode::KeyD,
    KeyCode::KeyE,
    KeyCode::KeyF,
    KeyCode::KeyG,
    KeyCode::KeyH,
    KeyCode::KeyI,
    KeyCode::KeyJ,
    KeyCode::KeyK,
    KeyCode::KeyL,
    KeyCode::KeyM,
    KeyCode::KeyN,
    KeyCode::KeyO,
    KeyCode::KeyP,
    KeyCode::KeyQ,
    KeyCode::KeyR,
    KeyCode::KeyS,
    KeyCode::KeyT,
    KeyCode::KeyU,
    KeyCode::KeyV,
    KeyCode::KeyW,
    KeyCode::KeyX,
    KeyCode::KeyY,
    KeyCode::KeyZ,
    KeyCode::Digit0,
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
    KeyCode::F1,
    KeyCode::F2,
    KeyCode::F3,
    KeyCode::F4,
    KeyCode::F5,
    KeyCode::F6,
    KeyCode::F7,
    KeyCode::F8,
    KeyCode::F9,
    KeyCode::F10,
    KeyCode::F11,
    KeyCode::F12,
    KeyCode::ArrowUp,
    KeyCode::ArrowDown,
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
    KeyCode::Home,
    KeyCode::End,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Insert,
    KeyCode::Delete,
    KeyCode::Backspace,
    KeyCode::Tab,
    KeyCode::Enter,
    KeyCode::Space,
    KeyCode::ShiftLeft,
    KeyCode::ShiftRight,
    KeyCode::ControlLeft,
    KeyCode::ControlRight,
    KeyCode::AltLeft,
    KeyCode::AltRight,
    KeyCode::Minus,
    KeyCode::Equal,
    KeyCode::BracketLeft,
    KeyCode::BracketRight,
    KeyCode::Backslash,
    KeyCode::Semicolon,
    KeyCode::Quote,
    KeyCode::Comma,
    KeyCode::Period,
    KeyCode::Slash,
    KeyCode::Backquote,
    KeyCode::CapsLock,
    KeyCode::NumLock,
    KeyCode::ScrollLock,
    KeyCode::Pause,
    KeyCode::Numpad0,
    KeyCode::Numpad1,
    KeyCode::Numpad2,
    KeyCode::Numpad3,
    KeyCode::Numpad4,
    KeyCode::Numpad5,
    KeyCode::Numpad6,
    KeyCode::Numpad7,
    KeyCode::Numpad8,
    KeyCode::Numpad9,
    KeyCode::NumpadMultiply,
    KeyCode::NumpadAdd,
    KeyCode::NumpadSubtract,
    KeyCode::NumpadDecimal,
    KeyCode::NumpadDivide,
    KeyCode::NumpadEnter,
    KeyCode::Escape,
];

/// Every [`MouseButton`] exposed by `monorok-input` (`MOUSE1`..`MOUSE5`).
pub const ALL_MOUSE_BUTTONS: [MouseButton; 5] = [
    MouseButton::Left,
    MouseButton::Right,
    MouseButton::Middle,
    MouseButton::Back,
    MouseButton::Forward,
];

const _: () = assert!(ALL_KEY_CODES.len() <= 128);
const _: () = assert!(ALL_MOUSE_BUTTONS.len() <= 8);

/// Zero-allocation stack bitset over [`ALL_KEY_CODES`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeySet(u128);

impl KeySet {
    #[must_use]
    pub fn poll(ctx: &monorok::EngineContext) -> Self {
        let mut bits = 0u128;
        for (idx, &k) in ALL_KEY_CODES.iter().enumerate() {
            if ctx.is_key_down(k) {
                bits |= 1u128 << idx;
            }
        }
        Self(bits)
    }

    pub fn clear(&mut self) {
        self.0 = 0;
    }

    #[must_use]
    pub fn contains(self, key: KeyCode) -> bool {
        ALL_KEY_CODES
            .iter()
            .position(|&k| k == key)
            .is_some_and(|idx| (self.0 & (1u128 << idx)) != 0)
    }

    pub fn difference(self, other: Self) -> KeySetIter {
        KeySetIter(self.0 & !other.0)
    }
}

pub struct KeySetIter(u128);

impl Iterator for KeySetIter {
    type Item = KeyCode;

    fn next(&mut self) -> Option<Self::Item> {
        if self.0 == 0 {
            return None;
        }
        let bit = self.0.trailing_zeros() as usize;
        self.0 &= self.0 - 1;
        ALL_KEY_CODES.get(bit).copied()
    }
}

/// Zero-allocation stack bitset over [`ALL_MOUSE_BUTTONS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MouseSet(u8);

impl MouseSet {
    #[must_use]
    pub fn poll(ctx: &monorok::EngineContext) -> Self {
        let mut bits = 0u8;
        for (idx, &b) in ALL_MOUSE_BUTTONS.iter().enumerate() {
            if ctx.is_mouse_down(b) {
                bits |= 1u8 << idx;
            }
        }
        Self(bits)
    }

    pub fn clear(&mut self) {
        self.0 = 0;
    }

    #[must_use]
    pub fn contains(self, btn: MouseButton) -> bool {
        ALL_MOUSE_BUTTONS
            .iter()
            .position(|&b| b == btn)
            .is_some_and(|idx| (self.0 & (1u8 << idx)) != 0)
    }

    pub fn difference(self, other: Self) -> MouseSetIter {
        MouseSetIter(self.0 & !other.0)
    }
}

pub struct MouseSetIter(u8);

impl Iterator for MouseSetIter {
    type Item = MouseButton;

    fn next(&mut self) -> Option<Self::Item> {
        if self.0 == 0 {
            return None;
        }
        let bit = self.0.trailing_zeros() as usize;
        self.0 &= self.0 - 1;
        ALL_MOUSE_BUTTONS.get(bit).copied()
    }
}

/// X-Ray's `DIK_<name>` of a Monorok [`KeyCode`].
fn key_name(key: KeyCode) -> &'static str {
    match key {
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
        KeyCode::Backspace => "BACK",
        KeyCode::Tab => "TAB",
        KeyCode::Enter => "RETURN",
        KeyCode::Space => "SPACE",
        KeyCode::ShiftLeft => "LSHIFT",
        KeyCode::ShiftRight => "RSHIFT",
        KeyCode::ControlLeft => "LCONTROL",
        KeyCode::ControlRight => "RCONTROL",
        KeyCode::AltLeft => "LMENU",
        KeyCode::AltRight => "RMENU",
        KeyCode::Minus => "MINUS",
        KeyCode::Equal => "EQUALS",
        KeyCode::BracketLeft => "LBRACKET",
        KeyCode::BracketRight => "RBRACKET",
        KeyCode::Backslash => "BACKSLASH",
        KeyCode::Semicolon => "SEMICOLON",
        KeyCode::Quote => "APOSTROPHE",
        KeyCode::Comma => "COMMA",
        KeyCode::Period => "PERIOD",
        KeyCode::Slash => "SLASH",
        KeyCode::Backquote => "GRAVE",
        KeyCode::CapsLock => "CAPITAL",
        KeyCode::NumLock => "NUMLOCK",
        KeyCode::ScrollLock => "SCROLL",
        KeyCode::Pause => "PAUSE",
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
        KeyCode::NumpadMultiply => "MULTIPLY",
        KeyCode::NumpadAdd => "ADD",
        KeyCode::NumpadSubtract => "SUBTRACT",
        KeyCode::NumpadDecimal => "DECIMAL",
        KeyCode::NumpadDivide => "DIVIDE",
        KeyCode::NumpadEnter => "NUMPADENTER",
        KeyCode::Escape => "ESCAPE",
    }
}

/// A Monorok [`KeyCode`]'s DirectInput code.
#[must_use]
pub fn dik_of_key(key: KeyCode) -> i32 {
    key_code_from_name(key_name(key))
}

/// A mouse button's DirectInput code (`MOUSE1`..`MOUSE5`).
#[must_use]
pub fn dik_of_button(button: MouseButton) -> i32 {
    key_code_from_name(match button {
        MouseButton::Left => "MOUSE1",
        MouseButton::Right => "MOUSE2",
        MouseButton::Middle => "MOUSE3",
        MouseButton::Back => "MOUSE4",
        MouseButton::Forward => "MOUSE5",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_physical_keycode_and_mouse_button_maps_to_distinct_direct_input_code() {
        assert_eq!(ALL_KEY_CODES.len(), 100);
        let mut seen_keys = BTreeSet::new();
        let mut seen_diks = BTreeSet::new();
        for &key in ALL_KEY_CODES {
            assert!(seen_keys.insert(key), "duplicate KeyCode {key:?}");
            let dik = dik_of_key(key);
            assert!(dik > 0, "{key:?} mapped to 0");
            assert!(seen_diks.insert(dik), "{key:?} collided on DIK {dik:#x}");
        }

        assert_eq!(dik_of_key(KeyCode::Escape), 0x01);
        assert_eq!(dik_of_key(KeyCode::Digit1), 0x02);
        assert_eq!(dik_of_key(KeyCode::Digit0), 0x0B);
        assert_eq!(dik_of_key(KeyCode::KeyR), 0x13);
        assert_eq!(dik_of_key(KeyCode::ControlLeft), 0x1D);
        assert_eq!(dik_of_key(KeyCode::ControlRight), 0x9D);
        assert_eq!(dik_of_key(KeyCode::Backquote), 0x29);
        assert_eq!(dik_of_key(KeyCode::Space), 0x39);
        assert_eq!(dik_of_key(KeyCode::F5), 0x3F);
        assert_eq!(dik_of_key(KeyCode::F9), 0x43);
        assert_eq!(dik_of_key(KeyCode::NumpadEnter), 0x9C);
        assert_eq!(dik_of_key(KeyCode::ArrowUp), 0xC8);
        assert_eq!(dik_of_key(KeyCode::ArrowDown), 0xD0);

        assert_eq!(dik_of_button(MouseButton::Left), 0x100);
        assert_eq!(dik_of_button(MouseButton::Right), 0x101);
        assert_eq!(dik_of_button(MouseButton::Middle), 0x102);
        assert_eq!(dik_of_button(MouseButton::Back), 0x103);
        assert_eq!(dik_of_button(MouseButton::Forward), 0x104);
    }
}
