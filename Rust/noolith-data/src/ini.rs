//! X-Ray's `CInifile`, ported from `Converter/NoolithData/src/Ini.cpp`
//! (OpenXRay `xrCore/xr_ini.cpp`).
//!
//! It parses as X-Ray does: comments, `#include` with wildcards,
//! `[section]:parent` inheritance and quoted values over several lines. Lines
//! are kept sorted by name, the order `r_line` and `line_count` see. This is
//! the one reader of the games' `.ltx` configs, for the scripts and the game.
//!
//! Text is a game string (see [`crate::text`]).

use crate::paths::wildcard_match;
use crate::text::{from_game_bytes, is_space, lower, trim};

/// One line of a section.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub value: String,
    /// False for `name` alone or `name =` with nothing after it. The scripts
    /// see such a line as nil.
    pub has_value: bool,
}

/// A section: its lines sorted by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub data: Vec<Item>,
}

impl Section {
    /// Returns the line with this name. Names are case-sensitive.
    pub fn find(&self, line: &str) -> Option<&Item> {
        self.data
            .binary_search_by(|item| item.name.as_str().cmp(line))
            .ok()
            .map(|i| &self.data[i])
    }

    fn insert(&mut self, item: Item) {
        match self
            .data
            .binary_search_by(|have| have.name.as_str().cmp(item.name.as_str()))
        {
            Ok(i) => self.data[i] = item,
            Err(i) => self.data.insert(i, item),
        }
    }
}

/// The source of an ini's files: the disk, a game's archives or a test's map.
pub trait IniFiles {
    /// Returns a file's text as a game string, or `None` if there is no such
    /// file. Paths use '/'.
    fn read(&self, path: &str) -> Option<String>;
    /// Returns the names of the files in a folder that match a wildcard
    /// (`*.ltx`), as X-Ray's `FS.file_list` does.
    fn list(&self, folder: &str, mask: &str) -> Vec<String>;
}

/// No files at all, so an `#include` finds nothing.
pub struct NoFiles;

impl IniFiles for NoFiles {
    fn read(&self, _path: &str) -> Option<String> {
        None
    }
    fn list(&self, _folder: &str, _mask: &str) -> Vec<String> {
        Vec::new()
    }
}

/// Files on disk, with UTF-8 paths using '/' or '\\'. Names match a wildcard
/// in any case, as the games' file names do.
pub struct DiskFiles;

impl IniFiles for DiskFiles {
    fn read(&self, path: &str) -> Option<String> {
        std::fs::read(path)
            .ok()
            .map(|bytes| from_game_bytes(&bytes))
    }
    fn list(&self, folder: &str, mask: &str) -> Vec<String> {
        let mut names = Vec::new();
        if let Ok(entries) = std::fs::read_dir(folder) {
            for entry in entries.flatten() {
                // A link to a file counts, as `is_regular_file` follows links.
                if !entry.path().is_file() {
                    continue;
                }
                if let Some(name) = entry.file_name().to_str() {
                    if wildcard_match(&lower(mask), &lower(name)) {
                        names.push(name.to_string());
                    }
                }
            }
        }
        names.sort();
        names
    }
}

/// An ini file, with its sections sorted by their lower-case names.
#[derive(Clone, Debug, Default)]
pub struct Ini {
    file_name: String,
    sections: Vec<Section>,
}

fn normalize(path: &str) -> String {
    path.replace('\\', "/")
}

fn folder_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(slash) => &path[..=slash],
        None => "",
    }
}

/// X-Ray's `_parse`: drops whitespace outside quotes. Returns true if a quote
/// is left open.
fn parse(dest: &mut String, src: &str) -> bool {
    let mut inside = false;
    dest.clear();
    for c in src.chars() {
        if is_space(c) {
            if inside {
                dest.push(c);
            }
            continue;
        }
        if c == '"' {
            inside = !inside;
        }
        dest.push(c);
    }
    inside
}

/// `IReader::r_string`: reads one line from `pos` and skips its line break.
fn next_line<'a>(text: &'a str, pos: &mut usize) -> Option<&'a str> {
    if *pos >= text.len() {
        return None;
    }
    let rest = &text[*pos..];
    match rest.find(['\r', '\n']) {
        None => {
            *pos = text.len();
            Some(rest)
        }
        Some(end) => {
            let line = &rest[..end];
            let bytes = text.as_bytes();
            let mut p = *pos + end;
            if p < bytes.len() && bytes[p] == b'\r' {
                p += 1;
            }
            if p < bytes.len() && bytes[p] == b'\n' {
                p += 1;
            }
            *pos = p;
            Some(line)
        }
    }
}

