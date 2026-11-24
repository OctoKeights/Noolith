//! The inventory. The port of `Converter/NoolithData/src/Ui/UiActorMenu.cpp`
//! (OpenXRay xrGame/ui/UIActorMenu*, and Call of Pripyat's actor_menu.xml).
//!
//! It has the slots (pistol, rifle, outfit, helmet, detector), the belt of
//! artefacts, the backpack, the quick slots, and the side where items are
//! dropped. Items are moved by dragging or double clicking, and there is the
//! right click's menu (`CUIPropertiesBox`), the item's description when the
//! mouse rests on it (`CUIItemInfo`), the actor's state (`ui_actor_state_wnd`),
//! weight and money. With a partner, it is the search window on a body or a
//! box, or the trade window with a trader.
//!
//! The game's items are `ItemRef`s where the C++ has plain pointers, and two
//! are the same item when they point at the same one. A cell item stands for
//! its item through its `data`. The partners are traits a host implements.
//! Their methods and the menu's callbacks are called with nothing of the menu
//! or the actor borrowed, so they may change the actor's things.

use crate::cpp::{clamp_f32, f32_to_i32, f32_to_u32, max_f32};
use crate::game::actor::{Actor, ActorRef, Inventory, Item, ItemRef, Place};
use crate::game::items::{
    DETECTOR_SLOT, HELMET_SLOT, INV_SLOT_2, INV_SLOT_3, ItemInfo, ItemKind, NO_SLOT, OUTFIT_SLOT,
};
use crate::game::upgrades::UpgradeResult;
use crate::ini::Ini;
use crate::ui::controls::*;
use crate::ui::core::{BASE_HEIGHT, BASE_WIDTH, Color, Font, Rect, Vec2, color_argb, with_ui};
use crate::ui::dialog::*;
use crate::ui::drag_drop::*;
use crate::ui::input::key_code_from_name;
use crate::ui::window::*;
use crate::ui::xml::XmlReader;
use crate::ui::xml_init::{self, XmlScope};
use crate::window_type;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// `INV_GRID_WIDTH`.
const ICON_CELL: f32 = 50.0;

fn translate(id: &str) -> String {
    with_ui(|ui| ui.strings.translate(id)).unwrap_or_else(|| id.to_string())
}

fn currency() -> String {
    with_ui(|ui| {
        ui.strings
            .has("st_currency")
            .then(|| ui.strings.translate("st_currency"))
    })
    .flatten()
    .unwrap_or_else(|| "RU".to_string())
}

fn same(a: &ItemRef, b: &ItemRef) -> bool {
    Rc::ptr_eq(a, b)
}

type Part = RefCell<Option<Wnd>>;

fn part(p: &Part) -> Option<Wnd> {
    p.borrow().clone()
}

/// Returns whether a window is the one a part holds, as the C++ compares
/// pointers: nobody is a part that isn't there.
fn is_part(sender: Option<&dyn Window>, p: &Part) -> bool {
    match (sender, part(p)) {
        (Some(sender), Some(w)) => w.is(sender),
        (None, None) => true,
        _ => false,
    }
}

// ---- InventoryCellItem ----

/// What makes a cell item an inventory one.
#[derive(Default)]
pub struct InventoryCellData;

/// Returns the game item a cell item stands for, if it is an inventory cell
/// item.
pub fn cell_game_item(w: &dyn Window) -> Option<ItemRef> {
    try_data::<InventoryCellData>(w)?;
    let data = data::<CellItemData>(w).data.borrow().clone()?;
    data.downcast::<RefCell<Item>>().ok()
}

pub fn inventory_cell_equal_to(this: &dyn Window, other: Option<&dyn Window>) -> bool {
    let (Some(o), Some(mine)) = (other.and_then(cell_game_item), cell_game_item(this)) else {
        return false;
    };
    let (o, mine) = (o.borrow(), mine.borrow());
    // `CUIInventoryCellItem::EqualTo`: the same section in about the same condition
    // (for food, the same portions).
    o.section == mine.section
        && (o.condition - mine.condition).abs() < 0.01
        && o.portions == mine.portions
        && !mine.info.as_ref().is_some_and(|info| info.is_weapon())
}

pub fn inventory_cell_update_item_text(this: &dyn Window) {
    if let Some(item) = cell_game_item(this) {
        let item = item.borrow();
        if item
            .info
            .as_ref()
            .is_some_and(|info| info.kind == ItemKind::Ammo)
        {
            // `CUIAmmoCellItem`: the rounds in all the boxes.
            let mut rounds = item.ammo;
            for c in this.childs() {
                if let Some(child) = cell_game_item(&*c) {
                    rounds = rounds.wrapping_add(child.borrow().ammo);
                }
            }
            this.set_count_text(&rounds.to_string());
            return;
        }
    }
    cell_item_update_item_text(this);
}

pub fn inventory_cell_condition_value(this: &dyn Window) -> f32 {
    let Some(item) = cell_game_item(this) else {
        return -1.0;
    };
    let item = item.borrow();
    let Some(info) = &item.info else { return -1.0 };
    if info.kind == ItemKind::Eatable && info.portions > 1 {
        return item.portions as f32 / info.portions as f32;
    }
    if info.using_condition {
        item.condition
    } else {
        -1.0
    }
}

window_type! {
    /// `CUIInventoryCellItem`: an inventory item's icon (an ammo box shows its
    /// rounds).
    pub struct InventoryCellItem { st: StaticData, ci: CellItemData, inv: InventoryCellData }
    draw => cell_item_draw,
    update => cell_item_update,
    on_mouse_action => cell_item_on_mouse_action,
    on_destroy => cell_item_on_destroy,
    equal_to => inventory_cell_equal_to,
    update_item_text => inventory_cell_update_item_text,
    condition_value => inventory_cell_condition_value,
}

impl InventoryCellItem {
    pub fn new(item: Option<&ItemRef>) -> Rc<InventoryCellItem> {
        let cell = make(InventoryCellItem {
            base: WindowBase::new("Cell Item"),
            st: StaticData::default(),
            ci: CellItemData::default(),
            inv: InventoryCellData,
        });
        cell_item_construct(&*cell);
        *cell.ci.data.borrow_mut() = item.map(|item| {
            let data: Rc<dyn Any> = item.clone();
            data
        });
        cell.init_decorations();
        let info = item.and_then(|item| item.borrow().info.clone());
        if let Some(info) = info {
            cell.ci
                .grid_size
                .set(Vec2i::new(info.grid_width, info.grid_height));
            cell.init_texture("ui\\ui_icon_equipment");
            cell.set_texture_rect(Rect::new(
                info.grid_x as f32 * ICON_CELL,
                info.grid_y as f32 * ICON_CELL,
                info.grid_x.wrapping_add(info.grid_width) as f32 * ICON_CELL,
                info.grid_y.wrapping_add(info.grid_height) as f32 * ICON_CELL,
            ));
            cell.set_stretch_texture(true);
        }
        cell.update_item_text();
        cell
    }
}

// ---- PropertiesBox ----

struct Entry {
    text: String,
    tag: i32,
    data: usize,
}

/// `CUIPropertiesBox`'s data.
pub struct PropertiesBoxData {
    items: RefCell<Vec<Entry>>,
    font: RefCell<Option<Rc<Font>>>,
    color: Cell<Color>,
    color_selected: Cell<Color>,
    item_height: Cell<f32>,
    left: Cell<f32>,
    right: Cell<f32>,
    top: Cell<f32>,
    bottom: Cell<f32>,
    hovered: Cell<i32>,
    clicked_tag: Cell<i32>,
    clicked_data: Cell<usize>,
}

impl Default for PropertiesBoxData {
    fn default() -> PropertiesBoxData {
        PropertiesBoxData {
            items: RefCell::new(Vec::new()),
            font: RefCell::new(None),
            color: Cell::new(0xFF96_9696),
            color_selected: Cell::new(0xFFDC_DCDC),
            item_height: Cell::new(18.0),
            left: Cell::new(20.0),
            right: Cell::new(10.0),
            top: Cell::new(10.0),
            bottom: Cell::new(10.0),
            hovered: Cell::new(-1),
            clicked_tag: Cell::new(-1),
            clicked_data: Cell::new(0),
        }
    }
}

/// `CUIPropertiesBox`'s methods that are not virtual.
pub trait PropertiesBoxExt: Window {
    fn props(&self) -> &PropertiesBoxData {
        data::<PropertiesBoxData>(self.as_window())
    }

    /// Reads it from actor_menu.xml's `properties_box` (the texture, and the list's
    /// fonts and item height).
    fn init_properties_box(&self, xml: &XmlReader) {
        let d = self.props();
        let texture = xml.read(
            "properties_box:texture",
            0,
            "ui_inGame2_demo_player_info_window",
        );
        self.init_frame_texture(&texture);
        let list = xml.navigate_to_node("properties_box:list", 0);
        if list.is_some() {
            d.item_height
                .set(xml.read_attrib_flt_of(list, "item_height", 18.0));
            d.left.set(xml.read_attrib_flt_of(list, "left_ident", 20.0));
            d.right
                .set(xml.read_attrib_flt_of(list, "right_ident", 10.0));
            d.bottom
                .set(xml.read_attrib_flt_of(list, "bottom_indent", 10.0));
            let (color, font) = xml_init::init_font(xml, "properties_box:list:font", 0);
            d.color.set(color);
            *d.font.borrow_mut() = font;
            if xml
                .navigate_to_node("properties_box:list:font_s", 0)
                .is_some()
            {
                d.color_selected
                    .set(xml_init::init_font(xml, "properties_box:list:font_s", 0).0);
            }
        }
        if d.font.borrow().is_none() {
            let default = with_ui(|ui| ui.fonts.default_font().cloned()).flatten();
            *d.font.borrow_mut() = default;
        }
    }

    fn remove_all_properties(&self) {
        let d = self.props();
        d.items.borrow_mut().clear();
        d.hovered.set(-1);
    }

    fn add_property(&self, string_id: &str, tag: i32, data: usize) {
        let d = self.props();
        d.items.borrow_mut().push(Entry {
            text: translate(string_id),
            tag,
            data,
        });
        // `AutoUpdateSize`: as wide as the longest text, and as tall as the items.
        let font = d.font.borrow().clone();
        let mut w = 0.0f32;
        for e in d.items.borrow().iter() {
            w = max_f32(w, font.as_ref().map_or(100.0, |font| font.width(&e.text)));
        }
        let count = d.items.borrow().len();
        self.set_wnd_size(Vec2::new(
            w + d.left.get() + d.right.get() + 10.0,
            count as f32 * d.item_height.get() + d.top.get() + d.bottom.get(),
        ));
    }

    /// Shows it at a point (UI space), inside a rectangle.
    fn show_properties_at(&self, parent_rect: &Rect, point: Vec2) {
        let this = self.as_window();
        let d = self.props();
        // `CUIPropertiesBox::Show`: left of the point if there's room, and above it if
        // not below.
        let size = this.get_wnd_size();
        let mut pos = if point.x - size.x > parent_rect.x1 && point.y + size.y < parent_rect.y2 {
            Vec2::new(point.x - size.x, point.y)
        } else if point.x - size.x > parent_rect.x1 && point.y - size.y > parent_rect.y1 {
            Vec2::new(point.x - size.x, point.y - size.y)
        } else if point.x + size.x < parent_rect.x2 && point.y - size.y > parent_rect.y1 {
            Vec2::new(point.x, point.y - size.y)
        } else {
            point
        };
        // The position is the parent's, as the parent is the dialog covering the
        // screen.
        let parent = this.get_parent();
        if let Some(parent) = &parent {
            let p = parent.get_absolute_rect();
            pos.x -= p.x1;
            pos.y -= p.y1;
        }
        this.set_wnd_pos(pos);
        d.clicked_tag.set(-1);
        d.clicked_data.set(0);
        d.hovered.set(-1);
        this.show(true);
        if let Some(parent) = &parent {
            parent.set_capture(Some(this), true);
            parent.set_keyboard_capture(Some(this), true);
        }
    }

    fn hide_properties(&self) {
        let this = self.as_window();
        this.show(false);
        if let Some(parent) = this.get_parent() {
            parent.set_capture(Some(this), false);
            parent.set_keyboard_capture(Some(this), false);
        }
    }

    fn properties_empty(&self) -> bool {
        self.props().items.borrow().is_empty()
    }

    fn clicked_tag(&self) -> i32 {
        self.props().clicked_tag.get()
    }

    fn clicked_data(&self) -> usize {
        self.props().clicked_data.get()
    }
}

impl<T: Window + ?Sized> PropertiesBoxExt for T {}

pub fn properties_box_on_mouse_action(
    this: &dyn Window,
    x: f32,
    y: f32,
    mouse_action: i32,
) -> bool {
    let d = data::<PropertiesBoxData>(this);
    this.base().cursor_pos.set(Vec2::new(x, y));
    let over = x >= 0.0 && y >= 0.0 && x < this.get_width() && y < this.get_height();
    let index = if over {
        f32_to_i32(((y - d.top.get()) / d.item_height.get()).floor())
    } else {
        -1
    };
    let count = d.items.borrow().len() as i32;
    d.hovered.set(if index >= 0 && index < count {
        index
    } else {
        -1
    });
    let down =
        mouse_action == msg::WINDOW_LBUTTON_DOWN || mouse_action == msg::WINDOW_LBUTTON_DB_CLICK;
    if (down || mouse_action == msg::WINDOW_RBUTTON_DOWN) && !over {
        this.hide_properties();
        return true;
    }
    if down && d.hovered.get() >= 0 {
        {
            let items = d.items.borrow();
            let entry = &items[d.hovered.get() as usize];
            d.clicked_tag.set(entry.tag);
            d.clicked_data.set(entry.data);
        }
        this.hide_properties();
        if let Some(target) = this.get_message_target() {
            target.send_message(Some(this), msg::PROPERTY_CLICKED, None);
        }
    }
    true
}

pub fn properties_box_on_keyboard_action(
    this: &dyn Window,
    dik: i32,
    keyboard_action: i32,
) -> bool {
    if keyboard_action == msg::WINDOW_KEY_PRESSED && dik == key_code_from_name("kESCAPE") {
        this.hide_properties();
    }
    true
}

pub fn properties_box_draw(this: &dyn Window) {
    frame_window_draw(this);
    let d = data::<PropertiesBoxData>(this);
    let Some(font) = d.font.borrow().clone() else {
        return;
    };
    let r = this.get_absolute_rect();
    let texts: Vec<String> = d.items.borrow().iter().map(|e| e.text.clone()).collect();
    for (i, text) in texts.iter().enumerate() {
        let y = r.y1
            + d.top.get()
            + i as f32 * d.item_height.get()
            + (d.item_height.get() - font.ui_height()) / 2.0;
        draw_text(
            &font,
            text,
            r.x1 + d.left.get(),
            y,
            if i as i32 == d.hovered.get() {
                d.color_selected.get()
            } else {
                d.color.get()
            },
            TextAlign::Left,
        );
    }
}

window_type! {
    /// `CUIPropertiesBox`: the right click's menu of actions.
    pub struct PropertiesBox { fw: FrameWindowData, props: PropertiesBoxData }
    draw => properties_box_draw,
    on_mouse_action => properties_box_on_mouse_action,
    on_keyboard_action => properties_box_on_keyboard_action,
}

impl PropertiesBox {
    pub fn new() -> Rc<PropertiesBox> {
        let b = make(PropertiesBox {
            base: WindowBase::new("property_box"),
            fw: FrameWindowData::default(),
            props: PropertiesBoxData::default(),
        });
        window_show(&*b, false);
        b
    }
}

// ---- ItemInfoWnd ----

/// `CUIItemInfo`'s data.
pub struct ItemInfoData {
    pub delay_ms: Cell<f32>,
    frame: Part,
    name: Part,
    weight: Part,
    cost: Part,
    line: Part,
    condition_bar: Part,
    description: Part,
    description_pos: Cell<Vec2>,
    description_width: Cell<f32>,
}

impl Default for ItemInfoData {
    fn default() -> ItemInfoData {
        ItemInfoData {
            delay_ms: Cell::new(810.0),
            frame: Part::default(),
            name: Part::default(),
            weight: Part::default(),
            cost: Part::default(),
            line: Part::default(),
            condition_bar: Part::default(),
            description: Part::default(),
            description_pos: Cell::new(Vec2::default()),
            description_width: Cell::new(265.0),
        }
    }
}

/// `CUIItemInfo`'s methods that are not virtual.
pub trait ItemInfoExt: Window {
    fn init_item_info(&self) -> bool {
        let this = self.as_window();
        let d = data::<ItemInfoData>(this);
        let mut xml = XmlReader::new();
        let cop_item =
            with_ui(|ui| ui.load_xml(&mut xml, "actor_menu_item.xml", "ui")).unwrap_or(false);
        if !cop_item
            && !with_ui(|ui| ui.load_xml(&mut xml, "inventory_item.xml", "ui")).unwrap_or(false)
        {
            return false;
        }
        if cop_item {
            xml_init::init_window(&xml, "main_frame", 0, this, true);
            d.delay_ms
                .set(xml.read_attrib_flt("main_frame", 0, "delay", 810.0));
            *d.frame.borrow_mut() =
                xml_init::create_frame_window(&xml, "background_frame", Some(this));
        } else {
            this.set_wnd_rect(Rect::new(0.0, 0.0, 320.0, 240.0));
            d.delay_ms.set(350.0);
            let bg: Wnd = Static::new("soc_item_bg");
            bg.set_auto_delete(true);
            bg.init_texture("$white");
            bg.set_stretch_texture(true);
            bg.set_texture_color(color_argb(220, 20, 20, 22));
            bg.set_wnd_rect(Rect::new(0.0, 0.0, 320.0, 240.0));
            this.attach_child(&bg);
            *d.frame.borrow_mut() = Some(bg);
        }
        *d.name.borrow_mut() = xml_init::create_static(&xml, "static_name", Some(this), 0);
        *d.weight.borrow_mut() = xml_init::create_static(&xml, "static_weight", Some(this), 0);
        *d.cost.borrow_mut() = xml_init::create_static(&xml, "static_cost", Some(this), 0);
        *d.line.borrow_mut() = xml_init::create_static(&xml, "description_line", Some(this), 0);
        *d.condition_bar.borrow_mut() =
            xml_init::create_progress_bar(&xml, "condition_progress", Some(this));
        if !cop_item {
            if let Some(n) = part(&d.name) {
                n.set_wnd_pos(Vec2::new(12.0, 8.0));
                n.set_width(296.0);
            }
            if let Some(w) = part(&d.weight) {
                w.set_wnd_pos(Vec2::new(12.0, 34.0));
            }
            if let Some(c) = part(&d.cost) {
                c.set_wnd_pos(Vec2::new(190.0, 34.0));
            }
        }
        let node = xml.navigate_to_node("descr_list", 0);
        if node.is_some() {
            d.description_pos.set(Vec2::new(
                if cop_item {
                    xml.read_attrib_flt_of(node, "x", 0.0)
                } else {
                    12.0
                },
                xml.read_attrib_flt_of(node, "y", 0.0),
            ));
            d.description_width.set(if cop_item {
                xml.read_attrib_flt_of(node, "width", 265.0)
            } else {
                296.0
            });
            let description: Wnd = Static::new("description");
            description.set_auto_delete(true);
            this.attach_child(&description);
            description.set_wnd_pos(d.description_pos.get());
            description.set_wnd_size(Vec2::new(d.description_width.get(), 20.0));
            description.set_text_complex_mode(true);
            let (c, f) = xml_init::init_font(&xml, "descr_list:font", 0);
            description
                .set_font(f.or_else(|| with_ui(|ui| ui.fonts.default_font().cloned()).flatten()));
            description.set_text_color(c);
            *d.description.borrow_mut() = Some(description);
        }
        this.show(false);
        true
    }

