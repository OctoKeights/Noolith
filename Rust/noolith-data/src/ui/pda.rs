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
    let texture = xml.read(&format!("{path}:texture"), 0, "");
    if !texture.is_empty()
        && with_ui(|ui| ui.textures.find(&format!("{texture}_back")).is_some()).unwrap_or(false)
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
    hint_wnd: Part,
    hint_text: Part,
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
            hint_wnd: Part::default(),
            hint_text: Part::default(),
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
        let spot_name = xml.read_attrib(&format!("{kind}:level_map"), 0, "spot", "");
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
            look.texture = xml.read(&format!("{spot_name}:texture"), 0, "");
            let texture = xml.navigate_to_node(&format!("{spot_name}:texture"), 0);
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
            let hint_wnd = create_background(xml, "map_hint_item", this);
            if let Some(hint_wnd) = &hint_wnd {
                let _s2 = XmlScope::new(xml, xml.navigate_to_node("map_hint_item", 0));
                *d.hint_text.borrow_mut() =
                    xml_init::create_static(xml, "simple_text", Some(&**hint_wnd), 0);
                hint_wnd.set_custom_draw(true);
                hint_wnd.show(false);
            }
            *d.hint_wnd.borrow_mut() = hint_wnd;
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
            Some(t) => (t.file.clone(), t.scaled_rect()),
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
                if let Some(hw) = part(&d.hint_wnd) {
                    hw.show(false);
                }
                return true;
            }
            d.dragging.set(false);
            if let (Some(hw), Some(ht)) = (part(&d.hint_wnd), part(&d.hint_text)) {
                let mut found_hint = None;
                if f.contains_point(&cursor) {
                    let levels = d.levels.borrow().clone();
                    let spots = d.spots.borrow().clone();
                    for spot in spots.iter().rev() {
                        if spot.hint.is_empty() {
                            continue;
                        }
                        let look = look_of(d, &spot.kind);
                        if !look.known {
                            continue;
                        }
                        if let Some(l) = levels.iter().find(|l| l.name == spot.level) {
                            let p = level_to_screen(d, &f, l, spot.x, spot.z);
                            if rect_around(p, look.size).contains_point(&cursor) {
                                found_hint = Some(translate(&spot.hint));
                                break;
                            }
                        }
                    }
                }
                if let Some(text) = found_hint.filter(|t| !t.is_empty()) {
                    ht.set_text(&text.replace("\\n", "\n"));
                    ht.adjust_height_to_text();
                    let h = max_f32(36.0, ht.get_wnd_pos().y + ht.get_height() + 12.0);
                    hw.set_height(h);
                    let abs = this.get_absolute_rect();
                    let mut rel = Vec2::new(cursor.x - abs.x1 + 14.0, cursor.y - abs.y1 + 14.0);
                    if rel.x + hw.get_width() > this.get_width() {
                        rel.x = max_f32(4.0, cursor.x - abs.x1 - hw.get_width() - 10.0);
                    }
                    if rel.y + h > this.get_height() {
                        rel.y = max_f32(4.0, this.get_height() - h - 4.0);
                    }
                    hw.set_wnd_pos(rel);
                    hw.show(true);
                } else {
                    hw.show(false);
                }
            }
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
            "btn_nav_center" | "btn_task_focus" | "btn_task_focus2" => this.view_actor(),
            "btn_nav_zmreset" | "btn_nav_reset" => this.reset_zoom(),
            "btn_nav_legend" => {}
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

/// One row in the expandable mission list (`CUITaskListWnd`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaskListEntry {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub active: bool,
}

/// Snapshot of one faction's state from Clear Sky's `pda.fill_faction_state`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FactionStateView {
    pub faction_id: String,
    pub name: String,
    pub icon: String,
    pub icon_big: String,
    pub target: String,
    pub target_desc: String,
    pub location: String,
    pub war_state: [String; 5],
    pub war_state_hint: [String; 5],
    pub member_count: i32,
    pub resource: f32,
    pub power: f32,
    pub bonus: i32,
    pub actor_goodwill: i32,
}

/// Snapshot of Clear Sky's Faction War and Ranking data for `CUIPdaWnd`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FactionWarView {
    pub our: FactionStateView,
    pub enemy: Option<FactionStateView>,
    pub max_member_count: f32,
    pub max_resource: f32,
    pub max_power: f32,
    pub ranking_factions: Vec<FactionStateView>,
    pub stats: [String; 9],
}

/// One entry in the PDA's Logs tab (`pda_logs.xml`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdaLogEntry {
    pub time_ms: u64,
    pub caption: String,
    pub text: String,
    pub texture: String,
    pub texture_rect: [f32; 4],
    pub talk: bool,
}

/// Unlocked encyclopedia or journal article for Shadow of Chernobyl's PDA.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdaArticleEntry {
    pub id: String,
    pub name: String,
    pub group: String,
    pub text: String,
    pub journal: bool,
}

/// Nearby stalker contact entry for Shadow of Chernobyl's Contacts tab.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdaContactEntry {
    pub name: String,
    pub community: String,
    pub rank: String,
    pub relation: String,
}

/// Top-20 stalker ranking row for Shadow of Chernobyl's Ranking tab.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdaRankEntry {
    pub pos: usize,
    pub name: String,
    pub points: i32,
    pub is_actor: bool,
}

/// Snapshot of Shadow of Chernobyl's 7-tab PDA data.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdaSocView {
    pub tasks: Vec<(String, String, u32)>,
    pub articles: Vec<PdaArticleEntry>,
    pub contacts: Vec<PdaContactEntry>,
    pub rankings: Vec<PdaRankEntry>,
    pub stats: [(String, i32); 4],
    pub stat_details: Vec<(String, i32, i32)>,
}

#[derive(Default)]
struct SocPdaWidgets {
    mode: Cell<bool>,
    pages: [Part; 7],
    tasks_tabs: Part,
    tasks_list: Part,
    full_map: Part,
    diary_tabs: Part,
    diary_list: Part,
    diary_text: Part,
    contacts_list: Part,
    ranking_list: Part,
    stats_master: Part,
    stats_detail: Part,
    enc_list: Part,
    enc_header: Part,
    enc_info: Part,
    view: RefCell<PdaSocView>,
}

type Part = RefCell<Option<Wnd>>;

#[derive(Default)]
struct FractionWarWidgets {
    wnd: Part,
    target_caption: Part,
    target_desc: Part,
    our_icon: Part,
    our_icon_over: Part,
    enemy_icon: Part,
    enemy_icon_over: Part,
    our_name: Part,
    enemy_name: Part,
    prog_our_state: Part,
    prog_enemy_state: Part,
    prog_our_mem: Part,
    prog_enemy_mem: Part,
    prog_our_res: Part,
    prog_enemy_res: Part,
    vs_icons: [Part; 5],
    vs_y: Cell<f32>,
    vs_size: Cell<Vec2>,
    vs_dx: Cell<f32>,
    vs_xcenter: Cell<f32>,
}

/// Callback invoked when a task row is selected in `CUITaskListWnd`.
pub type SelectTaskFn = Rc<dyn Fn(&str)>;

