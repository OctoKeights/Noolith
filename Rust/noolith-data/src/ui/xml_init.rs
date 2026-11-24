//! Windows from their XML nodes. The port of
//! `Converter/NoolithData/src/Ui/UiXmlInit.cpp` (OpenXRay's `CUIXmlInit`): a
//! control's place, texture, text, colours and settings, read from the node at
//! a path as the games' layouts give them.
//!
//! A control is handed in as `&dyn Window`, and it has to be of the class the
//! function is for (the C++ takes a pointer of that class).

use crate::ui::controls::*;
use crate::ui::core::{
    Color, Font, Rect, Vec2, WHITE, color_a, color_argb, color_b, color_g, color_r, with_ui,
};
use crate::ui::input::key_code_from_name;
use crate::ui::window::*;
use crate::ui::xml::{XmlNode, XmlReader};
use std::f32::consts::PI;
use std::rc::Rc;

pub use crate::ui::drag_drop::init_drag_drop_list;
pub use crate::ui::helper::*;

/// Reads a node's children as `CUIXmlInit` does: with the node as the local
/// root while it lives, so that "text" means this node's <text> (not the first
/// same-named node's) when several nodes share a path and differ by index.
pub struct XmlScope<'a> {
    xml: &'a XmlReader,
    saved: Option<&'a XmlNode>,
}

impl<'a> XmlScope<'a> {
    pub fn new(xml: &'a XmlReader, node: Option<&'a XmlNode>) -> XmlScope<'a> {
        let saved = xml.local_root();
        xml.set_local_root(node);
        XmlScope { xml, saved }
    }
}

impl Drop for XmlScope<'_> {
    fn drop(&mut self) {
        self.xml.set_local_root(self.saved);
    }
}

fn parse_text_align(s: &str, def: TextAlign) -> TextAlign {
    match s {
        "c" => TextAlign::Center,
        "r" => TextAlign::Right,
        "l" => TextAlign::Left,
        _ => def,
    }
}

fn parse_v_text_align(s: &str, def: VTextAlign) -> VTextAlign {
    match s {
        "c" => VTextAlign::Center,
        "b" => VTextAlign::Bottom,
        "t" => VTextAlign::Top,
        _ => def,
    }
}

fn parse_alignment(s: &str) -> Alignment {
    match s {
        "c" => Alignment::Center,
        "r" => Alignment::Right,
        "t" => Alignment::Top,
        "b" => Alignment::Bottom,
        "l" => Alignment::Left,
        _ => Alignment::None,
    }
}

fn translate(id: &str) -> String {
    with_ui(|ui| ui.strings.translate(id)).unwrap_or_else(|| id.to_string())
}

fn warn_missing(xml: &XmlReader, path: &str) {
    with_ui(|ui| {
        ui.warn(&format!(
            "XML node {} not found in {}",
            path,
            xml.file_name()
        ))
    });
}

/// Loads one of the UI's files (from ui/), or `None` if it isn't there or there
/// is no UI.
pub fn load_ui_xml(file: &str) -> Option<XmlReader> {
    let mut xml = XmlReader::new();
    with_ui(|ui| ui.load_xml(&mut xml, file, "ui"))
        .unwrap_or(false)
        .then_some(xml)
}

/// Returns a node's colour: its `color` by name, or its a, r, g and b over the
/// default's.
pub fn get_color_of(xml: &XmlReader, node: Option<&XmlNode>, def: Color) -> Color {
    if node.is_none() {
        return def;
    }
    let name = xml.read_attrib_of(node, "color", "");
    if !name.is_empty()
        && let Some(named) = with_ui(|ui| ui.colors.find(&name)).flatten()
    {
        return named;
    }
    let a = xml.read_attrib_int_of(node, "a", color_a(def) as i32);
    let r = xml.read_attrib_int_of(node, "r", color_r(def) as i32);
    let g = xml.read_attrib_int_of(node, "g", color_g(def) as i32);
    let b = xml.read_attrib_int_of(node, "b", color_b(def) as i32);
    color_argb(
        a as u32 & 0xFF,
        r as u32 & 0xFF,
        g as u32 & 0xFF,
        b as u32 & 0xFF,
    )
}

pub fn get_color(xml: &XmlReader, path: &str, index: i32, def: Color) -> Color {
    get_color_of(xml, xml.navigate_to_node(path, index), def)
}

