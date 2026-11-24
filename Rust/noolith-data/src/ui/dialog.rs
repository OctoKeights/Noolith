//! Dialogs. The port of `Converter/NoolithData/src/Ui/UiDialog.cpp` (OpenXRay
//! xrGame/ui/UIDialogWnd and xrGame/UIDialogHolder): windows shown on the
//! holder's stack, with the top one taking the input; the message box
//! (xrUICore/MessageBox, xrGame/ui/UIMessageBoxEx); and the script dialog base
//! (xrGame/ui/UIScriptWnd: `CUIScriptWnd`) with its named callbacks.
//!
//! A holder is an `Rc<DialogHolder>`, and keeps the dialogs that are open on
//! it, and a dialog knows its holder weakly. The C++ dialog takes itself off
//! its holder when it is deleted, and here that is its `on_destroy` (see
//! [`crate::ui::window::window_destroy`]). The holder's lists are never
//! borrowed across a call into a dialog, so a dialog may start or stop dialogs
//! from inside its own functions.

use crate::ui::controls::*;
use crate::ui::core::{BASE_HEIGHT, BASE_WIDTH, Vec2, with_ui};
use crate::ui::window::*;
use crate::ui::xml::XmlReader;
use crate::ui::xml_init;
use crate::window_type;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

const DIK_RETURN: i32 = 0x1C;
const DIK_NUMPADENTER: i32 = 0x9C;
const DIK_ESCAPE: i32 = 0x01;

thread_local! {
    static CURRENT_HOLDER: RefCell<Weak<DialogHolder>> = const { RefCell::new(Weak::new()) };
}

/// Returns the current dialog holder (the main menu's, or the in-game one).
pub fn current_dialog_holder() -> Option<Rc<DialogHolder>> {
    CURRENT_HOLDER.with(|current| current.borrow().upgrade())
}

pub fn set_current_dialog_holder(holder: Option<&Rc<DialogHolder>>) {
    CURRENT_HOLDER
        .with(|current| *current.borrow_mut() = holder.map_or_else(Weak::new, Rc::downgrade));
}

// ---- DialogWnd ----

/// `CUIDialogWnd`'s data.
#[derive(Default)]
pub struct DialogWndData {
    pub work_in_pause: Cell<bool>,
    holder: RefCell<Weak<DialogHolder>>,
}

/// `CUIDialogWnd`'s methods that are not virtual, for the windows that are
/// dialogs.
pub trait DialogExt: Window {
    fn dlg(&self) -> &DialogWndData {
        data::<DialogWndData>(self.as_window())
    }

    /// Shows the dialog through its holder, or the current one, or by itself when
    /// there is none.
    fn show_dialog(&self, hide_indicators: bool) {
        if self.is_shown() {
            return;
        }
        match self.get_holder().or_else(current_dialog_holder) {
            Some(holder) => holder.start_dialog(&self.rc(), hide_indicators),
            None => self.show(true),
        }
    }

    fn hide_dialog(&self) {
        if !self.is_shown() {
            return;
        }
        match self.get_holder() {
            Some(holder) => holder.stop_dialog(self.as_window()),
            None => self.show(false),
        }
    }

    fn set_holder(&self, holder: Option<&Rc<DialogHolder>>) {
        *self.dlg().holder.borrow_mut() = holder.map_or_else(Weak::new, Rc::downgrade);
    }

    fn get_holder(&self) -> Option<Rc<DialogHolder>> {
        self.dlg().holder.borrow().upgrade()
    }
}

impl<T: Window + ?Sized> DialogExt for T {}

/// Does what `CUIDialogWnd`'s constructor does: a dialog starts hidden.
pub fn dialog_construct(this: &dyn Window) {
    this.base().show_me.set(false);
}

/// Does what `CUIDialogWnd`'s destructor does: the dialog leaves its holder.
pub fn dialog_on_destroy(this: &dyn Window) {
    // In the C++ destructor, the dialog is a `CUIDialogWnd` and no more, so what a
    // type derived from it does when it is shown or enabled is not done.
    if let Some(holder) = this.get_holder() {
        holder.stop(this, true);
    }
}

pub fn dialog_show(this: &dyn Window, show: bool) {
    window_show(this, show);
    if show {
        this.reset_all();
    }
}

pub fn dialog_on_keyboard_action(this: &dyn Window, dik: i32, keyboard_action: i32) -> bool {
    if !this.is_enabled() {
        return false;
    }
    window_on_keyboard_action(this, dik, keyboard_action)
}

pub fn dialog_work_in_pause(this: &dyn Window) -> bool {
    try_data::<DialogWndData>(this).is_some_and(|dlg| dlg.work_in_pause.get())
}

window_type! {
    /// `CUIDialogWnd`: a window that is shown through a holder (`ShowDialog`,
    /// `HideDialog`).
    pub struct DialogWnd { dlg: DialogWndData }
    show => dialog_show,
    on_keyboard_action => dialog_on_keyboard_action,
    on_destroy => dialog_on_destroy,
}

impl DialogWnd {
    pub fn new(window_name: &str) -> Rc<DialogWnd> {
        let dialog = make(DialogWnd {
            base: WindowBase::new(window_name),
            dlg: DialogWndData::default(),
        });
        dialog_construct(&*dialog);
        dialog
    }
}

// ---- DialogHolder ----

