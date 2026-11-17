//! The main menu. The port of `Converter/NoolithData/src/Ui/UiMainMenu.cpp`
//! (OpenXRay xrGame/MainMenu and xrGame/ui/UIMMShniaga): the sliding list of
//! entries with its magnifier (`CUIMMShniaga`), and the menu itself
//! (`CMainMenu`), a dialog holder whose start dialog is the scripts'
//! `main_menu` class, active until "main_menu off".

use crate::cpp::{max_f32, to_u32};
use crate::ui::controls::*;
use crate::ui::core::{with_ui, Vec2};
use crate::ui::dialog::*;
use crate::ui::window::*;
use crate::ui::xml::XmlReader;
use crate::ui::xml_init;
use crate::window_type;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::f32::consts::PI;
use std::rc::Rc;

const DIK_UP: i32 = 0xC8;
const DIK_DOWN: i32 = 0xD0;
const DIK_RETURN: i32 = 0x1C;
const DIK_NUMPADENTER: i32 = 0x9C;
const DIK_ESCAPE: i32 = 0x01;

/// What the shniaga asks about the game's state to pick its entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuGameState {
    /// True when a level is running (Return to game, Save).
    pub level_loaded: bool,
    /// True when, in a level, the actor lives.
    pub actor_alive: bool,
    pub single_player: bool,
    /// True when a last saved game exists (`menu_main_last_save`).
    pub last_save_valid: bool,
}

impl Default for MenuGameState {
    fn default() -> MenuGameState {
        MenuGameState {
            level_loaded: false,
            actor_alive: true,
            single_player: true,
            last_save_valid: false,
        }
    }
}

// ---- MMShniaga ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageId {
    Main = 0,
    NewGame = 1,
    NewNetworkGame = 2,
    None = 3,
}

/// Says whether an action (such as "kQUIT") is bound to a key (a DIK code).
pub type IsBindedFn = Rc<dyn Fn(&str, i32) -> bool>;

/// `CUIMMShniaga`'s data.
pub struct ShniagaData {
    /// The menu music ("music\menu") and the wheel sounds, for the host to play.
    pub music: RefCell<Vec<String>>,
    pub random_music: Cell<bool>,
    pub wheel_sound: RefCell<String>,
    pub wheel_click: RefCell<String>,
    /// Keys: quit (back) and the UI move and accept actions, from the host's
    /// bindings.
    pub is_binded: RefCell<Option<IsBindedFn>>,
    view: Wnd,
    shniaga: Wnd,
    magnifier: Wnd,
    anims: [RefCell<Option<Wnd>>; 2],
    gratings: [RefCell<Option<Wnd>>; 2],
    buttons: RefCell<Vec<Wnd>>,
    buttons_new: RefCell<Vec<Wnd>>,
    buttons_new_network: RefCell<Vec<Wnd>>,
    page: Cell<PageId>,
    selected: RefCell<Option<Wnd>>,
    selected_index: Cell<i32>,
    mag_pos: Cell<f32>,
    offset: Cell<f32>,
    origin: Cell<f32>,
    destination: Cell<f32>,
    start_time: Cell<u32>,
    run_time: Cell<u32>,
    moving_stopped: Cell<bool>,
    sound_finalized: Cell<bool>,
    magnifier_visible: Cell<bool>,
}

impl ShniagaData {
    fn new() -> ShniagaData {
        ShniagaData {
            music: RefCell::new(Vec::new()),
            random_music: Cell::new(false),
            wheel_sound: RefCell::new(String::new()),
            wheel_click: RefCell::new(String::new()),
            is_binded: RefCell::new(None),
            view: ScrollView::new("buttons_region"),
            shniaga: Static::new("shniaga"),
            magnifier: Static::new("magnifire"),
            anims: Default::default(),
            gratings: Default::default(),
            buttons: RefCell::new(Vec::new()),
            buttons_new: RefCell::new(Vec::new()),
            buttons_new_network: RefCell::new(Vec::new()),
            page: Cell::new(PageId::None),
            selected: RefCell::new(None),
            selected_index: Cell::new(0),
            mag_pos: Cell::new(0.0),
            offset: Cell::new(0.0),
            origin: Cell::new(0.0),
            destination: Cell::new(0.0),
            start_time: Cell::new(0),
            run_time: Cell::new(0),
            moving_stopped: Cell::new(true),
            sound_finalized: Cell::new(true),
            magnifier_visible: Cell::new(true),
        }
    }

