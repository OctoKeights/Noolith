//! The UI core's shared parts. The port of
//! `Converter/NoolithData/src/Ui/UiCore.cpp`, the counterpart of OpenXRay's
//! UICore (xrUICore/ui_base) with its texture descriptions
//! (`CUITextureMaster`), fonts (`CFontManager`, `CGameFont`), string table and
//! colour definitions. It has the resources every window draws with, the
//! cursor, the clock, and the draw list the front end renders.
//!
//! Coordinates: the games' UI is laid out in a 1024x768 space stretched over
//! the whole screen (`UI_BASE_WIDTH` x `UI_BASE_HEIGHT`), and the front end
//! scales the draw list to pixels.
//!
//! Text is a game string (see [`crate::text`]): its chars are the bytes of the
//! file, UTF-8 in the string tables.
//!
//! The C++ windows reach the context through a global (`UI()`, set by the
//! context's constructor). Here the context the windows use is an
//! `Rc<RefCell<Context>>` (a [`UiRef`]) that [`Context::new_shared`] makes and
//! registers as the thread's current one. The windows borrow it for a statement
//! at a time with [`with_ui`], never across a call into a window. What a host
//! puts into the context to be called (`play_sound`, `texture_size`, the string
//! table's `action_key`) is called with the context borrowed, so it must not
//! reach for it.

use crate::console::Console;
use crate::cpp::{max_f32, min_f32};
use crate::ini::{Ini, IniFiles};
use crate::paths::{path_from_utf8, path_to_utf8};
use crate::text::{
    atof, continuation_count, cp1251_byte, from_game_bytes, strtol, strtoul, to_game_bytes,
};
use crate::ui::window::OptionsManager;
use crate::ui::xml::{XmlNode, XmlReader, parse_xml};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

pub const BASE_WIDTH: f32 = 1024.0;
pub const BASE_HEIGHT: f32 = 768.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub fn new(x: f32, y: f32) -> Vec2 {
        Vec2 { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl Rect {
    pub fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Rect {
        Rect { x1, y1, x2, y2 }
    }

    pub fn width(&self) -> f32 {
        self.x2 - self.x1
    }

    pub fn height(&self) -> f32 {
        self.y2 - self.y1
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x1 && x <= self.x2 && y >= self.y1 && y <= self.y2
    }

    pub fn contains_point(&self, p: &Vec2) -> bool {
        self.contains(p.x, p.y)
    }

    pub fn intersects(&self, o: &Rect) -> bool {
        !(o.x1 > self.x2 || o.x2 < self.x1 || o.y1 > self.y2 || o.y2 < self.y1)
    }
}

/// A colour as X-Ray keeps it: 0xAARRGGBB.
pub type Color = u32;

pub const fn color_argb(a: u32, r: u32, g: u32, b: u32) -> Color {
    (a << 24) | (r << 16) | (g << 8) | b
}

pub const fn color_a(c: Color) -> u32 {
    (c >> 24) & 0xFF
}

pub const fn color_r(c: Color) -> u32 {
    (c >> 16) & 0xFF
}

pub const fn color_g(c: Color) -> u32 {
    (c >> 8) & 0xFF
}

pub const fn color_b(c: Color) -> u32 {
    c & 0xFF
}

pub const WHITE: Color = 0xFFFF_FFFF;

/// A file's text, or `None` if there is none.
pub type ReadFile = dyn Fn(&str) -> Option<String>;
/// The files of a folder that a mask ("*.xml") matches, names only.
pub type ListFiles = dyn Fn(&str, &str) -> Vec<String>;

/// File access rooted at a game's converted data ("configs/ui/x.xml",
/// "textures/ui/x.ini").
#[derive(Clone)]
pub struct FileSystem {
    pub read: Rc<ReadFile>,
    pub list: Rc<ListFiles>,
}

impl Default for FileSystem {
    /// Makes one with no files.
    fn default() -> FileSystem {
        FileSystem {
            read: Rc::new(|_| None),
            list: Rc::new(|_, _| Vec::new()),
        }
    }
}

impl std::fmt::Debug for FileSystem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("FileSystem")
    }
}

impl FileSystem {
    pub fn read(&self, path: &str) -> Option<String> {
        (self.read)(path)
    }

    pub fn list(&self, folder: &str, mask: &str) -> Vec<String> {
        (self.list)(folder, mask)
    }
}

impl IniFiles for FileSystem {
    fn read(&self, path: &str) -> Option<String> {
        (self.read)(path)
    }
    fn list(&self, folder: &str, mask: &str) -> Vec<String> {
        (self.list)(folder, mask)
    }
}

use crate::paths::slashes;

/// A wildcard match with '*' and '?' only, in any case.
fn wildcard_match(mask: &str, name: &str) -> bool {
    let (mask, name) = (mask.as_bytes(), name.as_bytes());
    let (mut m, mut n) = (0, 0);
    let mut star = None;
    let mut matched = 0;
    while n < name.len() {
        if m < mask.len() && (mask[m] == b'?' || mask[m].eq_ignore_ascii_case(&name[n])) {
            m += 1;
            n += 1;
        } else if m < mask.len() && mask[m] == b'*' {
            star = Some(m);
            m += 1;
            matched = n;
        } else if let Some(star) = star {
            m = star + 1;
            matched += 1;
            n = matched;
        } else {
            return false;
        }
    }
    while m < mask.len() && mask[m] == b'*' {
        m += 1;
    }
    m == mask.len()
}

fn trim_blank(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\r', '\n'])
}

/// Splits "a, b, c" at its commas, with each piece trimmed.
fn split_list(s: &str) -> Vec<&str> {
    s.split(',').map(trim_blank).collect()
}