impl Ini {
    /// Creates an empty ini.
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads a file. A missing file gives an empty ini, as in X-Ray. Paths use
    /// '/' or '\\'.
    pub fn load(file: &str, files: &dyn IniFiles) -> Self {
        let mut ini = Ini {
            file_name: normalize(file),
            sections: Vec::new(),
        };
        if let Some(text) = files.read(&ini.file_name) {
            let folder = folder_of(&ini.file_name).to_string();
            ini.load_text(&text, &folder, files);
        }
        ini
    }

    /// Parses text, with `#include`s relative to `folder`.
    pub fn parse(text: &str, folder: &str, files: &dyn IniFiles) -> Self {
        let mut folder = normalize(folder);
        if !folder.is_empty() && !folder.ends_with('/') {
            folder.push('/');
        }
        let mut ini = Ini::default();
        ini.load_text(text, &folder, files);
        ini
    }

    /// Loads an ini file from disk, such as `<configs>/system.ltx`.
    pub fn load_file(path: &str) -> Self {
        Self::load(path, &DiskFiles)
    }

    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    fn index_of(&self, section: &str) -> Result<usize, usize> {
        let key = lower(section);
        self.sections
            .binary_search_by(|s| s.name.as_str().cmp(key.as_str()))
    }

    /// Returns the section with this name, in any case, or `None`.
    pub fn find_section(&self, section: &str) -> Option<&Section> {
        self.index_of(section).ok().map(|i| &self.sections[i])
    }

    pub fn section_exist(&self, section: &str) -> bool {
        self.index_of(section).is_ok()
    }

    pub fn line_exist(&self, section: &str, line: &str) -> bool {
        self.find_section(section)
            .is_some_and(|s| s.find(line).is_some())
    }

    pub fn line_count(&self, section: &str) -> u32 {
        self.find_section(section)
            .map_or(0, |s| s.data.len() as u32)
    }

    pub fn section_count(&self) -> u32 {
        self.sections.len() as u32
    }

    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    /// Returns a line's value, or `None` if the line is missing or has none.
    pub fn read_string(&self, section: &str, line: &str) -> Option<&str> {
        let item = self.find_section(section)?.find(line)?;
        item.has_value.then_some(item.value.as_str())
    }

    /// `r_line`: returns the line at an index in name order, or `None` past
    /// the end.
    pub fn read_line(&self, section: &str, index: i32) -> Option<&Item> {
        let s = self.find_section(section)?;
        if index < 0 {
            return None;
        }
        s.data.get(index as usize)
    }

    pub fn write_string(&mut self, section: &str, line: &str, value: &str) {
        let index = match self.index_of(section) {
            Ok(i) => i,
            Err(i) => {
                self.sections.insert(
                    i,
                    Section {
                        name: lower(section),
                        data: Vec::new(),
                    },
                );
                i
            }
        };
        self.sections[index].insert(Item {
            name: line.to_string(),
            value: value.to_string(),
            has_value: !value.is_empty(),
        });
    }

    pub fn remove_line(&mut self, section: &str, line: &str) {
        if let Ok(i) = self.index_of(section) {
            let data = &mut self.sections[i].data;
            if let Ok(at) = data.binary_search_by(|item| item.name.as_str().cmp(line)) {
                data.remove(at);
            }
        }
    }

    /// X-Ray's `IsBOOL`: true for "on", "yes", "true" and "1", in any case.
    pub fn is_bool(value: &str) -> bool {
        ["on", "yes", "true", "1"]
            .iter()
            .any(|word| value.eq_ignore_ascii_case(word))
    }

    fn insert_section(&mut self, section: Section) {
        // X-Ray stops with "Duplicate section". Here the first one is kept.
        if let Err(i) = self
            .sections
            .binary_search_by(|s| s.name.as_str().cmp(section.name.as_str()))
        {
            self.sections.insert(i, section);
        }
    }