    fn list(&self, page: PageId) -> Option<&RefCell<Vec<Wnd>>> {
        match page {
            PageId::Main => Some(&self.buttons),
            PageId::NewGame => Some(&self.buttons_new),
            PageId::NewNetworkGame => Some(&self.buttons_new_network),
            PageId::None => None,
        }
    }
}

fn play(sound: &RefCell<String>) {
    let sound = sound.borrow().clone();
    if !sound.is_empty() {
        with_ui(|ui| {
            if let Some(play_sound) = &ui.play_sound {
                play_sound(&sound);
            }
        });
    }
}

fn create_list(
    this: &dyn Window,
    list: &RefCell<Vec<Wnd>>,
    xml: &XmlReader,
    path: &str,
    required: bool,
) {
    let d = data::<ShniagaData>(this);
    let old = std::mem::take(&mut *list.borrow_mut());
    for s in old {
        // The entry the slider is on may be one of these, of a page since left, so it
        // is gone.
        if d.selected
            .borrow()
            .as_ref()
            .is_some_and(|selected| selected.is(&*s))
        {
            *d.selected.borrow_mut() = None;
        }
        if s.get_parent().is_none() {
            window_destroy(&*s);
        }
    }
    let mut button_height = xml.read_attrib_flt("button", 0, "h", 0.0);
    let btn_height = xml.read_attrib_flt(path, 0, "btn_height", 0.0);
    if button_height == 0.0 && btn_height > button_height {
        button_height = btn_height;
    }
    let (color, font) = xml_init::init_font(xml, path, 0);
    let (Some(font), Some(list_node)) = (font, xml.navigate_to_node(path, 0)) else {
        if required {
            with_ui(|ui| {
                ui.warn(&format!(
                    "main menu: no {} list in {}",
                    path,
                    xml.file_name()
                ))
            });
        }
        return;
    };
    let count = xml.get_nodes_num(path, 0, "btn");
    for i in 0..count {
        let btn = list_node.child("btn", i);
        let st: Wnd = Static::new("Button");
        st.set_wnd_pos(Vec2::new(0.0, 0.0));
        st.set_wnd_size(Vec2::new(d.view.get_desired_child_width(), button_height));
        st.set_font(Some(font.clone()));
        st.set_text_complex_mode(false);
        st.set_text_st(&xml.read_attrib_of(btn, "caption", ""));
        st.set_text_color(color);
        st.set_text_alignment(TextAlign::Center);
        st.set_v_text_alignment(VTextAlign::Center);
        st.set_window_name(&xml.read_attrib_of(btn, "name", ""));
        st.set_message_target(Some(this));
        list.borrow_mut().push(st);
    }
}

fn show(this: &dyn Window, page: PageId) {
    let d = data::<ShniagaData>(this);
    let Some(list) = d.list(page) else { return };
    d.page.set(page);
    d.view.clear_view();
    let buttons = list.borrow().clone();
    for b in &buttons {
        d.view.add_window(b, false);
    }
    if !buttons.is_empty() {
        select_index(this, 0);
    }
}

fn is_button(d: &ShniagaData, w: &dyn Window) -> bool {
    [&d.buttons, &d.buttons_new, &d.buttons_new_network]
        .iter()
        .any(|list| list.borrow().iter().any(|s| s.is(w)))
}

fn select_index(this: &dyn Window, index: i32) {
    let d = data::<ShniagaData>(this);
    d.view.update();
    let Some(list) = d.list(d.page.get()) else {
        return;
    };
    if index < 0 || index >= list.borrow().len() as i32 {
        return;
    }
    let selected = list.borrow()[index as usize].clone();
    *d.selected.borrow_mut() = Some(selected.clone());
    d.selected_index.set(index);
    // `E_Begin`: the slide starts.
    play(&d.wheel_sound);
    d.start_time.set(with_ui(|ui| ui.time_ms).unwrap_or(0));
    d.origin.set(d.shniaga.get_wnd_pos().y);
    d.destination
        .set(selected.get_wnd_pos().y - d.magnifier.get_wnd_pos().y + d.offset.get());
    let height = max_f32(2.0, this.get_height());
    d.run_time.set(to_u32(
        ((1.0 + (d.origin.get() - d.destination.get()).abs()).ln() / height.ln()) * 300.0,
    ));
    if d.run_time.get() < 100 {
        d.run_time.set(100);
    }
    d.sound_finalized.set(false);
    d.moving_stopped.set(false);
}

