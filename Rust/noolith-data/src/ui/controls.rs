//! The rest of X-Ray's controls (the port of `Converter/NoolithData/src/Ui/UiControls.cpp`;
//! OpenXRay xrUICore): scroll bar and scroll view, frame windows and lines, progress bar, tabs,
//! list box, edit box, combo box and track bar. Enough of each for the main menu and its
//! dialogs; the parts the games' other screens need come with them.
//!
//! Built as [`crate::ui::window`] says. Every window has every class's extension trait, so
//! where two C++ classes have a method of one name the Rust names say whose it is
//! (`set_scroll_range` and `set_progress_range`, `init_frame_texture` and `init_line_texture`,
//! `add_tab` and `add_combo_item`). The windows a control makes for itself are kept as
//! `Wnd`s.

use crate::cpp::{max_f32, min_f32};
use crate::text::{clamp_f32, from_game_bytes, to_game_bytes};
use crate::ui::core::{color_argb, with_ui, Color, Font, Vec2, WHITE};
use crate::ui::window::*;
use crate::ui::xml::XmlReader;
use crate::ui::xml_init;
use crate::window_type;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

const DIK_RETURN: i32 = 0x1C;
const DIK_BACK: i32 = 0x0E;
const DIK_ESCAPE: i32 = 0x01;
const DIK_NUMPADENTER: i32 = 0x9C;
const DIK_TAB: i32 = 0x0F;

fn floor(v: f32) -> i32 {
    v.floor() as i32
}

/// A window a control made for itself, once it has.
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

fn mouse_1_down() -> Option<bool> {
    with_ui(|ui| ui.mouse_down[MOUSE_1 as usize])
}

/// A child of the control's own, deleted with it.
fn own_child(this: &dyn Window, child: &Wnd) {
    child.set_auto_delete(true);
    this.attach_child(child);
}

// --- ScrollBar ---------------------------------------------------------------------------------

/// CUIScrollBar's data.
pub struct ScrollBarData {
    dec_button: Part,
    inc_button: Part,
    box_: Part,
    /// CUIFrameLineWnd: the track, a _b, _back, _e line
    back: Part,
    min_range: Cell<i32>,
    max_range: Cell<i32>,
    scroll_pos: Cell<i32>,
    step_size: Cell<i32>,
    page_size: Cell<i32>,
    horizontal: Cell<bool>,
    dragging: Cell<bool>,
    drag_offset: Cell<f32>,
    thickness: Cell<f32>,
}

impl Default for ScrollBarData {
    fn default() -> ScrollBarData {
        ScrollBarData {
            dec_button: RefCell::new(None),
            inc_button: RefCell::new(None),
            box_: RefCell::new(None),
            back: RefCell::new(None),
            min_range: Cell::new(0),
            max_range: Cell::new(0),
            scroll_pos: Cell::new(0),
            step_size: Cell::new(1),
            page_size: Cell::new(1),
            horizontal: Cell::new(false),
            dragging: Cell::new(false),
            drag_offset: Cell::new(0.0),
            thickness: Cell::new(15.0),
        }
    }
}

fn scroll_bar_update_box(this: &dyn Window) {
    let sb = data::<ScrollBarData>(this);
    let (Some(box_), Some(back)) = (part(&sb.box_), part(&sb.back)) else {
        return;
    };
    let horizontal = sb.horizontal.get();
    let track = if horizontal {
        back.get_width()
    } else {
        back.get_height()
    };
    let start = if horizontal {
        back.get_wnd_pos().x
    } else {
        back.get_wnd_pos().y
    };
    let range = sb.max_range.get().wrapping_sub(sb.min_range.get());
    let page = sb.page_size.get();
    let mut box_length = track;
    let mut box_pos = start;
    if range > page && range > 0 {
        box_length = max_f32(8.0, track * page as f32 / range as f32);
        let travel = track - box_length;
        let top = range.wrapping_sub(page).max(1);
        box_pos = start
            + travel * sb.scroll_pos.get().wrapping_sub(sb.min_range.get()) as f32 / top as f32;
    }
    let thickness = sb.thickness.get();
    if horizontal {
        box_.set_wnd_pos(Vec2::new(box_pos, 0.0));
        box_.set_wnd_size(Vec2::new(box_length, thickness));
    } else {
        box_.set_wnd_pos(Vec2::new(0.0, box_pos));
        box_.set_wnd_size(Vec2::new(thickness, box_length));
    }
}

fn scroll_bar_scroll_by(this: &dyn Window, delta: i32) {
    let sb = data::<ScrollBarData>(this);
    let before = sb.scroll_pos.get();
    this.set_scroll_pos(before.wrapping_add(delta));
    if sb.scroll_pos.get() != before {
        this.notify(if sb.horizontal.get() {
            msg::SCROLLBAR_HSCROLL
        } else {
            msg::SCROLLBAR_VSCROLL
        });
    }
}

/// CUIScrollBar's methods that are not virtual.
pub trait ScrollBarExt: Window {
    fn sb(&self) -> &ScrollBarData {
        data::<ScrollBarData>(self.as_window())
    }

    /// From a scroll_bar.xml profile ("default" when empty), at pos, length long.
    fn init_scroll_bar(&self, pos: Vec2, length: f32, horizontal: bool, profile: &str) {
        let this = self.as_window();
        let sb = self.sb();
        sb.horizontal.set(horizontal);
        this.set_wnd_pos(pos);
        this.detach_all();
        let dec: Wnd = Button3t::new("scroll_dec");
        let inc: Wnd = Button3t::new("scroll_inc");
        let box_: Wnd = Static::new("scroll_box");
        let back: Wnd = FrameLine::new("scroll_back");
        for w in [&back, &dec, &inc, &box_] {
            own_child(this, w);
        }
        *sb.dec_button.borrow_mut() = Some(dec.clone());
        *sb.inc_button.borrow_mut() = Some(inc.clone());
        *sb.box_.borrow_mut() = Some(box_.clone());
        *sb.back.borrow_mut() = Some(back.clone());
        let mut xml = XmlReader::new();
        let loaded = with_ui(|ui| ui.load_xml(&mut xml, "scroll_bar.xml", "ui")).unwrap_or(false);
        let p = if profile.is_empty() {
            "default"
        } else {
            profile
        };
        if loaded && xml.node_exist(p, 0) {
            let mut thickness =
                xml.read_attrib_flt(p, 0, if horizontal { "height" } else { "height_v" }, 15.0);
            if thickness <= 0.0 {
                thickness = 15.0;
            }
            sb.thickness.set(thickness);
            xml_init::init_3t_button(
                &xml,
                &format!(
                    "{p}{}",
                    if horizontal {
                        ":left_arrow"
                    } else {
                        ":up_arrow"
                    }
                ),
                0,
                &*dec,
            );
            xml_init::init_3t_button(
                &xml,
                &format!(
                    "{p}{}",
                    if horizontal {
                        ":right_arrow"
                    } else {
                        ":down_arrow"
                    }
                ),
                0,
                &*inc,
            );
            xml_init::init_frame_line(
                &xml,
                &format!("{p}{}", if horizontal { ":back" } else { ":back_v" }),
                0,
                &*back,
            );
            xml_init::init_static(
                &xml,
                &format!("{p}{}", if horizontal { ":box" } else { ":box_v" }),
                0,
                &*box_,
                false,
                false,
            );
        } else {
            dec.init_3t_texture(if horizontal {
                "ui_scroll_btn_left"
            } else {
                "ui_scroll_btn_up"
            });
            inc.init_3t_texture(if horizontal {
                "ui_scroll_btn_right"
            } else {
                "ui_scroll_btn_down"
            });
            back.init_line_texture("ui_scroll_back");
            box_.init_texture("ui_scroll_box");
        }
        back.set_line_vertical(!horizontal);
        back.set_line_stretch(true);
        box_.set_stretch_texture(true);
        let thickness = sb.thickness.get();
        if horizontal {
            this.set_wnd_size(Vec2::new(length, thickness));
        } else {
            this.set_wnd_size(Vec2::new(thickness, length));
        }
        this.set_height(if horizontal { thickness } else { length });
    }

    fn set_scroll_range(&self, min: i32, max: i32) {
        let sb = self.sb();
        sb.min_range.set(min);
        sb.max_range.set(min.max(max));
        self.set_scroll_pos(sb.scroll_pos.get());
    }

    fn set_scroll_pos(&self, pos: i32) {
        let sb = self.sb();
        let top = sb
            .min_range
            .get()
            .max(sb.max_range.get().wrapping_sub(sb.page_size.get()));
        sb.scroll_pos.set(pos.max(sb.min_range.get()).min(top));
        scroll_bar_update_box(self.as_window());
    }

    fn get_scroll_pos(&self) -> i32 {
        self.sb().scroll_pos.get()
    }

    fn get_min_range(&self) -> i32 {
        self.sb().min_range.get()
    }

    fn get_max_range(&self) -> i32 {
        self.sb().max_range.get()
    }

    fn set_step_size(&self, s: i32) {
        self.sb().step_size.set(s);
    }

    fn set_page_size(&self, s: i32) {
        self.sb().page_size.set(s);
    }

    fn get_page_size(&self) -> i32 {
        self.sb().page_size.get()
    }

    fn try_scroll_inc(&self, by_step: bool) {
        let sb = self.sb();
        scroll_bar_scroll_by(
            self.as_window(),
            if by_step {
                sb.step_size.get()
            } else {
                sb.page_size.get()
            },
        );
    }

    fn try_scroll_dec(&self, by_step: bool) {
        let sb = self.sb();
        scroll_bar_scroll_by(
            self.as_window(),
            (if by_step {
                sb.step_size.get()
            } else {
                sb.page_size.get()
            })
            .wrapping_neg(),
        );
    }

    fn is_horizontal(&self) -> bool {
        self.sb().horizontal.get()
    }
}

impl<T: Window + ?Sized> ScrollBarExt for T {}

pub fn scroll_bar_set_height(this: &dyn Window, height: f32) {
    let sb = data::<ScrollBarData>(this);
    let horizontal = sb.horizontal.get();
    let thickness = sb.thickness.get();
    if horizontal {
        window_set_height(this, height);
    } else {
        window_set_wnd_size(this, Vec2::new(thickness, height));
    }
    let size = this.get_wnd_size();
    let length = if horizontal { size.x } else { size.y };
    let dec = part(&sb.dec_button);
    let arrow = max_f32(
        1.0,
        if horizontal {
            dec.as_ref().map_or(thickness, |d| d.get_width())
        } else {
            dec.as_ref().map_or(thickness, |d| d.get_height())
        },
    );
    if let (Some(dec), Some(inc), Some(back), Some(_)) =
        (dec, part(&sb.inc_button), part(&sb.back), part(&sb.box_))
    {
        if horizontal {
            dec.set_wnd_pos(Vec2::new(0.0, 0.0));
            if dec.get_width() <= 0.0 {
                dec.set_wnd_size(Vec2::new(arrow, thickness));
            }
            inc.set_wnd_pos(Vec2::new(length - arrow, 0.0));
            if inc.get_width() <= 0.0 {
                inc.set_wnd_size(Vec2::new(arrow, thickness));
            }
            back.set_wnd_pos(Vec2::new(arrow, 0.0));
            back.set_wnd_size(Vec2::new(max_f32(0.0, length - 2.0 * arrow), thickness));
        } else {
            dec.set_wnd_pos(Vec2::new(0.0, 0.0));
            if dec.get_height() <= 0.0 {
                dec.set_wnd_size(Vec2::new(thickness, arrow));
            }
            inc.set_wnd_pos(Vec2::new(0.0, length - arrow));
            if inc.get_height() <= 0.0 {
                inc.set_wnd_size(Vec2::new(thickness, arrow));
            }
            back.set_wnd_pos(Vec2::new(0.0, arrow));
            back.set_wnd_size(Vec2::new(thickness, max_f32(0.0, length - 2.0 * arrow)));
        }
    }
    scroll_bar_update_box(this);
}

pub fn scroll_bar_update(this: &dyn Window) {
    window_update(this);
    if mouse_1_down() == Some(false) {
        data::<ScrollBarData>(this).dragging.set(false);
    }
}

pub fn scroll_bar_draw(this: &dyn Window) {
    let sb = data::<ScrollBarData>(this);
    for p in [&sb.back, &sb.dec_button, &sb.inc_button] {
        if let Some(w) = part(p) {
            w.draw();
        }
    }
    if let Some(box_) = part(&sb.box_) {
        if sb.max_range.get().wrapping_sub(sb.min_range.get()) > sb.page_size.get() {
            box_.draw();
        }
    }
}