    fn load_text(&mut self, text: &str, folder: &str, files: &dyn IniFiles) {
        let mut current: Option<Section> = None;
        let mut pos = 0usize;
        while let Some(raw) = next_line(text, &mut pos) {
            let mut line = trim(raw);

            // Comments start with ';' or "//", unless inside a quoted value.
            let mut comment = line.find(';');
            if let Some(slashes) = line.find("//") {
                if comment.map_or(true, |c| slashes < c) {
                    comment = Some(slashes);
                }
            }
            if let Some(comm) = comment {
                let mut in_quote = false;
                if let Some(q1) = line.find('"') {
                    if q1 < comm {
                        if let Some(q2) = line[q1 + 1..].find('"').map(|i| i + q1 + 1) {
                            if q2 > comm {
                                in_quote = true;
                            }
                        }
                    }
                }
                if !in_quote {
                    line = &line[..comm];
                }
            }

            if line.starts_with('#') && line.contains("#include") {
                let Some(a) = line.find('"') else { continue };
                let Some(b) = line[a + 1..].find('"').map(|i| i + a + 1) else {
                    continue;
                };
                let inc_name = normalize(&line[a + 1..b]);
                let full = format!("{folder}{inc_name}");
                let inc_folder = folder_of(&full).to_string();
                if inc_name.contains('*') {
                    let mask = match inc_name.rfind('/') {
                        Some(slash) => &inc_name[slash + 1..],
                        None => inc_name.as_str(),
                    };
                    let mut names = files.list(&inc_folder, mask);
                    names.sort();
                    for name in names {
                        let path = format!("{inc_folder}{name}");
                        if let Some(inc_text) = files.read(&path) {
                            self.load_text(&inc_text, folder_of(&path), files);
                        }
                    }
                } else if let Some(inc_text) = files.read(&full) {
                    // The included file is loaded on its own and its sections
                    // join this ini. As in X-Ray, the section this file was in
                    // stays open and can't be inherited from yet.
                    self.load_text(&inc_text, &inc_folder, files);
                }
            } else if line.starts_with('[') {
                if let Some(done) = current.take() {
                    self.insert_section(done);
                }
                let mut section = Section::default();
                let Some(close) = line.find(']') else {
                    current = Some(section);
                    continue;
                };
                section.name = lower(&line[1..close]);
                if let Some(inherit) = line.find("]:") {
                    let parents = &line[inherit + 2..];
                    for k in 0..item_count(parents, ',') {
                        if let Some(parent) = self.find_section(&get_item(parents, k, ',')) {
                            for item in &parent.data {
                                section.insert(item.clone());
                            }
                        }
                    }
                }
                current = Some(section);
            } else if let Some(section) = current.as_mut() {
                let mut item = Item::default();
                let mut value = String::new();
                if let Some(eq) = line.find('=') {
                    item.name = trim(&line[..eq]).to_string();
                    let mut value_raw = line[eq + 1..].to_string();
                    let mut inside = parse(&mut value, &value_raw);
                    if inside {
                        // A quoted value over several lines.
                        let first = value.clone();
                        let start = pos;
                        let mut bad = false;
                        while inside {
                            value_raw.push_str("\r\n");
                            let Some(add) = next_line(text, &mut pos) else {
                                bad = true;
                                break;
                            };
                            if let Some(open) = add.find('[') {
                                if add[open..].contains(']') {
                                    bad = true;
                                    break;
                                }
                            }
                            value_raw.push_str(add);
                            inside = parse(&mut value, &value_raw);
                        }
                        if bad {
                            value = first.replace('"', "");
                            pos = start;
                        }
                    }
                } else {
                    item.name = trim(line).to_string();
                }
                item.has_value = !value.is_empty();
                item.value = value;
                if !item.name.is_empty() {
                    section.insert(item);
                }
            }
        }
        if let Some(done) = current {
            self.insert_section(done);
        }
    }
}

/// X-Ray's `_GetItemCount`: counts the items of a list split by `separator`.
pub fn item_count(list: &str, separator: char) -> u32 {
    if list.is_empty() {
        return 0;
    }
    let mut count = 0u32;
    let mut start = 0usize;
    loop {
        match list[start..].find(separator) {
            None => {
                if start < list.len() {
                    count += 1;
                }
                break;
            }
            Some(sep) => {
                count += 1;
                start += sep + separator.len_utf8();
            }
        }
    }
    count
}

