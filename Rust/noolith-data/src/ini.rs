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
    /// Where the line with this name is, or would go. Names are case-sensitive.
    fn position(&self, line: &str) -> Result<usize, usize> {
        self.data
            .binary_search_by(|item| item.name.as_str().cmp(line))
    }

    /// Returns the line with this name. Names are case-sensitive.
    pub fn find(&self, line: &str) -> Option<&Item> {
        self.position(line).ok().map(|at| &self.data[at])
    }

    /// Adds a line, or replaces the one with its name.
    fn insert(&mut self, item: Item) {
        match self.position(&item.name) {
            Ok(at) => self.data[at] = item,
            Err(at) => self.data.insert(at, item),
        }
    }

    fn remove(&mut self, line: &str) {
        if let Ok(at) = self.position(line) {
            self.data.remove(at);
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
        let mask = lower(mask);
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            // A link to a file counts, as `is_regular_file` follows links.
            .filter(|entry| entry.path().is_file())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| wildcard_match(&mask, &lower(name)))
            .collect();
        names.sort();
        names
    }
}

/// An ini file, with its sections sorted by their lower-case names.
#[derive(Clone, Debug, Default)]
pub struct Ini {
    file_name: String,
    sections: Vec<Section>,
    readonly: bool,
    override_names: bool,
}

fn normalize(path: &str) -> String {
    path.replace('\\', "/")
}

/// Returns the folder part of a path, with its '/'.
fn folder_of(path: &str) -> &str {
    path.rfind('/').map_or("", |slash| &path[..=slash])
}

/// X-Ray's `_parse`: drops white space outside quotes. Returns the text, and
/// whether a quote is left open.
fn strip_unquoted_space(text: &str) -> (String, bool) {
    let mut inside = false;
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '"' {
            inside = !inside;
        } else if is_space(c) && !inside {
            continue;
        }
        out.push(c);
    }
    (out, inside)
}

/// `IReader::r_string`: the lines of a text, each without its line break ("\r",
/// "\n" or "\r\n"). It can be copied to come back to a line.
#[derive(Clone)]
struct Lines<'a> {
    rest: &'a str,
}

impl<'a> Iterator for Lines<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        if self.rest.is_empty() {
            return None;
        }
        let end = self.rest.find(['\r', '\n']).unwrap_or(self.rest.len());
        let (line, after) = self.rest.split_at(end);
        let after = after.strip_prefix('\r').unwrap_or(after);
        self.rest = after.strip_prefix('\n').unwrap_or(after);
        Some(line)
    }
}

/// Returns a line without its comment (from ';' or "//"), unless the comment
/// starts inside a quoted value.
fn strip_comment(line: &str) -> &str {
    let Some(comment) = [line.find(';'), line.find("//")]
        .into_iter()
        .flatten()
        .min()
    else {
        return line;
    };
    let quoted = line.find('"').is_some_and(|open| {
        open < comment
            && line[open + 1..]
                .find('"')
                .is_some_and(|close| open + 1 + close > comment)
    });
    if quoted { line } else { &line[..comment] }
}

/// Returns true for a line that would start a section ("[" and then "]").
fn names_a_section(line: &str) -> bool {
    line.find('[')
        .is_some_and(|open| line[open..].contains(']'))
}