/// `CDialogHolder`: the open dialogs. Input goes to the top one, and all shown
/// ones are drawn.
#[derive(Default)]
pub struct DialogHolder {
    /// `CDialogHolder::IgnorePause`, for the holders that do.
    pub ignore_pause: Cell<bool>,
    receivers: RefCell<Vec<Wnd>>,
    /// A dialog, and whether it is to be drawn.
    to_render: RefCell<Vec<(Wnd, bool)>>,
    hide_indicators: RefCell<Vec<Wnd>>,
}

impl DialogHolder {
    /// Makes a holder, which is the current one if there is none yet.
    pub fn new() -> Rc<DialogHolder> {
        let holder = Rc::new(DialogHolder::default());
        if current_dialog_holder().is_none() {
            set_current_dialog_holder(Some(&holder));
        }
        holder
    }

    pub fn start_dialog(self: &Rc<Self>, dialog: &Wnd, hide_indicators: bool) {
        if dialog.is_shown() {
            return;
        }
        if dialog.need_center_cursor() {
            with_ui(|ui| ui.cursor = Vec2::new(BASE_WIDTH / 2.0, BASE_HEIGHT / 2.0));
        }
        // `AddDialogToRender` + `SetMainInputReceiver`.
        {
            let mut to_render = self.to_render.borrow_mut();
            let mut found = false;
            for item in to_render.iter_mut().filter(|item| item.0.is(&**dialog)) {
                item.1 = true;
                found = true;
            }
            if !found {
                to_render.push((dialog.clone(), true));
            }
        }
        if hide_indicators {
            let mut hides = self.hide_indicators.borrow_mut();
            if !hides.iter().any(|w| w.is(&**dialog)) {
                hides.push(dialog.clone());
            }
        }
        dialog.show(true);
        self.receivers.borrow_mut().push(dialog.clone());
        dialog.set_holder(Some(self));
        if dialog.need_cursor() {
            with_ui(|ui| ui.cursor_visible = true);
        }
    }

    pub fn stop_dialog(&self, dialog: &dyn Window) {
        self.stop(dialog, false);
    }

    /// Returns whether any open dialog requested hiding the HUD indicators.
    pub fn hides_indicators(&self) -> bool {
        let hides = self.hide_indicators.borrow();
        self.receivers
            .borrow()
            .iter()
            .any(|r| hides.iter().any(|h| h.is(&**r)))
    }

    /// `StopDialog`. `destroyed` is for a dialog in its destructor, whose methods
    /// are `CUIDialogWnd`'s.
    fn stop(&self, dialog: &dyn Window, destroyed: bool) {
        {
            let mut receivers = self.receivers.borrow_mut();
            if let Some(at) = receivers.iter().position(|d| d.is(dialog)) {
                receivers.remove(at);
            }
        }
        self.hide_indicators.borrow_mut().retain(|w| !w.is(dialog));
        self.to_render
            .borrow_mut()
            .retain(|item| !item.0.is(dialog));
        if destroyed {
            dialog_show(dialog, false);
            window_enable(dialog, false);
        } else {
            dialog.show(false);
            dialog.enable(false);
        }
        dialog.set_holder(None);
        let need_cursor = self.need_cursor();
        with_ui(|ui| ui.cursor_visible = need_cursor);
    }

    pub fn top_input_receiver(&self) -> Option<Wnd> {
        self.receivers.borrow().last().cloned()
    }

    pub fn is_dialog_open(&self, dialog: &dyn Window) -> bool {
        self.receivers.borrow().iter().any(|d| d.is(dialog))
    }

    pub fn open_count(&self) -> usize {
        self.receivers.borrow().len()
    }

    /// Returns the open dialogs, the first opened first.
    pub fn open_dialogs(&self) -> Vec<Wnd> {
        self.receivers.borrow().clone()
    }

    /// Returns whether the cursor should show: the top dialog wants one.
    pub fn need_cursor(&self) -> bool {
        self.top_input_receiver()
            .is_some_and(|top| top.need_cursor())
    }

    fn shown_dialogs(&self) -> Vec<Wnd> {
        self.to_render
            .borrow()
            .iter()
            .filter(|item| item.1)
            .map(|item| item.0.clone())
            .collect()
    }

    /// Updates the dialogs each frame. Every shown dialog is updated (the top one
    /// twice, as `CDialogHolder::OnFrame` does).
    pub fn on_frame(&self) {
        if let Some(top) = self.top_input_receiver() {
            top.update();
        }
        for dialog in self.shown_dialogs() {
            if dialog.is_shown() {
                dialog.update();
            }
        }
    }

    /// Draws the dialogs in order.
    pub fn do_render_dialogs(&self) {
        for dialog in self.shown_dialogs() {
            if dialog.is_shown() {
                dialog.draw();
            }
        }
    }

    /// Returns the top dialog, if it takes input now.
    fn top_enabled(&self) -> Option<Wnd> {
        self.top_input_receiver().filter(|top| top.is_enabled())
    }

    // Input from the host, in UI units and DIK codes. Each returns true if a dialog
    // took it.
    pub fn on_mouse_move(&self, x: f32, y: f32) -> bool {
        with_ui(|ui| ui.cursor = Vec2::new(x, y));
        let Some(top) = self.top_enabled() else {
            return false;
        };
        top.on_mouse_action(x, y, msg::WINDOW_MOUSE_MOVE) || top.stop_any_move()
    }

