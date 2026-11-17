//! X-Ray's UI XML files as `CUIXml` reads them. The port of
//! `Converter/NoolithData/src/Ui/UiXml.cpp` (OpenXRay xrCore/XML/XMLDocument
//! and xrUICore's `CUIXml`): a small XML reader, "a:b:c" node paths with an
//! index on the last name, attributes with defaults, #include lines, and the
//! widescreen "_16.xml" variant.
//!
//! Text is a game string (see [`crate::text`]): what a character reference
//! (`&#1055;`) stands for is added as the bytes of its UTF-8.

use crate::text::{atof, from_game_bytes, is_space, strtol, to_game_bytes};
use std::cell::RefCell;

/// One element: its name, its attributes in file order, its text (the element's
/// own character data, trimmed) and its child elements in file order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XmlNode {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<XmlNode>,
}

impl XmlNode {
    pub fn attribute(&self, attribute: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(name, _)| name == attribute)
            .map(|(_, value)| value.as_str())
    }

    /// Returns the child of that name, the `index`th of them.
    pub fn child(&self, child_name: &str, index: i32) -> Option<&XmlNode> {
        usize::try_from(index).ok().and_then(|index| {
            self.children
                .iter()
                .filter(|c| c.name == child_name)
                .nth(index)
        })
    }

    pub fn child_count(&self, child_name: &str) -> i32 {
        self.children
            .iter()
            .filter(|c| c.name == child_name)
            .count() as i32
    }
}

fn is_blank(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}

fn trim(s: &[u8]) -> &[u8] {
    let Some(a) = s.iter().position(|&c| !is_blank(c)) else {
        return &[];
    };
    let b = s.iter().rposition(|&c| !is_blank(c)).unwrap_or(a);
    &s[a..=b]
}

fn find(text: &[u8], what: &[u8], from: usize) -> Option<usize> {
    if from > text.len() {
        return None;
    }
    text[from..]
        .windows(what.len())
        .position(|window| window == what)
        .map(|at| from + at)
}

fn append_utf8(out: &mut Vec<u8>, cp: u64) {
    if cp < 0x80 {
        out.push(cp as u8);
    } else if cp < 0x800 {
        out.push((0xC0 | (cp >> 6)) as u8);
        out.push((0x80 | (cp & 0x3F)) as u8);
    } else if cp < 0x10000 {
        out.push((0xE0 | (cp >> 12)) as u8);
        out.push((0x80 | ((cp >> 6) & 0x3F)) as u8);
        out.push((0x80 | (cp & 0x3F)) as u8);
    } else {
        out.push((0xF0 | (cp >> 18)) as u8);
        out.push((0x80 | ((cp >> 12) & 0x3F)) as u8);
        out.push((0x80 | ((cp >> 6) & 0x3F)) as u8);
        out.push((0x80 | (cp & 0x3F)) as u8);
    }
}

/// C's `strtoul` in a base of 10 or 16: white space, a sign, "0x" before
/// hexadecimal digits, then the digits there are (none for 0).
fn strtoul(text: &[u8], base: u64) -> u64 {
    let mut pos = 0;
    while pos < text.len() && is_space(text[pos] as char) {
        pos += 1;
    }
    let negative = text.get(pos) == Some(&b'-');
    if matches!(text.get(pos), Some(b'-' | b'+')) {
        pos += 1;
    }
    if base == 16
        && text.get(pos) == Some(&b'0')
        && matches!(text.get(pos + 1), Some(b'x' | b'X'))
        && text.get(pos + 2).is_some_and(u8::is_ascii_hexdigit)
    {
        pos += 2;
    }
    let mut value = 0u64;
    let mut overflow = false;
    while let Some(digit) = text
        .get(pos)
        .and_then(|&c| (c as char).to_digit(base as u32))
    {
        match value
            .checked_mul(base)
            .and_then(|v| v.checked_add(u64::from(digit)))
        {
            Some(v) => value = v,
            None => overflow = true,
        }
        pos += 1;
    }
    if overflow {
        u64::MAX
    } else if negative {
        value.wrapping_neg()
    } else {
        value
    }
}

