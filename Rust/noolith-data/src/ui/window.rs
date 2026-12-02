//! X-Ray's UI windows. The port of `Converter/NoolithData/src/Ui/UiWindow.cpp`
//! (OpenXRay xrUICore): `CUIWindow` with its tree, mouse and keyboard routing
//! and messages, `CUIWndCallback`, `CUIStatic` with its texture
//! (`CUIStaticItem`) and text (`CUILines`), and the buttons (`CUIButton`,
//! `CUI3tButton`, `CUICheckButton`). Their behaviour is the originals', and
//! drawing goes to the context's draw list.
//!
//! How the C++ class tree is kept:
//! - A window is an `Rc<dyn Window>` ([`Wnd`]) changed through `&self`. Its
//!   state is in cells, borrowed for a statement at a time, so a child may call
//!   back into the parent that is calling it, as the C++ does with its plain
//!   pointers. The parent, the capturers and the message target are weak, and
//!   children are held by their parent.
//! - [`Window`] has the virtual methods of the whole tree, each with the base
//!   class's code as its body. A class's own code is free functions named for
//!   it (`button_on_mouse_action`) that take the window as `&dyn Window`, so an
//!   override calls its base by name, and a call to a virtual method from base
//!   code reaches the most derived type. A concrete type says which function
//!   each method it overrides goes to ([`window_type!`]).
//! - A class's data is a struct (`StaticData`, `ButtonData`, ...) that every
//!   type of that class has as a field, found by its type ([`data`]).
//! - What is not virtual is in the extension traits ([`WindowExt`],
//!   [`StaticExt`], ...), which every window has.
//! - Where the C++ deletes a window, [`window_destroy`] does what its
//!   destructor does. A window still held somewhere lives on, detached.
//! - A window made by [`make`] knows its own `Rc`. Two windows are the same
//!   when their numbers are ([`WindowBase::id`]).

use crate::cpp::max_f32;
use crate::text::{from_game_bytes, strtol, to_game_bytes};
use crate::ui::core::{
    BASE_HEIGHT, BASE_WIDTH, Color, DrawQuad, Font, Rect, Vec2, WHITE, color_argb, has_ui, with_ui,
};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

const DOUBLE_CLICK_MS: u32 = 250;

/// `EUIMessages` (xrUICore/UIMessages.h), with the values as OpenXRay has them.
pub mod msg {
    pub const WINDOW_LBUTTON_DOWN: i32 = 0;
    pub const WINDOW_RBUTTON_DOWN: i32 = 1;
    pub const WINDOW_CBUTTON_DOWN: i32 = 2;
    pub const WINDOW_LBUTTON_UP: i32 = 3;
    pub const WINDOW_RBUTTON_UP: i32 = 4;
    pub const WINDOW_CBUTTON_UP: i32 = 5;
    pub const WINDOW_MOUSE_MOVE: i32 = 6;
    pub const WINDOW_MOUSE_WHEEL_UP: i32 = 7;
    pub const WINDOW_MOUSE_WHEEL_DOWN: i32 = 8;
    pub const WINDOW_MOUSE_WHEEL_LEFT: i32 = 9;
    pub const WINDOW_MOUSE_WHEEL_RIGHT: i32 = 10;
    pub const WINDOW_LBUTTON_DB_CLICK: i32 = 11;
    pub const WINDOW_KEY_PRESSED: i32 = 12;
    pub const WINDOW_KEY_RELEASED: i32 = 13;
    pub const WINDOW_KEY_HOLD: i32 = 14;
    pub const WINDOW_MOUSE_CAPTURE_LOST: i32 = 15;
    pub const WINDOW_KEYBOARD_CAPTURE_LOST: i32 = 16;
    pub const WINDOW_FOCUS_RECEIVED: i32 = 17;
    pub const WINDOW_FOCUS_LOST: i32 = 18;
    pub const BUTTON_CLICKED: i32 = 19;
    pub const BUTTON_DOWN: i32 = 20;
    pub const TAB_CHANGED: i32 = 21;
    pub const CHECK_BUTTON_SET: i32 = 22;
    pub const CHECK_BUTTON_RESET: i32 = 23;
    pub const RADIOBUTTON_SET: i32 = 24;
    pub const DRAG_DROP_ITEM_DRAG: i32 = 25;
    pub const DRAG_DROP_ITEM_DROP: i32 = 26;
    pub const DRAG_DROP_ITEM_DB_CLICK: i32 = 27;
    pub const DRAG_DROP_ITEM_LBUTTON_CLICK: i32 = 28;
    pub const DRAG_DROP_ITEM_RBUTTON_CLICK: i32 = 29;
    pub const DRAG_DROP_ITEM_SELECTED: i32 = 30;
    pub const DRAG_DROP_ITEM_FOCUSED_UPDATE: i32 = 31;
    pub const SCROLLBOX_MOVE: i32 = 32;
    pub const SCROLLBAR_VSCROLL: i32 = 33;
    pub const SCROLLBAR_HSCROLL: i32 = 34;
    pub const SCROLLBAR_NEEDUPDATE: i32 = 35;
    pub const CHILD_CHANGED_SIZE: i32 = 36;
    pub const LIST_ITEM_CLICKED: i32 = 37;
    pub const LIST_ITEM_SELECT: i32 = 38;
    pub const LIST_ITEM_UNSELECT: i32 = 39;
    pub const LIST_ITEM_FOCUS_RECEIVED: i32 = 40;
    pub const PROPERTY_CLICKED: i32 = 41;
    pub const MESSAGE_BOX_OK_CLICKED: i32 = 42;
    pub const MESSAGE_BOX_YES_CLICKED: i32 = 43;
    pub const MESSAGE_BOX_QUIT_WIN_CLICKED: i32 = 44;
    pub const MESSAGE_BOX_QUIT_GAME_CLICKED: i32 = 45;
    pub const MESSAGE_BOX_NO_CLICKED: i32 = 46;
    pub const MESSAGE_BOX_CANCEL_CLICKED: i32 = 47;
    pub const MESSAGE_BOX_COPY_CLICKED: i32 = 48;
    pub const TALK_DIALOG_TRADE_BUTTON_CLICKED: i32 = 49;
    pub const TALK_DIALOG_UPGRADE_BUTTON_CLICKED: i32 = 50;
    pub const TALK_DIALOG_QUESTION_CLICKED: i32 = 51;
    pub const PDA_TASK_SET_TARGET_MAP: i32 = 52;
    pub const PDA_TASK_SHOW_MAP_SPOT: i32 = 53;
    pub const PDA_TASK_HIDE_MAP_SPOT: i32 = 54;
    pub const PDA_TASK_SHOW_HINT: i32 = 55;
    pub const PDA_TASK_HIDE_HINT: i32 = 56;
    pub const PDA_TASK_RELOAD_FILTERS: i32 = 57;
    pub const INVENTORY_DROP_ACTION: i32 = 58;
    pub const INVENTORY_EAT_ACTION: i32 = 59;
    pub const INVENTORY_EAT2_ACTION: i32 = 60;
    pub const INVENTORY_EAT3_ACTION: i32 = 61;
    pub const INVENTORY_EAT4_ACTION: i32 = 62;
    pub const INVENTORY_EAT5_ACTION: i32 = 63;
    pub const INVENTORY_DONATE_ACTION: i32 = 64;
    pub const INVENTORY_PLAY_ACTION: i32 = 65;
    pub const INVENTORY_TO_BELT_ACTION: i32 = 66;
    pub const INVENTORY_TO_SLOT_ACTION: i32 = 67;
    pub const INVENTORY_TO_BAG_ACTION: i32 = 68;
    pub const INVENTORY_ATTACH_ADDON: i32 = 69;
    pub const INVENTORY_REPAIR: i32 = 70;
    pub const INVENTORY_ATTACH_SCOPE_ADDON: i32 = 71;
    pub const INVENTORY_DETACH_SCOPE_ADDON: i32 = 72;
    pub const INVENTORY_ATTACH_SILENCER_ADDON: i32 = 73;
    pub const INVENTORY_DETACH_SILENCER_ADDON: i32 = 74;
    pub const INVENTORY_ATTACH_GRENADE_LAUNCHER_ADDON: i32 = 75;
    pub const INVENTORY_DETACH_GRENADE_LAUNCHER_ADDON: i32 = 76;
    pub const INVENTORY_RELOAD_MAGAZINE: i32 = 77;
    pub const INVENTORY_UNLOAD_MAGAZINE: i32 = 78;
    pub const INVENTORY_SELL_ITEM: i32 = 79;
    pub const EDIT_TEXT_COMMIT: i32 = 80;
    pub const EDIT_TEXT_CANCEL: i32 = 81;
    pub const MAP_SHOW_HINT: i32 = 82;
    pub const MAP_HIDE_HINT: i32 = 83;
    pub const MAP_SELECT_SPOT: i32 = 84;
    pub const MAP_SELECT_SPOT2: i32 = 85;
    pub const MAP_CHANGE_SPOT_HINT_ACT: i32 = 86;
    pub const MAP_REMOVE_SPOT_ACT: i32 = 87;
    pub const MAIN_MENU_RELOADED: i32 = 88;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alignment {
    #[default]
    None,
    Left,
    Right,
    Top,
    Bottom,
    Center,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Left,
    Right,
    Center,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VTextAlign {
    #[default]
    Top,
    Center,
    Bottom,
}

pub const MOUSE_1: i32 = 0;
pub const MOUSE_2: i32 = 1;
pub const MOUSE_3: i32 = 2;

/// A window, shared.
pub type Wnd = Rc<dyn Window>;
pub type WeakWnd = Weak<dyn Window>;

/// What a callback is given: the sender and the message's data.
pub type CallbackFunction = dyn Fn(Option<&dyn Window>, Option<&dyn Any>);

struct Callback {
    /// The control's number, for one added by the control.
    control: Option<u64>,
    control_name: String,
    msg: i32,
    function: Option<Rc<CallbackFunction>>,
}

/// `CUIWndCallback`: named events (control + message) with a function.
#[derive(Default)]
pub struct WndCallback {
    callbacks: RefCell<Vec<Callback>>,
}

impl WndCallback {
    pub fn add_callback(
        &self,
        control: Option<&dyn Window>,
        msg: i32,
        f: Option<Rc<CallbackFunction>>,
    ) {
        self.callbacks.borrow_mut().push(Callback {
            control: control.map(|c| c.base().id()),
            control_name: control.map_or_else(String::new, |c| c.window_name()),
            msg,
            function: f,
        });
    }

    pub fn add_callback_str(&self, control_name: &str, msg: i32, f: Option<Rc<CallbackFunction>>) {
        self.callbacks.borrow_mut().push(Callback {
            control: None,
            control_name: control_name.to_string(),
            msg,
            function: f,
        });
    }

    /// Returns true if a callback matched: the first one for the event and the
    /// control (by the control itself, or by window name when it was added by
    /// name). The callback may add callbacks or raise events itself.
    pub fn on_event(&self, sender: Option<&dyn Window>, msg: i32, data: Option<&dyn Any>) -> bool {
        let found = self.callbacks.borrow().iter().find_map(|c| {
            let matches = c.msg == msg
                && match c.control {
                    Some(control) => sender.is_some_and(|s| s.base().id() == control),
                    None => sender.is_some_and(|s| c.control_name == s.window_name()),
                };
            matches.then(|| c.function.clone())
        });
        match found {
            Some(function) => {
                if let Some(function) = function {
                    function(sender, data);
                }
                true
            }
            None => false,
        }
    }

    pub fn clear_callbacks(&self) {
        self.callbacks.borrow_mut().clear();
    }
}

/// `CUIWindow`'s own data: a rectangle in its parent's space, with children
/// drawn in order (the last on top).
pub struct WindowBase {
    id: u64,
    me: RefCell<Option<WeakWnd>>,
    parent: RefCell<Option<WeakWnd>>,
    children: RefCell<Vec<Wnd>>,
    mouse_capturer: RefCell<Option<WeakWnd>>,
    keyboard_capturer: RefCell<Option<WeakWnd>>,
    message_target: RefCell<Option<WeakWnd>>,
    pub wnd_pos: Cell<Vec2>,
    pub wnd_size: Cell<Vec2>,
    pub cursor_pos: Cell<Vec2>,
    pub alignment: Cell<Alignment>,
    pub window_name: RefCell<String>,
    pub show_me: Cell<bool>,
    pub enabled: Cell<bool>,
    pub auto_delete: Cell<bool>,
    pub cursor_over_window: Cell<bool>,
    pub custom_draw: Cell<bool>,
    pub last_click_time: Cell<u32>,
    pub focus_receive_time: Cell<u32>,
    /// `CUIOptionsItem`: the console setting a control shows (<options_item entry
    /// group>), if any.
    pub option_entry: RefCell<String>,
    pub option_group: RefCell<String>,
}

thread_local! {
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
}

impl WindowBase {
    pub fn new(window_name: &str) -> WindowBase {
        let id = NEXT_ID.with(|next| next.replace(next.get() + 1));
        WindowBase {
            id,
            me: RefCell::new(None),
            parent: RefCell::new(None),
            children: RefCell::new(Vec::new()),
            mouse_capturer: RefCell::new(None),
            keyboard_capturer: RefCell::new(None),
            message_target: RefCell::new(None),
            wnd_pos: Cell::new(Vec2::default()),
            wnd_size: Cell::new(Vec2::default()),
            cursor_pos: Cell::new(Vec2::default()),
            alignment: Cell::new(Alignment::None),
            window_name: RefCell::new(window_name.to_string()),
            show_me: Cell::new(true),
            enabled: Cell::new(true),
            auto_delete: Cell::new(false),
            cursor_over_window: Cell::new(false),
            custom_draw: Cell::new(false),
            last_click_time: Cell::new(0),
            focus_receive_time: Cell::new(0),
            option_entry: RefCell::new(String::new()),
            option_group: RefCell::new(String::new()),
        }
    }

    /// Returns the window's own number, which "the same window" compares.
    pub fn id(&self) -> u64 {
        self.id
    }
}

fn upgrade(cell: &RefCell<Option<WeakWnd>>) -> Option<Wnd> {
    cell.borrow().as_ref().and_then(Weak::upgrade)
}

fn same(a: &Option<Wnd>, b: &dyn Window) -> bool {
    a.as_ref().is_some_and(|a| a.base().id == b.base().id)
}

/// Makes a window of a type, shared, and knowing itself.
pub fn make<T: Window>(window: T) -> Rc<T> {
    let window = Rc::new(window);
    let as_window: Wnd = window.clone();
    *window.base().me.borrow_mut() = Some(Rc::downgrade(&as_window));
    window
}

/// Returns the data a class keeps in every window of it. It panics for a window
/// that is not of the class (the C++ would not compile).
pub fn data<T: 'static>(this: &dyn Window) -> &T {
    this.class_data(TypeId::of::<T>())
        .and_then(|d| d.downcast_ref())
        .unwrap_or_else(|| {
            panic!(
                "the window {} has no {}",
                this.window_name(),
                std::any::type_name::<T>()
            )
        })
}

/// Returns the class's data, if the window is of the class.
pub fn try_data<T: 'static>(this: &dyn Window) -> Option<&T> {
    this.class_data(TypeId::of::<T>())
        .and_then(|d| d.downcast_ref())
}