    pub fn on_mouse_button(&self, mouse_button: i32, down: bool) -> bool {
        if (0..3).contains(&mouse_button) {
            with_ui(|ui| ui.mouse_down[mouse_button as usize] = down);
        }
        let Some(top) = self.top_enabled() else {
            return false;
        };
        let cp = with_ui(|ui| ui.cursor).unwrap_or_default();
        let action = match (down, mouse_button) {
            (true, MOUSE_1) => msg::WINDOW_LBUTTON_DOWN,
            (true, MOUSE_2) => msg::WINDOW_RBUTTON_DOWN,
            (true, _) => msg::WINDOW_CBUTTON_DOWN,
            (false, MOUSE_1) => msg::WINDOW_LBUTTON_UP,
            (false, MOUSE_2) => msg::WINDOW_RBUTTON_UP,
            (false, _) => msg::WINDOW_CBUTTON_UP,
        };
        if top.on_mouse_action(cp.x, cp.y, action) {
            return true;
        }
        // A mouse button is a key too (MOUSE1 = 0x100).
        let dik = 0x100i32.wrapping_add(mouse_button);
        if top.on_keyboard_action(
            dik,
            if down {
                msg::WINDOW_KEY_PRESSED
            } else {
                msg::WINDOW_KEY_RELEASED
            },
        ) {
            return true;
        }
        top.stop_any_move()
    }

    pub fn on_mouse_wheel(&self, delta_y: f32) -> bool {
        let Some(top) = self.top_enabled() else {
            return false;
        };
        let cp = with_ui(|ui| ui.cursor).unwrap_or_default();
        top.on_mouse_action(
            cp.x,
            cp.y,
            if delta_y > 0.0 {
                msg::WINDOW_MOUSE_WHEEL_UP
            } else {
                msg::WINDOW_MOUSE_WHEEL_DOWN
            },
        ) || top.stop_any_move()
    }

    pub fn on_key(&self, dik: i32, down: bool) -> bool {
        let Some(top) = self.top_enabled() else {
            return false;
        };
        top.on_keyboard_action(
            dik,
            if down {
                msg::WINDOW_KEY_PRESSED
            } else {
                msg::WINDOW_KEY_RELEASED
            },
        ) || top.stop_any_move()
    }

    pub fn on_key_hold(&self, dik: i32) -> bool {
        let Some(top) = self.top_enabled() else {
            return false;
        };
        top.on_keyboard_action(dik, msg::WINDOW_KEY_HOLD) || top.stop_any_move()
    }

    pub fn on_text_input(&self, utf8: &str) -> bool {
        let Some(top) = self.top_enabled() else {
            return false;
        };
        top.on_text_input(utf8)
    }
}

// ---- MessageBox ----

/// `CUIMessageBox`'s styles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MessageBoxStyle {
    #[default]
    Ok,
    Info,
    YesNo,
    YesNoCancel,
    DirectIp,
    Password,
    RaLogin,
    QuitWindows,
    QuitGame,
    YesNoCopy,
}

impl MessageBoxStyle {
    /// The style a template's `type` names.
    fn from_name(name: &str) -> Option<MessageBoxStyle> {
        Some(match name {
            "ok" => MessageBoxStyle::Ok,
            "info" => MessageBoxStyle::Info,
            "yes_no" => MessageBoxStyle::YesNo,
            "yes_no_cancel" => MessageBoxStyle::YesNoCancel,
            "yes_no_copy" => MessageBoxStyle::YesNoCopy,
            "direct_ip" => MessageBoxStyle::DirectIp,
            "ra_login" => MessageBoxStyle::RaLogin,
            "password" => MessageBoxStyle::Password,
            "quit_windows" => MessageBoxStyle::QuitWindows,
            "quit_game" => MessageBoxStyle::QuitGame,
            _ => return None,
        })
    }
}

type Part = RefCell<Option<Wnd>>;

fn part(p: &Part) -> Option<Wnd> {
    p.borrow().clone()
}

fn is_part(p: &Part, w: Option<&dyn Window>) -> bool {
    match (p.borrow().as_ref(), w) {
        (Some(p), Some(w)) => p.is(w),
        _ => false,
    }
}

/// `CUIMessageBox`'s data.
#[derive(Default)]
pub struct MessageBoxData {
    style: Cell<MessageBoxStyle>,
    picture: Part,
    message_text: Part,
    button_yes_ok: Part,
    button_no: Part,
    button_cancel: Part,
    button_copy: Part,
    edit_host: Part,
    edit_password: Part,
    edit_user_password: Part,
    edit_login: Part,
}

/// A button of a message box's template, if the template has it.
fn message_box_button(
    this: &dyn Window,
    xml: &XmlReader,
    template_name: &str,
    node: &str,
) -> Option<Wnd> {
    let path = format!("{template_name}:{node}");
    if !xml.node_exist(&path, 0) {
        return None;
    }
    let b: Wnd = Button3t::new(node);
    b.set_auto_delete(true);
    this.attach_child(&b);
    xml_init::init_3t_button(xml, &path, 0, &*b);
    b.set_window_name(node);
    Some(b)
}