/// Returns `font=` and the colour of a node (`InitFont`). There may be no font.
pub fn init_font(xml: &XmlReader, path: &str, index: i32) -> (Color, Option<Rc<Font>>) {
    let node = xml.navigate_to_node(path, index);
    let color = get_color_of(xml, node, WHITE);
    let name = xml.read_attrib_of(node, "font", "");
    let font = if name.is_empty() {
        None
    } else {
        with_ui(|ui| ui.font_by_name(&name)).flatten()
    };
    (color, font)
}

pub fn init_alignment(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    w.set_alignment(parse_alignment(&xml.read_attrib(
        path,
        index,
        "alignment",
        "",
    )));
    true
}

/// Reads a window. With `fatal`, a missing node is warned of.
pub fn init_window(xml: &XmlReader, path: &str, index: i32, w: &dyn Window, fatal: bool) -> bool {
    let Some(node) = xml.navigate_to_node(path, index) else {
        if fatal {
            warn_missing(xml, path);
        }
        return false;
    };
    let node = Some(node);
    let (x, y) = (
        xml.read_attrib_flt_of(node, "x", 0.0),
        xml.read_attrib_flt_of(node, "y", 0.0),
    );
    let (width, height) = (
        xml.read_attrib_flt_of(node, "width", 0.0),
        xml.read_attrib_flt_of(node, "height", 0.0),
    );
    w.set_wnd_pos(Vec2::new(x, y));
    w.set_wnd_size(Vec2::new(width, height));
    w.set_alignment(parse_alignment(&xml.read_attrib_of(node, "alignment", "")));
    let name = node
        .and_then(|n| n.child("window_name", 0))
        .map_or_else(String::new, |n| xml.read_of(Some(n), ""));
    if !name.is_empty() {
        w.set_window_name(&name);
    }
    init_auto_static_group(xml, path, index, w);
    true
}

/// Makes every <auto_static> and <auto_frameline> child a static or frame line
/// of `w`.
pub fn init_auto_static_group(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    let Some(node) = xml.navigate_to_node(path, index) else {
        return false;
    };
    let (mut statics, mut lines) = (0, 0);
    let _scope = XmlScope::new(xml, Some(node));
    for child in &node.children {
        if child.name == "auto_static" {
            let saved_name = format!("auto_static_{statics}");
            let s: Wnd = Static::new(&saved_name);
            s.set_auto_delete(true);
            init_static(xml, "auto_static", statics, &*s, false, false);
            statics += 1;
            s.set_window_name(&saved_name);
            w.attach_child(&s);
        } else if child.name == "auto_frameline" {
            let f: Wnd = FrameLine::new(&format!("auto_frameline_{lines}"));
            f.set_auto_delete(true);
            init_frame_line(xml, "auto_frameline", lines, &*f);
            lines += 1;
            w.attach_child(&f);
        }
    }
    true
}

pub fn init_text(xml: &XmlReader, path: &str, index: i32, text: &mut TextLines) -> bool {
    let Some(node) = xml.navigate_to_node(path, index) else {
        return false;
    };
    let (color, font) = init_font(xml, path, index);
    if font.is_some() {
        text.set_font(font);
    }
    text.set_text_color(color);
    let n = Some(node);
    // Only given alignments change what the control set (a button's centred text
    // stays centred).
    text.set_text_alignment(parse_text_align(
        &xml.read_attrib_of(n, "align", ""),
        text.get_text_alignment(),
    ));
    text.set_v_text_alignment(parse_v_text_align(
        &xml.read_attrib_of(n, "vert_align", ""),
        text.get_v_text_alignment(),
    ));
    text.set_text_complex_mode(xml.read_attrib_int_of(n, "complex_mode", 0) != 0);
    let offset = text.get_text_offset();
    text.set_text_offset(Vec2::new(
        xml.read_attrib_flt_of(n, "x", offset.x),
        xml.read_attrib_flt_of(n, "y", offset.y),
    ));
    if !node.text.is_empty() {
        text.set_text(&translate(&node.text));
    }
    true
}

/// Reads the <text> of a control's node into the static `w`.
fn init_text_of(xml: &XmlReader, node: &XmlNode, w: &dyn Window) {
    if node.child("text", 0).is_some() {
        let _scope = XmlScope::new(xml, Some(node));
        with_text_of(w, |t| init_text(xml, "text", 0, t));
    }
}