    fn set_info_item(&self, item: Option<&ItemRef>) {
        let this = self.as_window();
        let d = data::<ItemInfoData>(this);
        let shown = item.and_then(|item| {
            let item = item.borrow();
            item.info
                .clone()
                .map(|info| (info, item.weight(), item.cost(), item.condition))
        });
        let Some((info, item_weight, item_cost, item_cond)) = shown else {
            this.show(false);
            return;
        };
        let mut y = 20.0f32;
        if let Some(name) = part(&d.name) {
            name.set_text(&translate(&info.name));
            name.adjust_height_to_text();
            y = name.get_wnd_pos().y + name.get_height() + 4.0;
        }
        let kg = translate("st_kg");
        if let Some(weight) = part(&d.weight) {
            weight.set_text(&format!("{:.2} {}", f64::from(item_weight), kg));
            weight.set_wnd_pos(Vec2::new(weight.get_wnd_pos().x, y));
        }
        if let Some(cost) = part(&d.cost) {
            cost.set_text(&format!(
                "{:.0} {}",
                f64::from(item_cost.floor()),
                currency()
            ));
            cost.set_wnd_pos(Vec2::new(cost.get_wnd_pos().x, y));
        }
        y += 20.0;
        if let Some(cbar) = part(&d.condition_bar) {
            cbar.set_wnd_pos(Vec2::new(12.0, y));
            cbar.set_progress_pos(clamp_f32(item_cond * 100.0, 0.0, 100.0));
            y += cbar.get_height() + 6.0;
        }
        if let Some(line) = part(&d.line) {
            line.set_wnd_pos(Vec2::new(line.get_wnd_pos().x, y));
            y += line.get_height() + 2.0;
        }
        if let Some(description) = part(&d.description) {
            description.set_wnd_pos(Vec2::new(d.description_pos.get().x, y));
            description.set_text(&if info.description.is_empty() {
                String::new()
            } else {
                translate(&info.description)
            });
            description.adjust_height_to_text();
            y += description.get_height();
        }
        this.set_height(y + 20.0);
        if let Some(frame) = part(&d.frame) {
            frame.set_wnd_size(this.get_wnd_size());
        }
    }
}

impl<T: Window + ?Sized> ItemInfoExt for T {}

pub fn item_info_draw(this: &dyn Window) {
    if let Some(frame) = part(&data::<ItemInfoData>(this).frame) {
        frame.set_wnd_size(this.get_wnd_size());
    }
    window_draw(this);
}

window_type! {
    /// `CUIItemInfo`: what an item is (name, weight, cost, description), shown by
    /// the cursor.
    pub struct ItemInfoWnd { info: ItemInfoData }
    draw => item_info_draw,
}

impl ItemInfoWnd {
    pub fn new() -> Rc<ItemInfoWnd> {
        make(ItemInfoWnd {
            base: WindowBase::new("CUIItemInfo"),
            info: ItemInfoData::default(),
        })
    }
}

// ---- The partners ----

/// Someone else's things for the search window: a body's (a `CInventoryOwner`)
/// or a box's (`CInventoryBox`), `CUIActorMenu`'s `m_pPartnerInvOwner` or
/// `m_pInvBox` in its dead body search mode. The host keeps the items and moves
/// them (`move_item_from_to`), and the window shows what `items` gives.
pub trait SearchPartner {
    /// A person's name, community and portrait (a UI texture id). A box has none,
    /// and shows no character info.
    fn name(&self) -> String;
    fn community(&self) -> String;
    fn icon(&self) -> String;
    fn person(&self) -> bool;
    /// Returns what can be taken, as it is now.
    fn items(&self) -> Vec<ItemRef>;
    /// Gives one of `items` to the actor.
    fn take(&self, item: &ItemRef);
    /// Gives one of the actor's items to them. Returns false if they take nothing
    /// (`deadbody_can_take_status`, a box's `can_take`).
    fn give(&self, item: &ItemRef) -> bool;
}

/// A trader for the trade window (`CUIActorMenu`'s `mmTrade`:
/// `m_pPartnerInvOwner` with its `CTrade` and trade parameters). The host
/// answers for their things, money and prices, and makes the deal.
pub trait TradePartner {
    fn name(&self) -> String;
    fn community(&self) -> String;
    fn icon(&self) -> String;
    /// Returns what they offer, as it is now (`CInventory::AddAvailableItems` for
    /// trade).
    fn items(&self) -> Vec<ItemRef>;
    /// Returns their money, or a negative number for without end
    /// (`InfinitiveMoney`), shown as "---".
    fn money(&self) -> i32;
    /// `CTrade::GetItemPrice`: returns what they pay for one of the actor's items
    /// (`they_buy`), or ask for one of theirs.
    fn price(&self, item: &ItemRef, they_buy: bool) -> i32;
    /// The first checks of `CanMoveToPartner`: the item can be traded, and they buy
    /// its kind in its condition.
    fn buys(&self, item: &ItemRef) -> bool;
    /// Returns what they carry, and what they can (`CalcTotalWeight`,
    /// `MaxCarryWeight`).
    fn weight(&self) -> f32;
    fn max_weight(&self) -> f32;
    /// Makes the deal (`CTrade::TransferItem` for each item, `OnPerformTrade`): the
    /// actor's items go to them, theirs to the actor, and the money with them (what
    /// the actor is paid and pays).
    fn perform(
        &self,
        from_actor: &[ItemRef],
        to_actor: &[ItemRef],
        actor_gets: i32,
        actor_pays: i32,
    );
}

/// One upgrade cell in the technician upgrade tree (`CUIInventoryUpgradeWnd`).
#[derive(Clone, Debug)]
pub struct UpgradeSlotView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub prereq: String,
    pub scheme_x: i32,
    pub scheme_y: i32,
    pub state: UpgradeResult,
}

/// Technician partner for `CUIActorMenu`'s `mmUpgrade` mode (Cardan, Nitro).
pub trait UpgradePartner {
    fn name(&self) -> String;
    fn community(&self) -> String;
    fn icon(&self) -> String;
    fn can_upgrade(&self, item: &ItemRef) -> bool;
    fn can_repair(&self, item: &ItemRef) -> (bool, String);
    fn repair(&self, item: &ItemRef) -> bool;
    fn scheme_of(&self, item: &ItemRef) -> String;
    fn upgrades_of(&self, item: &ItemRef) -> Vec<UpgradeSlotView>;
    fn install_upgrade(&self, item: &ItemRef, upgrade_id: &str) -> bool;
}

fn same_partner<T: ?Sized>(a: &Option<Rc<T>>, b: &Option<Rc<T>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b)),
        (None, None) => true,
        _ => false,
    }
}

// ---- ActorMenu ----

pub const PISTOL_LIST: usize = 0;
pub const AUTOMATIC_LIST: usize = 1;
pub const OUTFIT_LIST: usize = 2;
pub const HELMET_LIST: usize = 3;
pub const DETECTOR_LIST: usize = 4;
pub const BELT_LIST: usize = 5;
pub const BAG_LIST: usize = 6;
pub const TRASH_LIST: usize = 7;
pub const QUICK_LIST: usize = 8;
pub const DEAD_BODY_LIST: usize = 9;
pub const ACTOR_TRADE_LIST: usize = 10;
pub const ACTOR_TRADE_BAG_LIST: usize = 11;
pub const PARTNER_TRADE_LIST: usize = 12;
pub const PARTNER_BAG_LIST: usize = 13;
pub const LIST_COUNT: usize = 14;

#[derive(Default)]
struct TradeBar {
    wnd: Part,
    price: Part,
    weight: Part,
}

#[derive(Default)]
struct Sensor {
    progress: Part,
    icon: Part,
    magnitude: Cell<f32>,
}

/// One of Shadow of Chernobyl's three windows.
#[derive(Default)]
struct SocMode {
    wnd: Part,
    name: Part,
    community: Part,
    icon: Part,
    partner_info: Part,
    partner_name: Part,
    partner_community: Part,
    partner_icon: Part,
    money: Part,
    exit: Part,
    bag: Part,
}

/// Shows a HUD message: the text's id and the message's.
pub type MessageFn = Rc<dyn Fn(&str, &str)>;
/// Plays a sound by its path, without an extension.
pub type SoundFn = Rc<dyn Fn(&str)>;
/// Gives an item dropped out of the inventory to the world.
pub type DropFn = Rc<dyn Fn(&Item)>;

/// `CUIActorMenu`'s data.
pub struct ActorMenuData {
    /// A deal that can't be made: the text's id and the HUD message's
    /// ("not_enough_money_actor", "not_enough_money_mine").
    pub show_message: RefCell<Option<MessageFn>>,
    /// A sound for the host to play, such as "interface\inv_slot" (a sound path
    /// without an extension).
    pub play_sound: RefCell<Option<SoundFn>>,
    /// An item dropped out of the inventory (as it was: its rounds, condition), for
    /// the world.
    pub on_drop: RefCell<Option<DropFn>>,
    /// An item about to be consumed from the inventory (`CActor::UseInventoryItem`).
    pub on_use_item: RefCell<Option<DropFn>>,
    /// The inventory key (a DIK code), which closes it too.
    pub inventory_key: Cell<i32>,
    actor: RefCell<Option<ActorRef>>,
    lists: [Part; LIST_COUNT],
    /// Pistol, rifle, outfit and helmet.
    slot_conditions: [Part; 4],
    quick_texts: [Part; 4],
    name: Part,
    community: Part,
    icon: Part,
    money: Part,
    weight: Part,
    weight_max: Part,
    exit_button: Part,
    exit_default_pos: Cell<Vec2>,
    single_trade_button: Cell<bool>,
    // The search window's own parts.
    search: RefCell<Option<Rc<dyn SearchPartner>>>,
    left_background: Part,
    partner_info: Part,
    partner_name: Part,
    partner_community: Part,
    partner_icon: Part,
    partner_dead_color: Cell<Color>,
    partner_weight_caption: Part,
    partner_weight: Part,
    take_all_button: Part,
    // The trade window's.
    trade: RefCell<Option<Rc<dyn TradePartner>>>,
    /// What lies in the two trade lists.
    actor_offer: RefCell<Vec<ItemRef>>,
    partner_offer: RefCell<Vec<ItemRef>>,
    partner_money: Part,
    actor_bar: TradeBar,
    partner_bar: TradeBar,
    buy_button: Part,
    sell_button: Part,
    // The technician upgrade/repair window (`mmUpgrade`).
    upgrade: RefCell<Option<Rc<dyn UpgradePartner>>>,
    upgraded_item: RefCell<Option<ItemRef>>,
    upgrade_wnd: Part,
    upgrade_scheme: Part,
    upgrade_item_icon: Part,
    repair_button: Part,
    upgrade_info: Part,
    upgrade_xml: RefCell<Option<Rc<XmlReader>>>,
    upgrade_buttons: RefCell<Vec<(String, Wnd, UpgradeSlotView)>>,
    // `ui_actor_state_wnd`.
    health_state: Part,
    stamina_state: Part,
    armor_state: Part,
    bleeding_icons: [Part; 3],
    radiation_icons: [Part; 3],
    /// Radia, acid, shock, fire, psi, wound, fire_wound and power.
    sensors: [Sensor; 8],
    properties: Part,
    item_info: Part,
    focused: RefCell<Option<ItemRef>>,
    properties_item: RefCell<Option<ItemRef>>,
    focus_time: Cell<u32>,
    /// Open, close, to slot, to belt, to ruck, properties, drop, attach, detach and
    /// use.
    sounds: RefCell<[String; 10]>,
    dirty: Cell<bool>,
    // Shadow of Chernobyl has no actor_menu.xml. Its inventory (inventory_new.xml),
    // body search (carbody_new.xml) and trade (trade.xml) are three windows of
    // their own (`CUIInventoryWnd`, `CUICarBodyWnd`, `CUITradeWnd`). Here they are
    // three layouts of this one window, shown by mode.
    soc_layout: Cell<bool>,
    /// Inventory, search and trade.
    soc_modes: [SocMode; 3],
}

impl Default for ActorMenuData {
    fn default() -> ActorMenuData {
        let sensors: [Sensor; 8] = Default::default();
        for s in &sensors {
            s.magnitude.set(100.0);
        }
        ActorMenuData {
            show_message: RefCell::new(None),
            play_sound: RefCell::new(None),
            on_drop: RefCell::new(None),
            on_use_item: RefCell::new(None),
            inventory_key: Cell::new(0),
            actor: RefCell::new(None),
            lists: Default::default(),
            slot_conditions: Default::default(),
            quick_texts: Default::default(),
            name: Part::default(),
            community: Part::default(),
            icon: Part::default(),
            money: Part::default(),
            weight: Part::default(),
            weight_max: Part::default(),
            exit_button: Part::default(),
            exit_default_pos: Cell::new(Vec2::default()),
            single_trade_button: Cell::new(false),
            search: RefCell::new(None),
            left_background: Part::default(),
            partner_info: Part::default(),
            partner_name: Part::default(),
            partner_community: Part::default(),
            partner_icon: Part::default(),
            partner_dead_color: Cell::new(0xFFFF_FFFF),
            partner_weight_caption: Part::default(),
            partner_weight: Part::default(),
            take_all_button: Part::default(),
            trade: RefCell::new(None),
            actor_offer: RefCell::new(Vec::new()),
            partner_offer: RefCell::new(Vec::new()),
            partner_money: Part::default(),
            actor_bar: TradeBar::default(),
            partner_bar: TradeBar::default(),
            buy_button: Part::default(),
            sell_button: Part::default(),
            upgrade: RefCell::new(None),
            upgraded_item: RefCell::new(None),
            upgrade_wnd: Part::default(),
            upgrade_scheme: Part::default(),
            upgrade_item_icon: Part::default(),
            repair_button: Part::default(),
            upgrade_info: Part::default(),
            upgrade_xml: RefCell::new(None),
            upgrade_buttons: RefCell::new(Vec::new()),
            health_state: Part::default(),
            stamina_state: Part::default(),
            armor_state: Part::default(),
            bleeding_icons: Default::default(),
            radiation_icons: Default::default(),
            sensors,
            properties: Part::default(),
            item_info: Part::default(),
            focused: RefCell::new(None),
            properties_item: RefCell::new(None),
            focus_time: Cell::new(0),
            sounds: RefCell::new(Default::default()),
            dirty: Cell::new(false),
            soc_layout: Cell::new(false),
            soc_modes: Default::default(),
        }
    }
}

const SOUNDS: [&str; 10] = [
    "snd_open",
    "snd_close",
    "snd_item_to_slot",
    "snd_item_to_belt",
    "snd_item_to_ruck",
    "snd_properties",
    "snd_drop_item",
    "snd_attach_addon",
    "snd_detach_addon",
    "snd_item_use",
];

fn menu(this: &dyn Window) -> &ActorMenuData {
    data::<ActorMenuData>(this)
}

fn list(d: &ActorMenuData, id: usize) -> Option<Wnd> {
    part(&d.lists[id])
}

fn offered(offer: &RefCell<Vec<ItemRef>>, item: &ItemRef) -> bool {
    offer.borrow().iter().any(|i| same(i, item))
}

fn withdraw(offer: &RefCell<Vec<ItemRef>>, item: &ItemRef) {
    offer.borrow_mut().retain(|i| !same(i, item));
}

/// Returns whether the actor's own item of that id is this one
/// (`inventory.Find(item->id) == item`).
fn actor_has(actor: &ActorRef, item: &ItemRef) -> bool {
    let id = item.borrow().id;
    actor
        .borrow()
        .inventory
        .find(id)
        .is_some_and(|found| same(&found, item))
}

fn play_action_sound(this: &dyn Window, which: &str) {
    const NAMES: [&str; 10] = [
        "open",
        "close",
        "slot",
        "belt",
        "ruck",
        "properties",
        "drop",
        "attach",
        "detach",
        "use",
    ];
    let d = menu(this);
    for (i, name) in NAMES.iter().enumerate() {
        let sound = d.sounds.borrow()[i].clone();
        if which == *name && !sound.is_empty() {
            let play = d.play_sound.borrow().clone();
            match play {
                Some(play) => play(&sound),
                None => {
                    with_ui(|ui| {
                        if let Some(play_sound) = &ui.play_sound {
                            play_sound(&sound);
                        }
                    });
                }
            }
        }
    }
}

/// The actor lets go of the item in hand when it is the one moved.
fn free_hands(actor: &ActorRef, item: &ItemRef) {
    let (slot, place) = {
        let item = item.borrow();
        (item.slot, item.place)
    };
    let mut actor = actor.borrow_mut();
    if actor.active_slot == slot && place == Place::Slot {
        actor.active_slot = NO_SLOT;
    }
}

fn init_sounds(d: &ActorMenuData, xml: &XmlReader) {
    for (i, name) in SOUNDS.iter().enumerate() {
        d.sounds.borrow_mut()[i] = xml.read(&format!("action_sounds:{name}"), 0, "");
    }
}

fn init_common(this: &dyn Window, xml: &XmlReader) {
    let d = menu(this);
    let properties: Wnd = PropertiesBox::new();
    properties.set_auto_delete(true);
    properties.init_properties_box(xml);
    this.attach_child(&properties);
    properties.set_message_target(Some(this));
    properties.show(false);
    *d.properties.borrow_mut() = Some(properties);

    let item_info: Wnd = ItemInfoWnd::new();
    item_info.set_auto_delete(true);
    // Drawn last, over everything.
    item_info.set_custom_draw(true);
    this.attach_child(&item_info);
    item_info.init_item_info();
    *d.item_info.borrow_mut() = Some(item_info);
    apply_mode(this);
}

