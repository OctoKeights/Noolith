//! The inventory's drag and drop lists. The port of
//! `Converter/NoolithData/src/Ui/UiDragDrop.cpp` (OpenXRay
//! xrGame/ui/UIDragDropListEx, UICellItem and UICellContainer).
//!
//! A list is a grid of cells holding cell items of their grid size (similar
//! ones grouped with a count), placed in the first free room or where dropped,
//! and scrolling when it grows. An item can be dragged from one list and
//! dropped on another, or on itself.
//!
//! A cell item's own virtual methods (`equal_to`, `update_item_text`,
//! `condition_value`, `draw_icon`) are in the [`Window`] trait with the others.
//! A list holds its items as its container's children, and a group's root holds
//! the grouped ones. The item being dragged, the list under it and the item the
//! button went down on are the thread's, as they are the program's in the C++.
//!
//! A list passes its items' events to its message target (the actor menu). A
//! target that doesn't take one sends it on to its children (`CUIWindow`'s own
//! `send_message`), the list among them, and the list lets an event it is
//! passing on stop there when it comes back.

use crate::cpp::{f32_to_i32, max_f32};
use crate::ui::controls::*;
use crate::ui::core::{Color, DrawQuad, Rect, UiRef, Vec2, WHITE, current_ui, has_ui, with_ui};
use crate::ui::window::*;
use crate::ui::xml::XmlReader;
use crate::ui::xml_init;
use crate::window_type;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vec2i {
    pub x: i32,
    pub y: i32,
}

impl Vec2i {
    pub fn new(x: i32, y: i32) -> Vec2i {
        Vec2i { x, y }
    }
}

/// actor_menu_item.xml, and the context it was read for.
type CellItemXml = (
    Option<Rc<XmlReader>>,
    Weak<RefCell<crate::ui::core::Context>>,
);

thread_local! {
    static DRAG_ITEM: RefCell<Option<WeakWnd>> = const { RefCell::new(None) };
    static DRAG_TARGET: RefCell<Option<WeakWnd>> = const { RefCell::new(None) };
    /// Where in the item it was grabbed (UI units).
    static DRAG_GRAB: Cell<Vec2> = const { Cell::new(Vec2 { x: 0.0, y: 0.0 }) };
    /// The item the left button went down on.
    static MOUSE_SELECTED: RefCell<Option<WeakWnd>> = const { RefCell::new(None) };
    /// actor_menu_item.xml, read once per context.
    static CELL_ITEM_XML: RefCell<CellItemXml> = const { RefCell::new((None, Weak::new())) };
}

fn held(slot: &'static std::thread::LocalKey<RefCell<Option<WeakWnd>>>) -> Option<Wnd> {
    slot.with(|s| s.borrow().as_ref().and_then(Weak::upgrade))
}

fn hold(slot: &'static std::thread::LocalKey<RefCell<Option<WeakWnd>>>, w: Option<&dyn Window>) {
    slot.with(|s| *s.borrow_mut() = w.map(|w| Rc::downgrade(&w.rc())));
}

fn holds(slot: &'static std::thread::LocalKey<RefCell<Option<WeakWnd>>>, w: &dyn Window) -> bool {
    held(slot).is_some_and(|h| h.is(w))
}

fn cell_item_xml() -> Option<Rc<XmlReader>> {
    let ctx: UiRef = current_ui()?;
    CELL_ITEM_XML.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.0.is_none() || !cache.1.ptr_eq(&Rc::downgrade(&ctx)) {
            cache.1 = Rc::downgrade(&ctx);
            let mut xml = XmlReader::new();
            if !ctx.borrow().load_xml(&mut xml, "actor_menu_item.xml", "ui") {
                cache.0 = None;
                return None;
            }
            cache.0 = Some(Rc::new(xml));
        }
        cache.0.clone()
    })
}

// ---- CellItem ----

/// `CUICellItem`'s data.
pub struct CellItemData {
    /// What it stands for (a game item).
    pub data: RefCell<Option<Rc<dyn Any>>>,
    pub grid_size: Cell<Vec2i>,
    pub selected: Cell<bool>,
    pub mark: Cell<bool>,
    pub destroy_childs: Cell<bool>,
    owner_list: RefCell<Option<WeakWnd>>,
    childs: RefCell<Vec<Wnd>>,
    count_text: RefCell<Option<Wnd>>,
    condition_bar: RefCell<Option<Wnd>>,
}

impl Default for CellItemData {
    fn default() -> CellItemData {
        CellItemData {
            data: RefCell::new(None),
            grid_size: Cell::new(Vec2i::new(1, 1)),
            selected: Cell::new(false),
            mark: Cell::new(false),
            destroy_childs: Cell::new(true),
            owner_list: RefCell::new(None),
            childs: RefCell::new(Vec::new()),
            count_text: RefCell::new(None),
            condition_bar: RefCell::new(None),
        }
    }
}

/// `CUICellItem`'s methods that are not virtual.
pub trait CellItemExt: Window {
    fn ci(&self) -> &CellItemData {
        data::<CellItemData>(self.as_window())
    }

    fn owner_list(&self) -> Option<Wnd> {
        self.ci()
            .owner_list
            .borrow()
            .as_ref()
            .and_then(Weak::upgrade)
    }

    fn set_owner_list(&self, list: Option<&dyn Window>) {
        *self.ci().owner_list.borrow_mut() = list.map(|l| Rc::downgrade(&l.rc()));
    }

    fn push_child(&self, child: &Wnd) {
        if child.is(self.as_window()) {
            return;
        }
        self.ci().childs.borrow_mut().push(child.clone());
        child.set_owner_list(self.owner_list().as_deref());
        self.update_item_text();
    }

    /// Takes a grouped one out (`needed`, or the last). The data moves so that
    /// `needed` stays this one's.
    fn pop_child(&self, needed: Option<&dyn Window>) -> Option<Wnd> {
        let popped = self.ci().childs.borrow_mut().pop()?;
        // The one popped carries the data asked for, and this one keeps standing for
        // the rest.
        match needed {
            Some(needed) => {
                if !popped.is(needed) {
                    popped.ci().data.swap(&needed.ci().data);
                }
            }
            None => popped.ci().data.swap(&self.ci().data),
        }
        popped.set_owner_list(None);
        self.update_item_text();
        popped.update_item_text();
        Some(popped)
    }

    fn has_child(&self, child: &dyn Window) -> bool {
        self.ci().childs.borrow().iter().any(|c| c.is(child))
    }

