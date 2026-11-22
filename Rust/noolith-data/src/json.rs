//! A small JSON reader for the files the converter writes itself
//! (manifest.json, models.json, ...), so that a later run can merge into them.
//! The port of `Converter/NoolithData/include/NoolithData/Json.h` and
//! `Text.cpp`'s `JsonEscape`. Each value remembers where it is in the source
//! text, which lets entries be copied over unchanged.

use crate::text::strtod;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::ops::Range;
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
    /// Where the value is in the parsed text.
    pub span: Range<usize>,
}

impl JsonValue {
    /// Returns a member of an object by name (the first of that name).
    pub fn find(&self, key: &str) -> Option<&JsonValue> {
        self.members()
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    /// Returns the text of a string.
    pub fn as_str(&self) -> Option<&str> {
        match &self.value {
            Json::String(text) => Some(text),
            _ => None,
        }
    }

    /// Returns a number.
    pub fn as_f64(&self) -> Option<f64> {
        match self.value {
            Json::Number(number) => Some(number),
            _ => None,
        }
    }

    /// Returns a boolean.
    pub fn as_bool(&self) -> Option<bool> {
        match self.value {
            Json::Bool(boolean) => Some(boolean),
            _ => None,
        }
    }

    /// Returns the string member `key`, or `fallback` if there is none.
    pub fn string_or(&self, key: &str, fallback: &str) -> String {
        self.find(key)
            .and_then(JsonValue::as_str)
            .unwrap_or(fallback)
            .to_string()
    }

    /// Returns the number member `key`, or `fallback` if there is none.
    pub fn number_or(&self, key: &str, fallback: f64) -> f64 {
        self.find(key)
            .and_then(JsonValue::as_f64)
            .unwrap_or(fallback)
    }

    /// Returns the boolean member `key`, or `fallback` if there is none.
    pub fn bool_or(&self, key: &str, fallback: bool) -> bool {
        self.find(key)
            .and_then(JsonValue::as_bool)
            .unwrap_or(fallback)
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
        self.as_str().unwrap_or_default()
    }
}

/// How deep arrays and objects may nest.
const MAX_DEPTH: u32 = 64;

struct Parser<'a> {
    text: &'a str,
    position: usize,
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a [u8] {
        &self.text.as_bytes()[self.position..]
    }

    fn peek(&self) -> Option<u8> {
        self.rest().first().copied()
    }

    /// Takes the next byte, whatever it is.
    fn next_byte(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.position += 1;
        Some(byte)
    }

    /// Takes the next byte if it is `byte`.
    fn take(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        if found {
            self.position += 1;
        }
        found
    }

    /// Takes `word` if the text goes on with it.
    fn take_word(&mut self, word: &str) -> bool {
        let found = self.rest().starts_with(word.as_bytes());
        if found {
            self.position += word.len();
        }
        found
    }

    fn skip_space(&mut self) {
        let spaces = self
            .rest()
            .iter()
            .take_while(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
            .count();
        self.position += spaces;
    }

    /// Reads the four hexadecimal digits of a `\u` escape.
    fn hex4(&mut self) -> Option<u32> {
        let digits = self.rest().get(..4)?;
        self.position += 4;
        digits.iter().try_fold(0, |value, &digit| {
            Some((value << 4) | char::from(digit).to_digit(16)?)
        })
    }

    /// Reads the code point of a `\u` escape (after the "\u"), with the low half
    /// of a surrogate pair if one follows.
    fn unicode_escape(&mut self) -> Option<char> {
        let high = self.hex4()?;
        let code = if (0xD800..0xDC00).contains(&high) && self.take_word("\\u") {
            let low = self.hex4()?;
            if !(0xDC00..0xE000).contains(&low) {
                return None;
            }
            0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00)
        } else {
            high
        };
        // Half of a pair alone is no character. The C++ wrote its bytes anyway.
        Some(char::from_u32(code).unwrap_or('\u{FFFD}'))
    }