/// Returns a file system on disk under a root folder.
pub fn disk_file_system(root: &str) -> FileSystem {
    let base = path_from_utf8(root);
    let list_base = base.clone();
    FileSystem {
        read: Rc::new(move |path: &str| {
            std::fs::read(base.join(path_from_utf8(&slashes(path))))
                .ok()
                .map(|bytes| from_game_bytes(&bytes))
        }),
        list: Rc::new(move |folder: &str, mask: &str| {
            let mut names = Vec::new();
            if let Ok(entries) = std::fs::read_dir(list_base.join(path_from_utf8(&slashes(folder))))
            {
                for entry in entries.flatten() {
                    if !entry.path().is_file() {
                        continue;
                    }
                    let name = path_to_utf8(std::path::Path::new(&entry.file_name()));
                    if wildcard_match(mask, &name) {
                        names.push(name);
                    }
                }
            }
            names.sort();
            names
        }),
    }
}

/// A texture description entry: a named rectangle (texels) of a texture file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextureInfo {
    /// Without an extension, such as "ui\ui_common".
    pub file: String,
    /// In logical UI texels (`x, y, x + width, y + height`).
    pub rect: Rect,
    /// Enhanced Edition (`ng_use="1"`) atlas upscale factor (`ng_ratio`, default `1.0`).
    pub ng_ratio: f32,
}

impl TextureInfo {
    /// Returns `self.rect` multiplied by `self.ng_ratio` for physical `.ntex` UV lookup.
    pub fn scaled_rect(&self) -> Rect {
        let s = if self.ng_ratio > 0.0 {
            self.ng_ratio
        } else {
            1.0
        };
        Rect::new(
            self.rect.x1 * s,
            self.rect.y1 * s,
            self.rect.x2 * s,
            self.rect.y2 * s,
        )
    }
}

/// `CUITextureMaster`: the ids of the files in configs/ui/textures_descr.
#[derive(Clone, Debug, Default)]
pub struct TextureMaster {
    textures: BTreeMap<String, TextureInfo>,
}

impl TextureMaster {
    /// Adds the <texture id x y width height/> entries of one texture file. The
    /// first definition of an id wins.
    fn add(&mut self, parent: &XmlNode, file_name: &str, ng_use: bool) {
        for t in parent.children.iter().filter(|t| t.name == "texture") {
            let Some(id) = t.attribute("id") else {
                continue;
            };
            let number = |a: &str| t.attribute(a).map_or(0.0, |v| atof(v) as f32);
            let (x, y) = (number("x"), number("y"));
            let ratio = if ng_use { number("ng_ratio") } else { 0.0 };
            let info = TextureInfo {
                file: file_name.to_string(),
                rect: Rect::new(x, y, x + number("width"), y + number("height")),
                ng_ratio: if ratio > 0.0 { ratio } else { 1.0 },
            };
            self.textures.entry(id.to_string()).or_insert(info);
        }
    }

    pub fn load(&mut self, fs: &FileSystem) {
        // `UICore::ReadTextureInfo`: every configs/ui/textures_descr/*.xml, <file
        // name="..."> with its textures.
        let mut any = false;
        for name in fs.list("configs/ui/textures_descr", "*.xml") {
            let Some(text) = fs.read(&format!("configs/ui/textures_descr/{name}")) else {
                continue;
            };
            let Some(root) = parse_xml(&text) else {
                continue;
            };
            any = true;
            for file in root.children.iter().filter(|file| file.name == "file") {
                if let Some(file_name) = file.attribute("name") {
                    let ng_use = file
                        .attribute("ng_use")
                        .is_some_and(|v| atof(v) > 0.0 || v.eq_ignore_ascii_case("true"));
                    self.add(file, file_name, ng_use);
                }
            }
        }
        if any {
            return;
        }
        // Shadow of Chernobyl has no textures_descr. Each description is a file of its
        // own in configs/ui (ui_iconstotal.xml, ui_common.xml, ...), with <file_name>
        // and the textures under the root, the form `CUITextureMaster::ParseShTexInfo`
        // reads there. The game parses the ones its windows name, and all of them are
        // taken here.
        for name in fs.list("configs/ui", "*.xml") {
            let Some(text) = fs
                .read(&format!("configs/ui/{name}"))
                .filter(|text| text.contains("<file_name>"))
            else {
                continue;
            };
            let Some(root) = parse_xml(&text) else {
                continue;
            };
            let Some(file_name) = root.child("file_name", 0) else {
                continue;
            };
            let file = trim_blank(&file_name.text);
            if !file.is_empty() {
                let ng_use = root
                    .attribute("ng_use")
                    .is_some_and(|v| atof(v) > 0.0 || v.eq_ignore_ascii_case("true"));
                self.add(&root, file, ng_use);
            }
        }
    }

    /// Returns the entry for an id, or `None` when the name is a texture file
    /// itself.
    pub fn find(&self, id: &str) -> Option<&TextureInfo> {
        self.textures.get(id)
    }

    pub fn count(&self) -> usize {
        self.textures.len()
    }
}

/// A glyph's place in its font's texture, in texels. The height is the font's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Glyph {
    pub x: f32,
    pub y: f32,
    pub width: f32,
}

/// `CGameFont`: a bitmap font, with its glyphs in a texture
/// (textures/ui/<name>.dds with <name>.ini).
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    /// Such as "graffiti22".
    pub name: String,
    /// Such as "ui\ui_font_graff_22_1024".
    pub texture: String,
    /// In texels.
    pub height: f32,
    /// Glyph texels to UI units (see `FontManager`).
    pub scale: f32,
    /// `CGameFont::vInterval.x`: the step to the next glyph, as a share of its
    /// width.
    pub interval: f32,
    pub multibyte: bool,
    /// 256 (by Windows-1251 code) or 65536.
    pub glyphs: Vec<Glyph>,
}

