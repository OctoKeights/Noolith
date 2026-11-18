//! The PDA. The port of `Converter/NoolithData/src/Ui/UiPda.cpp` (OpenXRay
//! xrGame/ui/UIPdaWnd, UITaskWnd, UIMapWnd with UIGlobalMap and UILevelMap,
//! UIRankingWnd and UILogsWnd, and Call of Pripyat's pda*.xml): its frame,
//! clock and three tabs.
//!
//! The tasks tab is the map: the Zone's global map with each level's own map on
//! it (game_maps_single.ltx, the levels' level.ltx) and where the actor is,
//! panned by dragging and zoomed with the wheel and the navigation buttons. The
//! ranking tab shows the actor (name, portrait, money), and the logs tab the
//! news (none yet).

use crate::cpp::{clamp_f32, max_f32};
use crate::game::actor::ActorRef;
use crate::ini::Ini;
use crate::text::{atof, strtof};
use crate::ui::controls::*;
use crate::ui::core::{Color, DrawQuad, Rect, Vec2, WHITE, with_ui};
use crate::ui::dialog::*;
use crate::ui::input::key_code_from_name;
use crate::ui::window::*;
use crate::ui::xml::XmlReader;
use crate::ui::xml_init::{self, XmlScope};
use crate::window_type;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

fn translate(id: &str) -> String {
    with_ui(|ui| ui.strings.translate(id)).unwrap_or_else(|| id.to_string())
}

/// Makes a page's background: a frame (`CUIFrameWindow`) when its texture has
/// the nine pieces, or else a static.
fn create_background(xml: &XmlReader, path: &str, parent: &dyn Window) -> Option<Wnd> {
    let texture = xml.read(&format!("{}:texture", path), 0, "");
    if !texture.is_empty()
        && with_ui(|ui| ui.textures.find(&format!("{}_back", texture)).is_some()).unwrap_or(false)
    {
        return xml_init::create_frame_window(xml, path, Some(parent));
    }
    xml_init::create_static(xml, path, Some(parent), 0)
}

/// Reads four numbers with anything that isn't part of a number between them
/// ("0, 0, 1024, 768").
fn parse_rect(s: &str, def: Rect) -> Rect {
    let mut v = [0.0f32; 4];
    let mut p = s;
    for (i, value) in v.iter_mut().enumerate() {
        if i > 0 {
            let skipped = p.trim_start_matches(|c: char| !"0123456789.-".contains(c));
            if skipped.len() == p.len() {
                return def;
            }
            p = skipped;
        }
        let (number, length) = strtof(p);
        if length == 0 {
            return def;
        }
        *value = number;
        p = &p[length..];
    }
    Rect::new(v[0], v[1], v[2], v[3])
}