/// Shadow of Chernobyl's three windows, from that game's own files: the
/// inventory, the search and the trade. False without inventory_new.xml.
fn init_soc(this: &dyn Window) -> bool {
    let d = menu(this);
    let Some(inventory) = xml_init::load_ui_xml("inventory_new.xml") else {
        return false;
    };
    d.soc_layout.set(true);
    this.set_wnd_rect(Rect::new(0.0, 0.0, 1024.0, 768.0));
    let character_xml = xml_init::load_ui_xml("trade_character.xml");
    init_soc_inventory(this, &inventory);
    if let Some(carbody) = xml_init::load_ui_xml("carbody_new.xml") {
        init_soc_search(this, &carbody, character_xml.as_ref());
    }
    if let Some(trade) = xml_init::load_ui_xml("trade.xml") {
        init_soc_trade(this, &trade, character_xml.as_ref());
    }
    init_sounds(d, &inventory);
    init_common(this, &inventory);
    true
}

/// One of Shadow of Chernobyl's windows, as big as the screen.
fn soc_mode_window(this: &dyn Window, mode: usize) -> Wnd {
    let w: Wnd = PlainWindow::new("");
    w.set_auto_delete(true);
    w.set_wnd_rect(Rect::new(0.0, 0.0, 1024.0, 768.0));
    this.attach_child(&w);
    *menu(this).soc_modes[mode].wnd.borrow_mut() = Some(w.clone());
    w
}

/// Keeps one of the menu's lists, with its messages going to the menu.
fn set_up_list(this: &dyn Window, id: usize, l: Option<Wnd>) -> Option<Wnd> {
    if let Some(l) = &l {
        l.set_message_target(Some(this));
    }
    *menu(this).lists[id].borrow_mut() = l.clone();
    l
}

/// Keeps a window's own bag, with its messages going to the menu.
fn set_up_bag(this: &dyn Window, m: &SocMode, bag: Option<Wnd>) {
    if let Some(bag) = &bag {
        bag.set_message_target(Some(this));
    }
    *m.bag.borrow_mut() = bag;
}

/// Where something goes: in the window the file has for it, or else in the
/// whole window.
fn parent_or(parent: Option<&Wnd>, w: &Wnd) -> Wnd {
    parent.unwrap_or(w).clone()
}

/// `CUICharacterInfo` from trade_character.xml inside a `static_icon`.
fn soc_character(
    xml: &XmlReader,
    parent: Option<&Wnd>,
    name: &Part,
    community: &Part,
    icon: &Part,
) {
    let Some(parent) = parent else { return };
    let parent = Some(&**parent);
    *icon.borrow_mut() = xml_init::create_static(xml, "icon_static", parent, 0);
    if let Some(icon) = part(icon) {
        icon.set_stretch_texture(true);
    }
    *name.borrow_mut() = xml_init::create_static(xml, "name_static", parent, 0);
    xml_init::create_static(xml, "community_caption", parent, 0);
    *community.borrow_mut() = xml_init::create_static(xml, "community_static", parent, 0);
}

/// What the search and the trade have in common: the backgrounds, the two
/// characters (ours left, theirs right), and the places of the two bags, which
/// it returns.
fn init_soc_sides(
    xml: &XmlReader,
    wp: Option<&dyn Window>,
    m: &SocMode,
    character_xml: Option<&XmlReader>,
) -> (Option<Wnd>, Option<Wnd>) {
    xml_init::create_static(xml, "top_background", wp, 0);
    xml_init::create_static(xml, "bottom_background", wp, 0);
    let ours = xml_init::create_static(xml, "static_icon", wp, 0);
    let theirs = xml_init::create_static(xml, "static_icon", wp, 1);
    if let Some(character_xml) = character_xml {
        soc_character(character_xml, ours.as_ref(), &m.name, &m.community, &m.icon);
        soc_character(
            character_xml,
            theirs.as_ref(),
            &m.partner_name,
            &m.partner_community,
            &m.partner_icon,
        );
    }
    *m.partner_info.borrow_mut() = theirs;
    let our_bag = xml_init::create_static(xml, "our_bag_static", wp, 0);
    let others_bag = xml_init::create_static(xml, "others_bag_static", wp, 0);
    (our_bag, others_bag)
}

/// Shadow of Chernobyl's inventory (`CUIInventoryWnd::Init`).
fn init_soc_inventory(this: &dyn Window, inventory: &XmlReader) {
    let d = menu(this);
    let m = &d.soc_modes[0];
    let w = soc_mode_window(this, 0);
    let wp = Some(&*w);
    xml_init::create_static(inventory, "belt_slots", wp, 0);
    xml_init::create_static(inventory, "back", wp, 0);
    xml_init::create_static(inventory, "bottom_static", wp, 0);
    let bag_wnd = xml_init::create_static(inventory, "bag_static", wp, 0);
    *m.money.borrow_mut() = xml_init::create_static(inventory, "money_static", wp, 0);
    xml_init::create_static(inventory, "descr_static", wp, 0);
    if let Some(progress) = xml_init::create_static(inventory, "progress_background", wp, 0) {
        let progress = Some(&*progress);
        *d.health_state.borrow_mut() =
            xml_init::create_progress_bar(inventory, "progress_bar_health", progress);
        *d.sensors[4].progress.borrow_mut() =
            xml_init::create_progress_bar(inventory, "progress_bar_psy", progress);
        *d.sensors[0].progress.borrow_mut() =
            xml_init::create_progress_bar(inventory, "progress_bar_radiation", progress);
    }
    let bag_parent = parent_or(bag_wnd.as_ref(), &w);
    let bag = xml_init::create_drag_drop_list(inventory, "dragdrop_bag", Some(&*bag_parent), 0);
    set_up_bag(this, m, bag);
    let list = |name: &str| xml_init::create_drag_drop_list(inventory, name, wp, 0);
    if let Some(belt) = set_up_list(this, BELT_LIST, list("dragdrop_belt")) {
        belt.ddl().max_capacity.set(belt.cells_capacity());
    }
    set_up_list(this, OUTFIT_LIST, list("dragdrop_outfit"));
    set_up_list(this, PISTOL_LIST, list("dragdrop_pistol"));
    set_up_list(this, AUTOMATIC_LIST, list("dragdrop_automatic"));
    *m.exit.borrow_mut() = xml_init::create_3t_button(inventory, "exit_button", wp, 0);
}

/// Shadow of Chernobyl's search of a body or a box (`CUICarBodyWnd::Init`): our
/// things left, and theirs right.
fn init_soc_search(this: &dyn Window, carbody: &XmlReader, character_xml: Option<&XmlReader>) {
    let d = menu(this);
    let m = &d.soc_modes[1];
    let w = soc_mode_window(this, 1);
    let wp = Some(&*w);
    let (our_bag, others_bag) = init_soc_sides(carbody, wp, m, character_xml);
    xml_init::create_frame_window(carbody, "frame_window", wp);
    let ours = parent_or(our_bag.as_ref(), &w);
    let bag = xml_init::create_drag_drop_list(carbody, "dragdrop_list_our", Some(&*ours), 0);
    set_up_bag(this, m, bag);
    let theirs = parent_or(others_bag.as_ref(), &w);
    set_up_list(
        this,
        DEAD_BODY_LIST,
        xml_init::create_drag_drop_list(carbody, "dragdrop_list_other", Some(&*theirs), 0),
    );
    *d.take_all_button.borrow_mut() = xml_init::create_3t_button(carbody, "take_all_btn", wp, 0);
}

/// Shadow of Chernobyl's trade (`CUITradeWnd::Init`): the two bags at the
/// sides, the two offers in the middle, one button that makes the whole deal,
/// and one that goes back to the talk.
fn init_soc_trade(this: &dyn Window, trade: &XmlReader, character_xml: Option<&XmlReader>) {
    let d = menu(this);
    let m = &d.soc_modes[2];
    let w = soc_mode_window(this, 2);
    let wp = Some(&*w);
    let (our_bag, others_bag) = init_soc_sides(trade, wp, m, character_xml);
    let our_trade = xml_init::create_static(trade, "static", wp, 0);
    let others_trade = xml_init::create_static(trade, "static", wp, 1);
    let ours = parent_or(our_bag.as_ref(), &w);
    *m.money.borrow_mut() = xml_init::create_static(trade, "our_money_static", Some(&*ours), 0);
    let theirs = parent_or(others_bag.as_ref(), &w);
    *d.partner_money.borrow_mut() =
        xml_init::create_static(trade, "other_money_static", Some(&*theirs), 0);
    for (id, parent, index) in [
        (ACTOR_TRADE_BAG_LIST, &our_bag, 0),
        (PARTNER_BAG_LIST, &others_bag, 1),
        (ACTOR_TRADE_LIST, &our_trade, 2),
        (PARTNER_TRADE_LIST, &others_trade, 3),
    ] {
        let parent = parent_or(parent.as_ref(), &w);
        let l = xml_init::create_drag_drop_list(trade, "dragdrop_list", Some(&*parent), index);
        set_up_list(this, id, l);
    }
    soc_price(trade, our_trade.as_ref(), &d.actor_bar);
    soc_price(trade, others_trade.as_ref(), &d.partner_bar);
    *d.buy_button.borrow_mut() = xml_init::create_3t_button(trade, "button", wp, 0);
    *m.exit.borrow_mut() = xml_init::create_3t_button(trade, "button", wp, 1);
}

/// The price over one of the trade's offers (`price_mt_static`: "your items,
/// price: N").
fn soc_price(trade: &XmlReader, parent: Option<&Wnd>, bar: &TradeBar) {
    let Some(parent) = parent else { return };
    if trade.navigate_to_node("price_mt_static", 0).is_none() {
        return;
    }
    *bar.wnd.borrow_mut() = Some(parent.clone());
    let st: Wnd = Static::new("price");
    st.set_auto_delete(true);
    let attr = |name: &str, def: f32| trade.read_attrib_flt("price_mt_static", 0, name, def);
    st.set_wnd_rect(Rect::new(
        attr("x", 0.0),
        attr("y", 0.0),
        attr("x", 0.0) + attr("width", 300.0),
        attr("y", 0.0) + attr("height", 40.0),
    ));
    if let Some(font) = with_ui(|ui| ui.fonts.get("graffiti22").cloned()).flatten() {
        st.set_font(Some(font));
    }
    st.set_text_color(color_argb(255, 240, 215, 185));
    parent.attach_child(&st);
    *bar.price.borrow_mut() = Some(st);
}

/// `InitInventoryMode`, `InitDeadBodySearchMode`, `InitTradeMode` and their
/// `DeInit`: what each mode shows.
fn apply_mode(this: &dyn Window) {
    let d = menu(this);
    let search = d.search.borrow().clone();
    let (searching, trading, upgrading) = (
        search.is_some(),
        d.trade.borrow().is_some(),
        d.upgrade.borrow().is_some(),
    );
    let show = |p: &Part, on: bool| {
        if let Some(w) = part(p) {
            w.show(on);
        }
    };
    if d.soc_layout.get() {
        // One of the three windows. The parts each has of its own stand in for the
        // shared ones.
        let mode = if trading { 2 } else { usize::from(searching) };
        for (i, m) in d.soc_modes.iter().enumerate() {
            show(&m.wnd, i == mode);
        }
        let m = &d.soc_modes[mode];
        let (old, new) = (list(d, BAG_LIST), part(&m.bag));
        if let Some(old) = old
            && !new.as_ref().is_some_and(|new| new.is(&*old))
        {
            old.clear_all(true);
        }
        *d.lists[BAG_LIST].borrow_mut() = new;
        for (to, from) in [
            (&d.name, &m.name),
            (&d.community, &m.community),
            (&d.icon, &m.icon),
            (&d.partner_info, &m.partner_info),
            (&d.partner_name, &m.partner_name),
            (&d.partner_community, &m.partner_community),
            (&d.partner_icon, &m.partner_icon),
            (&d.money, &m.money),
            (&d.exit_button, &m.exit),
        ] {
            *to.borrow_mut() = part(from);
        }
    }
    show(&d.lists[DEAD_BODY_LIST], searching);
    show(&d.lists[TRASH_LIST], !searching && !trading && !upgrading);
    show(&d.lists[BAG_LIST], !trading);
    for id in [
        ACTOR_TRADE_LIST,
        ACTOR_TRADE_BAG_LIST,
        PARTNER_TRADE_LIST,
        PARTNER_BAG_LIST,
    ] {
        show(&d.lists[id], trading);
    }
    show(&d.left_background, searching || trading || upgrading);
    show(&d.partner_weight_caption, searching || trading);
    show(&d.partner_weight, searching || trading);
    show(&d.take_all_button, searching);
    show(
        &d.partner_info,
        search.as_ref().is_some_and(|s| s.person()) || trading || upgrading,
    );
    show(&d.partner_money, trading);
    show(&d.actor_bar.wnd, trading);
    show(&d.partner_bar.wnd, trading);
    show(&d.buy_button, trading);
    show(&d.sell_button, trading);
    show(&d.upgrade_wnd, upgrading);
    if !d.soc_layout.get()
        && d.single_trade_button.get()
        && let Some(exit) = part(&d.exit_button)
    {
        let mut pos = d.exit_default_pos.get();
        if trading && let Some(tb) = part(&d.buy_button) {
            pos.x = tb.get_wnd_pos().x + tb.get_width() + 2.0;
        } else if searching && let Some(ta) = part(&d.take_all_button) {
            pos.x = ta.get_wnd_pos().x + ta.get_width() + 2.0;
        }
        exit.set_wnd_pos(pos);
    }
}

/// `CUIActorMenu::CanMoveToPartner`: they buy it, and can carry it with what's
/// already offered.
fn can_move_to_partner(d: &ActorMenuData, item: Option<&ItemRef>) -> bool {
    let (Some(trade), Some(item)) = (d.trade.borrow().clone(), item) else {
        return false;
    };
    if !item
        .borrow()
        .info
        .as_ref()
        .is_some_and(|info| !info.quest_item)
        || !trade.buys(item)
    {
        return false;
    }
    let (mut offered_weight, mut asked) = (0.0f32, 0.0f32);
    for i in d.actor_offer.borrow().iter() {
        offered_weight += i.borrow().weight();
    }
    for i in d.partner_offer.borrow().iter() {
        asked += i.borrow().weight();
    }
    trade.weight() - asked + offered_weight + item.borrow().weight() <= trade.max_weight()
}

/// `CUIActorMenu::ToActorTrade`: one of the actor's things onto the table (out
/// of its slot first).
fn to_actor_trade(this: &dyn Window, item: &ItemRef) -> bool {
    let d = menu(this);
    let Some(actor) = d.actor.borrow().clone() else {
        return false;
    };
    if d.trade.borrow().is_none()
        || !actor_has(&actor, item)
        || offered(&d.actor_offer, item)
        || !can_move_to_partner(d, Some(item))
    {
        return false;
    }
    if item.borrow().place != Place::Ruck {
        free_hands(&actor, item);
        actor.borrow_mut().inventory.to_ruck(Some(item));
    }
    d.actor_offer.borrow_mut().push(item.clone());
    play_action_sound(this, "ruck");
    d.dirty.set(true);
    true
}

/// `CUIActorMenu::ToPartnerTrade`: one of theirs onto the table.
fn to_partner_trade(this: &dyn Window, item: &ItemRef) -> bool {
    let d = menu(this);
    let Some(trade) = d.trade.borrow().clone() else {
        return false;
    };
    if offered(&d.partner_offer, item) || !trade.items().iter().any(|i| same(i, item)) {
        return false;
    }
    d.partner_offer.borrow_mut().push(item.clone());
    play_action_sound(this, "ruck");
    d.dirty.set(true);
    true
}

/// `CUIActorMenu::UpdatePrices`, `UpdatePartnerBag` and
/// `CUITradeBar::UpdateData`.
fn update_prices(d: &ActorMenuData) {
    let Some(trade) = d.trade.borrow().clone() else {
        return;
    };
    let kg = translate("st_kg");
    let (actor_offer, partner_offer) = (
        d.actor_offer.borrow().clone(),
        d.partner_offer.borrow().clone(),
    );
    let (mut actor_price, mut partner_price) = (0i32, 0i32);
    let (mut actor_weight, mut partner_weight) = (0.0f32, 0.0f32);
    for i in &actor_offer {
        actor_price = actor_price.wrapping_add(trade.price(i, true));
        actor_weight += i.borrow().weight();
    }
    for i in &partner_offer {
        partner_price = partner_price.wrapping_add(trade.price(i, false));
        partner_weight += i.borrow().weight();
    }
    let set = |bar: &TradeBar, price: i32, weight_kg: f32| {
        if let Some(w) = part(&bar.price) {
            w.set_text(&format!("{} {}", price, currency()));
        }
        if let Some(w) = part(&bar.weight) {
            w.set_text(&format!("({:.1} {})", f64::from(weight_kg), kg));
        }
    };
    set(&d.actor_bar, actor_price, actor_weight);
    set(&d.partner_bar, partner_price, partner_weight);
    if let Some(partner_money) = part(&d.partner_money) {
        let theirs = trade.money();
        partner_money.set_text(&format!(
            "{} {}",
            if theirs < 0 {
                "---".to_string()
            } else {
                theirs.to_string()
            },
            currency()
        ));
    }
}

/// `OnBtnPerformTradeBuy` and `OnBtnPerformTradeSell` (`OnBtnPerformTrade` with
/// both): the money is there, or the deal isn't made.
fn perform_trade(this: &dyn Window, buy: bool, sell: bool) {
    let d = menu(this);
    let (Some(trade), Some(actor)) = (d.trade.borrow().clone(), d.actor.borrow().clone()) else {
        return;
    };
    let from_actor: Vec<ItemRef> = if sell {
        d.actor_offer.borrow().clone()
    } else {
        Vec::new()
    };
    let to_actor: Vec<ItemRef> = if buy {
        d.partner_offer.borrow().clone()
    } else {
        Vec::new()
    };
    if from_actor.is_empty() && to_actor.is_empty() {
        return;
    }
    let (mut actor_price, mut partner_price) = (0i32, 0i32);
    for i in &from_actor {
        actor_price = actor_price.wrapping_add(trade.price(i, true));
    }
    for i in &to_actor {
        partner_price = partner_price.wrapping_add(trade.price(i, false));
    }
    let delta = actor_price.wrapping_sub(partner_price);
    let theirs = trade.money();
    let actor_can = actor.borrow().money.wrapping_add(delta) >= 0;
    let partner_can = theirs < 0 || theirs.wrapping_sub(delta) >= 0 || !sell;
    if actor_can && partner_can {
        trade.perform(&from_actor, &to_actor, actor_price, partner_price);
        forget(d);
        if sell {
            d.actor_offer.borrow_mut().clear();
        }
        if buy {
            d.partner_offer.borrow_mut().clear();
        }
        play_action_sound(this, "ruck");
    } else {
        let show_message = d.show_message.borrow().clone();
        if let Some(show_message) = show_message {
            if !actor_can {
                show_message("not_enough_money_actor", "not_enough_money_mine");
            } else {
                show_message("not_enough_money_partner", "not_enough_money_other");
            }
        }
    }
    d.dirty.set(true);
}