    fn childs_count(&self) -> usize {
        self.ci().childs.borrow().len()
    }

    fn childs(&self) -> Vec<Wnd> {
        self.ci().childs.borrow().clone()
    }

    /// Shows a text in the count's place (empty hides it).
    fn set_count_text(&self, text: &str) {
        let Some(count) = self.ci().count_text.borrow().clone() else {
            return;
        };
        count.set_text(text);
        count.show(!text.is_empty());
    }

    /// Makes the count's static (`cell_item_text` of actor_menu_item.xml) and the
    /// condition bar.
    fn init_decorations(&self) {
        let Some(xml) = cell_item_xml() else { return };
        let this = self.as_window();
        if xml.navigate_to_node("cell_item_text", 0).is_some() {
            let count: Wnd = Static::new("Text");
            count.set_auto_delete(true);
            this.attach_child(&count);
            xml_init::init_static(&xml, "cell_item_text", 0, &*count, false, false);
            count.show(false);
            *self.ci().count_text.borrow_mut() = Some(count);
        }
        for path in ["condition_progress_bar", "condition_progess_bar"] {
            if xml.navigate_to_node(path, 0).is_some() {
                let bar: Wnd = ProgressBar::new("Condition");
                bar.set_auto_delete(true);
                this.attach_child(&bar);
                xml_init::init_progress_bar(&xml, path, 0, &*bar);
                bar.show(false);
                *self.ci().condition_bar.borrow_mut() = Some(bar);
                break;
            }
        }
    }
}

impl<T: Window + ?Sized> CellItemExt for T {}

/// Does what `CellItem`'s constructor does to its base.
pub fn cell_item_construct(this: &dyn Window) {
    this.set_stretch_texture(true);
}

pub fn cell_item_on_destroy(this: &dyn Window) {
    if holds(&MOUSE_SELECTED, this) {
        hold(&MOUSE_SELECTED, None);
    }
    if holds(&DRAG_ITEM, this) {
        end_drag();
    }
    let ci = data::<CellItemData>(this);
    if ci.destroy_childs.get() {
        let childs = std::mem::take(&mut *ci.childs.borrow_mut());
        for c in childs {
            window_destroy(&*c);
        }
    }
}

pub fn cell_item_equal_to(this: &dyn Window, other: Option<&dyn Window>) -> bool {
    other.is_some_and(|other| other.ci().grid_size.get() == this.ci().grid_size.get())
}

pub fn cell_item_update_item_text(this: &dyn Window) {
    let ci = data::<CellItemData>(this);
    let Some(count) = ci.count_text.borrow().clone() else {
        return;
    };
    let childs = ci.childs.borrow().len();
    if childs != 0 {
        count.set_text(&format!("x{}", childs + 1));
        count.show(true);
    } else {
        count.show(false);
    }
}

pub fn cell_item_on_mouse_action(this: &dyn Window, x: f32, y: f32, mouse_action: i32) -> bool {
    this.base().cursor_pos.set(Vec2::new(x, y));
    let target = this.owner_list().or_else(|| this.get_message_target());
    match mouse_action {
        msg::WINDOW_LBUTTON_DOWN => {
            if let Some(target) = &target {
                target.send_message(Some(this), msg::DRAG_DROP_ITEM_SELECTED, None);
            }
            hold(&MOUSE_SELECTED, Some(this));
            DRAG_GRAB.with(|g| g.set(this.base().cursor_pos.get()));
            return true;
        }
        msg::WINDOW_MOUSE_MOVE => {
            if held(&DRAG_ITEM).is_none()
                && holds(&MOUSE_SELECTED, this)
                && with_ui(|ui| ui.mouse_down[0]).unwrap_or(false)
                && let Some(target) = &target
            {
                target.send_message(Some(this), msg::DRAG_DROP_ITEM_DRAG, None);
                return true;
            }
        }
        msg::WINDOW_LBUTTON_DB_CLICK => {
            hold(&MOUSE_SELECTED, None);
            if let Some(target) = &target {
                target.send_message(Some(this), msg::DRAG_DROP_ITEM_DB_CLICK, None);
            }
            return true;
        }
        msg::WINDOW_RBUTTON_DOWN => {
            if let Some(target) = &target {
                target.send_message(Some(this), msg::DRAG_DROP_ITEM_RBUTTON_CLICK, None);
            }
            return true;
        }
        msg::WINDOW_LBUTTON_UP if holds(&MOUSE_SELECTED, this) => {
            hold(&MOUSE_SELECTED, None);
            if let Some(target) = &target {
                target.send_message(Some(this), msg::DRAG_DROP_ITEM_LBUTTON_CLICK, None);
            }
            return true;
        }
        _ => {}
    }
    false
}

pub fn cell_item_update(this: &dyn Window) {
    window_update(this);
    let owner = this.owner_list();
    if this.cursor_over_window()
        && let Some(owner) = &owner
    {
        owner.send_message(Some(this), msg::DRAG_DROP_ITEM_FOCUSED_UPDATE, None);
    }
    // The message's handler may have moved the item.
    let owner = this.owner_list();
    let ci = data::<CellItemData>(this);
    let Some(bar) = ci.condition_bar.borrow().clone() else {
        return;
    };
    let c = if owner.as_ref().is_some_and(|o| o.ddl().condition_bar.get()) {
        this.condition_value()
    } else {
        -1.0
    };
    if c >= 0.0 {
        // Under the item, as `CUICellItem::UpdateConditionProgressBar` places it.
        let mut cells = ci.grid_size.get();
        if owner
            .as_ref()
            .is_some_and(|o| o.ddl().vertical_placement.get())
        {
            std::mem::swap(&mut cells.x, &mut cells.y);
        }
        let cell_h = owner.as_ref().map_or(41.0, |o| {
            o.cell_size().y.wrapping_add(o.cells_spacing().y) as f32
        });
        bar.set_wnd_pos(Vec2::new(
            1.0,
            cells.y as f32 * cell_h - bar.get_height() - 2.0,
        ));
        bar.set_progress_pos((c * 13.0).ceil() / 13.0);
        bar.show(true);
    } else {
        bar.show(false);
    }
}