/// An edit box of a message box's template, with its caption, if the template
/// has it.
fn message_box_edit(
    this: &dyn Window,
    xml: &XmlReader,
    template_name: &str,
    node: &str,
    caption: &str,
) -> Option<Wnd> {
    let caption_path = format!("{template_name}:{caption}");
    if xml.node_exist(&caption_path, 0) {
        let cap: Wnd = Static::new(caption);
        cap.set_auto_delete(true);
        this.attach_child(&cap);
        xml_init::init_static(xml, &caption_path, 0, &*cap, true, false);
    }
    let path = format!("{template_name}:{node}");
    if !xml.node_exist(&path, 0) {
        return None;
    }
    let e: Wnd = EditBox::new(node);
    e.set_auto_delete(true);
    this.attach_child(&e);
    xml_init::init_edit_box(xml, &path, 0, &*e);
    Some(e)
}

/// The buttons and edit boxes of the message box's style.
fn make_message_box_controls(
    this: &dyn Window,
    mb: &MessageBoxData,
    xml: &XmlReader,
    template_name: &str,
) {
    let make_button = |node: &str| message_box_button(this, xml, template_name, node);
    let make_edit =
        |node: &str, caption: &str| message_box_edit(this, xml, template_name, node, caption);
    match mb.style.get() {
        MessageBoxStyle::Ok | MessageBoxStyle::Info => {
            *mb.button_yes_ok.borrow_mut() = make_button("button_ok")
        }
        MessageBoxStyle::YesNo | MessageBoxStyle::QuitWindows | MessageBoxStyle::QuitGame => {
            *mb.button_yes_ok.borrow_mut() = make_button("button_yes");
            *mb.button_no.borrow_mut() = make_button("button_no");
        }
        MessageBoxStyle::YesNoCancel => {
            *mb.button_yes_ok.borrow_mut() = make_button("button_yes");
            *mb.button_no.borrow_mut() = make_button("button_no");
            *mb.button_cancel.borrow_mut() = make_button("button_cancel");
        }
        MessageBoxStyle::YesNoCopy => {
            *mb.button_yes_ok.borrow_mut() = make_button("button_yes");
            *mb.button_no.borrow_mut() = make_button("button_no");
            *mb.button_copy.borrow_mut() = make_button("button_copy");
        }
        MessageBoxStyle::DirectIp => {
            *mb.button_yes_ok.borrow_mut() = make_button("button_yes");
            *mb.button_no.borrow_mut() = make_button("button_no");
            *mb.edit_host.borrow_mut() = make_edit("edit_host", "cap_host");
            *mb.edit_password.borrow_mut() = make_edit("edit_password", "cap_password");
        }
        MessageBoxStyle::RaLogin => {
            *mb.button_yes_ok.borrow_mut() = make_button("button_yes");
            *mb.button_no.borrow_mut() = make_button("button_no");
            *mb.edit_user_password.borrow_mut() =
                make_edit("edit_user_password", "cap_user_password");
            *mb.edit_login.borrow_mut() = make_edit("edit_login", "cap_login");
        }
        MessageBoxStyle::Password => {
            *mb.button_yes_ok.borrow_mut() = make_button("button_yes");
            *mb.button_no.borrow_mut() = make_button("button_no");
            *mb.edit_password.borrow_mut() = make_edit("edit_password", "cap_password");
        }
    }
}

/// The keys: Enter for yes or ok, and Escape for no or cancel (or ok alone).
fn set_message_box_keys(mb: &MessageBoxData) {
    let (yes_ok, no, cancel) = (
        part(&mb.button_yes_ok),
        part(&mb.button_no),
        part(&mb.button_cancel),
    );
    if let Some(yes_ok) = &yes_ok {
        yes_ok.add_accelerator(DIK_RETURN);
        yes_ok.add_accelerator(DIK_NUMPADENTER);
        if no.is_none() && cancel.is_none() {
            yes_ok.add_accelerator(DIK_ESCAPE);
        }
    }
    if let Some(cancel) = &cancel {
        cancel.add_accelerator(DIK_ESCAPE);
    } else if let Some(no) = &no {
        no.add_accelerator(DIK_ESCAPE);
    }
}

/// `CUIMessageBox`'s methods that are not virtual.
pub trait MessageBoxExt: Window {
    fn mb(&self) -> &MessageBoxData {
        data::<MessageBoxData>(self.as_window())
    }

    /// Reads it from a template of ui/message_box.xml. Returns false if there is no
    /// such template.
    fn init_message_box(&self, template_name: &str) -> bool {
        let this = self.as_window();
        let mb = self.mb();
        // `Clear`.
        this.detach_all();
        for p in [
            &mb.picture,
            &mb.message_text,
            &mb.button_yes_ok,
            &mb.button_no,
            &mb.button_cancel,
            &mb.button_copy,
            &mb.edit_host,
            &mb.edit_password,
            &mb.edit_user_password,
            &mb.edit_login,
        ] {
            *p.borrow_mut() = None;
        }
        let mut xml = XmlReader::new();
        let Some(loaded) = with_ui(|ui| ui.load_xml(&mut xml, "message_box.xml", "ui")) else {
            return false;
        };
        if !loaded {
            with_ui(|ui| ui.warn("message_box.xml not found"));
            return false;
        }
        if !xml.node_exist(template_name, 0) {
            with_ui(|ui| ui.warn(&format!("message_box.xml has no template {template_name}")));
            return false;
        }
        for (node, slot) in [("picture", &mb.picture), ("message_text", &mb.message_text)] {
            let path = format!("{template_name}:{node}");
            if xml.node_exist(&path, 0) {
                let w: Wnd = Static::new(node);
                w.set_auto_delete(true);
                this.attach_child(&w);
                xml_init::init_static(&xml, &path, 0, &*w, true, false);
                *slot.borrow_mut() = Some(w);
            }
        }
        xml_init::init_static(&xml, template_name, 0, this, true, false);
        let kind = xml.read_attrib(template_name, 0, "type", "");
        if let Some(style) = MessageBoxStyle::from_name(&kind) {
            mb.style.set(style);
        } else {
            with_ui(|ui| {
                ui.warn(&format!(
                    "message_box.xml template {template_name} has an unknown type {kind}"
                ))
            });
        }

        make_message_box_controls(this, mb, &xml, template_name);
        set_message_box_keys(mb);
        true
    }

