//! Keys as the games' scripts and configs name them. The port of
//! `Converter/NoolithData/src/Ui/UiInput.cpp`: DirectInput key codes
//! (DIK_ESCAPE = 1, ...), X-Ray's key names (kESCAPE), and the actions bound to
//! them (kQUIT, kUI_ACCEPT, ...) from default_controls.ltx and the user's
//! bindings.

use crate::ui::core::FileSystem;
use std::collections::BTreeMap;

/// DirectInput key codes (dinput.h), as the games' `DIK_keys` table and key
/// names use them: the name without the "DIK_" or "k" prefix, and the code. The
/// last five are the mouse buttons as X-Ray's bindings name them.
#[rustfmt::skip]
const KEYS: [(&str, i32); 126] = [
    ("ESCAPE", 0x01), ("1", 0x02), ("2", 0x03), ("3", 0x04), ("4", 0x05), ("5", 0x06), ("6", 0x07),
    ("7", 0x08), ("8", 0x09), ("9", 0x0A), ("0", 0x0B), ("MINUS", 0x0C), ("EQUALS", 0x0D),
    ("BACK", 0x0E), ("TAB", 0x0F), ("Q", 0x10), ("W", 0x11), ("E", 0x12), ("R", 0x13), ("T", 0x14),
    ("Y", 0x15), ("U", 0x16), ("I", 0x17), ("O", 0x18), ("P", 0x19), ("LBRACKET", 0x1A),
    ("RBRACKET", 0x1B), ("RETURN", 0x1C), ("LCONTROL", 0x1D), ("A", 0x1E), ("S", 0x1F), ("D", 0x20),
    ("F", 0x21), ("G", 0x22), ("H", 0x23), ("J", 0x24), ("K", 0x25), ("L", 0x26),
    ("SEMICOLON", 0x27), ("APOSTROPHE", 0x28), ("GRAVE", 0x29), ("LSHIFT", 0x2A),
    ("BACKSLASH", 0x2B), ("Z", 0x2C), ("X", 0x2D), ("C", 0x2E), ("V", 0x2F), ("B", 0x30),
    ("N", 0x31), ("M", 0x32), ("COMMA", 0x33), ("PERIOD", 0x34), ("SLASH", 0x35), ("RSHIFT", 0x36),
    ("MULTIPLY", 0x37), ("LMENU", 0x38), ("SPACE", 0x39), ("CAPITAL", 0x3A), ("F1", 0x3B),
    ("F2", 0x3C), ("F3", 0x3D), ("F4", 0x3E), ("F5", 0x3F), ("F6", 0x40), ("F7", 0x41),
    ("F8", 0x42), ("F9", 0x43), ("F10", 0x44), ("NUMLOCK", 0x45), ("SCROLL", 0x46),
    ("NUMPAD7", 0x47), ("NUMPAD8", 0x48), ("NUMPAD9", 0x49), ("SUBTRACT", 0x4A), ("NUMPAD4", 0x4B),
    ("NUMPAD5", 0x4C), ("NUMPAD6", 0x4D), ("ADD", 0x4E), ("NUMPAD1", 0x4F), ("NUMPAD2", 0x50),
    ("NUMPAD3", 0x51), ("NUMPAD0", 0x52), ("DECIMAL", 0x53), ("F11", 0x57), ("F12", 0x58),
    ("F13", 0x64), ("F14", 0x65), ("F15", 0x66), ("KANA", 0x70), ("CONVERT", 0x79),
    ("NOCONVERT", 0x7B), ("YEN", 0x7D), ("NUMPADEQUALS", 0x8D), ("CIRCUMFLEX", 0x90), ("AT", 0x91),
    ("COLON", 0x92), ("UNDERLINE", 0x93), ("KANJI", 0x94), ("STOP", 0x95), ("AX", 0x96),
    ("UNLABELED", 0x97), ("NUMPADENTER", 0x9C), ("RCONTROL", 0x9D), ("NUMPADCOMMA", 0xB3),
    ("DIVIDE", 0xB5), ("SYSRQ", 0xB7), ("RMENU", 0xB8), ("PAUSE", 0xC5), ("HOME", 0xC7),
    ("UP", 0xC8), ("PRIOR", 0xC9), ("LEFT", 0xCB), ("RIGHT", 0xCD), ("END", 0xCF), ("DOWN", 0xD0),
    ("NEXT", 0xD1), ("INSERT", 0xD2), ("DELETE", 0xD3), ("LWIN", 0xDB), ("RWIN", 0xDC),
    ("APPS", 0xDD), ("MOUSE1", 0x100), ("MOUSE2", 0x101), ("MOUSE3", 0x102), ("MOUSE4", 0x103),
    ("MOUSE5", 0x104),
];