pub fn scroll_bar_on_mouse_action(this: &dyn Window, x: f32, y: f32, mouse_action: i32) -> bool {
    let sb = data::<ScrollBarData>(this);
    this.base().cursor_pos.set(Vec2::new(x, y));
    let horizontal = sb.horizontal.get();
    let (dec, inc, box_, back) = (
        part(&sb.dec_button),
        part(&sb.inc_button),
        part(&sb.box_),
        part(&sb.back),
    );
    let along = if horizontal { x } else { y };
    if mouse_action == msg::WINDOW_LBUTTON_DOWN {
        if dec
            .as_ref()
            .is_some_and(|w| w.get_wnd_rect().contains(x, y))
        {
            this.try_scroll_dec(true);
            return true;
        }
        if inc
            .as_ref()
            .is_some_and(|w| w.get_wnd_rect().contains(x, y))
        {
            this.try_scroll_inc(true);
            return true;
        }
        if let Some(box_) = box_.as_ref().filter(|w| w.get_wnd_rect().contains(x, y)) {
            sb.dragging.set(true);
            sb.drag_offset.set(if horizontal {
                x - box_.get_wnd_pos().x
            } else {
                y - box_.get_wnd_pos().y
            });
            return true;
        }
        if back
            .as_ref()
            .is_some_and(|w| w.get_wnd_rect().contains(x, y))
        {
            // (The C++ reads the box here without asking whether there is one: there always is.)
            let box_start = box_.as_ref().map_or(0.0, |b| {
                if horizontal {
                    b.get_wnd_pos().x
                } else {
                    b.get_wnd_pos().y
                }
            });
            if along < box_start {
                this.try_scroll_dec(false);
            } else {
                this.try_scroll_inc(false);
            }
            return true;
        }
    } else if mouse_action == msg::WINDOW_LBUTTON_UP {
        sb.dragging.set(false);
    } else if mouse_action == msg::WINDOW_MOUSE_MOVE
        && sb.dragging.get()
        && box_.is_some()
        && back.is_some()
    {
        let (box_, back) = (box_.unwrap(), back.unwrap());
        let track = if horizontal {
            back.get_width()
        } else {
            back.get_height()
        };
        let start = if horizontal {
            back.get_wnd_pos().x
        } else {
            back.get_wnd_pos().y
        };
        let box_length = if horizontal {
            box_.get_width()
        } else {
            box_.get_height()
        };
        let travel = max_f32(1.0, track - box_length);
        let place = along - sb.drag_offset.get() - start;
        let range = sb
            .max_range
            .get()
            .wrapping_sub(sb.min_range.get())
            .wrapping_sub(sb.page_size.get())
            .max(1);
        let before = sb.scroll_pos.get();
        this.set_scroll_pos(
            sb.min_range
                .get()
                .wrapping_add(floor(place / travel * range as f32 + 0.5)),
        );
        if sb.scroll_pos.get() != before {
            this.notify(if horizontal {
                msg::SCROLLBAR_HSCROLL
            } else {
                msg::SCROLLBAR_VSCROLL
            });
        }
        return true;
    } else if mouse_action == msg::WINDOW_MOUSE_WHEEL_UP {
        this.try_scroll_dec(true);
        return true;
    } else if mouse_action == msg::WINDOW_MOUSE_WHEEL_DOWN {
        this.try_scroll_inc(true);
        return true;
    }
    window_on_mouse_action(this, x, y, mouse_action)
        || back.is_some_and(|w| w.get_wnd_rect().contains(x, y))
}

window_type! {
    /// CUIScrollBar: a vertical (or horizontal) bar with arrows and a box; SCROLLBAR_VSCROLL
    /// when moved.
    pub struct ScrollBar { sb: ScrollBarData }
    set_height => scroll_bar_set_height,
    draw => scroll_bar_draw,
    update => scroll_bar_update,
    on_mouse_action => scroll_bar_on_mouse_action,
}

impl ScrollBar {
    pub fn new(window_name: &str) -> Rc<ScrollBar> {
        make(ScrollBar {
            base: WindowBase::new(window_name),
            sb: ScrollBarData::default(),
        })
    }
}

// --- ScrollView --------------------------------------------------------------------------------

/// CUIScrollView's data.
pub struct ScrollViewData {
    pub left_indent: Cell<f32>,
    pub right_indent: Cell<f32>,
    pub up_indent: Cell<f32>,
    pub down_indent: Cell<f32>,
    pub vert_interval: Cell<f32>,
    /// always_show_scroll
    pub fixed_scroll_bar: Cell<bool>,
    pub inverse_dir: Cell<bool>,
    pub vert_flip: Cell<bool>,
    /// can_select
    pub items_selectable: Cell<bool>,
    pub scroll_bar_profile: RefCell<String>,
    pad: Part,
    scroll_bar: Part,
    selected: RefCell<Option<Weak<dyn Window>>>,
    need_recalc: Cell<bool>,
}

impl Default for ScrollViewData {
    fn default() -> ScrollViewData {
        ScrollViewData {
            left_indent: Cell::new(0.0),
            right_indent: Cell::new(0.0),
            up_indent: Cell::new(0.0),
            down_indent: Cell::new(0.0),
            vert_interval: Cell::new(0.0),
            fixed_scroll_bar: Cell::new(true),
            inverse_dir: Cell::new(false),
            vert_flip: Cell::new(false),
            items_selectable: Cell::new(false),
            scroll_bar_profile: RefCell::new("default".to_string()),
            pad: RefCell::new(None),
            scroll_bar: RefCell::new(None),
            selected: RefCell::new(None),
            need_recalc: Cell::new(true),
        }
    }
}

fn scroll_view_need_show_scroll_bar(this: &dyn Window) -> bool {
    let sv = data::<ScrollViewData>(this);
    sv.fixed_scroll_bar.get()
        || part(&sv.pad).is_some_and(|pad| this.get_height() < pad.get_height())
}

fn scroll_view_recalc_size(this: &dyn Window) {
    let sv = data::<ScrollViewData>(this);
    if part(&sv.pad).is_none() {
        this.init_scroll_view();
    }
    let Some(pad) = part(&sv.pad) else { return };
    let mut pad_size = Vec2::new(0.0, sv.up_indent.get() + sv.down_indent.get());
    let mut item_pos = Vec2::new(
        sv.left_indent.get(),
        sv.vert_interval.get() + sv.up_indent.get(),
    );
    let mut items = pad.children();
    if sv.vert_flip.get() {
        items.reverse();
    }
    for it in &items {
        it.set_wnd_pos(item_pos);
        item_pos.y += it.get_wnd_size().y + sv.vert_interval.get();
        pad_size.y += it.get_wnd_size().y + sv.vert_interval.get();
        pad_size.x = max_f32(pad_size.x, it.get_wnd_size().x);
    }
    pad.set_wnd_size(pad_size);
    if sv.inverse_dir.get() {
        pad.set_wnd_pos(Vec2::new(
            pad.get_wnd_pos().x,
            this.get_height() - pad.get_height(),
        ));
    }
    scroll_view_update_scroll(this);
    sv.need_recalc.set(false);
}

fn scroll_view_update_scroll(this: &dyn Window) {
    let sv = data::<ScrollViewData>(this);
    let (Some(scroll_bar), Some(pad)) = (part(&sv.scroll_bar), part(&sv.pad)) else {
        return;
    };
    scroll_bar.set_height(this.get_height());
    let h = max_f32(1.0, scroll_bar.get_height());
    let scroll2view = (h + sv.up_indent.get() + sv.down_indent.get()) / h;
    scroll_bar.set_scroll_range(0, floor(pad.get_height() * scroll2view));
    scroll_bar.set_scroll_pos(floor(-pad.get_wnd_pos().y));
}

fn scroll_view_on_scroll_v(this: &dyn Window) {
    let sv = data::<ScrollViewData>(this);
    let (Some(scroll_bar), Some(pad)) = (part(&sv.scroll_bar), part(&sv.pad)) else {
        return;
    };
    pad.set_wnd_pos(Vec2::new(
        pad.get_wnd_pos().x,
        scroll_bar.get_scroll_pos().wrapping_neg() as f32,
    ));
}

/// CUIScrollView's methods that are not virtual (a list box has them too).
pub trait ScrollViewExt: Window {
    fn sv(&self) -> &ScrollViewData {
        data::<ScrollViewData>(self.as_window())
    }

    fn init_scroll_view(&self) {
        let this = self.as_window();
        let sv = self.sv();
        let pad = match part(&sv.pad) {
            Some(pad) => pad,
            None => {
                let pad: Wnd = PlainWindow::new("Scroll view pad");
                own_child(this, &pad);
                *sv.pad.borrow_mut() = Some(pad.clone());
                pad
            }
        };
        pad.set_wnd_pos(Vec2::new(0.0, 0.0));
        let scroll_bar = match part(&sv.scroll_bar) {
            Some(scroll_bar) => scroll_bar,
            None => {
                let scroll_bar: Wnd = ScrollBar::new("scroll_v");
                own_child(this, &scroll_bar);
                scroll_bar.set_message_target(Some(this));
                *sv.scroll_bar.borrow_mut() = Some(scroll_bar.clone());
                scroll_bar
            }
        };
        let size = this.get_wnd_size();
        let profile = sv.scroll_bar_profile.borrow().clone();
        scroll_bar.init_scroll_bar(Vec2::new(size.x, 0.0), size.y, false, &profile);
        scroll_bar.set_wnd_pos(Vec2::new(
            scroll_bar.get_wnd_pos().x - scroll_bar.get_width(),
            scroll_bar.get_wnd_pos().y,
        ));
        scroll_bar.set_step_size(floor(this.get_height() / 10.0).max(1));
        scroll_bar.set_page_size(floor(this.get_height()));
        sv.need_recalc.set(true);
    }

    /// Adds a window to the pad; `auto_delete`: deleted with the view.
    fn add_window(&self, w: &Wnd, auto_delete: bool) {
        let sv = self.sv();
        if part(&sv.pad).is_none() {
            self.init_scroll_view();
        }
        if auto_delete {
            w.set_auto_delete(true);
        }
        if let Some(pad) = part(&sv.pad) {
            pad.attach_child(w);
        }
        sv.need_recalc.set(true);
    }

    fn remove_window(&self, w: &dyn Window) {
        let sv = self.sv();
        // (A removed window may be deleted here: it can't stay the selected one.)
        if self.get_selected().is_some_and(|selected| selected.is(w)) {
            *sv.selected.borrow_mut() = None;
        }
        if let Some(pad) = part(&sv.pad) {
            pad.detach_child(w);
        }
        sv.need_recalc.set(true);
    }

    /// CUIScrollView::Clear.
    fn clear_view(&self) {
        let sv = self.sv();
        if let Some(pad) = part(&sv.pad) {
            pad.detach_all();
        }
        *sv.selected.borrow_mut() = None;
        sv.need_recalc.set(true);
        self.scroll_to_begin();
    }

    fn is_added(&self, w: &dyn Window) -> bool {
        part(&self.sv().pad).is_some_and(|pad| pad.is_child(w))
    }

    fn get_desired_child_width(&self) -> f32 {
        let sv = self.sv();
        if scroll_view_need_show_scroll_bar(self.as_window()) {
            if let Some(scroll_bar) = part(&sv.scroll_bar) {
                return self.get_width()
                    - scroll_bar.get_width()
                    - sv.right_indent.get()
                    - sv.left_indent.get();
            }
        }
        self.get_width() - sv.right_indent.get() - sv.left_indent.get()
    }

    fn get_pad_size(&self) -> Vec2 {
        let sv = self.sv();
        if sv.need_recalc.get() {
            scroll_view_recalc_size(self.as_window());
        }
        part(&sv.pad).map_or_else(Vec2::default, |pad| pad.get_wnd_size())
    }

    fn scroll_to_begin(&self) {
        if let Some(scroll_bar) = part(&self.sv().scroll_bar) {
            scroll_bar.set_scroll_pos(scroll_bar.get_min_range());
            scroll_view_on_scroll_v(self.as_window());
        }
    }

    fn scroll_to_end(&self) {
        let sv = self.sv();
        if sv.need_recalc.get() {
            scroll_view_recalc_size(self.as_window());
        }
        if let Some(scroll_bar) = part(&sv.scroll_bar) {
            scroll_bar.set_scroll_pos(scroll_bar.get_max_range());
            scroll_view_on_scroll_v(self.as_window());
        }
    }

    fn scroll_to_window(&self, w: &dyn Window) {
        let sv = self.sv();
        if part(&sv.pad).is_none() {
            return;
        }
        let Some(scroll_bar) = part(&sv.scroll_bar) else {
            return;
        };
        if sv.need_recalc.get() {
            scroll_view_recalc_size(self.as_window());
        }
        let top = w.get_wnd_pos().y;
        let bottom = top + w.get_height();
        let view_top = scroll_bar.get_scroll_pos() as f32;
        let view_bottom = view_top + self.get_height();
        if top < view_top {
            self.set_current_scroll_pos(floor(top));
        } else if bottom > view_bottom {
            self.set_current_scroll_pos(floor(bottom - self.get_height()));
        }
    }

    fn force_update(&self) {
        self.sv().need_recalc.set(true);
    }

    fn get_current_scroll_pos(&self) -> i32 {
        part(&self.sv().scroll_bar).map_or(0, |scroll_bar| scroll_bar.get_scroll_pos())
    }

    fn set_current_scroll_pos(&self, pos: i32) {
        let sv = self.sv();
        if sv.need_recalc.get() {
            scroll_view_recalc_size(self.as_window());
        }
        if let Some(scroll_bar) = part(&sv.scroll_bar) {
            scroll_bar.set_scroll_pos(pos);
            scroll_view_on_scroll_v(self.as_window());
        }
    }

    /// CUIScrollView::Empty.
    fn view_is_empty(&self) -> bool {
        part(&self.sv().pad).is_none_or(|pad| pad.children().is_empty())
    }

    /// The number of windows in the view.
    fn get_size(&self) -> usize {
        part(&self.sv().pad).map_or(0, |pad| pad.children().len())
    }

    fn get_item(&self, index: usize) -> Option<Wnd> {
        part(&self.sv().pad).and_then(|pad| pad.children().get(index).cloned())
    }