    /// `CUIMessageBox::SetText`: the message, translated.
    fn set_message_text(&self, utf8: &str) {
        if let Some(text) = part(&self.mb().message_text) {
            text.set_text_st(utf8);
        }
    }

    /// `CUIMessageBox::GetText`.
    fn get_message_text(&self) -> String {
        part(&self.mb().message_text).map_or_else(String::new, |text| text.get_text())
    }

    fn message_box_style(&self) -> MessageBoxStyle {
        self.mb().style.get()
    }

    /// `CUIMessageBox::GetHost`: "ip:port" becomes "ip/port=port".
    fn get_message_host(&self) -> String {
        let Some(edit) = part(&self.mb().edit_host) else {
            return String::new();
        };
        let host = edit.get_edit_text();
        match host.split_once(':') {
            Some((ip, port)) => format!("{ip}/port={port}"),
            None => host,
        }
    }

    fn get_message_password(&self) -> String {
        let mb = self.mb();
        part(&mb.edit_user_password)
            .or_else(|| part(&mb.edit_password))
            .map_or_else(String::new, |edit| edit.get_edit_text())
    }

    fn set_message_host(&self, host: &str) {
        if let Some(edit) = part(&self.mb().edit_host) {
            edit.set_edit_text(host);
        }
    }

    fn set_message_password(&self, password: &str) {
        let mb = self.mb();
        for p in [&mb.edit_password, &mb.edit_user_password] {
            if let Some(edit) = part(p) {
                edit.set_edit_text(password);
            }
        }
    }
}

impl<T: Window + ?Sized> MessageBoxExt for T {}

pub fn message_box_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    msg: i32,
    data_: Option<&dyn Any>,
) {
    let mb = data::<MessageBoxData>(this);
    if msg == msg::BUTTON_CLICKED {
        let target = this.get_message_target();
        if is_part(&mb.button_yes_ok, sender) {
            // `OnYesOk`.
            let Some(target) = target else { return };
            let msg = match mb.style.get() {
                MessageBoxStyle::Ok | MessageBoxStyle::Info => msg::MESSAGE_BOX_OK_CLICKED,
                MessageBoxStyle::QuitWindows => msg::MESSAGE_BOX_QUIT_WIN_CLICKED,
                MessageBoxStyle::QuitGame => msg::MESSAGE_BOX_QUIT_GAME_CLICKED,
                _ => msg::MESSAGE_BOX_YES_CLICKED,
            };
            target.send_message(sender, msg, None);
            target.send_message(Some(this), msg, None);
            return;
        }
        if let Some(target) = target {
            for (p, msg) in [
                (&mb.button_no, msg::MESSAGE_BOX_NO_CLICKED),
                (&mb.button_cancel, msg::MESSAGE_BOX_CANCEL_CLICKED),
                (&mb.button_copy, msg::MESSAGE_BOX_COPY_CLICKED),
            ] {
                if is_part(p, sender) {
                    target.send_message(sender, msg, None);
                    target.send_message(Some(this), msg, None);
                    return;
                }
            }
        }
    }
    window_send_message(this, sender, msg, data_);
}

window_type! {
    /// `CUIMessageBox`: a template of ui/message_box.xml, with text, picture and
    /// buttons by type.
    pub struct MessageBox { st: StaticData, mb: MessageBoxData }
    draw => static_draw,
    send_message => message_box_send_message,
}

impl MessageBox {
    pub fn new() -> Rc<MessageBox> {
        make(MessageBox {
            base: WindowBase::new("CUIMessageBox"),
            st: StaticData::default(),
            mb: MessageBoxData::default(),
        })
    }
}

// ---- MessageBoxEx ----

/// What a message box's dialog runs when it is answered.
pub type Answer = dyn Fn();

/// `CUIMessageBoxEx`'s data.
#[derive(Default)]
pub struct MessageBoxExData {
    pub on_ok: RefCell<Option<Rc<Answer>>>,
    pub on_no: RefCell<Option<Rc<Answer>>>,
    box_: Part,
}

fn message_box_ex_never_centers(_this: &dyn Window) -> bool {
    false
}

pub fn message_box_ex_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    msg: i32,
    data_: Option<&dyn Any>,
) {
    let mbx = data::<MessageBoxExData>(this);
    if is_part(&mbx.box_, sender) {
        let answer = match msg {
            msg::MESSAGE_BOX_OK_CLICKED
            | msg::MESSAGE_BOX_YES_CLICKED
            | msg::MESSAGE_BOX_QUIT_WIN_CLICKED
            | msg::MESSAGE_BOX_QUIT_GAME_CLICKED => Some(mbx.on_ok.borrow().clone()),
            msg::MESSAGE_BOX_NO_CLICKED => Some(mbx.on_no.borrow().clone()),
            msg::MESSAGE_BOX_CANCEL_CLICKED | msg::MESSAGE_BOX_COPY_CLICKED => Some(None),
            _ => None,
        };
        if let Some(answer) = answer {
            if let Some(answer) = answer {
                answer();
            }
            this.hide_dialog();
            this.notify(msg);
            return;
        }
    }
    window_send_message(this, sender, msg, data_);
}