/// date_time.cpp's `split_time`: the game's clock in ms since 1 January of year
/// 1, as (year, month, day, hour, minute).
fn split_time(t: u64) -> (i32, i32, i32, i32, i32) {
    const MS_PER_DAY: u64 = 24 * 3600 * 1000;
    let mut days = t / MS_PER_DAY;
    let rest = t % MS_PER_DAY;
    let hour = (rest / 3_600_000) as i32;
    let minute = ((rest / 60_000) % 60) as i32;
    // Days to a Gregorian date (from 1 January of year 1).
    let leap = |y: i32| (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let mut year = 1;
    loop {
        let len = if leap(year) { 366 } else { 365 };
        if days < len {
            break;
        }
        days -= len;
        year += 1;
    }
    const MONTH: [u64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 1;
    for (m, days_in) in MONTH.iter().enumerate() {
        let len = days_in + u64::from(m == 1 && leap(year));
        if days < len {
            break;
        }
        days -= len;
        month += 1;
    }
    (year, month, days as i32 + 1, hour, minute)
}

// ---- MapWnd ----

/// A location on the map (`CMapLocation`): an object's place on its level,
/// shown by its type's level-map spot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapSpot {
    /// Such as "storyline_task_location". map_spots.xml tells how it looks.
    pub kind: String,
    /// Such as "zaton".
    pub level: String,
    pub x: f32,
    pub z: f32,
    pub hint: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelMap {
    /// Such as "zaton".
    pub name: String,
    /// Such as "map\map_zaton".
    pub texture: String,
    /// The level's x and z (metres) the texture covers.
    pub bound: Rect,
    /// Where it sits on the global map (global map units).
    pub global: Rect,
}

/// A location type's look on the level map (map_spots.xml: <type><level_map
/// spot="..."/>, then that spot).
#[derive(Clone)]
struct SpotLook {
    texture: String,
    size: Vec2,
    color: Color,
    known: bool,
}

/// `CUIMapWnd`'s data.
pub struct MapWndData {
    actor: RefCell<Option<ActorRef>>,
    /// `level_frame`: where the map shows.
    frame: RefCell<Option<Wnd>>,
    global_texture: RefCell<String>,
    global_bound: Cell<Rect>,
    max_zoom: Cell<f32>,
    /// Screen units per global map unit.
    zoom: Cell<f32>,
    /// The global map point at the frame's top left.
    origin: Cell<Vec2>,
    levels: RefCell<Vec<LevelMap>>,
    actor_texture: RefCell<String>,
    arrow_texture: RefCell<String>,
    actor_size: Cell<Vec2>,
    arrow_size: Cell<Vec2>,
    move_step: Cell<f32>,
    dragging: Cell<bool>,
    drag_from: Cell<Vec2>,
    spots: RefCell<Vec<MapSpot>>,
    looks: RefCell<BTreeMap<String, SpotLook>>,
    /// map_spots.xml, kept for the looks.
    spots_xml: RefCell<Option<Rc<XmlReader>>>,
}

impl Default for MapWndData {
    fn default() -> MapWndData {
        MapWndData {
            actor: RefCell::new(None),
            frame: RefCell::new(None),
            global_texture: RefCell::new("ui\\ui_global_map".to_string()),
            global_bound: Cell::new(Rect::new(0.0, 0.0, 1024.0, 1024.0)),
            max_zoom: Cell::new(6.0),
            zoom: Cell::new(1.0),
            origin: Cell::new(Vec2::default()),
            levels: RefCell::new(Vec::new()),
            actor_texture: RefCell::new("ui_icons_newPDA_man".to_string()),
            arrow_texture: RefCell::new("ui_icons_newPDA_manArrow".to_string()),
            actor_size: Cell::new(Vec2::new(26.0, 26.0)),
            arrow_size: Cell::new(Vec2::new(49.0, 49.0)),
            move_step: Cell::new(11.0),
            dragging: Cell::new(false),
            drag_from: Cell::new(Vec2::default()),
            spots: RefCell::new(Vec::new()),
            looks: RefCell::new(BTreeMap::new()),
            spots_xml: RefCell::new(None),
        }
    }
}

fn frame_abs(this: &dyn Window) -> Rect {
    let frame = data::<MapWndData>(this).frame.borrow().clone();
    frame.map_or_else(
        || this.get_absolute_rect(),
        |frame| frame.get_absolute_rect(),
    )
}

/// Turns a global map point into the screen's (UI units).
fn to_screen(d: &MapWndData, f: &Rect, gx: f32, gy: f32) -> Vec2 {
    let (origin, zoom) = (d.origin.get(), d.zoom.get());
    Vec2::new(f.x1 + (gx - origin.x) * zoom, f.y1 + (gy - origin.y) * zoom)
}

fn clamp(this: &dyn Window) {
    let d = data::<MapWndData>(this);
    let f = frame_abs(this);
    let bound = d.global_bound.get();
    // `CUIGlobalMap`: never smaller than the frame.
    let min_zoom = max_f32(
        f.width() / max_f32(1.0, bound.width()),
        f.height() / max_f32(1.0, bound.height()),
    );
    d.zoom.set(clamp_f32(
        d.zoom.get(),
        min_zoom,
        max_f32(min_zoom, d.max_zoom.get()),
    ));
    let (view_w, view_h) = (f.width() / d.zoom.get(), f.height() / d.zoom.get());
    let mut origin = d.origin.get();
    origin.x = clamp_f32(origin.x, bound.x1, max_f32(bound.x1, bound.x2 - view_w));
    origin.y = clamp_f32(origin.y, bound.y1, max_f32(bound.y1, bound.y2 - view_h));
    d.origin.set(origin);
}

fn look_of(d: &MapWndData, kind: &str) -> SpotLook {
    if let Some(found) = d.looks.borrow().get(kind) {
        return found.clone();
    }
    let mut look = SpotLook {
        texture: String::new(),
        size: Vec2::new(19.0, 19.0),
        color: 0xFFFF_FFFF,
        known: false,
    };
    let xml = d.spots_xml.borrow().clone();
    if let Some(xml) = xml.filter(|_| !kind.is_empty()) {
        // `CMapLocation::LoadSpot`: the type's `level_map` names the spot to draw.
        let spot_name = xml.read_attrib(&format!("{}:level_map", kind), 0, "spot", "");
        let spot = if spot_name.is_empty() {
            None
        } else {
            xml.navigate_to_node(&spot_name, 0)
        };
        if spot.is_some() {
            look.size = Vec2::new(
                xml.read_attrib_flt_of(spot, "width", 19.0),
                xml.read_attrib_flt_of(spot, "height", 19.0),
            );
            look.texture = xml.read(&format!("{}:texture", spot_name), 0, "");
            let texture = xml.navigate_to_node(&format!("{}:texture", spot_name), 0);
            if texture.is_some() {
                let part = |name: &str| (xml.read_attrib_int_of(texture, name, 255) & 255) as Color;
                look.color = (part("a") << 24) | (part("r") << 16) | (part("g") << 8) | part("b");
            }
            look.known = !look.texture.is_empty();
        }
    }
    d.looks.borrow_mut().insert(kind.to_string(), look.clone());
    look
}

/// `CUIMapWnd`'s methods that are not virtual.
pub trait MapWndExt: Window {
    fn map(&self) -> &MapWndData {
        data::<MapWndData>(self.as_window())
    }

    /// Builds it from pda_tasks.xml's `map_wnd`, with the maps from game.ltx's
    /// [global_map] and [level_maps_single], and the levels' level.ltx.
    fn init_map(&self, xml: &XmlReader, path: &str) -> bool {
        let this = self.as_window();
        let d = self.map();
        let Some(node) = xml.navigate_to_node(path, 0) else {
            return false;
        };
        let Some(fs) = with_ui(|ui| ui.fs.clone()) else {
            return false;
        };
        d.move_step
            .set(xml.read_attrib_flt_of(Some(node), "map_move_step", 11.0));
        {
            let _scope = XmlScope::new(xml, Some(node));
            xml_init::init_window(xml, "main_wnd", 0, this, true);
            // The frame's background (main_wnd's own auto statics) draws under the map.
            *d.frame.borrow_mut() = xml_init::create_window(xml, "level_frame", Some(this));
            if let Some(map_frame) = xml_init::create_window(xml, "main_map_frame", Some(this)) {
                // Over the map.
                map_frame.set_custom_draw(true);
            }
        }

        // The maps: game.ltx's [global_map] and [level_maps_single], and each level's
        // level.ltx [level_map].
        let game = Ini::load("configs/game.ltx", &fs);
        if let Some(t) = game.read_string("global_map", "texture") {
            *d.global_texture.borrow_mut() = t.to_string();
        }
        if let Some(b) = game.read_string("global_map", "bound_rect") {
            d.global_bound.set(parse_rect(b, d.global_bound.get()));
        }
        if let Some(z) = game.read_string("global_map", "max_zoom") {
            d.max_zoom.set(atof(z) as f32);
        }
        if let Some(s) = game.find_section("level_maps_single") {
            for line in &s.data {
                let Some(g) = game.read_string(&line.name, "global_rect") else {
                    continue;
                };
                let global = parse_rect(g, Rect::default());
                let level_ltx = Ini::load(&format!("levels/{}/level.ltx", line.name), &fs);
                let (Some(texture), Some(bound)) = (
                    level_ltx.read_string("level_map", "texture"),
                    level_ltx.read_string("level_map", "bound_rect"),
                ) else {
                    continue;
                };
                d.levels.borrow_mut().push(LevelMap {
                    name: line.name.clone(),
                    texture: texture.to_string(),
                    bound: parse_rect(bound, Rect::default()),
                    global,
                });
            }
        }

        // map_spots.xml: the actor's spots. The other locations' looks are read from it
        // as they come.
        let mut spots = XmlReader::new();
        if !with_ui(|ui| ui.load_xml(&mut spots, "map_spots.xml", "ui")).unwrap_or(false) {
            *d.spots_xml.borrow_mut() = None;
        } else {
            let s = spots.navigate_to_node("actor_level_spot", 0);
            if s.is_some() {
                d.actor_size.set(Vec2::new(
                    spots.read_attrib_flt_of(s, "width", 26.0),
                    spots.read_attrib_flt_of(s, "height", 26.0),
                ));
                let texture = spots.read("actor_level_spot:texture", 0, &d.actor_texture.borrow());
                *d.actor_texture.borrow_mut() = texture;
            }
            let s = spots.navigate_to_node("actor_level_spot_p", 0);
            if s.is_some() {
                d.arrow_size.set(Vec2::new(
                    spots.read_attrib_flt_of(s, "width", 49.0),
                    spots.read_attrib_flt_of(s, "height", 49.0),
                ));
                let texture =
                    spots.read("actor_level_spot_p:texture", 0, &d.arrow_texture.borrow());
                *d.arrow_texture.borrow_mut() = texture;
            }
            *d.spots_xml.borrow_mut() = Some(Rc::new(spots));
        }
        self.reset_zoom();
        true
    }

    fn set_map_actor(&self, actor: Option<ActorRef>) {
        *self.map().actor.borrow_mut() = actor;
    }

    /// Centres the view on the actor, at a zoom showing their level (as the PDA
    /// opens).
    fn view_actor(&self) {
        let this = self.as_window();
        let d = self.map();
        let f = frame_abs(this);
        let actor = d.actor.borrow().clone();
        let place = actor.as_ref().map(|actor| {
            let actor = actor.borrow();
            (actor.level.clone(), actor.position)
        });
        let level = place.as_ref().and_then(|(name, _)| {
            d.levels
                .borrow()
                .iter()
                .rev()
                .find(|l| l.name == *name)
                .cloned()
        });
        let (Some(level), Some((_, position))) = (level, place) else {
            self.reset_zoom();
            return;
        };
        // The level's map fills the frame's height, with the actor in the middle.
        d.zoom.set(f.height() / max_f32(1.0, level.global.height()));
        let u = (position[0] - level.bound.x1) / max_f32(0.001, level.bound.width());
        let v = (level.bound.y2 - position[2]) / max_f32(0.001, level.bound.height());
        let gx = level.global.x1 + u * level.global.width();
        let gy = level.global.y1 + v * level.global.height();
        clamp(this);
        d.origin.set(Vec2::new(
            gx - f.width() / d.zoom.get() / 2.0,
            gy - f.height() / d.zoom.get() / 2.0,
        ));
        clamp(this);
    }

    fn zoom_map(&self, factor: f32, around_abs: Vec2) {
        let this = self.as_window();
        let d = self.map();
        let f = frame_abs(this);
        let origin = d.origin.get();
        let (gx, gy) = (
            origin.x + (around_abs.x - f.x1) / d.zoom.get(),
            origin.y + (around_abs.y - f.y1) / d.zoom.get(),
        );
        d.zoom.set(d.zoom.get() * factor);
        clamp(this);
        d.origin.set(Vec2::new(
            gx - (around_abs.x - f.x1) / d.zoom.get(),
            gy - (around_abs.y - f.y1) / d.zoom.get(),
        ));
        clamp(this);
    }

    fn move_map(&self, dx: f32, dy: f32) {
        let d = self.map();
        let mut origin = d.origin.get();
        origin.x -= dx / d.zoom.get();
        origin.y -= dy / d.zoom.get();
        d.origin.set(origin);
        clamp(self.as_window());
    }

    fn reset_zoom(&self) {
        let d = self.map();
        // The smallest.
        d.zoom.set(0.0);
        let bound = d.global_bound.get();
        d.origin.set(Vec2::new(bound.x1, bound.y1));
        clamp(self.as_window());
    }

    /// Sets the locations to show (those whose level has a map and whose type has a
    /// level-map spot).
    fn set_spots(&self, list: Vec<MapSpot>) {
        *self.map().spots.borrow_mut() = list;
    }

    fn spot_count(&self) -> usize {
        self.map().spots.borrow().len()
    }

    fn map_levels(&self) -> Vec<LevelMap> {
        self.map().levels.borrow().clone()
    }
}

impl<T: Window + ?Sized> MapWndExt for T {}

/// Adds a quad of a texture (by its name in the texture list, or else a file)
/// to the frame.
fn map_quad(texture: &str, screen: Rect, color: Color, angle: f32) {
    with_ui(|ui| {
        let (file, texels) = match ui.textures.find(texture) {
            Some(t) => (t.file.clone(), t.rect),
            None => (texture.to_string(), Rect::new(0.0, 0.0, -1.0, -1.0)),
        };
        ui.add_quad(DrawQuad {
            texture: file,
            texels,
            screen,
            color,
            angle,
            ..DrawQuad::default()
        });
    });
}

/// Where a point of a level (X-Ray's x and z) is on the screen.
fn level_to_screen(d: &MapWndData, f: &Rect, l: &LevelMap, x: f32, z: f32) -> Vec2 {
    let u = (x - l.bound.x1) / max_f32(0.001, l.bound.width());
    let v = (l.bound.y2 - z) / max_f32(0.001, l.bound.height());
    to_screen(
        d,
        f,
        l.global.x1 + u * l.global.width(),
        l.global.y1 + v * l.global.height(),
    )
}

/// The rectangle of a size centred on a point.
fn rect_around(p: Vec2, size: Vec2) -> Rect {
    Rect::new(
        p.x - size.x / 2.0,
        p.y - size.y / 2.0,
        p.x + size.x / 2.0,
        p.y + size.y / 2.0,
    )
}

pub fn map_wnd_draw(this: &dyn Window) {
    let d = data::<MapWndData>(this);
    if !crate::ui::core::has_ui() {
        return;
    }
    // main_wnd's background, then the map clipped to the level frame, then the
    // frame over it.
    let frame = d.frame.borrow().clone();
    for c in this.children() {
        if c.is_shown()
            && !c.get_custom_draw()
            && !frame.as_ref().is_some_and(|frame| frame.is(&*c))
        {
            c.draw();
        }
    }
    let f = frame_abs(this);
    with_ui(|ui| ui.push_scissor(&f));
    let levels = d.levels.borrow().clone();
    draw_map_textures(d, &f, &levels);
    draw_map_spots(d, &f, &levels);
    draw_map_actor(d, &f, &levels);
    with_ui(|ui| ui.pop_scissor());
    for c in this.children() {
        if c.is_shown() && c.get_custom_draw() {
            c.draw();
        }
    }
}

/// The global map, and each level's map on it.
fn draw_map_textures(d: &MapWndData, f: &Rect, levels: &[LevelMap]) {
    let bound = d.global_bound.get();
    let (g1, g2) = (
        to_screen(d, f, bound.x1, bound.y1),
        to_screen(d, f, bound.x2, bound.y2),
    );
    map_quad(
        &d.global_texture.borrow(),
        Rect::new(g1.x, g1.y, g2.x, g2.y),
        WHITE,
        0.0,
    );
    for l in levels {
        let (a, b) = (
            to_screen(d, f, l.global.x1, l.global.y1),
            to_screen(d, f, l.global.x2, l.global.y2),
        );
        map_quad(&l.texture, Rect::new(a.x, a.y, b.x, b.y), WHITE, 0.0);
    }
}

/// The map's locations (`CMapLocation::UpdateSpot` on the level map), each by
/// its type's spot.
fn draw_map_spots(d: &MapWndData, f: &Rect, levels: &[LevelMap]) {
    let spots = d.spots.borrow().clone();
    for spot in &spots {
        let look = look_of(d, &spot.kind);
        if !look.known {
            continue;
        }
        if let Some(l) = levels.iter().find(|l| l.name == spot.level) {
            let p = level_to_screen(d, f, l, spot.x, spot.z);
            map_quad(&look.texture, rect_around(p, look.size), look.color, 0.0);
        }
    }
}

/// The actor where they are on their level (`CUICustomMap::ConvertRealToLocal`:
/// x right, z up).
fn draw_map_actor(d: &MapWndData, f: &Rect, levels: &[LevelMap]) {
    let actor = d.actor.borrow().clone();
    let Some(actor) = actor else {
        return;
    };
    let (level, position, heading) = {
        let actor = actor.borrow();
        (actor.level.clone(), actor.position, actor.heading)
    };
    for l in levels.iter().filter(|l| l.name == level) {
        let p = level_to_screen(d, f, l, position[0], position[2]);
        map_quad(
            &d.arrow_texture.borrow(),
            rect_around(p, d.arrow_size.get()),
            WHITE,
            heading,
        );
        map_quad(
            &d.actor_texture.borrow(),
            rect_around(p, d.actor_size.get()),
            WHITE,
            0.0,
        );
    }
}

pub fn map_wnd_on_mouse_action(this: &dyn Window, x: f32, y: f32, mouse_action: i32) -> bool {
    let d = data::<MapWndData>(this);
    let f = frame_abs(this);
    let cursor = with_ui(|ui| ui.cursor).unwrap_or_default();
    match mouse_action {
        msg::WINDOW_LBUTTON_DOWN | msg::WINDOW_LBUTTON_DB_CLICK => {
            if window_on_mouse_action(this, x, y, mouse_action) {
                // A button.
                return true;
            }
            if f.contains_point(&cursor) {
                d.dragging.set(true);
                d.drag_from.set(cursor);
                return true;
            }
        }
        msg::WINDOW_LBUTTON_UP => {
            if d.dragging.get() {
                d.dragging.set(false);
                return true;
            }
        }
        msg::WINDOW_MOUSE_MOVE => {
            if d.dragging.get() && with_ui(|ui| ui.mouse_down[0]).unwrap_or(false) {
                let from = d.drag_from.get();
                this.move_map(cursor.x - from.x, cursor.y - from.y);
                d.drag_from.set(cursor);
                return true;
            }
            d.dragging.set(false);
        }
        msg::WINDOW_MOUSE_WHEEL_UP | msg::WINDOW_MOUSE_WHEEL_DOWN if f.contains_point(&cursor) => {
            this.zoom_map(
                if mouse_action == msg::WINDOW_MOUSE_WHEEL_UP {
                    1.25
                } else {
                    0.8
                },
                cursor,
            );
            return true;
        }
        _ => {}
    }
    window_on_mouse_action(this, x, y, mouse_action)
}

pub fn map_wnd_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    message: i32,
    data_of: Option<&dyn Any>,
) {
    if message == msg::BUTTON_CLICKED {
        let d = data::<MapWndData>(this);
        let f = frame_abs(this);
        let centre = Vec2::new((f.x1 + f.x2) / 2.0, (f.y1 + f.y2) / 2.0);
        let step = d.move_step.get() * 10.0;
        let name = sender.map_or_else(String::new, |s| s.window_name());
        match name.as_str() {
            "btn_nav_up" => this.move_map(0.0, step),
            "btn_nav_down" => this.move_map(0.0, -step),
            "btn_nav_left" => this.move_map(step, 0.0),
            "btn_nav_right" => this.move_map(-step, 0.0),
            "btn_nav_zoom_in" => this.zoom_map(1.5, centre),
            "btn_nav_zoom_out" => this.zoom_map(1.0 / 1.5, centre),
            "btn_nav_center" | "btn_task_focus" => this.view_actor(),
            "btn_nav_zmreset" | "btn_nav_reset" => this.reset_zoom(),
            _ => window_send_message(this, sender, message, data_of),
        }
        return;
    }
    window_send_message(this, sender, message, data_of);
}

window_type! {
    /// `CUIMapWnd`: the global map and the level maps on it, with the actor's spot.
    pub struct MapWnd { map: MapWndData }
    draw => map_wnd_draw,
    on_mouse_action => map_wnd_on_mouse_action,
    send_message => map_wnd_send_message,
}

impl MapWnd {
    pub fn new() -> Rc<MapWnd> {
        make(MapWnd {
            base: WindowBase::new("CUIMapWnd"),
            map: MapWndData::default(),
        })
    }
}

// ---- PdaWnd ----

/// An active task as the task page shows it (`CUITaskItem`): its title and
/// icon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaskView {
    pub has: bool,
    /// A string table id, or the text.
    pub title: String,
    pub icon: String,
}

