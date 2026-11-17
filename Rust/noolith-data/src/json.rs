//! A small JSON reader for the files the converter writes itself
//! (manifest.json, models.json, ...), so that a later run can merge into them.
//! The port of `Converter/NoolithData/include/NoolithData/Json.h` and
//! `Text.cpp`'s `JsonEscape`. Each value remembers where it is in the source
//! text, which lets entries be copied over unchanged.

use crate::text::strtod;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Json {
    #[default]
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    /// In file order.
    Object(Vec<(String, JsonValue)>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct JsonValue {
    pub value: Json,
    /// The value is `[begin, end)` of the parsed text.
    pub begin: usize,
    pub end: usize,
}

impl JsonValue {
    /// Returns a member of an object by name (the first of that name).
    pub fn find(&self, key: &str) -> Option<&JsonValue> {
        match &self.value {
            Json::Object(members) => members
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn string_or(&self, key: &str, fallback: &str) -> String {
        match self.find(key).map(|member| &member.value) {
            Some(Json::String(text)) => text.clone(),
            _ => fallback.to_string(),
        }
    }

    pub fn number_or(&self, key: &str, fallback: f64) -> f64 {
        match self.find(key).map(|member| &member.value) {
            Some(Json::Number(number)) => *number,
            _ => fallback,
        }
    }

    pub fn bool_or(&self, key: &str, fallback: bool) -> bool {
        match self.find(key).map(|member| &member.value) {
            Some(Json::Bool(boolean)) => *boolean,
            _ => fallback,
        }
    }

    pub fn is_object(&self) -> bool {
        matches!(self.value, Json::Object(_))
    }

    /// Returns the items of an array (none for anything else).
    pub fn array(&self) -> &[JsonValue] {
        match &self.value {
            Json::Array(items) => items,
            _ => &[],
        }
    }

    /// Returns the members of an object, in file order (none for anything else).
    pub fn members(&self) -> &[(String, JsonValue)] {
        match &self.value {
            Json::Object(members) => members,
            _ => &[],
        }
    }

    /// Returns the text of a string (empty for anything else).
    pub fn text(&self) -> &str {
        match &self.value {
            Json::String(text) => text,
            _ => "",
        }
    }
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn literal(&mut self, word: &str) -> bool {
        if !self.bytes[self.pos..].starts_with(word.as_bytes()) {
            return false;
        }
        self.pos += word.len();
        true
    }

    fn hex4(&mut self) -> Option<u32> {
        if self.pos + 4 > self.bytes.len() {
            return None;
        }
        let mut value = 0;
        for _ in 0..4 {
            let digit = (self.bytes[self.pos] as char).to_digit(16);
            self.pos += 1;
            value = (value << 4) | digit?;
        }
        Some(value)
    }

    fn string(&mut self) -> Option<String> {
        if self.peek() != Some(b'"') {
            return None;
        }
        self.pos += 1;
        let mut out: Vec<u8> = Vec::new();
        while self.pos < self.bytes.len() {
            let c = self.bytes[self.pos];
            self.pos += 1;
            if c == b'"' {
                // The text was UTF-8 and only whole escapes were replaced, so this is too.
                return Some(String::from_utf8_lossy(&out).into_owned());
            }
            if c != b'\\' {
                out.push(c);
                continue;
            }
            let escape = self.peek()?;
            self.pos += 1;
            match escape {
                b'"' => out.push(b'"'),
                b'\\' => out.push(b'\\'),
                b'/' => out.push(b'/'),
                b'b' => out.push(0x08),
                b'f' => out.push(0x0C),
                b'n' => out.push(b'\n'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                b'u' => {
                    let mut code = self.hex4()?;
                    if (0xD800..0xDC00).contains(&code)
                        && self.bytes[self.pos..].starts_with(b"\\u")
                    {
                        self.pos += 2;
                        let low = self.hex4()?;
                        if !(0xDC00..0xE000).contains(&low) {
                            return None;
                        }
                        code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                    }
                    // Half of a pair alone is no character. The C++ wrote its bytes anyway.
                    let mut buffer = [0u8; 4];
                    out.extend_from_slice(
                        char::from_u32(code)
                            .unwrap_or('\u{FFFD}')
                            .encode_utf8(&mut buffer)
                            .as_bytes(),
                    );
                }
                _ => return None,
            }
        }
        None
    }

    fn value(&mut self, depth: u32) -> Option<JsonValue> {
        if depth > 64 {
            return None;
        }
        self.space();
        let begin = self.pos;
        let value = match self.peek()? {
            b'{' => {
                self.pos += 1;
                self.space();
                let mut members = Vec::new();
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                } else {
                    loop {
                        self.space();
                        let key = self.string()?;
                        self.space();
                        let colon = self.peek()?;
                        self.pos += 1;
                        if colon != b':' {
                            return None;
                        }
                        let member = self.value(depth + 1)?;
                        members.push((key, member));
                        self.space();
                        if self.peek() == Some(b',') {
                            self.pos += 1;
                            continue;
                        }
                        let close = self.peek()?;
                        self.pos += 1;
                        if close != b'}' {
                            return None;
                        }
                        break;
                    }
                }
                Json::Object(members)
            }
            b'[' => {
                self.pos += 1;
                self.space();
                let mut items = Vec::new();
                if self.peek() == Some(b']') {
                    self.pos += 1;
                } else {
                    loop {
                        items.push(self.value(depth + 1)?);
                        self.space();
                        if self.peek() == Some(b',') {
                            self.pos += 1;
                            continue;
                        }
                        let close = self.peek()?;
                        self.pos += 1;
                        if close != b']' {
                            return None;
                        }
                        break;
                    }
                }
                Json::Array(items)
            }
            b'"' => Json::String(self.string()?),
            b't' => self.literal("true").then_some(Json::Bool(true))?,
            b'f' => self.literal("false").then_some(Json::Bool(false))?,
            b'n' => self.literal("null").then_some(Json::Null)?,
            _ => {
                // A number never starts inside a character, so the cut is a valid one.
                let (number, length) = strtod(self.text.get(self.pos..)?);
                if length == 0 {
                    return None;
                }
                self.pos += length;
                Json::Number(number)
            }
        };
        Some(JsonValue {
            value,
            begin,
            end: self.pos,
        })
    }
}

/// Parses text. Returns nothing if it isn't valid JSON.
pub fn parse_json(text: &str) -> Option<JsonValue> {
    let mut parser = Parser {
        text,
        bytes: text.as_bytes(),
        pos: 0,
    };
    let value = parser.value(0)?;
    parser.space();
    (parser.pos == text.len()).then_some(value)
}

/// Reads a whole file as text. Returns empty if it can't be read.
pub fn read_text_file(path: &Path) -> String {
    std::fs::read(path)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
}

/// For a run limited to some files: adds to `entries` the members of object
/// `member` in the index file `path` that this run didn't make, as their JSON
/// text, if that file is in the same format and version. A file in an older
/// layout is left out, not mixed in.
pub fn merge_index_entries(
    path: &Path,
    format: &str,
    version: f64,
    member: &str,
    entries: &mut BTreeMap<String, String>,
) {
    let text = read_text_file(path);
    if text.is_empty() {
        return;
    }
    let Some(root) = parse_json(&text) else {
        return;
    };
    if !root.is_object()
        || root.string_or("format", "") != format
        || root.number_or("version", -1.0) != version
    {
        return;
    }
    let Some(items) = root.find(member).filter(|items| items.is_object()) else {
        return;
    };
    for (name, value) in items.members() {
        // This keeps this run's entries.
        entries
            .entry(name.clone())
            .or_insert_with(|| text[value.begin..value.end].to_string());
    }
}

/// Escapes a string for a JSON string literal (without the quotes).
pub fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_io::{test_folder, write_file_atomic};

    #[test]
    fn json_reader() {
        let json = parse_json("{\"a\": [1, 2.5, \"x\\u00e9\"], \"b\": {\"c\": true}, \"d\": null}")
            .unwrap();
        let a = json.find("a").unwrap();
        assert!(
            a.array().len() == 3
                && a.array()[2].text() == "x\u{e9}"
                && a.array()[1].value == Json::Number(2.5)
        );
        assert!(
            json.find("b").unwrap().bool_or("c", false)
                && json.find("d").unwrap().value == Json::Null
        );
        assert!(parse_json("{\"a\": }").is_none());
        assert_eq!((a.begin, a.end), (6, 25));
        assert_eq!(json.string_or("missing", "fallback"), "fallback");
        assert_eq!(json.number_or("a", 7.0), 7.0); // not a number

        assert!(
            parse_json(" [ ] ").unwrap().array().is_empty()
                && parse_json("{}").unwrap().members().is_empty()
        );
        assert_eq!(
            parse_json("\"\\ud83d\\ude00\\n\\/\"").unwrap().text(),
            "\u{1F600}\n/"
        );
        assert_eq!(parse_json("-1.5e2").unwrap().value, Json::Number(-150.0));
        for bad in [
            "",
            "[1,]",
            "[1 2]",
            "{\"a\" 1}",
            "tru",
            "\"open",
            "\"\\x\"",
            "1 2",
            "{\"a\":1,}",
            "\"\\ud83d\\u0041\"",
        ] {
            assert!(parse_json(bad).is_none(), "{bad}");
        }
        // No deeper than 64 levels.
        assert!(parse_json(&format!("{}{}", "[".repeat(65), "]".repeat(65))).is_some());
        assert!(parse_json(&format!("{}{}", "[".repeat(66), "]".repeat(66))).is_none());
    }

    #[test]
    fn escaping_and_merging() {
        assert_eq!(
            json_escape("a\"b\\c\n\r\t\u{1}\u{44F}"),
            "a\\\"b\\\\c\\n\\r\\t\\u0001\u{44F}"
        );

        let root = test_folder("json");
        let file = root.join("models.json");
        write_file_atomic(&file, b"{\"format\": \"models\", \"version\": 2, \"models\": {\"old\": {\"x\": [1, 2]}, \"both\": 1}}").unwrap();
        let mut entries = BTreeMap::new();
        entries.insert("both".to_string(), "2".to_string());
        merge_index_entries(&file, "models", 2.0, "models", &mut entries);
        assert_eq!(
            entries.get("old").map(String::as_str),
            Some("{\"x\": [1, 2]}")
        );
        assert_eq!(entries.get("both").map(String::as_str), Some("2")); // this run's entry is kept
        let mut none = BTreeMap::new();
        merge_index_entries(&file, "models", 3.0, "models", &mut none); // another version
        merge_index_entries(&file, "other", 2.0, "models", &mut none);
        merge_index_entries(
            &root.join("missing.json"),
            "models",
            2.0,
            "models",
            &mut none,
        );
        assert!(none.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