fn select_button(this: &dyn Window, button: &dyn Window) {
    let d = data::<ShniagaData>(this);
    let Some(list) = d.list(d.page.get()) else {
        return;
    };
    let found = list.borrow().iter().position(|b| b.is(button));
    if let Some(i) = found {
        select_index(this, i as i32);
    }
}

fn pos(d: &ShniagaData, x1: f32, x2: f32, t: u32) -> f32 {
    let run_time = d.run_time.get();
    let mut x = 1.0f32;
    if t <= run_time && run_time > 0 {
        x = (1.0 + (t as f32 * 10.0) / run_time as f32).ln() / 11.0f32.ln();
    }
    x *= (x2 - x1).abs();
    if x2 - x1 < 0.0 {
        x1 - x
    } else {
        x1 + x
    }
}

fn on_btn_click(this: &dyn Window) {
    let d = data::<ShniagaData>(this);
    let Some(selected) = d.selected.borrow().clone() else {
        return;
    };
    let name = selected.window_name();
    if name == "btn_new_game" {
        show(this, PageId::NewGame);
    } else if name == "btn_new_back" {
        show(this, PageId::Main);
    } else if let Some(target) = this.get_message_target() {
        target.send_message(Some(&*selected), msg::BUTTON_CLICKED, None);
    }
}

fn step(this: &dyn Window, up: bool) {
    let d = data::<ShniagaData>(this);
    let Some(list) = d.list(d.page.get()) else {
        return;
    };
    let n = list.borrow().len() as i32;
    if n != 0 && d.moving_stopped.get() {
        select_index(
            this,
            if up {
                (d.selected_index.get() + n - 1) % n
            } else {
                (d.selected_index.get() + 1) % n
            },
        );
    }
}

/// `CUIMMShniaga`'s methods that are not virtual.
pub trait ShniagaExt: Window {
    fn sh(&self) -> &ShniagaData {
        data::<ShniagaData>(self.as_window())
    }

    fn init_shniaga(&self, xml: &XmlReader, path: &str, state: &MenuGameState) {
        let this = self.as_window();
        let d = self.sh();
        xml_init::init_window(xml, path, 0, this, true);
        xml_init::init_static(
            xml,
            &format!("{}:shniaga:magnifire", path),
            0,
            &*d.magnifier,
            true,
            false,
        );
        d.mag_pos.set(d.magnifier.get_wnd_pos().x);
        // The magnifier is a distortion map X-Ray draws through a post-process pass.
        // Without that pass, it stays unseen (as X-Ray's does with the pass off), and
        // only marks where a click selects.
        d.magnifier.set_visible(false);
        xml_init::init_static(
            xml,
            &format!("{}:shniaga", path),
            0,
            &*d.shniaga,
            true,
            false,
        );
        // The optional wheels and gratings.
        for (node, target) in [
            ("left_anim", &d.anims[0]),
            ("right_anim", &d.anims[1]),
            ("left_grating", &d.gratings[0]),
            ("right_grating", &d.gratings[1]),
        ] {
            let node_path = format!("{}:shniaga:{}", path, node);
            if !xml.node_exist(&node_path, 0) {
                continue;
            }
            let s: Wnd = Static::new(node);
            s.set_auto_delete(true);
            d.shniaga.attach_child(&s);
            xml_init::init_static(xml, &node_path, 0, &*s, true, false);
            *target.borrow_mut() = Some(s);
        }
        xml_init::init_scroll_view(xml, &format!("{}:buttons_region", path), 0, &*d.view);
        d.offset
            .set(xml.read_flt(&format!("{}:shniaga:magnifire:y_offset", path), 0, 0.0));

        if !state.level_loaded {
            create_list(
                this,
                &d.buttons,
                xml,
                if state.last_save_valid {
                    "menu_main_last_save"
                } else {
                    "menu_main"
                },
                true,
            );
            create_list(this, &d.buttons_new, xml, "menu_new_game", true);
        } else if state.single_player {
            create_list(
                this,
                &d.buttons,
                xml,
                if state.actor_alive {
                    "menu_main_single"
                } else {
                    "menu_main_single_dead"
                },
                true,
            );
        } else {
            create_list(this, &d.buttons, xml, "menu_main_mm", true);
        }
        create_list(
            this,
            &d.buttons_new_network,
            xml,
            "menu_network_game",
            false,
        );
        show(this, PageId::Main);

        // `menu_sound`.
        d.music.borrow_mut().clear();
        if let Some(sound) = xml.navigate_to_node("menu_sound", 0) {
            d.random_music
                .set(xml.read_attrib_int_of(Some(sound), "random", 0) != 0);
            for c in &sound.children {
                if c.name == "menu_music" && !c.text.is_empty() {
                    d.music.borrow_mut().push(c.text.clone());
                } else if c.name == "whell_sound" {
                    *d.wheel_sound.borrow_mut() = c.text.clone();
                } else if c.name == "whell_click" {
                    *d.wheel_click.borrow_mut() = c.text.clone();
                }
            }
            with_ui(|ui| {
                ui.menu_music = d.music.borrow().clone();
                ui.menu_music_random = d.random_music.get();
            });
        }
    }