type Part = RefCell<Option<Wnd>>;

/// `CUIPdaWnd`'s data.
#[derive(Default)]
pub struct PdaWndData {
    /// The game's clock (X-Ray's game time, ms since year 1), for the clock and the
    /// logs' date.
    pub game_time: Cell<u64>,
    /// The keys that close it too (the one that opened it).
    pub close_keys: RefCell<Vec<i32>>,
    actor: RefCell<Option<ActorRef>>,
    tabs: Part,
    caption: Part,
    clock: Part,
    close_button: Part,
    task_wnd: Part,
    ranking_wnd: Part,
    logs_wnd: Part,
    map: Part,
    // Tasks.
    story_icon: Part,
    story_caption: Part,
    second_icon: Part,
    second_caption: Part,
    // Ranking.
    rank_name: Part,
    rank_icon: Part,
    money_value: Part,
    // Logs.
    period: Part,
    active_tab: RefCell<String>,
}

fn part(p: &Part) -> Option<Wnd> {
    p.borrow().clone()
}

/// `CUIPdaWnd`'s methods that are not virtual.
pub trait PdaWndExt: Window {
    fn pda(&self) -> &PdaWndData {
        data::<PdaWndData>(self.as_window())
    }

    /// Builds it from pda.xml, pda_tasks.xml, pda_ranking.xml and pda_logs.xml.
    fn init_pda(&self) -> bool {
        let this = self.as_window();
        let d = self.pda();
        let load = |file: &str| {
            let mut xml = XmlReader::new();
            with_ui(|ui| ui.load_xml(&mut xml, file, "ui"))
                .unwrap_or(false)
                .then_some(xml)
        };
        let Some(xml) = load("pda.xml") else {
            return false;
        };
        xml_init::init_window(&xml, "main", 0, this, true);
        xml_init::create_static(&xml, "background_static", Some(this), 0);

        // The tabs' pages, under the frame's top (they're drawn in the PDA's screen).
        if let Some(tasks) = load("pda_tasks.xml") {
            let task_wnd = xml_init::create_window(&tasks, "main_wnd", Some(this));
            if let Some(task_wnd) = &task_wnd {
                let page = &**task_wnd;
                for s in ["background", "center_background"] {
                    create_background(&tasks, s, page);
                }
                xml_init::create_window(&tasks, "line_devider", Some(page));
                let map: Wnd = MapWnd::new();
                map.set_auto_delete(true);
                page.attach_child(&map);
                map.init_map(&tasks, "map_wnd");
                for f in [
                    "filter_treasures",
                    "filter_primary_objects",
                    "filter_secondary_tasks",
                    "filter_quest_npcs",
                ] {
                    if let Some(c) = xml_init::create_check(&tasks, f, Some(page)) {
                        c.set_check(true);
                    }
                }
                let task_item = |name: &str, icon: &Part, caption: &Part| {
                    if let Some(task) = xml_init::create_window(&tasks, name, Some(page)) {
                        let _scope = XmlScope::new(&tasks, tasks.navigate_to_node(name, 0));
                        *icon.borrow_mut() =
                            xml_init::create_static(&tasks, "t_icon", Some(&*task), 0);
                        *caption.borrow_mut() =
                            xml_init::create_static(&tasks, "t_caption", Some(&*task), 0);
                        if let Some(caption) = part(caption) {
                            caption.set_text(&translate("st_no_active_task"));
                        }
                    }
                };
                task_item("storyline_task_item", &d.story_icon, &d.story_caption);
                task_item("secondary_task_item", &d.second_icon, &d.second_caption);
                if let Some(focus) =
                    xml_init::create_3t_button(&tasks, "btn_task_focus", Some(page), 0)
                {
                    focus.set_message_target(Some(&*map));
                }
                if let Some(nav) = xml_init::create_window(&tasks, "btn_nav_parent", Some(page)) {
                    let _scope = XmlScope::new(&tasks, tasks.navigate_to_node("btn_nav_parent", 0));
                    for i in 0..9 {
                        if let Some(b) = xml_init::create_3t_button(
                            &tasks,
                            &format!("btn_nav_{}", i),
                            Some(&*nav),
                            0,
                        ) {
                            b.set_message_target(Some(&*map));
                        }
                    }
                }
                *d.map.borrow_mut() = Some(map);
            }
            *d.task_wnd.borrow_mut() = task_wnd;
        }
        if let Some(ranking) = load("pda_ranking.xml") {
            let ranking_wnd = xml_init::create_window(&ranking, "main_wnd", Some(this));
            if let Some(ranking_wnd) = &ranking_wnd {
                let page = &**ranking_wnd;
                create_background(&ranking, "background", page);
                create_background(&ranking, "down_background", page);
                if let Some(info) = xml_init::create_window(&ranking, "actor_ch_info", Some(page)) {
                    let _scope =
                        XmlScope::new(&ranking, ranking.navigate_to_node("actor_ch_info", 0));
                    *d.rank_icon.borrow_mut() =
                        xml_init::create_static(&ranking, "icon", Some(&*info), 0);
                    *d.rank_name.borrow_mut() =
                        xml_init::create_static(&ranking, "name_static", Some(&*info), 0);
                    if let Some(icon) = part(&d.rank_icon) {
                        icon.set_stretch_texture(true);
                    }
                }
                for s in [
                    "actor_icon_over",
                    "money_caption",
                    "center_caption",
                    "monster_background",
                    "monster_icon_back",
                    "monster_over",
                    "favorite_weapon_ramka",
                    "favorite_weapon_back",
                    "favorite_weapon_over",
                    "achievements_background",
                ] {
                    create_background(&ranking, s, page);
                }
                *d.money_value.borrow_mut() =
                    xml_init::create_static(&ranking, "money_value", Some(page), 0);
            }
            *d.ranking_wnd.borrow_mut() = ranking_wnd;
        }
        if let Some(logs) = load("pda_logs.xml") {
            let logs_wnd = xml_init::create_window(&logs, "main_wnd", Some(this));
            if let Some(logs_wnd) = &logs_wnd {
                let page = &**logs_wnd;
                for s in ["background", "center_background"] {
                    create_background(&logs, s, page);
                }
                for s in ["center_caption", "period_caption"] {
                    xml_init::create_static(&logs, s, Some(page), 0);
                }
                *d.period.borrow_mut() = xml_init::create_static(&logs, "period", Some(page), 0);
                for f in ["filter_news", "filter_talk"] {
                    if let Some(c) = xml_init::create_check(&logs, f, Some(page)) {
                        c.set_check(true);
                    }
                }
                for b in ["btn_prev_period", "btn_next_period"] {
                    xml_init::create_3t_button(&logs, b, Some(page), 0);
                }
            }
            *d.logs_wnd.borrow_mut() = logs_wnd;
        }

        // Over the pages: the noise, caption, clock, close button and the tabs.
        xml_init::create_static(&xml, "noice_static", Some(this), 0);
        *d.caption.borrow_mut() = xml_init::create_static(&xml, "caption_static", Some(this), 0);
        *d.clock.borrow_mut() = xml_init::create_static(&xml, "clock_wnd", Some(this), 0);
        *d.close_button.borrow_mut() =
            xml_init::create_3t_button(&xml, "close_button", Some(this), 0);
        let tabs: Wnd = TabControl::new("CUITabControl");
        tabs.set_auto_delete(true);
        this.attach_child(&tabs);
        // Known as the tabs before they are set up, as setting them up picks the first
        // tab, which the PDA hears of.
        *d.tabs.borrow_mut() = Some(tabs.clone());
        xml_init::init_tab_control(&xml, "tab", 0, &*tabs);
        tabs.set_message_target(Some(this));
        self.set_active_pda_tab("eptTasks");
        true
    }