/// X-Ray's `_GetItem`: returns the item at `index`, trimmed, or an empty
/// string past the end.
pub fn get_item(list: &str, index: u32, separator: char) -> String {
    let mut start = 0usize;
    for _ in 0..index {
        match list[start..].find(separator) {
            None => return String::new(),
            Some(sep) => start += sep + separator.len_utf8(),
        }
    }
    let rest = &list[start..];
    let end = rest.find(separator).unwrap_or(rest.len());
    trim(&rest[..end]).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Files for `#include` in place of the disk. Wildcards list them too.
    struct MapFiles(BTreeMap<&'static str, &'static str>);

    impl IniFiles for MapFiles {
        fn read(&self, path: &str) -> Option<String> {
            self.0.get(path).map(|text| text.to_string())
        }
        fn list(&self, folder: &str, mask: &str) -> Vec<String> {
            self.0
                .keys()
                .filter(|path| {
                    path.starts_with(folder)
                        && !path[folder.len()..].contains('/')
                        && wildcard_match(mask, &path[folder.len()..])
                })
                .map(|path| path[folder.len()..].to_string())
                .collect()
        }
    }

    // The C++ `TestIni`, check for check.
    #[test]
    fn the_cpp_ini_tests() {
        let files = MapFiles(BTreeMap::from([
            ("cfg/base.ltx", "[base]\nhealth = 100\nname = base\n"),
            ("cfg/items/b.ltx", "[item_b]:base\nname = b\n"),
            ("cfg/items/a.ltx", "[item_a]:base\nname = a\n"),
        ]));
        let text = "#include \"base.ltx\"\n\
                    #include \"items\\*.ltx\"\n\
                    [Main] ; comment\n\
                    zeta = 1 // another comment\n\
                    alpha = 2, 3 , 4\n\
                    alpha = 5\n\
                    flag\n\
                    name = main\n\
                    empty =\n\
                    text = \"two\n\
                    lines\"\n\
                    [child]:main, base\n\
                    zeta = 9\n";
        let ini = Ini::parse(text, "cfg", &files);

        // Section names are kept in lower case.
        assert!(ini.section_exist("MAIN"));
        assert_eq!(ini.find_section("main").unwrap().name, "main");
        // Lines are sorted by name, and a repeated name appears once.
        assert_eq!(ini.line_count("main"), 6);
        assert_eq!(ini.read_line("main", 0).unwrap().name, "alpha");
        assert_eq!(ini.read_line("main", 5).unwrap().name, "zeta");
        assert!(ini.read_line("main", 6).is_none());
        // A repeated name keeps its last value.
        assert_eq!(ini.read_string("main", "alpha"), Some("5"));
        // Both ';' and '//' start a comment.
        assert_eq!(ini.read_string("main", "zeta"), Some("1"));
        // Lines without a value.
        assert!(ini.line_exist("main", "flag"));
        assert_eq!(ini.read_string("main", "flag"), None);
        assert_eq!(ini.read_string("main", "empty"), None);
        // A quoted value over two lines.
        assert_eq!(ini.read_string("main", "text"), Some("\"two\r\nlines\""));
        // Inheritance from `[s]:parents`, where the later parent wins.
        assert_eq!(ini.read_string("child", "zeta"), Some("9"));
        assert!(ini.read_string("child", "health").is_some());
        assert_eq!(ini.read_string("child", "name"), Some("base"));
        // An `#include` with a wildcard.
        assert!(ini.read_string("item_a", "health").is_some());
        assert_eq!(ini.read_string("item_a", "name"), Some("a"));
        assert!(ini.section_exist("item_b"));
        // Line names are case-sensitive.
        assert_eq!(ini.read_string("main", "ALPHA"), None);
        // `_GetItemCount` and `_GetItem`.
        assert_eq!(item_count("a, b,c", ','), 3);
        assert_eq!(get_item("a, b,c", 1, ','), "b");
    }

    #[test]
    fn writing_and_removing() {
        let mut ini = Ini::new();
        ini.write_string("Sect", "b", "2");
        ini.write_string("sect", "a", "1");
        ini.write_string("sect", "b", "");
        assert_eq!(ini.section_count(), 1);
        assert_eq!(ini.read_line("sect", 0).unwrap().name, "a");
        assert!(ini.line_exist("sect", "b") && ini.read_string("sect", "b").is_none());
        ini.remove_line("SECT", "a");
        assert_eq!(ini.line_count("sect"), 1);
    }

    #[test]
    fn bools_and_lists() {
        assert!(
            Ini::is_bool("on") && Ini::is_bool("TRUE") && Ini::is_bool("1") && Ini::is_bool("Yes")
        );
        assert!(!Ini::is_bool("off") && !Ini::is_bool("") && !Ini::is_bool("true "));
        assert_eq!(item_count("", ','), 0);
        assert_eq!(item_count("a,", ','), 1);
        assert_eq!(item_count(",a", ','), 2);
        assert_eq!(get_item("a,b", 5, ','), "");
        assert_eq!(get_item("1.5| 2", 1, '|'), "2");
    }

    #[test]
    fn a_quote_left_open_takes_the_first_line_only() {
        // The quote never closes before the next section, so X-Ray gives up
        // and keeps the first line without its quote.
        let ini = Ini::parse("[a]\nx = \"open\ny = 2\n[b]\nz = 1\n", "", &NoFiles);
        assert_eq!(ini.read_string("a", "x"), Some("open"));
        assert_eq!(ini.read_string("a", "y"), Some("2"));
        assert!(ini.section_exist("b"));
    }
}