/// The actions in X-Ray's table order (xr_level_controller.cpp): the bind name
/// of default_controls.ltx, and the `EGameActions` name the scripts use.
const ACTIONS: [(&str, &str); 120] = [
    ("look_around", "kLOOK_AROUND"),
    ("left", "kLEFT"),
    ("right", "kRIGHT"),
    ("up", "kUP"),
    ("down", "kDOWN"),
    ("move_around", "kMOVE_AROUND"),
    ("forward", "kFWD"),
    ("back", "kBACK"),
    ("lstrafe", "kL_STRAFE"),
    ("rstrafe", "kR_STRAFE"),
    ("llookout", "kL_LOOKOUT"),
    ("rlookout", "kR_LOOKOUT"),
    ("jump", "kJUMP"),
    ("crouch", "kCROUCH"),
    ("crouch_toggle", "kCROUCH_TOGGLE"),
    ("accel", "kACCEL"),
    ("sprint_toggle", "kSPRINT_TOGGLE"),
    ("turn_engine", "kENGINE"),
    ("cam_1", "kCAM_1"),
    ("cam_2", "kCAM_2"),
    ("cam_3", "kCAM_3"),
    ("cam_4", "kCAM_4"),
    ("cam_zoom_in", "kCAM_ZOOM_IN"),
    ("cam_zoom_out", "kCAM_ZOOM_OUT"),
    ("cam_autoaim", "kCAM_AUTOAIM"),
    ("torch", "kTORCH"),
    ("night_vision", "kNIGHT_VISION"),
    ("show_detector", "kDETECTOR"),
    ("wpn_1", "kWPN_1"),
    ("wpn_2", "kWPN_2"),
    ("wpn_3", "kWPN_3"),
    ("wpn_4", "kWPN_4"),
    ("wpn_5", "kWPN_5"),
    ("wpn_6", "kWPN_6"),
    ("artefact", "kARTEFACT"),
    ("wpn_next", "kWPN_NEXT"),
    ("wpn_fire", "kWPN_FIRE"),
    ("wpn_zoom", "kWPN_ZOOM"),
    ("wpn_zoom_inc", "kWPN_ZOOM_INC"),
    ("wpn_zoom_dec", "kWPN_ZOOM_DEC"),
    ("wpn_reload", "kWPN_RELOAD"),
    ("wpn_func", "kWPN_FUNC"),
    ("wpn_firemode_prev", "kWPN_FIREMODE_PREV"),
    ("wpn_firemode_next", "kWPN_FIREMODE_NEXT"),
    ("pause", "kPAUSE"),
    ("drop", "kDROP"),
    ("use", "kUSE"),
    ("scores", "kSCORES"),
    ("chat", "kCHAT"),
    ("chat_team", "kCHAT_TEAM"),
    ("screenshot", "kSCREENSHOT"),
    ("enter", "kENTER"),
    ("quit", "kQUIT"),
    ("console", "kCONSOLE"),
    ("inventory", "kINVENTORY"),
    ("buy_menu", "kBUY"),
    ("skin_menu", "kSKIN"),
    ("team_menu", "kTEAM"),
    ("active_jobs", "kACTIVE_JOBS"),
    ("map", "kMAP"),
    ("contacts", "kCONTACTS"),
    ("ext_1", "kEXT_1"),
    ("vote_begin", "kVOTE_BEGIN"),
    ("show_admin_menu", "kSHOW_ADMIN_MENU"),
    ("vote", "kVOTE"),
    ("vote_yes", "kVOTEYES"),
    ("vote_no", "kVOTENO"),
    ("next_slot", "kNEXT_SLOT"),
    ("prev_slot", "kPREV_SLOT"),
    ("speech_menu_0", "kSPEECH_MENU_0"),
    ("speech_menu_1", "kSPEECH_MENU_1"),
    ("speech_menu_2", "kSPEECH_MENU_2"),
    ("speech_menu_3", "kSPEECH_MENU_3"),
    ("speech_menu_4", "kSPEECH_MENU_4"),
    ("speech_menu_5", "kSPEECH_MENU_5"),
    ("speech_menu_6", "kSPEECH_MENU_6"),
    ("speech_menu_7", "kSPEECH_MENU_7"),
    ("speech_menu_8", "kSPEECH_MENU_8"),
    ("speech_menu_9", "kSPEECH_MENU_9"),
    ("use_bandage", "kUSE_BANDAGE"),
    ("use_medkit", "kUSE_MEDKIT"),
    ("quick_use_1", "kQUICK_USE_1"),
    ("quick_use_2", "kQUICK_USE_2"),
    ("quick_use_3", "kQUICK_USE_3"),
    ("quick_use_4", "kQUICK_USE_4"),
    ("quick_save", "kQUICK_SAVE"),
    ("quick_load", "kQUICK_LOAD"),
    ("alife_command", "kALIFE_CMD"),
    ("custom1", "kCUSTOM1"),
    ("custom2", "kCUSTOM2"),
    ("custom3", "kCUSTOM3"),
    ("custom4", "kCUSTOM4"),
    ("custom5", "kCUSTOM5"),
    ("custom6", "kCUSTOM6"),
    ("custom7", "kCUSTOM7"),
    ("custom8", "kCUSTOM8"),
    ("custom9", "kCUSTOM9"),
    ("custom10", "kCUSTOM10"),
    ("custom11", "kCUSTOM11"),
    ("custom12", "kCUSTOM12"),
    ("custom13", "kCUSTOM13"),
    ("custom14", "kCUSTOM14"),
    ("custom15", "kCUSTOM15"),
    ("pda_tab1", "kPDA_TAB1"),
    ("pda_tab2", "kPDA_TAB2"),
    ("pda_tab3", "kPDA_TAB3"),
    ("pda_tab4", "kPDA_TAB4"),
    ("pda_tab5", "kPDA_TAB5"),
    ("pda_tab6", "kPDA_TAB6"),
    ("kick", "kKICK"),
    ("editor", "kEDITOR"),
    ("ui_move", "kUI_MOVE"),
    ("ui_move_left", "kUI_MOVE_LEFT"),
    ("ui_move_right", "kUI_MOVE_RIGHT"),
    ("ui_move_up", "kUI_MOVE_UP"),
    ("ui_move_down", "kUI_MOVE_DOWN"),
    ("ui_accept", "kUI_ACCEPT"),
    ("ui_back", "kUI_BACK"),
    ("ui_action_1", "kUI_ACTION_1"),
    ("ui_action_2", "kUI_ACTION_2"),
];