pub fn cell_item_draw_icon(this: &dyn Window, rect: &Rect, turned: bool, color: Color) {
    let st = data::<StaticData>(this);
    if !st.item.borrow().has_texture() || !has_ui() {
        return;
    }
    let quad = {
        let item = st.item.borrow();
        // `CUICellItem`: a heading of 90 degrees about the bottom left, so the top of
        // the icon is to the left.
        DrawQuad {
            texture: item.texture().to_string(),
            texels: item.texture_rect(),
            screen: *rect,
            color,
            turn: if turned { 3 } else { 0 },
            ..DrawQuad::default()
        }
    };
    with_ui(|ui| ui.add_quad(quad));
}

pub fn cell_item_draw(this: &dyn Window) {
    let r = this.get_absolute_rect();
    let turned = this
        .owner_list()
        .is_some_and(|o| o.ddl().vertical_placement.get());
    this.draw_icon(&r, turned, data::<StaticData>(this).texture_color.get());
    window_draw(this);
}

window_type! {
    /// `CUICellItem`: an item's icon in a list, with the similar ones it groups
    /// (shown as "xN").
    pub struct CellItem { st: StaticData, ci: CellItemData }
    draw => cell_item_draw,
    update => cell_item_update,
    on_mouse_action => cell_item_on_mouse_action,
    on_destroy => cell_item_on_destroy,
}

impl CellItem {
    pub fn new() -> Rc<CellItem> {
        let item = make(CellItem {
            base: WindowBase::new("Cell Item"),
            st: StaticData::default(),
            ci: CellItemData::default(),
        });
        cell_item_construct(&*item);
        item
    }
}

// ---- DragDropList ----

fn container_draw(_this: &dyn Window) {
    // The list draws the cells and the items.
}

window_type! {
    /// `CUICellContainer`: the window the items are children of (it scrolls).
    pub struct CellContainer {}
    draw => container_draw,
}

/// `CUIDragDropListEx`'s data.
pub struct DragDropListData {
    pub auto_grow: Cell<bool>,
    pub grouping: Cell<bool>,
    pub custom_placement: Cell<bool>,
    pub vertical_placement: Cell<bool>,
    pub always_show_scroll: Cell<bool>,
    pub condition_bar: Cell<bool>,
    pub virtual_cells: Cell<bool>,
    /// 0 for left, 1 centre and 2 right.
    pub virtual_align_x: Cell<i32>,
    pub virtual_align_y: Cell<i32>,
    pub back_color: Cell<Color>,
    /// Shown behind the cells while an item that fits is dragged (the slots'
    /// _highlight statics), one per cell spacing apart.
    pub highlighter: RefCell<Option<Wnd>>,
    pub highlighter_spacing: Cell<Vec2>,
    /// Drawn over the cells past the capacity, up to `max_capacity` (the belt's
    /// locked cells).
    pub blocker: RefCell<Option<Wnd>>,
    pub blocker_spacing: Cell<Vec2>,
    pub max_capacity: Cell<Vec2i>,
    pub item_cell_override: Cell<Vec2i>,
    container: Wnd,
    scroll: Wnd,
    cell_size: Cell<Vec2i>,
    cell_spacing: Cell<Vec2i>,
    capacity: Cell<Vec2i>,
    start_capacity: Cell<Vec2i>,
    /// capacity.x * capacity.y, with the item covering each.
    cells: RefCell<Vec<Option<Wnd>>>,
    /// True while an item's event is with the message target.
    forwarding: Cell<bool>,
}

impl DragDropListData {
    pub fn new() -> DragDropListData {
        DragDropListData {
            auto_grow: Cell::new(false),
            grouping: Cell::new(false),
            custom_placement: Cell::new(true),
            vertical_placement: Cell::new(false),
            always_show_scroll: Cell::new(false),
            condition_bar: Cell::new(false),
            virtual_cells: Cell::new(false),
            virtual_align_x: Cell::new(0),
            virtual_align_y: Cell::new(0),
            back_color: Cell::new(WHITE),
            highlighter: RefCell::new(None),
            highlighter_spacing: Cell::new(Vec2::default()),
            blocker: RefCell::new(None),
            blocker_spacing: Cell::new(Vec2::default()),
            max_capacity: Cell::new(Vec2i::new(0, 0)),
            item_cell_override: Cell::new(Vec2i::new(0, 0)),
            container: make(CellContainer {
                base: WindowBase::new("CUICellContainer"),
            }),
            scroll: ScrollBar::new("CUIScrollBar"),
            cell_size: Cell::new(Vec2i::new(41, 41)),
            cell_spacing: Cell::new(Vec2i::new(0, 0)),
            capacity: Cell::new(Vec2i::new(0, 0)),
            start_capacity: Cell::new(Vec2i::new(0, 0)),
            cells: RefCell::new(Vec::new()),
            forwarding: Cell::new(false),
        }
    }
}

impl Default for DragDropListData {
    fn default() -> DragDropListData {
        DragDropListData::new()
    }
}

/// Does what `DragDropList`'s constructor does to its base.
pub fn drag_drop_list_construct(this: &dyn Window) {
    let d = data::<DragDropListData>(this);
    d.container.set_auto_delete(true);
    this.attach_child(&d.container);
    d.scroll.set_auto_delete(true);
    this.attach_child(&d.scroll);
}

pub fn drag_drop_list_on_destroy(this: &dyn Window) {
    if holds(&DRAG_TARGET, this) {
        hold(&DRAG_TARGET, None);
    }
    if held(&DRAG_ITEM).is_some_and(|item| item.owner_list().is_some_and(|o| o.is(this))) {
        end_drag();
    }
    this.clear_all(true);
}

fn scroll_offset(d: &DragDropListData) -> Vec2 {
    Vec2::new(0.0, -(d.scroll.get_scroll_pos() as f32))
}

fn reinit_scroll(this: &dyn Window) {
    let d = data::<DragDropListData>(this);
    let over = d.container.get_height() - this.get_height();
    d.scroll.show(d.always_show_scroll.get() || over > 0.0);
    d.scroll.set_scroll_range(0, f32_to_i32(over.ceil()).max(0));
    d.scroll.set_page_size(f32_to_i32(this.get_height()));
    if d.scroll.get_scroll_pos() > d.scroll.get_max_range() {
        d.scroll.set_scroll_pos(d.scroll.get_max_range());
    }
    d.container.set_wnd_pos(scroll_offset(d));
}