window_type! {
    /// `CUIMessageBoxEx`: a message box as a dialog, forwarding its result to its
    /// message target.
    pub struct MessageBoxEx { dlg: DialogWndData, mbx: MessageBoxExData }
    show => dialog_show,
    on_keyboard_action => dialog_on_keyboard_action,
    on_destroy => dialog_on_destroy,
    need_center_cursor => message_box_ex_never_centers,
    send_message => message_box_ex_send_message,
}

impl MessageBoxEx {
    pub fn new() -> Rc<MessageBoxEx> {
        let dialog = make(MessageBoxEx {
            base: WindowBase::new("CUIMessageBoxEx"),
            dlg: DialogWndData::default(),
            mbx: MessageBoxExData::default(),
        });
        dialog_construct(&*dialog);
        let box_: Wnd = MessageBox::new();
        box_.set_auto_delete(true);
        dialog.attach_child(&box_);
        box_.set_window_name("msg_box");
        box_.set_message_target(Some(&*dialog));
        *dialog.mbx.box_.borrow_mut() = Some(box_);
        dialog
    }

    /// Returns the message box inside.
    pub fn message_box(&self) -> Wnd {
        part(&self.mbx.box_).expect("a message box dialog's box")
    }

    pub fn init_message_box(&self, template_name: &str) {
        let box_ = self.message_box();
        MessageBoxExt::init_message_box(&*box_, template_name);
        // The dialog takes the box's place and size, and the box sits at its origin.
        self.set_wnd_pos(box_.get_wnd_pos());
        self.set_wnd_size(box_.get_wnd_size());
        self.set_alignment(box_.get_alignment());
        box_.set_wnd_pos(Vec2::new(0.0, 0.0));
        box_.set_alignment(Alignment::None);
    }

    pub fn set_text(&self, utf8: &str) {
        self.message_box().set_message_text(utf8);
    }

    pub fn get_text(&self) -> String {
        self.message_box().get_message_text()
    }

    pub fn get_host(&self) -> String {
        self.message_box().get_message_host()
    }

    pub fn get_password(&self) -> String {
        self.message_box().get_message_password()
    }

    pub fn set_on_ok(&self, f: Option<Rc<Answer>>) {
        *self.mbx.on_ok.borrow_mut() = f;
    }

    pub fn set_on_no(&self, f: Option<Rc<Answer>>) {
        *self.mbx.on_no.borrow_mut() = f;
    }
}

// ---- ScriptWnd ----

/// A script dialog's callback.
pub type ScriptCallback = dyn Fn();
/// A script dialog's `OnKeyboard`: (dik, action), true if handled.
pub type ScriptKeyboard = dyn Fn(i32, i32) -> bool;
/// A script dialog's `Dispatch`: (cmd, param).
pub type ScriptDispatch = dyn Fn(i32, i32) -> bool;

struct ScriptEntry {
    control_name: String,
    msg: i32,
    function: Option<Rc<ScriptCallback>>,
}

/// `CUIDialogWndEx`'s data.
#[derive(Default)]
pub struct ScriptWndData {
    /// Hooks the script side overrides: a key (true if handled), the frame and
    /// `Dispatch`.
    pub on_keyboard: RefCell<Option<Rc<ScriptKeyboard>>>,
    pub on_update: RefCell<Option<Rc<ScriptCallback>>>,
    pub on_dispatch: RefCell<Option<Rc<ScriptDispatch>>>,
    callbacks: RefCell<Vec<ScriptEntry>>,
    last_sender: RefCell<Option<Weak<dyn Window>>>,
}

/// `CUIDialogWndEx`'s methods that are not virtual.
pub trait ScriptWndExt: Window {
    fn sw(&self) -> &ScriptWndData {
        data::<ScriptWndData>(self.as_window())
    }

    /// `Register(control)`: the control's messages come to this dialog.
    fn register(&self, control: &dyn Window) {
        control.set_message_target(Some(self.as_window()));
    }

    /// `Register(control, name)`.
    fn register_named(&self, control: &dyn Window, name: &str) {
        control.set_window_name(name);
        control.set_message_target(Some(self.as_window()));
    }

    /// `AddCallback(name, event, function)`.
    fn add_script_callback(&self, control_name: &str, msg: i32, f: Option<Rc<ScriptCallback>>) {
        self.sw().callbacks.borrow_mut().push(ScriptEntry {
            control_name: control_name.to_string(),
            msg,
            function: f,
        });
    }

    /// Returns the sender of the callback being run. The scripts don't get it, but
    /// the engine side may.
    fn last_sender(&self) -> Option<Wnd> {
        self.sw()
            .last_sender
            .borrow()
            .as_ref()
            .and_then(Weak::upgrade)
    }

    /// `CUIScriptWnd::Load`.
    fn load_script_wnd(&self, _xml_file: &str) -> bool {
        true
    }