/// What the Controls tab calls the keys whose DIK name isn't what a player
/// would read.
#[rustfmt::skip]
const PRETTY: [(&str, &str); 39] = [
    ("RETURN", "Enter"), ("SPACE", "Space"), ("ESCAPE", "Esc"), ("BACK", "Backspace"),
    ("LSHIFT", "Left Shift"), ("RSHIFT", "Right Shift"), ("LCONTROL", "Left Ctrl"),
    ("RCONTROL", "Right Ctrl"), ("LMENU", "Left Alt"), ("RMENU", "Right Alt"), ("PRIOR", "Page Up"),
    ("NEXT", "Page Down"), ("CAPITAL", "Caps Lock"), ("GRAVE", "`"), ("MINUS", "-"),
    ("EQUALS", "="), ("LBRACKET", "["), ("RBRACKET", "]"), ("SEMICOLON", ";"), ("APOSTROPHE", "'"),
    ("COMMA", ","), ("PERIOD", "."), ("SLASH", "/"), ("BACKSLASH", "\\"), ("TAB", "Tab"),
    ("DELETE", "Delete"), ("INSERT", "Insert"), ("HOME", "Home"), ("END", "End"), ("UP", "Up"),
    ("DOWN", "Down"), ("LEFT", "Left"), ("RIGHT", "Right"), ("NUMPADENTER", "Numpad Enter"),
    ("DIVIDE", "Numpad /"), ("MULTIPLY", "Numpad *"), ("SUBTRACT", "Numpad -"), ("ADD", "Numpad +"),
    ("DECIMAL", "Numpad ."),
];