fn reinit_size(this: &dyn Window) {
    let d = data::<DragDropListData>(this);
    let (size, spacing, capacity) = (d.cell_size.get(), d.cell_spacing.get(), d.capacity.get());
    let w = size
        .x
        .wrapping_add(spacing.x)
        .wrapping_mul(capacity.x)
        .wrapping_sub(spacing.x) as f32;
    let h = size
        .y
        .wrapping_add(spacing.y)
        .wrapping_mul(capacity.y)
        .wrapping_sub(spacing.y) as f32;
    d.container
        .set_wnd_size(Vec2::new(max_f32(0.0, w), max_f32(0.0, h)));
    reinit_scroll(this);
}

/// Absolute.
fn client_area(this: &dyn Window) -> Rect {
    let d = data::<DragDropListData>(this);
    let mut r = this.get_absolute_rect();
    if d.scroll.is_shown() {
        r.x2 -= d.scroll.get_width();
    }
    r
}

/// The grid size as placed (turned for vertical lists, or overridden by the list).
fn item_cells(d: &DragDropListData, item: &dyn Window) -> Vec2i {
    let ov = d.item_cell_override.get();
    if ov.x > 0 && ov.y > 0 {
        return ov;
    }
    let mut s = item.ci().grid_size.get();
    if d.vertical_placement.get() {
        std::mem::swap(&mut s.x, &mut s.y);
    }
    s
}

fn valid_cell(d: &DragDropListData, p: Vec2i) -> bool {
    let capacity = d.capacity.get();
    p.x >= 0 && p.y >= 0 && p.x < capacity.x && p.y < capacity.y
}

fn cell_index(d: &DragDropListData, p: Vec2i) -> usize {
    (p.y * d.capacity.get().x + p.x) as usize
}

fn cell_at(d: &DragDropListData, p: Vec2i) -> Option<Wnd> {
    if valid_cell(d, p) {
        d.cells.borrow()[cell_index(d, p)].clone()
    } else {
        None
    }
}

fn is_room_free(d: &DragDropListData, pos: Vec2i, size: Vec2i) -> bool {
    for x in pos.x..pos.x.saturating_add(size.x) {
        for y in pos.y..pos.y.saturating_add(size.y) {
            if !valid_cell(d, Vec2i::new(x, y)) || cell_at(d, Vec2i::new(x, y)).is_some() {
                return false;
            }
        }
    }
    true
}

fn grow(this: &dyn Window) {
    let capacity = data::<DragDropListData>(this).capacity.get();
    this.set_cells_capacity(Vec2i::new(capacity.x, capacity.y + 1));
}

fn find_free_cell(this: &dyn Window, size: Vec2i) -> Option<Vec2i> {
    let d = data::<DragDropListData>(this);
    for _pass in 0..64 {
        let capacity = d.capacity.get();
        let mut y = 0;
        while y <= capacity.y - size.y {
            let mut x = 0;
            while x <= capacity.x - size.x {
                if is_room_free(d, Vec2i::new(x, y), size) {
                    return Some(Vec2i::new(x, y));
                }
                x += 1;
            }
            y += 1;
        }
        if !d.auto_grow.get() || size.x > capacity.x {
            break;
        }
        grow(this);
    }
    None
}

fn place_item_at_pos(this: &dyn Window, item: &Wnd, pos: Vec2i) {
    let d = data::<DragDropListData>(this);
    let cs = item_cells(d, &**item);
    for x in 0..cs.x {
        for y in 0..cs.y {
            let p = Vec2i::new(pos.x + x, pos.y + y);
            if valid_cell(d, p) {
                let at = cell_index(d, p);
                d.cells.borrow_mut()[at] = Some(item.clone());
            }
        }
    }
    let (size, spacing) = (d.cell_size.get(), d.cell_spacing.get());
    item.set_wnd_size(Vec2::new(
        size.x.wrapping_mul(cs.x) as f32,
        size.y.wrapping_mul(cs.y) as f32,
    ));
    if !d.virtual_cells.get() {
        item.set_wnd_pos(Vec2::new(
            spacing.x.wrapping_add(size.x).wrapping_mul(pos.x) as f32,
            spacing.y.wrapping_add(size.y).wrapping_mul(pos.y) as f32,
        ));
    } else {
        let mut p = Vec2::default();
        let w = cs.x.wrapping_mul(spacing.x.wrapping_add(size.x)) as f32;
        let h = cs.y.wrapping_mul(spacing.y.wrapping_add(size.y)) as f32;
        if d.virtual_align_x.get() == 1 {
            p.x = (this.get_width() - w) / 2.0;
        } else if d.virtual_align_x.get() == 2 {
            p.x = this.get_width() - w;
        }
        if d.virtual_align_y.get() == 1 {
            p.y = (this.get_height() - h) / 2.0;
        } else if d.virtual_align_y.get() == 2 {
            p.y = this.get_height() - h;
        }
        item.set_wnd_pos(p);
    }
    item.set_owner_list(Some(this));
    for c in item.childs() {
        c.set_owner_list(Some(this));
    }
    d.container.attach_child(item);
    item.update_item_text();
}

fn find_similar(d: &DragDropListData, item: &dyn Window) -> Option<Wnd> {
    d.container
        .children()
        .into_iter()
        .find(|c| !c.is(item) && c.equal_to(Some(item)))
}

/// `CUIDragDropListEx`'s methods that are not virtual.
pub trait DragDropListExt: Window {
    fn ddl(&self) -> &DragDropListData {
        data::<DragDropListData>(self.as_window())
    }

    // Set up (`CUIXmlInit::InitDragDropListEx`).
    fn init_drag_drop_list(&self, pos: Vec2, size: Vec2) {
        let d = self.ddl();
        self.set_wnd_pos(pos);
        self.set_wnd_size(size);
        d.scroll
            .init_scroll_bar(Vec2::new(size.x, 0.0), size.y, false, "default");
        d.scroll
            .set_wnd_pos(Vec2::new(size.x - d.scroll.get_width(), 0.0));
        d.scroll.set_step_size(d.cell_size.get().y);
        d.scroll.show(false);
    }

    fn set_cell_size(&self, s: Vec2i) {
        let d = self.ddl();
        d.cell_size.set(s);
        d.scroll.set_step_size(s.y.max(1));
        reinit_size(self.as_window());
    }

    fn set_cells_spacing(&self, s: Vec2i) {
        self.ddl().cell_spacing.set(s);
        reinit_size(self.as_window());
    }

    fn set_start_cells_capacity(&self, c: Vec2i) {
        self.ddl().start_capacity.set(c);
        self.set_cells_capacity(c);
    }