/// `CUIPdaWnd`'s data.
#[derive(Default)]
pub struct PdaWndData {
    /// The game's clock (X-Ray's game time, ms since year 1), for the clock and the
    /// logs' date.
    pub game_time: Cell<u64>,
    /// The keys that close it too (the one that opened it).
    pub close_keys: RefCell<Vec<i32>>,
    /// Called when the player clicks a task in `CUITaskListWnd`.
    pub on_select_task: RefCell<Option<SelectTaskFn>>,
    actor: RefCell<Option<ActorRef>>,
    tabs: Part,
    caption: Part,
    clock: Part,
    close_button: Part,
    task_wnd: Part,
    fraction_war: FractionWarWidgets,
    ranking_wnd: Part,
    logs_wnd: Part,
    map: Part,
    // Tasks.
    story_icon: Part,
    story_caption: Part,
    second_icon: Part,
    second_caption: Part,
    second_task_btn: Part,
    second_task_wnd: Part,
    second_task_close: Part,
    second_task_counter: Part,
    second_task_list: Part,
    second_task_rows: RefCell<Vec<(String, Wnd)>>,
    shown_task_entries: RefCell<Vec<TaskListEntry>>,
    // Ranking.
    rank_name: Part,
    rank_icon: Part,
    rank_community: Part,
    money_value: Part,
    fraction_list: Part,
    ranking_xml: RefCell<Option<Rc<XmlReader>>>,
    shown_ranking_factions: RefCell<Vec<FactionStateView>>,
    stat_values: [Part; 9],
    // Logs.
    period: Part,
    logs_date: Part,
    logs_list: Part,
    filter_news: Part,
    filter_talk: Part,
    logs_xml: RefCell<Option<Rc<XmlReader>>>,
    shown_logs: RefCell<Vec<PdaLogEntry>>,
    shown_logs_mask: Cell<u8>,
    soc: SocPdaWidgets,
    active_tab: RefCell<String>,
}

impl PdaWndData {
    pub fn is_soc_mode(&self) -> bool {
        self.soc.mode.get()
    }
}

fn part(p: &Part) -> Option<Wnd> {
    p.borrow().clone()
}

/// The tasks' page (pda_tasks.xml): the map, its filters and buttons, and the
/// story's and the secondary task's items.
fn init_tasks_page(this: &dyn Window, tasks: &XmlReader) {
    let d = data::<PdaWndData>(this);
    let task_wnd = xml_init::create_window(tasks, "main_wnd", Some(this));
    if let Some(task_wnd) = &task_wnd {
        let page = &**task_wnd;
        for s in [
            "background",
            "center_background",
            "right_bottom_background",
            "task_split",
        ] {
            create_background(tasks, s, page);
        }
        xml_init::create_window(tasks, "line_devider", Some(page));
        let map: Wnd = MapWnd::new();
        map.set_auto_delete(true);
        page.attach_child(&map);
        map.init_map(tasks, "map_wnd");
        for f in [
            "filter_treasures",
            "filter_primary_objects",
            "filter_secondary_tasks",
            "filter_quest_npcs",
        ] {
            if let Some(c) = xml_init::create_check(tasks, f, Some(page)) {
                c.set_check(true);
            }
        }
        let task_item = |name: &str, icon: &Part, caption: &Part| {
            if let Some(task) = xml_init::create_window(tasks, name, Some(page)) {
                let _scope = XmlScope::new(tasks, tasks.navigate_to_node(name, 0));
                *icon.borrow_mut() = xml_init::create_static(tasks, "t_icon", Some(&*task), 0);
                *caption.borrow_mut() =
                    xml_init::create_static(tasks, "t_caption", Some(&*task), 0);
                if let Some(caption) = part(caption) {
                    caption.set_text(&translate("st_no_active_task"));
                }
            }
        };
        task_item("storyline_task_item", &d.story_icon, &d.story_caption);
        task_item("secondary_task_item", &d.second_icon, &d.second_caption);
        if let Some(btn) = xml_init::create_3t_button(tasks, "btn_second_task", Some(page), 0) {
            btn.set_message_target(Some(this));
            *d.second_task_btn.borrow_mut() = Some(btn);
        }
        for f_btn in ["btn_task_focus", "btn_task_focus2"] {
            if let Some(focus) = xml_init::create_3t_button(tasks, f_btn, Some(page), 0) {
                focus.set_message_target(Some(&*map));
            }
        }
        if let Some(nav) = xml_init::create_window(tasks, "btn_nav_parent", Some(page)) {
            let _scope = XmlScope::new(tasks, tasks.navigate_to_node("btn_nav_parent", 0));
            for i in 0..9 {
                if let Some(b) =
                    xml_init::create_3t_button(tasks, &format!("btn_nav_{i}"), Some(&*nav), 0)
                {
                    b.set_message_target(Some(&*map));
                }
            }
        }
        if let Some(sec_wnd) = xml_init::create_window(tasks, "second_task_wnd", Some(&*map)) {
            let _scope = XmlScope::new(tasks, tasks.navigate_to_node("second_task_wnd", 0));
            create_background(tasks, "background_frame", &*sec_wnd);
            xml_init::create_static(tasks, "t_caption", Some(&*sec_wnd), 0);
            *d.second_task_counter.borrow_mut() =
                xml_init::create_static(tasks, "t_counter", Some(&*sec_wnd), 0);
            if let Some(close_btn) =
                xml_init::create_3t_button(tasks, "btn_close", Some(&*sec_wnd), 0)
            {
                close_btn.set_message_target(Some(this));
                *d.second_task_close.borrow_mut() = Some(close_btn);
            }
            *d.second_task_list.borrow_mut() =
                xml_init::create_scroll_view(tasks, "task_list", Some(&*sec_wnd));
            sec_wnd.set_custom_draw(true);
            sec_wnd.show(false);
            *d.second_task_wnd.borrow_mut() = Some(sec_wnd);
        }
        *d.map.borrow_mut() = Some(map);
    }
    *d.task_wnd.borrow_mut() = task_wnd;
}