    fn get_selected(&self) -> Option<Wnd> {
        self.sv().selected.borrow().as_ref().and_then(Weak::upgrade)
    }

    fn pad(&self) -> Option<Wnd> {
        part(&self.sv().pad)
    }

    fn scroll_bar(&self) -> Option<Wnd> {
        part(&self.sv().scroll_bar)
    }
}

impl<T: Window + ?Sized> ScrollViewExt for T {}

fn set_view_selected(sv: &ScrollViewData, w: Option<&dyn Window>) {
    *sv.selected.borrow_mut() = w.map(|w| Rc::downgrade(&w.rc()));
}

pub fn scroll_view_set_selected(this: &dyn Window, w: Option<&dyn Window>) {
    let Some(sv) = try_data::<ScrollViewData>(this) else {
        return;
    };
    if sv.items_selectable.get() {
        set_view_selected(sv, w);
    }
}

pub fn scroll_view_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    msg: i32,
    data_: Option<&dyn Any>,
) {
    let sv = data::<ScrollViewData>(this);
    if is_part(&sv.scroll_bar, sender) && msg == msg::SCROLLBAR_VSCROLL {
        scroll_view_on_scroll_v(this);
        return;
    }
    if msg == msg::CHILD_CHANGED_SIZE && sender.is_some_and(|s| this.is_added(s)) {
        sv.need_recalc.set(true);
    }
    window_send_message(this, sender, msg, data_);
}

pub fn scroll_view_update(this: &dyn Window) {
    if data::<ScrollViewData>(this).need_recalc.get() {
        scroll_view_recalc_size(this);
    }
    window_update(this);
}

pub fn scroll_view_draw(this: &dyn Window) {
    let sv = data::<ScrollViewData>(this);
    if sv.need_recalc.get() {
        scroll_view_recalc_size(this);
    }
    let Some(pad) = part(&sv.pad) else { return };
    let mut visible = this.get_absolute_rect();
    visible.y1 += sv.up_indent.get();
    visible.y2 -= sv.down_indent.get();
    with_ui(|ui| ui.push_scissor(&visible));
    for it in pad.children() {
        if it.is_shown() && visible.intersects(&it.get_absolute_rect()) {
            it.draw();
        }
    }
    with_ui(|ui| ui.pop_scissor());
    if scroll_view_need_show_scroll_bar(this) {
        if let Some(scroll_bar) = part(&sv.scroll_bar) {
            scroll_bar.draw();
        }
    }
}

pub fn scroll_view_on_mouse_action(this: &dyn Window, x: f32, y: f32, mouse_action: i32) -> bool {
    if window_on_mouse_action(this, x, y, mouse_action) {
        return true;
    }
    let Some(scroll_bar) = part(&data::<ScrollViewData>(this).scroll_bar) else {
        return false;
    };
    if mouse_action == msg::WINDOW_MOUSE_WHEEL_UP {
        scroll_bar.try_scroll_dec(true);
        scroll_view_on_scroll_v(this);
        return true;
    }
    if mouse_action == msg::WINDOW_MOUSE_WHEEL_DOWN {
        scroll_bar.try_scroll_inc(true);
        scroll_view_on_scroll_v(this);
        return true;
    }
    false
}

window_type! {
    /// CUIScrollView: children stacked vertically in a scrolling pad.
    pub struct ScrollView { sv: ScrollViewData }
    update => scroll_view_update,
    draw => scroll_view_draw,
    on_mouse_action => scroll_view_on_mouse_action,
    send_message => scroll_view_send_message,
}

impl ScrollView {
    pub fn new(window_name: &str) -> Rc<ScrollView> {
        make(ScrollView {
            base: WindowBase::new(window_name),
            sv: ScrollViewData::default(),
        })
    }
}

// --- FrameWindow -------------------------------------------------------------------------------

/// CUIFrameWindow's data.
pub struct FrameWindowData {
    pieces: RefCell<[StaticItem; 9]>,
    has_pieces: Cell<bool>,
    color: Cell<Color>,
}

impl Default for FrameWindowData {
    fn default() -> FrameWindowData {
        FrameWindowData {
            pieces: RefCell::new(Default::default()),
            has_pieces: Cell::new(false),
            color: Cell::new(WHITE),
        }
    }
}

fn has_texture(id: &str) -> bool {
    with_ui(|ui| ui.textures.find(id).is_some()).unwrap_or(false)
}

/// CUIFrameWindow's methods that are not virtual.
pub trait FrameWindowExt: Window {
    /// CUIFrameWindow::InitTexture: the nine pieces of a base name.
    fn init_frame_texture(&self, base_name: &str) {
        const SUFFIXES: [&str; 9] = ["_lt", "_t", "_rt", "_l", "_back", "_r", "_lb", "_b", "_rb"];
        let fw = data::<FrameWindowData>(self.as_window());
        let mut has_pieces = true;
        for (piece, suffix) in fw.pieces.borrow_mut().iter_mut().zip(SUFFIXES) {
            let name = format!("{base_name}{suffix}");
            piece.init(&name, "hud\\default");
            if !has_texture(&name) {
                has_pieces = false;
            }
        }
        fw.has_pieces.set(has_pieces);
        if !has_pieces {
            // No frame pieces: the base name as one stretched texture.
            fw.pieces.borrow_mut()[4].init(base_name, "hud\\default");
        }
    }

    /// CUIFrameWindow::SetTextureColor.
    fn set_frame_color(&self, c: Color) {
        data::<FrameWindowData>(self.as_window()).color.set(c);
    }
}

impl<T: Window + ?Sized> FrameWindowExt for T {}

pub fn frame_window_draw(this: &dyn Window) {
    let fw = data::<FrameWindowData>(this);
    let r = this.get_absolute_rect();
    let wnd_size = this.get_wnd_size();
    let color = fw.color.get();
    {
        let pieces = fw.pieces.borrow();
        if !fw.has_pieces.get() {
            pieces[4].render(Vec2::new(r.x1, r.y1), wnd_size, color);
        } else {
            let (lt, rb) = (pieces[0].native_size(), pieces[8].native_size());
            let (left, top, right, bottom) = (lt.x, lt.y, rb.x, rb.y);
            let inner_w = max_f32(0.0, wnd_size.x - left - right);
            let inner_h = max_f32(0.0, wnd_size.y - top - bottom);
            // corners
            pieces[0].render(Vec2::new(r.x1, r.y1), lt, color);
            pieces[2].render(Vec2::new(r.x2 - right, r.y1), Vec2::new(right, top), color);
            pieces[6].render(
                Vec2::new(r.x1, r.y2 - bottom),
                Vec2::new(left, bottom),
                color,
            );
            pieces[8].render(Vec2::new(r.x2 - right, r.y2 - bottom), rb, color);
            // edges and the middle, stretched (the originals tile; stretching the thin pieces
            // looks the same)
            pieces[1].render(Vec2::new(r.x1 + left, r.y1), Vec2::new(inner_w, top), color);
            pieces[7].render(
                Vec2::new(r.x1 + left, r.y2 - bottom),
                Vec2::new(inner_w, bottom),
                color,
            );
            pieces[3].render(Vec2::new(r.x1, r.y1 + top), Vec2::new(left, inner_h), color);
            pieces[5].render(
                Vec2::new(r.x2 - right, r.y1 + top),
                Vec2::new(right, inner_h),
                color,
            );
            pieces[4].render(
                Vec2::new(r.x1 + left, r.y1 + top),
                Vec2::new(inner_w, inner_h),
                color,
            );
        }
    }
    window_draw(this);
}

window_type! {
    /// CUIFrameWindow: a 9-piece frame (_lt _t _rt _l _back _r _lb _b _rb) stretched to the
    /// window.
    pub struct FrameWindow { fw: FrameWindowData }
    draw => frame_window_draw,
}

impl FrameWindow {
    pub fn new(window_name: &str) -> Rc<FrameWindow> {
        make(FrameWindow {
            base: WindowBase::new(window_name),
            fw: FrameWindowData::default(),
        })
    }
}

// --- FrameLine ---------------------------------------------------------------------------------

/// CUIFrameLineWnd's data.
pub struct FrameLineData {
    begin: RefCell<StaticItem>,
    back: RefCell<StaticItem>,
    end: RefCell<StaticItem>,
    has_texture: Cell<bool>,
    vertical: Cell<bool>,
    stretch: Cell<bool>,
    color: Cell<Color>,
    title: Part,
}

impl Default for FrameLineData {
    fn default() -> FrameLineData {
        FrameLineData {
            begin: RefCell::new(StaticItem::default()),
            back: RefCell::new(StaticItem::default()),
            end: RefCell::new(StaticItem::default()),
            has_texture: Cell::new(false),
            vertical: Cell::new(false),
            stretch: Cell::new(true),
            color: Cell::new(WHITE),
            title: RefCell::new(None),
        }
    }
}

/// CUIFrameLineWnd's methods that are not virtual (an edit box and a track bar have them too).
pub trait FrameLineExt: Window {
    fn fl(&self) -> &FrameLineData {
        data::<FrameLineData>(self.as_window())
    }

    /// CUIFrameLineWnd::InitTexture: the _b, _back and _e pieces of a base name.
    fn init_line_texture(&self, base_name: &str) {
        let fl = self.fl();
        if has_texture(&format!("{base_name}_back")) {
            fl.begin
                .borrow_mut()
                .init(&format!("{base_name}_b"), "hud\\default");
            fl.back
                .borrow_mut()
                .init(&format!("{base_name}_back"), "hud\\default");
            fl.end
                .borrow_mut()
                .init(&format!("{base_name}_e"), "hud\\default");
        } else {
            fl.back.borrow_mut().init(base_name, "hud\\default");
            *fl.begin.borrow_mut() = StaticItem::default();
            *fl.end.borrow_mut() = StaticItem::default();
        }
        fl.has_texture.set(true);
    }

    fn set_line_vertical(&self, v: bool) {
        self.fl().vertical.set(v);
    }

    fn set_line_stretch(&self, s: bool) {
        self.fl().stretch.set(s);
    }

    /// CUIFrameLineWnd::SetTextureColor.
    fn set_line_color(&self, c: Color) {
        self.fl().color.set(c);
    }

    /// The line's title, made when first asked for.
    fn title(&self) -> Wnd {
        let fl = self.fl();
        if let Some(title) = part(&fl.title) {
            return title;
        }
        let title: Wnd = Static::new("title");
        own_child(self.as_window(), &title);
        *fl.title.borrow_mut() = Some(title.clone());
        title
    }
}

impl<T: Window + ?Sized> FrameLineExt for T {}

pub fn frame_line_draw(this: &dyn Window) {
    let fl = data::<FrameLineData>(this);
    if fl.has_texture.get() {
        let r = this.get_absolute_rect();
        let wnd_size = this.get_wnd_size();
        let color = fl.color.get();
        let (begin, back, end) = (fl.begin.borrow(), fl.back.borrow(), fl.end.borrow());
        let (b, e) = (begin.native_size(), end.native_size());
        if !fl.vertical.get() {
            let h = if fl.stretch.get() {
                wnd_size.y
            } else {
                max_f32(b.y, back.native_size().y)
            };
            let mut x = r.x1;
            if begin.has_texture() && b.x > 0.0 {
                begin.render(Vec2::new(x, r.y1), Vec2::new(b.x, h), color);
                x += b.x;
            }
            let end_width = if end.has_texture() { e.x } else { 0.0 };
            let middle = max_f32(0.0, r.x2 - end_width - x);
            if middle > 0.0 {
                back.render(Vec2::new(x, r.y1), Vec2::new(middle, h), color);
            }
            if end.has_texture() && end_width > 0.0 {
                end.render(
                    Vec2::new(r.x2 - end_width, r.y1),
                    Vec2::new(end_width, h),
                    color,
                );
            }
        } else {
            let w = if fl.stretch.get() {
                wnd_size.x
            } else {
                max_f32(b.x, back.native_size().x)
            };
            let mut y = r.y1;
            if begin.has_texture() && b.y > 0.0 {
                begin.render(Vec2::new(r.x1, y), Vec2::new(w, b.y), color);
                y += b.y;
            }
            let end_height = if end.has_texture() { e.y } else { 0.0 };
            let middle = max_f32(0.0, r.y2 - end_height - y);
            if middle > 0.0 {
                back.render(Vec2::new(r.x1, y), Vec2::new(w, middle), color);
            }
            if end.has_texture() && end_height > 0.0 {
                end.render(
                    Vec2::new(r.x1, r.y2 - end_height),
                    Vec2::new(w, end_height),
                    color,
                );
            }
        }
    }
    window_draw(this);
}

window_type! {
    /// CUIFrameLineWnd: a line of _b, tiled _back, _e pieces (horizontal or vertical), with a
    /// title.
    pub struct FrameLine { fl: FrameLineData }
    draw => frame_line_draw,
}

impl FrameLine {
    pub fn new(window_name: &str) -> Rc<FrameLine> {
        make(FrameLine {
            base: WindowBase::new(window_name),
            fl: FrameLineData::default(),
        })
    }
}

// --- ProgressBar -------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProgressMode {
    #[default]
    Horizontal,
    Vertical,
    Back,
    Down,
    FromCenter,
    VertFromCenter,
}

/// CUIProgressBar's data.
pub struct ProgressBarData {
    pub mode: Cell<ProgressMode>,
    pub inertion: Cell<f32>,
    pub min_color: Cell<Color>,
    pub middle_color: Cell<Color>,
    pub max_color: Cell<Color>,
    pub use_color: Cell<bool>,
    progress: Part,
    background: Part,
    min_pos: Cell<f32>,
    max_pos: Cell<f32>,
    progress_pos: Cell<f32>,
    shown_pos: Cell<f32>,
    progress_size: Cell<Vec2>,
}

