//! The Controls tab's list of actions and their keys. The port of
//! `Converter/NoolithData/src/Ui/UiKeyBinding.cpp` (OpenXRay
//! xrGame/ui/UIKeyBinding and UIEditKeyBind).
//!
//! It has every action of ui_keybinding.xml in its group, with its primary and
//! secondary key. Clicking a key and pressing another rebinds it (a key is
//! taken from another action's slot where the two would clash). Apply writes
//! the bindings with "bind" and "bind_sec" console lines.
//!
//! The bindings the controls read and edit are the engine's, shared as an
//! `Rc<RefCell<KeyBindings>>` where the C++ keeps a pointer to them.

use crate::ui::controls::*;
use crate::ui::core::{has_ui, with_ui, Color, Vec2, WHITE};
use crate::ui::input::{key_display_name, key_name_from_code, KeyBindings};
use crate::ui::window::*;
use crate::ui::xml::XmlReader;
use crate::ui::xml_init;
use crate::window_type;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The engine's key bindings, shared with the controls that edit them.
pub type SharedBindings = Rc<RefCell<KeyBindings>>;

// ---- EditKeyBind ----

/// `CUIEditKeyBind`'s data.
pub struct EditKeyBindData {
    /// The bindings the control reads and edits (the engine's).
    pub bindings: RefCell<Option<SharedBindings>>,
    /// The bind name, such as "forward".
    action: RefCell<String>,
    primary: Cell<bool>,
    edit_mode: Cell<bool>,
    key: Cell<i32>,
    backup_key: Cell<i32>,
    normal_color: Cell<Color>,
}

impl EditKeyBindData {
    fn new(primary: bool) -> EditKeyBindData {
        EditKeyBindData {
            bindings: RefCell::new(None),
            action: RefCell::new(String::new()),
            primary: Cell::new(primary),
            edit_mode: Cell::new(false),
            key: Cell::new(0),
            backup_key: Cell::new(0),
            normal_color: Cell::new(WHITE),
        }
    }

    fn slot(&self) -> i32 {
        if self.primary.get() {
            0
        } else {
            1
        }
    }
}

fn edit_key_bind_set_edit_mode(this: &dyn Window, edit: bool) {
    data::<EditKeyBindData>(this).edit_mode.set(edit);
    if edit {
        this.texture_on();
    } else {
        this.texture_off();
    }
    if let Some(parent) = this.get_parent() {
        parent.set_keyboard_capture(Some(this), edit);
    }
}

fn edit_key_bind_set_value(this: &dyn Window) {
    let key = data::<EditKeyBindData>(this).key.get();
    this.set_text(&if key != 0 {
        key_display_name(key)
    } else {
        "---".to_string()
    });
}

fn edit_key_bind_take(this: &dyn Window, dik: i32) {
    let kb = data::<EditKeyBindData>(this);
    kb.key.set(dik);
    edit_key_bind_set_value(this);
    this.on_focus_lost();
    // Tell the other controls of the group, so that whichever shows this key for a
    // clashing action drops it.
    let group = this.option_group();
    if has_ui() && !group.is_empty() {
        options_send_message_to_group(
            &group,
            &format!("{}={}", kb.action.borrow(), key_name_from_code(dik)),
        );
    }
}

/// `CUIEditKeyBind`'s methods that are not virtual.
pub trait EditKeyBindExt: Window {
    fn kb(&self) -> &EditKeyBindData {
        data::<EditKeyBindData>(self.as_window())
    }

    fn init_key_bind(&self, pos: Vec2, size: Vec2) {
        let this = self.as_window();
        this.set_wnd_pos(pos);
        this.set_wnd_size(size);
        // The line's texture: Call of Pripyat's, then Shadow of Chernobyl's, then Clear
        // Sky's.
        if has_ui() {
            for name in [
                "ui_listline2",
                "ui_options_string",
                "ui_options_string_back",
            ] {
                if with_ui(|ui| ui.textures.find(name).is_some()).unwrap_or(false) {
                    this.init_texture(name);
                    break;
                }
            }
            if let Some(font) = with_ui(|ui| ui.fonts.get("letterica16").cloned()).flatten() {
                this.set_font(Some(font));
            }
        }
        this.set_stretch_texture(true);
        this.set_v_text_alignment(VTextAlign::Center);
        self.kb().normal_color.set(this.get_text_color());
        edit_key_bind_set_edit_mode(this, false);
    }