    fn set_shniaga_page(&self, page: PageId, xml_file: &str, xml_path: &str) {
        let d = self.sh();
        let Some(list) = d.list(page) else { return };
        if d.page.get() == page {
            d.view.clear_view();
        }
        let mut xml = XmlReader::new();
        if with_ui(|ui| ui.load_xml(&mut xml, xml_file, "ui")).unwrap_or(false) {
            create_list(self.as_window(), list, &xml, xml_path, true);
        }
    }

    fn show_shniaga_page(&self, page: PageId) {
        show(self.as_window(), page);
    }

    fn set_visible_magnifier(&self, visible: bool) {
        let d = self.sh();
        d.magnifier_visible.set(visible);
        let mut pos = d.magnifier.get_wnd_pos();
        pos.x = if visible { d.mag_pos.get() } else { 1025.0 };
        d.magnifier.set_wnd_pos(pos);
    }

    fn get_shniaga_page(&self) -> PageId {
        self.sh().page.get()
    }

    fn selected_button(&self) -> Option<Wnd> {
        self.sh().selected.borrow().clone()
    }
}

impl<T: Window + ?Sized> ShniagaExt for T {}

/// Does what `MMShniaga`'s constructor does to its base.
pub fn shniaga_construct(this: &dyn Window) {
    let d = data::<ShniagaData>(this);
    d.view.set_auto_delete(true);
    this.attach_child(&d.view);
    d.shniaga.set_auto_delete(true);
    this.attach_child(&d.shniaga);
    d.magnifier.set_auto_delete(true);
    d.shniaga.attach_child(&d.magnifier);
}

pub fn shniaga_on_destroy(this: &dyn Window) {
    // The view shows the current page's entries without owning them, so it lets go
    // of them first, then every page's entries go.
    let d = data::<ShniagaData>(this);
    d.view.clear_view();
    for list in [&d.buttons, &d.buttons_new, &d.buttons_new_network] {
        let buttons = std::mem::take(&mut *list.borrow_mut());
        for s in buttons {
            window_destroy(&*s);
        }
    }
}

pub fn shniaga_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    message: i32,
    data_of: Option<&dyn Any>,
) {
    window_send_message(this, sender, message, data_of);
    if let Some(sender) = sender {
        if message == msg::WINDOW_FOCUS_RECEIVED && is_button(data::<ShniagaData>(this), sender) {
            select_button(this, sender);
        }
    }
}