fn decode_entities(s: &[u8]) -> Vec<u8> {
    if !s.contains(&b'&') {
        return s.to_vec();
    }
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i] != b'&' {
            out.push(s[i]);
            i += 1;
            continue;
        }
        let Some(end) = find(s, b";", i).filter(|end| end - i <= 10) else {
            out.push(s[i]);
            i += 1;
            continue;
        };
        let name = &s[i + 1..end];
        match name {
            b"lt" => out.push(b'<'),
            b"gt" => out.push(b'>'),
            b"amp" => out.push(b'&'),
            b"quot" => out.push(b'"'),
            b"apos" => out.push(b'\''),
            [b'#', number @ ..] => {
                let hex = matches!(number.first(), Some(b'x' | b'X'));
                append_utf8(
                    &mut out,
                    if hex {
                        strtoul(&number[1..], 16)
                    } else {
                        strtoul(number, 10)
                    },
                );
            }
            _ => out.extend_from_slice(&s[i..=end]),
        }
        i = end + 1;
    }
    out
}

struct Parser<'a> {
    text: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn document(&mut self) -> Option<XmlNode> {
        let mut first = None;
        while self.skip_misc() {
            if self.at(b"<") {
                let Some(element) = self.element() else { break };
                if first.is_none() {
                    first = Some(element);
                }
            } else {
                self.pos += 1; // stray text outside the root
            }
        }
        first
    }

    fn at(&self, s: &[u8]) -> bool {
        self.text[self.pos.min(self.text.len())..].starts_with(s)
    }

    /// Moves to after the next `what` from `from` on, or to the end.
    fn past(&mut self, what: &[u8], from: usize) {
        self.pos = find(self.text, what, from).map_or(self.text.len(), |end| end + what.len());
    }

    /// Skips whitespace, comments, declarations and doctype. Returns false at the
    /// end.
    fn skip_misc(&mut self) -> bool {
        while self.pos < self.text.len() {
            if is_space(self.text[self.pos] as char) {
                self.pos += 1;
            } else if self.at(b"<!--") {
                self.past(b"-->", self.pos + 4);
            } else if self.at(b"<?") || self.at(b"<!") {
                self.past(b">", self.pos);
            } else {
                return true;
            }
        }
        false
    }

    fn name(&mut self) -> &[u8] {
        let start = self.pos;
        while self.pos < self.text.len() {
            let c = self.text[self.pos];
            if is_space(c as char) || matches!(c, b'>' | b'/' | b'=' | b'<') {
                break;
            }
            self.pos += 1;
        }
        &self.text[start..self.pos]
    }

    fn skip_space(&mut self) {
        while self.pos < self.text.len() && is_space(self.text[self.pos] as char) {
            self.pos += 1;
        }
    }

    fn element(&mut self) -> Option<XmlNode> {
        self.pos += 1; // '<'
        let mut node = XmlNode {
            name: from_game_bytes(self.name()),
            ..XmlNode::default()
        };
        if node.name.is_empty() {
            self.pos = self.text.len();
            return None;
        }
        // Attributes.
        loop {
            self.skip_space();
            if self.pos >= self.text.len() {
                return Some(node);
            }
            if self.at(b"/>") {
                self.pos += 2;
                return Some(node);
            }
            if self.text[self.pos] == b'>' {
                self.pos += 1;
                break;
            }
            let attribute = from_game_bytes(self.name());
            if attribute.is_empty() {
                self.pos += 1;
                continue;
            }
            self.skip_space();
            let mut value: &[u8] = &[];
            if self.pos < self.text.len() && self.text[self.pos] == b'=' {
                self.pos += 1;
                self.skip_space();
                if self.pos < self.text.len() && matches!(self.text[self.pos], b'"' | b'\'') {
                    let quote = self.text[self.pos];
                    self.pos += 1;
                    let end = find(self.text, &[quote], self.pos);
                    value = &self.text[self.pos..end.unwrap_or(self.text.len())];
                    self.pos = end.map_or(self.text.len(), |end| end + 1);
                } else {
                    let text = self.text;
                    let start = self.pos;
                    self.name();
                    value = &text[start..self.pos];
                }
            }
            node.attributes
                .push((attribute, from_game_bytes(&decode_entities(value))));
        }
        // Content.
        let mut content = Vec::new();
        while self.pos < self.text.len() {
            if self.at(b"</") {
                self.past(b">", self.pos);
                break;
            }
            if self.at(b"<!--") {
                self.past(b"-->", self.pos + 4);
            } else if self.at(b"<![CDATA[") {
                let end = find(self.text, b"]]>", self.pos + 9);
                content.extend_from_slice(&self.text[self.pos + 9..end.unwrap_or(self.text.len())]);
                self.pos = end.map_or(self.text.len(), |end| end + 3);
            } else if self.at(b"<?") {
                self.past(b">", self.pos);
            } else if self.text[self.pos] == b'<' {
                let Some(child) = self.element() else { break };
                node.children.push(child);
            } else {
                content.push(self.text[self.pos]);
                self.pos += 1;
            }
        }
        node.text = from_game_bytes(&decode_entities(trim(&content)));
        Some(node)
    }
}