    /// The base behaviour, for a script override that calls
    /// `CUIScriptWnd.OnKeyboard(self, ...)`.
    fn on_keyboard_base(&self, dik: i32, keyboard_action: i32) -> bool {
        dialog_on_keyboard_action(self.as_window(), dik, keyboard_action)
    }

    fn update_base(&self) {
        window_update(self.as_window());
    }

    fn dispatch_base(&self, _cmd: i32, _param: i32) -> bool {
        true
    }
}

impl<T: Window + ?Sized> ScriptWndExt for T {}

/// `CUIDialogWndEx::SendMessage`: the first callback for (sender's name, msg)
/// takes it.
pub fn script_wnd_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    msg: i32,
    data_: Option<&dyn Any>,
) {
    let sw = data::<ScriptWndData>(this);
    if let Some(sender) = sender {
        let name = sender.window_name();
        let found = sw
            .callbacks
            .borrow()
            .iter()
            .find(|e| e.msg == msg && e.control_name == name)
            .map(|e| e.function.clone());
        if let Some(function) = found {
            *sw.last_sender.borrow_mut() = Some(Rc::downgrade(&sender.rc()));
            if let Some(function) = function {
                function();
            }
            return;
        }
    }
    window_send_message(this, sender, msg, data_);
}

pub fn script_wnd_on_keyboard_action(this: &dyn Window, dik: i32, keyboard_action: i32) -> bool {
    let hook = data::<ScriptWndData>(this).on_keyboard.borrow().clone();
    match hook {
        Some(hook) => hook(dik, keyboard_action),
        None => dialog_on_keyboard_action(this, dik, keyboard_action),
    }
}

pub fn script_wnd_update(this: &dyn Window) {
    let hook = data::<ScriptWndData>(this).on_update.borrow().clone();
    match hook {
        Some(hook) => hook(),
        None => window_update(this),
    }
}

pub fn script_wnd_dispatch(this: &dyn Window, cmd: i32, param: i32) -> bool {
    let hook = data::<ScriptWndData>(this).on_dispatch.borrow().clone();
    match hook {
        Some(hook) => hook(cmd, param),
        None => true,
    }
}

window_type! {
    /// `CUIDialogWndEx`, the scripts' `CUIScriptWnd`: a dialog with
    /// `Register(control, name)` and `AddCallback(name, event, function)`. A
    /// callback that matches an event takes it, and others go on to the children.
    /// The script side derives from it (the `OnKeyboard`, `Update` and `Dispatch`
    /// hooks).
    pub struct ScriptWnd { dlg: DialogWndData, sw: ScriptWndData }
    show => dialog_show,
    on_destroy => dialog_on_destroy,
    send_message => script_wnd_send_message,
    on_keyboard_action => script_wnd_on_keyboard_action,
    update => script_wnd_update,
    dispatch => script_wnd_dispatch,
}