    /// `CUIEditKeyBind::AssignProps`: the action the control shows a key of, in an
    /// options group.
    fn assign_key_props(&self, action: &str, group: &str) {
        *self.kb().action.borrow_mut() = action.to_string();
        self.assign_option_props(action, group);
    }

    fn key_action(&self) -> String {
        self.kb().action.borrow().clone()
    }

    fn key_code(&self) -> i32 {
        self.kb().key.get()
    }

    fn is_edit_mode(&self) -> bool {
        self.kb().edit_mode.get()
    }
}

impl<T: Window + ?Sized> EditKeyBindExt for T {}

pub fn edit_key_bind_on_mouse_down(this: &dyn Window, mouse_button: i32) -> bool {
    if data::<EditKeyBindData>(this).edit_mode.get() {
        // MOUSE1..3.
        edit_key_bind_take(this, 0x100i32.wrapping_add(mouse_button));
        return true;
    }
    if mouse_button == MOUSE_1 {
        edit_key_bind_set_edit_mode(this, this.cursor_over_window());
    }
    false
}

pub fn edit_key_bind_on_keyboard_action(this: &dyn Window, dik: i32, keyboard_action: i32) -> bool {
    if (0x100..=0x102).contains(&dik) {
        return false;
    }
    if window_on_keyboard_action(this, dik, keyboard_action) {
        return true;
    }
    if data::<EditKeyBindData>(this).edit_mode.get() && keyboard_action == msg::WINDOW_KEY_PRESSED {
        edit_key_bind_take(this, dik);
        return true;
    }
    false
}

pub fn edit_key_bind_on_focus_lost(this: &dyn Window) {
    window_on_focus_lost(this);
    edit_key_bind_set_edit_mode(this, false);
    this.set_text_color(data::<EditKeyBindData>(this).normal_color.get());
}

pub fn edit_key_bind_update(this: &dyn Window) {
    window_update(this);
    let kb = data::<EditKeyBindData>(this);
    if kb.edit_mode.get() {
        if let Some(time) = with_ui(|ui| ui.time_ms) {
            // Blinking text while a key is awaited (X-Ray's `ui_map_area_anim` on the
            // text's alpha).
            let phase = (time / 250) % 2;
            this.set_text_color(
                (kb.normal_color.get() & 0x00FF_FFFF)
                    | if phase != 0 { 0xFF00_0000 } else { 0x6000_0000 },
            );
        }
    }
}

pub fn edit_key_bind_set_current_opt_value(this: &dyn Window) {
    let kb = data::<EditKeyBindData>(this);
    let key = kb.bindings.borrow().as_ref().map_or(0, |bindings| {
        bindings.borrow().key(&kb.action.borrow(), kb.slot())
    });
    kb.key.set(key);
    edit_key_bind_set_value(this);
}

pub fn edit_key_bind_save_back_up_opt_value(this: &dyn Window) {
    let kb = data::<EditKeyBindData>(this);
    kb.backup_key.set(kb.key.get());
}

/// Runs "bind <action> <key>" or "bind_sec ...", as
/// `CUIEditKeyBind::BindAction2Key` runs them.
pub fn edit_key_bind_save_opt_value(this: &dyn Window) {
    let kb = data::<EditKeyBindData>(this);
    let Some(bindings) = kb.bindings.borrow().clone() else {
        return;
    };
    let action = kb.action.borrow().clone();
    if kb.key.get() != 0 {
        bindings.borrow_mut().bind(&action, kb.key.get(), kb.slot());
    } else {
        bindings.borrow_mut().unbind(&action, kb.slot());
    }
}