impl Default for Font {
    fn default() -> Font {
        Font {
            name: String::new(),
            texture: String::new(),
            height: 0.0,
            scale: 1.0,
            interval: 1.0,
            multibyte: false,
            glyphs: Vec::new(),
        }
    }
}

impl Font {
    /// Streams glyph codes decoded from a game UTF-8 string without heap
    /// allocations for strings up to 256 bytes (covering all HUD/UI labels).
    pub fn for_each_code(&self, utf8: &str, mut f: impl FnMut(u32)) {
        if utf8.is_empty() {
            return;
        }
        if utf8.is_ascii() {
            for &b in utf8.as_bytes() {
                f(u32::from(b));
            }
            return;
        }
        let mut stack = [0u8; 256];
        let heap;
        let bytes: &[u8] = if utf8.len() <= stack.len() {
            let mut len = 0usize;
            for c in utf8.chars() {
                stack[len] = if (c as u32) < 256 { c as u8 } else { b'?' };
                len += 1;
            }
            &stack[..len]
        } else {
            heap = to_game_bytes(utf8);
            &heap
        };
        if self.multibyte {
            let mut i = 0;
            while i < bytes.len() {
                let c = u32::from(bytes[i]);
                let mut cp = c;
                let mut n = 1;
                if (c >> 5) == 0x6 && i + 1 < bytes.len() {
                    cp = ((c & 0x1F) << 6) | (u32::from(bytes[i + 1]) & 0x3F);
                    n = 2;
                } else if (c >> 4) == 0xE && i + 2 < bytes.len() {
                    cp = ((c & 0x0F) << 12)
                        | ((u32::from(bytes[i + 1]) & 0x3F) << 6)
                        | (u32::from(bytes[i + 2]) & 0x3F);
                    n = 3;
                }
                f(cp & 0xFFFF);
                i += n;
            }
        } else {
            const UNKNOWN: u32 = 0xFFFD;
            let low_bits = |byte: u8, mask: u8| u32::from(byte & mask);
            let mut rest = bytes;
            while let [lead, tail @ ..] = rest {
                let (code, used) = match (continuation_count(*lead), tail) {
                    (Some(0), _) => (u32::from(*lead), 0),
                    (Some(1), &[second, ..]) => {
                        ((low_bits(*lead, 0x1F) << 6) | low_bits(second, 0x3F), 1)
                    }
                    (Some(2), &[second, third, ..]) => (
                        (low_bits(*lead, 0x0F) << 12)
                            | (low_bits(second, 0x3F) << 6)
                            | low_bits(third, 0x3F),
                        2,
                    ),
                    (Some(3), &[_, _, _, ..]) => (UNKNOWN, 3),
                    _ => (UNKNOWN, 0),
                };
                f(u32::from(cp1251_byte(code)));
                rest = &tail[used..];
            }
        }
    }

    /// Returns the text's glyph codes, from UTF-8.
    pub fn codes(&self, utf8: &str) -> Vec<u32> {
        let mut codes = Vec::with_capacity(utf8.len());
        self.for_each_code(utf8, |code| codes.push(code));
        codes
    }

    /// Returns the glyph of a code (Windows-1251 or 16-bit), or `None`.
    pub fn glyph(&self, code: u32) -> Option<&Glyph> {
        self.glyphs.get(code as usize)
    }

    /// Returns the width of a UTF-8 string, in UI units.
    pub fn width(&self, utf8: &str) -> f32 {
        let mut w = 0.0f32;
        let step = self.scale * self.interval;
        self.for_each_code(utf8, |code| {
            if let Some(g) = self.glyph(code) {
                w += g.width * step;
            }
        });
        w
    }

    /// Returns the font's height, in UI units.
    pub fn ui_height(&self) -> f32 {
        self.height * self.scale
    }
}

/// `CFontManager`: the fonts of configs/fonts.ltx, by their XML names
/// (arial_14, graffiti22, ...).
#[derive(Clone, Debug, Default)]
pub struct FontManager {
    fonts: BTreeMap<String, Rc<Font>>,
    warnings: Vec<String>,
}

/// `CFontManager::InitializeFonts`: the sections and their XML names
/// (`CUIXmlInitBase::InitFont`).
const FONT_ENTRIES: [(&str, &str); 11] = [
    ("hud_font_medium", "medium"),
    ("hud_font_di", "di"),
    ("ui_font_arial_14", "arial_14"),
    ("ui_font_graffiti19_russian", "graffiti19"),
    ("ui_font_graffiti22_russian", "graffiti22"),
    ("ui_font_letterica16_russian", "letterica16"),
    ("ui_font_letterica18_russian", "letterica18"),
    ("ui_font_graff_32", "graffiti32"),
    ("ui_font_graff_50", "graffiti50"),
    ("ui_font_letter_25", "letterica25"),
    ("stat_font", "small"),
];

/// Reads a character table's section of glyph rectangles ("code = x1, y1, x2,
/// y2"). Returns false if the table has no such section.
fn read_glyph_table(
    table: &Ini,
    font: &mut Font,
    section: &str,
    count: usize,
    width_is_span: bool,
) -> bool {
    let Some(s) = table.find_section(section) else {
        return false;
    };
    if let Some(h) = table.read_string(section, "height") {
        font.height = atof(h) as f32;
    }
    font.glyphs = vec![Glyph::default(); count];
    for item in &s.data {
        if item.name == "height" || !item.has_value {
            continue;
        }
        let code = strtoul(&item.name) as usize;
        if code >= count {
            continue;
        }
        let v = split_list(&item.value);
        if v.len() < 3 {
            continue;
        }
        let g = &mut font.glyphs[code];
        g.x = atof(v[0]) as f32;
        g.y = atof(v[1]) as f32;
        let x2 = atof(v[2]) as f32;
        g.width = if width_is_span {
            1.0 + x2 - g.x
        } else {
            x2 - g.x
        };
    }
    true
}