/// A cell outlives its item until the lists are made again: one given away,
/// used up or dropped by an earlier event of the same frame is not to be
/// touched by a later one.
fn known(d: &ActorMenuData, actor: &ActorRef, item: &ItemRef) -> bool {
    let mine = actor.borrow().inventory.all().iter().any(|i| same(i, item));
    mine || partner_has(d, item)
}

/// After an item may have gone (used up, dropped, given, taken, traded),
/// nothing here points at it any more. The cells do until the lists are made
/// again, and their events ask `known`.
fn forget(d: &ActorMenuData) {
    let Some(actor) = d.actor.borrow().clone() else {
        return;
    };
    let mine = actor.borrow().inventory.all();
    d.actor_offer
        .borrow_mut()
        .retain(|i| mine.iter().any(|m| same(m, i)));
    let theirs: Vec<ItemRef> = d
        .partner_offer
        .borrow()
        .iter()
        .filter(|i| partner_has(d, i))
        .cloned()
        .collect();
    *d.partner_offer.borrow_mut() = theirs;
    let focused = d.focused.borrow().clone();
    if focused.is_some_and(|f| !known(d, &actor, &f)) {
        *d.focused.borrow_mut() = None;
    }
    let properties_item = d.properties_item.borrow().clone();
    if properties_item.is_some_and(|p| !known(d, &actor, &p)) {
        *d.properties_item.borrow_mut() = None;
    }
}

fn partner_has(d: &ActorMenuData, item: &ItemRef) -> bool {
    let (search, trade) = (d.search.borrow().clone(), d.trade.borrow().clone());
    search.is_some_and(|s| s.items().iter().any(|i| same(i, item)))
        || trade.is_some_and(|t| t.items().iter().any(|i| same(i, item)))
}

/// `ToBag` for an item that isn't the actor's: `move_item_from_to(partner,
/// actor)`.
fn take_from_partner(this: &dyn Window, item: &ItemRef) -> bool {
    let d = menu(this);
    let Some(search) = d.search.borrow().clone() else {
        return false;
    };
    if !partner_has(d, item) {
        return false;
    }
    search.take(item);
    forget(d);
    play_action_sound(this, "ruck");
    d.dirty.set(true);
    true
}

/// `CUIActorMenu::ToDeadBodyBag`: not a quest item, and only if they take
/// things.
fn to_dead_body_bag(this: &dyn Window, item: &ItemRef) -> bool {
    let d = menu(this);
    let (Some(search), Some(actor)) = (d.search.borrow().clone(), d.actor.borrow().clone()) else {
        return false;
    };
    if !item
        .borrow()
        .info
        .as_ref()
        .is_some_and(|info| !info.quest_item)
        || !actor_has(&actor, item)
    {
        return false;
    }
    free_hands(&actor, item);
    if !search.give(item) {
        return false;
    }
    forget(d);
    play_action_sound(this, "ruck");
    d.dirty.set(true);
    true
}

/// `CUIActorMenu::TakeAllFromPartner`: every cell of their list, with the items
/// stacked on it.
fn take_all_from_partner(this: &dyn Window) {
    let d = menu(this);
    let Some(search) = d.search.borrow().clone() else {
        return;
    };
    let items = search.items();
    for item in &items {
        search.take(item);
    }
    forget(d);
    if !items.is_empty() {
        play_action_sound(this, "ruck");
    }
    d.dirty.set(true);
}

fn clear(this: &dyn Window) {
    let d = menu(this);
    *d.focused.borrow_mut() = None;
    if let Some(item_info) = part(&d.item_info) {
        item_info.show(false);
    }
    for l in &d.lists {
        if let Some(l) = part(l) {
            l.clear_all(true);
        }
    }
}

fn add_to_list(d: &ActorMenuData, id: usize, item: Option<&ItemRef>) {
    let (Some(l), Some(item)) = (list(d, id), item) else {
        return;
    };
    if item.borrow().info.is_none() {
        return;
    }
    let cell: Wnd = InventoryCellItem::new(Some(item));
    l.set_cell_item(&cell);
}

/// Sorts the bigger items first (`GreaterRoomInRuck`). Every item has its info.
fn sort_by_room(items: &mut [ItemRef]) {
    fn info(item: &Item) -> &ItemInfo {
        item.info.as_deref().expect("a listed item has its info")
    }
    items.sort_by(|a, b| {
        let (a, b) = (a.borrow(), b.borrow());
        let (ia, ib) = (info(&a), info(&b));
        ib.grid_width
            .cmp(&ia.grid_width)
            .then(ib.grid_height.cmp(&ia.grid_height))
            .then_with(|| a.section.as_bytes().cmp(b.section.as_bytes()))
    });
}

fn list_of(d: &ActorMenuData, l: Option<&Wnd>) -> usize {
    let Some(l) = l else { return LIST_COUNT };
    (0..LIST_COUNT)
        .find(|&i| list(d, i).is_some_and(|mine| mine.is(&**l)))
        .unwrap_or(LIST_COUNT)
}

fn to_slot(this: &dyn Window, item: &ItemRef, slot: i32) -> bool {
    let d = menu(this);
    let Some(actor) = d.actor.borrow().clone() else {
        return false;
    };
    if !actor.borrow_mut().inventory.to_slot(Some(item), slot) {
        return false;
    }
    play_action_sound(this, "slot");
    d.dirty.set(true);
    true
}

fn to_ruck(this: &dyn Window, item: &ItemRef) -> bool {
    let d = menu(this);
    let Some(actor) = d.actor.borrow().clone() else {
        return false;
    };
    if item.borrow().place == Place::Ruck {
        return false;
    }
    free_hands(&actor, item);
    actor.borrow_mut().inventory.to_ruck(Some(item));
    play_action_sound(this, "ruck");
    d.dirty.set(true);
    true
}

fn to_belt(this: &dyn Window, item: &ItemRef) -> bool {
    let d = menu(this);
    let Some(actor) = d.actor.borrow().clone() else {
        return false;
    };
    if !actor.borrow_mut().inventory.to_belt(Some(item)) {
        return false;
    }
    play_action_sound(this, "belt");
    d.dirty.set(true);
    true
}

fn use_item(this: &dyn Window, item: &ItemRef) -> bool {
    let d = menu(this);
    let Some(actor) = d.actor.borrow().clone() else {
        return false;
    };
    let copy = item.borrow().clone();
    if copy
        .info
        .as_ref()
        .is_none_or(|i| i.kind != ItemKind::Eatable)
        || copy.portions <= 0
    {
        return false;
    }
    if let Some(on_use_item) = d.on_use_item.borrow().clone() {
        on_use_item(&copy);
    }
    if !actor.borrow_mut().use_item(Some(item)) {
        return false;
    }
    forget(d);
    play_action_sound(this, "use");
    d.dirty.set(true);
    true
}

fn drop_item(this: &dyn Window, item: &ItemRef, all: bool) {
    let d = menu(this);
    let Some(actor) = d.actor.borrow().clone() else {
        return;
    };
    let (section, place) = {
        let item = item.borrow();
        (item.section.clone(), item.place)
    };
    let mut drop = vec![item.clone()];
    if all {
        for i in actor.borrow().inventory.all() {
            if !same(&i, item) && i.borrow().section == section && i.borrow().place == place {
                drop.push(i);
            }
        }
    }
    for i in &drop {
        free_hands(&actor, i);
        let copy = i.borrow().clone();
        let dropped = actor.borrow_mut().drop_item(Some(i));
        let on_drop = d.on_drop.borrow().clone();
        if let (true, Some(on_drop)) = (dropped, on_drop) {
            on_drop(&copy);
        }
    }
    forget(d);
    play_action_sound(this, "drop");
    d.dirty.set(true);
}

fn quick_slot_at(d: &ActorMenuData, abs_pos: Vec2) -> i32 {
    let Some(quick) = list(d, QUICK_LIST) else {
        return -1;
    };
    let r = quick.get_absolute_rect();
    let step = quick.cell_size().x.wrapping_add(quick.cells_spacing().x) as f32;
    let index = f32_to_i32(((abs_pos.x - r.x1) / max_f32(1.0, step)).floor());
    if (0..4).contains(&index) { index } else { -1 }
}

fn clear_quick_slots(actor: &ActorRef, section: &str) {
    for s in &mut actor.borrow_mut().quick_slots {
        if s == section {
            s.clear();
        }
    }
}

/// The trade's four lists: onto the table and back, with the actor's worn
/// things as in the inventory. True when that's the whole drop.
fn on_trade_drop(this: &dyn Window, item: &ItemRef, from: usize, to: usize) -> bool {
    let d = menu(this);
    if from == PARTNER_BAG_LIST || from == PARTNER_TRADE_LIST {
        if to == PARTNER_TRADE_LIST && from == PARTNER_BAG_LIST {
            to_partner_trade(this, item);
        } else if to == PARTNER_BAG_LIST && from == PARTNER_TRADE_LIST {
            withdraw(&d.partner_offer, item);
            d.dirty.set(true);
        }
        return true;
    }
    if to == PARTNER_BAG_LIST || to == PARTNER_TRADE_LIST || from == QUICK_LIST {
        return true;
    }
    if to == ACTOR_TRADE_LIST {
        to_actor_trade(this, item);
        return true;
    }
    if from == ACTOR_TRADE_LIST {
        // Off the table: back in the bag, or on to where it was dropped.
        withdraw(&d.actor_offer, item);
        d.dirty.set(true);
        return to == ACTOR_TRADE_BAG_LIST;
    }
    if to == ACTOR_TRADE_BAG_LIST {
        if from != ACTOR_TRADE_BAG_LIST {
            to_ruck(this, item);
        }
        return true;
    }
    false
}

/// A cell dropped on a list (`CUIActorMenu::OnItemDrop`).
fn on_item_drop(this: &dyn Window, cell: &Wnd, target: &Wnd) {
    let d = menu(this);
    let (Some(actor), Some(item)) = (d.actor.borrow().clone(), cell_game_item(&**cell)) else {
        return;
    };
    if !known(d, &actor, &item) {
        return;
    }
    let Some(info) = item.borrow().info.clone() else {
        return;
    };
    let section = item.borrow().section.clone();
    let cursor = with_ui(|ui| ui.cursor).unwrap_or_default();
    let from = list_of(d, cell.owner_list().as_ref());
    let to = list_of(d, Some(target));
    if d.trade.borrow().is_some() && on_trade_drop(this, &item, from, to) {
        return;
    }
    if from == DEAD_BODY_LIST {
        // Their things go to the backpack, and inside their list they stay as they lie.
        if to == BAG_LIST {
            take_from_partner(this, &item);
        }
        return;
    }
    if to == DEAD_BODY_LIST {
        if from != QUICK_LIST {
            to_dead_body_bag(this, &item);
        }
        return;
    }
    if from == QUICK_LIST {
        // Out of a quick slot: the slot is emptied, and the item stays where it is.
        if to == QUICK_LIST {
            let q = quick_slot_at(d, cursor);
            clear_quick_slots(&actor, &section);
            if q >= 0 {
                actor.borrow_mut().quick_slots[q as usize] = section;
            }
        } else {
            clear_quick_slots(&actor, &section);
        }
        d.dirty.set(true);
        return;
    }
    if from == to && to != BAG_LIST && info.kind != ItemKind::Addon {
        return;
    }
    if info.kind == ItemKind::Addon
        && matches!(to, BAG_LIST | PISTOL_LIST | AUTOMATIC_LIST)
        && try_drop_addon_on_list(this, &actor, &item, target, cursor)
    {
        return;
    }
    match to {
        BAG_LIST => {
            if from == BAG_LIST {
                // Moved inside the backpack: to where it was dropped.
                if let Some(bag) = list(d, BAG_LIST)
                    && let Some(moved) = bag.remove_cell_item(&**cell, false)
                {
                    bag.set_cell_item_at(&moved, cursor);
                }
                return;
            }
            to_ruck(this, &item);
        }
        PISTOL_LIST => {
            to_slot(this, &item, INV_SLOT_2);
        }
        AUTOMATIC_LIST => {
            to_slot(this, &item, INV_SLOT_3);
        }
        OUTFIT_LIST => {
            to_slot(this, &item, OUTFIT_SLOT);
        }
        HELMET_LIST => {
            to_slot(this, &item, HELMET_SLOT);
        }
        DETECTOR_LIST => {
            to_slot(this, &item, DETECTOR_SLOT);
        }
        BELT_LIST => {
            to_belt(this, &item);
        }
        TRASH_LIST => drop_item(this, &item, false),
        QUICK_LIST if info.kind == ItemKind::Eatable => {
            let q = quick_slot_at(d, cursor);
            if q >= 0 {
                clear_quick_slots(&actor, &section);
                actor.borrow_mut().quick_slots[q as usize] = section;
                play_action_sound(this, "slot");
                d.dirty.set(true);
            }
        }
        _ => {}
    }
}

fn try_drop_addon_on_list(
    this: &dyn Window,
    actor: &ActorRef,
    addon: &ItemRef,
    target: &Wnd,
    cursor: Vec2,
) -> bool {
    let d = menu(this);
    for idx in 0..target.items_count() {
        let Some(w_cell) = target.get_item_idx(idx) else {
            continue;
        };
        if !w_cell.get_absolute_rect().contains_point(&cursor) {
            continue;
        }
        if let Some(weapon) = cell_game_item(&*w_cell)
            && actor.borrow_mut().attach_addon(&weapon, addon)
        {
            play_action_sound(this, "attach");
            d.dirty.set(true);
            return true;
        }
    }
    false
}

fn try_attach_addon_to_slot_weapons(this: &dyn Window, actor: &ActorRef, addon: &ItemRef) -> bool {
    let d = menu(this);
    let slots = [actor.borrow().active_slot, INV_SLOT_3, INV_SLOT_2];
    for slot in slots {
        let weapon = (slot != NO_SLOT)
            .then(|| actor.borrow().inventory.item_from_slot(slot))
            .flatten();
        if let Some(weapon) = weapon
            && actor.borrow_mut().attach_addon(&weapon, addon)
        {
            play_action_sound(this, "attach");
            d.dirty.set(true);
            return true;
        }
    }
    false
}

fn on_item_db_click(this: &dyn Window, cell: &dyn Window) {
    let d = menu(this);
    let (Some(actor), Some(item)) = (d.actor.borrow().clone(), cell_game_item(cell)) else {
        return;
    };
    if !known(d, &actor, &item) {
        return;
    }
    let Some(info) = item.borrow().info.clone() else {
        return;
    };
    let from = list_of(d, cell.owner_list().as_ref());
    if from == QUICK_LIST {
        use_item(this, &item);
        return;
    }
    if d.trade.borrow().is_some() {
        // `CUIActorMenu::OnItemDbClick` in the trade: onto the table and back.
        match from {
            ACTOR_TRADE_BAG_LIST => {
                to_actor_trade(this, &item);
                return;
            }
            ACTOR_TRADE_LIST => {
                withdraw(&d.actor_offer, &item);
                d.dirty.set(true);
                return;
            }
            PARTNER_BAG_LIST => {
                to_partner_trade(this, &item);
                return;
            }
            PARTNER_TRADE_LIST => {
                withdraw(&d.partner_offer, &item);
                d.dirty.set(true);
                return;
            }
            // A worn thing goes to the backpack, below.
            _ => {}
        }
    }
    if from == DEAD_BODY_LIST {
        take_from_partner(this, &item);
        return;
    }
    if from == BAG_LIST && d.search.borrow().is_some() {
        to_dead_body_bag(this, &item);
        return;
    }
    if from == BAG_LIST {
        // `CUIActorMenu::OnItemDbClick`: food is eaten, what has a slot goes there, and
        // artefacts go to the belt.
        if info.kind == ItemKind::Eatable {
            use_item(this, &item);
        } else if info.kind == ItemKind::Addon {
            try_attach_addon_to_slot_weapons(this, &actor, &item);
        } else if info.slot != NO_SLOT {
            to_slot(this, &item, info.slot);
        } else if info.belt {
            to_belt(this, &item);
        }
        return;
    }
    to_ruck(this, &item);
}

fn show_properties(this: &dyn Window, cell: &dyn Window) {
    let d = menu(this);
    let (Some(actor), Some(item), Some(properties)) = (
        d.actor.borrow().clone(),
        cell_game_item(cell),
        part(&d.properties),
    ) else {
        return;
    };
    if !known(d, &actor, &item) {
        return;
    }
    let Some(info) = item.borrow().info.clone() else {
        return;
    };
    let from = list_of(d, cell.owner_list().as_ref());
    if from == DEAD_BODY_LIST || from == PARTNER_BAG_LIST || from == PARTNER_TRADE_LIST {
        return;
    }
    *d.properties_item.borrow_mut() = Some(item.clone());
    properties.remove_all_properties();
    let (in_slot, on_belt) = (
        item.borrow().place == Place::Slot,
        item.borrow().place == Place::Belt,
    );
    // `CUIActorMenu::ActivatePropertiesBox`: the item's possible moves, use and
    // drop.
    let to_or_from = if in_slot {
        msg::INVENTORY_TO_BAG_ACTION
    } else {
        msg::INVENTORY_TO_SLOT_ACTION
    };
    if info.kind == ItemKind::Outfit {
        properties.add_property(
            if in_slot {
                "st_undress_outfit"
            } else {
                "st_dress_outfit"
            },
            to_or_from,
            0,
        );
    } else if info.kind == ItemKind::Helmet {
        properties.add_property(
            if in_slot {
                "st_undress_helmet"
            } else {
                "st_dress_helmet"
            },
            to_or_from,
            0,
        );
    } else {
        if !in_slot && info.slot != NO_SLOT {
            properties.add_property("st_move_to_slot", msg::INVENTORY_TO_SLOT_ACTION, 0);
        }
        if !on_belt && info.belt && actor.borrow().inventory.can_put_in_belt(Some(&item)) {
            properties.add_property("st_move_on_belt", msg::INVENTORY_TO_BELT_ACTION, 0);
        }
        if in_slot || on_belt {
            properties.add_property("st_move_to_bag", msg::INVENTORY_TO_BAG_ACTION, 0);
        }
    }
    if info.kind == ItemKind::Addon {
        add_addon_attach_properties(&actor, &item, &properties);
    }
    if info.kind == ItemKind::Weapon {
        let (ammo, g_ammo) = (item.borrow().ammo, item.borrow().grenade_ammo);
        if ammo > 0 || g_ammo > 0 {
            properties.add_property("st_unload_magazine", msg::INVENTORY_UNLOAD_MAGAZINE, 0);
        }
        add_weapon_detach_properties(&actor, &item, &properties);
    }
    if info.kind == ItemKind::Eatable {
        let s = info.section.as_str();
        let how = if s == "vodka" || s == "energy_drink" {
            "st_drink"
        } else if s == "bread" || s == "kolbasa" || s == "conserva" {
            "st_eat"
        } else {
            "st_use"
        };
        properties.add_property(how, msg::INVENTORY_EAT_ACTION, 0);
    }
    if !info.quest_item {
        properties.add_property("st_drop", msg::INVENTORY_DROP_ACTION, 0);
        if cell.childs_count() > 0 {
            properties.add_property("st_drop_all", msg::INVENTORY_DROP_ACTION, 33);
        }
    }
    if properties.properties_empty() {
        return;
    }
    play_action_sound(this, "properties");
    let cursor = with_ui(|ui| ui.cursor).unwrap_or_default();
    properties.show_properties_at(&this.get_absolute_rect(), cursor);
}