impl ScriptWnd {
    pub fn new() -> Rc<ScriptWnd> {
        let dialog = make(ScriptWnd {
            base: WindowBase::new("CUIScriptWnd"),
            dlg: DialogWndData::default(),
            sw: ScriptWndData::default(),
        });
        dialog_construct(&*dialog);
        dialog
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::core::{Context, FileSystem, Rect, UiRef, load_ui};

    fn test_ui() -> UiRef {
        let mut table = String::from("[symbol_coords]\nheight = 16\n");
        for c in 32..128 {
            table += &format!("{} = {}, 0, {}, 16\n", c, (c - 32) * 8, (c - 32) * 8 + 8);
        }
        let fs = FileSystem {
            read: Rc::new(move |path: &str| {
                match path {
                "configs/fonts.ltx" => Some("[ui_font_letterica18_russian]\ntexture = ui\\font\n".to_string()),
                "textures/ui/font.ini" => Some(table.clone()),
                "configs/ui/textures_descr/t.xml" => Some("<w><file name=\"ui\\atlas\"><texture id=\"ui_box\" x=\"0\" y=\"100\" width=\"200\" height=\"100\"/><texture id=\"ui_btn_e\" x=\"0\" y=\"0\" width=\"40\" height=\"20\"/></file></w>".to_string()),
                "configs/text/eng/st.xml" => Some("<string_table><string id=\"ask_quit\"><text>Really quit?</text></string></string_table>".to_string()),
                // As `TestUi`'s message_box.xml.
                "configs/ui/message_box.xml" => Some(
                    "<w><message_box_quit type=\"quit_windows\" x=\"173\" y=\"256\" width=\"677\" height=\"255\" stretch=\"1\"><texture>ui_box</texture>\
                     <message_text x=\"62\" y=\"28\" width=\"577\" height=\"150\" complex_mode=\"1\"><text align=\"c\" vert_align=\"c\" font=\"letterica18\">ask_quit</text></message_text>\
                     <button_yes x=\"209\" y=\"212\" width=\"127\" height=\"28\"><text font=\"letterica18\">Btn_Yes</text><texture>ui_btn</texture></button_yes>\
                     <button_no x=\"341\" y=\"212\" width=\"127\" height=\"28\"><text font=\"letterica18\">Btn_No</text><texture>ui_btn</texture></button_no></message_box_quit></w>"
                        .to_string(),
                ),
                _ => None,
            }
            }),
            list: Rc::new(|folder: &str, _| match folder {
                "configs/ui/textures_descr" => vec!["t.xml".to_string()],
                "configs/text/eng" => vec!["st.xml".to_string()],
                _ => Vec::new(),
            }),
        };
        let ctx = Context::new_shared();
        load_ui(&ctx, &fs, 1024.0, 768.0);
        ctx
    }

    #[test]
    fn a_message_box_on_a_holder() {
        let ctx = test_ui();
        set_current_dialog_holder(None);
        let holder = DialogHolder::new();
        assert!(
            current_dialog_holder().is_some_and(|h| Rc::ptr_eq(&h, &holder)),
            "the first holder is the current one"
        );
        let under = DialogWnd::new("under");
        under.set_wnd_rect(Rect::new(0.0, 0.0, 1024.0, 768.0));
        under.show_dialog(true);
        assert!(
            under.is_shown()
                && holder.open_count() == 1
                && ctx.borrow().cursor == Vec2::new(512.0, 384.0),
            "a dialog is shown on the current holder, the cursor put in the middle"
        );

        let answers = Rc::new(Cell::new(0));
        let dialog = MessageBoxEx::new();
        dialog.init_message_box("message_box_quit");
        assert!(
            dialog.message_box().message_box_style() == MessageBoxStyle::QuitWindows
                && dialog.get_text() == "Really quit?"
                && dialog.get_wnd_pos() == Vec2::new(173.0, 256.0)
                && dialog.message_box().get_wnd_pos() == Vec2::default(),
            "message box template and text: the dialog takes the box's place"
        );
        let counted = answers.clone();
        dialog.set_on_ok(Some(Rc::new(move || counted.set(counted.get() + 1))));
        ctx.borrow_mut().cursor = Vec2::new(1.0, 2.0);
        dialog.show_dialog(true);
        assert!(
            holder
                .top_input_receiver()
                .is_some_and(|top| top.is(&*dialog))
                && ctx.borrow().cursor == Vec2::new(1.0, 2.0),
            "the message box is the top dialog, and leaves the cursor where it is"
        );
        holder.on_frame();
        ctx.borrow_mut().draw.clear();
        holder.do_render_dialogs();
        {
            let ui = ctx.borrow();
            assert!(
                ui.draw.quads[0].texture == "ui\\atlas"
                    && ui.draw.quads[0].screen == Rect::new(173.0, 256.0, 850.0, 511.0),
                "the frame draws quads"
            );
            assert!(
                ui.draw.quads.iter().any(|q| q.texture == "ui\\font"),
                "text draws from the font texture"
            );
        }
        // Onto "yes" (209..336, 212..240 in the box), pressed and released.
        assert!(holder.on_mouse_move(173.0 + 250.0, 256.0 + 225.0));
        holder.on_frame();
        assert!(holder.on_mouse_button(MOUSE_1, true) && holder.on_mouse_button(MOUSE_1, false));
        assert!(
            answers.get() == 1
                && !dialog.is_shown()
                && holder.open_count() == 1
                && dialog.get_holder().is_none(),
            "yes closes the box and reaches the callback"
        );

        dialog.show_dialog(true);
        assert!(
            holder.on_key(DIK_ESCAPE, true) && !dialog.is_shown() && answers.get() == 1,
            "escape is no"
        );
        dialog.show_dialog(true);
        window_destroy(&*dialog);
        assert!(
            holder.open_count() == 1
                && holder
                    .top_input_receiver()
                    .is_some_and(|top| top.is(&*under)),
            "a destroyed dialog leaves its holder"
        );
        assert!(
            !MessageBoxExt::init_message_box(&*dialog.message_box(), "nope")
                && ctx.borrow().warnings().last().unwrap()
                    == "message_box.xml has no template nope"
        );
    }

    #[test]
    fn a_script_dialog() {
        let _ctx = test_ui();
        set_current_dialog_holder(None);
        let holder = DialogHolder::new();
        let dialog = ScriptWnd::new();
        dialog.set_wnd_rect(Rect::new(0.0, 0.0, 400.0, 300.0));
        let button: Wnd = Button3t::new("a button");
        button.set_wnd_rect(Rect::new(10.0, 10.0, 110.0, 40.0));
        button.add_accelerator(DIK_RETURN);
        dialog.attach_child(&button);
        dialog.register_named(&*button, "btn_go");
        let log = Rc::new(RefCell::new(Vec::new()));
        let (went, weak) = (log.clone(), Rc::downgrade(&dialog));
        dialog.add_script_callback(
            "btn_go",
            msg::BUTTON_CLICKED,
            Some(Rc::new(move || {
                let dialog = weak.upgrade().unwrap();
                went.borrow_mut().push(format!(
                    "go {}",
                    dialog.last_sender().unwrap().window_name()
                ));
                dialog.hide_dialog();
            })),
        );
        dialog.show_dialog(true);
        assert!(
            holder.on_key(DIK_RETURN, true) && *log.borrow() == ["go btn_go"] && !dialog.is_shown(),
            "a callback by the control's name, which may close the dialog it is in"
        );
        dialog.show_dialog(true);
        let keys = log.clone();
        *dialog.sw.on_keyboard.borrow_mut() = Some(Rc::new(move |dik: i32, _: i32| {
            keys.borrow_mut().push(format!("key {dik}"));
            false
        }));
        assert!(
            holder.on_key(DIK_RETURN, true)
                && log.borrow().last().unwrap() == "key 28"
                && log.borrow().len() == 2,
            "the script's key hook stands in for the dialog's own; the holder still stops the key"
        );
        assert!(dialog.dispatch(1, 2) && !dialog.work_in_pause());
    }
}