/// The font's texture for the screen height: texture800 up to 600 lines,
/// texture up to 1024, and otherwise texture1600, each falling back to the next
/// smaller one that exists.
fn font_texture(fonts_ltx: &Ini, section: &str, screen_height: f32) -> Option<String> {
    const KEYS: [&str; 3] = ["texture800", "texture", "texture1600"];
    let index = if screen_height <= 600.0 {
        0
    } else if screen_height <= 1024.0 {
        1
    } else {
        2
    };
    let mut texture_name = String::new();
    for key in KEYS[..=index].iter().rev() {
        if !texture_name.is_empty() {
            break;
        }
        if let Some(t) = fonts_ltx.read_string(section, key) {
            texture_name = t.to_string();
        }
    }
    (!texture_name.is_empty()).then_some(texture_name)
}

/// A character table of equal cells. [font_size] with a width: a grid of cells
/// that size, `cpl` to a line (`CGameFont::Initialize`'s last case, Call of
/// Pripyat's HUD fonts). Or [char widths]: a 16 by 16 grid of cells the font's
/// height. False when the table has neither.
fn read_cell_glyphs(table: &Ini, font: &mut Font) -> bool {
    let cell_width = table.read_string("font_size", "width");
    let has_widths = table.find_section("char widths").is_some();
    if let (false, Some(cell_width)) = (has_widths, cell_width) {
        let w = atof(cell_width) as f32;
        let per_line = table.read_string("font_size", "cpl").map_or(16, strtoul);
        font.height = table
            .read_string("font_size", "height")
            .map_or(w, |h| atof(h) as f32);
        if let Some(interval) = table.read_string("font_size", "interval") {
            font.interval = atof(interval) as f32;
        }
        font.glyphs = vec![Glyph::default(); 256];
        if per_line > 0 {
            for code in 0..256u32 {
                let g = &mut font.glyphs[code as usize];
                g.x = (code % per_line) as f32 * w;
                g.y = (code / per_line) as f32 * font.height;
                g.width = w;
            }
        }
        return true;
    }
    if !has_widths {
        return false;
    }
    if let Some(h) = table.read_string("char widths", "height") {
        font.height = atof(h) as f32;
    }
    font.glyphs = vec![Glyph::default(); 256];
    for code in 0..256u32 {
        let g = &mut font.glyphs[code as usize];
        g.x = (code % 16) as f32 * font.height;
        g.y = (code / 16) as f32 * font.height;
        if let Some(w) = table.read_string("char widths", &code.to_string()) {
            g.width = atof(w) as f32;
        }
    }
    true
}

impl FontManager {
    /// Loads the fonts for a screen height, picking texture800, texture or
    /// texture1600 as X-Ray does.
    pub fn load(&mut self, fs: &FileSystem, screen_height: f32) {
        self.fonts.clear();
        self.warnings.clear();
        let fonts_ltx = Ini::load("configs/fonts.ltx", fs);
        let localization = Ini::load("configs/localization.ltx", fs);
        let prefix = localization
            .read_string("string_table", "font_prefix")
            .unwrap_or("")
            .to_string();

        for (section, xml_name) in FONT_ENTRIES {
            if !fonts_ltx.section_exist(section) {
                continue;
            }
            let Some(texture_name) = font_texture(&fonts_ltx, section, screen_height) else {
                continue;
            };
            // The character table: <texture><prefix>.ini, or without the language prefix.
            let mut font = Font {
                name: xml_name.to_string(),
                ..Font::default()
            };
            let mut chosen = None;
            for candidate in [format!("{texture_name}{prefix}"), texture_name.clone()] {
                if let Some(text) = fs.read(&format!("textures/{}.ini", slashes(&candidate))) {
                    chosen = Some((candidate, text));
                    break;
                }
            }
            let Some((chosen, ini_text)) = chosen else {
                self.warnings.push(format!("font {xml_name}: no character table textures\\{texture_name}.ini (convert the game again)"));
                continue;
            };
            font.texture = chosen.clone();
            let table = Ini::parse(&ini_text, "", fs);
            if read_glyph_table(&table, &mut font, "mb_symbol_coords", 65536, true) {
                font.multibyte = true;
                font.glyphs[usize::from(b' ')].width = 0.0;
            } else if !read_glyph_table(&table, &mut font, "symbol_coords", 256, false)
                && !read_cell_glyphs(&table, &mut font)
            {
                self.warnings.push(format!(
                    "font {xml_name}: {chosen}.ini has no character table"
                ));
                continue;
            }
            if let Some(size) = fonts_ltx.read_string(section, "size") {
                let sz = atof(size) as f32;
                if sz > 0.0 {
                    font.height = sz;
                }
            }
            // X-Ray draws glyphs at their texel size in screen pixels. In UI units, that is
            // texels scaled by the UI height over the screen height.
            font.scale = if screen_height > 0.0 {
                BASE_HEIGHT / screen_height
            } else {
                1.0
            };
            self.fonts.insert(xml_name.to_string(), Rc::new(font));
        }
    }

    /// Returns the font by its XML name (such as "letterica18"), or `None`.
    pub fn get(&self, xml_name: &str) -> Option<&Rc<Font>> {
        self.fonts.get(xml_name)
    }

    /// Returns letterica16, or any.
    pub fn default_font(&self) -> Option<&Rc<Font>> {
        self.get("letterica16")
            .or_else(|| self.fonts.values().next())
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }
}

/// Returns the key bound to an action ("quick_use_1" gives "F1").
pub type ActionKey = dyn Fn(&str) -> String;

/// `CStringTable`: the files in configs/text/<language>, with the language from
/// configs/localization.ltx.
#[derive(Default)]
pub struct StringTable {
    strings: BTreeMap<String, String>,
    language: String,
    /// The key bound to an action, for the $$ACTION_<name>$$ in texts
    /// (`CStringTable::ParseLine`).
    pub action_key: Option<Box<ActionKey>>,
}