pub fn shniaga_update(this: &dyn Window) {
    let d = data::<ShniagaData>(this);
    let now = with_ui(|ui| ui.time_ms).unwrap_or(0);
    if !d.moving_stopped.get() {
        let passed = now.wrapping_sub(d.start_time.get());
        if passed <= d.run_time.get() {
            let mut pos_now = d.shniaga.get_wnd_pos();
            let (left, right) = (d.anims[0].borrow().clone(), d.anims[1].borrow().clone());
            if let Some(left) = left {
                let l = 2.0 * PI * left.get_height() / 2.0;
                let n = (pos_now.y / l).floor();
                let a = 2.0 * PI * (pos_now.y - l * n) / l;
                left.set_heading(-a);
                if let Some(right) = right {
                    right.set_heading(a);
                }
            }
            pos_now.y = pos(d, d.origin.get(), d.destination.get(), passed);
            d.shniaga.set_wnd_pos(pos_now);
        } else {
            // `E_Stop`.
            let mut pos_now = d.shniaga.get_wnd_pos();
            pos_now.y = d.destination.get();
            d.shniaga.set_wnd_pos(pos_now);
            d.moving_stopped.set(true);
        }
        if !d.sound_finalized.get() && passed >= d.run_time.get().wrapping_mul(9) / 10 {
            play(&d.wheel_click);
            d.sound_finalized.set(true);
        }
    }
    window_update(this);
}

pub fn shniaga_on_mouse_action(this: &dyn Window, x: f32, y: f32, mouse_action: i32) -> bool {
    let d = data::<ShniagaData>(this);
    if mouse_action == msg::WINDOW_LBUTTON_DOWN {
        if let Some(cursor) = with_ui(|ui| ui.cursor) {
            if d.magnifier.get_absolute_rect().contains_point(&cursor) {
                on_btn_click(this);
            }
        }
    }
    window_on_mouse_action(this, x, y, mouse_action)
}

pub fn shniaga_on_keyboard_action(this: &dyn Window, dik: i32, keyboard_action: i32) -> bool {
    if window_on_keyboard_action(this, dik, keyboard_action) {
        return true;
    }
    let d = data::<ShniagaData>(this);
    let is_binded = d.is_binded.borrow().clone();
    let bound = |action: &str, fallback: i32| {
        is_binded.as_ref().is_some_and(|f| f(action, dik)) || dik == fallback
    };
    let back = bound("kQUIT", DIK_ESCAPE) || bound("kUI_BACK", 0);
    let accept = bound("kUI_ACCEPT", DIK_RETURN) || dik == DIK_NUMPADENTER || bound("kENTER", 0);
    let up = bound("kUI_MOVE_UP", DIK_UP) || bound("kUP", 0);
    let down = bound("kUI_MOVE_DOWN", DIK_DOWN) || bound("kDOWN", 0);
    if keyboard_action == msg::WINDOW_KEY_PRESSED {
        if accept {
            on_btn_click(this);
            return true;
        }
        if back {
            if d.page.get() != PageId::Main {
                show(this, PageId::Main);
                return true;
            }
            return false;
        }
        if up || down {
            // A press moves too (X-Ray gets a hold in the same frame), and holds repeat.
            step(this, up);
            return true;
        }
    } else if keyboard_action == msg::WINDOW_KEY_HOLD && (up || down) {
        step(this, up);
        return true;
    }
    false
}

window_type! {
    /// `CUIMMShniaga`: the main menu's entries on a scrolling strip, and the slider
    /// with its magnifier.
    pub struct MMShniaga { sh: ShniagaData }
    update => shniaga_update,
    on_mouse_action => shniaga_on_mouse_action,
    on_keyboard_action => shniaga_on_keyboard_action,
    send_message => shniaga_send_message,
    on_destroy => shniaga_on_destroy,
}

impl MMShniaga {
    pub fn new() -> Rc<MMShniaga> {
        let shniaga = make(MMShniaga {
            base: WindowBase::new("CUIMMShniaga"),
            sh: ShniagaData::new(),
        });
        shniaga_construct(&*shniaga);
        shniaga
    }
}

// ---- MainMenu ----

/// Makes a start dialog, or gives `None` when the scripts can't.
pub type StartDialogFn = Rc<dyn Fn() -> Option<Wnd>>;
/// Frees a start dialog made by a [`StartDialogFn`].
pub type FreeDialogFn = Rc<dyn Fn(&Wnd)>;

/// `CMainMenu`: owns the dialogs of the menu. The start dialog comes from the
/// host (the scripts' `main_menu` class). `activate(true)` shows it, and
/// `activate(false)` hides it and hands the frame back to the game. The host
/// calls `on_frame` and `on_render` each frame, and feeds input through the
/// holder.
pub struct MainMenu {
    /// The `CDialogHolder` the menu is (it ignores the pause).
    pub holder: Rc<DialogHolder>,
    /// Makes the start dialog (a new one each activation, as `ReloadUI` does), or
    /// `None` when the scripts can't.
    pub create_start_dialog: RefCell<Option<StartDialogFn>>,
    /// Frees a start dialog made above (the script side owns it).
    pub destroy_start_dialog: RefCell<Option<FreeDialogFn>>,
    pub version: RefCell<String>,
    start_dialog: RefCell<Option<Wnd>>,
    active: Cell<bool>,
    need_reload: Cell<bool>,
}