fn add_addon_attach_properties(actor: &ActorRef, addon: &ItemRef, properties: &Wnd) {
    for slot in [INV_SLOT_3, INV_SLOT_2] {
        let weapon = actor.borrow().inventory.item_from_slot(slot);
        let Some(weapon) = weapon else { continue };
        let Some(flag) = actor.borrow().addon_flag_for(&weapon, addon) else {
            continue;
        };
        let label = match (flag, slot) {
            (1, _) => "st_attach_scope_to_rifle",
            (2, _) => "st_attach_gl_to_rifle",
            (_, INV_SLOT_2) => "st_attach_silencer_to_pistol",
            _ => "st_attach_silencer_to_rifle",
        };
        properties.add_property(label, msg::INVENTORY_ATTACH_ADDON, slot as usize);
    }
}

fn add_weapon_detach_properties(actor: &ActorRef, weapon: &ItemRef, properties: &Wnd) {
    let Some(ini) = actor
        .borrow()
        .inventory
        .catalogue()
        .and_then(|c| c.ini().cloned())
    else {
        return;
    };
    let (sec, addons) = (weapon.borrow().section.clone(), weapon.borrow().addons);
    let Some(params) = crate::game::weapon::WeaponParams::get(&ini, &sec) else {
        return;
    };
    if params.scope_status == 2 && addons & 1 != 0 {
        properties.add_property("st_detach_scope", msg::INVENTORY_DETACH_SCOPE_ADDON, 0);
    }
    if params.grenade_launcher_status == 2 && addons & 2 != 0 {
        properties.add_property(
            "st_detach_gl",
            msg::INVENTORY_DETACH_GRENADE_LAUNCHER_ADDON,
            0,
        );
    }
    if params.silencer_status == 2 && addons & 4 != 0 {
        properties.add_property(
            "st_detach_silencer",
            msg::INVENTORY_DETACH_SILENCER_ADDON,
            0,
        );
    }
}

fn on_property(this: &dyn Window) {
    let d = menu(this);
    let item = d.properties_item.borrow_mut().take();
    let (Some(actor), Some(item), Some(properties)) =
        (d.actor.borrow().clone(), item, part(&d.properties))
    else {
        return;
    };
    let id = item.borrow().id;
    if actor.borrow().inventory.find(id).is_none() {
        return;
    }
    match properties.clicked_tag() {
        msg::INVENTORY_TO_SLOT_ACTION => {
            let slot = item
                .borrow()
                .info
                .as_ref()
                .map_or(NO_SLOT, |info| info.slot);
            to_slot(this, &item, slot);
        }
        msg::INVENTORY_TO_BELT_ACTION => {
            to_belt(this, &item);
        }
        msg::INVENTORY_TO_BAG_ACTION => {
            to_ruck(this, &item);
        }
        msg::INVENTORY_EAT_ACTION => {
            use_item(this, &item);
        }
        msg::INVENTORY_DROP_ACTION => drop_item(this, &item, properties.clicked_data() != 0),
        msg::INVENTORY_UNLOAD_MAGAZINE if actor.borrow_mut().unload(Some(&item)) => {
            play_action_sound(this, "detach");
            d.dirty.set(true);
        }
        msg::INVENTORY_ATTACH_ADDON => {
            let slot = properties.clicked_data() as i32;
            let weapon = actor.borrow().inventory.item_from_slot(slot);
            if let Some(weapon) = weapon
                && actor.borrow_mut().attach_addon(&weapon, &item)
            {
                play_action_sound(this, "attach");
                d.dirty.set(true);
            }
        }
        msg::INVENTORY_DETACH_SCOPE_ADDON if actor.borrow_mut().detach_addon(&item, 1) => {
            play_action_sound(this, "detach");
            d.dirty.set(true);
        }
        msg::INVENTORY_DETACH_GRENADE_LAUNCHER_ADDON
            if actor.borrow_mut().detach_addon(&item, 2) =>
        {
            play_action_sound(this, "detach");
            d.dirty.set(true);
        }
        msg::INVENTORY_DETACH_SILENCER_ADDON if actor.borrow_mut().detach_addon(&item, 4) => {
            play_action_sound(this, "detach");
            d.dirty.set(true);
        }
        _ => {}
    }
}

/// Shows a text in one of the menu's statics, if it has it.
fn set_part_text(p: &Part, text: &str) {
    if let Some(w) = part(p) {
        w.set_text(text);
    }
}

/// Shows a character's portrait, if it has one and it isn't shown already.
fn set_portrait(p: &Part, icon: &str) {
    if let Some(w) = part(p)
        && !icon.is_empty()
        && w.st().item.borrow().texture() != icon
    {
        w.init_texture(icon);
        w.set_stretch_texture(true);
    }
}

/// Shows the partner's side: what their things weigh, and their name, community
/// and portrait, tinted with `color`.
fn show_partner(
    d: &ActorMenuData,
    weight: f32,
    name: &str,
    community: &str,
    icon: &str,
    color: Color,
) {
    let kg = translate("st_kg");
    set_part_text(
        &d.partner_weight,
        &format!("{:.1} {}", f64::from(weight), kg),
    );
    set_part_text(&d.partner_name, &translate(name));
    set_part_text(&d.partner_community, &translate(community));
    set_portrait(&d.partner_icon, icon);
    if let Some(icon) = part(&d.partner_icon) {
        icon.set_texture_color(color);
    }
}

fn update_info(this: &dyn Window) {
    let d = menu(this);
    let Some(actor_ref) = d.actor.borrow().clone() else {
        return;
    };
    let kg = translate("st_kg");
    {
        let actor = actor_ref.borrow();
        set_part_text(
            &d.weight,
            &format!("{:.1} {}", f64::from(actor.inventory.total_weight()), kg),
        );
        set_part_text(
            &d.weight_max,
            &format!("(max {:.1} {})", f64::from(actor.max_carry_weight()), kg),
        );
        set_part_text(&d.money, &format!("{} {}", actor.money, currency()));
    }
    let search = d.search.borrow().clone();
    if let Some(search) = search {
        // `UpdateDeadBodyBag`: what their things weigh, and the partner's character
        // info.
        let mut total = 0.0f32;
        for i in search.items() {
            total += i.borrow().weight();
        }
        show_partner(
            d,
            total,
            &search.name(),
            &search.community(),
            &search.icon(),
            d.partner_dead_color.get(),
        );
    }
    let trade = d.trade.borrow().clone();
    if let Some(trade) = trade {
        update_prices(d);
        let mut total = 0.0f32;
        for i in trade.items() {
            if !offered(&d.partner_offer, &i) {
                total += i.borrow().weight();
            }
        }
        show_partner(
            d,
            total,
            &trade.name(),
            &trade.community(),
            &trade.icon(),
            color_argb(255, 255, 255, 255),
        );
    }
    let upgrade = d.upgrade.borrow().clone();
    if let Some(upgrade) = upgrade {
        set_part_text(&d.partner_name, &translate(&upgrade.name()));
        set_part_text(&d.partner_community, &translate(&upgrade.community()));
        set_portrait(&d.partner_icon, &upgrade.icon());
        if let Some(icon) = part(&d.partner_icon) {
            icon.set_texture_color(color_argb(255, 255, 255, 255));
        }
    }
    let actor = actor_ref.borrow();
    set_part_text(&d.name, &translate(&actor.name));
    set_part_text(&d.community, &translate(&actor.community));
    set_portrait(&d.icon, &actor.icon);
    update_slot_conditions(d, &actor.inventory);
    update_quick_texts(d);
    update_actor_state(d, &actor);
}

/// The condition bars of the weapons, the outfit and the helmet.
fn update_slot_conditions(d: &ActorMenuData, inv: &Inventory) {
    let slot_items = [
        inv.item_from_slot(INV_SLOT_2),
        inv.item_from_slot(INV_SLOT_3),
        inv.item_from_slot(OUTFIT_SLOT),
        inv.item_from_slot(HELMET_SLOT),
    ];
    for (bar, item) in d.slot_conditions.iter().zip(&slot_items) {
        if let Some(bar) = part(bar) {
            bar.show(item.is_some());
            if let Some(item) = item {
                bar.set_progress_pos(item.borrow().condition);
            }
        }
    }
}

/// The quick slots' keys: the first three characters of their names, without a
/// comma at the end.
fn update_quick_texts(d: &ActorMenuData) {
    for (i, text) in d.quick_texts.iter().enumerate() {
        if let Some(text) = part(text) {
            let mut key: String = translate(&format!("quick_use_str_{}", i + 1))
                .chars()
                .take(3)
                .collect();
            if key.chars().count() == 3 && key.ends_with(',') {
                key.pop();
            }
            text.set_text(&key);
        }
    }
}

/// `ui_actor_state_wnd::UpdateActorInfo`: the health, the bleeding and
/// radiation icons, and the protections against what the zones do.
fn update_actor_state(d: &ActorMenuData, actor: &Actor) {
    let inv = &actor.inventory;
    let c = &actor.condition;
    if let Some(health) = part(&d.health_state) {
        health.set_progress_pos((c.health * 55.0).floor() / 55.0);
    }
    if let Some(stamina) = part(&d.stamina_state) {
        stamina.set_progress_pos((c.power * 55.0).floor() / 55.0);
    }
    if let Some(armor) = part(&d.armor_state) {
        let cond = inv
            .item_from_slot(OUTFIT_SLOT)
            .map_or(0.0, |it| it.borrow().condition);
        armor.set_progress_pos((cond * 55.0).floor() / 55.0);
    }
    let levels = |icons: &[Part; 3], v: f32| {
        let level = if v <= 0.0001 {
            0
        } else if v < 0.35 {
            1
        } else if v < 0.7 {
            2
        } else {
            3
        };
        for (i, icon) in icons.iter().enumerate() {
            if let Some(icon) = part(icon) {
                icon.show(level == i + 1);
            }
        }
    };
    levels(&d.bleeding_icons, c.bleeding);
    levels(&d.radiation_icons, c.radiation);
    let worn = [
        inv.item_from_slot(OUTFIT_SLOT),
        inv.item_from_slot(HELMET_SLOT),
    ];
    let protection = |outfit_prop: &str, artefact_prop: &str| {
        let mut v = 0.0f32;
        for i in worn.iter().flatten() {
            if let Some(info) = &i.borrow().info {
                v += info.property(outfit_prop);
            }
        }
        v + actor.belt_property(artefact_prop)
    };
    let cat = inv.catalogue();
    let max_power =
        |line: &str, def: f32| cat.map_or(def, |cat| cat.float("actor_condition", line, def));
    let values: [[f32; 2]; 8] = [
        [
            protection("radiation_protection", "radiation_immunity")
                + c.boost_value("radiation_protection"),
            max_power("radio_zone_max_power", 0.03),
        ],
        [
            protection("chemical_burn_protection", "chemical_burn_immunity")
                + c.boost_value("chemburn_protection"),
            max_power("acid_zone_max_power", 0.2),
        ],
        [
            protection("shock_protection", "shock_immunity"),
            max_power("electra_zone_max_power", 0.8),
        ],
        [
            protection("burn_protection", "burn_immunity"),
            max_power("fire_zone_max_power", 0.2),
        ],
        [
            protection("telepatic_protection", "telepatic_immunity")
                + c.boost_value("telepat_protection"),
            max_power("psi_zone_max_power", 0.1),
        ],
        [
            protection("wound_protection", "wound_immunity"),
            max_power("max_wound_protection", 0.5),
        ],
        [
            protection("fire_wound_protection", "fire_wound_immunity"),
            max_power("max_fire_wound_protection", 1.45),
        ],
        [c.power, 1.0],
    ];
    for (sensor, value) in d.sensors.iter().zip(&values) {
        let v = if value[1] > 0.0 {
            clamp_f32(value[0] / value[1], 0.0, 1.0)
        } else {
            0.0
        };
        if let Some(progress) = part(&sensor.progress) {
            progress.set_progress_pos((v * 31.0).floor() / 31.0);
        }
        if let Some(icon) = part(&sensor.icon) {
            icon.set_text(&((v * sensor.magnitude.get()).round() as i64 as i32).to_string());
        }
    }
}

/// The actor's and the partner's names, communities and portraits, and the
/// actor's money (`CUICharacterInfo`).
fn init_characters(this: &dyn Window, xml: &XmlReader) {
    let d = menu(this);
    let me = Some(this);
    if let Some(info) = xml_init::create_window(xml, "actor_ch_info", me) {
        let _scope = XmlScope::new(xml, xml.navigate_to_node("actor_ch_info", 0));
        let info = Some(&*info);
        *d.name.borrow_mut() = xml_init::create_static(xml, "name_static", info, 0);
        *d.community.borrow_mut() = xml_init::create_static(xml, "community_static", info, 0);
        *d.icon.borrow_mut() = xml_init::create_static(xml, "icon", info, 0);
        xml_init::create_static(xml, "icon_over", info, 0);
        xml_init::create_static(xml, "commumity_big_icon_over", info, 0);
        if let Some(icon) = part(&d.icon) {
            icon.set_stretch_texture(true);
        }
    }
    *d.money.borrow_mut() = xml_init::create_static(xml, "actor_money_static", me, 0);
    *d.partner_info.borrow_mut() = xml_init::create_window(xml, "partner_ch_info", me);
    if let Some(info) = part(&d.partner_info) {
        let _scope = XmlScope::new(xml, xml.navigate_to_node("partner_ch_info", 0));
        let info = Some(&*info);
        *d.partner_name.borrow_mut() = xml_init::create_static(xml, "name_static", info, 0);
        *d.partner_community.borrow_mut() =
            xml_init::create_static(xml, "community_static", info, 0);
        *d.partner_icon.borrow_mut() = xml_init::create_static(xml, "icon", info, 0);
        xml_init::create_static(xml, "icon_over", info, 0);
        xml_init::create_static(xml, "commumity_big_icon_over", info, 0);
        if let Some(icon) = part(&d.partner_icon) {
            icon.set_stretch_texture(true);
        }
        // `CUICharacterInfo`: a dead person's portrait is tinted (icon:deadbody).
        if xml.navigate_to_node("icon:deadbody", 0).is_some() {
            let c = |name: &str| xml.read_attrib_int("icon:deadbody", 0, name, 255) as u32;
            d.partner_dead_color
                .set((c("a") << 24) | (c("r") << 16) | (c("g") << 8) | c("b"));
        }
    }
}

/// The lists, their highlights (shown while an item for them is dragged) and
/// blockers, the quick slots' keys, the condition bars and the weights.
fn init_lists(this: &dyn Window, xml: &XmlReader) {
    let d = menu(this);
    let me = Some(this);
    let mut highlights: [Option<Wnd>; LIST_COUNT] = Default::default();
    highlights[PISTOL_LIST] = xml_init::create_static(xml, "inv_slot2_highlight", me, 0);
    highlights[AUTOMATIC_LIST] = xml_init::create_static(xml, "inv_slot3_highlight", me, 0);
    highlights[OUTFIT_LIST] = xml_init::create_static(xml, "outfit_slot_highlight", me, 0);
    highlights[HELMET_LIST] = xml_init::create_static(xml, "helmet_slot_highlight", me, 0);
    highlights[DETECTOR_LIST] = xml_init::create_static(xml, "detector_slot_highlight", me, 0);
    highlights[QUICK_LIST] = xml_init::create_static(xml, "quick_slot_highlight", me, 0);
    highlights[BELT_LIST] = xml_init::create_static(xml, "artefact_slot_highlight", me, 0);
    let mut highlight_dx = [0.0f32; LIST_COUNT];
    let mut highlight_dy = [0.0f32; LIST_COUNT];
    highlight_dx[QUICK_LIST] = xml.read_attrib_flt("quick_slot_highlight", 0, "dx", 0.0);
    highlight_dx[BELT_LIST] = xml.read_attrib_flt("artefact_slot_highlight", 0, "dx", 0.0);
    highlight_dy[BELT_LIST] = xml.read_attrib_flt("artefact_slot_highlight", 0, "dy", 0.0);
    for h in highlights.iter().flatten() {
        h.show(false);
        // The list draws it, under its cells.
        h.set_custom_draw(true);
    }

    for (i, text) in d.quick_texts.iter().enumerate() {
        *text.borrow_mut() =
            xml_init::create_static(xml, &format!("quick_slot{}_text", i + 1), me, 0);
    }
    for (bar, name) in d.slot_conditions.iter().zip([
        "progess_bar_weapon1",
        "progess_bar_weapon2",
        "progess_bar_outfit",
        "progess_bar_helmet",
    ]) {
        *bar.borrow_mut() = xml_init::create_progress_bar(xml, name, me);
    }

    xml_init::create_static(xml, "actor_weight_caption", me, 0);
    *d.weight.borrow_mut() = xml_init::create_static(xml, "actor_weight", me, 0);
    *d.weight_max.borrow_mut() = xml_init::create_static(xml, "actor_weight_max", me, 0);
    let belt_blocker = xml_init::create_static(xml, "belt_list_over", me, 0);
    let helmet_blocker = xml_init::create_static(xml, "helmet_over", me, 0);
    for b in [&belt_blocker, &helmet_blocker].into_iter().flatten() {
        b.set_custom_draw(true);
    }

    const LISTS: [&str; LIST_COUNT] = [
        "dragdrop_pistol",
        "dragdrop_automatic",
        "dragdrop_outfit",
        "dragdrop_helmet",
        "dragdrop_detector",
        "dragdrop_belt",
        "dragdrop_bag",
        "dragdrop_trash",
        "dragdrop_quick_slots",
        "dragdrop_deadbody_bag",
        "dragdrop_actor_trade",
        "dragdrop_actor_trade_bag",
        "dragdrop_partner_trade",
        "dragdrop_partner_bag",
    ];
    for (i, name) in LISTS.iter().enumerate() {
        let l = xml_init::create_drag_drop_list(xml, name, me, 0);
        if let Some(l) = &l {
            l.set_message_target(me);
            *l.ddl().highlighter.borrow_mut() = highlights[i].clone();
            l.ddl()
                .highlighter_spacing
                .set(Vec2::new(highlight_dx[i], highlight_dy[i]));
        }
        *d.lists[i].borrow_mut() = l;
    }
    if let Some(belt) = list(d, BELT_LIST) {
        *belt.ddl().blocker.borrow_mut() = belt_blocker;
        belt.ddl().blocker_spacing.set(Vec2::new(
            xml.read_attrib_flt("belt_list_over", 0, "dx", 0.0),
            xml.read_attrib_flt("belt_list_over", 0, "dy", 0.0),
        ));
        belt.ddl().max_capacity.set(belt.cells_capacity());
    }
    if let Some(helmet) = list(d, HELMET_LIST) {
        *helmet.ddl().blocker.borrow_mut() = helmet_blocker;
        helmet.ddl().max_capacity.set(helmet.cells_capacity());
    }
}