/// `CUIWindow` and what derives from it: the virtual methods, each doing what
/// `CUIWindow` does unless the type sends it elsewhere. Mouse events go to the
/// topmost child under the cursor, and messages go up to the message target
/// (the parent unless set).
pub trait Window: 'static {
    fn base(&self) -> &WindowBase;
    fn as_window(&self) -> &dyn Window;
    fn as_any(&self) -> &dyn Any;
    /// Returns the data of one of the type's classes, by the data's type.
    fn class_data(&self, class: TypeId) -> Option<&dyn Any>;

    // Geometry (UI units, local to the parent).
    fn set_wnd_pos(&self, pos: Vec2) {
        window_set_wnd_pos(self.as_window(), pos)
    }
    fn set_wnd_size(&self, size: Vec2) {
        window_set_wnd_size(self.as_window(), size)
    }
    fn set_wnd_rect(&self, rect: Rect) {
        window_set_wnd_rect(self.as_window(), rect)
    }
    fn set_width(&self, width: f32) {
        window_set_width(self.as_window(), width)
    }
    fn set_height(&self, height: f32) {
        window_set_height(self.as_window(), height)
    }

    // Visibility.
    fn show(&self, show: bool) {
        window_show(self.as_window(), show)
    }
    fn enable(&self, enable: bool) {
        window_enable(self.as_window(), enable)
    }

    // The console setting a control shows.
    /// Console to control.
    fn set_current_opt_value(&self) {}
    /// Control to backup.
    fn save_back_up_opt_value(&self) {}
    /// Control to console.
    fn save_opt_value(&self) {}
    /// Backup to control.
    fn undo_opt_value(&self) {}
    fn is_changed_opt_value(&self) -> bool {
        false
    }
    fn on_options_message(&self, _message: &str) {}

    // Each frame.
    fn update(&self) {
        window_update(self.as_window())
    }
    fn draw(&self) {
        window_draw(self.as_window())
    }

    // Input (coordinates local to this window, except at the root, where they are
    // UI space).
    fn on_mouse_action(&self, x: f32, y: f32, mouse_action: i32) -> bool {
        window_on_mouse_action(self.as_window(), x, y, mouse_action)
    }
    fn on_keyboard_action(&self, dik: i32, keyboard_action: i32) -> bool {
        window_on_keyboard_action(self.as_window(), dik, keyboard_action)
    }
    fn on_text_input(&self, utf8: &str) -> bool {
        window_on_text_input(self.as_window(), utf8)
    }
    fn on_mouse_move(&self) {}
    fn on_mouse_down(&self, _mouse_button: i32) -> bool {
        false
    }
    fn on_mouse_scroll(&self, _direction: f32) {}
    fn on_db_click(&self) -> bool {
        window_on_db_click(self.as_window())
    }
    fn on_focus_receive(&self) {
        window_on_focus_receive(self.as_window())
    }
    fn on_focus_lost(&self) {
        window_on_focus_lost(self.as_window())
    }
    fn on_mouse_capture_lost(&self) {}

    // Messages.
    fn send_message(&self, sender: Option<&dyn Window>, msg: i32, data: Option<&dyn Any>) {
        window_send_message(self.as_window(), sender, msg, data)
    }

    // `CUIStatic`'s.
    fn draw_texture(&self) {
        static_draw_texture(self.as_window())
    }
    fn draw_text(&self) {
        static_draw_text(self.as_window())
    }

    // `CUIButton`'s.
    fn on_click(&self) {
        button_on_click(self.as_window())
    }

    // `CUIScrollView`'s.
    fn set_selected(&self, w: Option<&dyn Window>) {
        crate::ui::controls::scroll_view_set_selected(self.as_window(), w)
    }

    // `CUIDialogWnd`'s.
    fn stop_any_move(&self) -> bool {
        true
    }
    fn need_cursor(&self) -> bool {
        true
    }
    fn need_center_cursor(&self) -> bool {
        true
    }
    fn work_in_pause(&self) -> bool {
        crate::ui::dialog::dialog_work_in_pause(self.as_window())
    }
    fn dispatch(&self, _cmd: i32, _param: i32) -> bool {
        true
    }

    // `CUICellItem`'s.
    /// Returns whether two items group.
    fn equal_to(&self, other: Option<&dyn Window>) -> bool {
        crate::ui::drag_drop::cell_item_equal_to(self.as_window(), other)
    }
    /// Updates the count text ("x3"), or a type's own.
    fn update_item_text(&self) {
        crate::ui::drag_drop::cell_item_update_item_text(self.as_window())
    }
    /// Returns the condition bar's fill (0..1), or a negative value for none.
    fn condition_value(&self) -> f32 {
        -1.0
    }
    /// Draws the icon at a rectangle (UI units), turned a quarter for vertical
    /// lists.
    fn draw_icon(&self, rect: &Rect, turned: bool, color: Color) {
        crate::ui::drag_drop::cell_item_draw_icon(self.as_window(), rect, turned, color)
    }

    /// Does what the class's destructor does before `CUIWindow`'s (see
    /// [`window_destroy`]).
    fn on_destroy(&self) {}
}

/// One overridden method of a window type: the method's name, and the function
/// it goes to.
#[macro_export]
macro_rules! window_override {
    (set_wnd_pos, $f:path) => {
        fn set_wnd_pos(&self, pos: $crate::ui::core::Vec2) {
            $f(self, pos)
        }
    };
    (set_wnd_size, $f:path) => {
        fn set_wnd_size(&self, size: $crate::ui::core::Vec2) {
            $f(self, size)
        }
    };
    (set_wnd_rect, $f:path) => {
        fn set_wnd_rect(&self, rect: $crate::ui::core::Rect) {
            $f(self, rect)
        }
    };
    (set_width, $f:path) => {
        fn set_width(&self, width: f32) {
            $f(self, width)
        }
    };
    (set_height, $f:path) => {
        fn set_height(&self, height: f32) {
            $f(self, height)
        }
    };
    (show, $f:path) => {
        fn show(&self, show: bool) {
            $f(self, show)
        }
    };
    (enable, $f:path) => {
        fn enable(&self, enable: bool) {
            $f(self, enable)
        }
    };
    (set_current_opt_value, $f:path) => {
        fn set_current_opt_value(&self) {
            $f(self)
        }
    };
    (save_back_up_opt_value, $f:path) => {
        fn save_back_up_opt_value(&self) {
            $f(self)
        }
    };
    (save_opt_value, $f:path) => {
        fn save_opt_value(&self) {
            $f(self)
        }
    };
    (undo_opt_value, $f:path) => {
        fn undo_opt_value(&self) {
            $f(self)
        }
    };
    (is_changed_opt_value, $f:path) => {
        fn is_changed_opt_value(&self) -> bool {
            $f(self)
        }
    };
    (on_options_message, $f:path) => {
        fn on_options_message(&self, message: &str) {
            $f(self, message)
        }
    };
    (update, $f:path) => {
        fn update(&self) {
            $f(self)
        }
    };
    (draw, $f:path) => {
        fn draw(&self) {
            $f(self)
        }
    };
    (on_mouse_action, $f:path) => {
        fn on_mouse_action(&self, x: f32, y: f32, mouse_action: i32) -> bool {
            $f(self, x, y, mouse_action)
        }
    };
    (on_keyboard_action, $f:path) => {
        fn on_keyboard_action(&self, dik: i32, keyboard_action: i32) -> bool {
            $f(self, dik, keyboard_action)
        }
    };
    (on_text_input, $f:path) => {
        fn on_text_input(&self, utf8: &str) -> bool {
            $f(self, utf8)
        }
    };
    (on_mouse_move, $f:path) => {
        fn on_mouse_move(&self) {
            $f(self)
        }
    };
    (on_mouse_down, $f:path) => {
        fn on_mouse_down(&self, mouse_button: i32) -> bool {
            $f(self, mouse_button)
        }
    };
    (on_mouse_scroll, $f:path) => {
        fn on_mouse_scroll(&self, direction: f32) {
            $f(self, direction)
        }
    };
    (on_db_click, $f:path) => {
        fn on_db_click(&self) -> bool {
            $f(self)
        }
    };
    (on_focus_receive, $f:path) => {
        fn on_focus_receive(&self) {
            $f(self)
        }
    };
    (on_focus_lost, $f:path) => {
        fn on_focus_lost(&self) {
            $f(self)
        }
    };
    (on_mouse_capture_lost, $f:path) => {
        fn on_mouse_capture_lost(&self) {
            $f(self)
        }
    };
    (send_message, $f:path) => {
        fn send_message(
            &self,
            sender: Option<&dyn $crate::ui::window::Window>,
            msg: i32,
            data: Option<&dyn std::any::Any>,
        ) {
            $f(self, sender, msg, data)
        }
    };
    (draw_texture, $f:path) => {
        fn draw_texture(&self) {
            $f(self)
        }
    };
    (draw_text, $f:path) => {
        fn draw_text(&self) {
            $f(self)
        }
    };
    (on_click, $f:path) => {
        fn on_click(&self) {
            $f(self)
        }
    };
    (set_selected, $f:path) => {
        fn set_selected(&self, w: Option<&dyn $crate::ui::window::Window>) {
            $f(self, w)
        }
    };
    (stop_any_move, $f:path) => {
        fn stop_any_move(&self) -> bool {
            $f(self)
        }
    };
    (need_cursor, $f:path) => {
        fn need_cursor(&self) -> bool {
            $f(self)
        }
    };
    (need_center_cursor, $f:path) => {
        fn need_center_cursor(&self) -> bool {
            $f(self)
        }
    };
    (work_in_pause, $f:path) => {
        fn work_in_pause(&self) -> bool {
            $f(self)
        }
    };
    (dispatch, $f:path) => {
        fn dispatch(&self, cmd: i32, param: i32) -> bool {
            $f(self, cmd, param)
        }
    };
    (equal_to, $f:path) => {
        fn equal_to(&self, other: Option<&dyn $crate::ui::window::Window>) -> bool {
            $f(self, other)
        }
    };
    (update_item_text, $f:path) => {
        fn update_item_text(&self) {
            $f(self)
        }
    };
    (condition_value, $f:path) => {
        fn condition_value(&self) -> f32 {
            $f(self)
        }
    };
    (draw_icon, $f:path) => {
        fn draw_icon(
            &self,
            rect: &$crate::ui::core::Rect,
            turned: bool,
            color: $crate::ui::core::Color,
        ) {
            $f(self, rect, turned, color)
        }
    };
    (on_destroy, $f:path) => {
        fn on_destroy(&self) {
            $f(self)
        }
    };
}