/// Parses XML text into a tree (the root element). Comments, declarations and
/// entities are handled, and errors give the part parsed so far. #include
/// "file" lines are not resolved here (see [`XmlReader`]).
pub fn parse_xml(text: &str) -> Option<XmlNode> {
    let bytes = to_game_bytes(text);
    // Skip a UTF-8 BOM.
    let text = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    Parser { text, pos: 0 }.document()
}

/// Reads a file's text, or `None` if there is none. Paths are relative to the
/// game data root, with '/' ("configs/ui/ui_mm_main.xml").
pub type XmlReadFile<'a> = dyn Fn(&str) -> Option<String> + 'a;

fn slashes(path: &str) -> String {
    path.replace('\\', "/")
}

fn has_extension(file: &str) -> bool {
    match (file.rfind('.'), file.rfind(['/', '\\'])) {
        (Some(dot), Some(slash)) => dot > slash,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// Returns the file name `CUIXml` would load: "name.xml", or "name_16.xml" on a
/// widescreen display when that file exists (`exists` tells).
pub fn correct_xml_name(file: &str, widescreen: bool, exists: &dyn Fn(&str) -> bool) -> String {
    let mut name = file.to_string();
    if !has_extension(&name) {
        name += ".xml";
    }
    if widescreen {
        let dot = name.rfind('.').unwrap_or(name.len());
        let wide = format!("{}_16{}", &name[..dot], &name[dot..]);
        if exists(&wide) {
            return wide;
        }
    }
    name
}

/// Replaces `#include "path"` lines with that file's text (paths relative to
/// configs), as `XMLDocument::Load` does, and the included file's own includes
/// too.
fn resolve_includes(text: &str, read: &XmlReadFile, widescreen: bool, depth: i32) -> String {
    if !text.contains("#include") || depth > 8 {
        return text.to_string();
    }
    let blank = |c: char| matches!(c, ' ' | '\t' | '\r' | '\n');
    let mut out = String::new();
    let mut start = 0;
    while start < text.len() {
        let end = text[start..].find('\n').map_or(text.len(), |at| start + at);
        let line = &text[start..end];
        let trimmed = line.trim_matches(blank);
        if trimmed.starts_with("#include") {
            let q1 = trimmed.find('"');
            let q2 = q1.and_then(|q1| trimmed[q1 + 1..].find('"').map(|at| q1 + 1 + at));
            if let (Some(q1), Some(q2)) = (q1, q2) {
                let file = slashes(&trimmed[q1 + 1..q2]);
                // The folder and name split: the "_16" rule applies to the UI folder's files.
                let (folder, name) = match file.rfind('/') {
                    Some(slash) => (&file[..slash], &file[slash + 1..]),
                    None => ("", file.as_str()),
                };
                let in_folder = |n: &str| {
                    if folder.is_empty() {
                        n.to_string()
                    } else {
                        format!("{folder}/{n}")
                    }
                };
                let corrected = correct_xml_name(name, widescreen && folder == "ui", &|n| {
                    read(&format!("configs/{}", in_folder(n))).is_some()
                });
                if let Some(included) = read(&format!("configs/{}", in_folder(&corrected))) {
                    out += &resolve_includes(&included, read, widescreen, depth + 1);
                }
                out.push('\n');
            }
        } else {
            out += line;
            out.push('\n');
        }
        start = end + 1;
    }
    out
}

/// `CUIXml`: a loaded UI XML file. Paths name nodes from the local root,
/// "a:b:c" meaning child a of the root, its child b, and its child c, and the
/// index picks among same-named children at the last step. Attributes come back
/// as text, numbers or defaults when missing, as `ReadAttrib` and
/// `ReadAttribFlt` do.
#[derive(Clone, Debug, Default)]
pub struct XmlReader {
    root: Option<XmlNode>,
    /// The local root: which child to take at each step down from the root. It is
    /// in a cell, so that a node borrowed from the reader can be made its local
    /// root.
    local_root: RefCell<Vec<usize>>,
    file_name: String,
}

/// Finds the way down from `from` to `node` (the same node, not one like it),
/// if it is under it.
fn way_to(from: &XmlNode, node: &XmlNode, way: &mut Vec<usize>) -> bool {
    if std::ptr::eq(from, node) {
        return true;
    }
    for (index, child) in from.children.iter().enumerate() {
        way.push(index);
        if way_to(child, node, way) {
            return true;
        }
        way.pop();
    }
    false
}

impl XmlReader {
    pub fn new() -> XmlReader {
        XmlReader::default()
    }

    /// Loads "configs/<folder>/<file>" (folder "ui" for the UI files), as
    /// `CUIXml::Load` does: ".xml" is added when missing, and on a widescreen
    /// display "<file>_16.xml" is used when it exists. #include "ui\\file.xml"
    /// lines bring in that file (relative to configs). Returns false if it is not
    /// found.
    pub fn load(&mut self, read: &XmlReadFile, folder: &str, file: &str, widescreen: bool) -> bool {
        let dir = format!("configs/{}/", slashes(folder));
        let name = correct_xml_name(&slashes(file), widescreen, &|n| {
            read(&format!("{dir}{n}")).is_some()
        });
        let Some(text) = read(&format!("{dir}{name}")) else {
            return false;
        };
        self.file_name = name;
        self.root = parse_xml(&resolve_includes(&text, read, widescreen, 0));
        self.local_root.borrow_mut().clear();
        self.root.is_some()
    }

    /// Parses text directly (for tests).
    pub fn load_text(&mut self, text: &str) -> bool {
        self.root = parse_xml(text);
        self.local_root.borrow_mut().clear();
        self.root.is_some()
    }

    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    pub fn root(&self) -> Option<&XmlNode> {
        self.root.as_ref()
    }

    pub fn local_root(&self) -> Option<&XmlNode> {
        self.local_root
            .borrow()
            .iter()
            .try_fold(self.root.as_ref()?, |node, &index| node.children.get(index))
    }

    /// Sets the node paths start from: a node of this file, or `None` for its root
    /// (as is a node that is not this file's).
    pub fn set_local_root(&self, node: Option<&XmlNode>) {
        let mut way = Vec::new();
        if let (Some(root), Some(node)) = (self.root.as_ref(), node) {
            if !way_to(root, node, &mut way) {
                way.clear();
            }
        }
        *self.local_root.borrow_mut() = way;
    }

    /// Returns the node at `path` from `from`, or `None`. An empty path is `from`
    /// itself.
    pub fn navigate_from<'a>(
        &self,
        from: Option<&'a XmlNode>,
        path: &str,
        index: i32,
    ) -> Option<&'a XmlNode> {
        let mut node = from?;
        if path.is_empty() {
            return Some(node);
        }
        let mut parts = path.split(':').peekable();
        while let Some(part) = parts.next() {
            node = node.child(part, if parts.peek().is_none() { index } else { 0 })?;
        }
        Some(node)
    }

    /// Returns the node at `path` (from the local root), or `None`. An empty path
    /// is the local root.
    pub fn navigate_to_node(&self, path: &str, index: i32) -> Option<&XmlNode> {
        self.navigate_from(self.local_root(), path, index)
    }

    pub fn node_exist(&self, path: &str, index: i32) -> bool {
        self.navigate_to_node(path, index).is_some()
    }

    pub fn get_nodes_num(&self, path: &str, index: i32, tag: &str) -> i32 {
        self.nodes_num_of(self.navigate_to_node(path, index), tag)
    }

    pub fn nodes_num_of(&self, node: Option<&XmlNode>, tag: &str) -> i32 {
        node.map_or(0, |node| node.child_count(tag))
    }

    pub fn read(&self, path: &str, index: i32, default_value: &str) -> String {
        self.read_of(self.navigate_to_node(path, index), default_value)
    }

    pub fn read_of(&self, node: Option<&XmlNode>, default_value: &str) -> String {
        node.map_or(default_value, |node| node.text.as_str())
            .to_string()
    }

    pub fn read_flt(&self, path: &str, index: i32, default_value: f32) -> f32 {
        self.read_flt_of(self.navigate_to_node(path, index), default_value)
    }

    pub fn read_flt_of(&self, node: Option<&XmlNode>, default_value: f32) -> f32 {
        node.filter(|node| !node.text.is_empty())
            .map_or(default_value, |node| atof(&node.text) as f32)
    }

    pub fn read_int(&self, path: &str, index: i32, default_value: i32) -> i32 {
        self.navigate_to_node(path, index)
            .filter(|node| !node.text.is_empty())
            .map_or(default_value, |node| strtol(&node.text).0)
    }

    pub fn read_attrib(
        &self,
        path: &str,
        index: i32,
        attribute: &str,
        default_value: &str,
    ) -> String {
        self.read_attrib_of(self.navigate_to_node(path, index), attribute, default_value)
    }

    pub fn read_attrib_of(
        &self,
        node: Option<&XmlNode>,
        attribute: &str,
        default_value: &str,
    ) -> String {
        node.and_then(|node| node.attribute(attribute))
            .unwrap_or(default_value)
            .to_string()
    }

    pub fn read_attrib_flt(
        &self,
        path: &str,
        index: i32,
        attribute: &str,
        default_value: f32,
    ) -> f32 {
        self.read_attrib_flt_of(self.navigate_to_node(path, index), attribute, default_value)
    }

    pub fn read_attrib_flt_of(
        &self,
        node: Option<&XmlNode>,
        attribute: &str,
        default_value: f32,
    ) -> f32 {
        node.and_then(|node| node.attribute(attribute))
            .filter(|value| !value.is_empty())
            .map_or(default_value, |value| atof(value) as f32)
    }

    pub fn read_attrib_int(
        &self,
        path: &str,
        index: i32,
        attribute: &str,
        default_value: i32,
    ) -> i32 {
        self.read_attrib_int_of(self.navigate_to_node(path, index), attribute, default_value)
    }

    pub fn read_attrib_int_of(
        &self,
        node: Option<&XmlNode>,
        attribute: &str,
        default_value: i32,
    ) -> i32 {
        node.and_then(|node| node.attribute(attribute))
            .filter(|value| !value.is_empty())
            .map_or(default_value, |value| strtol(value).0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// The XML reader's part of the C++ tests' `TestUi`.
    #[test]
    fn reading() {
        let mut xml = XmlReader::new();
        assert!(xml.load_text("<a x=\"1\"><b>t1</b><b y=\"2.5\">t2</b><c><d>deep</d></c></a>"));
        // The root's attribute, an indexed node and a float attribute, a path and a
        // node count, and a missing node giving the default.
        assert_eq!(xml.read_attrib_int("", 0, "x", 0), 1);
        assert!(xml.read("b", 1, "") == "t2" && xml.read_attrib_flt("b", 1, "y", 0.0) == 2.5);
        assert!(xml.read("c:d", 0, "") == "deep" && xml.get_nodes_num("", 0, "b") == 2);
        assert_eq!(xml.read_attrib("missing", 0, "x", "def"), "def");
        assert!(
            xml.node_exist("c:d", 0)
                && !xml.node_exist("c:d", 1)
                && !xml.node_exist("c:e", 0)
                && !xml.node_exist("b", -1)
        );
        assert!(
            xml.read_int("c:d", 0, 7) == 0
                && xml.read_int("c", 0, 7) == 7
                && xml.read_flt("b", 5, 1.5) == 1.5
        );

        // A local root: paths start from it, and a node of another file is the root.
        let copy = xml.navigate_to_node("c", 0).cloned();
        xml.set_local_root(xml.navigate_to_node("c", 0));
        assert!(
            xml.local_root().is_some_and(|node| node.name == "c")
                && xml.read("d", 0, "") == "deep"
                && !xml.node_exist("b", 0)
        );
        xml.set_local_root(xml.navigate_to_node("d", 0));
        assert!(
            xml.local_root().is_some_and(|node| node.name == "d") && xml.read("", 0, "") == "deep"
        );
        xml.set_local_root(copy.as_ref());
        assert!(xml.local_root().is_some_and(|node| node.name == "a") && xml.node_exist("b", 0));
        xml.set_local_root(xml.navigate_to_node("c", 0));
        xml.set_local_root(None);
        assert!(xml.local_root().is_some_and(|node| node.name == "a"));
    }

    #[test]
    fn parsing() {
        let text = "\u{ef}\u{bb}\u{bf}<?xml version=\"1.0\"?>\n<!DOCTYPE w>\n<!-- c --> stray\n<w a = 'x&amp;y' b=bare c d=\"&lt;&#65;&#x42;&unknown;&#1055;\">\n  one <![CDATA[<two>]]> <!-- gone --> <?pi?>\n  <e/><e k=\"v\" />three &gt;\n</w><second/>";
        let root = parse_xml(text).unwrap();
        assert_eq!(root.name, "w");
        assert_eq!(
            root.attributes,
            [
                ("a", "x&y"),
                ("b", "bare"),
                ("c", ""),
                ("d", "<AB&unknown;\u{d0}\u{9f}")
            ]
            .map(|(n, v)| (n.to_string(), v.to_string()))
        );
        assert_eq!(root.text, "one <two>  \n  three >");
        assert!(
            root.children.len() == 2
                && root.child_count("e") == 2
                && root.child("e", 1).unwrap().attribute("k") == Some("v")
                && root.child("e", 2).is_none()
        );
        // What is cut short gives the part parsed so far, and nothing gives nothing.
        assert_eq!(
            parse_xml("<a><b x=\"1").unwrap().children[0].attributes,
            [("x".to_string(), "1".to_string())]
        );
        assert!(
            parse_xml("").is_none()
                && parse_xml("  text only ").is_none()
                && parse_xml("< >").is_none()
        );
    }

    #[test]
    fn files() {
        let files: BTreeMap<&str, &str> = [
            ("configs/ui/menu.xml", "<w>\n  #include \"ui\\part.xml\"\n#include \"misc\\other\"\n#include \"ui\\missing.xml\"\n#include broken\n<end/>\n</w>"),
            ("configs/ui/menu_16.xml", "<wide/>"),
            ("configs/ui/part.xml", "<part/>"),
            ("configs/ui/part_16.xml", "<part16/>"),
            ("configs/misc/other.xml", "<other/>"),
            ("configs/misc/other_16.xml", "<other16/>"),
        ]
        .into_iter()
        .collect();
        let read = |path: &str| files.get(path).map(|text| text.to_string());
        let names = |xml: &XmlReader| {
            xml.root()
                .unwrap()
                .children
                .iter()
                .map(|c| c.name.clone())
                .collect::<Vec<_>>()
        };

        // ".xml" is added, includes come from configs, and a line that names no file is
        // dropped.
        let mut xml = XmlReader::new();
        assert!(xml.load(&read, "ui", "menu", false) && xml.file_name() == "menu.xml");
        assert_eq!(names(&xml), ["part", "other", "end"]);
        // Widescreen: the "_16" file when there is one, and for the UI folder's
        // includes only.
        assert!(
            xml.load(&read, "ui", "menu.xml", true)
                && xml.file_name() == "menu_16.xml"
                && xml.root().unwrap().name == "wide"
        );
        assert!(xml.load(&read, "ui", "part", true) && xml.file_name() == "part_16.xml");
        assert!(!xml.load(&read, "ui", "nothing", true));
        assert_eq!(
            correct_xml_name("a.b/c", true, &|name| name == "a.b/c_16.xml"),
            "a.b/c_16.xml"
        );
        assert_eq!(correct_xml_name("c.xml", true, &|_| false), "c.xml");
    }
}