pub fn edit_key_bind_undo_opt_value(this: &dyn Window) {
    let kb = data::<EditKeyBindData>(this);
    kb.key.set(kb.backup_key.get());
    edit_key_bind_set_value(this);
}

pub fn edit_key_bind_is_changed_opt_value(this: &dyn Window) -> bool {
    let kb = data::<EditKeyBindData>(this);
    kb.key.get() != kb.backup_key.get()
}

/// "<action>=<key>": another control took this key.
pub fn edit_key_bind_on_options_message(this: &dyn Window, message: &str) {
    let kb = data::<EditKeyBindData>(this);
    let Some((other, key)) = message.split_once('=') else {
        return;
    };
    if kb.key.get() == 0 || other == *kb.action.borrow() || key_name_from_code(kb.key.get()) != key
    {
        return;
    }
    // X-Ray keeps a key shared between actions of different groups (such as a
    // weapon slot and a menu action). Noolith's actions are all one group, so the
    // key moves.
    kb.key.set(0);
    edit_key_bind_set_value(this);
}

window_type! {
    /// `CUIEditKeyBind`: one key of one action, showing its name. Click it, then
    /// press a key to change it.
    pub struct EditKeyBind { st: StaticData, kb: EditKeyBindData }
    draw => static_draw,
    on_mouse_down => edit_key_bind_on_mouse_down,
    on_keyboard_action => edit_key_bind_on_keyboard_action,
    on_focus_lost => edit_key_bind_on_focus_lost,
    update => edit_key_bind_update,
    set_current_opt_value => edit_key_bind_set_current_opt_value,
    save_back_up_opt_value => edit_key_bind_save_back_up_opt_value,
    save_opt_value => edit_key_bind_save_opt_value,
    undo_opt_value => edit_key_bind_undo_opt_value,
    is_changed_opt_value => edit_key_bind_is_changed_opt_value,
    on_options_message => edit_key_bind_on_options_message,
}

impl EditKeyBind {
    pub fn new(primary: bool) -> Rc<EditKeyBind> {
        let edit = make(EditKeyBind {
            base: WindowBase::new("CUIEditKeyBind"),
            st: StaticData::default(),
            kb: EditKeyBindData::new(primary),
        });
        edit.set_text_complex_mode(false);
        edit
    }
}

// ---- KeyBinding ----

/// `CUIKeyBinding`'s data.
#[derive(Default)]
pub struct KeyBindingData {
    scroll: RefCell<Option<Wnd>>,
    frame: RefCell<Option<Wnd>>,
    headers: RefCell<Vec<Wnd>>,
    edits: RefCell<Vec<Wnd>>,
}

fn key_binding_fill_up_list(
    this: &dyn Window,
    xml_ui: &XmlReader,
    path_ui: &str,
    bindings: Option<&SharedBindings>,
) {
    let kbd = data::<KeyBindingData>(this);
    let mut xml = XmlReader::new();
    let Some(loaded) = with_ui(|ui| ui.load_xml(&mut xml, "ui_keybinding.xml", "ui")) else {
        return;
    };
    if !loaded {
        with_ui(|ui| ui.warn("ui_keybinding.xml not found"));
        return;
    }
    let Some(root) = xml.root() else { return };
    let Some(scroll) = kbd.scroll.borrow().clone() else {
        return;
    };
    let headers = kbd.headers.borrow().clone();
    for g in 0..root.child_count("group") {
        let Some(group) = root.child("group", g) else {
            continue;
        };
        let group_name = xml.read_attrib_of(Some(group), "name", "");
        let title: Wnd = Static::new(&group_name);
        xml_init::init_static(
            xml_ui,
            &format!("{path_ui}:scroll_view:item_group"),
            0,
            &*title,
            true,
            false,
        );
        title.set_text_st(&group_name);
        scroll.add_window(&title, true);

        for c in 0..group.child_count("command") {
            let command = group.child("command", c);
            let id = xml.read_attrib_of(command, "id", "");
            let exe = xml.read_attrib_of(command, "exe", "");
            let item: Wnd = Static::new(&id);
            xml_init::init_static(
                xml_ui,
                &format!("{path_ui}:scroll_view:item_key"),
                0,
                &*item,
                true,
                false,
            );
            item.set_text_st(&id);
            scroll.add_window(&item, true);

            for slot in 0..2 {
                let header = &headers[slot + 1];
                let edit: Wnd = EditKeyBind::new(slot == 0);
                edit.set_auto_delete(true);
                *edit.kb().bindings.borrow_mut() = bindings.cloned();
                edit.init_key_bind(
                    Vec2::new(header.get_wnd_pos().x, 0.0),
                    Vec2::new(header.get_width() - 3.0, item.get_wnd_size().y),
                );
                edit.assign_key_props(&exe, "key_binding");
                item.attach_child(&edit);
                kbd.edits.borrow_mut().push(edit);
            }
        }
    }
}