pub fn init_texture(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    // The stretch setting holds with or without a texture in the layout (one may be
    // given later).
    w.set_stretch_texture(xml.read_attrib_int(path, index, "stretch", 0) != 0);
    let Some(node) = xml.navigate_from(xml.navigate_to_node(path, index), "texture", 0) else {
        return false;
    };
    let n = Some(node);
    let shader = xml.read_attrib_of(n, "shader", "hud\\default");
    if !node.text.is_empty() {
        w.init_texture_ex(&node.text, &shader);
    }
    let (x, y) = (
        xml.read_attrib_flt_of(n, "x", 0.0),
        xml.read_attrib_flt_of(n, "y", 0.0),
    );
    let (width, height) = (
        xml.read_attrib_flt_of(n, "width", 0.0),
        xml.read_attrib_flt_of(n, "height", 0.0),
    );
    if width != 0.0 && height != 0.0 {
        w.set_texture_rect(Rect::new(x, y, x + width, y + height));
    }
    w.set_stretch_texture(xml.read_attrib_int(path, index, "stretch", 0) != 0);
    w.set_texture_color(get_color_of(xml, n, WHITE));
    true
}

pub fn init_texture_offset(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    let node = xml.navigate_from(xml.navigate_to_node(path, index), "texture_offset", 0);
    if node.is_none() {
        return false;
    }
    w.set_texture_offset(
        xml.read_attrib_flt_of(node, "x", 0.0),
        xml.read_attrib_flt_of(node, "y", 0.0),
    );
    true
}

/// Reads a static. `text_wnd` is for a text window, which has no texture.
pub fn init_static(
    xml: &XmlReader,
    path: &str,
    index: i32,
    w: &dyn Window,
    fatal: bool,
    text_wnd: bool,
) -> bool {
    if !init_window(xml, path, index, w, fatal) {
        return false;
    }
    let Some(node) = xml.navigate_to_node(path, index) else {
        return false;
    };
    if !text_wnd {
        init_texture(xml, path, index, w);
        init_texture_offset(xml, path, index, w);
    }
    init_text_of(xml, node, w);
    let n = Some(node);
    let mirror = match xml.read_attrib_of(n, "mirror", "").as_str() {
        "h" => Some(Mirror::Horizontal),
        "v" => Some(Mirror::Vertical),
        "b" => Some(Mirror::Both),
        _ => None,
    };
    if let Some(mirror) = mirror {
        w.st().item.borrow_mut().mirror = mirror;
    }
    if xml.read_attrib_int_of(n, "heading", 0) != 0 {
        w.enable_heading(true);
    }
    if node.attribute("heading_angle").is_some() {
        w.enable_heading(true);
        w.set_const_heading(true);
        w.set_heading(xml.read_attrib_flt_of(n, "heading_angle", 0.0) * PI / 180.0);
    }
    if xml.read_attrib_int_of(n, "complex_mode", 0) != 0 {
        w.set_text_complex_mode(true);
    }
    let hint = xml.read_attrib_of(n, "hint", "");
    if !hint.is_empty() {
        w.set_hint(&translate(&hint));
    }
    true
}

pub fn init_button(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    if !init_static(xml, path, index, w, true, false) {
        return false;
    }
    let accel = xml.read_attrib(path, index, "accel", "");
    let accel_ext = xml.read_attrib(path, index, "accel_ext", "");
    if !accel.is_empty() {
        w.add_accelerator(key_code_from_name(&accel));
    }
    if !accel_ext.is_empty() {
        w.add_accelerator(key_code_from_name(&accel_ext));
    }
    let hint = xml.read_attrib(path, index, "hint", "");
    if !hint.is_empty() {
        w.set_button_hint(&translate(&hint));
    }
    true
}

/// Reads the three button-state textures from <texture> (base + _e/_d/_t/_h) or
/// <texture_e> and the like.
pub fn init_multi_texture(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    let Some(node) = xml.navigate_to_node(path, index) else {
        return false;
    };
    if let Some(base) = node
        .child("texture", 0)
        .filter(|base| !base.text.is_empty())
    {
        w.init_3t_texture(&base.text);
        return true;
    }
    let mut any = false;
    for (name, state) in [
        ("texture_e", S_ENABLED),
        ("texture_t", S_TOUCHED),
        ("texture_d", S_DISABLED),
        ("texture_h", S_HIGHLIGHTED),
    ] {
        if let Some(n) = node.child(name, 0).filter(|n| !n.text.is_empty()) {
            w.init_state_texture(state, &n.text);
            any = true;
        }
    }
    any
}