impl Default for ProgressBarData {
    fn default() -> ProgressBarData {
        ProgressBarData {
            mode: Cell::new(ProgressMode::Horizontal),
            inertion: Cell::new(0.0),
            min_color: Cell::new(WHITE),
            middle_color: Cell::new(WHITE),
            max_color: Cell::new(WHITE),
            use_color: Cell::new(false),
            progress: RefCell::new(None),
            background: RefCell::new(None),
            min_pos: Cell::new(0.0),
            max_pos: Cell::new(1.0),
            progress_pos: Cell::new(0.0),
            shown_pos: Cell::new(0.0),
            progress_size: Cell::new(Vec2::default()),
        }
    }
}

/// CUIProgressBar's methods that are not virtual.
pub trait ProgressBarExt: Window {
    fn pb(&self) -> &ProgressBarData {
        data::<ProgressBarData>(self.as_window())
    }

    fn set_progress_range(&self, min: f32, max: f32) {
        let pb = self.pb();
        pb.min_pos.set(min);
        pb.max_pos.set(max);
        self.set_progress_pos(pb.progress_pos.get());
    }

    fn set_progress_pos(&self, pos: f32) {
        let pb = self.pb();
        pb.progress_pos
            .set(clamp_f32(pos, pb.min_pos.get(), pb.max_pos.get()));
        if pb.inertion.get() <= 0.0 {
            pb.shown_pos.set(pb.progress_pos.get());
        }
    }

    fn get_progress_pos(&self) -> f32 {
        self.pb().progress_pos.get()
    }

    fn get_progress_range(&self) -> (f32, f32) {
        (self.pb().min_pos.get(), self.pb().max_pos.get())
    }

    /// The static that is the bar.
    fn progress(&self) -> Wnd {
        part(&self.pb().progress).expect("a progress bar's bar")
    }

    fn background(&self) -> Wnd {
        part(&self.pb().background).expect("a progress bar's background")
    }
}

impl<T: Window + ?Sized> ProgressBarExt for T {}

/// What CUIProgressBar's constructor does.
pub fn progress_bar_construct(this: &dyn Window) {
    let pb = data::<ProgressBarData>(this);
    let progress: Wnd = Static::new("progress");
    own_child(this, &progress);
    progress.set_stretch_texture(true);
    let background: Wnd = Static::new("background");
    own_child(this, &background);
    background.set_stretch_texture(true);
    *pb.progress.borrow_mut() = Some(progress);
    *pb.background.borrow_mut() = Some(background);
}

fn progress_bar_keep_size(this: &dyn Window) {
    let pb = data::<ProgressBarData>(this);
    let size = pb.progress_size.get();
    if size.x <= 0.0 && size.y <= 0.0 {
        pb.progress_size.set(this.progress().get_wnd_size());
    }
}

pub fn progress_bar_update(this: &dyn Window) {
    window_update(this);
    let pb = data::<ProgressBarData>(this);
    if pb.inertion.get() > 0.0 {
        let d = pb.progress_pos.get() - pb.shown_pos.get();
        pb.shown_pos
            .set(pb.shown_pos.get() + d * min_f32(1.0, pb.inertion.get()));
    } else {
        pb.shown_pos.set(pb.progress_pos.get());
    }
    progress_bar_keep_size(this);
}

fn lerp_color(a: Color, b: Color, k: f32) -> Color {
    let ch = |shift: u32| {
        let (va, vb) = (((a >> shift) & 0xFF) as f32, ((b >> shift) & 0xFF) as f32);
        (va + (vb - va) * k) as u32 & 0xFF
    };
    color_argb(ch(24), ch(16), ch(8), ch(0))
}

pub fn progress_bar_draw(this: &dyn Window) {
    let pb = data::<ProgressBarData>(this);
    progress_bar_keep_size(this);
    let (progress, background) = (this.progress(), this.background());
    if background.st().item.borrow().has_texture() {
        background.draw();
    }
    let range = pb.max_pos.get() - pb.min_pos.get();
    let t = if range > 0.0 {
        clamp_f32((pb.shown_pos.get() - pb.min_pos.get()) / range, 0.0, 1.0)
    } else {
        0.0
    };
    if pb.use_color.get() {
        progress.set_texture_color(if t < 0.5 {
            lerp_color(pb.min_color.get(), pb.middle_color.get(), t * 2.0)
        } else {
            lerp_color(pb.middle_color.get(), pb.max_color.get(), (t - 0.5) * 2.0)
        });
    }
    let progress_size = pb.progress_size.get();
    let mut size = progress_size;
    let mut pos = progress.get_wnd_pos();
    let full = progress.get_texture_rect();
    let mut texels = full;
    match pb.mode.get() {
        ProgressMode::Horizontal => {
            size.x *= t;
            texels.x2 = full.x1 + full.width() * t;
        }
        ProgressMode::Back => {
            size.x *= t;
            pos.x += progress_size.x - size.x;
            texels.x1 = full.x2 - full.width() * t;
        }
        ProgressMode::Vertical => {
            size.y *= t;
            pos.y += progress_size.y - size.y;
            texels.y1 = full.y2 - full.height() * t;
        }
        ProgressMode::Down => {
            size.y *= t;
            texels.y2 = full.y1 + full.height() * t;
        }
        ProgressMode::FromCenter => {
            size.x *= t;
            pos.x += (progress_size.x - size.x) / 2.0;
        }
        ProgressMode::VertFromCenter => {
            size.y *= t;
            pos.y += (progress_size.y - size.y) / 2.0;
        }
    }
    if size.x > 0.0 && size.y > 0.0 && progress.st().item.borrow().has_texture() {
        let r = this.get_absolute_rect();
        let mut item = progress.st().item.borrow().clone();
        if full.width() > 0.0 {
            item.set_texture_rect(texels);
        }
        item.render(
            Vec2::new(r.x1 + pos.x, r.y1 + pos.y),
            size,
            progress.get_texture_color(),
        );
    }
    for c in this.children() {
        if !c.is(&*progress) && !c.is(&*background) && c.is_shown() {
            c.draw();
        }
    }
}

window_type! {
    /// CUIProgressBar: a bar filling with its position between min and max.
    pub struct ProgressBar { pb: ProgressBarData }
    draw => progress_bar_draw,
    update => progress_bar_update,
}

impl ProgressBar {
    pub fn new(window_name: &str) -> Rc<ProgressBar> {
        let bar = make(ProgressBar {
            base: WindowBase::new(window_name),
            pb: ProgressBarData::default(),
        });
        progress_bar_construct(&*bar);
        bar
    }
}

// --- TabControl --------------------------------------------------------------------------------

/// CUITabControl's data.
pub struct TabControlData {
    pub radio: Cell<bool>,
    tabs: RefCell<Vec<(Wnd, String)>>,
    active: Cell<i32>,
    backup_id: RefCell<String>,
}

impl Default for TabControlData {
    fn default() -> TabControlData {
        TabControlData {
            radio: Cell::new(false),
            tabs: RefCell::new(Vec::new()),
            active: Cell::new(-1),
            backup_id: RefCell::new(String::new()),
        }
    }
}

/// CUITabControl's methods that are not virtual.
pub trait TabControlExt: Window {
    fn tab(&self) -> &TabControlData {
        data::<TabControlData>(self.as_window())
    }

    /// CUITabControl::AddItem: a three-state button as the next tab.
    fn add_tab(&self, button: &Wnd, id: &str) {
        let this = self.as_window();
        button.set_auto_delete(true);
        button.set_switch(true);
        button.set_window_name(id);
        this.attach_child(button);
        button.set_message_target(Some(this));
        self.tab()
            .tabs
            .borrow_mut()
            .push((button.clone(), id.to_string()));
        if self.tab().active.get() < 0 {
            self.set_active_tab_by_index(0);
        }
    }

    fn set_active_tab(&self, id: &str) {
        let index = self
            .tab()
            .tabs
            .borrow()
            .iter()
            .position(|(_, tab_id)| tab_id == id);
        if let Some(index) = index {
            self.set_active_tab_by_index(index as i32);
        }
    }

    fn get_active_id(&self) -> String {
        let tab = self.tab();
        usize::try_from(tab.active.get())
            .ok()
            .and_then(|active| tab.tabs.borrow().get(active).map(|(_, id)| id.clone()))
            .unwrap_or_default()
    }

    fn get_active_index(&self) -> i32 {
        self.tab().active.get()
    }

    fn set_active_tab_by_index(&self, index: i32) {
        let tab = self.tab();
        let tabs = tab.tabs.borrow().clone();
        if index < 0 || index >= tabs.len() as i32 {
            return;
        }
        tab.active.set(index);
        for (i, (button, _)) in tabs.iter().enumerate() {
            button.set_button_state(if i as i32 == index {
                ButtonState::Pushed
            } else {
                ButtonState::Normal
            });
        }
        self.notify(msg::TAB_CHANGED);
    }

    fn get_button_by_id(&self, id: &str) -> Option<Wnd> {
        self.tab()
            .tabs
            .borrow()
            .iter()
            .find(|(_, tab_id)| tab_id == id)
            .map(|(button, _)| button.clone())
    }

    fn get_tabs_count(&self) -> i32 {
        self.tab().tabs.borrow().len() as i32
    }
}

impl<T: Window + ?Sized> TabControlExt for T {}

pub fn tab_control_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    msg: i32,
    data_: Option<&dyn Any>,
) {
    if msg == msg::BUTTON_CLICKED {
        let index = sender.and_then(|s| {
            data::<TabControlData>(this)
                .tabs
                .borrow()
                .iter()
                .position(|(button, _)| button.is(s))
        });
        if let Some(index) = index {
            this.set_active_tab_by_index(index as i32);
            return;
        }
    }
    window_send_message(this, sender, msg, data_);
}

pub fn tab_control_on_keyboard_action(this: &dyn Window, dik: i32, keyboard_action: i32) -> bool {
    if window_on_keyboard_action(this, dik, keyboard_action) {
        return true;
    }
    let tab = data::<TabControlData>(this);
    let count = tab.tabs.borrow().len() as i32;
    if keyboard_action == msg::WINDOW_KEY_PRESSED && dik == DIK_TAB && count > 0 {
        this.set_active_tab_by_index((tab.active.get() + 1) % count);
        return true;
    }
    false
}

/// CUITabControl::SetCurrentOptValue: the token's name is the tab's id.
pub fn tab_control_set_current_opt_value(this: &dyn Window) {
    this.set_active_tab(&this.get_opt_token_value());
}

pub fn tab_control_save_back_up_opt_value(this: &dyn Window) {
    *data::<TabControlData>(this).backup_id.borrow_mut() = this.get_active_id();
}

pub fn tab_control_save_opt_value(this: &dyn Window) {
    this.save_opt_string_value(&this.get_active_id());
}

pub fn tab_control_undo_opt_value(this: &dyn Window) {
    let id = data::<TabControlData>(this).backup_id.borrow().clone();
    this.set_active_tab(&id);
}

pub fn tab_control_is_changed_opt_value(this: &dyn Window) -> bool {
    *data::<TabControlData>(this).backup_id.borrow() != this.get_active_id()
}

window_type! {
    /// CUITabControl: a row of 3t buttons, one active (TAB_CHANGED). A radio tab control on a
    /// token option: the tab ids are the token names.
    pub struct TabControl { tab: TabControlData }
    send_message => tab_control_send_message,
    on_keyboard_action => tab_control_on_keyboard_action,
    set_current_opt_value => tab_control_set_current_opt_value,
    save_back_up_opt_value => tab_control_save_back_up_opt_value,
    save_opt_value => tab_control_save_opt_value,
    undo_opt_value => tab_control_undo_opt_value,
    is_changed_opt_value => tab_control_is_changed_opt_value,
}

impl TabControl {
    pub fn new(window_name: &str) -> Rc<TabControl> {
        make(TabControl {
            base: WindowBase::new(window_name),
            tab: TabControlData::default(),
        })
    }
}

// --- ListBoxItem -------------------------------------------------------------------------------

/// CUIListBoxItem's data.
pub struct ListBoxItemData {
    /// The script side keeps its own object here; a combo box its entry's tag.
    pub tag: Cell<isize>,
    text_item: Part,
    fields: RefCell<Vec<Wnd>>,
    field_x: Cell<f32>,
    selected: Cell<bool>,
    text_color: Cell<Color>,
}

impl Default for ListBoxItemData {
    fn default() -> ListBoxItemData {
        ListBoxItemData {
            tag: Cell::new(0),
            text_item: RefCell::new(None),
            fields: RefCell::new(Vec::new()),
            field_x: Cell::new(0.0),
            selected: Cell::new(false),
            text_color: Cell::new(WHITE),
        }
    }
}

/// CUIListBoxItem's methods that are not virtual.
pub trait ListBoxItemExt: Window {
    fn li(&self) -> &ListBoxItemData {
        data::<ListBoxItemData>(self.as_window())
    }

    fn get_text_item(&self) -> Wnd {
        part(&self.li().text_item).expect("a list box item's text")
    }