/// `CUIKeyBinding`'s methods that are not virtual.
pub trait KeyBindingExt: Window {
    /// Builds it from the dialog's XML (ui_mm_opt.xml's `key_binding` node) and
    /// ui_keybinding.xml.
    fn init_key_binding_from_xml(
        &self,
        xml: &XmlReader,
        path: &str,
        bindings: Option<&SharedBindings>,
    ) {
        let this = self.as_window();
        let kbd = data::<KeyBindingData>(this);
        xml_init::init_window(xml, path, 0, this, true);
        let scroll: Wnd = ScrollView::new("CUIScrollView");
        scroll.set_auto_delete(true);
        this.attach_child(&scroll);
        *kbd.scroll.borrow_mut() = Some(scroll.clone());
        xml_init::init_scroll_view(xml, &format!("{path}:scroll_view"), 0, &*scroll);
        if let Some(frame) = kbd.frame.borrow().clone() {
            xml_init::init_frame_window(xml, &format!("{path}:frame"), 0, &*frame);
        }
        let headers = kbd.headers.borrow().clone();
        for (i, header) in headers.iter().enumerate() {
            xml_init::init_frame_line(xml, &format!("{path}:header_{}", i + 1), 0, &**header);
        }
        key_binding_fill_up_list(this, xml, path, bindings);
    }

    /// Sets every control's text from the bindings again (after a reset to
    /// defaults).
    fn on_key_map_changed(&self) {
        for edit in self.key_edits() {
            edit.set_current_opt_value();
        }
    }

    /// Returns the controls, two an action.
    fn key_edits(&self) -> Vec<Wnd> {
        data::<KeyBindingData>(self.as_window())
            .edits
            .borrow()
            .clone()
    }
}

impl<T: Window + ?Sized> KeyBindingExt for T {}

window_type! {
    /// `CUIKeyBinding`: the headers, the frame, and the scrolling list of groups
    /// and actions.
    pub struct KeyBinding { kbd: KeyBindingData }
}