/// A window type: its classes' data as fields beside the window's own (`base`),
/// and the function each method it overrides goes to, its base classes'
/// overrides among them.
///
/// ```ignore
/// window_type! {
///     /// CUIButton
///     pub struct Button { st: StaticData, btn: ButtonData }
///     draw => static_draw,
///     on_mouse_action => button_on_mouse_action,
/// }
/// ```
#[macro_export]
macro_rules! window_type {
    ($(#[$meta:meta])* pub struct $name:ident { $($field:ident : $ty:ty),* $(,)? } $($method:ident => $f:path),* $(,)?) => {
        $(#[$meta])*
        pub struct $name {
            pub base: $crate::ui::window::WindowBase,
            $(pub $field: $ty,)*
        }

        impl $crate::ui::window::Window for $name {
            fn base(&self) -> &$crate::ui::window::WindowBase {
                &self.base
            }
            fn as_window(&self) -> &dyn $crate::ui::window::Window {
                self
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn class_data(&self, class: std::any::TypeId) -> Option<&dyn std::any::Any> {
                $(if class == std::any::TypeId::of::<$ty>() {
                    return Some(&self.$field);
                })*
                let _ = class;
                None
            }
            $($crate::window_override!($method, $f);)*
        }
    };
}

/// `CUIWindow`'s methods that are not virtual. Every window has them.
pub trait WindowExt: Window {
    /// Returns the window's own `Rc`. It panics for a window not made by [`make`].
    fn rc(&self) -> Wnd {
        upgrade(&self.base().me).expect("a window made by ui::window::make")
    }

    fn is(&self, other: &dyn Window) -> bool {
        self.base().id == other.base().id
    }

    // Tree.
    fn attach_child(&self, child: &Wnd) {
        if self.is_child(&**child) {
            return;
        }
        child.set_parent(Some(self.as_window()));
        self.base().children.borrow_mut().push(child.clone());
    }

    /// Takes the child out. One that is auto-delete is destroyed.
    fn detach_child(&self, child: &dyn Window) {
        let b = self.base();
        if same(&upgrade(&b.mouse_capturer), child) {
            self.set_capture(Some(child), false);
        }
        if same(&upgrade(&b.keyboard_capturer), child) {
            self.set_keyboard_capture(Some(child), false);
        }
        let Some(at) = b
            .children
            .borrow()
            .iter()
            .position(|c| c.base().id == child.base().id)
        else {
            return;
        };
        let child = b.children.borrow_mut().remove(at);
        child.set_parent(None);
        if child.is_auto_delete() {
            window_destroy(&*child);
        }
    }

    fn detach_all(&self) {
        loop {
            let Some(last) = self.base().children.borrow().last().cloned() else {
                break;
            };
            self.detach_child(&*last);
        }
    }

    fn is_child(&self, child: &dyn Window) -> bool {
        self.base()
            .children
            .borrow()
            .iter()
            .any(|c| c.base().id == child.base().id)
    }

    /// Returns this window, or the first under it, of that name.
    fn find_child(&self, name: &str) -> Option<Wnd> {
        if *self.base().window_name.borrow() == name {
            return Some(self.rc());
        }
        self.children().iter().find_map(|c| c.find_child(name))
    }

    fn get_parent(&self) -> Option<Wnd> {
        upgrade(&self.base().parent)
    }

    fn set_parent(&self, parent: Option<&dyn Window>) {
        *self.base().parent.borrow_mut() = parent.map(|p| Rc::downgrade(&p.rc()));
    }

    /// Returns the children, as they are now.
    fn children(&self) -> Vec<Wnd> {
        self.base().children.borrow().clone()
    }

    fn set_auto_delete(&self, b: bool) {
        self.base().auto_delete.set(b);
    }

    fn is_auto_delete(&self) -> bool {
        self.base().auto_delete.get()
    }

    // Geometry.
    fn get_wnd_pos(&self) -> Vec2 {
        self.base().wnd_pos.get()
    }

    fn get_wnd_size(&self) -> Vec2 {
        self.base().wnd_size.get()
    }

    fn get_width(&self) -> f32 {
        self.base().wnd_size.get().x
    }

    fn get_height(&self) -> f32 {
        self.base().wnd_size.get().y
    }

    /// Returns the rectangle, with the alignment applied.
    fn get_wnd_rect(&self) -> Rect {
        let (pos, size) = (self.get_wnd_pos(), self.get_wnd_size());
        match self.base().alignment.get() {
            Alignment::Center => Rect::new(
                pos.x - size.x / 2.0,
                pos.y - size.y / 2.0,
                pos.x + size.x / 2.0,
                pos.y + size.y / 2.0,
            ),
            Alignment::Right => Rect::new(BASE_WIDTH - size.x, pos.y, BASE_WIDTH, pos.y + size.y),
            Alignment::Top => Rect::new(pos.x, 0.0, pos.x + size.x, size.y),
            Alignment::Bottom => {
                Rect::new(pos.x, BASE_HEIGHT - size.y, pos.x + size.x, BASE_HEIGHT)
            }
            _ => Rect::new(pos.x, pos.y, pos.x + size.x, pos.y + size.y),
        }
    }

    fn get_absolute_rect(&self) -> Rect {
        let local = self.get_wnd_rect();
        let Some(parent) = self.get_parent() else {
            return local;
        };
        let p = parent.get_absolute_rect();
        let size = self.get_wnd_size();
        Rect::new(
            p.x1 + local.x1,
            p.y1 + local.y1,
            p.x1 + local.x1 + size.x,
            p.y1 + local.y1 + size.y,
        )
    }

    fn set_alignment(&self, a: Alignment) {
        self.base().alignment.set(a);
    }

    fn get_alignment(&self) -> Alignment {
        self.base().alignment.get()
    }

    // Visibility.
    fn is_shown(&self) -> bool {
        self.base().show_me.get()
    }

    fn is_enabled(&self) -> bool {
        self.base().enabled.get()
    }

    fn show_children(&self, show: bool) {
        for c in self.children() {
            c.show(show);
        }
    }

    fn set_visible(&self, v: bool) {
        self.base().show_me.set(v);
    }

    fn get_visible(&self) -> bool {
        self.base().show_me.get()
    }

    fn cursor_over_window(&self) -> bool {
        self.base().cursor_over_window.get()
    }

    fn get_custom_draw(&self) -> bool {
        self.base().custom_draw.get()
    }

    fn set_custom_draw(&self, b: bool) {
        self.base().custom_draw.set(b);
    }

    fn window_name(&self) -> String {
        self.base().window_name.borrow().clone()
    }

    fn set_window_name(&self, name: &str) {
        *self.base().window_name.borrow_mut() = name.to_string();
    }

    // The console setting.
    /// Registers the control with the options manager for its group
    /// (`AssignProps`).
    fn assign_option_props(&self, entry: &str, group: &str) {
        let b = self.base();
        if !b.option_group.borrow().is_empty() {
            with_ui(|ui| ui.options.unregister_item(b.id));
        }
        *b.option_entry.borrow_mut() = entry.to_string();
        *b.option_group.borrow_mut() = group.to_string();
        if has_ui() && !group.is_empty() {
            let me = self.rc();
            with_ui(|ui| ui.options.register_item(&me, group));
        }
    }

    fn option_entry(&self) -> String {
        self.base().option_entry.borrow().clone()
    }

    fn option_group(&self) -> String {
        self.base().option_group.borrow().clone()
    }

    /// Returns the console value of this control's entry, through the context's
    /// console.
    fn get_opt_bool_value(&self) -> bool {
        let entry = self.option_entry();
        ui_console().is_some_and(|console| console.borrow().get_bool(&entry))
    }

    /// Returns the value with its least and greatest.
    fn get_opt_float_value(&self) -> (f32, f32, f32) {
        let entry = self.option_entry();
        ui_console().map_or((0.0, 0.0, 1.0), |console| {
            console.borrow().float_range(&entry)
        })
    }

    fn get_opt_integer_value(&self) -> (i32, i32, i32) {
        let entry = self.option_entry();
        ui_console().map_or((0, 0, 1), |console| console.borrow().int_range(&entry))
    }

    fn get_opt_token_value(&self) -> String {
        let entry = self.option_entry();
        ui_console().map_or_else(String::new, |console| console.borrow().get_token(&entry))
    }

    fn save_opt_string_value(&self, value: &str) {
        if let Some(console) = ui_console() {
            let command = format!("{} {}", self.option_entry(), value);
            console.borrow_mut().execute(&command);
        }
    }

    /// Local, and the last seen.
    fn get_cursor_pos(&self) -> Vec2 {
        self.base().cursor_pos.get()
    }

    // Capture (routed down from the root).
    fn set_capture(&self, child: Option<&dyn Window>, capture: bool) {
        if let Some(parent) = self.get_parent() {
            parent.set_capture(Some(self.as_window()), capture);
        }
        let b = self.base();
        if capture {
            if let Some(old) = upgrade(&b.mouse_capturer)
                && !child.is_some_and(|c| c.base().id == old.base().id)
            {
                old.send_message(Some(&*old), msg::WINDOW_MOUSE_CAPTURE_LOST, None);
            }
            *b.mouse_capturer.borrow_mut() = child.map(|c| Rc::downgrade(&c.rc()));
        } else {
            *b.mouse_capturer.borrow_mut() = None;
        }
    }

    fn set_keyboard_capture(&self, child: Option<&dyn Window>, capture: bool) {
        if let Some(parent) = self.get_parent() {
            parent.set_keyboard_capture(Some(self.as_window()), capture);
        }
        let b = self.base();
        if capture {
            if let Some(old) = upgrade(&b.keyboard_capturer)
                && !child.is_some_and(|c| c.base().id == old.base().id)
            {
                old.send_message(Some(&*old), msg::WINDOW_KEYBOARD_CAPTURE_LOST, None);
            }
            *b.keyboard_capturer.borrow_mut() = child.map(|c| Rc::downgrade(&c.rc()));
        } else {
            *b.keyboard_capturer.borrow_mut() = None;
        }
    }

    fn mouse_capturer(&self) -> Option<Wnd> {
        upgrade(&self.base().mouse_capturer)
    }

    fn keyboard_capturer(&self) -> Option<Wnd> {
        upgrade(&self.base().keyboard_capturer)
    }

    fn reset(&self) {
        *self.base().mouse_capturer.borrow_mut() = None;
        *self.base().keyboard_capturer.borrow_mut() = None;
    }

    fn reset_all(&self) {
        self.reset();
        for c in self.children() {
            c.reset();
        }
    }

    // Messages.
    fn set_message_target(&self, target: Option<&dyn Window>) {
        *self.base().message_target.borrow_mut() = target.map(|t| Rc::downgrade(&t.rc()));
    }

    /// Returns the message target, or the parent when none is set.
    fn get_message_target(&self) -> Option<Wnd> {
        upgrade(&self.base().message_target).or_else(|| self.get_parent())
    }

    /// Sends a message of this window's to its message target.
    fn notify(&self, msg: i32) {
        if let Some(target) = self.get_message_target() {
            target.send_message(Some(self.as_window()), msg, None);
        }
    }

    /// Returns the deepest shown and enabled child under the cursor
    /// (`GetChildMouseHandler`), or this.
    fn get_current_mouse_handler(&self) -> Wnd {
        self.get_child_mouse_handler().unwrap_or_else(|| self.rc())
    }

    fn get_child_mouse_handler(&self) -> Option<Wnd> {
        let cursor = self.get_cursor_pos();
        for w in self.children().iter().rev() {
            if !w.is_shown() || !w.is_enabled() {
                continue;
            }
            let r = w.get_wnd_rect();
            if r.contains_point(&cursor) {
                w.base()
                    .cursor_pos
                    .set(Vec2::new(cursor.x - r.x1, cursor.y - r.y1));
                return Some(w.get_child_mouse_handler().unwrap_or_else(|| w.clone()));
            }
        }
        None
    }
}

impl<T: Window + ?Sized> WindowExt for T {}

/// Returns the current context's console.
fn ui_console() -> Option<Rc<RefCell<crate::console::Console>>> {
    with_ui(|ui| ui.console.clone()).flatten()
}

/// Does what a window's destructor does: its class's own part first
/// (`on_destroy`), then `CUIWindow`'s, so the window leaves the options
/// manager, its parent (unless the parent is what destroys it) and its
/// children.
pub fn window_destroy(this: &dyn Window) {
    this.on_destroy();
    let b = this.base();
    if !b.option_group.borrow().is_empty() {
        with_ui(|ui| ui.options.unregister_item(b.id));
    }
    if !b.auto_delete.get()
        && let Some(parent) = this.get_parent()
    {
        parent.detach_child(this);
    }
    this.detach_all();
}

pub fn window_set_wnd_pos(this: &dyn Window, pos: Vec2) {
    this.base().wnd_pos.set(pos);
}

pub fn window_set_wnd_size(this: &dyn Window, size: Vec2) {
    this.base().wnd_size.set(size);
}

pub fn window_set_wnd_rect(this: &dyn Window, rect: Rect) {
    this.set_wnd_pos(Vec2::new(rect.x1, rect.y1));
    this.set_wnd_size(Vec2::new(rect.width(), rect.height()));
}

pub fn window_set_width(this: &dyn Window, width: f32) {
    this.set_wnd_size(Vec2::new(width, this.get_wnd_size().y));
}

pub fn window_set_height(this: &dyn Window, height: f32) {
    this.set_wnd_size(Vec2::new(this.get_wnd_size().x, height));
}

pub fn window_show(this: &dyn Window, show: bool) {
    this.set_visible(show);
    this.enable(show);
}

pub fn window_enable(this: &dyn Window, enable: bool) {
    this.base().enabled.set(enable);
}

pub fn window_update(this: &dyn Window) {
    // Hover: the cursor entering or leaving the window's absolute rectangle.
    if let Some(cursor) = with_ui(|ui| ui.cursor_visible.then_some(ui.cursor)).flatten() {
        let over = this.get_absolute_rect().contains_point(&cursor);
        if over != this.cursor_over_window() {
            if over {
                this.on_focus_receive();
            } else {
                this.on_focus_lost();
            }
        }
    }
    for c in this.children() {
        if c.is_shown() {
            c.update();
        }
    }
}

pub fn window_draw(this: &dyn Window) {
    let len = this.base().children.borrow().len();
    for idx in 0..len {
        let child = this.base().children.borrow().get(idx).cloned();
        if let Some(c) = child
            && c.is_shown()
            && !c.get_custom_draw()
        {
            c.draw();
        }
    }
}

pub fn window_on_mouse_action(this: &dyn Window, x: f32, y: f32, mouse_action: i32) -> bool {
    let b = this.base();
    b.cursor_pos.set(Vec2::new(x, y));
    let mut action = mouse_action;
    if action == msg::WINDOW_LBUTTON_DOWN
        && let Some(now) = with_ui(|ui| ui.time_ms)
    {
        let last = b.last_click_time.get();
        if last != 0 && now.wrapping_sub(last) < DOUBLE_CLICK_MS {
            action = msg::WINDOW_LBUTTON_DB_CLICK;
            b.last_click_time.set(0);
        } else {
            b.last_click_time.set(now);
        }
    }
    if this.get_parent().is_none() {
        // The root takes UI-space coordinates.
        let r = this.get_wnd_rect();
        if !r.contains(x, y) {
            return false;
        }
        b.cursor_pos.set(Vec2::new(x - r.x1, y - r.y1));
    }
    let cursor = b.cursor_pos.get();
    if let Some(capturer) = this.mouse_capturer() {
        let r = capturer.get_wnd_rect();
        capturer.on_mouse_action(cursor.x - r.x1, cursor.y - r.y1, action);
        return true;
    }
    match action {
        msg::WINDOW_MOUSE_MOVE => this.on_mouse_move(),
        msg::WINDOW_MOUSE_WHEEL_DOWN => this.on_mouse_scroll(1.0),
        msg::WINDOW_MOUSE_WHEEL_UP => this.on_mouse_scroll(-1.0),
        msg::WINDOW_LBUTTON_DOWN => {
            if this.on_mouse_down(MOUSE_1) {
                return true;
            }
        }
        msg::WINDOW_RBUTTON_DOWN => {
            if this.on_mouse_down(MOUSE_2) {
                return true;
            }
        }
        msg::WINDOW_CBUTTON_DOWN => {
            if this.on_mouse_down(MOUSE_3) {
                return true;
            }
        }
        msg::WINDOW_LBUTTON_DB_CLICK if this.on_db_click() => {
            return true;
        }
        _ => {}
    }
    // Children, topmost first. A child the cursor just left still gets the event (a
    // pushed button released off it).
    for w in this.children().iter().rev() {
        if !w.is_shown() {
            continue;
        }
        let r = w.get_wnd_rect();
        if (r.contains_point(&cursor) || w.cursor_over_window())
            && w.is_enabled()
            && w.on_mouse_action(cursor.x - r.x1, cursor.y - r.y1, action)
        {
            return true;
        }
    }
    false
}

pub fn window_on_keyboard_action(this: &dyn Window, dik: i32, keyboard_action: i32) -> bool {
    if this
        .keyboard_capturer()
        .is_some_and(|capturer| capturer.on_keyboard_action(dik, keyboard_action))
    {
        return true;
    }
    this.children()
        .iter()
        .rev()
        .any(|w| w.is_enabled() && w.is_shown() && w.on_keyboard_action(dik, keyboard_action))
}

pub fn window_on_text_input(this: &dyn Window, utf8: &str) -> bool {
    if this
        .keyboard_capturer()
        .is_some_and(|capturer| capturer.on_text_input(utf8))
    {
        return true;
    }
    this.children()
        .iter()
        .rev()
        .any(|w| w.is_enabled() && w.is_shown() && w.on_text_input(utf8))
}

pub fn window_on_db_click(this: &dyn Window) -> bool {
    this.notify(msg::WINDOW_LBUTTON_DB_CLICK);
    false
}

pub fn window_on_focus_receive(this: &dyn Window) {
    this.base().cursor_over_window.set(true);
    this.base()
        .focus_receive_time
        .set(with_ui(|ui| ui.time_ms).unwrap_or(0));
    this.notify(msg::WINDOW_FOCUS_RECEIVED);
}

pub fn window_on_focus_lost(this: &dyn Window) {
    this.base().cursor_over_window.set(false);
    this.notify(msg::WINDOW_FOCUS_LOST);
}

/// `CUIWindow::SendMessage`: to every enabled child, recursively.
pub fn window_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    msg: i32,
    data: Option<&dyn Any>,
) {
    for c in this.children() {
        if c.is_enabled() {
            c.send_message(sender, msg, data);
        }
    }
}

window_type! {
    /// A plain `CUIWindow`.
    pub struct PlainWindow {}
}

impl PlainWindow {
    pub fn new(window_name: &str) -> Rc<PlainWindow> {
        make(PlainWindow {
            base: WindowBase::new(window_name),
        })
    }
}

/// `CUIOptionsManager`: the controls that show console settings (<options_item
/// entry group>), by group, so that a dialog can read them all
/// (`SetCurrentValues`), keep what they had (`SaveBackupValues`), write them
/// back (`SaveValues`) or put them back (`UndoGroup`). What calls the controls
/// is the free functions below, which take the group's controls out of the
/// context first.
#[derive(Default)]
pub struct OptionsManager {
    groups: BTreeMap<String, Vec<WeakWnd>>,
    restart_flags: u32,
}

impl OptionsManager {
    pub fn register_item(&mut self, item: &Wnd, group: &str) {
        let items = self.groups.entry(group.to_string()).or_default();
        if !items
            .iter()
            .any(|w| w.upgrade().is_some_and(|w| w.base().id == item.base().id))
        {
            items.push(Rc::downgrade(item));
        }
    }

    /// Takes the window of that number out of every group (and windows that are no
    /// more).
    pub fn unregister_item(&mut self, id: u64) {
        for items in self.groups.values_mut() {
            items.retain(|w| w.upgrade().is_some_and(|w| w.base().id != id));
        }
    }

    /// Returns the group's controls.
    pub fn items(&self, group: &str) -> Vec<Wnd> {
        self.groups.get(group).map_or_else(Vec::new, |items| {
            items.iter().filter_map(Weak::upgrade).collect()
        })
    }

    pub fn options_post_accept(&mut self) {
        self.restart_flags = 0;
    }

    pub fn need_vid_restart(&self) -> bool {
        self.restart_flags & 1 != 0
    }

    pub fn need_system_restart(&self) -> bool {
        self.restart_flags & 8 != 0
    }
}

fn options_items(group: &str) -> Vec<Wnd> {
    with_ui(|ui| ui.options.items(group)).unwrap_or_default()
}

pub fn options_set_current_values(group: &str) {
    for w in options_items(group) {
        w.set_current_opt_value();
    }
}

pub fn options_save_backup_values(group: &str) {
    for w in options_items(group) {
        w.save_back_up_opt_value();
    }
}

pub fn options_save_values(group: &str) {
    for w in options_items(group) {
        if w.is_changed_opt_value() {
            w.save_opt_value();
        }
    }
}

pub fn options_undo_group(group: &str) {
    for w in options_items(group) {
        w.undo_opt_value();
    }
}

pub fn options_send_message_to_group(group: &str, message: &str) {
    for w in options_items(group) {
        w.on_options_message(message);
    }
}

pub fn options_is_group_changed(group: &str) -> bool {
    options_items(group)
        .iter()
        .any(|w| w.is_changed_opt_value())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mirror {
    #[default]
    None,
    Horizontal,
    Vertical,
    Both,
}

/// `CUIStaticItem`: a texture rectangle drawn at a position and size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StaticItem {
    pub additive: bool,
    pub mirror: Mirror,
    texture: String,
    texture_rect: Rect,
    texel_scale: f32,
    valid_texture_rect: bool,
}

impl StaticItem {
    /// Sets the texture: a description id ("ui_inGame2_slider") or a file
    /// ("ui\video_water_crop"), with the shader "hud\default" unless said. Returns
    /// true if it was found.
    pub fn init(&mut self, texture_name: &str, shader: &str) -> bool {
        self.additive = shader.contains("add");
        if let Some(info) = with_ui(|ui| ui.textures.find(texture_name).cloned()).flatten() {
            self.texture = info.file;
            self.texture_rect = info.rect;
            self.texel_scale = info.ng_ratio;
            self.valid_texture_rect = true;
            return true;
        }
        // Not a description id, so the name is the texture file itself, drawn whole.
        self.texture = texture_name.to_string();
        self.valid_texture_rect = false;
        self.texture_rect = Rect::default();
        self.texel_scale = 1.0;
        true
    }

    pub fn texture(&self) -> &str {
        &self.texture
    }

    pub fn texture_rect(&self) -> Rect {
        self.texture_rect
    }

    pub fn set_texture_rect(&mut self, r: Rect) {
        self.texture_rect = r;
        self.valid_texture_rect = true;
    }

    /// Returns the rectangle's size (texels), or the texture's own size when the
    /// host knows it, or 0,0.
    pub fn native_size(&self) -> Vec2 {
        if self.valid_texture_rect {
            return Vec2::new(self.texture_rect.width(), self.texture_rect.height());
        }
        if self.texture.is_empty() {
            return Vec2::default();
        }
        with_ui(|ui| {
            ui.texture_size
                .as_ref()
                .map(|texture_size| texture_size(&self.texture))
        })
        .flatten()
        .unwrap_or_default()
    }

    pub fn has_texture(&self) -> bool {
        !self.texture.is_empty()
    }

    /// Draws it. A heading isn't drawn yet, as the menu doesn't turn anything but
    /// the shniaga's wheels.
    pub fn render(&self, pos: Vec2, size: Vec2, color: Color) {
        if self.texture.is_empty() || size.x <= 0.0 || size.y <= 0.0 {
            return;
        }
        // The whole texture: the front end fills in the size (texels of 0,0,-1,-1 say
        // "all").
        let mut texels = if self.valid_texture_rect {
            let s = if self.texel_scale > 0.0 {
                self.texel_scale
            } else {
                1.0
            };
            Rect::new(
                self.texture_rect.x1 * s,
                self.texture_rect.y1 * s,
                self.texture_rect.x2 * s,
                self.texture_rect.y2 * s,
            )
        } else {
            Rect::new(0.0, 0.0, -1.0, -1.0)
        };
        if matches!(self.mirror, Mirror::Horizontal | Mirror::Both) {
            std::mem::swap(&mut texels.x1, &mut texels.x2);
        }
        if matches!(self.mirror, Mirror::Vertical | Mirror::Both) {
            std::mem::swap(&mut texels.y1, &mut texels.y2);
        }
        let quad = DrawQuad {
            texture: self.texture.clone(),
            color,
            additive: self.additive,
            texels,
            screen: Rect::new(pos.x, pos.y, pos.x + size.x, pos.y + size.y),
            ..DrawQuad::default()
        };
        with_ui(|ui| ui.add_quad(quad));
    }
}

#[derive(Clone, Debug, PartialEq)]
struct SubLine {
    text: String,
    color: Color,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Line {
    parts: Vec<SubLine>,
}

impl Line {
    fn width(&self, f: &Font) -> f32 {
        let mut w = 0.0f32;
        for s in &self.parts {
            w += f.width(&s.text);
        }
        w
    }
}

/// `CUILines`: text in a window, with alignment, colour, font, word wrap
/// (complex mode), "\n" and %c colours.
#[derive(Clone, Debug)]
pub struct TextLines {
    text: String,
    font: Option<Rc<Font>>,
    text_color: Color,
    align: TextAlign,
    v_align: VTextAlign,
    text_offset: Vec2,
    wnd_size: Vec2,
    complex_mode: bool,
    ellipsis: bool,
    password: bool,
    need_reparse: bool,
    lines: Vec<Line>,
}

impl Default for TextLines {
    fn default() -> TextLines {
        TextLines {
            text: String::new(),
            font: None,
            text_color: WHITE,
            align: TextAlign::Left,
            v_align: VTextAlign::Top,
            text_offset: Vec2::default(),
            wnd_size: Vec2::default(),
            complex_mode: false,
            ellipsis: false,
            password: false,
            need_reparse: true,
            lines: Vec::new(),
        }
    }
}

impl TextLines {
    pub fn set_text(&mut self, utf8: &str) {
        if self.text == utf8 {
            return;
        }
        self.text = utf8.to_string();
        self.need_reparse = true;
    }

    pub fn get_text(&self) -> &str {
        &self.text
    }

    pub fn set_font(&mut self, f: Option<Rc<Font>>) {
        self.font = f;
        self.need_reparse = true;
    }

    pub fn get_font(&self) -> Option<Rc<Font>> {
        self.font.clone()
    }

    pub fn set_text_color(&mut self, c: Color) {
        self.text_color = c;
    }

    pub fn get_text_color(&self) -> Color {
        self.text_color
    }

    pub fn set_text_alignment(&mut self, a: TextAlign) {
        self.align = a;
    }

    pub fn get_text_alignment(&self) -> TextAlign {
        self.align
    }

    pub fn set_v_text_alignment(&mut self, a: VTextAlign) {
        self.v_align = a;
    }

    pub fn get_v_text_alignment(&self) -> VTextAlign {
        self.v_align
    }

    pub fn set_text_complex_mode(&mut self, b: bool) {
        self.complex_mode = b;
        self.need_reparse = true;
    }

    pub fn get_text_complex_mode(&self) -> bool {
        self.complex_mode
    }

    pub fn set_ellipsis(&mut self, b: bool) {
        self.ellipsis = b;
    }

    pub fn get_ellipsis(&self) -> bool {
        self.ellipsis
    }

    pub fn set_password_mode(&mut self, b: bool) {
        self.password = b;
    }

    pub fn set_text_offset(&mut self, o: Vec2) {
        self.text_offset = o;
    }

    pub fn get_text_offset(&self) -> Vec2 {
        self.text_offset
    }

    pub fn set_wnd_size(&mut self, s: Vec2) {
        if s.x != self.wnd_size.x || s.y != self.wnd_size.y {
            self.need_reparse = true;
        }
        self.wnd_size = s;
    }

    /// "%c[a,r,g,b]" or "%c[name]" switch the colour, and "%c[default]" goes back.
    /// "\n" (the two characters) starts a new line.
    fn parse_colors(&self, text: &str) -> Vec<Line> {
        let s = to_game_bytes(text);
        let mut out = vec![Line::default()];
        let mut color = self.text_color;
        let mut current: Vec<u8> = Vec::new();
        fn flush(out: &mut [Line], current: &mut Vec<u8>, color: Color) {
            if !current.is_empty() {
                let line = out.last_mut().expect("the text has a line to add to");
                line.parts.push(SubLine {
                    text: from_game_bytes(current),
                    color,
                });
                current.clear();
            }
        }
        let mut i = 0;
        while i < s.len() {
            if s[i..].starts_with(b"%c[")
                && let Some(end) = s[i + 3..]
                    .iter()
                    .position(|&c| c == b']')
                    .map(|p| p + i + 3)
            {
                flush(&mut out, &mut current, color);
                let spec = from_game_bytes(&s[i + 3..end]);
                if spec == "default" {
                    color = self.text_color;
                } else if let Some(named) = with_ui(|ui| ui.colors.find(&spec)).flatten() {
                    color = named;
                } else {
                    let pieces: Vec<&str> = spec.split(',').collect();
                    if pieces.len() >= 4 {
                        let v: Vec<u32> = pieces[..4]
                            .iter()
                            .map(|piece| strtol(piece).0 as u32 & 0xFF)
                            .collect();
                        color = color_argb(v[0], v[1], v[2], v[3]);
                    }
                }
                i = end + 1;
                continue;
            }
            if s[i..].starts_with(b"\\n") {
                flush(&mut out, &mut current, color);
                out.push(Line::default());
                i += 2;
                continue;
            }
            if s[i] == b'\n' {
                flush(&mut out, &mut current, color);
                out.push(Line::default());
                i += 1;
                continue;
            }
            current.push(s[i]);
            i += 1;
        }
        flush(&mut out, &mut current, color);
        out
    }

    pub fn parse_text(&mut self, force: bool) {
        if !force && !self.need_reparse {
            return;
        }
        self.need_reparse = false;
        self.lines.clear();
        let Some(font) = self.font.clone() else {
            return;
        };
        let raw = self.parse_colors(&self.text);
        if !self.complex_mode {
            // One line: the whole text (new lines are still recognised).
            self.lines = raw;
            return;
        }
        // Word wrap each line to the window's width.
        let max_width = self.wnd_size.x;
        for line in &raw {
            let mut current = Line::default();
            let mut current_width = 0.0f32;
            for part in &line.parts {
                let mut start = 0;
                while start < part.text.len() {
                    // The next word, with its trailing space.
                    let end = part.text[start..]
                        .find(' ')
                        .map_or(part.text.len(), |p| p + start + 1);
                    let word = &part.text[start..end];
                    let w = font.width(word);
                    if current_width > 0.0
                        && max_width > 0.0
                        && current_width + font.width(word.strip_suffix(' ').unwrap_or(word))
                            > max_width
                    {
                        self.lines.push(std::mem::take(&mut current));
                        current_width = 0.0;
                    }
                    match current
                        .parts
                        .last_mut()
                        .filter(|last| last.color == part.color)
                    {
                        Some(last) => last.text += word,
                        None => current.parts.push(SubLine {
                            text: word.to_string(),
                            color: part.color,
                        }),
                    }
                    current_width += w;
                    start = end;
                }
            }
            self.lines.push(current);
        }
    }

    pub fn get_visible_height(&mut self) -> f32 {
        let Some(font) = self.font.clone() else {
            return 0.0;
        };
        self.parse_text(false);
        let h = font.ui_height();
        if self.complex_mode {
            h * self.lines.len().max(1) as f32
        } else {
            h
        }
    }

    pub fn get_text_width(&mut self) -> f32 {
        let Some(font) = self.font.clone() else {
            return 0.0;
        };
        self.parse_text(false);
        let mut w = 0.0f32;
        for l in &self.lines {
            w = max_f32(w, l.width(&font));
        }
        w
    }

    pub fn draw(&mut self, abs_x: f32, abs_y: f32) {
        let Some(font) = self.font.clone() else {
            return;
        };
        if self.text.is_empty() {
            return;
        }
        self.parse_text(false);
        let line_height = font.ui_height();
        let visible_height = if self.complex_mode {
            line_height * self.lines.len() as f32
        } else {
            line_height
        };
        let mut x = abs_x + self.text_offset.x;
        let mut y = abs_y + self.text_offset.y;
        match self.align {
            TextAlign::Center => x += self.wnd_size.x / 2.0,
            TextAlign::Right => x += self.wnd_size.x,
            TextAlign::Left => {}
        }
        match self.v_align {
            VTextAlign::Center => y += (self.wnd_size.y - visible_height) / 2.0,
            VTextAlign::Bottom => y += self.wnd_size.y - visible_height,
            VTextAlign::Top => {}
        }
        for line in &self.lines {
            // The line's parts in a row, with the whole line aligned around x.
            let width = line.width(&font);
            let mut px = match self.align {
                TextAlign::Center => x - width / 2.0,
                TextAlign::Right => x - width,
                TextAlign::Left => x,
            };
            for part in &line.parts {
                if self.password {
                    draw_text(
                        &font,
                        &"*".repeat(part.text.chars().count()),
                        px,
                        y,
                        part.color,
                        TextAlign::Left,
                    );
                } else {
                    draw_text(&font, &part.text, px, y, part.color, TextAlign::Left);
                }
                px += font.width(&part.text);
            }
            y += line_height;
            if !self.complex_mode {
                break;
            }
        }
    }
}

/// Draws a font's text at a point in UI units (with the font's own alignment
/// around x).
pub fn draw_text(font: &Font, utf8: &str, x: f32, y: f32, color: Color, align: TextAlign) {
    if !has_ui() || font.texture.is_empty() || utf8.is_empty() {
        return;
    }
    let width = if align == TextAlign::Left {
        0.0
    } else {
        font.width(utf8)
    };
    let mut px = match align {
        TextAlign::Center => x - width / 2.0,
        TextAlign::Right => x - width,
        TextAlign::Left => x,
    };
    let h = font.ui_height();
    with_ui(|ui| {
        font.for_each_code(utf8, |code| {
            let Some(g) = font.glyph(code) else {
                return;
            };
            let w = g.width * font.scale;
            if w > 0.0 && code != u32::from(b' ') {
                ui.add_quad(DrawQuad {
                    texture: font.texture.clone(),
                    color,
                    texels: Rect::new(g.x, g.y, g.x + g.width, g.y + font.height),
                    screen: Rect::new(px, y, px + w, y + h),
                    ..DrawQuad::default()
                });
            }
            px += w * font.interval;
        });
    });
}

/// `CUIStatic`'s data: a texture and text.
pub struct StaticData {
    pub item: RefCell<StaticItem>,
    pub text_control: RefCell<Option<TextLines>>,
    pub texture_offset: Cell<Vec2>,
    pub texture_color: Cell<Color>,
    pub stretch_texture: Cell<bool>,
    pub texture_enable: Cell<bool>,
    pub heading_enabled: Cell<bool>,
    pub const_heading: Cell<bool>,
    pub heading: Cell<f32>,
    pub hint: RefCell<String>,
}

impl Default for StaticData {
    fn default() -> StaticData {
        StaticData {
            item: RefCell::new(StaticItem::default()),
            text_control: RefCell::new(None),
            texture_offset: Cell::new(Vec2::default()),
            texture_color: Cell::new(WHITE),
            stretch_texture: Cell::new(false),
            texture_enable: Cell::new(true),
            heading_enabled: Cell::new(false),
            const_heading: Cell::new(false),
            heading: Cell::new(0.0),
            hint: RefCell::new(String::new()),
        }
    }
}

/// `CUIStatic`'s methods that are not virtual, for the windows that are
/// statics.
pub trait StaticExt: Window {
    fn st(&self) -> &StaticData {
        data::<StaticData>(self.as_window())
    }

    fn init_texture(&self, texture_name: &str) {
        self.init_texture_ex(texture_name, "hud\\default");
    }

    fn init_texture_ex(&self, texture_name: &str, shader: &str) {
        self.st().item.borrow_mut().init(texture_name, shader);
    }

    fn set_texture_rect(&self, r: Rect) {
        self.st().item.borrow_mut().set_texture_rect(r);
    }

    fn get_texture_rect(&self) -> Rect {
        self.st().item.borrow().texture_rect()
    }

    fn set_texture_color(&self, c: Color) {
        self.st().texture_color.set(c);
    }

    fn get_texture_color(&self) -> Color {
        self.st().texture_color.get()
    }

    fn set_stretch_texture(&self, b: bool) {
        self.st().stretch_texture.set(b);
    }

    fn get_stretch_texture(&self) -> bool {
        self.st().stretch_texture.get()
    }

    fn set_texture_offset(&self, x: f32, y: f32) {
        self.st().texture_offset.set(Vec2::new(x, y));
    }

    fn texture_on(&self) {
        self.st().texture_enable.set(true);
    }

    fn texture_off(&self) {
        self.st().texture_enable.set(false);
    }

    /// `TextItemControl`: returns what `f` makes of the static's text, which is
    /// made if it has none yet. `f` must not call into a window.
    fn with_text<R>(&self, f: impl FnOnce(&mut TextLines) -> R) -> R
    where
        Self: Sized,
    {
        with_text_of(self.as_window(), f)
    }

    fn has_text_control(&self) -> bool {
        self.st().text_control.borrow().is_some()
    }

    fn set_text(&self, utf8: &str) {
        with_text_of(self.as_window(), |t| t.set_text(utf8));
    }

    /// Sets the text, translated.
    fn set_text_st(&self, string_id: &str) {
        let text =
            with_ui(|ui| ui.strings.translate(string_id)).unwrap_or_else(|| string_id.to_string());
        self.set_text(&text);
    }

    fn get_text(&self) -> String {
        self.st()
            .text_control
            .borrow()
            .as_ref()
            .map_or_else(String::new, |t| t.get_text().to_string())
    }

    fn set_font(&self, f: Option<Rc<Font>>) {
        with_text_of(self.as_window(), |t| t.set_font(f));
    }

    fn get_font(&self) -> Option<Rc<Font>> {
        self.st()
            .text_control
            .borrow()
            .as_ref()
            .and_then(|t| t.get_font())
    }

    fn set_text_color(&self, c: Color) {
        with_text_of(self.as_window(), |t| t.set_text_color(c));
    }

    fn get_text_color(&self) -> Color {
        self.st()
            .text_control
            .borrow()
            .as_ref()
            .map_or(WHITE, |t| t.get_text_color())
    }

    fn set_text_alignment(&self, a: TextAlign) {
        with_text_of(self.as_window(), |t| t.set_text_alignment(a));
    }

    fn set_v_text_alignment(&self, a: VTextAlign) {
        with_text_of(self.as_window(), |t| t.set_v_text_alignment(a));
    }

    fn set_text_complex_mode(&self, b: bool) {
        with_text_of(self.as_window(), |t| t.set_text_complex_mode(b));
    }

    fn set_text_offset(&self, x: f32, y: f32) {
        with_text_of(self.as_window(), |t| t.set_text_offset(Vec2::new(x, y)));
    }

    fn set_ellipsis(&self, b: bool) {
        with_text_of(self.as_window(), |t| t.set_ellipsis(b));
    }

    fn adjust_height_to_text(&self) {
        let height = self
            .st()
            .text_control
            .borrow_mut()
            .as_mut()
            .map(|t| t.get_visible_height());
        if let Some(height) = height {
            self.set_height(height);
        }
    }

    fn adjust_width_to_text(&self) {
        let width = self
            .st()
            .text_control
            .borrow_mut()
            .as_mut()
            .map(|t| t.get_text_width());
        if let Some(width) = width {
            self.set_width(width);
        }
    }

    fn set_heading(&self, radians: f32) {
        self.st().heading.set(radians);
    }

    fn enable_heading(&self, b: bool) {
        self.st().heading_enabled.set(b);
    }

    fn set_const_heading(&self, b: bool) {
        self.st().const_heading.set(b);
    }

    fn set_hint(&self, h: &str) {
        *self.st().hint.borrow_mut() = h.to_string();
    }
}

impl<T: Window + ?Sized> StaticExt for T {}

/// `TextItemControl` for a window that may not be sized: see
/// [`StaticExt::with_text`].
pub fn with_text_of<R>(this: &dyn Window, f: impl FnOnce(&mut TextLines) -> R) -> R {
    let st = data::<StaticData>(this);
    let mut control = st.text_control.borrow_mut();
    let text = control.get_or_insert_with(|| {
        let mut text = TextLines::default();
        text.set_font(with_ui(|ui| ui.fonts.default_font().cloned()).flatten());
        text.set_wnd_size(this.get_wnd_size());
        text
    });
    f(text)
}

pub fn static_draw(this: &dyn Window) {
    this.draw_texture();
    window_draw(this);
    this.draw_text();
}

pub fn static_draw_texture(this: &dyn Window) {
    let Some(st) = try_data::<StaticData>(this) else {
        return;
    };
    if !st.texture_enable.get() || !st.item.borrow().has_texture() {
        return;
    }
    let r = this.get_absolute_rect();
    let offset = st.texture_offset.get();
    let pos = Vec2::new(r.x1 + offset.x, r.y1 + offset.y);
    let size = if st.stretch_texture.get() {
        this.get_wnd_size()
    } else {
        let size = st.item.borrow().native_size();
        if size.x <= 0.0 || size.y <= 0.0 {
            this.get_wnd_size()
        } else {
            size
        }
    };
    st.item.borrow().render(pos, size, st.texture_color.get());
}

pub fn static_draw_text(this: &dyn Window) {
    let Some(st) = try_data::<StaticData>(this) else {
        return;
    };
    let r = this.get_absolute_rect();
    let size = this.get_wnd_size();
    if let Some(text) = st.text_control.borrow_mut().as_mut() {
        text.set_wnd_size(size);
        text.draw(r.x1, r.y1);
    }
}

window_type! {
    /// `CUIStatic`: a window with a texture and text.
    pub struct Static { st: StaticData }
    draw => static_draw,
}

impl Static {
    pub fn new(window_name: &str) -> Rc<Static> {
        make(Static {
            base: WindowBase::new(window_name),
            st: StaticData::default(),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonState {
    #[default]
    Normal,
    Pushed,
    Up,
}

/// `CUIButton`'s data.
#[derive(Default)]
pub struct ButtonData {
    pub button_state: Cell<ButtonState>,
    pub is_switch: Cell<bool>,
    pub accelerators: RefCell<Vec<i32>>,
    pub button_hint: RefCell<String>,
}

/// `CUIButton`'s methods that are not virtual, for the windows that are
/// buttons.
pub trait ButtonExt: Window {
    fn btn(&self) -> &ButtonData {
        data::<ButtonData>(self.as_window())
    }

    fn get_button_state(&self) -> ButtonState {
        self.btn().button_state.get()
    }

    fn set_button_state(&self, s: ButtonState) {
        self.btn().button_state.set(s);
    }

    fn set_switch(&self, b: bool) {
        self.btn().is_switch.set(b);
    }

    /// Adds a key (a DIK code) that clicks the button.
    fn add_accelerator(&self, dik: i32) {
        if dik > 0 {
            self.btn().accelerators.borrow_mut().push(dik);
        }
    }

    /// The button's `SetHint` (which hides the static's).
    fn set_button_hint(&self, h: &str) {
        *self.btn().button_hint.borrow_mut() = h.to_string();
    }
}

impl<T: Window + ?Sized> ButtonExt for T {}

/// Does what `CUIButton`'s constructor does to the static it is.
pub fn button_construct(this: &dyn Window) {
    this.set_text_alignment(TextAlign::Center);
    this.set_v_text_alignment(VTextAlign::Center);
    this.set_text_complex_mode(false);
}

pub fn button_on_mouse_action(this: &dyn Window, x: f32, y: f32, mouse_action: i32) -> bool {
    if window_on_mouse_action(this, x, y, mouse_action) {
        return true;
    }
    let btn = data::<ButtonData>(this);
    match btn.button_state.get() {
        ButtonState::Normal => {
            if mouse_action == msg::WINDOW_LBUTTON_DOWN
                || mouse_action == msg::WINDOW_LBUTTON_DB_CLICK
            {
                btn.button_state.set(ButtonState::Pushed);
                this.notify(msg::BUTTON_DOWN);
                return true;
            }
        }
        ButtonState::Pushed => {
            if mouse_action == msg::WINDOW_LBUTTON_UP {
                if this.cursor_over_window() {
                    this.on_click();
                }
                if !btn.is_switch.get() {
                    btn.button_state.set(ButtonState::Normal);
                }
                return true;
            }
            if mouse_action == msg::WINDOW_MOUSE_MOVE
                && !this.cursor_over_window()
                && !btn.is_switch.get()
            {
                btn.button_state.set(ButtonState::Up);
            }
        }
        ButtonState::Up => {
            if mouse_action == msg::WINDOW_MOUSE_MOVE && this.cursor_over_window() {
                btn.button_state.set(ButtonState::Pushed);
            } else if mouse_action == msg::WINDOW_LBUTTON_UP {
                btn.button_state.set(ButtonState::Normal);
            }
        }
    }
    false
}

pub fn button_on_keyboard_action(this: &dyn Window, dik: i32, keyboard_action: i32) -> bool {
    if window_on_keyboard_action(this, dik, keyboard_action) {
        return true;
    }
    if keyboard_action == msg::WINDOW_KEY_PRESSED
        && data::<ButtonData>(this)
            .accelerators
            .borrow()
            .contains(&dik)
    {
        this.on_click();
        return true;
    }
    false
}

pub fn button_on_focus_lost(this: &dyn Window) {
    window_on_focus_lost(this);
    let btn = data::<ButtonData>(this);
    if btn.button_state.get() == ButtonState::Pushed
        && with_ui(|ui| ui.mouse_down[MOUSE_1 as usize]).unwrap_or(false)
        && !btn.is_switch.get()
    {
        btn.button_state.set(ButtonState::Normal);
    }
}

pub fn button_on_click(this: &dyn Window) {
    this.notify(msg::BUTTON_CLICKED);
}

pub fn button_draw_texture(this: &dyn Window) {
    // Shifted a pixel while pushed.
    if data::<ButtonData>(this).button_state.get() == ButtonState::Pushed {
        let st = data::<StaticData>(this);
        let offset = st.texture_offset.get();
        st.texture_offset
            .set(Vec2::new(offset.x + 1.0, offset.y + 1.0));
        static_draw_texture(this);
        let offset = st.texture_offset.get();
        st.texture_offset
            .set(Vec2::new(offset.x - 1.0, offset.y - 1.0));
    } else {
        static_draw_texture(this);
    }
}

window_type! {
    /// `CUIButton`: a static that clicks (`BUTTON_CLICKED`) when pressed and
    /// released over it.
    pub struct Button { st: StaticData, btn: ButtonData }
    draw => static_draw,
    on_mouse_action => button_on_mouse_action,
    on_keyboard_action => button_on_keyboard_action,
    on_focus_lost => button_on_focus_lost,
    draw_texture => button_draw_texture,
}

impl Button {
    pub fn new(window_name: &str) -> Rc<Button> {
        let button = make(Button {
            base: WindowBase::new(window_name),
            st: StaticData::default(),
            btn: ButtonData::default(),
        });
        button_construct(&*button);
        button
    }
}

/// `CUI3tButton`'s states: enabled, disabled, highlighted and touched.
pub const S_ENABLED: usize = 0;
pub const S_DISABLED: usize = 1;
pub const S_HIGHLIGHTED: usize = 2;
pub const S_TOUCHED: usize = 3;

/// `CUI3tButton`'s data.
pub struct Button3tData {
    pub states: RefCell<[StaticItem; 4]>,
    pub has_state: Cell<[bool; 4]>,
    pub state_text_color: Cell<[Color; 4]>,
    pub use_state_text_color: Cell<[bool; 4]>,
    pub current: Cell<usize>,
    pub frame_mode: Cell<bool>,
    pub vertical: Cell<bool>,
    /// "sound_h".
    pub sound_hover: RefCell<String>,
    /// "sound_t".
    pub sound_click: RefCell<String>,
}

impl Default for Button3tData {
    fn default() -> Button3tData {
        Button3tData {
            states: RefCell::new(Default::default()),
            has_state: Cell::new([false; 4]),
            state_text_color: Cell::new([WHITE, 0xFFAA_AAAA, WHITE, WHITE]),
            use_state_text_color: Cell::new([true, true, false, false]),
            current: Cell::new(S_ENABLED),
            frame_mode: Cell::new(false),
            vertical: Cell::new(false),
            sound_hover: RefCell::new(String::new()),
            sound_click: RefCell::new(String::new()),
        }
    }
}

/// `CUI3tButton`'s methods that are not virtual, for the windows that are such
/// buttons.
pub trait Button3tExt: Window {
    fn b3(&self) -> &Button3tData {
        data::<Button3tData>(self.as_window())
    }

    /// `CUI3tButton::InitTexture` (which hides the static's): the four textures
    /// from a base name ("ui_inGame2_Mp_bigbuttone" + "_e" ...).
    fn init_3t_texture(&self, base_name: &str) {
        self.init_state_texture(S_ENABLED, &format!("{base_name}_e"));
        self.init_state_texture(S_DISABLED, &format!("{base_name}_d"));
        self.init_state_texture(S_TOUCHED, &format!("{base_name}_t"));
        self.init_state_texture(S_HIGHLIGHTED, &format!("{base_name}_h"));
    }

    /// Only description ids count, and a missing state falls back to the enabled
    /// one.
    fn init_state_texture(&self, state: usize, texture_name: &str) {
        if with_ui(|ui| ui.textures.find(texture_name).is_some()).unwrap_or(false)
            || state == S_ENABLED
        {
            let b3 = self.b3();
            b3.states.borrow_mut()[state].init(texture_name, "hud\\default");
            let mut has = b3.has_state.get();
            has[state] = true;
            b3.has_state.set(has);
        }
    }

    fn set_state_text_color(&self, state: usize, c: Color) {
        let b3 = self.b3();
        let mut colors = b3.state_text_color.get();
        colors[state] = c;
        b3.state_text_color.set(colors);
        let mut uses = b3.use_state_text_color.get();
        uses[state] = true;
        b3.use_state_text_color.set(uses);
    }

    fn set_frame_mode(&self, b: bool) {
        self.b3().frame_mode.set(b);
    }

    fn set_vertical(&self, b: bool) {
        self.b3().vertical.set(b);
    }

    fn set_sound_hover(&self, sound: &str) {
        *self.b3().sound_hover.borrow_mut() = sound.to_string();
    }

    fn set_sound_click(&self, sound: &str) {
        *self.b3().sound_click.borrow_mut() = sound.to_string();
    }
}

impl<T: Window + ?Sized> Button3tExt for T {}

pub fn button3t_update(this: &dyn Window) {
    window_update(this);
    let b3 = data::<Button3tData>(this);
    let current = if !this.is_enabled() {
        S_DISABLED
    } else if this.get_button_state() == ButtonState::Pushed {
        S_TOUCHED
    } else if this.cursor_over_window() {
        S_HIGHLIGHTED
    } else {
        S_ENABLED
    };
    b3.current.set(current);
    if let Some(text) = this.st().text_control.borrow_mut().as_mut() {
        let color_state = if b3.use_state_text_color.get()[current] {
            current
        } else {
            S_ENABLED
        };
        text.set_text_color(b3.state_text_color.get()[color_state]);
    }
}

/// Returns the state whose texture is drawn: the current one, or the enabled
/// one when it has none.
fn button3t_drawn_state(b3: &Button3tData) -> Option<usize> {
    let has = b3.has_state.get();
    let s = if has[b3.current.get()] {
        b3.current.get()
    } else {
        S_ENABLED
    };
    has[s].then_some(s)
}

pub fn button3t_draw_texture(this: &dyn Window) {
    let b3 = data::<Button3tData>(this);
    let Some(s) = button3t_drawn_state(b3) else {
        return;
    };
    let r = this.get_absolute_rect();
    b3.states.borrow()[s].render(
        Vec2::new(r.x1, r.y1),
        this.get_wnd_size(),
        this.get_texture_color(),
    );
}

fn play_ui_sound(sound: &str) {
    if !sound.is_empty() {
        with_ui(|ui| {
            if let Some(play_sound) = &ui.play_sound {
                play_sound(sound);
            }
        });
    }
}

pub fn button3t_on_focus_receive(this: &dyn Window) {
    window_on_focus_receive(this);
    let sound = data::<Button3tData>(this).sound_hover.borrow().clone();
    play_ui_sound(&sound);
}

pub fn button3t_on_click(this: &dyn Window) {
    let sound = data::<Button3tData>(this).sound_click.borrow().clone();
    play_ui_sound(&sound);
    button_on_click(this);
}

window_type! {
    /// `CUI3tButton`: a button with a texture per state (_e enabled, _h
    /// highlighted, _t touched and _d disabled).
    pub struct Button3t { st: StaticData, btn: ButtonData, b3: Button3tData }
    draw => static_draw,
    on_mouse_action => button_on_mouse_action,
    on_keyboard_action => button_on_keyboard_action,
    on_focus_lost => button_on_focus_lost,
    update => button3t_update,
    draw_texture => button3t_draw_texture,
    on_focus_receive => button3t_on_focus_receive,
    on_click => button3t_on_click,
}

impl Button3t {
    pub fn new(window_name: &str) -> Rc<Button3t> {
        let button = make(Button3t {
            base: WindowBase::new(window_name),
            st: StaticData::default(),
            btn: ButtonData::default(),
            b3: Button3tData::default(),
        });
        button_construct(&*button);
        button
    }
}

/// `CUICheckButton`'s data.
#[derive(Default)]
pub struct CheckButtonData {
    depend_control: RefCell<Option<WeakWnd>>,
    pub backup_check: Cell<bool>,
}

/// `CUICheckButton`'s methods that are not virtual, for the windows that are
/// check buttons.
pub trait CheckButtonExt: Window {
    /// Sets up the box, whose texture is "ui_checker" unless said.
    fn init_check_button(&self, texture_name: &str) {
        self.init_3t_texture(texture_name);
        // The text starts after the box.
        let box_size = self.b3().states.borrow()[S_ENABLED].native_size();
        self.set_text_offset(box_size.x + 2.0, 0.0);
    }

    fn get_check(&self) -> bool {
        self.get_button_state() == ButtonState::Pushed
    }

    fn set_check(&self, check: bool) {
        self.set_button_state(if check {
            ButtonState::Pushed
        } else {
            ButtonState::Normal
        });
    }

    /// Sets the control that is enabled while the box is checked.
    fn set_depend_control(&self, w: Option<&dyn Window>) {
        *data::<CheckButtonData>(self.as_window())
            .depend_control
            .borrow_mut() = w.map(|w| Rc::downgrade(&w.rc()));
    }
}

impl<T: Window + ?Sized> CheckButtonExt for T {}

/// Does what `CUICheckButton`'s constructor does to the button it is.
pub fn check_button_construct(this: &dyn Window) {
    this.set_switch(true);
    this.set_text_alignment(TextAlign::Left);
}

pub fn check_button_on_mouse_down(this: &dyn Window, mouse_button: i32) -> bool {
    if mouse_button != MOUSE_1 {
        return false;
    }
    this.set_check(!this.get_check());
    if let Some(target) = this.get_message_target() {
        target.send_message(
            Some(this),
            if this.get_check() {
                msg::CHECK_BUTTON_SET
            } else {
                msg::CHECK_BUTTON_RESET
            },
            None,
        );
        target.send_message(Some(this), msg::BUTTON_CLICKED, None);
    }
    true
}

pub fn check_button_update(this: &dyn Window) {
    button3t_update(this);
    if let Some(depend) = upgrade(&data::<CheckButtonData>(this).depend_control) {
        depend.enable(this.get_check());
    }
}

/// Draws the box at its own size, not stretched to the whole control.
pub fn check_button_draw_texture(this: &dyn Window) {
    let b3 = data::<Button3tData>(this);
    let Some(s) = button3t_drawn_state(b3) else {
        return;
    };
    let r = this.get_absolute_rect();
    let wnd_size = this.get_wnd_size();
    let mut size = b3.states.borrow()[s].native_size();
    if size.x <= 0.0 {
        size = Vec2::new(wnd_size.y, wnd_size.y);
    }
    b3.states.borrow()[s].render(
        Vec2::new(r.x1, r.y1 + (wnd_size.y - size.y) / 2.0),
        size,
        this.get_texture_color(),
    );
}

pub fn check_button_set_current_opt_value(this: &dyn Window) {
    this.set_check(this.get_opt_bool_value());
}

pub fn check_button_save_back_up_opt_value(this: &dyn Window) {
    data::<CheckButtonData>(this)
        .backup_check
        .set(this.get_check());
}

pub fn check_button_save_opt_value(this: &dyn Window) {
    this.save_opt_string_value(if this.get_check() { "1" } else { "0" });
}

pub fn check_button_undo_opt_value(this: &dyn Window) {
    this.set_check(data::<CheckButtonData>(this).backup_check.get());
}

pub fn check_button_is_changed_opt_value(this: &dyn Window) -> bool {
    data::<CheckButtonData>(this).backup_check.get() != this.get_check()
}

window_type! {
    /// `CUICheckButton`: a switch 3t button with the text beside the box
    /// (`CHECK_BUTTON_SET` and `RESET`). It is not the button's state machine: a
    /// click toggles at once.
    pub struct CheckButton { st: StaticData, btn: ButtonData, b3: Button3tData, check: CheckButtonData }
    draw => static_draw,
    on_keyboard_action => button_on_keyboard_action,
    on_focus_lost => button_on_focus_lost,
    on_focus_receive => button3t_on_focus_receive,
    on_click => button3t_on_click,
    on_mouse_down => check_button_on_mouse_down,
    update => check_button_update,
    draw_texture => check_button_draw_texture,
    set_current_opt_value => check_button_set_current_opt_value,
    save_back_up_opt_value => check_button_save_back_up_opt_value,
    save_opt_value => check_button_save_opt_value,
    undo_opt_value => check_button_undo_opt_value,
    is_changed_opt_value => check_button_is_changed_opt_value,
}

impl CheckButton {
    pub fn new(window_name: &str) -> Rc<CheckButton> {
        let button = make(CheckButton {
            base: WindowBase::new(window_name),
            st: StaticData::default(),
            btn: ButtonData::default(),
            b3: Button3tData::default(),
            check: CheckButtonData::default(),
        });
        button_construct(&*button);
        check_button_construct(&*button);
        button
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::Console;
    use crate::ui::core::{Context, FileSystem, UiRef, load_ui};

    pub struct LogData {
        log: RefCell<Vec<String>>,
        callbacks: WndCallback,
    }

    fn log_send_message(
        this: &dyn Window,
        sender: Option<&dyn Window>,
        msg: i32,
        data: Option<&dyn Any>,
    ) {
        let log = super::data::<LogData>(this);
        log.log.borrow_mut().push(format!(
            "{} {}",
            sender.map_or_else(String::new, |s| s.window_name()),
            msg
        ));
        log.callbacks.on_event(sender, msg, data);
        window_send_message(this, sender, msg, data);
    }

    window_type! {
        pub struct LogWindow { log: LogData }
        send_message => log_send_message,
    }

    /// Makes a context with a font (every glyph 8 wide and 16 high), three textures
    /// and a colour.
    fn test_ui() -> UiRef {
        let mut table = String::from("[symbol_coords]\nheight = 16\n");
        for c in 32..128 {
            table += &format!("{} = {}, 0, {}, 16\n", c, (c - 32) * 8, (c - 32) * 8 + 8);
        }
        let fs = FileSystem {
            read: Rc::new(move |path: &str| {
                match path {
                "configs/fonts.ltx" => Some("[ui_font_letterica16_russian]\ntexture = ui\\font\n".to_string()),
                "textures/ui/font.ini" => Some(table.clone()),
                "configs/ui/textures_descr/t.xml" => Some(
                    "<w><file name=\"ui\\atlas\"><texture id=\"btn_e\" x=\"0\" y=\"0\" width=\"40\" height=\"20\"/><texture id=\"btn_t\" x=\"40\" y=\"0\" width=\"40\" height=\"20\"/><texture id=\"chk_e\" x=\"0\" y=\"20\" width=\"16\" height=\"16\"/></file></w>".to_string(),
                ),
                "configs/ui/color_defs.xml" => Some("<colors><color name=\"red\" r=\"255\" g=\"0\" b=\"0\"/></colors>".to_string()),
                _ => None,
            }
            }),
            list: Rc::new(|folder: &str, _| {
                if folder == "configs/ui/textures_descr" {
                    vec!["t.xml".to_string()]
                } else {
                    Vec::new()
                }
            }),
        };
        let ctx = Context::new_shared();
        load_ui(&ctx, &fs, 1024.0, 768.0);
        ctx
    }

    fn root() -> Rc<LogWindow> {
        let root = make(LogWindow {
            base: WindowBase::new("root"),
            log: LogData {
                log: RefCell::new(Vec::new()),
                callbacks: WndCallback::default(),
            },
        });
        root.set_wnd_rect(Rect::new(0.0, 0.0, 1024.0, 768.0));
        root
    }

    fn move_to(ctx: &UiRef, root: &dyn Window, x: f32, y: f32) {
        ctx.borrow_mut().cursor = Vec2::new(x, y);
        root.on_mouse_action(x, y, msg::WINDOW_MOUSE_MOVE);
        root.update();
    }

    #[test]
    fn the_tree() {
        let _ctx = test_ui();
        let root = root();
        let panel: Wnd = PlainWindow::new("panel");
        panel.set_wnd_rect(Rect::new(100.0, 50.0, 300.0, 250.0));
        let label: Wnd = Static::new("label");
        label.set_wnd_rect(Rect::new(10.0, 20.0, 110.0, 40.0));
        label.set_auto_delete(true);
        root.attach_child(&panel);
        root.attach_child(&panel);
        panel.attach_child(&label);
        assert!(
            root.children().len() == 1
                && root.is_child(&*panel)
                && label.get_parent().is_some_and(|p| p.is(&*panel)),
            "a child is attached once and knows its parent"
        );
        assert_eq!(
            label.get_absolute_rect(),
            Rect::new(110.0, 70.0, 210.0, 90.0),
            "a window's place is within its parent's"
        );
        assert!(
            root.find_child("label").is_some_and(|w| w.is(&*label))
                && root.find_child("nope").is_none()
        );
        label.set_alignment(Alignment::Center);
        assert_eq!(
            label.get_wnd_rect(),
            Rect::new(-40.0, 10.0, 60.0, 30.0),
            "a centred window is placed by its middle"
        );
        label.set_alignment(Alignment::None);

        let inner: Wnd = PlainWindow::new("inner");
        label.attach_child(&inner);
        panel.set_capture(Some(&*label), true);
        assert!(
            root.mouse_capturer().is_some_and(|w| w.is(&*panel))
                && panel.mouse_capturer().is_some_and(|w| w.is(&*label)),
            "a capture is routed down from the root"
        );
        panel.detach_child(&*label);
        assert!(
            panel.children().is_empty()
                && panel.mouse_capturer().is_none()
                && label.get_parent().is_none()
                && label.children().is_empty()
                && inner.get_parent().is_none(),
            "a detached auto-delete child is destroyed: it lets its own children go"
        );
        window_destroy(&*panel);
        assert!(
            root.children().is_empty() && panel.get_parent().is_none(),
            "a destroyed window leaves its parent"
        );
    }

    #[test]
    fn buttons() {
        let ctx = test_ui();
        let root = root();
        let button = Button3t::new("ok");
        button.set_wnd_rect(Rect::new(100.0, 100.0, 180.0, 130.0));
        button.init_3t_texture("btn");
        button.set_text("OK");
        button.add_accelerator(0x1C);
        button.set_sound_click("ui\\click");
        let as_window: Wnd = button.clone();
        root.attach_child(&as_window);
        let sounds = Rc::new(RefCell::new(Vec::new()));
        let heard = sounds.clone();
        ctx.borrow_mut().play_sound = Some(Box::new(move |sound: &str| {
            heard.borrow_mut().push(sound.to_string())
        }));
        let clicks = Rc::new(Cell::new(0));
        let counted = clicks.clone();
        root.log.callbacks.add_callback(
            Some(&*button),
            msg::BUTTON_CLICKED,
            Some(Rc::new(
                move |_: Option<&dyn Window>, _: Option<&dyn Any>| counted.set(counted.get() + 1),
            )),
        );

        move_to(&ctx, &*root, 120.0, 110.0);
        assert!(
            button.cursor_over_window()
                && button.b3.current.get() == S_HIGHLIGHTED
                && root.log.log.borrow().last().unwrap()
                    == &format!("ok {}", msg::WINDOW_FOCUS_RECEIVED),
            "the cursor over a button highlights it"
        );
        assert!(
            root.on_mouse_action(120.0, 110.0, msg::WINDOW_LBUTTON_DOWN)
                && button.get_button_state() == ButtonState::Pushed
        );
        root.update();
        ctx.borrow_mut().draw.clear();
        root.draw();
        {
            let ui = ctx.borrow();
            let quads = &ui.draw.quads;
            assert!(
                quads[0].texture == "ui\\atlas"
                    && quads[0].texels == Rect::new(40.0, 0.0, 80.0, 20.0)
                    && quads[0].screen == Rect::new(100.0, 100.0, 180.0, 130.0),
                "a pushed button draws its touched texture over its whole rectangle"
            );
            // "OK": two glyphs 8 wide, centred in 80 by 30.
            assert!(
                quads.len() == 3
                    && quads[1].texture == "ui\\font"
                    && quads[1].screen == Rect::new(132.0, 107.0, 140.0, 123.0)
                    && quads[2].screen.x1 == 140.0,
                "a button's text is drawn in its middle, glyph by glyph"
            );
        }
        assert!(
            root.on_mouse_action(120.0, 110.0, msg::WINDOW_LBUTTON_UP)
                && clicks.get() == 1
                && button.get_button_state() == ButtonState::Normal
                && *sounds.borrow() == ["ui\\click"],
            "released over it, the button clicks"
        );
        assert!(
            root.on_keyboard_action(0x1C, msg::WINDOW_KEY_PRESSED)
                && clicks.get() == 2
                && !root.on_keyboard_action(0x39, msg::WINDOW_KEY_PRESSED),
            "its accelerator clicks it"
        );

        root.on_mouse_action(120.0, 110.0, msg::WINDOW_LBUTTON_DOWN);
        move_to(&ctx, &*root, 500.0, 500.0);
        assert!(!button.cursor_over_window(), "the cursor leaves");
        root.on_mouse_action(500.0, 500.0, msg::WINDOW_LBUTTON_UP);
        assert!(
            clicks.get() == 2,
            "released off it, the button doesn't click"
        );

        // Two presses within a quarter of a second are a double click.
        let plain: Wnd = PlainWindow::new("plain");
        plain.set_wnd_rect(Rect::new(300.0, 300.0, 400.0, 400.0));
        root.attach_child(&plain);
        ctx.borrow_mut().time_ms = 1000;
        root.on_mouse_action(350.0, 350.0, msg::WINDOW_LBUTTON_DOWN);
        ctx.borrow_mut().time_ms = 1100;
        root.on_mouse_action(350.0, 350.0, msg::WINDOW_LBUTTON_DOWN);
        assert!(
            root.log
                .log
                .borrow()
                .contains(&format!("plain {}", msg::WINDOW_LBUTTON_DB_CLICK)),
            "a double click is told to the message target"
        );
        assert!(root.get_current_mouse_handler().is(&*plain));
    }

    #[test]
    fn check_buttons_and_options() {
        let ctx = test_ui();
        let console = Rc::new(RefCell::new(Console::new()));
        console.borrow_mut().register_bool("opt_sound", true);
        ctx.borrow_mut().console = Some(console.clone());
        let root = root();
        let check = CheckButton::new("check");
        check.set_wnd_rect(Rect::new(10.0, 10.0, 110.0, 30.0));
        check.init_check_button("chk");
        check.assign_option_props("opt_sound", "sound");
        let depend: Wnd = PlainWindow::new("depend");
        check.set_depend_control(Some(&*depend));
        let as_window: Wnd = check.clone();
        root.attach_child(&as_window);

        options_set_current_values("sound");
        options_save_backup_values("sound");
        assert!(
            check.get_check() && !options_is_group_changed("sound"),
            "the control shows the console's value"
        );
        assert!(
            root.on_mouse_action(20.0, 20.0, msg::WINDOW_LBUTTON_DOWN) && !check.get_check(),
            "a click toggles the box at once"
        );
        assert!(root.log.log.borrow().ends_with(&[
            format!("check {}", msg::CHECK_BUTTON_RESET),
            format!("check {}", msg::BUTTON_CLICKED)
        ]));
        root.update();
        assert!(
            !depend.is_enabled() && options_is_group_changed("sound"),
            "the dependent control follows the box"
        );
        options_save_values("sound");
        assert!(
            !console.borrow().get_bool("opt_sound"),
            "saving writes the changed value to the console"
        );
        options_undo_group("sound");
        assert!(check.get_check(), "undoing puts the kept value back");
        ctx.borrow_mut().draw.clear();
        root.draw();
        assert!(
            ctx.borrow().draw.quads[0].screen == Rect::new(10.0, 12.0, 26.0, 28.0),
            "the box is drawn at its own size, in the middle of the control's height"
        );
        window_destroy(&*check);
        assert!(
            ctx.borrow().options.items("sound").is_empty(),
            "a destroyed control leaves the options"
        );
    }

    #[test]
    fn text() {
        let ctx = test_ui();
        let label = Static::new("label");
        label.set_wnd_rect(Rect::new(0.0, 0.0, 80.0, 100.0));
        label.set_text("one two %c[red]three four\\nfive");
        assert!(
            label.with_text(|t| t.get_visible_height()) == 16.0
                && label.with_text(|t| t.get_text_width()) == 8.0 * 18.0,
            "plain text is one line for its height, the widest line for its width"
        );
        label.set_text_complex_mode(true);
        // 80 wide: "one two " / "three four" (just fits) / "five".
        assert_eq!(
            label.with_text(|t| t.get_visible_height()),
            48.0,
            "complex text wraps at the window's width"
        );
        label.adjust_height_to_text();
        assert_eq!(label.get_height(), 48.0);
        label.draw();
        let ui = ctx.borrow();
        let reds = ui
            .draw
            .quads
            .iter()
            .filter(|q| q.color == 0xFFFF_0000)
            .count();
        assert!(
            ui.draw.quads.len() == 19
                && reds == 13
                && ui.draw.quads[6].screen == Rect::new(0.0, 16.0, 8.0, 32.0),
            "a colour runs from its %c to the end, over the lines"
        );
    }
}