/// The buttons, the partner's weight, and the trade window: the partner's
/// money, the two bars (`CUITradeBar`) and the buttons.
fn init_buttons(this: &dyn Window, xml: &XmlReader) {
    let d = menu(this);
    let me = Some(this);
    *d.exit_button.borrow_mut() = xml_init::create_3t_button(xml, "exit_button", me, 0);
    if let Some(exit) = part(&d.exit_button) {
        d.exit_default_pos.set(exit.get_wnd_pos());
    }
    *d.partner_weight_caption.borrow_mut() =
        xml_init::create_static(xml, "partner_weight_caption", me, 0);
    *d.partner_weight.borrow_mut() = xml_init::create_static(xml, "partner_weight", me, 0);
    *d.take_all_button.borrow_mut() = xml_init::create_3t_button(xml, "takeall_button", me, 0);
    // The trade window: the partner's money, the two bars (`CUITradeBar`) and the
    // buttons.
    *d.partner_money.borrow_mut() = xml_init::create_static(xml, "partner_money_static", me, 0);
    let bar = |node: &str, out: &TradeBar| {
        *out.wnd.borrow_mut() = xml_init::create_static(xml, node, me, 0);
        let Some(wnd) = part(&out.wnd) else { return };
        let _scope = XmlScope::new(xml, xml.navigate_to_node(node, 0));
        let wnd = Some(&*wnd);
        xml_init::create_static(xml, "trade_caption", wnd, 0);
        *out.price.borrow_mut() = xml_init::create_static(xml, "trade_price", wnd, 0);
        *out.weight.borrow_mut() = xml_init::create_static(xml, "trade_weight_max", wnd, 0);
    };
    bar("left_delimiter", &d.partner_bar);
    bar("right_delimiter", &d.actor_bar);
    *d.buy_button.borrow_mut() = xml_init::create_3t_button(xml, "trade_buy_button", me, 0);
    if d.buy_button.borrow().is_none() {
        let single = xml_init::create_3t_button(xml, "trade_button", me, 0);
        d.single_trade_button.set(single.is_some());
        *d.buy_button.borrow_mut() = single;
    }
    *d.sell_button.borrow_mut() = xml_init::create_3t_button(xml, "trade_sell_button", me, 0);
}

fn init_upgrade(this: &dyn Window) {
    let d = menu(this);
    let mut up_xml = XmlReader::new();
    let loaded =
        with_ui(|ui| ui.load_xml(&mut up_xml, "inventory_upgrade.xml", "ui")).unwrap_or(false);
    if !loaded {
        return;
    }
    let up_xml = Rc::new(up_xml);
    let Some(wnd) = xml_init::create_window(&up_xml, "main", Some(this)) else {
        return;
    };
    if xml_init::create_static(&up_xml, "back", Some(&*wnd), 0).is_none() {
        xml_init::create_static(&up_xml, "background", Some(&*wnd), 0);
    }
    *d.upgrade_item_icon.borrow_mut() =
        xml_init::create_static(&up_xml, "item_static", Some(&*wnd), 0);
    let repair = xml_init::create_3t_button(&up_xml, "repair_button", Some(&*wnd), 0);
    if let Some(repair) = &repair {
        repair.set_message_target(Some(this));
    }
    *d.repair_button.borrow_mut() = repair;
    *d.upgrade_scheme.borrow_mut() = xml_init::create_window(&up_xml, "scheme", Some(&*wnd));
    let info: Wnd = Static::new("upgrade_info");
    info.set_auto_delete(true);
    info.set_wnd_rect(Rect::new(16.0, 690.0, 325.0, 760.0));
    if let Some(font) = with_ui(|ui| ui.fonts.get("letterica16").cloned()).flatten() {
        info.set_font(Some(font));
    }
    info.set_text_color(color_argb(255, 210, 210, 210));
    info.set_text_complex_mode(true);
    wnd.attach_child(&info);
    *d.upgrade_info.borrow_mut() = Some(info);
    wnd.show(false);
    *d.upgrade_wnd.borrow_mut() = Some(wnd);
    *d.upgrade_xml.borrow_mut() = Some(up_xml);
}

fn template_cell_pos(
    xml: &XmlReader,
    scheme_name: &str,
    col: i32,
    row: i32,
) -> (f32, f32, f32, f32) {
    let w = xml.read_attrib_flt("templates:cell_item", 0, "width", 90.0);
    let h = xml.read_attrib_flt("templates:cell_item", 0, "height", 44.0);
    if let Some(templates) = xml.navigate_to_node("templates", 0) {
        for tmpl in &templates.children {
            if tmpl.name == "template" && tmpl.attribute("name") == Some(scheme_name) {
                for (cur_col, column) in tmpl
                    .children
                    .iter()
                    .filter(|c| c.name == "column")
                    .enumerate()
                {
                    if cur_col as i32 == col {
                        if let Some(cell) = column
                            .children
                            .iter()
                            .filter(|c| c.name == "cell")
                            .nth(row.max(0) as usize)
                        {
                            let x = cell
                                .attribute("x")
                                .map_or(col as f32 * 96.0, |v| crate::text::atof(v) as f32);
                            let y = cell
                                .attribute("y")
                                .map_or(row as f32 * 50.0, |v| crate::text::atof(v) as f32);
                            return (x, y, w, h);
                        }
                        break;
                    }
                }
            }
        }
    }
    (col.max(0) as f32 * 96.0, row.max(0) as f32 * 50.0, w, h)
}

fn refresh_upgrade_panel(this: &dyn Window) {
    let d = menu(this);
    let Some(partner) = d.upgrade.borrow().clone() else {
        return;
    };
    let Some(actor_ref) = d.actor.borrow().clone() else {
        return;
    };
    for (_, btn, _) in d.upgrade_buttons.borrow_mut().drain(..) {
        if let Some(parent) = btn.get_parent() {
            parent.detach_child(&*btn);
        }
        window_destroy(&*btn);
    }
    let current = d
        .upgraded_item
        .borrow()
        .clone()
        .filter(|it| actor_has(&actor_ref, it));
    let selected = current.or_else(|| {
        let actor = actor_ref.borrow();
        let inv = &actor.inventory;
        actor
            .active_item()
            .or_else(|| inv.item_from_slot(INV_SLOT_3))
            .or_else(|| inv.item_from_slot(INV_SLOT_2))
            .or_else(|| inv.item_from_slot(OUTFIT_SLOT))
            .or_else(|| inv.item_from_slot(HELMET_SLOT))
    });
    *d.upgraded_item.borrow_mut() = selected.clone();

    let Some(item) = selected else {
        if let Some(icon) = part(&d.upgrade_item_icon) {
            icon.show(false);
        }
        if let Some(repair) = part(&d.repair_button) {
            repair.show(false);
        }
        set_part_text(&d.upgrade_info, "");
        return;
    };

    if let Some(icon) = part(&d.upgrade_item_icon) {
        if let Some(info) = item.borrow().info.clone() {
            let (gw, gh) = (
                info.grid_width as f32 * ICON_CELL,
                info.grid_height as f32 * ICON_CELL,
            );
            icon.init_texture("ui\\ui_icon_equipment");
            icon.set_texture_rect(Rect::new(
                info.grid_x as f32 * ICON_CELL,
                info.grid_y as f32 * ICON_CELL,
                info.grid_x as f32 * ICON_CELL + gw,
                info.grid_y as f32 * ICON_CELL + gh,
            ));
            icon.set_stretch_texture(true);
            let max_w = 300.0f32;
            let max_h = 130.0f32;
            let scale = (max_w / gw.max(1.0)).min(max_h / gh.max(1.0)).min(1.5);
            let (sw, sh) = (gw * scale, gh * scale);
            icon.set_wnd_rect(Rect::new(
                170.0 - sw * 0.5,
                214.0 - sh * 0.5,
                170.0 + sw * 0.5,
                214.0 + sh * 0.5,
            ));
            icon.show(true);
        } else {
            icon.show(false);
        }
    }

    let cond = item.borrow().condition;
    let (can_rep, rep_text) = partner.can_repair(&item);
    if let Some(repair) = part(&d.repair_button) {
        repair.show(cond < 0.99);
        repair.set_texture_color(if can_rep {
            color_argb(255, 255, 255, 255)
        } else {
            color_argb(140, 180, 120, 120)
        });
    }
    if cond < 0.99 && !rep_text.is_empty() {
        set_part_text(&d.upgrade_info, &rep_text.replace("\\n", "\n"));
    } else {
        set_part_text(&d.upgrade_info, "");
    }

    if !partner.can_upgrade(&item) {
        return;
    }
    let (Some(scheme_wnd), Some(up_xml)) =
        (part(&d.upgrade_scheme), d.upgrade_xml.borrow().clone())
    else {
        return;
    };
    let scheme_name = partner.scheme_of(&item);
    let cells = partner.upgrades_of(&item);
    for u in cells {
        if u.scheme_x < 0 || u.scheme_y < 0 {
            continue;
        }
        let (x, y, w, h) = template_cell_pos(&up_xml, &scheme_name, u.scheme_x, u.scheme_y);
        let btn: Wnd = Button3t::new("upgrade_cell");
        btn.set_auto_delete(false);
        btn.set_wnd_rect(Rect::new(x, y, x + w, y + h));
        if !u.icon.is_empty() {
            btn.init_texture(&u.icon);
            btn.set_stretch_texture(true);
        }
        let color = match u.state {
            UpgradeResult::Installed => color_argb(255, 130, 255, 140),
            UpgradeResult::Ok => color_argb(255, 255, 255, 255),
            UpgradeResult::Group | UpgradeResult::Unknown => color_argb(130, 200, 90, 90),
            _ => color_argb(150, 150, 150, 150),
        };
        btn.set_texture_color(color);
        btn.set_message_target(Some(this));
        scheme_wnd.attach_child(&btn);
        d.upgrade_buttons.borrow_mut().push((u.id.clone(), btn, u));
    }
}

/// `ui_actor_state_wnd`: the health, the state icons and the sensors.
fn init_actor_state(this: &dyn Window, xml: &XmlReader) {
    let d = menu(this);
    let me = Some(this);
    if let Some(state) = xml_init::create_window(xml, "actor_state_info", me) {
        let _scope = XmlScope::new(xml, xml.navigate_to_node("actor_state_info", 0));
        let state = Some(&*state);
        for (node_name, bar_slot) in [
            ("health_state", &d.health_state),
            ("stamina_state", &d.stamina_state),
            ("armor_state", &d.armor_state),
        ] {
            if let Some(h) = xml_init::create_window(xml, node_name, state) {
                let _s2 = XmlScope::new(xml, xml.navigate_to_node(node_name, 0));
                *bar_slot.borrow_mut() =
                    xml_init::create_progress_bar(xml, "state_progress", Some(&*h));
            }
        }
        let icons = |path: &str, out: &[Part; 3]| {
            if let Some(w) = xml_init::create_window(xml, path, state) {
                let _s2 = XmlScope::new(xml, xml.navigate_to_node(path, 0));
                for (icon, name) in out.iter().zip(["icon", "icon2", "icon3"]) {
                    *icon.borrow_mut() = xml_init::create_static(xml, name, Some(&*w), 0);
                }
                for icon in out {
                    if let Some(icon) = part(icon) {
                        icon.show(false);
                    }
                }
            }
        };
        icons("bleeding_state", &d.bleeding_icons);
        icons("radiation_state", &d.radiation_icons);
        const SENSORS: [&str; 8] = [
            "radia_sensor",
            "acid_sensor",
            "shock_sensor",
            "fire_sensor",
            "psi_sensor",
            "wound_sensor",
            "fire_wound_sensor",
            "power_sensor",
        ];
        for (sensor, name) in d.sensors.iter().zip(SENSORS) {
            if let Some(w) = xml_init::create_window(xml, name, state) {
                let _s2 = XmlScope::new(xml, xml.navigate_to_node(name, 0));
                *sensor.icon.borrow_mut() = xml_init::create_static(xml, "icon", Some(&*w), 0);
                sensor
                    .magnitude
                    .set(xml.read_attrib_flt("icon", 0, "magnitude", 100.0));
                *sensor.progress.borrow_mut() =
                    xml_init::create_progress_bar(xml, "state_progress", Some(&*w));
            }
        }
    }
}

/// `InitTradeMode`: the ruck in the trade's own list, and what's offered on the
/// table. What they won't take is red (`ColorizeItem`).
fn fill_trade_lists(d: &ActorMenuData, ruck: &[ItemRef], trade: &dyn TradePartner) {
    d.actor_offer
        .borrow_mut()
        .retain(|i| i.borrow().place == Place::Ruck);
    for i in ruck {
        add_to_list(
            d,
            if offered(&d.actor_offer, i) {
                ACTOR_TRADE_LIST
            } else {
                ACTOR_TRADE_BAG_LIST
            },
            Some(i),
        );
    }
    // `InitPartnerInventoryContents`: their things, the bigger first, but for
    // what's on the table.
    let mut theirs = trade.items();
    theirs.retain(|i| i.borrow().info.is_some());
    d.partner_offer
        .borrow_mut()
        .retain(|i| theirs.iter().any(|t| same(t, i)));
    sort_by_room(&mut theirs);
    for i in &theirs {
        add_to_list(
            d,
            if offered(&d.partner_offer, i) {
                PARTNER_TRADE_LIST
            } else {
                PARTNER_BAG_LIST
            },
            Some(i),
        );
    }
    let (red, white) = (
        color_argb(255, 255, 100, 100),
        color_argb(255, 255, 255, 255),
    );
    for id in [
        ACTOR_TRADE_BAG_LIST,
        PISTOL_LIST,
        AUTOMATIC_LIST,
        OUTFIT_LIST,
        HELMET_LIST,
        DETECTOR_LIST,
        BELT_LIST,
    ] {
        if let Some(l) = list(d, id) {
            for c in l.all_items() {
                if try_data::<InventoryCellData>(&*c).is_some() {
                    let can = can_move_to_partner(d, cell_game_item(&*c).as_ref());
                    c.set_texture_color(if can { white } else { red });
                }
            }
        }
    }
}

/// `InitDeadBodySearchMode`: their things, the bigger first too.
fn fill_search_list(d: &ActorMenuData) {
    let search = d.search.borrow().clone();
    if let Some(search) = search {
        let mut theirs = search.items();
        theirs.retain(|i| i.borrow().info.is_some());
        sort_by_room(&mut theirs);
        for i in &theirs {
            add_to_list(d, DEAD_BODY_LIST, Some(i));
        }
    }
}

/// The belt's and the helmet's free cells, from what the actor wears.
fn set_cell_limits(d: &ActorMenuData, inv: &Inventory) {
    // The belt's free cells: as many as the outfit holds.
    if let Some(belt) = list(d, BELT_LIST) {
        let max_c = belt.ddl().max_capacity.get();
        if max_c.y > max_c.x {
            belt.set_cells_capacity(Vec2i::new(1, inv.belt_width().clamp(0, max_c.y.max(1))));
        } else {
            belt.set_cells_capacity(Vec2i::new(inv.belt_width().clamp(0, max_c.x.max(1)), 1));
        }
    }
    // An outfit with its own helmet locks the helmet's cell.
    if let (Some(helmet), Some(catalogue)) = (list(d, HELMET_LIST), inv.catalogue()) {
        let locked = inv.item_from_slot(OUTFIT_SLOT).is_some_and(|outfit| {
            !Ini::is_bool(&catalogue.string(&outfit.borrow().section, "helmet_avaliable", "true"))
        });
        helmet.set_cells_capacity(if locked {
            Vec2i::new(0, 0)
        } else {
            helmet.ddl().max_capacity.get()
        });
    }
}

/// The quick slots: one cell each, with the first item of the section (its
/// count shown).
fn fill_quick_list(d: &ActorMenuData, actor: &Actor) {
    let inv = &actor.inventory;
    if let Some(quick) = list(d, QUICK_LIST) {
        for q in 0..4 {
            let Some(item) = actor.quick_slot_item(q) else {
                continue;
            };
            let cell: Wnd = InventoryCellItem::new(Some(&item));
            let r = quick.get_absolute_rect();
            quick.set_cell_item_at(
                &cell,
                Vec2::new(
                    r.x1 + (q
                        .wrapping_mul(quick.cell_size().x.wrapping_add(quick.cells_spacing().x)))
                        as f32
                        + 1.0,
                    r.y1 + 1.0,
                ),
            );
            let section = item.borrow().section.clone();
            let mut count = 0i32;
            for i in inv.all() {
                let i = i.borrow();
                if i.section == section {
                    count = count.wrapping_add(i.portions.max(1));
                }
            }
            cell.set_count_text(&format!("x{count}"));
        }
    }
}

/// `CUIActorMenu`'s methods that are not virtual.
pub trait ActorMenuExt: Window {
    fn am(&self) -> &ActorMenuData {
        menu(self.as_window())
    }

    /// Builds it from actor_menu.xml (and actor_menu_item.xml). Returns false if
    /// the file isn't there.
    fn init_actor_menu(&self) -> bool {
        let this = self.as_window();
        let d = self.am();
        let mut xml = XmlReader::new();
        let Some(loaded) = with_ui(|ui| ui.load_xml(&mut xml, "actor_menu.xml", "ui")) else {
            return false;
        };
        if !loaded {
            return init_soc(this);
        }
        let xml = &xml;
        let me = Some(this);
        xml_init::init_window(xml, "main", 0, this, true);
        *d.left_background.borrow_mut() = xml_init::create_static(xml, "left_background", me, 0);

        init_characters(this, xml);
        init_lists(this, xml);
        init_buttons(this, xml);
        init_upgrade(this);
        init_actor_state(this, xml);

        // Sounds (`InitSounds`).
        init_sounds(d, xml);
        init_common(this, xml);
        true
    }