impl StringTable {
    /// Loads the string table. `wanted` is the language, or "" for the one
    /// localization.ltx names.
    pub fn load(&mut self, fs: &FileSystem, wanted: &str) {
        self.strings.clear();
        self.language = wanted.to_string();
        if self.language.is_empty() {
            let localization = Ini::load("configs/localization.ltx", fs);
            if let Some(l) = localization.read_string("string_table", "language") {
                self.language = l.to_string();
            }
        }
        if self.language.is_empty()
            || fs
                .list(&format!("configs/text/{}", self.language), "*.xml")
                .is_empty()
        {
            self.language = "eng".to_string();
        }
        let xml_read = |path: &str| fs.read(path);
        for name in fs.list(&format!("configs/text/{}", self.language), "*.xml") {
            let full = format!("configs/text/{}/{name}", self.language);
            let Some(text) = fs.read(&full) else {
                continue;
            };
            let stem = name.strip_suffix(".xml").unwrap_or(&name);
            let parsed = if text.contains("<string_table") {
                let mut reader = crate::ui::xml::XmlReader::new();
                if reader.load(&xml_read, &format!("text/{}", self.language), stem, false) {
                    reader.root().cloned()
                } else {
                    parse_xml(&text)
                }
            } else {
                parse_xml(&format!("<string_table>{text}</string_table>"))
            };
            let Some(root) = parsed else {
                continue;
            };
            for s in root.children.iter().filter(|s| s.name == "string") {
                if let (Some(id), Some(t)) = (s.attribute("id"), s.child("text", 0)) {
                    self.strings
                        .entry(id.to_string())
                        .or_insert_with(|| t.text.clone());
                }
            }
        }
    }

    /// `translate(id)`: returns the string for an id, or the id itself when there's
    /// none. Inline `#key#` tokens (Clear Sky Enhanced Edition) and `$$ACTION_*$$`
    /// bindings are expanded when present.
    pub fn translate(&self, id: &str) -> String {
        let base = match self.strings.get(id) {
            Some(found) => found.clone(),
            None if id.contains('#') => self.expand_hash_tokens(id),
            None => return id.to_string(),
        };
        if !base.contains("$$ACTION_") {
            return base;
        }
        let mut out = String::new();
        let mut pos = 0;
        while pos < base.len() {
            let b = base[pos..].find("$$ACTION_").map(|b| b + pos);
            let e = b.and_then(|b| base[b + 9..].find("$$").map(|e| e + b + 9));
            let (Some(b), Some(e)) = (b, e) else {
                out += &base[pos..];
                break;
            };
            out += &base[pos..b];
            let key = self
                .action_key
                .as_ref()
                .map_or_else(String::new, |action_key| action_key(&base[b + 9..e]));
            out += if key.is_empty() { "?" } else { &key };
            pos = e + 2;
        }
        out
    }

    fn expand_hash_tokens(&self, text: &str) -> String {
        let mut out = String::new();
        let mut pos = 0;
        while pos < text.len() {
            let Some(b) = text[pos..].find('#').map(|i| pos + i) else {
                out += &text[pos..];
                break;
            };
            let Some(e) = text[b + 1..].find('#').map(|i| b + 1 + i) else {
                out += &text[pos..];
                break;
            };
            let token = &text[b + 1..e];
            if !token.is_empty()
                && let Some(val) = self.strings.get(token)
            {
                out += &text[pos..b];
                out += val;
                pos = e + 1;
            } else {
                out += &text[pos..=b];
                pos = b + 1;
            }
        }
        out
    }

    pub fn has(&self, id: &str) -> bool {
        self.strings.contains_key(id)
    }

    pub fn language(&self) -> &str {
        &self.language
    }

    pub fn count(&self) -> usize {
        self.strings.len()
    }
}

/// configs/ui/color_defs.xml: colours by name.
#[derive(Clone, Debug, Default)]
pub struct ColorDefs {
    colors: BTreeMap<String, Color>,
}

impl ColorDefs {
    pub fn load(&mut self, fs: &FileSystem) {
        self.colors.clear();
        let Some(root) = fs
            .read("configs/ui/color_defs.xml")
            .and_then(|text| parse_xml(&text))
        else {
            return;
        };
        for c in root.children.iter().filter(|c| c.name == "color") {
            let Some(name) = c.attribute("name") else {
                continue;
            };
            let channel = |a: &str| c.attribute(a).map_or(255, |v| strtol(v).0 as u32 & 0xFF);
            self.colors.insert(
                name.to_string(),
                color_argb(channel("a"), channel("r"), channel("g"), channel("b")),
            );
        }
    }

    pub fn find(&self, name: &str) -> Option<Color> {
        self.colors.get(name).copied()
    }
}

/// One textured quad of the draw list, in UI units, with texels for the
/// texture.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawQuad {
    /// Such as "ui\ui_common", relative to textures, without an extension. Fonts
    /// are textures too.
    pub texture: String,
    /// In UI units (the 1024x768 space).
    pub screen: Rect,
    /// The texture rectangle in texels. The front end divides by the texture size.
    pub texels: Rect,
    pub color: Color,
    /// hud\add-alpha.
    pub additive: bool,
    /// In UI units, or the whole screen when not clipped.
    pub scissor: Rect,
    pub clipped: bool,
    /// Quarter turns clockwise of the texture in the rectangle (a vertical list's
    /// icons).
    pub turn: i32,
    /// Radians clockwise, with the rectangle turned about its centre (a map's
    /// heading arrow).
    pub angle: f32,
    /// Analytical anti-aliased circular/elliptical aperture clip to `scissor`
    /// (for Call of Pripyat's rounded `CUIZoneMap` radar).
    pub circular_clip: bool,
}