    fn add_text_field(&self, text: &str, width: f32) -> Wnd {
        let li = self.li();
        let text_item = self.get_text_item();
        if li.field_x.get() <= 0.0 {
            li.field_x.set(text_item.get_width());
        }
        let field: Wnd = Static::new("field");
        own_child(self.as_window(), &field);
        field.enable(false);
        field.set_wnd_pos(Vec2::new(li.field_x.get(), 0.0));
        field.set_wnd_size(Vec2::new(width, self.get_height()));
        field.set_font(text_item.get_font());
        field.set_text_color(li.text_color.get());
        field.set_v_text_alignment(VTextAlign::Center);
        field.set_text(text);
        li.field_x.set(li.field_x.get() + width);
        li.fields.borrow_mut().push(field.clone());
        field
    }

    /// CUIListBoxItem::SetSelected.
    fn set_item_selected(&self, selected: bool) {
        self.li().selected.set(selected);
    }

    fn is_item_selected(&self) -> bool {
        self.li().selected.get()
    }

    /// CUIListBoxItem::SetTextColor: the text's and every field's.
    fn set_item_text_color(&self, c: Color) {
        let li = self.li();
        li.text_color.set(c);
        self.get_text_item().set_text_color(c);
        for f in li.fields.borrow().iter() {
            f.set_text_color(c);
        }
    }
}

impl<T: Window + ?Sized> ListBoxItemExt for T {}

fn list_box_item_size_text(this: &dyn Window) {
    let text_item = this.get_text_item();
    if text_item.get_width() <= 0.0 {
        text_item.set_wnd_size(Vec2::new(this.get_width(), this.get_height()));
    }
}

pub fn list_box_item_update(this: &dyn Window) {
    button3t_update(this);
    list_box_item_size_text(this);
}

pub fn list_box_item_draw(this: &dyn Window) {
    list_box_item_size_text(this);
    // The line's background shows while selected or under the cursor.
    if data::<ListBoxItemData>(this).selected.get() || this.cursor_over_window() {
        button3t_draw_texture(this);
    }
    window_draw(this);
}

pub fn list_box_item_on_mouse_action(this: &dyn Window, x: f32, y: f32, mouse_action: i32) -> bool {
    if mouse_action == msg::WINDOW_LBUTTON_DOWN {
        this.notify(msg::LIST_ITEM_SELECT);
        return true;
    }
    if mouse_action == msg::WINDOW_LBUTTON_DB_CLICK {
        if let Some(target) = this.get_message_target() {
            target.send_message(Some(this), msg::LIST_ITEM_SELECT, None);
            target.send_message(Some(this), msg::WINDOW_LBUTTON_DB_CLICK, None);
        }
        return true;
    }
    window_on_mouse_action(this, x, y, mouse_action)
}

window_type! {
    /// CUIListBoxItem: a row of a list box with text fields.
    pub struct ListBoxItem { st: StaticData, btn: ButtonData, b3: Button3tData, li: ListBoxItemData }
    on_keyboard_action => button_on_keyboard_action,
    on_focus_lost => button_on_focus_lost,
    draw_texture => button3t_draw_texture,
    on_focus_receive => button3t_on_focus_receive,
    on_click => button3t_on_click,
    update => list_box_item_update,
    draw => list_box_item_draw,
    on_mouse_action => list_box_item_on_mouse_action,
}

impl ListBoxItem {
    pub fn new(height: f32) -> Rc<ListBoxItem> {
        let item = make(ListBoxItem {
            base: WindowBase::new("CUIListBoxItem"),
            st: StaticData::default(),
            btn: ButtonData::default(),
            b3: Button3tData::default(),
            li: ListBoxItemData::default(),
        });
        button_construct(&*item);
        item.set_wnd_size(Vec2::new(0.0, height));
        item.set_switch(false);
        let text_item: Wnd = Static::new("text");
        own_child(&*item, &text_item);
        text_item.set_wnd_pos(Vec2::new(0.0, 0.0));
        text_item.set_wnd_size(Vec2::new(0.0, height));
        text_item.set_v_text_alignment(VTextAlign::Center);
        text_item.set_text_alignment(TextAlign::Left);
        text_item.set_text_complex_mode(false);
        // text fields take no mouse input
        text_item.enable(false);
        *item.li.text_item.borrow_mut() = Some(text_item);
        item
    }
}

// --- ListBox -----------------------------------------------------------------------------------

/// CUIListBox's data.
pub struct ListBoxData {
    pub item_height: Cell<f32>,
    pub font: RefCell<Option<Rc<Font>>>,
    pub text_color: Cell<Color>,
    pub show_selected: Cell<bool>,
    pub item_texture: RefCell<String>,
}

impl Default for ListBoxData {
    fn default() -> ListBoxData {
        ListBoxData {
            item_height: Cell::new(20.0),
            font: RefCell::new(None),
            text_color: Cell::new(WHITE),
            show_selected: Cell::new(true),
            item_texture: RefCell::new("ui_listline".to_string()),
        }
    }
}

/// CUIListBox's methods that are not virtual.
pub trait ListBoxExt: Window {
    fn lb(&self) -> &ListBoxData {
        data::<ListBoxData>(self.as_window())
    }

    fn add_text_item(&self, text: &str) -> Wnd {
        let lb = self.lb();
        let item: Wnd = ListBoxItem::new(lb.item_height.get());
        let font = lb
            .font
            .borrow()
            .clone()
            .or_else(|| with_ui(|ui| ui.fonts.default_font().cloned()).flatten());
        item.get_text_item().set_font(font);
        item.get_text_item().set_text(text);
        item.set_item_text_color(lb.text_color.get());
        self.add_existing_item(&item);
        item
    }

    fn add_existing_item(&self, item: &Wnd) {
        let lb = self.lb();
        let texture = lb.item_texture.borrow().clone();
        item.init_3t_texture(&texture);
        item.set_width(self.get_desired_child_width());
        if item.get_height() <= 0.0 {
            item.set_height(lb.item_height.get());
        }
        let text_item = item.get_text_item();
        text_item.set_wnd_size(Vec2::new(item.get_width(), item.get_height()));
        let font = lb.font.borrow().clone();
        if text_item.get_font().is_none() && font.is_some() {
            text_item.set_font(font);
        }
        item.set_message_target(Some(self.as_window()));
        self.add_window(item, true);
    }

    fn remove_item(&self, item: &dyn Window) {
        if self
            .get_selected()
            .is_some_and(|selected| selected.is(item))
        {
            set_view_selected(self.sv(), None);
        }
        self.remove_window(item);
    }

    fn remove_all(&self) {
        self.clear_view();
    }

    /// The selected item. (The C++ takes whatever is selected for an item; a window in the
    /// list that isn't one is not given here.)
    fn get_selected_item(&self) -> Option<Wnd> {
        self.get_selected()
            .filter(|w| try_data::<ListBoxItemData>(&**w).is_some())
    }

    fn get_selected_index(&self) -> i32 {
        let (Some(pad), Some(selected)) = (self.pad(), self.get_selected()) else {
            return -1;
        };
        pad.children()
            .iter()
            .position(|it| it.is(&*selected))
            .map_or(-1, |i| i as i32)
    }

    fn set_selected_index(&self, index: i32) {
        let item = self.get_item_by_index(index);
        self.set_selected(item.as_deref());
    }

    fn get_item_by_index(&self, index: i32) -> Option<Wnd> {
        self.get_item(index.max(0) as usize)
            .filter(|w| try_data::<ListBoxItemData>(&**w).is_some())
    }

    fn get_selected_text(&self) -> String {
        self.get_selected_item()
            .map_or_else(String::new, |item| item.get_text_item().get_text())
    }

    fn show_selected_item(&self, show: bool) {
        self.lb().show_selected.set(show);
    }
}

impl<T: Window + ?Sized> ListBoxExt for T {}

pub fn list_box_set_selected(this: &dyn Window, w: Option<&dyn Window>) {
    let show = data::<ListBoxData>(this).show_selected.get();
    if let Some(pad) = this.pad() {
        for it in pad.children() {
            if let Some(li) = try_data::<ListBoxItemData>(&*it) {
                li.selected.set(w.is_some_and(|w| it.is(w)) && show);
            }
        }
    }
    set_view_selected(this.sv(), w);
}

pub fn list_box_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    msg: i32,
    data_: Option<&dyn Any>,
) {
    let from_item = sender.is_some_and(|s| this.is_added(s));
    if msg == msg::LIST_ITEM_SELECT && from_item {
        this.set_selected(sender);
        if let Some(target) = this.get_message_target() {
            target.send_message(Some(this), msg::LIST_ITEM_SELECT, None);
            target.send_message(Some(this), msg::LIST_ITEM_CLICKED, None);
        }
        return;
    }
    if msg == msg::WINDOW_LBUTTON_DB_CLICK && from_item {
        this.notify(msg::WINDOW_LBUTTON_DB_CLICK);
        return;
    }
    scroll_view_send_message(this, sender, msg, data_);
}

window_type! {
    /// CUIListBox: a scroll view of selectable items (LIST_ITEM_SELECT, LIST_ITEM_CLICKED).
    pub struct ListBox { sv: ScrollViewData, lb: ListBoxData }
    update => scroll_view_update,
    draw => scroll_view_draw,
    on_mouse_action => scroll_view_on_mouse_action,
    set_selected => list_box_set_selected,
    send_message => list_box_send_message,
}

impl ListBox {
    pub fn new(window_name: &str) -> Rc<ListBox> {
        let list = make(ListBox {
            base: WindowBase::new(window_name),
            sv: ScrollViewData::default(),
            lb: ListBoxData::default(),
        });
        list.sv.items_selectable.set(true);
        list
    }
}

// --- EditBox -----------------------------------------------------------------------------------

/// CUIEditBox's data.
#[derive(Default)]
pub struct EditBoxData {
    pub max_symbols: Cell<i32>,
    pub numbers_only: Cell<bool>,
    pub read_only: Cell<bool>,
    pub file_name_mode: Cell<bool>,
    pub password: Cell<bool>,
    text: Part,
    focused: Cell<bool>,
    cursor_blink_start: Cell<u32>,
}

/// CUIEditBox's methods that are not virtual.
pub trait EditBoxExt: Window {
    fn eb(&self) -> &EditBoxData {
        data::<EditBoxData>(self.as_window())
    }

    /// The static that shows the text.
    fn text_static(&self) -> Wnd {
        part(&self.eb().text).expect("an edit box's text")
    }

    /// CUIEditBox::SetText.
    fn set_edit_text(&self, utf8: &str) {
        self.text_static().set_text(utf8);
    }

    /// CUIEditBox::GetText.
    fn get_edit_text(&self) -> String {
        self.text_static().get_text()
    }

    /// CUIEditBox::SetFont.
    fn set_edit_font(&self, f: Option<Rc<Font>>) {
        self.text_static().set_font(f);
    }

    /// CUIEditBox::SetTextColor.
    fn set_edit_text_color(&self, c: Color) {
        self.text_static().set_text_color(c);
    }

    fn capture_focus(&self, capture: bool) {
        let eb = self.eb();
        eb.focused.set(capture);
        if let Some(parent) = self.get_parent() {
            parent.set_keyboard_capture(Some(self.as_window()), capture);
        }
        eb.cursor_blink_start
            .set(with_ui(|ui| ui.time_ms).unwrap_or(0));
    }

    fn edit_is_focused(&self) -> bool {
        self.eb().focused.get()
    }
}

impl<T: Window + ?Sized> EditBoxExt for T {}

/// What CUIEditBox's constructor does.
pub fn edit_box_construct(this: &dyn Window) {
    let text: Wnd = Static::new("edit_text");
    own_child(this, &text);
    text.set_v_text_alignment(VTextAlign::Center);
    text.set_text_complex_mode(false);
    text.enable(false);
    *data::<EditBoxData>(this).text.borrow_mut() = Some(text);
}

pub fn edit_box_on_mouse_down(this: &dyn Window, mouse_button: i32) -> bool {
    if mouse_button == MOUSE_1 && !data::<EditBoxData>(this).read_only.get() {
        this.capture_focus(true);
        return true;
    }
    false
}

pub fn edit_box_on_keyboard_action(this: &dyn Window, dik: i32, keyboard_action: i32) -> bool {
    if !data::<EditBoxData>(this).focused.get() || keyboard_action != msg::WINDOW_KEY_PRESSED {
        return false;
    }
    match dik {
        DIK_RETURN | DIK_NUMPADENTER => {
            this.capture_focus(false);
            this.notify(msg::EDIT_TEXT_COMMIT);
            true
        }
        DIK_ESCAPE => {
            this.capture_focus(false);
            this.notify(msg::EDIT_TEXT_CANCEL);
            true
        }
        DIK_BACK => {
            let mut t = to_game_bytes(&this.get_edit_text());
            if !t.is_empty() {
                // Remove the last UTF-8 character.
                let mut n = t.len();
                while n > 0 && (t[n - 1] & 0xC0) == 0x80 {
                    n -= 1;
                }
                n = n.saturating_sub(1);
                t.truncate(n);
                this.set_edit_text(&from_game_bytes(&t));
            }
            true
        }
        _ => false,
    }
}

pub fn edit_box_on_text_input(this: &dyn Window, utf8: &str) -> bool {
    let eb = data::<EditBoxData>(this);
    if !eb.focused.get() || eb.read_only.get() {
        return false;
    }
    let typed = to_game_bytes(utf8);
    for &c in &typed {
        if c < 0x20
            || (eb.numbers_only.get() && !c.is_ascii_digit())
            || (eb.file_name_mode.get() && b"\\/:*?\"<>|".contains(&c))
        {
            return true;
        }
    }
    let t = this.get_edit_text();
    if eb.max_symbols.get() > 0
        && (to_game_bytes(&t).len() as i32).wrapping_add(typed.len() as i32) > eb.max_symbols.get()
    {
        return true;
    }
    this.set_edit_text(&format!("{t}{utf8}"));
    true
}