fn upper(s: &str) -> String {
    s.to_ascii_uppercase()
}

/// C's `isspace`.
fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}

fn words_of(line: &str) -> Vec<&str> {
    line.split(is_blank)
        .filter(|word| !word.is_empty())
        .collect()
}

/// Turns "kQUIT" or "quit" into the bind name "quit".
fn action_bind_name(action: &str) -> String {
    if let Some((bind, _)) = ACTIONS
        .iter()
        .find(|(bind, name)| action == *name || action == *bind)
    {
        return bind.to_string();
    }
    let bytes = action.as_bytes();
    let lower = if bytes.len() > 1 && bytes[0] == b'k' && bytes[1].is_ascii_uppercase() {
        &action[1..]
    } else {
        action
    };
    lower.to_ascii_lowercase()
}

/// Turns "quit" into "kQUIT".
fn action_enum_name(bind: &str) -> String {
    match ACTIONS.iter().find(|(b, _)| bind == *b) {
        Some((_, name)) => name.to_string(),
        None => format!("k{}", upper(bind)),
    }
}

/// Returns the DIK code of a key name ("kESCAPE", "DIK_ESCAPE" or "ESCAPE"), or
/// 0 if it is unknown.
pub fn key_code_from_name(name: &str) -> i32 {
    let upper = upper(name);
    let n = if let Some(rest) = upper.strip_prefix("DIK_") {
        rest
    } else if upper.len() > 1 && upper.starts_with('K') {
        &upper[1..]
    } else {
        &upper
    };
    KEYS.iter()
        .find(|(key, _)| n == *key)
        .map_or(0, |(_, code)| *code)
}

/// Returns the "DIK_..." name of a code, or "" if it is unknown.
pub fn key_name_from_code(dik: i32) -> String {
    KEYS.iter()
        .find(|(_, code)| *code == dik)
        .map_or_else(String::new, |(key, _)| format!("DIK_{key}"))
}

/// Returns every known key: name ("DIK_ESCAPE") and code.
pub fn all_keys() -> Vec<(String, i32)> {
    KEYS.iter()
        .map(|(key, code)| (format!("DIK_{key}"), *code))
        .collect()
}

/// Returns the name a key shows in the Controls tab ("W", "Space", "Mouse 1").
pub fn key_display_name(dik: i32) -> String {
    let full = key_name_from_code(dik);
    let name = full.strip_prefix("DIK_").unwrap_or(&full);
    if name.starts_with("MOUSE") && name.len() == 6 {
        return format!("Mouse {}", &name[5..]);
    }
    if let Some((_, to)) = PRETTY.iter().find(|(from, _)| name == *from) {
        return to.to_string();
    }
    if name.starts_with("NUMPAD") && name.len() == 7 {
        return format!("Numpad {}", &name[6..]);
    }
    name.to_string()
}

/// Key bindings: an action name ("kQUIT" or "quit") to its primary and
/// secondary keys (`bind`, `bind_sec`), from configs/default_controls.ltx and
/// the player's user.ltx.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyBindings {
    /// Bind name to [primary, secondary] (0 for none).
    bindings: BTreeMap<String, Vec<i32>>,
}