    fn set_menu_actor(&self, actor: Option<ActorRef>) {
        *self.am().actor.borrow_mut() = actor;
        self.update_contents();
    }

    /// Makes the lists again from the actor's inventory, after it changed outside.
    fn update_contents(&self) {
        let this = self.as_window();
        let d = self.am();
        d.dirty.set(false);
        clear(this);
        let Some(actor_ref) = d.actor.borrow().clone() else {
            return;
        };
        forget(d);
        let (slots, belt, mut ruck) = {
            let actor = actor_ref.borrow();
            let inv = &actor.inventory;
            (
                [
                    inv.item_from_slot(INV_SLOT_2),
                    inv.item_from_slot(INV_SLOT_3),
                    inv.item_from_slot(OUTFIT_SLOT),
                    inv.item_from_slot(HELMET_SLOT),
                    inv.item_from_slot(DETECTOR_SLOT),
                ],
                inv.belt(),
                inv.ruck(),
            )
        };
        for (id, item) in [
            PISTOL_LIST,
            AUTOMATIC_LIST,
            OUTFIT_LIST,
            HELMET_LIST,
            DETECTOR_LIST,
        ]
        .into_iter()
        .zip(&slots)
        {
            add_to_list(d, id, item.as_ref());
        }
        for i in &belt {
            add_to_list(d, BELT_LIST, Some(i));
        }
        // `CUIActorMenu::InitInventoryContents`: the ruck, with the bigger items first
        // (`GreaterRoomInRuck`).
        sort_by_room(&mut ruck);
        let trade = d.trade.borrow().clone();
        if let Some(trade) = trade {
            fill_trade_lists(d, &ruck, &*trade);
        } else {
            for i in &ruck {
                add_to_list(d, BAG_LIST, Some(i));
            }
        }
        fill_search_list(d);
        {
            let actor = actor_ref.borrow();
            set_cell_limits(d, &actor.inventory);
            fill_quick_list(d, &actor);
        }
        if d.upgrade.borrow().is_some() {
            refresh_upgrade_panel(this);
        }
        update_info(this);
    }

    /// Sets the search window on a body or a box, before it's shown (`None` for the
    /// inventory).
    fn set_search(&self, partner: Option<Rc<dyn SearchPartner>>) {
        let this = self.as_window();
        let d = self.am();
        if same_partner(&d.search.borrow(), &partner) {
            return;
        }
        let some = partner.is_some();
        *d.search.borrow_mut() = partner;
        if some {
            *d.trade.borrow_mut() = None;
            *d.upgrade.borrow_mut() = None;
            d.actor_offer.borrow_mut().clear();
            d.partner_offer.borrow_mut().clear();
        }
        apply_mode(this);
        if this.is_shown() {
            d.dirty.set(true);
        }
    }

    fn search_partner(&self) -> Option<Rc<dyn SearchPartner>> {
        self.am().search.borrow().clone()
    }

    /// Sets the trade window with a trader, before it's shown (`None` for the
    /// inventory).
    fn set_trade(&self, partner: Option<Rc<dyn TradePartner>>) {
        let this = self.as_window();
        let d = self.am();
        if same_partner(&d.trade.borrow(), &partner) {
            return;
        }
        let some = partner.is_some();
        *d.trade.borrow_mut() = partner;
        if some {
            *d.search.borrow_mut() = None;
            *d.upgrade.borrow_mut() = None;
        }
        d.actor_offer.borrow_mut().clear();
        d.partner_offer.borrow_mut().clear();
        apply_mode(this);
        if this.is_shown() {
            d.dirty.set(true);
        }
    }

    fn trade_partner(&self) -> Option<Rc<dyn TradePartner>> {
        self.am().trade.borrow().clone()
    }

    /// Sets the technician upgrade/repair window (`mmUpgrade`).
    fn set_upgrade(&self, partner: Option<Rc<dyn UpgradePartner>>) {
        let this = self.as_window();
        let d = self.am();
        if same_partner(&d.upgrade.borrow(), &partner) {
            return;
        }
        let some = partner.is_some();
        *d.upgrade.borrow_mut() = partner;
        if some {
            *d.search.borrow_mut() = None;
            *d.trade.borrow_mut() = None;
            d.actor_offer.borrow_mut().clear();
            d.partner_offer.borrow_mut().clear();
        } else {
            *d.upgraded_item.borrow_mut() = None;
        }
        apply_mode(this);
        if this.is_shown() {
            d.dirty.set(true);
        }
    }

    fn upgrade_partner(&self) -> Option<Rc<dyn UpgradePartner>> {
        self.am().upgrade.borrow().clone()
    }
}

impl<T: Window + ?Sized> ActorMenuExt for T {}

pub fn actor_menu_on_destroy(this: &dyn Window) {
    if drag_item().is_some() {
        end_drag();
    }
    dialog_on_destroy(this);
}

pub fn actor_menu_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    message: i32,
    data_of: Option<&dyn Any>,
) {
    let d = menu(this);
    let clicked = message == msg::BUTTON_CLICKED;
    if is_part(sender, &d.exit_button) && clicked {
        this.hide_dialog();
        return;
    }
    let (buy, sell) = (
        is_part(sender, &d.buy_button),
        is_part(sender, &d.sell_button),
    );
    if (buy || sell) && clicked {
        // Shadow of Chernobyl's and Clear Sky's single button makes the whole deal.
        let whole = d.soc_layout.get() || d.single_trade_button.get();
        perform_trade(this, buy || whole, sell || whole);
        return;
    }
    if is_part(sender, &d.take_all_button) && clicked {
        take_all_from_partner(this);
        return;
    }
    if is_part(sender, &d.repair_button) && clicked {
        let partner = d.upgrade.borrow().clone();
        let item = d.upgraded_item.borrow().clone();
        if let (Some(partner), Some(item)) = (partner, item)
            && partner.repair(&item)
        {
            play_action_sound(this, "attach");
            d.dirty.set(true);
        }
        return;
    }
    if clicked && let Some(sender) = sender {
        let hit = d
            .upgrade_buttons
            .borrow()
            .iter()
            .find(|(_, btn, _)| btn.is(sender))
            .map(|(id, _, view)| (id.clone(), view.clone()));
        if let Some((up_id, view)) = hit {
            let info_line = format!(
                "{}\n{}",
                translate(&view.name),
                if view.prereq.is_empty() {
                    translate(&view.description)
                } else {
                    view.prereq.replace("\\n", "\n")
                }
            );
            set_part_text(&d.upgrade_info, &info_line);
            if view.state == UpgradeResult::Ok {
                let partner = d.upgrade.borrow().clone();
                let item = d.upgraded_item.borrow().clone();
                if let (Some(partner), Some(item)) = (partner, item)
                    && partner.install_upgrade(&item, &up_id)
                {
                    play_action_sound(this, "attach");
                    d.dirty.set(true);
                }
            }
            return;
        }
    }
    if is_part(sender, &d.properties) && message == msg::PROPERTY_CLICKED {
        on_property(this);
        return;
    }
    let cell = sender.filter(|s| try_data::<InventoryCellData>(*s).is_some());
    if let Some(cell) = cell {
        if part(&d.properties).is_some_and(|p| p.is_shown()) {
            return;
        }
        match message {
            msg::DRAG_DROP_ITEM_DB_CLICK => {
                if d.upgrade.borrow().is_some() {
                    *d.upgraded_item.borrow_mut() = cell_game_item(cell);
                    refresh_upgrade_panel(this);
                } else {
                    on_item_db_click(this, cell);
                }
            }
            msg::DRAG_DROP_ITEM_RBUTTON_CLICK => show_properties(this, cell),
            msg::DRAG_DROP_ITEM_SELECTED => {
                for l in &d.lists {
                    if let Some(l) = part(l) {
                        for c in l.all_items() {
                            c.ci().selected.set(c.is(cell));
                        }
                    }
                }
                if d.upgrade.borrow().is_some() {
                    *d.upgraded_item.borrow_mut() = cell_game_item(cell);
                    refresh_upgrade_panel(this);
                }
            }
            msg::DRAG_DROP_ITEM_FOCUSED_UPDATE => {
                let item = cell_game_item(cell);
                let changed = match (&item, &*d.focused.borrow()) {
                    (Some(a), Some(b)) => !same(a, b),
                    (None, None) => false,
                    _ => true,
                };
                if changed {
                    *d.focused.borrow_mut() = item;
                    d.focus_time.set(with_ui(|ui| ui.time_ms).unwrap_or(0));
                }
            }
            // An item's other events stop here.
            _ => {}
        }
        return;
    }
    window_send_message(this, sender, message, data_of);
}

pub fn actor_menu_show(this: &dyn Window, show: bool) {
    let d = menu(this);
    if show && !this.is_shown() {
        apply_mode(this);
        this.update_contents();
        play_action_sound(this, "open");
    } else if !show && this.is_shown() {
        if drag_item().is_some() {
            end_drag();
        }
        if let Some(properties) = part(&d.properties).filter(|p| p.is_shown()) {
            properties.hide_properties();
        }
        play_action_sound(this, "close");
    }
    dialog_show(this, show);
}

pub fn actor_menu_on_mouse_action(this: &dyn Window, x: f32, y: f32, mouse_action: i32) -> bool {
    let d = menu(this);
    // An item being dragged follows the mouse, and when let go, it lands on the
    // list under it.
    if let Some(dragged) = drag_item() {
        // The lists of this mode only (the trash and their list lie over each other).
        let candidates: Vec<Wnd> = d
            .lists
            .iter()
            .filter_map(part)
            .filter(|l| l.is_shown())
            .collect();
        update_drag(&candidates);
        if mouse_action == msg::WINDOW_LBUTTON_UP {
            let target = drag_target();
            let is_cell = try_data::<InventoryCellData>(&*dragged).is_some();
            end_drag();
            if let (true, Some(target)) = (is_cell, target) {
                on_item_drop(this, &dragged, &target);
            } else if is_cell
                && d.lists[TRASH_LIST].borrow().is_none()
                && !d.soc_layout.get()
                && d.search.borrow().is_none()
                && d.trade.borrow().is_none()
                && d.upgrade.borrow().is_none()
                && with_ui(|ui| ui.cursor.x < 295.0).unwrap_or(false)
                && let Some(item) = cell_game_item(&*dragged)
                && item.borrow().info.as_ref().is_some_and(|i| !i.quest_item)
            {
                drop_item(this, &item, false);
            }
        }
        return true;
    }
    if mouse_action == msg::WINDOW_MOUSE_MOVE {
        // The item under the cursor, for the description.
        let cursor = with_ui(|ui| ui.cursor).unwrap_or_default();
        let mut over = false;
        for l in d.lists.iter().filter_map(part) {
            if l.get_absolute_rect().contains_point(&cursor) {
                for c in l.all_items() {
                    if c.get_parent().is_some() && c.get_absolute_rect().contains_point(&cursor) {
                        over = true;
                    }
                }
            }
        }
        if !over {
            *d.focused.borrow_mut() = None;
        }
    }
    window_on_mouse_action(this, x, y, mouse_action)
}

pub fn actor_menu_on_keyboard_action(this: &dyn Window, dik: i32, keyboard_action: i32) -> bool {
    let d = menu(this);
    if let Some(properties) = part(&d.properties).filter(|p| p.is_shown()) {
        return properties.on_keyboard_action(dik, keyboard_action);
    }
    // The inventory key or Escape closes it (`CUIActorMenu::OnKeyboardAction`).
    if keyboard_action == msg::WINDOW_KEY_PRESSED
        && (dik == key_code_from_name("kESCAPE")
            || (d.inventory_key.get() != 0 && dik == d.inventory_key.get()))
    {
        this.hide_dialog();
        return true;
    }
    dialog_on_keyboard_action(this, dik, keyboard_action)
}

pub fn actor_menu_update(this: &dyn Window) {
    let d = menu(this);
    if d.dirty.get() {
        this.update_contents();
    } else {
        update_info(this);
    }
    // The slots light up for an item dragged that can go in them.
    let actor = d.actor.borrow().clone();
    let info = drag_item()
        .and_then(|dragged| cell_game_item(&*dragged))
        .and_then(|item| item.borrow().info.clone());
    let fits = |id: usize| {
        let (Some(info), Some(actor)) = (&info, &actor) else {
            return false;
        };
        match id {
            PISTOL_LIST => info.slot == INV_SLOT_2,
            AUTOMATIC_LIST => info.slot == INV_SLOT_3,
            OUTFIT_LIST => info.slot == OUTFIT_SLOT,
            HELMET_LIST => info.slot == HELMET_SLOT,
            DETECTOR_LIST => info.slot == DETECTOR_SLOT,
            BELT_LIST => info.belt && actor.borrow().inventory.belt_width() > 0,
            QUICK_LIST => info.kind == ItemKind::Eatable,
            _ => false,
        }
    };
    for (i, l) in d.lists.iter().enumerate() {
        if let Some(l) = part(l) {
            let highlighter = l.ddl().highlighter.borrow().clone();
            if let Some(highlighter) = highlighter {
                highlighter.show(fits(i));
            }
        }
    }
    window_update(this);

    // The description, once the mouse rested on an item.
    if let Some(item_info) = part(&d.item_info) {
        let focused = d.focused.borrow().clone();
        let clock = with_ui(|ui| (ui.time_ms, ui.cursor));
        let shown = match (&focused, &actor, clock) {
            (Some(focused), Some(actor), Some((time, _))) => {
                drag_item().is_none()
                    && !part(&d.properties).is_some_and(|p| p.is_shown())
                    && time.wrapping_sub(d.focus_time.get())
                        > f32_to_u32(data::<ItemInfoData>(&*item_info).delay_ms.get())
                    && (partner_has(d, focused) || actor_has(actor, focused))
            }
            _ => false,
        };
        if shown && !item_info.is_shown() {
            let cursor = clock.map_or_else(Vec2::default, |c| c.1);
            item_info.set_info_item(focused.as_ref());
            // Next to the cursor, inside the screen (`fit_in_rect`).
            let mut pos = Vec2::new(cursor.x + 20.0, cursor.y + 20.0);
            if pos.x + item_info.get_width() > BASE_WIDTH {
                pos.x = cursor.x - item_info.get_width() - 10.0;
            }
            if pos.y + item_info.get_height() > BASE_HEIGHT {
                pos.y = max_f32(0.0, BASE_HEIGHT - item_info.get_height());
            }
            item_info.set_wnd_pos(pos);
            item_info.show(true);
        } else if !shown && item_info.is_shown() {
            item_info.show(false);
        }
    }
}

pub fn actor_menu_draw(this: &dyn Window) {
    window_draw(this);
    draw_drag_item();
    if let Some(item_info) = part(&menu(this).item_info).filter(|i| i.is_shown()) {
        item_info.draw();
    }
}

window_type! {
    /// `CUIActorMenu`: the inventory window, or with a partner, the search window
    /// or the trade window (`mmInventory`, `mmDeadBodySearch` and `mmTrade`).
    pub struct ActorMenu { dlg: DialogWndData, am: ActorMenuData }
    show => actor_menu_show,
    update => actor_menu_update,
    draw => actor_menu_draw,
    on_mouse_action => actor_menu_on_mouse_action,
    on_keyboard_action => actor_menu_on_keyboard_action,
    send_message => actor_menu_send_message,
    on_destroy => actor_menu_on_destroy,
}