pub fn edit_box_update(this: &dyn Window) {
    window_update(this);
    let eb = data::<EditBoxData>(this);
    let text = this.text_static();
    if text.get_width() <= 0.0 {
        text.set_wnd_size(this.get_wnd_size());
    }
    let password = eb.password.get();
    with_text_of(&*text, |t| t.set_password_mode(password));
    // A click anywhere else drops the focus.
    if eb.focused.get() {
        if let Some(cursor) =
            with_ui(|ui| ui.mouse_down[MOUSE_1 as usize].then_some(ui.cursor)).flatten()
        {
            if !this.get_absolute_rect().contains_point(&cursor) {
                this.capture_focus(false);
            }
        }
    }
}

pub fn edit_box_draw(this: &dyn Window) {
    frame_line_draw(this);
    let eb = data::<EditBoxData>(this);
    let text = this.text_static();
    let (Some(font), Some(now)) = (text.get_font(), with_ui(|ui| ui.time_ms)) else {
        return;
    };
    if eb.focused.get() {
        // A blinking cursor after the text.
        let t = now.wrapping_sub(eb.cursor_blink_start.get());
        if (t / 500) % 2 == 0 {
            let r = text.get_absolute_rect();
            let w = font.width(&text.get_text());
            let h = font.ui_height();
            let offset = with_text_of(&*text, |t| t.get_text_offset());
            draw_text(
                &font,
                "_",
                r.x1 + offset.x + w,
                r.y1 + (text.get_height() - h) / 2.0,
                text.get_text_color(),
                TextAlign::Left,
            );
        }
    }
}

window_type! {
    /// CUIEditBox: a line of typed text (EDIT_TEXT_COMMIT on Enter).
    pub struct EditBox { fl: FrameLineData, eb: EditBoxData }
    on_mouse_down => edit_box_on_mouse_down,
    on_keyboard_action => edit_box_on_keyboard_action,
    on_text_input => edit_box_on_text_input,
    draw => edit_box_draw,
    update => edit_box_update,
}

impl EditBox {
    pub fn new(window_name: &str) -> Rc<EditBox> {
        let edit = make(EditBox {
            base: WindowBase::new(window_name),
            fl: FrameLineData::default(),
            eb: EditBoxData::default(),
        });
        edit_box_construct(&*edit);
        edit
    }
}

// --- ComboBox ----------------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct ComboEntry {
    text: String,
    tag: i32,
    enabled: bool,
}

/// CUIComboBox's data.
pub struct ComboBoxData {
    pub list_length: Cell<i32>,
    pub list_font: RefCell<Option<Rc<Font>>>,
    pub list_font_color: Cell<Color>,
    entries: RefCell<Vec<ComboEntry>>,
    /// the box behind the text (ui_inGame2_combobox_linetext: _b, _back, _e)
    line_frame: Part,
    /// the current entry's text
    line: Part,
    frame: Part,
    list: Part,
    current: Cell<i32>,
    backup_tag: Cell<i32>,
    list_shown: Cell<bool>,
    text_enabled: Cell<Color>,
    text_disabled: Cell<Color>,
}

impl Default for ComboBoxData {
    fn default() -> ComboBoxData {
        ComboBoxData {
            list_length: Cell::new(4),
            list_font: RefCell::new(None),
            list_font_color: Cell::new(WHITE),
            entries: RefCell::new(Vec::new()),
            line_frame: RefCell::new(None),
            line: RefCell::new(None),
            frame: RefCell::new(None),
            list: RefCell::new(None),
            current: Cell::new(-1),
            backup_tag: Cell::new(-1),
            list_shown: Cell::new(false),
            text_enabled: Cell::new(WHITE),
            text_disabled: Cell::new(0xFFAA_AAAA),
        }
    }
}

/// CUIComboBox's methods that are not virtual.
pub trait ComboBoxExt: Window {
    fn cb(&self) -> &ComboBoxData {
        data::<ComboBoxData>(self.as_window())
    }

    fn init_combo_box(&self, pos: Vec2, width: f32) {
        let this = self.as_window();
        let cb = self.cb();
        this.set_wnd_pos(pos);
        if part(&cb.line).is_none() {
            let line_frame: Wnd = FrameLine::new("combo_line_frame");
            own_child(this, &line_frame);
            line_frame.enable(false);
            let line: Wnd = Static::new("combo_line");
            own_child(this, &line);
            line.set_v_text_alignment(VTextAlign::Center);
            line.set_text_complex_mode(false);
            line.enable(false);
            let frame: Wnd = FrameWindow::new("combo_frame");
            own_child(this, &frame);
            let list: Wnd = ListBox::new("combo_list");
            own_child(this, &list);
            list.set_message_target(Some(this));
            *cb.line_frame.borrow_mut() = Some(line_frame);
            *cb.line.borrow_mut() = Some(line);
            *cb.frame.borrow_mut() = Some(frame);
            *cb.list.borrow_mut() = Some(list);
        }
        let (line_frame, line, frame, list) = (
            part(&cb.line_frame).unwrap(),
            part(&cb.line).unwrap(),
            part(&cb.frame).unwrap(),
            part(&cb.list).unwrap(),
        );
        // CUIComboBox::InitComboBox: the line is a frame line (Call of Pripyat's names first,
        // then Shadow of Chernobyl's and Clear Sky's); the list's rows are as high as its line
        // texture.
        // CB_HEIGHT
        let line_size = Vec2::new(width, 20.0);
        this.set_wnd_size(line_size);
        let in_game2 = has_texture("ui_inGame2_combobox_linetext_back");
        line_frame.init_line_texture(if in_game2 {
            "ui_inGame2_combobox_linetext"
        } else {
            "ui_cb_linetext_e"
        });
        line_frame.set_wnd_pos(Vec2::new(0.0, 0.0));
        line_frame.set_wnd_size(line_size);
        line.set_wnd_pos(Vec2::new(5.0, 0.0));
        line.set_wnd_size(Vec2::new(width - 5.0, line_size.y));
        let font = cb
            .list_font
            .borrow()
            .clone()
            .or_else(|| with_ui(|ui| ui.fonts.default_font().cloned()).flatten());
        line.set_font(font);
        let item_height = with_ui(|ui| {
            ui.textures
                .find("ui_inGame2_combobox_line_b")
                .or_else(|| ui.textures.find("ui_cb_listline_b"))
                .map(|row| row.rect.height())
        })
        .flatten()
        .unwrap_or(0.0);
        frame.init_frame_texture(if in_game2 {
            "ui_inGame2_combobox"
        } else {
            "ui_cb_listbox"
        });
        frame.set_wnd_pos(Vec2::new(0.0, line_size.y));
        list.set_wnd_pos(Vec2::new(5.0, line_size.y));
        list.lb().item_height.set(if item_height > 0.0 {
            item_height
        } else {
            line_size.y
        });
        *list.lb().item_texture.borrow_mut() = if in_game2 {
            "ui_inGame2_combobox_line"
        } else {
            "ui_cb_listline"
        }
        .to_string();
        *list.lb().font.borrow_mut() = line.get_font();
        list.sv().fixed_scroll_bar.set(true);
        self.show_list(false);
    }

    /// CUIComboBox::AddItem.
    fn add_combo_item(&self, text: &str, tag: i32) -> Wnd {
        let cb = self.cb();
        cb.entries.borrow_mut().push(ComboEntry {
            text: text.to_string(),
            tag,
            enabled: true,
        });
        if part(&cb.list).is_none() {
            self.init_combo_box(self.get_wnd_pos(), self.get_wnd_size().x);
        }
        let item = part(&cb.list).unwrap().add_text_item(text);
        item.li().tag.set(tag as isize);
        if cb.current.get() < 0 {
            self.set_item_idx(0);
        }
        item
    }

    fn clear_list(&self) {
        let cb = self.cb();
        cb.entries.borrow_mut().clear();
        if let Some(list) = part(&cb.list) {
            list.remove_all();
        }
        cb.current.set(-1);
        if let Some(line) = part(&cb.line) {
            line.set_text("");
        }
    }

    fn set_item_idx(&self, index: i32) {
        let cb = self.cb();
        let Some(entry) = usize::try_from(index)
            .ok()
            .and_then(|i| cb.entries.borrow().get(i).cloned())
        else {
            return;
        };
        cb.current.set(index);
        if let Some(line) = part(&cb.line) {
            line.set_text(&entry.text);
            line.set_text_color(if entry.enabled {
                cb.text_enabled.get()
            } else {
                cb.text_disabled.get()
            });
        }
        if let Some(list) = part(&cb.list) {
            list.set_selected_index(index);
        }
    }

    fn set_item_token(&self, tag: i32) {
        let index = self.cb().entries.borrow().iter().position(|e| e.tag == tag);
        if let Some(index) = index {
            self.set_item_idx(index as i32);
        }
    }

    fn current_id(&self) -> i32 {
        let cb = self.cb();
        usize::try_from(cb.current.get())
            .ok()
            .and_then(|i| cb.entries.borrow().get(i).map(|e| e.tag))
            .unwrap_or(-1)
    }

    /// CUIComboBox::GetText.
    fn get_combo_text(&self) -> String {
        let cb = self.cb();
        usize::try_from(cb.current.get())
            .ok()
            .and_then(|i| cb.entries.borrow().get(i).map(|e| e.text.clone()))
            .unwrap_or_default()
    }

    fn show_list(&self, show: bool) {
        let cb = self.cb();
        cb.list_shown.set(show);
        let (Some(list), Some(frame)) = (part(&cb.list), part(&cb.frame)) else {
            return;
        };
        let rows = cb.list_length.get().max(1);
        let h = rows as f32 * list.lb().item_height.get();
        let width = self.get_wnd_size().x;
        frame.set_wnd_size(Vec2::new(width, h));
        list.set_wnd_size(Vec2::new(width - 5.0, h));
        list.force_update();
        frame.show(show);
        list.show(show);
        if let Some(parent) = self.get_parent() {
            parent.set_capture(Some(self.as_window()), show);
        }
    }

    fn list_is_shown(&self) -> bool {
        self.cb().list_shown.get()
    }

    fn enable_id(&self, tag: i32) {
        for e in self
            .cb()
            .entries
            .borrow_mut()
            .iter_mut()
            .filter(|e| e.tag == tag)
        {
            e.enabled = true;
        }
    }

    fn disable_id(&self, tag: i32) {
        for e in self
            .cb()
            .entries
            .borrow_mut()
            .iter_mut()
            .filter(|e| e.tag == tag)
        {
            e.enabled = false;
        }
    }

    /// CUIComboBox::SetTextColor.
    fn set_combo_text_color(&self, enabled: Color, disabled: Color) {
        let cb = self.cb();
        cb.text_enabled.set(enabled);
        cb.text_disabled.set(disabled);
        if cb.current.get() >= 0 {
            self.set_item_idx(cb.current.get());
        }
    }
}

impl<T: Window + ?Sized> ComboBoxExt for T {}

pub fn combo_box_on_mouse_down(this: &dyn Window, mouse_button: i32) -> bool {
    if mouse_button != MOUSE_1 || !this.is_enabled() {
        return false;
    }
    let cb = data::<ComboBoxData>(this);
    let cursor = this.get_cursor_pos();
    if part(&cb.line_frame).is_some_and(|w| w.get_wnd_rect().contains_point(&cursor)) {
        this.show_list(!cb.list_shown.get());
        return true;
    }
    if cb.list_shown.get()
        && part(&cb.list).is_some_and(|w| !w.get_wnd_rect().contains_point(&cursor))
    {
        this.show_list(false);
        return true;
    }
    false
}

pub fn combo_box_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    msg: i32,
    data_: Option<&dyn Any>,
) {
    let cb = data::<ComboBoxData>(this);
    if is_part(&cb.list, sender) && msg == msg::LIST_ITEM_SELECT {
        let index = part(&cb.list).map_or(-1, |list| list.get_selected_index());
        let enabled = usize::try_from(index)
            .ok()
            .and_then(|i| cb.entries.borrow().get(i).map(|e| e.enabled))
            .unwrap_or(false);
        if enabled {
            this.set_item_idx(index);
            this.show_list(false);
            this.notify(msg::LIST_ITEM_SELECT);
        }
        return;
    }
    window_send_message(this, sender, msg, data_);
}

pub fn combo_box_draw(this: &dyn Window) {
    let cb = data::<ComboBoxData>(this);
    for p in [&cb.line_frame, &cb.line] {
        if let Some(w) = part(p) {
            w.draw();
        }
    }
    if cb.list_shown.get() {
        for p in [&cb.frame, &cb.list] {
            if let Some(w) = part(p) {
                w.draw();
            }
        }
    }
}

fn option_tokens(entry: &str) -> Option<Vec<crate::console::ConsoleToken>> {
    let console = with_ui(|ui| ui.console.clone()).flatten()?;
    let tokens = console.borrow().get_tokens(entry).map(<[_]>::to_vec);
    tokens
}