    fn set_pda_actor(&self, actor: Option<ActorRef>) {
        let d = self.pda();
        if let Some(map) = part(&d.map) {
            map.set_map_actor(actor.clone());
        }
        *d.actor.borrow_mut() = actor;
    }

    /// Sets the active tab: "eptTasks", "eptRanking" or "eptLogs".
    fn set_active_pda_tab(&self, id: &str) {
        let d = self.pda();
        *d.active_tab.borrow_mut() = id.to_string();
        if let Some(tabs) = part(&d.tabs)
            && tabs.get_active_id() != id
        {
            tabs.set_active_tab(id);
        }
        for (page, name) in [
            (&d.task_wnd, "eptTasks"),
            (&d.ranking_wnd, "eptRanking"),
            (&d.logs_wnd, "eptLogs"),
        ] {
            if let Some(page) = part(page) {
                page.show(id == name);
            }
        }
        if let Some(caption) = part(&d.caption) {
            caption.set_text(&translate(match id {
                "eptRanking" => "pda_btn_ranking",
                "eptLogs" => "pda_btn_logs",
                _ => "pda_btn_quests",
            }));
        }
    }

    /// Shows the storyline task and, where the layout has a second item, the
    /// additional one.
    fn set_active_tasks(&self, storyline: &TaskView, secondary: &TaskView) {
        // `CUITaskItem::InitTask`: the task's title and icon, or the "no active task"
        // line.
        let show = |caption: &Part, icon: &Part, task: &TaskView| {
            if let Some(caption) = part(caption) {
                caption.set_text(&translate(if task.has {
                    &task.title
                } else {
                    "st_no_active_task"
                }));
            }
            if let Some(icon) = part(icon) {
                let has_icon = task.has && !task.icon.is_empty();
                icon.show(has_icon);
                if has_icon {
                    icon.init_texture(&task.icon);
                    // `CUITaskItem::InitTask`.
                    icon.set_stretch_texture(true);
                }
            }
        };
        let d = self.pda();
        show(&d.story_caption, &d.story_icon, storyline);
        show(&d.second_caption, &d.second_icon, secondary);
    }

