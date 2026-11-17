//! A minimal .ltx reader for the converter: `[section]`, `key = value` and ';'
//! comments. The port of `Ltx` in `Converter/NoolithData/src/Text.cpp`. Keys
//! keep their order. Section inheritance (":parent") and #include are not
//! resolved here, as the games' configs are read by [`crate::ini`].

use std::collections::BTreeMap;

/// A section's lines, as (lower-case name, value) in file order.
pub type LtxSection = Vec<(String, String)>;

#[derive(Clone, Debug, Default)]
pub struct Ltx {
    sections: BTreeMap<String, LtxSection>,
}

fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\r', '\n'])
}

/// Returns the text before `end`, or all of it if there is no `end`.
fn before(text: &str, end: char) -> &str {
    text.split_once(end).map_or(text, |(start, _)| start)
}

impl Ltx {
    /// Parses a file's text. Lines before the first section, and `#` lines, are
    /// skipped. A section that appears twice gets the lines of both.
    pub fn new(text: &str) -> Ltx {
        let mut sections: BTreeMap<String, LtxSection> = BTreeMap::new();
        let mut current: Option<String> = None;
        for line in text.split('\n') {
            let line = trim(before(line, ';'));
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix('[') {
                let name = trim(before(rest, ']')).to_ascii_lowercase();
                sections.entry(name.clone()).or_default();
                current = Some(name);
                continue;
            }
            let Some(section) = current.as_ref().and_then(|name| sections.get_mut(name)) else {
                continue;
            };
            if line.starts_with('#') {
                continue;
            }
            section.push(match line.split_once('=') {
                None => (line.to_ascii_lowercase(), String::new()),
                Some((key, value)) => (trim(key).to_ascii_lowercase(), trim(value).to_string()),
            });
        }
        Ltx { sections }
    }

    /// Returns a section by its name, in any case.
    pub fn find(&self, section: &str) -> Option<&LtxSection> {
        self.sections.get(&section.to_ascii_lowercase())
    }

    pub fn sections(&self) -> &BTreeMap<String, LtxSection> {
        &self.sections
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ltx_parsing() {
        let ltx = Ltx::new(
            "[specification]\nwood\\wood_board1 = bump_mode[use:wood\\wood_board1_bump], material[2.00] ; comment\n",
        );
        let spec = ltx.find("Specification").unwrap();
        assert_eq!(spec.len(), 1);
        assert_eq!(
            spec[0],
            (
                "wood\\wood_board1".to_string(),
                "bump_mode[use:wood\\wood_board1_bump], material[2.00]".to_string()
            )
        );

        let ltx = Ltx::new(
            "before = lost\r\n[ A ]:parent\r\nKey = Value = more\r\n#include \"x\"\r\nBare\r\n[b\n[a]\nk2=\n",
        );
        assert_eq!(
            ltx.find("a").unwrap(),
            &[
                ("key".to_string(), "Value = more".to_string()),
                ("bare".to_string(), String::new()),
                ("k2".to_string(), String::new())
            ]
        );
        assert!(
            ltx.find("b").unwrap().is_empty()
                && ltx.sections().len() == 2
                && ltx.find("c").is_none()
        );
    }
}