impl ActorMenu {
    pub fn new() -> Rc<ActorMenu> {
        let wnd = make(ActorMenu {
            base: WindowBase::new("CUIActorMenu"),
            dlg: DialogWndData::default(),
            am: ActorMenuData::default(),
        });
        dialog_construct(&*wnd);
        wnd
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::actor::Actor;
    use crate::game::items::ItemCatalogue;
    use crate::ini::NoFiles;
    use crate::ui::core::{Context, FileSystem, UiRef, load_ui};

    /// What a body or a trader holds, moved as a game's host would move it.
    struct Held {
        actor: ActorRef,
        catalogue: Rc<ItemCatalogue>,
        held: RefCell<Vec<ItemRef>>,
        takes: Cell<bool>,
        money: Cell<i32>,
        deals: Cell<i32>,
    }

    impl Held {
        fn new(actor: &ActorRef, catalogue: &Rc<ItemCatalogue>) -> Rc<Held> {
            Rc::new(Held {
                actor: actor.clone(),
                catalogue: catalogue.clone(),
                held: RefCell::new(Vec::new()),
                takes: Cell::new(true),
                money: Cell::new(500),
                deals: Cell::new(0),
            })
        }

        fn hold(&self, section: &str) {
            let info = self.catalogue.get(section);
            let ammo = info.as_ref().map_or(0, |info| {
                if info.kind == ItemKind::Ammo {
                    info.box_size
                } else {
                    0
                }
            });
            let id = 9000 + self.held.borrow().len() as u32 + self.deals.get() as u32 * 100;
            self.held.borrow_mut().push(Rc::new(RefCell::new(Item {
                id,
                section: section.to_string(),
                info,
                ammo,
                ..Item::default()
            })));
        }

        fn release(&self, item: &ItemRef) {
            let found = self.held.borrow().iter().position(|i| same(i, item));
            if let Some(found) = found {
                let section = item.borrow().section.clone();
                self.actor.borrow_mut().inventory.add(&section, false);
                self.held.borrow_mut().remove(found);
            }
        }

        fn sections(&self) -> Vec<String> {
            self.held
                .borrow()
                .iter()
                .map(|i| i.borrow().section.clone())
                .collect()
        }
    }

    impl SearchPartner for Held {
        fn name(&self) -> String {
            "Spartacus".to_string()
        }
        fn community(&self) -> String {
            String::new()
        }
        fn icon(&self) -> String {
            String::new()
        }
        fn person(&self) -> bool {
            true
        }
        fn items(&self) -> Vec<ItemRef> {
            self.held.borrow().clone()
        }
        fn take(&self, item: &ItemRef) {
            self.release(item);
        }
        fn give(&self, item: &ItemRef) -> bool {
            if !self.takes.get() {
                return false;
            }
            let section = item.borrow().section.clone();
            self.hold(&section);
            self.actor.borrow_mut().inventory.remove(item);
            true
        }
    }

    /// A trader who pays half an item's cost, asks twice it, and doesn't buy bread.
    impl TradePartner for Held {
        fn name(&self) -> String {
            "Sidorovich".to_string()
        }
        fn community(&self) -> String {
            String::new()
        }
        fn icon(&self) -> String {
            String::new()
        }
        fn items(&self) -> Vec<ItemRef> {
            self.held.borrow().clone()
        }
        fn money(&self) -> i32 {
            self.money.get()
        }
        fn price(&self, item: &ItemRef, they_buy: bool) -> i32 {
            let cost = item.borrow().cost();
            f32_to_i32(if they_buy { cost * 0.5 } else { cost * 2.0 })
        }
        fn buys(&self, item: &ItemRef) -> bool {
            item.borrow().section != "bread"
        }
        fn weight(&self) -> f32 {
            1.0
        }
        fn max_weight(&self) -> f32 {
            100.0
        }
        fn perform(
            &self,
            from_actor: &[ItemRef],
            to_actor: &[ItemRef],
            actor_gets: i32,
            actor_pays: i32,
        ) {
            self.deals.set(self.deals.get() + 1);
            for i in from_actor {
                let section = i.borrow().section.clone();
                self.hold(&section);
                self.actor.borrow_mut().inventory.remove(i);
            }
            for i in to_actor {
                self.release(i);
            }
            self.actor.borrow_mut().money += actor_gets - actor_pays;
            self.money.set(self.money.get() - (actor_gets - actor_pays));
        }
    }

    fn set_up(layout: &'static str, ltx: &str) -> (UiRef, Rc<ItemCatalogue>, ActorRef) {
        let fs = FileSystem {
            read: Rc::new(move |path: &str| {
                (path == "configs/ui/actor_menu.xml").then(|| layout.to_string())
            }),
            list: Rc::new(|_, _| Vec::new()),
        };
        let ctx = Context::new_shared();
        load_ui(&ctx, &fs, 1024.0, 768.0);
        let catalogue = Rc::new(ItemCatalogue::new(Some(Rc::new(Ini::parse(
            ltx, "", &NoFiles,
        )))));
        let actor: ActorRef = Rc::new(RefCell::new(Actor::default()));
        actor.borrow_mut().new_game(&catalogue, None);
        (ctx, catalogue, actor)
    }

    /// Clicks as the mouse sends it, a frame after it moved there, with the second
    /// as a double click.
    fn click(ctx: &UiRef, menu: &Wnd, x: f32, y: f32, twice: bool) {
        ctx.borrow_mut().cursor = Vec2::new(x, y);
        menu.update();
        menu.on_mouse_action(x, y, msg::WINDOW_MOUSE_MOVE);
        menu.on_mouse_action(x, y, msg::WINDOW_LBUTTON_DOWN);
        menu.on_mouse_action(x, y, msg::WINDOW_LBUTTON_UP);
        if twice {
            menu.on_mouse_action(x, y, msg::WINDOW_LBUTTON_DB_CLICK);
            menu.on_mouse_action(x, y, msg::WINDOW_LBUTTON_UP);
        }
        menu.update();
    }

    const LIST: &str = " cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/>";

    #[test]
    fn a_body_is_searched() {
        // The search window (`CUIActorMenu`'s dead body search mode), on a layout of
        // its own.
        let layout: &'static str = format!(
            "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/><left_background x=\"0\" y=\"0\" width=\"330\" height=\"768\"/>\
                 <partner_ch_info x=\"11\" y=\"10\" width=\"321\" height=\"89\"><name_static x=\"10\" y=\"18\" width=\"140\" height=\"16\"/>\
                 <icon x=\"197\" y=\"1\" width=\"123\" height=\"87\"><deadbody r=\"255\" g=\"160\" b=\"160\" a=\"205\"/></icon></partner_ch_info>\
                 <partner_weight x=\"300\" y=\"738\" width=\"45\" height=\"14\"/>\
                 <dragdrop_trash x=\"0\" y=\"0\" width=\"340\" height=\"768\" cell_width=\"340\" cell_height=\"768\" rows_num=\"1\" cols_num=\"1\"/>\
                 <dragdrop_bag x=\"702\" y=\"119\" width=\"306\" height=\"574\" rows_num=\"14\"{LIST}\
                 <dragdrop_deadbody_bag x=\"20\" y=\"119\" width=\"306\" height=\"574\" rows_num=\"14\"{LIST}\
                 <takeall_button x=\"16\" y=\"695\" width=\"312\" height=\"24\"/><exit_button x=\"353\" y=\"736\" width=\"320\" height=\"24\"/></w>"
        )
        .leak();
        let (ctx, catalogue, actor) = set_up(
            layout,
            "[inventory]\nmax_belt = 5\n[actor]\nmoney = 0\n[ammo_9x18]\nclass = AMMO_S\ninv_grid_x = 11\ninv_grid_y = 12\nbox_size = 50\ninv_weight = 0.2\n\
             [quest_papers]\nclass = II_DOC\ninv_grid_x = 1\ninv_grid_y = 1\nquest_item = true\ninv_weight = 0.1\n[medkit]\nclass = S_FOOD\ninv_grid_x = 6\ninv_grid_y = 14\nportions = 1\ninv_weight = 0.3\n",
        );
        let body = Held::new(&actor, &catalogue);
        body.hold("ammo_9x18");
        body.hold("medkit");
        let holder = Rc::new(DialogHolder::default());
        let menu: Wnd = ActorMenu::new();
        assert!(menu.init_actor_menu(), "the actor menu's layout loads");
        menu.set_menu_actor(Some(actor.clone()));
        let count = || actor.borrow().inventory.count();
        let has = |section: &str| actor.borrow().inventory.find_section(section).is_some();
        let before = count();
        menu.set_search(Some(body.clone()));
        holder.start_dialog(&menu, true);
        menu.update();
        let d = menu.am();
        assert!(
            menu.search_partner().is_some()
                && part(&d.lists[DEAD_BODY_LIST]).unwrap().is_shown()
                && part(&d.take_all_button).unwrap().is_shown()
                && !part(&d.lists[TRASH_LIST]).unwrap().is_shown()
        );
        assert!(
            part(&d.partner_name).unwrap().get_text() == "Spartacus"
                && part(&d.partner_icon).unwrap().get_texture_color() == 0xCDFF_A0A0,
            "a dead person's name, the portrait tinted"
        );
        // Their list: the box of rounds first (by section), then the medkit. A double
        // click takes one.
        click(&ctx, &menu, 40.0, 139.0, true);
        assert!(
            body.sections() == ["medkit"] && count() == before + 1 && has("ammo_9x18"),
            "a double click on their thing takes it"
        );
        // The actor's backpack: a double click gives it back.
        click(&ctx, &menu, 722.0, 139.0, true);
        assert!(
            body.held.borrow().len() == 2 && count() == before && !has("ammo_9x18"),
            "a double click in the backpack gives it to them"
        );
        // A quest item stays with the actor (`ToDeadBodyBag`).
        actor.borrow_mut().inventory.add("quest_papers", false);
        menu.update_contents();
        click(&ctx, &menu, 722.0, 139.0, true);
        assert!(
            body.held.borrow().len() == 2 && has("quest_papers"),
            "a quest item can't be given"
        );
        // Take all.
        click(&ctx, &menu, 172.0, 707.0, false);
        assert!(
            body.held.borrow().is_empty() && has("ammo_9x18") && has("medkit"),
            "Take all takes everything"
        );
        // Someone who takes nothing.
        body.takes.set(false);
        let carried = count();
        click(&ctx, &menu, 722.0, 139.0, true);
        assert!(
            body.held.borrow().is_empty() && count() == carried,
            "nothing goes to someone who takes nothing"
        );
        // Two events of one frame on one cell: the second finds its item gone, and
        // leaves it.
        body.takes.set(true);
        ctx.borrow_mut().cursor = Vec2::new(722.0, 139.0);
        menu.update();
        menu.on_mouse_action(722.0, 139.0, msg::WINDOW_LBUTTON_DB_CLICK);
        menu.on_mouse_action(722.0, 139.0, msg::WINDOW_LBUTTON_DB_CLICK);
        assert!(
            body.held.borrow().len() == 1 && count() == carried - 1,
            "an item is given once"
        );
        menu.set_search(None);
        menu.update();
        assert!(
            menu.search_partner().is_none()
                && !part(&d.lists[DEAD_BODY_LIST]).unwrap().is_shown()
                && part(&d.lists[TRASH_LIST]).unwrap().is_shown(),
            "without a partner it is the inventory"
        );
        // The inventory: food is eaten by a double click.
        let medkits = || {
            actor
                .borrow()
                .inventory
                .all()
                .iter()
                .filter(|i| i.borrow().section == "medkit")
                .count()
        };
        let (carried, eaten) = (count(), medkits());
        let at = part(&d.lists[BAG_LIST])
            .unwrap()
            .all_items()
            .into_iter()
            .find(|c| cell_game_item(&**c).is_some_and(|i| i.borrow().section == "medkit"))
            .unwrap()
            .get_absolute_rect();
        click(&ctx, &menu, at.x1 + 5.0, at.y1 + 5.0, true);
        assert!(
            count() == carried - 1 && medkits() == eaten - 1,
            "a medkit used is gone"
        );
        menu.on_keyboard_action(key_code_from_name("kESCAPE"), msg::WINDOW_KEY_PRESSED);
        assert!(
            !menu.is_shown() && holder.open_count() == 0,
            "Escape closes it"
        );
        window_destroy(&*menu);
    }

    #[test]
    fn a_trader_buys_and_sells() {
        // The trade window (`CUIActorMenu`'s trade mode), on a layout of its own.
        let layout: &'static str = format!(
                "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/><partner_money_static x=\"66\" y=\"75\" width=\"130\" height=\"22\"/>\
                 <left_delimiter x=\"0\" y=\"226\" width=\"341\" height=\"163\"><trade_price x=\"207\" y=\"74\" width=\"16\" height=\"16\"/><trade_weight_max x=\"257\" y=\"74\" width=\"50\" height=\"16\"/></left_delimiter>\
                 <right_delimiter x=\"683\" y=\"226\" width=\"341\" height=\"163\"><trade_price x=\"207\" y=\"74\" width=\"50\" height=\"16\"/><trade_weight_max x=\"257\" y=\"74\" width=\"50\" height=\"16\"/></right_delimiter>\
                 <dragdrop_bag x=\"702\" y=\"119\" width=\"306\" height=\"574\" rows_num=\"14\"{LIST}\
                 <dragdrop_actor_trade x=\"703\" y=\"114\" width=\"306\" height=\"164\" rows_num=\"4\"{LIST}\
                 <dragdrop_actor_trade_bag x=\"703\" y=\"340\" width=\"306\" height=\"369\" rows_num=\"9\"{LIST}\
                 <dragdrop_partner_trade x=\"21\" y=\"114\" width=\"306\" height=\"164\" rows_num=\"4\"{LIST}\
                 <dragdrop_partner_bag x=\"21\" y=\"340\" width=\"306\" height=\"369\" rows_num=\"9\"{LIST}\
                 <trade_buy_button x=\"14\" y=\"295\" width=\"134\" height=\"26\"/><trade_sell_button x=\"697\" y=\"295\" width=\"134\" height=\"26\"/>\
                 <exit_button x=\"353\" y=\"736\" width=\"320\" height=\"24\"/></w>"
            )
            .leak();
        let (ctx, catalogue, actor) = set_up(
            layout,
            "[inventory]\nmax_belt = 5\n[actor]\nmoney = 0\n[ammo_9x18]\nclass = AMMO_S\ninv_grid_x = 11\ninv_grid_y = 12\nbox_size = 50\ninv_weight = 0.2\ncost = 60\n\
             [bread]\nclass = S_FOOD\ninv_grid_x = 4\ninv_grid_y = 14\nportions = 1\ninv_weight = 0.3\ncost = 20\n[medkit]\nclass = S_FOOD\ninv_grid_x = 6\ninv_grid_y = 14\nportions = 1\ninv_weight = 0.3\ncost = 100\n",
        );
        {
            let mut actor = actor.borrow_mut();
            actor.money = 100;
            actor.inventory.add("bread", false);
            actor.inventory.add("medkit", false);
        }
        // A trader with a box of rounds and 500 to spend.
        let trader = Held::new(&actor, &catalogue);
        trader.hold("ammo_9x18");
        let holder = Rc::new(DialogHolder::default());
        let menu: Wnd = ActorMenu::new();
        assert!(menu.init_actor_menu());
        menu.set_menu_actor(Some(actor.clone()));
        menu.set_trade(Some(trader.clone()));
        let message = Rc::new(RefCell::new(String::new()));
        let told = message.clone();
        *menu.am().show_message.borrow_mut() = Some(Rc::new(move |text: &str, _: &str| {
            *told.borrow_mut() = text.to_string()
        }));
        holder.start_dialog(&menu, true);
        menu.update();
        let d = menu.am();
        let has = |section: &str| actor.borrow().inventory.find_section(section).is_some();
        let money = || actor.borrow().money;
        assert!(
            menu.trade_partner().is_some()
                && part(&d.lists[PARTNER_BAG_LIST]).unwrap().is_shown()
                && !part(&d.lists[BAG_LIST]).unwrap().is_shown(),
            "the trade opens"
        );
        assert_eq!(part(&d.partner_money).unwrap().get_text(), "500 RU");
        // Their box of rounds onto the table: 120 asked, and the actor has 100.
        click(&ctx, &menu, 41.0, 360.0, true);
        assert_eq!(part(&d.partner_bar.price).unwrap().get_text(), "120 RU");
        click(&ctx, &menu, 80.0, 308.0, false);
        assert!(
            trader.deals.get() == 0
                && *message.borrow() == "not_enough_money_actor"
                && money() == 100,
            "no deal without the money, and it says so"
        );
        // The actor's bread isn't bought, and the medkit is, for 50.
        click(&ctx, &menu, 723.0, 360.0, true);
        click(&ctx, &menu, 760.0, 308.0, false);
        assert_eq!(
            trader.deals.get(),
            0,
            "what they don't buy doesn't go onto the table"
        );
        click(&ctx, &menu, 764.0, 360.0, true);
        click(&ctx, &menu, 760.0, 308.0, false);
        assert!(
            trader.deals.get() == 1
                && money() == 150
                && trader.money.get() == 450
                && !has("medkit")
                && has("bread"),
            "Sell sells what's on the actor's side of the table"
        );
        // The rounds are still on the table, and now there's the money.
        click(&ctx, &menu, 80.0, 308.0, false);
        assert!(
            trader.deals.get() == 2
                && money() == 30
                && trader.money.get() == 570
                && has("ammo_9x18")
                && trader.sections() == ["medkit"],
            "Buy buys what's on their side"
        );
        // Onto the table and back off it.
        click(&ctx, &menu, 41.0, 360.0, true);
        click(&ctx, &menu, 41.0, 134.0, true);
        click(&ctx, &menu, 80.0, 308.0, false);
        assert_eq!(
            trader.deals.get(),
            2,
            "a thing taken back off the table isn't bought"
        );
        menu.hide_dialog();
        window_destroy(&*menu);
    }

    #[test]
    fn the_right_click_menu_moves_and_drops() {
        let layout: &'static str = "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/>\
             <dragdrop_pistol x=\"360\" y=\"120\" width=\"90\" height=\"50\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"1\"/>\
             <dragdrop_bag x=\"702\" y=\"119\" width=\"306\" height=\"574\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"14\" unlimited=\"1\" group_similar=\"1\"/>\
             <dragdrop_trash x=\"0\" y=\"0\" width=\"340\" height=\"768\" cell_width=\"340\" cell_height=\"768\" rows_num=\"1\" cols_num=\"1\"/>\
             <action_sounds><snd_item_to_slot>interface\\inv_slot</snd_item_to_slot><snd_drop_item>interface\\inv_drop</snd_drop_item></action_sounds></w>";
        let (ctx, _catalogue, actor) = set_up(
            layout,
            "[inventory]\nmax_belt = 5\n[actor]\nmoney = 0\n[gun]\nclass = WP_PM\ninv_grid_x = 6\ninv_grid_width = 2\nslot = 1\nammo_mag_size = 8\n",
        );
        let gun = actor.borrow_mut().inventory.add("gun", false).unwrap();
        gun.borrow_mut().ammo = 0;
        let holder = Rc::new(DialogHolder::default());
        let menu: Wnd = ActorMenu::new();
        assert!(menu.init_actor_menu());
        menu.set_menu_actor(Some(actor.clone()));
        let sounds = Rc::new(RefCell::new(Vec::<String>::new()));
        let played = sounds.clone();
        *menu.am().play_sound.borrow_mut() = Some(Rc::new(move |sound: &str| {
            played.borrow_mut().push(sound.to_string())
        }));
        let dropped = Rc::new(RefCell::new(Vec::<String>::new()));
        let drops = dropped.clone();
        *menu.am().on_drop.borrow_mut() = Some(Rc::new(move |item: &Item| {
            drops.borrow_mut().push(item.section.clone())
        }));
        holder.start_dialog(&menu, true);
        menu.update();
        let d = menu.am();
        let properties = part(&d.properties).unwrap();
        // A right click on the gun in the backpack: to its slot, or dropped.
        ctx.borrow_mut().cursor = Vec2::new(722.0, 139.0);
        menu.update();
        menu.on_mouse_action(722.0, 139.0, msg::WINDOW_MOUSE_MOVE);
        menu.on_mouse_action(722.0, 139.0, msg::WINDOW_RBUTTON_DOWN);
        assert!(
            properties.is_shown()
                && properties
                    .props()
                    .items
                    .borrow()
                    .iter()
                    .map(|e| e.tag)
                    .collect::<Vec<_>>()
                    == [msg::INVENTORY_TO_SLOT_ACTION, msg::INVENTORY_DROP_ACTION]
        );
        let r = properties.get_absolute_rect();
        click(&ctx, &menu, r.x1 + 25.0, r.y1 + 15.0, false);
        assert!(
            !properties.is_shown()
                && gun.borrow().place == Place::Slot
                && *sounds.borrow() == ["interface\\inv_slot"],
            "the first line puts it in its slot"
        );
        assert_eq!(part(&d.lists[PISTOL_LIST]).unwrap().items_count(), 1);
        // Dragged from the slot onto the side: dropped.
        ctx.borrow_mut().cursor = Vec2::new(365.0, 125.0);
        menu.update();
        menu.on_mouse_action(365.0, 125.0, msg::WINDOW_MOUSE_MOVE);
        ctx.borrow_mut().mouse_down[0] = true;
        menu.on_mouse_action(365.0, 125.0, msg::WINDOW_LBUTTON_DOWN);
        ctx.borrow_mut().cursor = Vec2::new(200.0, 300.0);
        menu.on_mouse_action(200.0, 300.0, msg::WINDOW_MOUSE_MOVE);
        menu.update();
        ctx.borrow_mut().cursor = Vec2::new(100.0, 400.0);
        menu.on_mouse_action(100.0, 400.0, msg::WINDOW_MOUSE_MOVE);
        ctx.borrow_mut().mouse_down[0] = false;
        menu.on_mouse_action(100.0, 400.0, msg::WINDOW_LBUTTON_UP);
        menu.update();
        assert!(
            actor.borrow().inventory.count() == 0
                && *dropped.borrow() == ["gun"]
                && sounds.borrow().last().unwrap() == "interface\\inv_drop",
            "let go over the side, it is dropped"
        );
        window_destroy(&*menu);
    }
}