impl MainMenu {
    pub fn new() -> MainMenu {
        let holder = DialogHolder::new();
        holder.ignore_pause.set(true);
        MainMenu {
            holder,
            create_start_dialog: RefCell::new(None),
            destroy_start_dialog: RefCell::new(None),
            version: RefCell::new("1.6.02".to_string()),
            start_dialog: RefCell::new(None),
            active: Cell::new(false),
            need_reload: Cell::new(false),
        }
    }

    fn clean_internals(&self) {
        let Some(start) = self.start_dialog.borrow_mut().take() else {
            return;
        };
        if start.is_shown() {
            start.hide_dialog();
        }
        let destroy = self.destroy_start_dialog.borrow().clone();
        if let Some(destroy) = destroy {
            destroy(&start);
        }
    }

    pub fn reload_ui(&self) -> bool {
        self.clean_internals();
        let Some(create) = self.create_start_dialog.borrow().clone() else {
            return false;
        };
        let Some(start) = create() else { return false };
        *self.start_dialog.borrow_mut() = Some(start.clone());
        start.dlg().work_in_pause.set(true);
        start.set_holder(Some(&self.holder));
        start.show_dialog(true);
        true
    }

    pub fn activate(&self, activate: bool) {
        if activate == self.active.get() {
            return;
        }
        if activate {
            set_current_dialog_holder(Some(&self.holder));
            self.active.set(true);
            if !self.reload_ui() {
                self.active.set(false);
            }
        } else {
            self.active.set(false);
            self.clean_internals();
            if current_dialog_holder().is_some_and(|current| Rc::ptr_eq(&current, &self.holder)) {
                set_current_dialog_holder(None);
            }
            with_ui(|ui| ui.cursor_visible = false);
        }
    }

    pub fn is_active(&self) -> bool {
        self.active.get()
    }

    pub fn on_frame(&self) {
        if !self.active.get() {
            return;
        }
        self.holder.on_frame();
        if self.need_reload.get() {
            self.need_reload.set(false);
            self.reload_ui();
            self.notify_reloaded();
        }
    }

    pub fn on_render(&self) {
        if !self.active.get() {
            return;
        }
        self.holder.do_render_dialogs();
    }

    pub fn start_dialog(&self) -> Option<Wnd> {
        self.start_dialog.borrow().clone()
    }

    /// Sends `MAIN_MENU_RELOADED` to the start dialog after a reload (a video
    /// restart).
    pub fn notify_reloaded(&self) {
        let start = self.start_dialog.borrow().clone();
        if let Some(start) = start {
            start.send_message(Some(&*start), msg::MAIN_MENU_RELOADED, None);
        }
    }
}

impl Default for MainMenu {
    fn default() -> MainMenu {
        MainMenu::new()
    }
}

