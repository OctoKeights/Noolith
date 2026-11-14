//! Game paths (the port of the path helpers in `VirtualFileSystem.cpp`).

use crate::text::lower;

/// Lower-cases and converts '/' to '\\', as the games name their files.
pub fn normalize_game_path(path: &str) -> String {
    lower(path).replace('/', "\\")
}

/// Case-insensitive wildcard match supporting '*' and '?'. '*' also matches '\\'.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = normalize_game_path(pattern).chars().collect();
    let text: Vec<char> = normalize_game_path(text).chars().collect();
    let (mut p, mut t) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            p += 1;
            mark = t;
        } else if let Some(s) = star {
            p = s + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcards() {
        assert!(wildcard_match("*.ltx", "System.LTX"));
        assert!(wildcard_match("w_*.ltx", "w_ak74.ltx"));
        assert!(wildcard_match("a?c", "abc"));
        assert!(wildcard_match("*", "weapons\\w_ak74.ltx"));
        assert!(wildcard_match("weapons/*", "weapons\\upgrades\\x.ltx"));
        assert!(!wildcard_match("*.ltx", "system.xml"));
        assert!(!wildcard_match("a?c", "ac"));
    }
}