/// Clear Sky's Faction War page (`pda_fraction_war.xml`).
fn init_fraction_war_page(this: &dyn Window, fw_xml: &XmlReader) {
    let d = data::<PdaWndData>(this);
    let fw = &d.fraction_war;
    let Some(wnd) = xml_init::create_window(fw_xml, "main_wnd", Some(this)) else {
        return;
    };
    let page = &*wnd;
    for bg in ["background", "center_background"] {
        create_background(fw_xml, bg, page);
    }
    for st in [
        "target_static",
        "state_static",
        "static_our_frac_info",
        "static_enemy_frac_info",
        "static_our_mem_count",
        "static_enemy_mem_count",
        "static_our_resource",
        "static_enemy_resource",
        "static_line1",
        "static_line2",
        "static_line3",
        "static_line4",
        "static_line_left",
        "static_line_right",
    ] {
        create_background(fw_xml, st, page);
    }
    let p = Some(page);
    *fw.target_caption.borrow_mut() = xml_init::create_static(fw_xml, "target_caption", p, 0);
    *fw.target_desc.borrow_mut() = xml_init::create_static(fw_xml, "target_decs", p, 0);
    *fw.our_icon.borrow_mut() = xml_init::create_static(fw_xml, "static_our_icon", p, 0);
    *fw.enemy_icon.borrow_mut() = xml_init::create_static(fw_xml, "static_enemy_icon", p, 0);
    *fw.our_icon_over.borrow_mut() = xml_init::create_static(fw_xml, "static_our_icon_over", p, 0);
    *fw.enemy_icon_over.borrow_mut() =
        xml_init::create_static(fw_xml, "static_enemy_icon_over", p, 0);
    *fw.our_name.borrow_mut() = xml_init::create_static(fw_xml, "static_our_name", p, 0);
    *fw.enemy_name.borrow_mut() = xml_init::create_static(fw_xml, "static_enemy_name", p, 0);
    *fw.prog_our_state.borrow_mut() =
        xml_init::create_progress_bar(fw_xml, "progress_our_state", p);
    *fw.prog_enemy_state.borrow_mut() =
        xml_init::create_progress_bar(fw_xml, "progress_enemy_state", p);
    *fw.prog_our_mem.borrow_mut() =
        xml_init::create_progress_bar(fw_xml, "progress_our_mem_count", p);
    *fw.prog_enemy_mem.borrow_mut() =
        xml_init::create_progress_bar(fw_xml, "progress_enemy_mem_count", p);
    *fw.prog_our_res.borrow_mut() =
        xml_init::create_progress_bar(fw_xml, "progress_our_resource", p);
    *fw.prog_enemy_res.borrow_mut() =
        xml_init::create_progress_bar(fw_xml, "progress_enemy_resource", p);
    fw.vs_y
        .set(fw_xml.read_attrib_flt("static_vs_state", 0, "y", 370.0));
    fw.vs_size.set(Vec2::new(
        fw_xml.read_attrib_flt("static_vs_state", 0, "width", 65.0),
        fw_xml.read_attrib_flt("static_vs_state", 0, "height", 31.0),
    ));
    fw.vs_dx
        .set(fw_xml.read_attrib_flt("static_vs_state", 0, "dx", 20.0));
    fw.vs_xcenter
        .set(fw_xml.read_attrib_flt("static_vs_state", 0, "xcenter", 512.0));
    for slot in &fw.vs_icons {
        let icon: Wnd = Static::new("vs_stage");
        icon.set_auto_delete(true);
        icon.set_stretch_texture(true);
        icon.show(false);
        page.attach_child(&icon);
        *slot.borrow_mut() = Some(icon);
    }
    *fw.wnd.borrow_mut() = Some(wnd);
}

fn update_fraction_war_page(fw: &FractionWarWidgets, view: &FactionWarView) {
    if fw.wnd.borrow().is_none() {
        return;
    }
    if let Some(cap) = part(&fw.target_caption) {
        cap.set_text(&translate(&view.our.target));
    }
    if let Some(desc) = part(&fw.target_desc) {
        desc.set_text(&translate(&view.our.target_desc));
    }
    if let Some(name) = part(&fw.our_name) {
        name.set_text(&translate(&view.our.name));
    }
    if let Some(icon) = part(&fw.our_icon) {
        let has = !view.our.icon_big.is_empty();
        icon.show(has);
        if has {
            icon.init_texture(&view.our.icon_big);
            icon.set_stretch_texture(true);
        }
    }
    let max_m = view.max_member_count.max(1.0);
    let max_r = view.max_resource.max(1.0);
    let max_p = view.max_power.max(1.0);
    if let Some(pb) = part(&fw.prog_our_mem) {
        pb.set_progress_pos(clamp_f32(
            view.our.member_count as f32 / max_m * 100.0,
            0.0,
            100.0,
        ));
    }
    if let Some(pb) = part(&fw.prog_our_res) {
        pb.set_progress_pos(clamp_f32(view.our.resource / max_r * 100.0, 0.0, 100.0));
    }
    let has_enemy = view.enemy.is_some();
    for w in [&fw.enemy_icon, &fw.enemy_icon_over, &fw.enemy_name] {
        if let Some(w) = part(w) {
            w.show(has_enemy);
        }
    }
    if let Some(enemy) = &view.enemy {
        if let Some(name) = part(&fw.enemy_name) {
            name.set_text(&translate(&enemy.name));
        }
        if let Some(icon) = part(&fw.enemy_icon) {
            let has = !enemy.icon_big.is_empty();
            icon.show(has);
            if has {
                icon.init_texture(&enemy.icon_big);
                icon.set_stretch_texture(true);
            }
        }
        let sum_p = (view.our.power + enemy.power).max(1.0);
        if let Some(pb) = part(&fw.prog_our_state) {
            pb.set_progress_pos(clamp_f32(view.our.power / sum_p * 100.0, 0.0, 100.0));
        }
        if let Some(pb) = part(&fw.prog_enemy_state) {
            pb.set_progress_pos(clamp_f32(enemy.power / sum_p * 100.0, 0.0, 100.0));
        }
        if let Some(pb) = part(&fw.prog_enemy_mem) {
            pb.set_progress_pos(clamp_f32(
                enemy.member_count as f32 / max_m * 100.0,
                0.0,
                100.0,
            ));
        }
        if let Some(pb) = part(&fw.prog_enemy_res) {
            pb.set_progress_pos(clamp_f32(enemy.resource / max_r * 100.0, 0.0, 100.0));
        }
    } else {
        if let Some(pb) = part(&fw.prog_our_state) {
            pb.set_progress_pos(clamp_f32(view.our.power / max_p * 100.0, 0.0, 100.0));
        }
        for p in [&fw.prog_enemy_state, &fw.prog_enemy_mem, &fw.prog_enemy_res] {
            if let Some(pb) = part(p) {
                pb.set_progress_pos(0.0);
            }
        }
    }
    update_fraction_war_stages(fw, view);
}

fn update_fraction_war_stages(fw: &FractionWarWidgets, view: &FactionWarView) {
    let stages: Vec<&str> = view
        .our
        .war_state
        .iter()
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .collect();
    let sz = fw.vs_size.get();
    let step = sz.x + fw.vs_dx.get();
    let total_w = if stages.is_empty() {
        0.0
    } else {
        stages.len() as f32 * sz.x + (stages.len() - 1) as f32 * fw.vs_dx.get()
    };
    let start_x = fw.vs_xcenter.get() - total_w * 0.5;
    let y = fw.vs_y.get();
    for (i, slot) in fw.vs_icons.iter().enumerate() {
        let Some(icon) = part(slot) else { continue };
        if let Some(tex) = stages.get(i) {
            let x = start_x + i as f32 * step;
            icon.set_wnd_rect(Rect::new(x, y, x + sz.x, y + sz.y));
            icon.init_texture(tex);
            icon.set_stretch_texture(true);
            icon.show(true);
        } else {
            icon.show(false);
        }
    }
}