impl Default for DrawQuad {
    fn default() -> DrawQuad {
        DrawQuad {
            texture: String::new(),
            screen: Rect::default(),
            texels: Rect::default(),
            color: WHITE,
            additive: false,
            scissor: Rect::default(),
            clipped: false,
            turn: 0,
            angle: 0.0,
            circular_clip: false,
        }
    }
}

/// What a frame draws, back to front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DrawList {
    pub quads: Vec<DrawQuad>,
}

impl DrawList {
    pub fn clear(&mut self) {
        self.quads.clear();
    }
}

/// Returns the size of a texture in texels when the host knows it (0,0 when
/// not).
pub type TextureSize = dyn Fn(&str) -> Vec2;

/// Plays a UI sound by its path, without an extension.
pub type UiSoundFn = Box<dyn Fn(&str)>;

/// The context the windows share: resources, the cursor and clock the host sets
/// each frame, and the draw list and sounds the windows produce. One per script
/// engine.
pub struct Context {
    pub fs: FileSystem,
    /// The host's console variables, which the options items read and write.
    pub console: Option<Rc<RefCell<Console>>>,
    pub options: OptionsManager,
    pub textures: TextureMaster,
    pub fonts: FontManager,
    pub strings: StringTable,
    pub colors: ColorDefs,
    pub widescreen: bool,
    pub screen_width: f32,
    pub screen_height: f32,

    // Set by the host each frame.
    /// The continual time (animations, double clicks).
    pub time_ms: u32,
    /// In UI units.
    pub cursor: Vec2,
    pub cursor_visible: bool,
    pub mouse_down: [bool; 3],
    /// The camera's horizontal field of view in degrees (the crosshair's spread).
    pub view_fov: f32,

    // Produced by the windows.
    pub draw: DrawList,
    /// Plays a sound, such as "ui\ui_btn_click" (a sound path without an
    /// extension).
    pub play_sound: Option<UiSoundFn>,
    /// The main menu's music (`menu_sound` of ui_mm_main.xml: "music\menu", sound
    /// paths without an extension), for the host to play one after another while
    /// the menu is up. `random` picks them in any order.
    pub menu_music: Vec<String>,
    pub menu_music_random: bool,
    /// For statics drawn at their texture's own size without a description entry.
    pub texture_size: Option<Box<TextureSize>>,

    scissors: Vec<Rect>,
    warnings: Vec<String>,
}

impl Default for Context {
    fn default() -> Context {
        Context::new()
    }
}