/// CUIComboBox::SetCurrentOptValue: the variable's tokens, translated, the current one
/// selected.
pub fn combo_box_set_current_opt_value(this: &dyn Window) {
    this.clear_list();
    let entry = this.option_entry();
    let Some(tokens) = option_tokens(&entry) else {
        with_ui(|ui| ui.warn(&format!("option {entry} has no token list")));
        return;
    };
    for t in &tokens {
        let text = with_ui(|ui| ui.strings.translate(&t.name)).unwrap_or_else(|| t.name.clone());
        this.add_combo_item(&text, t.id);
    }
    let id = with_ui(|ui| ui.console.clone())
        .flatten()
        .map_or(-1, |console| console.borrow().get_token_id(&entry));
    this.set_item_token(id);
}

pub fn combo_box_save_back_up_opt_value(this: &dyn Window) {
    data::<ComboBoxData>(this).backup_tag.set(this.current_id());
}

pub fn combo_box_save_opt_value(this: &dyn Window) {
    let Some(tokens) = option_tokens(&this.option_entry()) else {
        return;
    };
    let id = this.current_id();
    for t in tokens.iter().filter(|t| t.id == id) {
        this.save_opt_string_value(&t.name);
    }
}

pub fn combo_box_undo_opt_value(this: &dyn Window) {
    this.set_item_token(data::<ComboBoxData>(this).backup_tag.get());
}

pub fn combo_box_is_changed_opt_value(this: &dyn Window) -> bool {
    data::<ComboBoxData>(this).backup_tag.get() != this.current_id()
}

window_type! {
    /// CUIComboBox: a line showing the chosen item, a list dropping down (LIST_ITEM_SELECT).
    /// The option: the console variable's tokens as the entries, the current one selected.
    pub struct ComboBox { cb: ComboBoxData }
    on_mouse_down => combo_box_on_mouse_down,
    send_message => combo_box_send_message,
    draw => combo_box_draw,
    set_current_opt_value => combo_box_set_current_opt_value,
    save_back_up_opt_value => combo_box_save_back_up_opt_value,
    save_opt_value => combo_box_save_opt_value,
    undo_opt_value => combo_box_undo_opt_value,
    is_changed_opt_value => combo_box_is_changed_opt_value,
}

impl ComboBox {
    pub fn new(window_name: &str) -> Rc<ComboBox> {
        make(ComboBox {
            base: WindowBase::new(window_name),
            cb: ComboBoxData::default(),
        })
    }
}

// --- TrackBar ----------------------------------------------------------------------------------

/// CUITrackBar's data.
pub struct TrackBarData {
    pub is_integer: Cell<bool>,
    pub invert: Cell<bool>,
    pub step: Cell<f32>,
    /// the XML gave min/max: the console's range isn't used
    pub bounds_set: Cell<bool>,
    /// the value shown beside, when the XML has one
    pub output_window: Part,
    pub output_format: RefCell<String>,
    slider: Part,
    min_value: Cell<f32>,
    max_value: Cell<f32>,
    value: Cell<f32>,
    backup_value: Cell<f32>,
    dragging: Cell<bool>,
    enabled_texture: Cell<bool>,
}

impl Default for TrackBarData {
    fn default() -> TrackBarData {
        TrackBarData {
            is_integer: Cell::new(false),
            invert: Cell::new(false),
            step: Cell::new(0.1),
            bounds_set: Cell::new(false),
            output_window: RefCell::new(None),
            output_format: RefCell::new("%.0f".to_string()),
            slider: RefCell::new(None),
            min_value: Cell::new(0.0),
            max_value: Cell::new(1.0),
            value: Cell::new(0.0),
            backup_value: Cell::new(0.0),
            dragging: Cell::new(false),
            enabled_texture: Cell::new(true),
        }
    }
}

/// C's "%f" of a number: `precision` decimals.
fn fixed(value: f64, precision: usize) -> String {
    if value.is_nan() {
        return if value.is_sign_negative() {
            "-nan"
        } else {
            "nan"
        }
        .to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    format!("{value:.precision$}")
}

/// `snprintf(buffer, 64, format, value)` for the formats a track bar's layout gives: text
/// around one `%[flags][width][.precision]f` (any other conversion letter is read as `f`), with
/// `%%` for a percent sign.
pub fn format_float(format: &str, value: f32) -> String {
    let bytes = to_game_bytes(format);
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    let mut used = false;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        i += 1;
        if bytes.get(i) == Some(&b'%') {
            out.push(b'%');
            i += 1;
            continue;
        }
        let (mut left, mut zero, mut plus, mut space) = (false, false, false, false);
        while let Some(flag) = bytes.get(i).filter(|c| b"-0+ #".contains(c)) {
            match flag {
                b'-' => left = true,
                b'0' => zero = true,
                b'+' => plus = true,
                b' ' => space = true,
                _ => {}
            }
            i += 1;
        }
        let mut width = 0usize;
        while let Some(d) = bytes.get(i).filter(|c| c.is_ascii_digit()) {
            width = width
                .saturating_mul(10)
                .saturating_add(usize::from(d - b'0'));
            i += 1;
        }
        let mut precision = 6usize;
        if bytes.get(i) == Some(&b'.') {
            i += 1;
            precision = 0;
            while let Some(d) = bytes.get(i).filter(|c| c.is_ascii_digit()) {
                precision = precision
                    .saturating_mul(10)
                    .saturating_add(usize::from(d - b'0'));
                i += 1;
            }
        }
        if i < bytes.len() {
            i += 1;
        }
        // One number is given: a second conversion has nothing to print.
        let v = if used { 0.0 } else { f64::from(value) };
        used = true;
        let mut digits = fixed(v.abs(), precision.min(60));
        let negative = v.is_sign_negative() && !v.is_nan();
        let sign = if negative {
            "-"
        } else if plus {
            "+"
        } else if space {
            " "
        } else {
            ""
        };
        if v.is_nan() {
            digits = "nan".to_string();
        }
        let length = sign.len() + digits.len();
        let pad = width.min(63).saturating_sub(length);
        if left {
            out.extend_from_slice(sign.as_bytes());
            out.extend_from_slice(digits.as_bytes());
            out.extend(std::iter::repeat_n(b' ', pad));
        } else if zero && v.is_finite() {
            out.extend_from_slice(sign.as_bytes());
            out.extend(std::iter::repeat_n(b'0', pad));
            out.extend_from_slice(digits.as_bytes());
        } else {
            out.extend(std::iter::repeat_n(b' ', pad));
            out.extend_from_slice(sign.as_bytes());
            out.extend_from_slice(digits.as_bytes());
        }
    }
    // The C++ buffer holds 63 characters.
    out.truncate(63);
    from_game_bytes(&out)
}

fn track_bar_update_pos(this: &dyn Window) {
    let tb = data::<TrackBarData>(this);
    let Some(slider) = part(&tb.slider) else {
        return;
    };
    let range = tb.max_value.get() - tb.min_value.get();
    let mut t = if range > 0.0 {
        (tb.value.get() - tb.min_value.get()) / range
    } else {
        0.0
    };
    if tb.invert.get() {
        t = 1.0 - t;
    }
    let size = this.get_wnd_size();
    let travel = max_f32(0.0, size.x - slider.get_width());
    slider.set_wnd_pos(Vec2::new(travel * t, (size.y - slider.get_height()) / 2.0));
    if let Some(output) = part(&tb.output_window) {
        let text = if tb.is_integer.get() {
            this.get_i_value().to_string()
        } else {
            format_float(&tb.output_format.borrow(), tb.value.get())
        };
        output.set_text(&text);
    }
}

fn track_bar_value_from_cursor(this: &dyn Window, local_x: f32) {
    let tb = data::<TrackBarData>(this);
    let Some(slider) = part(&tb.slider) else {
        return;
    };
    let travel = max_f32(1.0, this.get_wnd_size().x - slider.get_width());
    let mut t = clamp_f32((local_x - slider.get_width() / 2.0) / travel, 0.0, 1.0);
    if tb.invert.get() {
        t = 1.0 - t;
    }
    let mut v = tb.min_value.get() + (tb.max_value.get() - tb.min_value.get()) * t;
    if !tb.is_integer.get() && tb.step.get() > 0.0 {
        v = tb.min_value.get() + ((v - tb.min_value.get()) / tb.step.get()).round() * tb.step.get();
    }
    let before = tb.value.get();
    this.set_f_value(v);
    if tb.value.get() != before {
        this.notify(msg::BUTTON_CLICKED);
    }
}

/// C's lround, kept within what an int holds.
fn lround(v: f32) -> i64 {
    v.round() as i64
}

/// CUITrackBar's methods that are not virtual.
pub trait TrackBarExt: Window {
    fn tb(&self) -> &TrackBarData {
        data::<TrackBarData>(self.as_window())
    }

    fn init_track_bar(&self, pos: Vec2, size: Vec2) {
        let this = self.as_window();
        let tb = self.tb();
        this.set_wnd_pos(pos);
        this.set_wnd_size(size);
        this.init_line_texture("ui_slider_e");
        tb.enabled_texture.set(true);
        let slider = match part(&tb.slider) {
            Some(slider) => slider,
            None => {
                let slider: Wnd = Static::new("slider_button");
                own_child(this, &slider);
                slider.enable(false);
                *tb.slider.borrow_mut() = Some(slider.clone());
                slider
            }
        };
        slider.init_texture("ui_slider_button_e");
        let mut knob = slider.st().item.borrow().native_size();
        if knob.x <= 0.0 {
            knob = Vec2::new(size.y, size.y);
        }
        slider.set_wnd_size(knob);
        slider.set_stretch_texture(true);
        track_bar_update_pos(this);
    }

    fn set_opt_f_bounds(&self, min: f32, max: f32) {
        let tb = self.tb();
        tb.min_value.set(min);
        tb.max_value.set(max);
        tb.bounds_set.set(true);
        self.set_f_value(tb.value.get());
    }

    fn set_opt_i_bounds(&self, min: i32, max: i32) {
        self.tb().is_integer.set(true);
        self.set_opt_f_bounds(min as f32, max as f32);
    }

    fn get_f_value(&self) -> f32 {
        self.tb().value.get()
    }

    fn get_i_value(&self) -> i32 {
        lround(self.tb().value.get()) as i32
    }

    fn set_f_value(&self, v: f32) {
        let tb = self.tb();
        let mut value = clamp_f32(v, tb.min_value.get(), tb.max_value.get());
        if tb.is_integer.get() {
            value = lround(value) as f32;
        }
        tb.value.set(value);
        track_bar_update_pos(self.as_window());
    }

    fn set_i_value(&self, v: i32) {
        self.set_f_value(v as f32);
    }
}

impl<T: Window + ?Sized> TrackBarExt for T {}

pub fn track_bar_on_mouse_action(this: &dyn Window, x: f32, y: f32, mouse_action: i32) -> bool {
    let tb = data::<TrackBarData>(this);
    this.base().cursor_pos.set(Vec2::new(x, y));
    if !this.is_enabled() {
        return false;
    }
    if mouse_action == msg::WINDOW_LBUTTON_DOWN {
        tb.dragging.set(true);
        track_bar_value_from_cursor(this, x);
        return true;
    }
    if mouse_action == msg::WINDOW_LBUTTON_UP {
        tb.dragging.set(false);
        return true;
    }
    if mouse_action == msg::WINDOW_MOUSE_MOVE && tb.dragging.get() {
        track_bar_value_from_cursor(this, x);
        return true;
    }
    window_on_mouse_action(this, x, y, mouse_action)
}

pub fn track_bar_update(this: &dyn Window) {
    window_update(this);
    let tb = data::<TrackBarData>(this);
    if mouse_1_down() == Some(false) {
        tb.dragging.set(false);
    }
    let want_enabled = this.is_enabled();
    if want_enabled != tb.enabled_texture.get() {
        tb.enabled_texture.set(want_enabled);
        this.init_line_texture(if want_enabled {
            "ui_slider_e"
        } else {
            "ui_slider_d"
        });
        if let Some(slider) = part(&tb.slider) {
            slider.init_texture(if want_enabled {
                "ui_slider_button_e"
            } else {
                "ui_slider_button_d"
            });
        }
    }
}

/// CUITrackBar::SetCurrentOptValue: the value, and the console's range unless the XML gave
/// one.
pub fn track_bar_set_current_opt_value(this: &dyn Window) {
    let tb = data::<TrackBarData>(this);
    let (v, min, max) = this.get_opt_float_value();
    if !tb.bounds_set.get() {
        tb.min_value.set(min);
        tb.max_value.set(max);
    }
    this.set_f_value(v);
}

pub fn track_bar_save_back_up_opt_value(this: &dyn Window) {
    let tb = data::<TrackBarData>(this);
    tb.backup_value.set(tb.value.get());
}

pub fn track_bar_save_opt_value(this: &dyn Window) {
    let tb = data::<TrackBarData>(this);
    let text = if tb.is_integer.get() {
        this.get_i_value().to_string()
    } else {
        fixed(f64::from(tb.value.get()), 6)
    };
    this.save_opt_string_value(&text);
}

pub fn track_bar_undo_opt_value(this: &dyn Window) {
    this.set_f_value(data::<TrackBarData>(this).backup_value.get());
}

pub fn track_bar_is_changed_opt_value(this: &dyn Window) -> bool {
    let tb = data::<TrackBarData>(this);
    if tb.is_integer.get() {
        lround(tb.backup_value.get()) != lround(tb.value.get())
    } else {
        (tb.backup_value.get() - tb.value.get()).abs() > 1e-4
    }
}