    /// Returns whether the layout shows a second task beside the storyline one (the
    /// game then keeps two active).
    fn has_secondary_task_item(&self) -> bool {
        self.pda().second_caption.borrow().is_some()
    }

    fn get_map(&self) -> Option<Wnd> {
        part(&self.pda().map)
    }
}

impl<T: Window + ?Sized> PdaWndExt for T {}

fn play(sound: &str) {
    with_ui(|ui| {
        if let Some(play_sound) = &ui.play_sound {
            play_sound(sound);
        }
    });
}

pub fn pda_wnd_show(this: &dyn Window, show: bool) {
    let d = data::<PdaWndData>(this);
    if show
        && !this.is_shown()
        && *d.active_tab.borrow() == "eptTasks"
        && let Some(map) = part(&d.map)
    {
        dialog_show(this, show);
        map.view_actor();
        play("interface\\pda\\pda_on");
        return;
    }
    if !show && this.is_shown() {
        play("interface\\pda\\pda_off");
    }
    dialog_show(this, show);
}

pub fn pda_wnd_update(this: &dyn Window) {
    let d = data::<PdaWndData>(this);
    let (year, month, day, hour, minute) = split_time(d.game_time.get());
    if let Some(clock) = part(&d.clock) {
        clock.set_text(&format!("{:02}:{:02}", hour, minute));
    }
    if let Some(period) = part(&d.period) {
        period.set_text(&format!("{:02}.{:02}.{:04}", day, month, year));
    }
    let actor = d.actor.borrow().clone();
    if let Some(actor) = actor {
        let (name, icon, money) = {
            let actor = actor.borrow();
            (actor.name.clone(), actor.icon.clone(), actor.money)
        };
        if let Some(rank_name) = part(&d.rank_name) {
            rank_name.set_text(&translate(&name));
        }
        if let Some(rank_icon) = part(&d.rank_icon)
            && rank_icon.st().item.borrow().texture() != icon
            && !icon.is_empty()
        {
            rank_icon.init_texture(&icon);
            rank_icon.set_stretch_texture(true);
        }
        if let Some(money_value) = part(&d.money_value) {
            let currency = if with_ui(|ui| ui.strings.has("st_currency")).unwrap_or(false) {
                translate("st_currency")
            } else {
                "RU".to_string()
            };
            money_value.set_text(&format!("{} {}", money, currency));
        }
    }
    window_update(this);
}