/// Reads the per-state text colours of a node's <text_color>.
fn init_state_text_colors(xml: &XmlReader, node: &XmlNode, w: &dyn Window) {
    for (name, state) in [
        ("e", S_ENABLED),
        ("d", S_DISABLED),
        ("t", S_TOUCHED),
        ("h", S_HIGHLIGHTED),
    ] {
        if let Some(n) = xml.navigate_from(Some(node), &format!("text_color:{name}"), 0) {
            w.set_state_text_color(state, get_color_of(xml, Some(n), WHITE));
        }
    }
}

pub fn init_3t_button(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    let Some(node) = xml.navigate_to_node(path, index) else {
        warn_missing(xml, path);
        return false;
    };
    let n = Some(node);
    w.set_frame_mode(xml.read_attrib_int_of(n, "frame_mode", 0) != 0);
    w.set_vertical(xml.read_attrib_int_of(n, "vertical", 0) != 0);
    init_window(xml, path, index, w, true);
    init_multi_texture(xml, path, index, w);
    init_texture_offset(xml, path, index, w);
    init_text_of(xml, node, w);
    init_state_text_colors(xml, node, w);
    if let Some(sound) = node.child("sound_h", 0) {
        w.set_sound_hover(&sound.text);
    }
    if let Some(sound) = node.child("sound_t", 0) {
        w.set_sound_click(&sound.text);
    }
    let accel = xml.read_attrib_of(n, "accel", "");
    let accel_ext = xml.read_attrib_of(n, "accel_ext", "");
    if !accel.is_empty() {
        w.add_accelerator(key_code_from_name(&accel));
    }
    if !accel_ext.is_empty() {
        w.add_accelerator(key_code_from_name(&accel_ext));
    }
    let hint = xml.read_attrib_of(n, "hint", "");
    if !hint.is_empty() {
        w.set_button_hint(&translate(&hint));
    }
    true
}

/// <options_item entry="r2_sun" group="mm_opt_video_adv"/>: the control's
/// console setting.
pub fn init_options_item(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    let node = xml.navigate_from(xml.navigate_to_node(path, index), "options_item", 0);
    if node.is_none() {
        return false;
    }
    w.assign_option_props(
        &xml.read_attrib_of(node, "entry", ""),
        &xml.read_attrib_of(node, "group", ""),
    );
    true
}

pub fn init_check(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    if !init_static(xml, path, index, w, true, true) {
        return false;
    }
    let node = xml.navigate_to_node(path, index);
    let texture = node
        .and_then(|n| n.child("texture", 0))
        .filter(|t| !t.text.is_empty());
    w.init_check_button(texture.map_or("ui_checker", |t| t.text.as_str()));
    if let Some(node) = node {
        init_state_text_colors(xml, node, w);
    }
    init_options_item(xml, path, index, w);
    true
}

pub fn init_frame_window(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    if !init_window(xml, path, index, w, true) {
        return false;
    }
    let texture = xml.navigate_from(xml.navigate_to_node(path, index), "texture", 0);
    if let Some(texture) = texture.filter(|t| !t.text.is_empty()) {
        w.init_frame_texture(&texture.text);
    }
    w.set_frame_color(get_color_of(xml, texture, WHITE));
    true
}

pub fn init_frame_line(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    let Some(node) = xml.navigate_to_node(path, index) else {
        return false;
    };
    let n = Some(node);
    w.set_line_vertical(xml.read_attrib_int_of(n, "vertical", 0) != 0);
    init_window(xml, path, index, w, true);
    let texture = node.child("texture", 0);
    if let Some(texture) = texture.filter(|t| !t.text.is_empty()) {
        w.init_line_texture(&texture.text);
    }
    w.set_line_color(get_color_of(xml, texture, WHITE));
    w.set_line_stretch(xml.read_attrib_int_of(n, "stretch", 1) != 0);
    if node.child("title", 0).is_some() {
        let _scope = XmlScope::new(xml, n);
        init_static(xml, "title", 0, &*w.title(), false, false);
    }
    true
}