impl KeyBindings {
    pub fn load(&mut self, fs: &FileSystem) {
        self.bindings.clear();
        let Some(text) = fs.read("configs/default_controls.ltx") else {
            return;
        };
        for line in text.split('\n') {
            let line = line.split(';').next().unwrap_or("");
            // "bind <action> <key>".
            let words = words_of(line);
            if words.len() >= 3 && (words[0] == "bind" || words[0] == "bind_sec") {
                self.bind(
                    words[1],
                    key_code_from_name(words[2]),
                    if words[0] == "bind" { 0 } else { 1 },
                );
            }
        }
    }

    /// Binds a key to an action's slot (0 primary, 1 secondary), taking it from any
    /// other action.
    pub fn bind(&mut self, action: &str, dik: i32, slot: i32) {
        if dik == 0 || !(0..=1).contains(&slot) {
            return;
        }
        // A key serves one action. The conflict groups aren't ported, so all actions
        // conflict.
        for keys in self.bindings.values_mut() {
            for k in keys.iter_mut().filter(|k| **k == dik) {
                *k = 0;
            }
        }
        let keys = self.bindings.entry(action_bind_name(action)).or_default();
        keys.resize(2, 0);
        keys[slot as usize] = dik;
    }

    /// Takes the key out of an action's slot, or of both for a slot below 0.
    pub fn unbind(&mut self, action: &str, slot: i32) {
        let Some(keys) = self.bindings.get_mut(&action_bind_name(action)) else {
            return;
        };
        keys.resize(2, 0);
        if slot < 0 {
            keys[0] = 0;
            keys[1] = 0;
        } else if slot < 2 {
            keys[slot as usize] = 0;
        }
    }

    pub fn unbind_all(&mut self) {
        self.bindings.clear();
    }

    /// Runs a console line: "bind <action> <key>", "bind_sec ...", "unbind
    /// <action>" or "unbindall". Returns false if it's not one.
    pub fn execute(&mut self, command: &str) -> bool {
        let words = words_of(command);
        let Some(&first) = words.first() else {
            return false;
        };
        match first {
            "unbindall" => self.unbind_all(),
            "unbind" | "unbind_sec" => {
                if words.len() >= 2 {
                    self.unbind(words[1], if first == "unbind" { 0 } else { 1 });
                }
            }
            "bind" | "bind_sec" => {
                if words.len() >= 3 {
                    self.bind(
                        words[1],
                        key_code_from_name(words[2]),
                        if first == "bind" { 0 } else { 1 },
                    );
                }
            }
            _ => return false,
        }
        true
    }

    /// Returns the bindings as "bind" lines for user.ltx.
    pub fn save_text(&self) -> String {
        let mut out = String::new();
        for (name, keys) in &self.bindings {
            for (slot, &dik) in keys.iter().take(2).enumerate() {
                if dik != 0 {
                    let full = key_name_from_code(dik);
                    let key = full
                        .strip_prefix("DIK_")
                        .map_or_else(|| full.clone(), |rest| format!("k{rest}"));
                    out += &format!(
                        "{} {} {}\n",
                        if slot == 0 { "bind" } else { "bind_sec" },
                        name,
                        key
                    );
                }
            }
        }
        out
    }

    /// Returns the key in an action's slot, or 0.
    pub fn key(&self, action: &str, slot: i32) -> i32 {
        let keys = self.bindings.get(&action_bind_name(action));
        usize::try_from(slot)
            .ok()
            .and_then(|slot| keys.and_then(|keys| keys.get(slot)))
            .copied()
            .unwrap_or(0)
    }

    pub fn is_binded(&self, action: &str, dik: i32) -> bool {
        dik != 0
            && self
                .bindings
                .get(&action_bind_name(action))
                .is_some_and(|keys| keys.contains(&dik))
    }