    fn set_cells_capacity(&self, c: Vec2i) {
        let d = self.ddl();
        // Keep what's placed: the grid grows, and rows are added at the bottom.
        let old = std::mem::take(&mut *d.cells.borrow_mut());
        let old_cap = d.capacity.get();
        let capacity = Vec2i::new(c.x.max(0), c.y.max(0));
        d.capacity.set(capacity);
        let mut cells: Vec<Option<Wnd>> = vec![None; capacity.x.wrapping_mul(capacity.y) as usize];
        for y in 0..old_cap.y.min(capacity.y) {
            for x in 0..old_cap.x.min(capacity.x) {
                cells[(y * capacity.x + x) as usize] = old[(y * old_cap.x + x) as usize].clone();
            }
        }
        *d.cells.borrow_mut() = cells;
        reinit_size(self.as_window());
    }

    fn cell_size(&self) -> Vec2i {
        self.ddl().cell_size.get()
    }

    fn cells_spacing(&self) -> Vec2i {
        self.ddl().cell_spacing.get()
    }

    fn cells_capacity(&self) -> Vec2i {
        self.ddl().capacity.get()
    }

    // Items.
    /// Places an item anywhere it fits (grouped with a similar one when grouping),
    /// growing if it can.
    fn set_cell_item(&self, item: &Wnd) {
        let this = self.as_window();
        let d = self.ddl();
        if d.grouping.get()
            && item.childs_count() == 0
            && let Some(similar) = find_similar(d, &**item)
        {
            similar.push_child(item);
            item.set_owner_list(Some(this));
            return;
        }
        // With no room, it goes on top of the first cell rather than nowhere.
        let pos = find_free_cell(this, item_cells(d, &**item)).unwrap_or_default();
        place_item_at_pos(this, item, pos);
    }

    /// Places an item at the cell under a point (UI space), when custom placement
    /// allows it and there's room.
    fn set_cell_item_at(&self, item: &Wnd, abs_pos: Vec2) {
        let d = self.ddl();
        if d.custom_placement.get() && !d.virtual_cells.get() {
            let cell = self.pick_cell(abs_pos);
            if valid_cell(d, cell) && is_room_free(d, cell, item_cells(d, &**item)) {
                place_item_at_pos(self.as_window(), item, cell);
                return;
            }
        }
        self.set_cell_item(item);
    }

    fn can_set_item(&self, item: Option<&dyn Window>) -> bool {
        let d = self.ddl();
        let Some(item) = item else { return false };
        if d.auto_grow.get() || d.virtual_cells.get() {
            return true;
        }
        if d.grouping.get() && find_similar(d, item).is_some() {
            return true;
        }
        let s = item_cells(d, item);
        let capacity = d.capacity.get();
        let mut y = 0;
        while y <= capacity.y - s.y {
            let mut x = 0;
            while x <= capacity.x - s.x {
                if is_room_free(d, Vec2i::new(x, y), s) {
                    return true;
                }
                x += 1;
            }
            y += 1;
        }
        false
    }

    /// Takes an item out of the list (a grouped one comes out of its group unless
    /// `force_root`). The item is still alive.
    fn remove_cell_item(&self, item: &dyn Window, force_root: bool) -> Option<Wnd> {
        let d = self.ddl();
        // One of a group comes out of the group.
        for root in d.container.children() {
            if root.has_child(item) {
                return root.pop_child(Some(item));
            }
        }
        if !force_root && item.childs_count() > 0 {
            return item.pop_child(None);
        }
        for c in d.cells.borrow_mut().iter_mut() {
            if c.as_ref().is_some_and(|c| c.is(item)) {
                *c = None;
            }
        }
        let item = item.rc();
        item.set_owner_list(None);
        d.container.detach_child(&*item);
        Some(item)
    }

    fn clear_all(&self, destroy: bool) {
        let d = self.ddl();
        d.cells.borrow_mut().iter_mut().for_each(|c| *c = None);
        loop {
            let Some(c) = d.container.children().last().cloned() else {
                break;
            };
            d.container.detach_child(&*c);
            if holds(&DRAG_ITEM, &*c) {
                end_drag();
            }
            if destroy {
                window_destroy(&*c);
            } else {
                c.set_owner_list(None);
            }
        }
        if d.auto_grow.get() {
            self.set_cells_capacity(d.start_capacity.get());
        }
    }

    fn items_count(&self) -> usize {
        self.ddl().container.children().len()
    }

    fn get_item_idx(&self, index: usize) -> Option<Wnd> {
        self.ddl().container.children().get(index).cloned()
    }

    /// Returns whether the item, or a group holding it, is in this list.
    fn is_owner(&self, item: &dyn Window) -> bool {
        self.ddl()
            .container
            .children()
            .iter()
            .any(|c| c.is(item) || c.has_child(item))
    }

    /// Returns every item in the list, with groups opened up.
    fn all_items(&self) -> Vec<Wnd> {
        let mut out = Vec::new();
        for c in self.ddl().container.children() {
            let childs = c.childs();
            out.push(c);
            out.extend(childs);
        }
        out
    }

    fn compact(&self) {
        let this = self.as_window();
        let d = self.ddl();
        let items = d.container.children();
        d.cells.borrow_mut().iter_mut().for_each(|c| *c = None);
        for c in &items {
            d.container.detach_child(&**c);
        }
        if d.auto_grow.get() {
            self.set_cells_capacity(d.start_capacity.get());
        }
        for c in &items {
            let pos = find_free_cell(this, item_cells(d, &**c)).unwrap_or_default();
            place_item_at_pos(this, c, pos);
        }
    }

    fn pick_cell(&self, abs_pos: Vec2) -> Vec2i {
        let d = self.ddl();
        let r = d.container.get_absolute_rect();
        let (px, py) = (abs_pos.x - r.x1, abs_pos.y - r.y1);
        let (capacity, size, spacing) = (d.capacity.get(), d.cell_size.get(), d.cell_spacing.get());
        if capacity.x <= 0 || capacity.y <= 0 {
            return Vec2i::new(-1, -1);
        }
        let res = Vec2i::new(
            f32_to_i32(
                (px / (size.x as f32
                    + spacing.x.wrapping_mul(capacity.x - 1) as f32 / capacity.x as f32))
                    .floor(),
            ),
            f32_to_i32(
                (py / (size.y as f32
                    + spacing.y.wrapping_mul(capacity.y - 1) as f32 / capacity.y as f32))
                    .floor(),
            ),
        );
        if valid_cell(d, res) {
            res
        } else {
            Vec2i::new(-1, -1)
        }
    }
}