pub fn init_progress_bar(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    let Some(node) = xml.navigate_to_node(path, index) else {
        return false;
    };
    let n = Some(node);
    init_window(xml, path, index, w, true);
    let mode = xml.read_attrib_of(n, "mode", "");
    let pb = w.pb();
    pb.mode.set(
        if xml.read_attrib_int_of(n, "horz", 0) != 0 || mode == "horz" {
            ProgressMode::Horizontal
        } else {
            match mode.as_str() {
                "back" => ProgressMode::Back,
                "down" => ProgressMode::Down,
                "from_center" => ProgressMode::FromCenter,
                "vert_from_center" => ProgressMode::VertFromCenter,
                "vert" => ProgressMode::Vertical,
                _ => ProgressMode::Horizontal,
            }
        },
    );
    w.set_progress_range(
        xml.read_attrib_flt_of(n, "min", 0.0),
        xml.read_attrib_flt_of(n, "max", 1.0),
    );
    pb.inertion.set(xml.read_attrib_flt_of(n, "inertion", 0.0));
    {
        let _scope = XmlScope::new(xml, n);
        // `CUIProgressBar::InitProgressBar`: the bar's pieces are the bar's size unless
        // they say otherwise.
        let progress = w.progress();
        init_static(xml, "progress", 0, &*progress, true, false);
        progress.set_stretch_texture(true);
        if node
            .child("progress", 0)
            .is_some_and(|p| p.attribute("width").is_none())
        {
            progress.set_wnd_pos(Vec2::default());
            progress.set_wnd_size(w.get_wnd_size());
        }
        if let Some(b) = node.child("background", 0) {
            let background = w.background();
            init_static(xml, "background", 0, &*background, false, false);
            background.set_stretch_texture(true);
            if b.attribute("width").is_none() {
                background.set_wnd_pos(Vec2::default());
                background.set_wnd_size(w.get_wnd_size());
            }
        }
        if node.child("min_color", 0).is_some() {
            pb.use_color.set(true);
            pb.min_color.set(get_color(xml, "min_color", 0, WHITE));
            pb.middle_color
                .set(get_color(xml, "middle_color", 0, WHITE));
            pb.max_color.set(get_color(xml, "max_color", 0, WHITE));
        }
    }
    w.set_progress_pos(xml.read_attrib_flt_of(n, "pos", 0.0));
    true
}

pub fn init_scroll_view(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    let Some(node) = xml.navigate_to_node(path, index) else {
        warn_missing(xml, path);
        return false;
    };
    let n = Some(node);
    init_window(xml, path, index, w, true);
    let sv = w.sv();
    sv.right_indent
        .set(xml.read_attrib_flt_of(n, "right_ident", 0.0));
    sv.left_indent
        .set(xml.read_attrib_flt_of(n, "left_ident", 0.0));
    sv.up_indent
        .set(xml.read_attrib_flt_of(n, "top_indent", 0.0));
    sv.down_indent
        .set(xml.read_attrib_flt_of(n, "bottom_indent", 0.0));
    sv.vert_interval
        .set(xml.read_attrib_flt_of(n, "vert_interval", 0.0));
    sv.inverse_dir
        .set(xml.read_attrib_int_of(n, "inverse_dir", 0) != 0);
    *sv.scroll_bar_profile.borrow_mut() = xml.read_attrib_of(n, "scroll_profile", "default");
    sv.vert_flip
        .set(xml.read_attrib_int_of(n, "flip_vert", 0) != 0);
    let always = xml.read_attrib_of(n, "always_show_scroll", "1");
    sv.fixed_scroll_bar
        .set(!(always == "0" || always == "false"));
    sv.items_selectable
        .set(xml.read_attrib_int_of(n, "can_select", 0) != 0);
    w.init_scroll_view();
    // Child <text> nodes become statics in the view.
    let texts = node.child_count("text");
    let _scope = XmlScope::new(xml, n);
    for i in 0..texts {
        let s: Wnd = Static::new("text");
        s.set_text_complex_mode(true);
        s.set_wnd_size(Vec2::new(w.get_desired_child_width(), 0.0));
        with_text_of(&*s, |t| init_text(xml, "text", i, t));
        s.adjust_height_to_text();
        w.add_window(&s, true);
    }
    true
}

pub fn init_list_box(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    if !init_scroll_view(xml, path, index, w) {
        return false;
    }
    let node = xml.navigate_to_node(path, index);
    let lb = w.lb();
    lb.item_height
        .set(xml.read_attrib_flt_of(node, "item_height", 20.0));
    if node.is_some_and(|n| n.child("font", 0).is_some()) {
        let _scope = XmlScope::new(xml, node);
        let (color, font) = init_font(xml, "font", 0);
        *lb.font.borrow_mut() = font;
        lb.text_color.set(color);
    }
    true
}