    fn string(&mut self) -> Option<String> {
        if !self.take(b'"') {
            return None;
        }
        let mut out: Vec<u8> = Vec::new();
        loop {
            match self.next_byte()? {
                // The text was UTF-8 and only whole escapes were replaced, so this is too.
                b'"' => return Some(String::from_utf8_lossy(&out).into_owned()),
                b'\\' => {
                    let unescaped = match self.next_byte()? {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{C}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => self.unicode_escape()?,
                        _ => return None,
                    };
                    out.extend_from_slice(unescaped.encode_utf8(&mut [0; 4]).as_bytes());
                }
                byte => out.push(byte),
            }
        }
    }

    /// Reads the items of an array or the members of an object, up to `close`,
    /// with `item` reading each. The opening bracket has been taken.
    fn sequence(&mut self, close: u8, mut item: impl FnMut(&mut Self) -> Option<()>) -> Option<()> {
        self.skip_space();
        if self.take(close) {
            return Some(());
        }
        loop {
            item(self)?;
            self.skip_space();
            if !self.take(b',') {
                return (self.next_byte()? == close).then_some(());
            }
        }
    }

    fn value(&mut self, depth: u32) -> Option<JsonValue> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.skip_space();
        let begin = self.position;
        let value = match self.peek()? {
            b'{' => {
                self.position += 1;
                let mut members = Vec::new();
                self.sequence(b'}', |parser| {
                    parser.skip_space();
                    let key = parser.string()?;
                    parser.skip_space();
                    if parser.next_byte()? != b':' {
                        return None;
                    }
                    members.push((key, parser.value(depth + 1)?));
                    Some(())
                })?;
                Json::Object(members)
            }
            b'[' => {
                self.position += 1;
                let mut items = Vec::new();
                self.sequence(b']', |parser| {
                    items.push(parser.value(depth + 1)?);
                    Some(())
                })?;
                Json::Array(items)
            }
            b'"' => Json::String(self.string()?),
            b't' => self.take_word("true").then_some(Json::Bool(true))?,
            b'f' => self.take_word("false").then_some(Json::Bool(false))?,
            b'n' => self.take_word("null").then_some(Json::Null)?,
            _ => {
                // A number never starts inside a character, so the cut is a valid one.
                let (number, length) = strtod(self.text.get(self.position..)?);
                if length == 0 {
                    return None;
                }
                self.position += length;
                Json::Number(number)
            }
        };
        Some(JsonValue {
            value,
            span: begin..self.position,
        })
    }
}

/// Parses text. Returns nothing if it isn't valid JSON.
///
/// ```
/// use noolith_data::json::parse_json;
/// let root = parse_json(r#"{"format": "models", "version": 2}"#).unwrap();
/// assert_eq!(root.string_or("format", ""), "models");
/// assert_eq!(root.number_or("version", 0.0), 2.0);
/// ```
pub fn parse_json(text: &str) -> Option<JsonValue> {
    let mut parser = Parser { text, position: 0 };
    let value = parser.value(0)?;
    parser.skip_space();
    (parser.position == text.len()).then_some(value)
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
            .or_insert_with(|| text[value.span.clone()].to_string());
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
            c if c < ' ' => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out
}

/// Writes an index file: `{"format", "version", <extra_members>, "<member>":
/// {key: entry, ...}}`, with the entries sorted by key. A run limited to a
/// pattern keeps the entries of the existing file that it didn't redo.
pub(crate) fn write_index(
    path: &Path,
    format: &str,
    version: f64,
    extra_members: &str,
    member: &str,
    mut entries: BTreeMap<String, String>,
    merge_existing: bool,
) -> Result<(), crate::file_io::WriteError> {
    if merge_existing {
        merge_index_entries(path, format, version, member, &mut entries);
    }
    let mut json = format!(
        "{{\n  \"format\": \"{format}\",\n  \"version\": {},\n{extra_members}  \"{member}\": {{",
        crate::text::format_g(version, 6)
    );
    for (i, (key, entry)) in entries.iter().enumerate() {
        let separator = if i == 0 { "\n" } else { ",\n" };
        let _ = write!(json, "{separator}    \"{}\": {entry}", json_escape(key));
    }
    json += "\n  }\n}\n";
    crate::file_io::write_file_atomic(path, json.as_bytes())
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
        assert_eq!(a.span, 6..25);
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