/// Reads a line's value, the text after its '='. A quote left open goes on over
/// the next lines, joined with "\r\n", until it closes. If it never does before
/// the text ends or a section starts, X-Ray gives up: the value is the first
/// line without its quotes, and the lines after it are read as lines again.
fn read_value(after_equals: &str, lines: &mut Lines<'_>) -> String {
    let (first, mut open) = strip_unquoted_space(after_equals);
    if !open {
        return first;
    }
    let start = lines.clone();
    let mut joined = after_equals.to_string();
    let mut value = String::new();
    while open {
        let Some(next) = lines.next().filter(|next| !names_a_section(next)) else {
            *lines = start;
            return first.replace('"', "");
        };
        joined.push_str("\r\n");
        joined.push_str(next);
        (value, open) = strip_unquoted_space(&joined);
    }
    value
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
            readonly: false,
            override_names: false,
        };
        if let Some(text) = files.read(&ini.file_name) {
            let folder = folder_of(&ini.file_name).to_string();
            ini.load_text(&text, &folder, files);
        }
        ini
    }

    /// Parses text, with `#include`s relative to `folder`.
    ///
    /// ```
    /// use noolith_data::ini::{Ini, NoFiles};
    /// let text = "[base]\nhealth = 100\n[wolf]:base\nname = wolf\n";
    /// let ini = Ini::parse(text, "", &NoFiles);
    /// assert_eq!(ini.read_string("WOLF", "health"), Some("100"));
    /// assert_eq!(ini.read_string("wolf", "name"), Some("wolf"));
    /// ```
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

    pub fn set_file_name(&mut self, name: &str) {
        self.file_name = normalize(name);
    }

    pub fn is_readonly(&self) -> bool {
        self.readonly
    }

    pub fn set_readonly(&mut self, readonly: bool) {
        self.readonly = readonly;
    }

    pub fn override_names(&self) -> bool {
        self.override_names
    }

    pub fn set_override_names(&mut self, override_names: bool) {
        self.override_names = override_names;
    }

    /// Where the section with this name (in any case) is, or would go (`0` heap allocations for ASCII).
    fn position(&self, section: &str) -> Result<usize, usize> {
        if section.is_ascii() {
            self.sections.binary_search_by(|have| {
                have.name
                    .bytes()
                    .map(|b| b.to_ascii_lowercase())
                    .cmp(section.bytes().map(|b| b.to_ascii_lowercase()))
            })
        } else {
            let key = lower(section);
            self.sections
                .binary_search_by(|have| have.name.as_str().cmp(key.as_str()))
        }
    }

    /// Single-pass section + line lookup distinguishing missing section (`Err(false)`) vs missing line (`Err(true)`).
    pub fn try_read_str(&self, section: &str, line: &str) -> Result<Option<&str>, bool> {
        let sec = self.find_section(section).ok_or(false)?;
        let item = sec.find(line).ok_or(true)?;
        Ok(item.has_value.then_some(item.value.as_str()))
    }

    /// Returns the section with this name, in any case, or `None`.
    pub fn find_section(&self, section: &str) -> Option<&Section> {
        self.position(section).ok().map(|at| &self.sections[at])
    }

    pub fn section_exist(&self, section: &str) -> bool {
        self.position(section).is_ok()
    }

    pub fn line_exist(&self, section: &str, line: &str) -> bool {
        self.find_section(section)
            .is_some_and(|found| found.find(line).is_some())
    }

    pub fn line_count(&self, section: &str) -> u32 {
        self.find_section(section)
            .map_or(0, |found| found.data.len() as u32)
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
        let found = self.find_section(section)?;
        found.data.get(usize::try_from(index).ok()?)
    }

    pub fn write_string(&mut self, section: &str, line: &str, value: &str) {
        let at = self.position(section).unwrap_or_else(|at| {
            let created = Section {
                name: lower(section),
                data: Vec::new(),
            };
            self.sections.insert(at, created);
            at
        });
        self.sections[at].insert(Item {
            name: line.to_string(),
            value: value.to_string(),
            has_value: !value.is_empty(),
        });
    }

    pub fn remove_line(&mut self, section: &str, line: &str) {
        if let Ok(at) = self.position(section) {
            self.sections[at].remove(line);
        }
    }

    pub fn remove_section(&mut self, section: &str) {
        if let Ok(at) = self.position(section) {
            self.sections.remove(at);
        }
    }

    /// Formats all sections and lines as an `.ltx` text file.
    pub fn to_ltx_string(&self) -> String {
        let mut out = String::new();
        for (idx, section) in self.sections.iter().enumerate() {
            if idx > 0 {
                out.push('\n');
            }
            out.push('[');
            out.push_str(&section.name);
            out.push_str("]\n");
            for item in &section.data {
                out.push_str(&item.name);
                if item.has_value {
                    out.push_str(" = ");
                    out.push_str(&item.value);
                }
                out.push('\n');
            }
        }
        out
    }

    /// X-Ray's `IsBOOL`: true for "on", "yes", "true" and "1", in any case.
    pub fn is_bool(value: &str) -> bool {
        ["on", "yes", "true", "1"]
            .iter()
            .any(|word| value.eq_ignore_ascii_case(word))
    }

    fn insert_section(&mut self, section: Section, modify_existing: bool) {
        match self
            .sections
            .binary_search_by(|have| have.name.as_str().cmp(section.name.as_str()))
        {
            Ok(at) if modify_existing || self.override_names => {
                self.sections[at] = section;
            }
            Ok(_) => {}
            Err(at) if !modify_existing || self.override_names => {
                self.sections.insert(at, section);
            }
            Err(_) => {}
        }
    }

    /// `#include "name"`: loads the file (or, with a wildcard, every file that
    /// matches it, in name order) relative to `folder`, whose sections join
    /// this ini.
    fn include(&mut self, line: &str, folder: &str, files: &dyn IniFiles) {
        let Some(name) = line
            .split_once('"')
            .and_then(|(_, rest)| rest.split_once('"'))
            .map(|(name, _)| normalize(name))
        else {
            return;
        };
        let full = format!("{folder}{name}");
        let include_folder = folder_of(&full);
        if name.contains('*') {
            let mask = name
                .rsplit_once('/')
                .map_or(name.as_str(), |(_, mask)| mask);
            let mut names = files.list(include_folder, mask);
            names.sort();
            for found in names {
                let path = format!("{include_folder}{found}");
                if let Some(text) = files.read(&path) {
                    self.load_text(&text, folder_of(&path), files);
                }
            }
        } else if let Some(text) = files.read(&full) {
            // The included file is loaded on its own and its sections join this
            // ini. As in X-Ray, the section this file was in stays open and can't
            // be inherited from yet.
            self.load_text(&text, include_folder, files);
        }
    }

    /// `[name]:parent, parent` or Anomaly DLTX `![name]:parent`: starts a
    /// section, seeding from an existing section when `modify` is true.
    fn start_section(&self, line: &str, modify: bool) -> Section {
        let mut section = Section::default();
        let open = usize::from(modify) + 1;
        let Some(close) = line.find(']') else {
            return section;
        };
        section.name = lower(&line[open..close]);
        if modify && let Some(existing) = self.find_section(&section.name) {
            section.data = existing.data.clone();
        }
        if let Some((_, parents)) = line.split_once("]:") {
            for parent in list_items(parents, ',') {
                if let Some(parent) = self.find_section(parent) {
                    for item in &parent.data {
                        section.insert(item.clone());
                    }
                }
            }
        }
        section
    }

    fn apply_body_line(section: &mut Section, line: &str, modify: bool, lines: &mut Lines<'_>) {
        if modify
            && let Some(removed) = line.strip_prefix('!')
            && !removed.contains('=')
        {
            let key = trim(removed);
            if !key.is_empty() {
                section.remove(key);
            }
            return;
        }
        let item = match line.split_once('=') {
            Some((name, value)) => {
                let name = trim(name);
                let name = if modify {
                    trim(name.strip_prefix('!').unwrap_or(name))
                } else {
                    name
                };
                let value = read_value(value, lines);
                Item {
                    name: name.to_string(),
                    has_value: !value.is_empty(),
                    value,
                }
            }
            None => Item {
                name: trim(line).to_string(),
                ..Item::default()
            },
        };
        if !item.name.is_empty() {
            section.insert(item);
        }
    }

    fn load_text(&mut self, text: &str, folder: &str, files: &dyn IniFiles) {
        let mut current: Option<(Section, bool)> = None;
        let mut lines = Lines { rest: text };
        while let Some(raw) = lines.next() {
            let line = strip_comment(trim(raw));
            if line.starts_with('#') && line.contains("#include") {
                self.include(line, folder, files);
            } else if line.starts_with('[') || line.starts_with("![") {
                if let Some((done, modify)) = current.take() {
                    self.insert_section(done, modify);
                }
                let modify = line.starts_with("![");
                current = Some((self.start_section(line, modify), modify));
            } else if let Some((section, modify)) = current.as_mut() {
                Self::apply_body_line(section, line, *modify, &mut lines);
            }
        }
        if let Some((done, modify)) = current {
            self.insert_section(done, modify);
        }
    }
}