/// The ranking's page (pda_ranking.xml): the actor's portrait and name, the
/// money, and in Clear Sky the faction standings and player statistics.
fn init_ranking_page(this: &dyn Window, ranking: Rc<XmlReader>) {
    let d = data::<PdaWndData>(this);
    let ranking_wnd = xml_init::create_window(&ranking, "main_wnd", Some(this));
    if let Some(ranking_wnd) = &ranking_wnd {
        let page = &**ranking_wnd;
        for bg in ["background", "down_background", "center_background"] {
            create_background(&ranking, bg, page);
        }
        if let Some(info) = xml_init::create_window(&ranking, "actor_ch_info", Some(page)) {
            let _scope = XmlScope::new(&ranking, ranking.navigate_to_node("actor_ch_info", 0));
            *d.rank_icon.borrow_mut() = xml_init::create_static(&ranking, "icon", Some(&*info), 0);
            xml_init::create_static(&ranking, "icon_over", Some(&*info), 0);
            xml_init::create_static(&ranking, "commumity_big_icon_over", Some(&*info), 0);
            xml_init::create_static(&ranking, "community_caption", Some(&*info), 0);
            *d.rank_community.borrow_mut() =
                xml_init::create_static(&ranking, "community_static", Some(&*info), 0);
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
            "fraction_static",
            "fraction_line1",
            "fraction_line2",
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
        if ranking.navigate_to_node("fraction_list", 0).is_some() {
            *d.fraction_list.borrow_mut() =
                xml_init::create_scroll_view(&ranking, "fraction_list", Some(page));
            *d.ranking_xml.borrow_mut() = Some(ranking.clone());
        }
        init_ranking_stats(d, &ranking, page);
    }
    *d.ranking_wnd.borrow_mut() = ranking_wnd;
}

fn init_ranking_stats(d: &PdaWndData, ranking: &XmlReader, page: &dyn Window) {
    let Some(stat_node) = ranking.navigate_to_node("stat_info", 0) else {
        return;
    };
    let count = stat_node
        .child_count("stat")
        .min(d.stat_values.len() as i32);
    let _scope = XmlScope::new(ranking, Some(stat_node));
    let val_color = xml_init::get_color(ranking, "value", 0, WHITE);
    let font = with_ui(|ui| ui.fonts.get("letterica16").cloned()).flatten();
    for i in 0..count {
        if let Some(lbl) = xml_init::create_static(ranking, "stat", Some(page), i) {
            let r = lbl.get_wnd_rect();
            let val: Wnd = Static::new("stat_value");
            val.set_auto_delete(true);
            val.set_wnd_rect(Rect::new(r.x1 + 115.0, r.y1, r.x1 + 195.0, r.y2));
            if let Some(f) = font.clone() {
                val.set_font(Some(f));
            }
            val.set_text_color(val_color);
            page.attach_child(&val);
            *d.stat_values[i as usize].borrow_mut() = Some(val);
        }
    }
}

fn rebuild_ranking_factions(d: &PdaWndData, view: &FactionWarView) {
    let (Some(list), Some(xml)) = (part(&d.fraction_list), d.ranking_xml.borrow().clone()) else {
        return;
    };
    if *d.shown_ranking_factions.borrow() == view.ranking_factions {
        return;
    }
    *d.shown_ranking_factions.borrow_mut() = view.ranking_factions.clone();
    list.clear_view();
    let Some(fl_node) = xml.navigate_to_node("fraction_list", 0) else {
        return;
    };
    let _scope = XmlScope::new(&xml, Some(fl_node));
    let max_p = view.max_power.max(1.0);
    for (idx, fac) in view.ranking_factions.iter().enumerate() {
        let Some(row) = xml_init::create_window(&xml, "fraction_stand_wnd", None) else {
            break;
        };
        row.set_auto_delete(true);
        let rp = Some(&*row);
        if let Some(sn) = xml_init::create_static(&xml, "serial_number", rp, 0) {
            sn.set_text(&(idx + 1).to_string());
        }
        if let Some(nm) = xml_init::create_static(&xml, "name", rp, 0) {
            nm.set_text(&translate(&fac.name));
        }
        if let Some(ic) = xml_init::create_static(&xml, "icon", rp, 0)
            && !fac.icon_big.is_empty()
        {
            ic.init_texture(&fac.icon_big);
            ic.set_stretch_texture(true);
        }
        for deco in [
            "icon_over",
            "location_static",
            "power_static",
            "origin_static",
            "border_minus",
            "border_plus",
            "enemy_static",
            "frined_static",
        ] {
            xml_init::create_static(&xml, deco, rp, 0);
        }
        if let Some(loc) = xml_init::create_static(&xml, "location_value", rp, 0) {
            loc.set_text(&translate(&fac.location));
        }
        if let Some(pwr) = xml_init::create_static(&xml, "power_value", rp, 0) {
            let pct = (fac.power / max_p * 100.0).round() as i32;
            pwr.set_text(&format!("{pct}%"));
        }
        let gw = fac.actor_goodwill as f32;
        for (bar_name, raw_0_1000) in [
            ("relation_minus", (-gw - 1000.0).clamp(0.0, 1000.0)),
            ("relation_center_minus", (-gw).clamp(0.0, 1000.0)),
            ("relation_center_plus", gw.clamp(0.0, 1000.0)),
            ("relation_plus", (gw - 1000.0).clamp(0.0, 1000.0)),
        ] {
            if let Some(pb) = xml_init::create_progress_bar(&xml, bar_name, rp) {
                let scale = xml.read_attrib_flt(bar_name, 0, "max", 1000.0) / 1000.0;
                pb.set_progress_pos(raw_0_1000 * scale);
            }
        }
        list.add_window(&row, true);
    }
}

fn create_soc_line(xml: &XmlReader, path: &str, parent: &dyn Window) -> Option<Wnd> {
    let w: Wnd = FrameLine::new(path);
    if !xml_init::init_frame_line(xml, path, 0, &*w) {
        return None;
    }
    w.set_auto_delete(true);
    parent.attach_child(&w);
    Some(w)
}

fn create_soc_tabs(
    xml: &XmlReader,
    path: &str,
    parent: &dyn Window,
    target: &dyn Window,
) -> Option<Wnd> {
    let w: Wnd = TabControl::new(path);
    if !xml_init::init_tab_control(xml, path, 0, &*w) {
        return None;
    }
    w.set_auto_delete(true);
    w.set_message_target(Some(target));
    parent.attach_child(&w);
    Some(w)
}

fn create_soc_list(
    xml: &XmlReader,
    path: &str,
    parent: &dyn Window,
    target: &dyn Window,
) -> Option<Wnd> {
    let w: Wnd = ListBox::new(path);
    if !xml_init::init_list_box(xml, path, 0, &*w) {
        return None;
    }
    w.set_auto_delete(true);
    w.set_message_target(Some(target));
    parent.attach_child(&w);
    Some(w)
}

fn init_soc_pda(this: &dyn Window, xml: &XmlReader) {
    let d = data::<PdaWndData>(this);
    d.soc.mode.set(true);
    create_soc_line(xml, "mbbackground_frame_line", this);
    if let Some(timer) = create_soc_line(xml, "timer_frame_line", this) {
        *d.clock.borrow_mut() =
            xml_init::create_static(xml, "timer_frame_line:title", Some(&*timer), 0);
    }
    init_soc_tasks_and_map(this, d);
    init_soc_diary_and_contacts(this, d);
    init_soc_stats_and_enc(this, d);
}

fn init_soc_tasks_and_map(this: &dyn Window, d: &PdaWndData) {
    if let Some(ev) = xml_init::load_ui_xml("pda_events.xml")
        && let Some(wnd) = xml_init::create_window(&ev, "main_wnd", Some(this))
    {
        let _s0 = XmlScope::new(&ev, ev.navigate_to_node("main_wnd", 0));
        if let Some(lf) = create_background(&ev, "left_frame", &*wnd) {
            let _s1 = XmlScope::new(&ev, ev.navigate_to_node("left_frame", 0));
            if let Some(hdr) = create_soc_line(&ev, "left_frame_header", &*lf) {
                xml_init::create_static(&ev, "left_frame_header:title", Some(&*hdr), 0);
            }
            *d.soc.tasks_tabs.borrow_mut() = create_soc_tabs(&ev, "filter_tab", &*lf, this);
            *d.soc.tasks_list.borrow_mut() = xml_init::create_scroll_view(&ev, "list", Some(&*lf));
        }
        if let Some(rf) = xml_init::create_window(&ev, "right_frame", Some(&*wnd)) {
            let _s1 = XmlScope::new(&ev, ev.navigate_to_node("right_frame", 0));
            let map: Wnd = MapWnd::new();
            map.set_auto_delete(true);
            rf.attach_child(&map);
            map.init_map(&ev, "map_wnd");
            *d.map.borrow_mut() = Some(map);
        }
        *d.soc.pages[0].borrow_mut() = Some(wnd);
    }
    if let Some(mp) = xml_init::load_ui_xml("pda_map.xml") {
        let map: Wnd = MapWnd::new();
        map.set_auto_delete(true);
        this.attach_child(&map);
        if map.init_map(&mp, "map_wnd") {
            *d.soc.full_map.borrow_mut() = Some(map.clone());
            *d.soc.pages[1].borrow_mut() = Some(map);
        }
    }
}

fn init_soc_diary_and_contacts(this: &dyn Window, d: &PdaWndData) {
    if let Some(di) = xml_init::load_ui_xml("events_new.xml")
        && let Some(wnd) = xml_init::create_window(&di, "main_wnd", Some(this))
    {
        let _s0 = XmlScope::new(&di, di.navigate_to_node("main_wnd", 0));
        if let Some(lf) = create_background(&di, "left_frame", &*wnd) {
            let _s1 = XmlScope::new(&di, di.navigate_to_node("left_frame", 0));
            create_soc_line(&di, "left_frame_header", &*lf);
            *d.soc.diary_tabs.borrow_mut() =
                create_soc_tabs(&di, "left_frame_header:filter_tab", &*lf, this);
            if let Some(wa) = xml_init::create_window(&di, "work_area", Some(&*lf)) {
                *d.soc.diary_list.borrow_mut() =
                    create_soc_list(&di, "work_area:src_list", &*wa, this);
            }
        }
        if let Some(rf) = create_background(&di, "right_frame", &*wnd) {
            let _s1 = XmlScope::new(&di, di.navigate_to_node("right_frame", 0));
            create_soc_line(&di, "right_frame_header", &*rf);
            if let Some(wa) = xml_init::create_window(&di, "work_area", Some(&*rf)) {
                *d.soc.diary_text.borrow_mut() =
                    xml_init::create_scroll_view(&di, "work_area:scroll_view", Some(&*wa));
            }
        }
        *d.soc.pages[2].borrow_mut() = Some(wnd);
    }
    if let Some(ct) = xml_init::load_ui_xml("pda_contacts_new.xml")
        && let Some(wnd) = xml_init::create_window(&ct, "main_wnd", Some(this))
    {
        if let Some(lf) = create_background(&ct, "left_frame_window", &*wnd) {
            if let Some(hdr) = create_soc_line(&ct, "left_frame_line", &*lf) {
                xml_init::create_static(&ct, "left_frame_line:title", Some(&*hdr), 0);
            }
            *d.soc.contacts_list.borrow_mut() =
                xml_init::create_scroll_view(&ct, "list", Some(&*lf));
        }
        if let Some(rf) = create_background(&ct, "right_frame_window", &*wnd) {
            create_soc_line(&ct, "right_frame_line", &*rf);
        }
        *d.soc.pages[3].borrow_mut() = Some(wnd);
    }
}

fn init_soc_stats_and_enc(this: &dyn Window, d: &PdaWndData) {
    if let Some(rk) = xml_init::load_ui_xml("stalkers_ranking.xml")
        && let Some(wnd) = xml_init::create_window(&rk, "main_wnd", Some(this))
    {
        if let Some(inf) = create_background(&rk, "info_frame_window", &*wnd) {
            if let Some(hdr) = create_soc_line(&rk, "info_frame_line", &*inf) {
                xml_init::create_static(&rk, "info_frame_line:title", Some(&*hdr), 0);
            }
            *d.soc.ranking_list.borrow_mut() =
                xml_init::create_scroll_view(&rk, "list", Some(&*inf));
        }
        if let Some(ch) = create_background(&rk, "chicon_frame_window", &*wnd) {
            create_soc_line(&rk, "chicon_frame_line", &*ch);
        }
        *d.soc.pages[4].borrow_mut() = Some(wnd);
    }
    if let Some(st) = xml_init::load_ui_xml("actor_statistic.xml")
        && let Some(wnd) = xml_init::create_window(&st, "main_wnd", Some(this))
    {
        if let Some(ch) = create_background(&st, "chicon_frame_window", &*wnd) {
            create_soc_line(&st, "chicon_frame_line", &*ch);
            *d.soc.stats_master.borrow_mut() =
                xml_init::create_scroll_view(&st, "master_list", Some(&*ch));
        }
        if let Some(inf) = create_background(&st, "info_frame_window", &*wnd) {
            create_soc_line(&st, "info_frame_line", &*inf);
            xml_init::create_static(&st, "article_header_static", Some(&*inf), 0);
            *d.soc.stats_detail.borrow_mut() =
                xml_init::create_scroll_view(&st, "detail_list", Some(&*inf));
        }
        *d.soc.pages[5].borrow_mut() = Some(wnd);
    }
    if let Some(en) = xml_init::load_ui_xml("encyclopedia.xml")
        && let Some(wnd) = xml_init::create_window(&en, "main_wnd", Some(this))
    {
        if let Some(rf) = create_background(&en, "right_frame_window", &*wnd) {
            if let Some(hdr) = create_soc_line(&en, "right_frame_line", &*rf) {
                xml_init::create_static(&en, "right_frame_line:title", Some(&*hdr), 0);
            }
            *d.soc.enc_list.borrow_mut() = create_soc_list(&en, "idx_list", &*rf, this);
        }
        if let Some(lf) = create_background(&en, "left_frame_window", &*wnd) {
            create_soc_line(&en, "left_frame_line", &*lf);
            *d.soc.enc_header.borrow_mut() =
                xml_init::create_static(&en, "article_header_static", Some(&*lf), 0);
            *d.soc.enc_info.borrow_mut() =
                xml_init::create_scroll_view(&en, "info_list", Some(&*lf));
        }
        *d.soc.pages[6].borrow_mut() = Some(wnd);
    }
}

fn soc_tab_index(id: &str) -> usize {
    match id {
        "eptTasks" | "0" => 0,
        "eptMap" | "1" => 1,
        "eptLogs" | "2" => 2,
        "eptContacts" | "3" => 3,
        "eptRanking" | "4" => 4,
        "5" => 5,
        "6" => 6,
        _ => 0,
    }
}

fn add_soc_text_row(list: &Wnd, text: &str, color: Color) {
    let w = list.get_desired_child_width().max(180.0);
    let item: Wnd = Static::new("soc_row");
    item.set_auto_delete(true);
    item.set_wnd_rect(Rect::new(0.0, 0.0, w, 20.0));
    if let Some(font) = with_ui(|ui| ui.fonts.get("letterica16").cloned()).flatten() {
        item.set_font(Some(font));
    }
    item.set_text_color(color);
    item.set_text_complex_mode(true);
    item.set_text(text);
    item.adjust_height_to_text();
    if item.get_height() < 18.0 {
        item.set_height(18.0);
    }
    list.add_window(&item, true);
}

fn rebuild_soc_tasks(d: &PdaWndData) {
    let Some(list) = part(&d.soc.tasks_list) else {
        return;
    };
    list.clear_view();
    let wanted_state = match part(&d.soc.tasks_tabs)
        .map(|t| t.get_active_id())
        .as_deref()
    {
        Some("1") => 2u32,
        Some("2") => 0u32,
        _ => 1u32,
    };
    let view = d.soc.view.borrow();
    for (_, title, state) in &view.tasks {
        if *state == wanted_state {
            let color = if *state == 1 {
                0xFFE7_A80C
            } else {
                0xFFB5_AA94
            };
            add_soc_text_row(&list, &translate(title), color);
        }
    }
}

fn rebuild_soc_diary(d: &PdaWndData) {
    let Some(lb) = part(&d.soc.diary_list) else {
        return;
    };
    lb.remove_all();
    let news_mode = part(&d.soc.diary_tabs).is_some_and(|t| t.get_active_id() == "1");
    if news_mode {
        for entry in d.shown_logs.borrow().iter().rev() {
            let (_, m, day, h, min) = split_time(entry.time_ms);
            let label = format!("{h:02}:{min:02} {day:02}.{m:02} {}", translate(&entry.text));
            lb.add_text_item(&label);
        }
    } else {
        for art in d.soc.view.borrow().articles.iter().filter(|a| a.journal) {
            lb.add_text_item(&translate(&art.name));
        }
    }
    if lb.get_size() > 0 {
        lb.set_selected_index(0);
    }
    rebuild_soc_diary_text(d);
}

fn rebuild_soc_diary_text(d: &PdaWndData) {
    let (Some(lb), Some(sv)) = (part(&d.soc.diary_list), part(&d.soc.diary_text)) else {
        return;
    };
    sv.clear_view();
    let idx = lb.get_selected_index();
    if idx < 0 {
        return;
    }
    let idx = idx as usize;
    let news_mode = part(&d.soc.diary_tabs).is_some_and(|t| t.get_active_id() == "1");
    if news_mode {
        if let Some(entry) = d.shown_logs.borrow().iter().rev().nth(idx) {
            add_soc_text_row(&sv, &translate(&entry.text), WHITE);
        }
    } else if let Some(art) = d
        .soc
        .view
        .borrow()
        .articles
        .iter()
        .filter(|a| a.journal)
        .nth(idx)
    {
        add_soc_text_row(&sv, &translate(&art.text), WHITE);
    }
}

fn rebuild_soc_contacts_and_ranks(d: &PdaWndData) {
    let view = d.soc.view.borrow();
    if let Some(list) = part(&d.soc.contacts_list) {
        list.clear_view();
        for c in &view.contacts {
            let line = format!(
                "{} — {} ({}, {})",
                translate(&c.name),
                translate(&c.community),
                translate(&c.rank),
                translate(&c.relation)
            );
            add_soc_text_row(&list, &line, 0xFFE1_E1FA);
        }
    }
    if let Some(list) = part(&d.soc.ranking_list) {
        list.clear_view();
        for r in &view.rankings {
            let line = format!("{:>2}. {} — {}", r.pos, translate(&r.name), r.points);
            let color = if r.is_actor { 0xFFFF_B4B4 } else { 0xFFB4_B4B4 };
            add_soc_text_row(&list, &line, color);
        }
    }
}

fn rebuild_soc_stats_and_enc(d: &PdaWndData) {
    {
        let view = d.soc.view.borrow();
        if let Some(master) = part(&d.soc.stats_master) {
            master.clear_view();
            for (label, val) in &view.stats {
                let line = format!("{}: {}", translate(label), val);
                add_soc_text_row(&master, &line, 0xFFE6_E6C8);
            }
        }
        if let Some(detail) = part(&d.soc.stats_detail) {
            detail.clear_view();
            for (key, cnt, pts) in &view.stat_details {
                let line = format!("{}: {} ({})", translate(key), cnt, pts);
                add_soc_text_row(&detail, &line, 0xFFD0_D0D0);
            }
        }
        if let Some(lb) = part(&d.soc.enc_list) {
            lb.remove_all();
            for art in view.articles.iter().filter(|a| !a.journal) {
                let label = if art.group.is_empty() {
                    translate(&art.name)
                } else {
                    format!("{} / {}", translate(&art.group), translate(&art.name))
                };
                lb.add_text_item(&label);
            }
            if lb.get_size() > 0 {
                lb.set_selected_index(0);
            }
        }
    }
    rebuild_soc_enc_text(d);
}

fn rebuild_soc_enc_text(d: &PdaWndData) {
    let (Some(lb), Some(sv)) = (part(&d.soc.enc_list), part(&d.soc.enc_info)) else {
        return;
    };
    sv.clear_view();
    let idx = lb.get_selected_index();
    let view = d.soc.view.borrow();
    let found = (idx >= 0).then(|| {
        view.articles
            .iter()
            .filter(|a| !a.journal)
            .nth(idx as usize)
    });
    if let Some(Some(art)) = found {
        if let Some(hdr) = part(&d.soc.enc_header) {
            hdr.set_text(&translate(&art.name));
        }
        add_soc_text_row(&sv, &translate(&art.text), WHITE);
    } else if let Some(hdr) = part(&d.soc.enc_header) {
        hdr.set_text("");
    }
}

fn handle_soc_message(d: &PdaWndData, sender: Option<&dyn Window>, message: i32) -> bool {
    let is = |p: &Part| match (sender, part(p)) {
        (Some(sender), Some(w)) => w.is(sender),
        _ => false,
    };
    if is(&d.soc.tasks_tabs) && message == msg::TAB_CHANGED {
        rebuild_soc_tasks(d);
        return true;
    }
    if is(&d.soc.diary_tabs) && message == msg::TAB_CHANGED {
        rebuild_soc_diary(d);
        return true;
    }
    if is(&d.soc.diary_list) && message == msg::LIST_ITEM_CLICKED {
        rebuild_soc_diary_text(d);
        return true;
    }
    if is(&d.soc.enc_list) && message == msg::LIST_ITEM_CLICKED {
        rebuild_soc_enc_text(d);
        return true;
    }
    false
}

/// The logs' page (pda_logs.xml): the period, its filters and buttons, and the
/// scrollable news/talk history.
fn init_logs_page(this: &dyn Window, logs: Rc<XmlReader>) {
    let d = data::<PdaWndData>(this);
    let logs_wnd = xml_init::create_window(&logs, "main_wnd", Some(this));
    if let Some(logs_wnd) = &logs_wnd {
        let page = &**logs_wnd;
        for s in ["background", "center_background"] {
            create_background(&logs, s, page);
        }
        for s in ["center_caption", "period_caption", "date_caption"] {
            xml_init::create_static(&logs, s, Some(page), 0);
        }
        *d.period.borrow_mut() = xml_init::create_static(&logs, "period", Some(page), 0);
        *d.logs_date.borrow_mut() = xml_init::create_static(&logs, "date", Some(page), 0);
        if let Some(c) = xml_init::create_check(&logs, "filter_news", Some(page)) {
            c.set_check(true);
            c.set_message_target(Some(this));
            *d.filter_news.borrow_mut() = Some(c);
        }
        if let Some(c) = xml_init::create_check(&logs, "filter_talk", Some(page)) {
            c.set_check(true);
            c.set_message_target(Some(this));
            *d.filter_talk.borrow_mut() = Some(c);
        }
        for b in ["btn_prev_period", "btn_next_period"] {
            xml_init::create_3t_button(&logs, b, Some(page), 0);
        }
        if logs.navigate_to_node("logs_list", 0).is_some() {
            *d.logs_list.borrow_mut() =
                xml_init::create_scroll_view(&logs, "logs_list", Some(page));
            *d.logs_xml.borrow_mut() = Some(logs);
        }
    }
    *d.logs_wnd.borrow_mut() = logs_wnd;
}

fn rebuild_logs_list(d: &PdaWndData) {
    let (Some(list), Some(xml)) = (part(&d.logs_list), d.logs_xml.borrow().clone()) else {
        return;
    };
    let show_news = part(&d.filter_news).is_none_or(|c| c.get_check());
    let show_talk = part(&d.filter_talk).is_none_or(|c| c.get_check());
    list.clear_view();
    let Some(item_node) = xml.navigate_to_node("logs_item", 0) else {
        return;
    };
    let _scope = XmlScope::new(&xml, Some(item_node));
    for entry in d.shown_logs.borrow().iter().rev() {
        if (entry.talk && !show_talk) || (!entry.talk && !show_news) {
            continue;
        }
        let row: Wnd = PlainWindow::new("CUINewsItemWnd");
        row.set_auto_delete(true);
        xml_init::init_window(&xml, ".", 0, &*row, true);
        let rp = Some(&*row);
        let (_, month, day, hour, minute) = split_time(entry.time_ms);
        if let Some(dt) = xml_init::create_static(&xml, "date_static", rp, 0) {
            dt.set_text(&format!("{hour:02}:{minute:02} {day:02}.{month:02}"));
        }
        if let Some(cap) = xml_init::create_static(&xml, "caption_static", rp, 0) {
            cap.set_text(&translate(&entry.caption));
        }
        if let Some(txt) = xml_init::create_static(&xml, "text_static", rp, 0) {
            txt.set_text(&translate(&entry.text));
            txt.adjust_height_to_text();
            let needed = txt.get_wnd_pos().y + txt.get_height() + 4.0;
            if needed > row.get_height() {
                row.set_height(needed);
            }
        }
        if let Some(img) = xml_init::create_static(&xml, "image", rp, 0)
            && !entry.texture.is_empty()
        {
            img.init_texture(&entry.texture);
            let r = entry.texture_rect;
            if r[2] > r[0] && r[3] > r[1] {
                img.set_texture_rect(Rect::new(r[0], r[1], r[2], r[3]));
            }
            img.set_stretch_texture(true);
        }
        list.add_window(&row, true);
    }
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
        let Some(xml) = xml_init::load_ui_xml("pda.xml") else {
            return false;
        };
        xml_init::init_window(&xml, "main", 0, this, true);
        xml_init::create_static(&xml, "background_static", Some(this), 0);

        // The tabs' pages, under the frame's top (they're drawn in the PDA's screen).
        if xml.node_exist("timer_frame_line", 0) {
            init_soc_pda(this, &xml);
        } else {
            if let Some(tasks) = xml_init::load_ui_xml("pda_tasks.xml") {
                init_tasks_page(this, &tasks);
            }
            if let Some(fw) = xml_init::load_ui_xml("pda_fraction_war.xml") {
                init_fraction_war_page(this, &fw);
            }
            if let Some(ranking) = xml_init::load_ui_xml("pda_ranking.xml") {
                init_ranking_page(this, Rc::new(ranking));
            }
            if let Some(logs) = xml_init::load_ui_xml("pda_logs.xml") {
                init_logs_page(this, Rc::new(logs));
            }
            // Over the pages: the noise, caption, clock and close button.
            xml_init::create_static(&xml, "noice_static", Some(this), 0);
            *d.caption.borrow_mut() =
                xml_init::create_static(&xml, "caption_static", Some(this), 0);
            *d.clock.borrow_mut() = xml_init::create_static(&xml, "clock_wnd", Some(this), 0);
            *d.close_button.borrow_mut() =
                xml_init::create_3t_button(&xml, "close_button", Some(this), 0);
        }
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
        if let Some(full_map) = part(&d.soc.full_map) {
            full_map.set_map_actor(actor.clone());
        }
        *d.actor.borrow_mut() = actor;
    }

    /// Sets the active tab: "eptTasks", "eptRanking", "eptLogs", or SoC's 7 tabs.
    fn set_active_pda_tab(&self, id: &str) {
        let d = self.pda();
        if d.soc.mode.get() {
            let idx = soc_tab_index(id);
            let tab_id = idx.to_string();
            *d.active_tab.borrow_mut() = tab_id.clone();
            if let Some(tabs) = part(&d.tabs)
                && tabs.get_active_id() != tab_id
            {
                tabs.set_active_tab(&tab_id);
            }
            for (i, page) in d.soc.pages.iter().enumerate() {
                if let Some(page) = part(page) {
                    page.show(i == idx);
                }
            }
            if idx == 0
                && let Some(map) = part(&d.map)
            {
                map.view_actor();
            } else if idx == 1
                && let Some(full_map) = part(&d.soc.full_map)
            {
                full_map.view_actor();
            }
            return;
        }
        *d.active_tab.borrow_mut() = id.to_string();
        if let Some(tabs) = part(&d.tabs)
            && tabs.get_active_id() != id
        {
            tabs.set_active_tab(id);
        }
        for (page, name) in [
            (&d.task_wnd, "eptTasks"),
            (&d.fraction_war.wnd, "eptFractionWar"),
            (&d.ranking_wnd, "eptRanking"),
            (&d.logs_wnd, "eptLogs"),
        ] {
            if let Some(page) = part(page) {
                page.show(id == name);
            }
        }
        if let Some(caption) = part(&d.caption) {
            caption.set_text(&translate(match id {
                "eptFractionWar" => "pda_btn_fractionwar",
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
        if d.second_caption.borrow().is_some() {
            show(&d.story_caption, &d.story_icon, storyline);
            show(&d.second_caption, &d.second_icon, secondary);
        } else {
            // CoP's `pda_tasks.xml` displays whichever active quest is selected in
            // `storyline_task_item` and lists all quests in `second_task_wnd`.
            let top = if storyline.has { storyline } else { secondary };
            show(&d.story_caption, &d.story_icon, top);
        }
    }

    /// Populates the expandable `CUITaskListWnd` (`second_task_wnd`).
    fn set_secondary_tasks(&self, entries: &[TaskListEntry]) {
        let this = self.as_window();
        let d = self.pda();
        if *d.shown_task_entries.borrow() == entries {
            return;
        }
        *d.shown_task_entries.borrow_mut() = entries.to_vec();
        if let Some(counter) = part(&d.second_task_counter) {
            counter.set_text(&entries.len().to_string());
        }
        let Some(list) = part(&d.second_task_list) else {
            return;
        };
        list.clear_view();
        d.second_task_rows.borrow_mut().clear();
        let font = with_ui(|ui| ui.fonts.get("letterica18").cloned()).flatten();
        for entry in entries {
            let row: Wnd = PlainWindow::new("CUITaskListItem");
            row.set_auto_delete(true);
            row.set_wnd_rect(Rect::new(0.0, 0.0, 296.0, 32.0));
            if !entry.icon.is_empty() {
                let icon: Wnd = Static::new("st_story");
                icon.set_auto_delete(true);
                icon.set_wnd_rect(Rect::new(0.0, 4.0, 22.0, 24.0));
                icon.init_texture(&entry.icon);
                icon.set_stretch_texture(true);
                row.attach_child(&icon);
            }
            let btn: Wnd = Button3t::new("task_row_btn");
            btn.set_auto_delete(true);
            btn.set_wnd_rect(Rect::new(26.0, 0.0, 294.0, 30.0));
            if let Some(font) = font.clone() {
                btn.set_font(Some(font));
            }
            btn.set_text(&translate(&entry.title));
            btn.set_text_color(if entry.active {
                0xFFFF_FFFF
            } else {
                0xFFB8_B8B8
            });
            btn.set_message_target(Some(this));
            row.attach_child(&btn);
            list.add_window(&row, true);
            d.second_task_rows
                .borrow_mut()
                .push((entry.id.clone(), btn));
        }
    }

    /// Returns whether the layout shows a second task beside the storyline one (the
    /// game then keeps two active).
    fn has_secondary_task_item(&self) -> bool {
        self.pda().second_caption.borrow().is_some()
            || self.pda().second_task_wnd.borrow().is_some()
    }

    fn get_map(&self) -> Option<Wnd> {
        part(&self.pda().map)
    }

    fn set_map_spots(&self, spots: Vec<MapSpot>) {
        let d = self.pda();
        if let Some(full_map) = part(&d.soc.full_map) {
            full_map.set_spots(spots.clone());
        }
        if let Some(map) = part(&d.map) {
            map.set_spots(spots);
        }
    }

    fn set_soc_view(&self, view: &PdaSocView) {
        let d = self.pda();
        if !d.soc.mode.get() || *d.soc.view.borrow() == *view {
            return;
        }
        *d.soc.view.borrow_mut() = view.clone();
        rebuild_soc_tasks(d);
        rebuild_soc_diary(d);
        rebuild_soc_contacts_and_ranks(d);
        rebuild_soc_stats_and_enc(d);
    }

    fn has_fraction_war(&self) -> bool {
        self.pda().fraction_war.wnd.borrow().is_some()
            || self.pda().fraction_list.borrow().is_some()
    }

    fn set_faction_war(&self, view: &FactionWarView) {
        let d = self.pda();
        update_fraction_war_page(&d.fraction_war, view);
        rebuild_ranking_factions(d, view);
        for (slot, val) in d.stat_values.iter().zip(&view.stats) {
            if let Some(w) = part(slot) {
                w.set_text(val);
            }
        }
    }

    fn set_log_entries(&self, entries: &[PdaLogEntry]) {
        let d = self.pda();
        let show_news = part(&d.filter_news).is_none_or(|c| c.get_check());
        let show_talk = part(&d.filter_talk).is_none_or(|c| c.get_check());
        let mask = u8::from(show_news) | (u8::from(show_talk) << 1);
        if *d.shown_logs.borrow() == entries && d.shown_logs_mask.get() == mask {
            return;
        }
        *d.shown_logs.borrow_mut() = entries.to_vec();
        d.shown_logs_mask.set(mask);
        rebuild_logs_list(d);
        if d.soc.mode.get() {
            rebuild_soc_diary(d);
        }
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
    if show && !this.is_shown() {
        let active = d.active_tab.borrow().clone();
        if (active == "eptTasks" || active == "0")
            && let Some(map) = part(&d.map)
        {
            dialog_show(this, show);
            map.view_actor();
            play("interface\\pda\\pda_on");
            return;
        }
        if active == "1"
            && let Some(full_map) = part(&d.soc.full_map)
        {
            dialog_show(this, show);
            full_map.view_actor();
            play("interface\\pda\\pda_on");
            return;
        }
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
        clock.set_text(&format!("{hour:02}:{minute:02}"));
    }
    if let Some(period) = part(&d.period) {
        period.set_text(&format!("{day:02}.{month:02}.{year:04}"));
    }
    if let Some(date) = part(&d.logs_date) {
        date.set_text(&format!(
            "{hour:02}:{minute:02} {day:02}.{month:02}.{year:04}"
        ));
    }
    let actor = d.actor.borrow().clone();
    if let Some(actor) = actor {
        let (name, community, icon, money) = {
            let actor = actor.borrow();
            (
                actor.name.clone(),
                actor.community.clone(),
                actor.icon.clone(),
                actor.money,
            )
        };
        if let Some(rank_name) = part(&d.rank_name) {
            rank_name.set_text(&translate(&name));
        }
        if let Some(rank_comm) = part(&d.rank_community) {
            rank_comm.set_text(&translate(&community));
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
            money_value.set_text(&format!("{money} {currency}"));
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
    if is(&d.second_task_btn) && message == msg::BUTTON_CLICKED {
        if let Some(sec_wnd) = part(&d.second_task_wnd) {
            let next = !sec_wnd.is_shown();
            sec_wnd.show(next);
            play("interface\\pda\\pda_news");
        }
        return;
    }
    if is(&d.second_task_close) && message == msg::BUTTON_CLICKED {
        if let Some(sec_wnd) = part(&d.second_task_wnd) {
            sec_wnd.show(false);
        }
        return;
    }
    if message == msg::BUTTON_CLICKED
        && let Some(sender) = sender
    {
        let hit = d
            .second_task_rows
            .borrow()
            .iter()
            .find(|(_, btn)| btn.is(sender))
            .map(|(id, _)| id.clone());
        if let Some(task_id) = hit {
            if let Some(cb) = d.on_select_task.borrow().clone() {
                cb(&task_id);
            }
            return;
        }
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
    if (is(&d.filter_news) || is(&d.filter_talk))
        && matches!(message, msg::CHECK_BUTTON_SET | msg::CHECK_BUTTON_RESET)
    {
        let show_news = part(&d.filter_news).is_none_or(|c| c.get_check());
        let show_talk = part(&d.filter_talk).is_none_or(|c| c.get_check());
        d.shown_logs_mask
            .set(u8::from(show_news) | (u8::from(show_talk) << 1));
        rebuild_logs_list(d);
        return;
    }
    if d.soc.mode.get() && handle_soc_message(d, sender, message) {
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