pub fn pda_wnd_on_keyboard_action(this: &dyn Window, dik: i32, keyboard_action: i32) -> bool {
    let d = data::<PdaWndData>(this);
    if keyboard_action == msg::WINDOW_KEY_PRESSED
        && (dik == key_code_from_name("kESCAPE") || d.close_keys.borrow().contains(&dik))
    {
        this.hide_dialog();
        return true;
    }
    dialog_on_keyboard_action(this, dik, keyboard_action)
}

pub fn pda_wnd_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    message: i32,
    data_of: Option<&dyn Any>,
) {
    let d = data::<PdaWndData>(this);
    // As the C++ compares pointers: nobody is the close button, or the tabs, that
    // isn't there.
    let is = |p: &Part| match (sender, part(p)) {
        (Some(sender), Some(w)) => w.is(sender),
        (None, None) => true,
        _ => false,
    };
    if is(&d.close_button) && message == msg::BUTTON_CLICKED {
        this.hide_dialog();
        return;
    }
    if is(&d.tabs) && message == msg::TAB_CHANGED {
        let Some(tabs) = part(&d.tabs) else { return };
        this.set_active_pda_tab(&tabs.get_active_id());
        if *d.active_tab.borrow() == "eptTasks"
            && let Some(map) = part(&d.map)
        {
            map.view_actor();
        }
        return;
    }
    window_send_message(this, sender, message, data_of);
}