/// The items of a list as X-Ray's `_GetItemCount` and `_GetItem` see them:
/// split by `separator` and trimmed, with no item after a separator at the end.
pub fn list_items(list: &str, separator: char) -> impl Iterator<Item = &str> {
    let body = (!list.is_empty()).then(|| list.strip_suffix(separator).unwrap_or(list));
    body.into_iter()
        .flat_map(move |body| body.split(separator))
        .map(trim)
}

/// X-Ray's `_GetItemCount`: counts the items of a list split by `separator`.
pub fn item_count(list: &str, separator: char) -> u32 {
    list_items(list, separator).count() as u32
}

/// X-Ray's `_GetItem`: returns the item at `index`, trimmed, or an empty
/// string past the end.
pub fn get_item(list: &str, index: u32, separator: char) -> String {
    list_items(list, separator)
        .nth(index as usize)
        .unwrap_or_default()
        .to_string()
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

    #[test]
    fn dltx_overrides_and_serialization_round_trip() {
        let text = "[wpn_ak74]\nrpm = 600\ncost = 4000\nobsolete = yes\n\
                    ![wpn_ak74]\nrpm = 650\n!obsolete\n![missing_sect]\nx = 1\n";
        let mut ini = Ini::parse(text, "", &NoFiles);
        assert_eq!(ini.read_string("wpn_ak74", "rpm"), Some("650"));
        assert_eq!(ini.read_string("wpn_ak74", "cost"), Some("4000"));
        assert!(!ini.line_exist("wpn_ak74", "obsolete"));
        assert!(!ini.section_exist("missing_sect"));

        ini.write_string("extra", "flag", "");
        let dumped = ini.to_ltx_string();
        let reloaded = Ini::parse(&dumped, "", &NoFiles);
        assert_eq!(reloaded.read_string("wpn_ak74", "rpm"), Some("650"));
        assert!(reloaded.line_exist("extra", "flag"));
        assert_eq!(reloaded.read_string("extra", "flag"), None);

        let mut re = reloaded;
        re.remove_section("extra");
        assert!(!re.section_exist("extra"));
    }
}