    /// Returns the action a key is bound to by its bind name ("inventory"), or
    /// empty.
    pub fn bind_of_key(&self, dik: i32) -> String {
        if dik == 0 {
            return String::new();
        }
        self.bindings
            .iter()
            .find(|(_, keys)| keys.contains(&dik))
            .map_or_else(String::new, |(action, _)| action.clone())
    }

    /// Returns the action bound to a key ("kQUIT"), or "" if there is none.
    pub fn action_of_key(&self, dik: i32) -> String {
        if dik == 0 {
            return String::new();
        }
        self.bindings
            .iter()
            .find(|(_, keys)| keys.contains(&dik))
            .map_or_else(String::new, |(action, _)| action_enum_name(action))
    }

    /// Returns the first key bound to an action, or 0.
    pub fn key_of_action(&self, action: &str) -> i32 {
        self.bindings
            .get(&action_bind_name(action))
            .and_then(|keys| keys.iter().copied().find(|&k| k != 0))
            .unwrap_or(0)
    }

    /// Returns the action's number as `dik_to_bind` returns it (the index in
    /// X-Ray's action table), or -1.
    pub fn action_id(action: &str) -> i32 {
        let name = action_bind_name(action);
        ACTIONS
            .iter()
            .position(|(bind, _)| name == *bind)
            .map_or(-1, |i| i as i32)
    }

    pub fn action_name(id: i32) -> String {
        usize::try_from(id)
            .ok()
            .and_then(|id| ACTIONS.get(id))
            .map_or_else(String::new, |(_, name)| name.to_string())
    }

    /// Returns every action's bind name ("left", "forward", ...), in X-Ray's table
    /// order.
    pub fn action_bind_names() -> Vec<String> {
        ACTIONS.iter().map(|(bind, _)| bind.to_string()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    /// The key bindings' part of `TestUi`.
    #[test]
    fn key_bindings() {
        let fs = FileSystem {
            read: Rc::new(|path: &str| {
                (path == "configs/default_controls.ltx").then(|| "bind quit kESCAPE\nbind forward kW ; walk\n; bind back kS\nbind_sec forward kUP\n".to_string())
            }),
            list: Rc::new(|_, _| Vec::new()),
        };
        let mut keys = KeyBindings::default();
        keys.load(&fs);
        assert!(
            keys.is_binded("kQUIT", key_code_from_name("DIK_ESCAPE"))
                && keys.action_of_key(key_code_from_name("kW")) == "kFWD",
            "key bindings"
        );
        assert!(
            keys.key("forward", 1) == 0xC8
                && keys.key("back", 0) == 0
                && keys.key("forward", 2) == 0
                && keys.key("forward", -1) == 0
        );
        assert_eq!(
            keys.save_text(),
            "bind forward kW\nbind_sec forward kUP\nbind quit kESCAPE\n"
        );
        assert!(
            keys.execute("bind back kW")
                && keys.key("forward", 0) == 0
                && keys.bind_of_key(0x11) == "back",
            "a key serves one action"
        );
        assert!(
            keys.execute("unbind_sec forward")
                && keys.key_of_action("forward") == 0
                && !keys.execute("say hello")
                && !keys.execute("  ")
        );
        assert!(keys.execute("unbindall") && keys.save_text().is_empty());
        assert!(
            KeyBindings::action_id("kFWD") == 6
                && KeyBindings::action_id("nope") == -1
                && KeyBindings::action_name(6) == "kFWD"
                && KeyBindings::action_name(-1).is_empty()
        );
        assert!(
            key_display_name(0x100) == "Mouse 1"
                && key_display_name(0x39) == "Space"
                && key_display_name(0x47) == "Numpad 7"
                && key_display_name(0x11) == "W"
                && key_display_name(0x999).is_empty()
        );
        assert!(
            key_code_from_name("escape") == 1
                && key_code_from_name("k") == 0x25
                && key_code_from_name("kk") == 0x25
                && key_code_from_name("dik_") == 0
                && key_name_from_code(0x999).is_empty()
                && all_keys().len() == KEYS.len()
        );
    }
}