impl Drop for MainMenu {
    fn drop(&mut self) {
        self.clean_internals();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::core::{load_ui, Context, FileSystem, Rect};

    /// The main menu from its XML, as the scripts build it (`TestUi`'s main menu
    /// part).
    #[test]
    fn the_main_menu_from_its_xml() {
        let fs = FileSystem {
            read: Rc::new(|path: &str| {
                match path {
                "configs/fonts.ltx" => Some("[ui_font_graffiti22_russian]\ntexture = ui\\font_b\n".to_string()),
                "textures/ui/font_b.ini" => Some("[font_size]\nheight = 22\nwidth = 14\ncpl = 16\ninterval = 0.75\n".to_string()),
                "configs/ui/ui_mm_main.xml" => Some(
                    "<w><button h=\"25\"/><shniaga_wnd x=\"40\" y=\"320\" width=\"270\" height=\"380\"><buttons_region x=\"4\" y=\"0\" width=\"275\" height=\"380\" vert_interval=\"12\"/>\
                     <shniaga x=\"8\" y=\"-20\" width=\"274\" height=\"61\"><magnifire x=\"32\" y=\"15\" width=\"207\" height=\"32\"/></shniaga></shniaga_wnd>\
                     <menu_main btn_height=\"34\" font=\"graffiti22\"><btn name=\"btn_new_game\" caption=\"New game\"/><btn name=\"btn_quit\" caption=\"Quit\"/></menu_main>\
                     <menu_new_game btn_height=\"34\" font=\"graffiti22\"><btn name=\"btn_novice\" caption=\"Novice\"/><btn name=\"btn_new_back\" caption=\"Back\"/></menu_new_game></w>"
                        .to_string(),
                ),
                _ => None,
            }
            }),
            list: Rc::new(|_, _| Vec::new()),
        };
        let ctx = Context::new_shared();
        load_ui(&ctx, &fs, 1024.0, 768.0);
        let mut xml = XmlReader::new();
        assert!(ctx.borrow().load_xml(&mut xml, "ui_mm_main.xml", "ui"));
        let menu: Wnd = ScriptWnd::new();
        menu.set_wnd_rect(Rect::new(0.0, 0.0, 1024.0, 768.0));
        let shniaga: Wnd = MMShniaga::new();
        shniaga.set_auto_delete(true);
        menu.attach_child(&shniaga);
        shniaga.init_shniaga(&xml, "shniaga_wnd", &MenuGameState::default());
        menu.register_named(&*shniaga, "shniaga");
        let clicked = Rc::new(RefCell::new(String::new()));
        for (button, what) in [("btn_quit", "quit"), ("btn_novice", "novice")] {
            let clicked = clicked.clone();
            menu.add_script_callback(
                button,
                msg::BUTTON_CLICKED,
                Some(Rc::new(move || *clicked.borrow_mut() = what.to_string())),
            );
        }

        let mm = MainMenu::new();
        let start = menu.clone();
        *mm.create_start_dialog.borrow_mut() = Some(Rc::new(move || Some(start.clone())));
        *mm.destroy_start_dialog.borrow_mut() = Some(Rc::new(|_: &Wnd| {}));
        mm.activate(true);
        assert!(
            mm.is_active()
                && menu.is_shown()
                && mm
                    .holder
                    .top_input_receiver()
                    .is_some_and(|top| top.is(&*menu)),
            "the start dialog is shown on the holder"
        );
        let first = shniaga.selected_button().unwrap();
        assert!(
            first.window_name() == "btn_new_game"
                && first.get_width() > 200.0
                && first.get_height() == 25.0,
            "the first entry is selected; entries sized from the region and <button h>"
        );
        let frames = |from: u32| {
            for frame in 0..30 {
                ctx.borrow_mut().time_ms = from + frame * 20;
                mm.on_frame();
            }
        };
        frames(1000);
        // Down moves the selection, and Enter clicks it.
        mm.holder.on_key(DIK_DOWN, true);
        assert_eq!(shniaga.selected_button().unwrap().window_name(), "btn_quit");
        frames(2000);
        mm.holder.on_key(DIK_RETURN, true);
        assert_eq!(
            *clicked.borrow(),
            "quit",
            "enter clicks the selected entry through the script callback"
        );
        // `btn_new_game` shows the new game page inside the shniaga, and back returns.
        mm.holder.on_key(DIK_UP, true);
        mm.holder.on_key(DIK_RETURN, true);
        assert!(
            shniaga.get_shniaga_page() == PageId::NewGame
                && shniaga.selected_button().unwrap().window_name() == "btn_novice"
        );
        mm.holder.on_key(DIK_ESCAPE, true);
        assert_eq!(
            shniaga.get_shniaga_page(),
            PageId::Main,
            "escape goes back to the main page"
        );
        // The mouse: hovering an entry selects it.
        let r = shniaga.find_child("btn_quit").unwrap().get_absolute_rect();
        mm.holder
            .on_mouse_move((r.x1 + r.x2) / 2.0, (r.y1 + r.y2) / 2.0);
        ctx.borrow_mut().time_ms = 3000;
        mm.on_frame();
        assert_eq!(
            shniaga.selected_button().unwrap().window_name(),
            "btn_quit",
            "hovering selects"
        );
        mm.activate(false);
        assert!(!mm.is_active() && !menu.is_shown() && mm.start_dialog().is_none());
        window_destroy(&*menu);
    }
}