window_type! {
    /// CUITrackBar: a slider for a value between min and max (BUTTON_CLICKED when it moves).
    pub struct TrackBar { fl: FrameLineData, tb: TrackBarData }
    draw => frame_line_draw,
    on_mouse_action => track_bar_on_mouse_action,
    update => track_bar_update,
    set_current_opt_value => track_bar_set_current_opt_value,
    save_back_up_opt_value => track_bar_save_back_up_opt_value,
    save_opt_value => track_bar_save_opt_value,
    undo_opt_value => track_bar_undo_opt_value,
    is_changed_opt_value => track_bar_is_changed_opt_value,
}

impl TrackBar {
    pub fn new(window_name: &str) -> Rc<TrackBar> {
        make(TrackBar {
            base: WindowBase::new(window_name),
            fl: FrameLineData::default(),
            tb: TrackBarData::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::{Console, ConsoleToken};
    use crate::ui::core::{load_ui, Context, FileSystem, Rect, UiRef};
    use crate::ui::xml::XmlReader;
    use crate::ui::xml_init;

    const LAYOUT: &str = "<w>\
        <list x=\"10\" y=\"10\" width=\"200\" height=\"60\" item_height=\"20\" always_show_scroll=\"0\"><font font=\"letterica16\" r=\"255\" g=\"0\" b=\"0\"/></list>\
        <tabs x=\"0\" y=\"100\" width=\"200\" height=\"20\"><button id=\"one\" x=\"0\" y=\"0\" width=\"60\" height=\"20\"><text>One</text></button>\
        <button id=\"two\" x=\"60\" y=\"0\" width=\"60\" height=\"20\"><text>Two</text></button></tabs>\
        <edit x=\"0\" y=\"200\" width=\"100\" height=\"20\" max_symb_count=\"4\"><text>ab</text></edit>\
        <combo x=\"300\" y=\"10\" width=\"120\" height=\"20\" list_length=\"3\"><options_item entry=\"quality\" group=\"video\"/></combo>\
        <track x=\"300\" y=\"200\" width=\"112\" height=\"20\" step=\"0.5\" min=\"0\" max=\"2\"><options_item entry=\"volume\" group=\"video\"/>\
        <output_wnd x=\"0\" y=\"-20\" width=\"50\" height=\"16\" format=\"%.1f\"/></track>\
        <bar x=\"0\" y=\"300\" width=\"100\" height=\"10\" min=\"0\" max=\"4\" pos=\"1\"><progress><texture>box</texture></progress></bar>\
        <panel x=\"5\" y=\"6\" width=\"50\" height=\"40\" alignment=\"c\"><window_name>the panel</window_name><auto_static x=\"1\" y=\"2\" width=\"3\" height=\"4\"><text color=\"red\">hello</text></auto_static></panel>\
        </w>";

    fn test_ui() -> (UiRef, Rc<RefCell<Console>>) {
        let mut table = String::from("[symbol_coords]\nheight = 16\n");
        for c in 32..128 {
            table += &format!("{} = {}, 0, {}, 16\n", c, (c - 32) * 8, (c - 32) * 8 + 8);
        }
        let fs = FileSystem {
            read: Rc::new(move |path: &str| {
                match path {
                "configs/fonts.ltx" => Some("[ui_font_letterica16_russian]\ntexture = ui\\font\n".to_string()),
                "textures/ui/font.ini" => Some(table.clone()),
                "configs/ui/textures_descr/t.xml" => Some("<w><file name=\"ui\\atlas\"><texture id=\"box\" x=\"0\" y=\"0\" width=\"40\" height=\"20\"/><texture id=\"ui_slider_button_e\" x=\"0\" y=\"0\" width=\"12\" height=\"20\"/></file></w>".to_string()),
                "configs/ui/color_defs.xml" => Some("<colors><color name=\"red\" r=\"255\" g=\"0\" b=\"0\"/></colors>".to_string()),
                "configs/ui/layout.xml" => Some(LAYOUT.to_string()),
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
        let console = Rc::new(RefCell::new(Console::new()));
        console.borrow_mut().register_token(
            "quality",
            &[
                ConsoleToken {
                    name: "low".to_string(),
                    id: 0,
                },
                ConsoleToken {
                    name: "high".to_string(),
                    id: 2,
                },
            ],
            2,
        );
        console.borrow_mut().register_float("volume", 1.0, 0.0, 1.0);
        ctx.borrow_mut().console = Some(console.clone());
        (ctx, console)
    }

    fn layout(ctx: &UiRef) -> XmlReader {
        let mut xml = XmlReader::new();
        assert!(ctx.borrow().load_xml(&mut xml, "layout.xml", "ui"));
        xml
    }

    #[test]
    fn a_list_from_its_layout() {
        let (ctx, _console) = test_ui();
        let xml = layout(&ctx);
        let root: Wnd = PlainWindow::new("root");
        root.set_wnd_rect(Rect::new(0.0, 0.0, 1024.0, 768.0));
        let list: Wnd = ListBox::new("list");
        assert!(
            xml_init::init_list_box(&xml, "list", 0, &*list)
                && !xml_init::init_list_box(&xml, "nope", 0, &*list)
        );
        root.attach_child(&list);
        for i in 0..5 {
            list.add_text_item(&format!("item {i}"));
        }
        assert!(
            list.get_size() == 5
                && list
                    .get_item_by_index(1)
                    .unwrap()
                    .get_text_item()
                    .get_text_color()
                    == 0xFFFF_0000,
            "items take the list's font colour"
        );
        assert_eq!(
            list.get_pad_size().y,
            100.0,
            "the pad is as high as its items"
        );
        // The second row is at 30..50 of the list at 10,10.
        ctx.borrow_mut().cursor = Vec2::new(50.0, 45.0);
        assert!(root.on_mouse_action(50.0, 45.0, msg::WINDOW_LBUTTON_DOWN));
        assert!(
            list.get_selected_index() == 1
                && list.get_selected_text() == "item 1"
                && list.get_item_by_index(1).unwrap().is_item_selected(),
            "a click selects the row under it"
        );
        assert!(
            root.on_mouse_action(50.0, 45.0, msg::WINDOW_MOUSE_WHEEL_DOWN)
                && list.get_current_scroll_pos() == 6,
            "the wheel scrolls by a tenth of the view"
        );
        list.scroll_to_end();
        assert_eq!(
            list.get_current_scroll_pos(),
            40,
            "the end is the pad's height less the view's"
        );
        root.update();
        ctx.borrow_mut().draw.clear();
        root.draw();
        assert!(
            ctx.borrow()
                .draw
                .quads
                .iter()
                .filter(|q| q.texture == "ui\\font")
                .all(|q| q.clipped && q.scissor == Rect::new(10.0, 10.0, 210.0, 70.0)),
            "a list's rows are cut to the list"
        );
        let second = list.get_item_by_index(1).unwrap();
        list.remove_item(&*second);
        assert!(
            list.get_size() == 4
                && list.get_selected_item().is_none()
                && second.get_parent().is_none(),
            "a removed item is the selected one no more"
        );
        list.remove_all();
        assert!(list.view_is_empty() && list.get_current_scroll_pos() == 0);
    }

    #[test]
    fn tabs_edit_and_bar() {
        let (ctx, _console) = test_ui();
        let xml = layout(&ctx);
        let root: Wnd = PlainWindow::new("root");
        root.set_wnd_rect(Rect::new(0.0, 0.0, 1024.0, 768.0));
        let tabs: Wnd = TabControl::new("tabs");
        assert!(xml_init::init_tab_control(&xml, "tabs", 0, &*tabs));
        root.attach_child(&tabs);
        assert!(
            tabs.get_tabs_count() == 2
                && tabs.get_active_id() == "one"
                && tabs
                    .get_button_by_id("two")
                    .is_some_and(|b| b.get_text() == "Two" && b.get_wnd_pos().x == 60.0),
            "a tab's second button has its own text and place"
        );
        ctx.borrow_mut().cursor = Vec2::new(70.0, 105.0);
        root.on_mouse_action(70.0, 105.0, msg::WINDOW_MOUSE_MOVE);
        root.update();
        root.on_mouse_action(70.0, 105.0, msg::WINDOW_LBUTTON_DOWN);
        root.on_mouse_action(70.0, 105.0, msg::WINDOW_LBUTTON_UP);
        assert_eq!(
            tabs.get_active_id(),
            "two",
            "a click on a tab makes it the active one"
        );
        assert!(
            root.on_keyboard_action(DIK_TAB, msg::WINDOW_KEY_PRESSED)
                && tabs.get_active_index() == 0,
            "the tab key goes round"
        );

        let edit: Wnd = EditBox::new("edit");
        assert!(xml_init::init_edit_box(&xml, "edit", 0, &*edit) && edit.get_edit_text() == "ab");
        root.attach_child(&edit);
        assert!(
            !root.on_text_input("c"),
            "an edit box takes no text until it is clicked"
        );
        root.on_mouse_action(10.0, 210.0, msg::WINDOW_LBUTTON_DOWN);
        assert!(
            edit.edit_is_focused()
                && root.on_text_input("c")
                && root.on_text_input("d")
                && root.on_text_input("e")
                && edit.get_edit_text() == "abcd",
            "typing stops at the most symbols"
        );
        assert!(
            root.on_keyboard_action(DIK_BACK, msg::WINDOW_KEY_PRESSED)
                && edit.get_edit_text() == "abc"
        );
        assert!(
            root.on_keyboard_action(DIK_RETURN, msg::WINDOW_KEY_PRESSED) && !edit.edit_is_focused(),
            "enter commits and lets the focus go"
        );

        let bar: Wnd = ProgressBar::new("bar");
        assert!(
            xml_init::init_progress_bar(&xml, "bar", 0, &*bar)
                && bar.get_progress_pos() == 1.0
                && bar.progress().get_wnd_size() == Vec2::new(100.0, 10.0),
            "the bar's piece is the bar's size unless it says otherwise"
        );
        ctx.borrow_mut().draw.clear();
        bar.draw();
        assert!(
            ctx.borrow().draw.quads[0].screen == Rect::new(0.0, 300.0, 25.0, 310.0)
                && ctx.borrow().draw.quads[0].texels == Rect::new(0.0, 0.0, 10.0, 20.0),
            "a quarter of the bar and of its texture"
        );
        bar.set_progress_pos(9.0);
        assert_eq!(bar.get_progress_pos(), 4.0);

        let panel: Wnd = PlainWindow::new("panel");
        assert!(
            xml_init::init_window(&xml, "panel", 0, &*panel, true)
                && panel.window_name() == "the panel"
                && panel.get_alignment() == Alignment::Center
        );
        let auto = panel.find_child("auto_static_0").expect("an auto static");
        assert!(
            auto.get_wnd_size() == Vec2::new(3.0, 4.0)
                && auto.get_text() == "hello"
                && auto.get_text_color() == 0xFFFF_0000
                && auto.is_auto_delete(),
            "auto statics, with a text colour by name"
        );
        assert!(
            !xml_init::init_window(&xml, "nope", 0, &*panel, true)
                && ctx.borrow().warnings() == ["XML node nope not found in layout.xml"]
        );
    }

    #[test]
    fn options_in_a_combo_and_a_track_bar() {
        let (ctx, console) = test_ui();
        let xml = layout(&ctx);
        let root: Wnd = PlainWindow::new("root");
        root.set_wnd_rect(Rect::new(0.0, 0.0, 1024.0, 768.0));
        let combo: Wnd = ComboBox::new("combo");
        let track: Wnd = TrackBar::new("track");
        assert!(
            xml_init::init_combo_box(&xml, "combo", 0, &*combo)
                && xml_init::init_track_bar(&xml, "track", 0, &*track)
        );
        root.attach_child(&combo);
        root.attach_child(&track);
        options_set_current_values("video");
        options_save_backup_values("video");
        assert!(
            combo.get_combo_text() == "high"
                && combo.current_id() == 2
                && track.get_f_value() == 1.0,
            "the controls show the console's values"
        );
        // The combo's line, then the first row of its list (20 below, rows 20 high).
        root.on_mouse_action(310.0, 15.0, msg::WINDOW_LBUTTON_DOWN);
        assert!(
            combo.list_is_shown() && root.mouse_capturer().is_some_and(|w| w.is(&*combo)),
            "a click on the line drops the list, which captures the mouse"
        );
        // (The list lays its rows out at the next update.)
        root.update();
        root.on_mouse_action(320.0, 35.0, msg::WINDOW_LBUTTON_DOWN);
        assert!(
            !combo.list_is_shown()
                && combo.get_combo_text() == "low"
                && root.mouse_capturer().is_none(),
            "a click on a row chooses it and folds the list"
        );
        // The track is 112 wide with a knob of 12: 0..2 over 100, in steps of a half.
        root.on_mouse_action(300.0 + 6.0 + 77.0, 210.0, msg::WINDOW_LBUTTON_DOWN);
        assert!(
            track.get_f_value() == 1.5
                && track
                    .tb()
                    .output_window
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .get_text()
                    == "1.5",
            "the value under the cursor, by the step, shown beside"
        );
        assert!(options_is_group_changed("video"));
        options_save_values("video");
        assert!(
            console.borrow().get_token("quality") == "low"
                && console.borrow().get_float("volume") == 1.0,
            "saving writes them to the console (which keeps to its own range)"
        );
        options_undo_group("video");
        assert!(combo.current_id() == 2 && track.get_f_value() == 1.0);
        assert_eq!(
            format_float("v=%+06.2f%% %-5.1f|", -1.5),
            "v=-01.50% 0.0  |"
        );
    }
}