window_type! {
    /// `CUIPdaWnd`, with its tabs.
    pub struct PdaWnd { dlg: DialogWndData, pda: PdaWndData }
    show => pda_wnd_show,
    on_destroy => dialog_on_destroy,
    update => pda_wnd_update,
    on_keyboard_action => pda_wnd_on_keyboard_action,
    send_message => pda_wnd_send_message,
}

impl PdaWnd {
    pub fn new() -> Rc<PdaWnd> {
        let wnd = make(PdaWnd {
            base: WindowBase::new("CUIPdaWnd"),
            dlg: DialogWndData::default(),
            pda: PdaWndData::default(),
        });
        dialog_construct(&*wnd);
        wnd
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::actor::Actor;
    use crate::ui::core::{Context, FileSystem, load_ui};

    #[test]
    fn rectangles_and_dates() {
        assert_eq!(
            parse_rect("0.0, 0.0, 1024, 1024.0", Rect::default()),
            Rect::new(0.0, 0.0, 1024.0, 1024.0)
        );
        assert_eq!(
            parse_rect("-1.5;2 3,4", Rect::default()),
            Rect::new(-1.5, 2.0, 3.0, 4.0)
        );
        assert_eq!(
            parse_rect("1, 2, three", Rect::new(9.0, 9.0, 9.0, 9.0)),
            Rect::new(9.0, 9.0, 9.0, 9.0),
            "not four numbers: the default"
        );
        assert_eq!(split_time(0), (1, 1, 1, 0, 0));
        // 1 May 2012, 05:30: Call of Pripyat's start.
        let days = (2011 * 365 + 2011 / 4 - 2011 / 100 + 2011 / 400 + 31 + 29 + 31 + 30) as u64;
        assert_eq!(
            split_time(days * 86_400_000 + 5 * 3_600_000 + 30 * 60_000),
            (2012, 5, 1, 5, 30)
        );
    }

    #[test]
    fn the_pda_shows_the_actor_on_the_map() {
        let fs = FileSystem {
            read: Rc::new(|path: &str| {
                match path {
                "configs/ui/pda.xml" => Some(
                    "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/><clock_wnd x=\"900\" y=\"20\" width=\"80\" height=\"16\"/><caption_static x=\"40\" y=\"20\" width=\"300\" height=\"22\"/>\
                     <tab x=\"50\" y=\"50\" width=\"600\" height=\"24\"><button x=\"0\" y=\"0\" width=\"190\" height=\"24\" id=\"eptTasks\"/><button x=\"200\" y=\"0\" width=\"190\" height=\"24\" id=\"eptRanking\"/></tab></w>"
                        .to_string(),
                ),
                "configs/ui/pda_tasks.xml" => Some(
                    "<w><main_wnd x=\"0\" y=\"80\" width=\"1024\" height=\"600\"/><map_wnd><main_wnd x=\"300\" y=\"0\" width=\"700\" height=\"600\"/><level_frame x=\"0\" y=\"0\" width=\"600\" height=\"500\"/></map_wnd></w>".to_string(),
                ),
                "configs/ui/pda_ranking.xml" => Some("<w><main_wnd x=\"0\" y=\"80\" width=\"1024\" height=\"600\"/><money_value x=\"10\" y=\"10\" width=\"100\" height=\"20\"/></w>".to_string()),
                "configs/game.ltx" => Some("[global_map]\nbound_rect = 0, 0, 1000, 1000\nmax_zoom = 4\n[level_maps_single]\nzaton =\n[zaton]\nglobal_rect = 100, 200, 300, 400\n".to_string()),
                "levels/zaton/level.ltx" => Some("[level_map]\ntexture = map\\map_zaton\nbound_rect = -500, -500, 500, 500\n".to_string()),
                _ => None,
            }
            }),
            list: Rc::new(|_, _| Vec::new()),
        };
        let ctx = Context::new_shared();
        load_ui(&ctx, &fs, 1024.0, 768.0);
        let pda: Wnd = PdaWnd::new();
        assert!(pda.init_pda());
        let map = pda.get_map().unwrap();
        assert_eq!(
            map.map_levels(),
            [LevelMap {
                name: "zaton".to_string(),
                texture: "map\\map_zaton".to_string(),
                bound: Rect::new(-500.0, -500.0, 500.0, 500.0),
                global: Rect::new(100.0, 200.0, 300.0, 400.0)
            }]
        );
        let actor: ActorRef = Rc::new(RefCell::new(Actor::default()));
        actor.borrow_mut().level = "zaton".to_string();
        actor.borrow_mut().money = 1500;
        pda.set_pda_actor(Some(actor));
        pda.pda().game_time.set(13 * 3_600_000 + 7 * 60_000);
        let holder = Rc::new(DialogHolder::default());
        holder.start_dialog(&pda, true);
        pda.update();
        assert_eq!(pda.find_child("clock_wnd").unwrap().get_text(), "13:07");
        assert_eq!(pda.find_child("money_value").unwrap().get_text(), "1500 RU");
        // Opened on the actor: the level fills the frame's height (500 over 200 map
        // units), with the actor (the middle of the level) in the middle of the frame.
        let d = map.map();
        assert_eq!(
            (d.zoom.get(), d.origin.get()),
            (2.5, Vec2::new(200.0 - 120.0, 300.0 - 100.0))
        );
        ctx.borrow_mut().draw.clear();
        pda.draw();
        let quads = ctx.borrow().draw.quads.clone();
        let level = quads
            .iter()
            .find(|q| q.texture == "map\\map_zaton")
            .unwrap();
        assert!(
            level.clipped && level.screen == Rect::new(350.0, 80.0, 850.0, 580.0),
            "the level's map where the global map has it, clipped to the frame"
        );
        // The other tab hides the map's page, and Escape closes the PDA.
        pda.find_child("CUITabControl")
            .unwrap()
            .set_active_tab("eptRanking");
        assert!(!pda.find_child("main_wnd").unwrap().is_shown());
        assert!(
            pda.on_keyboard_action(1, msg::WINDOW_KEY_PRESSED)
                && !pda.is_shown()
                && holder.open_count() == 0
        );
        window_destroy(&*pda);
    }
}