impl<T: Window + ?Sized> DragDropListExt for T {}

pub fn drag_drop_list_update(this: &dyn Window) {
    let d = data::<DragDropListData>(this);
    d.container.set_wnd_pos(scroll_offset(d));
    window_update(this);
    let highlighter = d.highlighter.borrow().clone();
    if let Some(highlighter) = highlighter {
        highlighter.update();
    }
}

/// Draws a static once (virtual cells), or once per cell, `spacing` apart
/// (`CUICellContainer::Draw`).
fn draw_per_cell(d: &DragDropListData, s: &Wnd, spacing: Vec2, x1: i32, x2: i32, y1: i32, y2: i32) {
    if d.virtual_cells.get() {
        s.draw();
        return;
    }
    let old = s.get_wnd_pos();
    for x in x1..x2 {
        for y in y1..y2 {
            s.set_wnd_pos(Vec2::new(
                old.x + spacing.x * x as f32,
                old.y + spacing.y * y as f32,
            ));
            s.draw();
        }
    }
    s.set_wnd_pos(old);
}

/// The cells (ui\ui_grid: four states side by side), and the selected item's
/// lighter.
fn draw_cell_grid(d: &DragDropListData, client: &Rect, capacity: Vec2i) {
    let back_color = d.back_color.get();
    if (back_color >> 24) == 0 || capacity.x <= 0 || capacity.y <= 0 {
        return;
    }
    let cr = d.container.get_absolute_rect();
    let mut grid_size = with_ui(|ui| {
        ui.texture_size
            .as_ref()
            .map(|texture_size| texture_size("ui\\ui_grid"))
    })
    .flatten()
    .unwrap_or_default();
    if grid_size.x <= 0.0 || grid_size.y <= 0.0 {
        grid_size = Vec2::new(256.0, 64.0);
    }
    let (size, spacing) = (d.cell_size.get(), d.cell_spacing.get());
    with_ui(|ui| ui.push_scissor(client));
    for y in 0..capacity.y {
        for x in 0..capacity.x {
            let sx = cr.x1 + (x.wrapping_mul(size.x.wrapping_add(spacing.x))) as f32;
            let sy = cr.y1 + (y.wrapping_mul(size.y.wrapping_add(spacing.y))) as f32;
            let screen = Rect::new(sx, sy, sx + size.x as f32, sy + size.y as f32);
            if !screen.intersects(client) {
                continue;
            }
            let mode = cell_at(d, Vec2i::new(x, y)).map_or(0, |c| {
                let ci = c.ci();
                if ci.mark.get() {
                    2
                } else {
                    i32::from(ci.selected.get())
                }
            });
            let quad = DrawQuad {
                texture: "ui\\ui_grid".to_string(),
                screen,
                texels: Rect::new(
                    grid_size.x * 0.25 * mode as f32,
                    0.0,
                    grid_size.x * 0.25 * (mode + 1) as f32,
                    grid_size.y,
                ),
                color: back_color,
                ..DrawQuad::default()
            };
            with_ui(|ui| ui.add_quad(quad));
        }
    }
    with_ui(|ui| ui.pop_scissor());
}

/// The blocker over the cells the list can't use now (the belt's beyond what
/// the outfit holds, or the helmet's under an outfit with its own).
fn draw_blocker(d: &DragDropListData, capacity: Vec2i) {
    let max_capacity = d.max_capacity.get();
    let blocker = d.blocker.borrow().clone();
    if let Some(blocker) =
        blocker.filter(|_| max_capacity.x > capacity.x || max_capacity.y > capacity.y)
    {
        if d.virtual_cells.get() {
            blocker.draw();
        } else {
            draw_per_cell(
                d,
                &blocker,
                d.blocker_spacing.get(),
                if max_capacity.x > capacity.x {
                    capacity.x
                } else {
                    max_capacity.x - 1
                },
                max_capacity.x,
                if max_capacity.y > capacity.y {
                    capacity.y
                } else {
                    max_capacity.y - 1
                },
                max_capacity.y,
            );
        }
    }
}

pub fn drag_drop_list_draw(this: &dyn Window) {
    if !has_ui() {
        return;
    }
    let d = data::<DragDropListData>(this);
    let client = client_area(this);
    let capacity = d.capacity.get();
    let highlighter = d.highlighter.borrow().clone();
    if let Some(highlighter) = highlighter.filter(|h| h.is_shown()) {
        draw_per_cell(
            d,
            &highlighter,
            d.highlighter_spacing.get(),
            0,
            capacity.x.max(1),
            0,
            capacity.y.max(1),
        );
    }

    draw_cell_grid(d, &client, capacity);
    with_ui(|ui| ui.push_scissor(&client));
    let dragged = held(&DRAG_ITEM);
    for w in d.container.children() {
        if w.is_shown() && !dragged.as_ref().is_some_and(|dragged| dragged.is(&*w)) {
            w.draw();
        }
    }
    with_ui(|ui| ui.pop_scissor());
    draw_blocker(d, capacity);
    if d.scroll.is_shown() {
        d.scroll.draw();
    }
}

pub fn drag_drop_list_on_mouse_action(
    this: &dyn Window,
    x: f32,
    y: f32,
    mouse_action: i32,
) -> bool {
    let d = data::<DragDropListData>(this);
    if (mouse_action == msg::WINDOW_MOUSE_WHEEL_DOWN || mouse_action == msg::WINDOW_MOUSE_WHEEL_UP)
        && d.scroll.is_shown()
    {
        if mouse_action == msg::WINDOW_MOUSE_WHEEL_DOWN {
            d.scroll.try_scroll_inc(true);
        } else {
            d.scroll.try_scroll_dec(true);
        }
        d.container.set_wnd_pos(scroll_offset(d));
        return true;
    }
    window_on_mouse_action(this, x, y, mouse_action)
}

pub fn drag_drop_list_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    message: i32,
    data_of: Option<&dyn Any>,
) {
    let d = data::<DragDropListData>(this);
    if message == msg::DRAG_DROP_ITEM_DRAG {
        start_drag(sender);
        return;
    }
    if message == msg::SCROLLBAR_VSCROLL {
        d.container.set_wnd_pos(scroll_offset(d));
        return;
    }
    // Its items' events go to whoever handles the list (the actor menu), with the
    // item as sender. Anything else is `CUIWindow`'s broadcast to the children.
    if sender.is_some_and(|s| {
        try_data::<CellItemData>(s).is_some() && s.owner_list().is_some_and(|o| o.is(this))
    }) {
        // Handed back while it is being passed on (a target that doesn't take it sends
        // it on to its children, this list among them): it stops here, or it would go
        // round without end.
        if d.forwarding.get() {
            return;
        }
        if let Some(target) = this.get_message_target().filter(|t| !t.is(this)) {
            d.forwarding.set(true);
            target.send_message(sender, message, data_of);
            d.forwarding.set(false);
        }
        return;
    }
    window_send_message(this, sender, message, data_of);
}