impl Context {
    pub fn new() -> Context {
        Context {
            fs: FileSystem::default(),
            console: None,
            options: OptionsManager::default(),
            textures: TextureMaster::default(),
            fonts: FontManager::default(),
            strings: StringTable::default(),
            colors: ColorDefs::default(),
            widescreen: false,
            screen_width: BASE_WIDTH,
            screen_height: BASE_HEIGHT,
            time_ms: 0,
            cursor: Vec2::default(),
            cursor_visible: true,
            mouse_down: [false; 3],
            view_fov: 90.0,
            draw: DrawList::default(),
            play_sound: None,
            menu_music: Vec::new(),
            menu_music_random: false,
            texture_size: None,
            scissors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// Loads everything from a game's converted data.
    pub fn load(&mut self, fs: &FileSystem, screen_width: f32, screen_height: f32) {
        self.fs = fs.clone();
        self.screen_width = screen_width;
        self.screen_height = screen_height;
        self.widescreen =
            screen_height > 0.0 && screen_width / screen_height > 4.0f32 / 3.0f32 + 0.01f32;
        self.textures.load(fs);
        self.fonts.load(fs, screen_height);
        self.strings.load(fs, "");
        self.colors.load(fs);
        for w in self.fonts.warnings().to_vec() {
            self.warn(&w);
        }
    }

    /// The scissor stack (UI units), as `UI().PushScissor` and `PopScissor`.
    pub fn push_scissor(&mut self, r: &Rect) {
        let mut clipped = *r;
        if let Some(current) = self.current_scissor() {
            clipped.x1 = max_f32(clipped.x1, current.x1);
            clipped.y1 = max_f32(clipped.y1, current.y1);
            clipped.x2 = min_f32(clipped.x2, current.x2);
            clipped.y2 = min_f32(clipped.y2, current.y2);
        }
        clipped.x1 = max_f32(0.0, clipped.x1);
        clipped.y1 = max_f32(0.0, clipped.y1);
        clipped.x2 = min_f32(BASE_WIDTH, max_f32(clipped.x1, clipped.x2));
        clipped.y2 = min_f32(BASE_HEIGHT, max_f32(clipped.y1, clipped.y2));
        self.scissors.push(clipped);
    }

    pub fn pop_scissor(&mut self) {
        self.scissors.pop();
    }

    pub fn current_scissor(&self) -> Option<Rect> {
        self.scissors.last().copied()
    }

    /// Adds a quad clipped by the current scissor.
    pub fn add_quad(&mut self, mut quad: DrawQuad) {
        if let Some(scissor) = self.current_scissor() {
            if !quad.screen.intersects(&scissor) {
                return;
            }
            quad.scissor = scissor;
            quad.clipped = true;
        }
        self.draw.quads.push(quad);
    }

    /// Reads the XML for a UI file (such as "ui_mm_main.xml"), with the widescreen
    /// variant rule. `folder` is "ui" for the UI files.
    pub fn load_xml(&self, xml: &mut XmlReader, file: &str, folder: &str) -> bool {
        xml.load(&*self.fs.read, folder, file, self.widescreen)
    }

    /// Returns the font for an XML name, with a warning (once) for an unknown one.
    pub fn font_by_name(&mut self, xml_name: &str) -> Option<Rc<Font>> {
        if xml_name.is_empty() {
            return None;
        }
        if let Some(f) = self.fonts.get(xml_name) {
            return Some(f.clone());
        }
        self.warn(&format!("unknown font \"{xml_name}\""));
        self.fonts.default_font().cloned()
    }

    pub fn warn(&mut self, message: &str) {
        if !self.warnings.iter().any(|w| w == message) {
            self.warnings.push(message.to_string());
        }
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }
}

/// A context shared with the windows.
pub type UiRef = Rc<RefCell<Context>>;

thread_local! {
    static CURRENT: RefCell<Weak<RefCell<Context>>> = const { RefCell::new(Weak::new()) };
}

impl Context {
    /// Makes a context the windows use, and makes it the thread's current one (as
    /// the C++ constructor does).
    pub fn new_shared() -> UiRef {
        let ctx = Rc::new(RefCell::new(Context::new()));
        make_current(&ctx);
        ctx
    }
}

/// Makes a context the one the windows of this thread use.
pub fn make_current(ctx: &UiRef) {
    CURRENT.with(|current| *current.borrow_mut() = Rc::downgrade(ctx));
}

/// Loads a shared context from a game's converted data, and makes it the
/// current one (the C++ `Context::Load`).
pub fn load_ui(ctx: &UiRef, fs: &FileSystem, screen_width: f32, screen_height: f32) {
    make_current(ctx);
    ctx.borrow_mut().load(fs, screen_width, screen_height);
}

/// Returns the current context, while it lives.
pub fn current_ui() -> Option<UiRef> {
    CURRENT.with(|current| current.borrow().upgrade())
}

/// `HasUI`.
pub fn has_ui() -> bool {
    current_ui().is_some()
}

/// Returns what `f` makes of the current context (`UI()`), or `None` when there
/// is none. The context is borrowed while `f` runs, so `f` must not call into a
/// window.
pub fn with_ui<R>(f: impl FnOnce(&mut Context) -> R) -> Option<R> {
    current_ui().map(|ctx| f(&mut ctx.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// `TestUiSocTextures`.
    #[test]
    fn soc_textures() {
        let root = std::env::temp_dir().join("noolith_rust_ui_soc_test");
        let _ = std::fs::remove_dir_all(&root);
        write(
            &root.join("configs/ui/ui_iconstotal.xml"),
            "<ui_texture>\n    <file_name>ui\\ui_iconsTotal</file_name>\n    <texture id=\"ui_iconsTotal_found_money\" x=\"0\" y=\"0\" width=\"83\" height=\"47\" />\n    <texture id=\"ui_iconsTotal_locations\" x=\"83\" y=\"47\" width=\"83\" height=\"47\" />\n</ui_texture>\n",
        );
        write(
            &root.join("configs/ui/ui_common.xml"),
            "<ui_texture><file_name>ui\\ui_common</file_name><texture id=\"ui_iconsTotal_found_money\" x=\"5\" y=\"5\" width=\"1\" height=\"1\"/></ui_texture>\n",
        );
        write(
            &root.join("configs/ui/inventory.xml"),
            "<w><texture id=\"not_a_description\" x=\"0\" y=\"0\" width=\"1\" height=\"1\"/></w>\n",
        );
        let mut textures = TextureMaster::default();
        textures.load(&disk_file_system(&path_to_utf8(&root)));
        let locations = textures
            .find("ui_iconsTotal_locations")
            .expect("a description file of its own");
        assert!(
            locations.file == "ui\\ui_iconsTotal"
                && locations.rect == Rect::new(83.0, 47.0, 166.0, 94.0),
            "a description file of its own, file and rectangle"
        );
        assert!(
            textures
                .find("ui_iconsTotal_found_money")
                .is_some_and(|t| t.file == "ui\\ui_common"),
            "the first file by name keeps an id another file also has"
        );
        assert!(
            textures.find("not_a_description").is_none(),
            "a window layout is not a description"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The core's part of `TestUi`.
    #[test]
    fn core() {
        let root = std::env::temp_dir().join("noolith_rust_ui_core_test");
        let _ = std::fs::remove_dir_all(&root);
        write(
            &root.join("configs/localization.ltx"),
            "[string_table]\nlanguage = eng\nfont_prefix =\n",
        );
        write(
            &root.join("configs/fonts.ltx"),
            "[ui_font_graffiti22_russian]\nshader = hud\\font\ntexture = ui\\ui_font_test\n[ui_font_letterica18_russian]\nshader = hud\\font\ntexture = ui\\ui_font_test\n[stat_font]\nshader = hud\\font\ntexture = ui\\ui_font_grid\n",
        );
        // A grid font as Call of Pripyat's HUD fonts are: 8 by 8 cells, 16 to a line,
        // three quarters of a cell apart.
        write(
            &root.join("textures/ui/ui_font_grid.ini"),
            "[font_size]\nheight = 8\nwidth = 8\ncpl = 16\ninterval = 0.75\n",
        );
        // A 16-pixel font: every glyph 8 wide, in a row.
        let mut ini = String::from("[symbol_coords]\nheight = 16\n");
        for c in 32..128 {
            ini += &format!("{c:03} = {}, 0, {}, 16\n", (c - 32) * 8, (c - 32) * 8 + 8);
        }
        write(&root.join("textures/ui/ui_font_test.ini"), &ini);
        write(
            &root.join("configs/ui/textures_descr/ui_test.xml"),
            "<w><file name=\"ui\\ui_test_atlas\"><texture id=\"ui_slider\" x=\"10\" y=\"20\" width=\"100\" height=\"30\"/><texture id=\"ui_btn_e\" x=\"0\" y=\"0\" width=\"40\" height=\"20\"/><texture id=\"ui_btn_h\" x=\"40\" y=\"0\" width=\"40\" height=\"20\"/><texture id=\"ui_box\" x=\"0\" y=\"100\" width=\"200\" height=\"100\"/></file></w>\n",
        );
        write(
            &root.join("configs/text/eng/ui_st_mm.xml"),
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><string_table><string id=\"ui_mm_newgame\"><text>New game</text></string><string id=\"ui_mm_quit\"><text>Quit</text></string><string id=\"use_it\"><text>Press $$ACTION_use$$ or $$ACTION_none$$ now</text></string></string_table>\n",
        );
        write(
            &root.join("configs/ui/color_defs.xml"),
            "<colors><color name=\"ui_red\" r=\"255\" g=\"0\" b=\"0\"/></colors>\n",
        );
        write(
            &root.join("configs/ui/ui_mm_main.xml"),
            "<w><background width=\"1024\" height=\"768\"/></w>\n",
        );
        write(
            &root.join("configs/ui/ui_mm_main_16.xml"),
            "<w><background width=\"1280\" height=\"768\"/></w>\n",
        );

        let mut ctx = Context::new();
        ctx.load(&disk_file_system(&path_to_utf8(&root)), 1024.0, 768.0);
        assert!(!ctx.widescreen, "1024x768 isn't widescreen");
        assert!(
            ctx.textures.count() == 4 && ctx.textures.find("ui_slider").unwrap().rect.x2 == 110.0,
            "texture descriptions read"
        );
        let font = ctx.fonts.get("graffiti22").expect("the font");
        assert!(
            font.height == 16.0 && font.width("ab") == 16.0,
            "font table read, widths add up"
        );
        let grid = ctx.fonts.get("small").expect("the grid font");
        // 65: row 4, column 1.
        assert!(
            grid.height == 8.0
                && grid.glyph(u32::from(b'A'))
                    == Some(&Glyph {
                        x: 8.0,
                        y: 32.0,
                        width: 8.0
                    }),
            "grid font ([font_size]) cells"
        );
        assert!(
            grid.width("ab") == 12.0 * grid.scale,
            "grid font steps by its interval"
        );
        assert!(
            ctx.strings.translate("ui_mm_newgame") == "New game"
                && ctx.strings.translate("nope") == "nope",
            "string table"
        );
        assert_eq!(ctx.strings.translate("use_it"), "Press ? or ? now");
        ctx.strings.action_key = Some(Box::new(|action| {
            if action == "use" {
                "F".to_string()
            } else {
                String::new()
            }
        }));
        assert_eq!(
            ctx.strings.translate("use_it"),
            "Press F or ? now",
            "an action's key stands in a text"
        );
        assert_eq!(ctx.colors.find("ui_red"), Some(0xFFFF_0000), "colour names");

        assert!(
            ctx.font_by_name("").is_none()
                && ctx.font_by_name("nope").is_some()
                && ctx.font_by_name("nope").is_some()
        );
        assert_eq!(
            ctx.warnings(),
            ["unknown font \"nope\""],
            "an unknown font is warned of once"
        );
        let mut xml = XmlReader::new();
        assert!(
            ctx.load_xml(&mut xml, "ui_mm_main.xml", "ui")
                && xml.read_attrib_int("background", 0, "width", 0) == 1024
        );
        ctx.load(&disk_file_system(&path_to_utf8(&root)), 1920.0, 1080.0);
        assert!(
            ctx.widescreen
                && ctx.load_xml(&mut xml, "ui_mm_main.xml", "ui")
                && xml.read_attrib_int("background", 0, "width", 0) == 1280,
            "a wide screen takes the _16 file"
        );

        ctx.push_scissor(&Rect::new(-10.0, 10.0, 500.0, 2000.0));
        ctx.push_scissor(&Rect::new(100.0, 0.0, 600.0, 300.0));
        assert_eq!(
            ctx.current_scissor(),
            Some(Rect::new(100.0, 10.0, 500.0, 300.0)),
            "a scissor is cut by the one before it and by the screen"
        );
        ctx.add_quad(DrawQuad {
            screen: Rect::new(0.0, 0.0, 50.0, 50.0),
            ..DrawQuad::default()
        });
        ctx.add_quad(DrawQuad {
            screen: Rect::new(50.0, 50.0, 150.0, 150.0),
            ..DrawQuad::default()
        });
        assert!(
            ctx.draw.quads.len() == 1
                && ctx.draw.quads[0].clipped
                && ctx.draw.quads[0].scissor.x1 == 100.0,
            "a quad outside the scissor isn't drawn"
        );
        ctx.pop_scissor();
        ctx.pop_scissor();
        ctx.pop_scissor();
        ctx.add_quad(DrawQuad::default());
        assert!(
            ctx.current_scissor().is_none()
                && ctx.draw.quads.len() == 2
                && !ctx.draw.quads[1].clipped
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn enhanced_edition_ng_ratio_scales_texels_without_inflating_logical_rect() {
        let fs = FileSystem {
            read: std::rc::Rc::new(|path: &str| {
                match path {
                "configs/ui/textures_descr/ui_hud.xml" => Some(
                    "<w><file name=\"ui\\ui_hud\" ng_use=\"1\"><texture id=\"ui_hud_frame_patron\" x=\"185\" y=\"72\" width=\"157\" height=\"65\" ng_ratio=\"4\" /></file></w>".to_string(),
                ),
                _ => None,
            }
            }),
            list: std::rc::Rc::new(|folder: &str, _| {
                if folder == "configs/ui/textures_descr" {
                    vec!["ui_hud.xml".to_string()]
                } else {
                    Vec::new()
                }
            }),
        };
        let mut tm = TextureMaster::default();
        tm.load(&fs);
        let info = tm.find("ui_hud_frame_patron").expect("patron frame");
        assert_eq!(info.rect, Rect::new(185.0, 72.0, 342.0, 137.0));
        assert_eq!(info.ng_ratio, 4.0);
        assert_eq!(info.scaled_rect(), Rect::new(740.0, 288.0, 1368.0, 548.0));
    }
}