pub fn init_tab_control(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    let Some(node) = xml.navigate_to_node(path, index) else {
        return false;
    };
    init_window(xml, path, index, w, true);
    init_options_item(xml, path, index, w);
    w.tab()
        .radio
        .set(xml.read_attrib_int_of(Some(node), "radio", 0) != 0);
    let buttons = node.child_count("button");
    let _scope = XmlScope::new(xml, Some(node));
    for i in 0..buttons {
        let b: Wnd = Button3t::new("tab_button");
        init_3t_button(xml, "button", i, &*b);
        let mut id = xml.read_attrib("button", i, "id", "");
        if id.is_empty() {
            id = i.to_string();
        }
        w.add_tab(&b, &id);
    }
    true
}

pub fn init_edit_box(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    let Some(node) = xml.navigate_to_node(path, index) else {
        return false;
    };
    let n = Some(node);
    init_window(xml, path, index, w, true);
    if let Some(texture) = node.child("texture", 0).filter(|t| !t.text.is_empty()) {
        w.init_line_texture(&texture.text);
    }
    let text = w.text_static();
    init_text_of(xml, node, &*text);
    text.set_wnd_size(w.get_wnd_size());
    if let Some(e) = xml.navigate_from(n, "text_color:e", 0) {
        w.set_edit_text_color(get_color_of(xml, Some(e), WHITE));
    }
    let eb = w.eb();
    eb.max_symbols
        .set(xml.read_attrib_int_of(n, "max_symb_count", 0));
    eb.numbers_only
        .set(xml.read_attrib_int_of(n, "num_only", 0) != 0);
    eb.read_only
        .set(xml.read_attrib_int_of(n, "read_only", 0) != 0);
    eb.file_name_mode
        .set(xml.read_attrib_int_of(n, "file_name_mode", 0) != 0);
    eb.password
        .set(xml.read_attrib_int_of(n, "password", 0) != 0);
    if (eb.numbers_only.get() || eb.read_only.get() || eb.file_name_mode.get() || eb.password.get())
        && eb.max_symbols.get() == 0
    {
        eb.max_symbols.set(32);
    }
    true
}

pub fn init_combo_box(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    let Some(node) = xml.navigate_to_node(path, index) else {
        return false;
    };
    let n = Some(node);
    let cb = w.cb();
    cb.list_length
        .set(xml.read_attrib_int_of(n, "list_length", 4));
    init_window(xml, path, index, w, true);
    init_options_item(xml, path, index, w);
    if node.child("list_font", 0).is_some() {
        let _scope = XmlScope::new(xml, n);
        let (color, font) = init_font(xml, "list_font", 0);
        *cb.list_font.borrow_mut() = font;
        cb.list_font_color.set(color);
    }
    w.init_combo_box(w.get_wnd_pos(), w.get_width());
    let (mut e, mut d) = (WHITE, 0xFFAA_AAAA);
    if let Some(node) = xml.navigate_from(n, "text_color:e", 0) {
        e = get_color_of(xml, Some(node), WHITE);
    }
    if let Some(node) = xml.navigate_from(n, "text_color:d", 0) {
        d = get_color_of(xml, Some(node), d);
    }
    w.set_combo_text_color(e, d);
    true
}

pub fn init_track_bar(xml: &XmlReader, path: &str, index: i32, w: &dyn Window) -> bool {
    let Some(node) = xml.navigate_to_node(path, index) else {
        return false;
    };
    let n = Some(node);
    init_window(xml, path, index, w, true);
    w.init_track_bar(w.get_wnd_pos(), w.get_wnd_size());
    let tb = w.tb();
    tb.is_integer
        .set(xml.read_attrib_int_of(n, "is_integer", 0) != 0);
    init_options_item(xml, path, index, w);
    tb.invert.set(xml.read_attrib_int_of(n, "invert", 0) != 0);
    tb.step.set(xml.read_attrib_flt_of(n, "step", 0.1));
    let (min, max) = (
        xml.read_attrib_flt_of(n, "min", 0.0),
        xml.read_attrib_flt_of(n, "max", 0.0),
    );
    if max > min {
        w.set_opt_f_bounds(min, max);
    }
    if node.child("output_wnd", 0).is_some() {
        let _scope = XmlScope::new(xml, n);
        let out: Wnd = Static::new("output_wnd");
        out.set_auto_delete(true);
        init_static(xml, "output_wnd", 0, &*out, false, false);
        out.enable(false);
        w.attach_child(&out);
        *tb.output_window.borrow_mut() = Some(out);
        let format = xml.read_attrib("output_wnd", 0, "format", "");
        if !format.is_empty() {
            *tb.output_format.borrow_mut() = format;
        }
    }
    true
}