window_type! {
    /// `CUIDragDropListEx` with its `CUICellContainer`.
    pub struct DragDropList { ddl: DragDropListData }
    draw => drag_drop_list_draw,
    update => drag_drop_list_update,
    on_mouse_action => drag_drop_list_on_mouse_action,
    send_message => drag_drop_list_send_message,
    on_destroy => drag_drop_list_on_destroy,
}

impl DragDropList {
    pub fn new(window_name: &str) -> Rc<DragDropList> {
        let list = make(DragDropList {
            base: WindowBase::new(window_name),
            ddl: DragDropListData::new(),
        });
        drag_drop_list_construct(&*list);
        list
    }
}

// The item being dragged (one at a time), where it was grabbed, and the list
// under it.

pub fn drag_item() -> Option<Wnd> {
    held(&DRAG_ITEM)
}

pub fn drag_target() -> Option<Wnd> {
    held(&DRAG_TARGET)
}

pub fn start_drag(item: Option<&dyn Window>) {
    hold(&DRAG_ITEM, item);
    hold(
        &DRAG_TARGET,
        item.and_then(|item| item.owner_list()).as_deref(),
    );
}

pub fn end_drag() {
    hold(&DRAG_ITEM, None);
    hold(&DRAG_TARGET, None);
    hold(&MOUSE_SELECTED, None);
}

/// Follows the cursor, and the list under it (from `candidates`) becomes the
/// target.
pub fn update_drag(candidates: &[Wnd]) {
    if held(&DRAG_ITEM).is_none() {
        return;
    }
    let Some(cursor) = with_ui(|ui| ui.cursor) else {
        return;
    };
    hold(&DRAG_TARGET, None);
    for l in candidates {
        if l.is_shown() && l.get_absolute_rect().contains_point(&cursor) {
            hold(&DRAG_TARGET, Some(&**l));
        }
    }
}

/// Draws the dragged item at the cursor.
pub fn draw_drag_item() {
    let Some(item) = held(&DRAG_ITEM) else { return };
    let Some(cursor) = with_ui(|ui| ui.cursor) else {
        return;
    };
    // `CUIDragItem`: the icon at the cursor, the way it was grabbed, a little
    // see-through.
    let turned = item
        .owner_list()
        .is_some_and(|from| from.ddl().vertical_placement.get());
    let size = item.get_wnd_size();
    let grab = DRAG_GRAB.with(|g| g.get());
    let r = Rect::new(
        cursor.x - grab.x,
        cursor.y - grab.y,
        cursor.x - grab.x + size.x,
        cursor.y - grab.y + size.y,
    );
    item.draw_icon(
        &r,
        turned,
        (item.get_texture_color() & 0x00FF_FFFF) | 0xDC00_0000,
    );
}