impl KeyBinding {
    pub fn new() -> Rc<KeyBinding> {
        let list = make(KeyBinding {
            base: WindowBase::new("CUIKeyBinding"),
            kbd: KeyBindingData::default(),
        });
        for name in [
            "Game actions header",
            "Primary bindings header",
            "Secondary bindings header",
        ] {
            let header: Wnd = FrameLine::new(name);
            header.set_auto_delete(true);
            list.attach_child(&header);
            list.kbd.headers.borrow_mut().push(header);
        }
        let frame: Wnd = FrameWindow::new("Frame");
        frame.set_auto_delete(true);
        list.attach_child(&frame);
        *list.kbd.frame.borrow_mut() = Some(frame);
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::core::{load_ui, Context, FileSystem, Rect};

    #[test]
    fn keys_are_rebound_in_the_list() {
        let fs = FileSystem {
            read: Rc::new(|path: &str| {
                match path {
                "configs/default_controls.ltx" => Some("bind forward kW\nbind back kS\nbind_sec back kDOWN\n".to_string()),
                "configs/ui/ui_keybinding.xml" => Some("<keybinding><group name=\"movement\"><command id=\"kb_forward\" exe=\"forward\"/><command id=\"kb_back\" exe=\"back\"/></group></keybinding>".to_string()),
                "configs/ui/ui_mm_opt.xml" => Some(
                    "<w><key_binding x=\"10\" y=\"20\" width=\"400\" height=\"200\"><header_1 x=\"0\" y=\"0\" width=\"200\" height=\"15\"/><header_2 x=\"200\" y=\"0\" width=\"103\" height=\"15\"/>\
                     <header_3 x=\"300\" y=\"0\" width=\"103\" height=\"15\"/><frame x=\"0\" y=\"15\" width=\"400\" height=\"185\"/>\
                     <scroll_view x=\"0\" y=\"15\" width=\"400\" height=\"185\"><item_group x=\"0\" y=\"0\" width=\"380\" height=\"20\"/><item_key x=\"0\" y=\"0\" width=\"380\" height=\"20\"/></scroll_view></key_binding></w>"
                        .to_string(),
                ),
                _ => None,
            }
            }),
            list: Rc::new(|_, _| Vec::new()),
        };
        let ctx = Context::new_shared();
        load_ui(&ctx, &fs, 1024.0, 768.0);
        let bindings: SharedBindings = Rc::new(RefCell::new(KeyBindings::default()));
        bindings.borrow_mut().load(&fs);
        let mut xml = XmlReader::new();
        assert!(ctx.borrow().load_xml(&mut xml, "ui_mm_opt.xml", "ui"));
        let root: Wnd = PlainWindow::new("root");
        root.set_wnd_rect(Rect::new(0.0, 0.0, 1024.0, 768.0));
        let list: Wnd = KeyBinding::new();
        list.init_key_binding_from_xml(&xml, "key_binding", Some(&bindings));
        root.attach_child(&list);
        options_set_current_values("key_binding");
        options_save_backup_values("key_binding");
        let edits = list.key_edits();
        assert!(
            edits.len() == 4
                && edits[0].key_action() == "forward"
                && edits[0].get_text() == "W"
                && edits[1].get_text() == "---"
                && edits[3].get_text() == "Down",
            "every action has its two keys, from the bindings"
        );
        assert_eq!(
            edits[0].get_wnd_size(),
            Vec2::new(100.0, 20.0),
            "a key is as wide as its header, less three, and as high as its line"
        );
        root.update();

        // Click "forward"'s first key, then press S, which "back" has.
        let r = edits[0].get_absolute_rect();
        let (x, y) = ((r.x1 + r.x2) / 2.0, (r.y1 + r.y2) / 2.0);
        ctx.borrow_mut().cursor = Vec2::new(x, y);
        root.on_mouse_action(x, y, msg::WINDOW_MOUSE_MOVE);
        root.update();
        root.on_mouse_action(x, y, msg::WINDOW_LBUTTON_DOWN);
        assert!(
            edits[0].is_edit_mode(),
            "a click on a key waits for the new one"
        );
        assert!(
            root.on_keyboard_action(0x1F, msg::WINDOW_KEY_PRESSED)
                && !edits[0].is_edit_mode()
                && edits[0].get_text() == "S"
                && edits[2].get_text() == "---",
            "the key pressed is taken, and from the action that had it"
        );
        assert!(
            options_is_group_changed("key_binding") && bindings.borrow().key("forward", 0) == 0x11,
            "nothing is bound until it is saved"
        );
        options_save_values("key_binding");
        assert_eq!(
            bindings.borrow().save_text(),
            "bind_sec back kDOWN\nbind forward kS\n"
        );
        options_undo_group("key_binding");
        assert!(
            edits[0].get_text() == "W" && edits[2].get_text() == "S",
            "undoing shows the kept keys again"
        );
    }
}