/// `CUIXmlInit::InitDragDropListEx` (`xml_init::init_drag_drop_list`).
pub fn init_drag_drop_list(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    let Some(node) = xml.navigate_to_node(path, index) else {
        return false;
    };
    let node = Some(node);
    let pos = Vec2::new(
        xml.read_attrib_flt_of(node, "x", 0.0),
        xml.read_attrib_flt_of(node, "y", 0.0),
    );
    let size = Vec2::new(
        xml.read_attrib_flt_of(node, "width", 0.0),
        xml.read_attrib_flt_of(node, "height", 0.0),
    );
    w.set_cell_size(Vec2i::new(
        xml.read_attrib_int_of(node, "cell_width", 0),
        xml.read_attrib_int_of(node, "cell_height", 0),
    ));
    w.set_cells_spacing(Vec2i::new(
        xml.read_attrib_int_of(node, "cell_sp_x", 0),
        xml.read_attrib_int_of(node, "cell_sp_y", 0),
    ));
    w.init_drag_drop_list(pos, size);
    xml_init::init_alignment(xml, path, index, w);
    w.set_start_cells_capacity(Vec2i::new(
        xml.read_attrib_int_of(node, "cols_num", 0),
        xml.read_attrib_int_of(node, "rows_num", 0),
    ));
    let d = w.ddl();
    d.item_cell_override.set(Vec2i::new(
        xml.read_attrib_int_of(node, "item_cell_size_override_x", 0),
        xml.read_attrib_int_of(node, "item_cell_size_override_y", 0),
    ));
    d.auto_grow
        .set(xml.read_attrib_int_of(node, "unlimited", 0) != 0);
    d.grouping
        .set(xml.read_attrib_int_of(node, "group_similar", 0) != 0);
    d.custom_placement
        .set(xml.read_attrib_int_of(node, "custom_placement", 1) != 0);
    d.vertical_placement
        .set(xml.read_attrib_int_of(node, "vertical_placement", 0) != 0);
    d.always_show_scroll
        .set(xml.read_attrib_int_of(node, "always_show_scroll", 0) != 0);
    d.condition_bar
        .set(xml.read_attrib_int_of(node, "condition_progress_bar", 0) != 0);
    d.virtual_cells
        .set(xml.read_attrib_int_of(node, "virtual_cells", 0) != 0);
    if d.virtual_cells.get() {
        let align = |a: &str, vertical: bool| {
            if a == "c" {
                1
            } else if a == if vertical { "b" } else { "r" } {
                2
            } else {
                0
            }
        };
        d.virtual_align_y
            .set(align(&xml.read_attrib_of(node, "vc_vert_align", ""), true));
        d.virtual_align_x.set(align(
            &xml.read_attrib_of(node, "vc_horiz_align", ""),
            false,
        ));
    }
    d.back_color.set(xml_init::get_color_of(xml, node, WHITE));
    // The scroll, now that the size and flags are known.
    w.set_cells_capacity(w.cells_capacity());
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::core::{Context, FileSystem, load_ui};

    #[test]
    fn items_are_placed_grouped_and_dragged() {
        let fs = FileSystem {
            read: Rc::new(|path: &str| {
                match path {
                "configs/ui/actor_menu_item.xml" => Some("<w><cell_item_text x=\"0\" y=\"0\" width=\"30\" height=\"16\"/></w>".to_string()),
                "configs/ui/lists.xml" => Some(
                    "<w><bag x=\"10\" y=\"20\" width=\"200\" height=\"100\" cell_width=\"40\" cell_height=\"40\" cols_num=\"4\" rows_num=\"2\" unlimited=\"1\" group_similar=\"1\"/>\
                     <slot x=\"300\" y=\"20\" width=\"80\" height=\"80\" cell_width=\"40\" cell_height=\"40\" cols_num=\"2\" rows_num=\"2\"/><st x=\"1\" y=\"2\" width=\"3\" height=\"4\"/></w>"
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
        assert!(ctx.borrow().load_xml(&mut xml, "lists.xml", "ui"));
        let root: Wnd = PlainWindow::new("root");
        root.set_wnd_rect(Rect::new(0.0, 0.0, 1024.0, 768.0));
        let bag = xml_init::create_drag_drop_list(&xml, "bag", Some(&*root), 0)
            .expect("the bag's node is there");
        let slot = xml_init::create_drag_drop_list(&xml, "slot", Some(&*root), 0)
            .expect("the slot's node is there");
        assert!(
            xml_init::create_drag_drop_list(&xml, "nothing", Some(&*root), 0).is_none()
                && xml_init::create_static(&xml, "st", Some(&*root), 1).is_none(),
            "no node, no control"
        );
        let st = xml_init::create_static(&xml, "st", None, 0).expect("the static's node is there");
        assert!(
            st.get_parent().is_none()
                && !st.is_auto_delete()
                && bag.is_auto_delete()
                && bag.get_parent().is_some_and(|p| p.is(&*root)),
            "a control is its parent's to delete when it has one"
        );
        // The lists' events go to the root, a plain window, which hands them back down,
        // and the lists stop them there.
        assert!(
            bag.ddl().auto_grow.get()
                && bag.ddl().grouping.get()
                && bag.cells_capacity() == Vec2i::new(4, 2)
                && !slot.ddl().auto_grow.get()
        );

        let item = |w: i32, h: i32, number: i32| -> Wnd {
            let item = CellItem::new();
            item.ci.grid_size.set(Vec2i::new(w, h));
            *item.ci.data.borrow_mut() = Some(Rc::new(number));
            item.init_decorations();
            item
        };
        let number = |w: &Wnd| {
            *w.ci()
                .data
                .borrow()
                .as_ref()
                .unwrap()
                .downcast_ref::<i32>()
                .unwrap()
        };
        let (a, b, c, wide) = (item(1, 1, 1), item(1, 1, 2), item(1, 1, 3), item(3, 2, 4));
        bag.set_cell_item(&a);
        bag.set_cell_item(&wide);
        assert_eq!(
            (a.get_wnd_pos(), wide.get_wnd_pos(), wide.get_wnd_size()),
            (
                Vec2::new(0.0, 0.0),
                Vec2::new(40.0, 0.0),
                Vec2::new(120.0, 80.0)
            ),
            "each in the first room that is free"
        );
        bag.set_cell_item(&b);
        bag.set_cell_item(&c);
        assert!(
            bag.items_count() == 2
                && bag.all_items().len() == 4
                && a.childs_count() == 2
                && b.owner_list().is_some_and(|o| o.is(&*bag)),
            "the same size groups under the first"
        );
        let count = a.children()[0].clone();
        assert!(count.is_shown() && count.get_text() == "x3");

        // One of the group taken out: the one asked for comes out as the last child,
        // with the data swapped so that it is still the one asked for.
        let got = bag.remove_cell_item(&*b, false).unwrap();
        assert!(
            got.is(&*c)
                && number(&got) == 2
                && number(&b) == 3
                && got.owner_list().is_none()
                && count.get_text() == "x2"
        );
        // The root asked for without force: a child comes out standing for it.
        let got = bag.remove_cell_item(&*a, false).unwrap();
        assert!(got.is(&*b) && number(&got) == 1 && number(&a) == 3 && !count.is_shown());

        // The slot has room for four cells: the wide one doesn't fit, and a small one
        // does.
        assert!(
            !slot.can_set_item(Some(&*wide))
                && slot.can_set_item(Some(&*b))
                && bag.can_set_item(Some(&*wide))
                && !slot.can_set_item(None)
        );
        slot.set_cell_item_at(&b, Vec2::new(300.0 + 45.0, 20.0 + 45.0));
        assert_eq!(
            (
                b.get_wnd_pos(),
                slot.pick_cell(Vec2::new(345.0, 65.0)),
                slot.pick_cell(Vec2::new(10.0, 10.0))
            ),
            (Vec2::new(40.0, 40.0), Vec2i::new(1, 1), Vec2i::new(-1, -1)),
            "placed where it was dropped"
        );

        // Dragged: the button down on the item and the mouse moved with it down, and
        // the list under the cursor is the target.
        root.update();
        ctx.borrow_mut().cursor = Vec2::new(350.0, 70.0);
        ctx.borrow_mut().mouse_down[0] = true;
        assert!(
            root.on_mouse_action(350.0, 70.0, msg::WINDOW_LBUTTON_DOWN) && drag_item().is_none()
        );
        ctx.borrow_mut().cursor = Vec2::new(30.0, 40.0);
        assert!(root.on_mouse_action(352.0, 72.0, msg::WINDOW_MOUSE_MOVE));
        assert!(
            drag_item().is_some_and(|d| d.is(&*b)) && drag_target().is_some_and(|t| t.is(&*slot))
        );
        update_drag(&[bag.clone(), slot.clone()]);
        assert!(drag_target().is_some_and(|t| t.is(&*bag)));
        ctx.borrow_mut().draw.clear();
        root.draw();
        draw_drag_item();
        let taken = slot.remove_cell_item(&*b, false).unwrap();
        end_drag();
        bag.set_cell_item(&taken);
        assert!(
            drag_item().is_none()
                && slot.items_count() == 0
                && a.has_child(&*b)
                && bag.is_owner(&*b),
            "dropped on the bag, it groups with the one there"
        );

        // A list destroyed takes its items with it, and a group's root takes its
        // children.
        bag.clear_all(true);
        assert!(bag.items_count() == 0 && bag.cells_capacity() == Vec2i::new(4, 2));
        window_destroy(&*root);
        window_destroy(&*st);
    }
}
