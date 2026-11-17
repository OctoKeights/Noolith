//! Game paths (the port of the path helpers in `VirtualFileSystem.cpp`), and
//! what the C++ used of `std::filesystem::path` and `NoolithData/Paths.h` for
//! the paths of the player's disk.

use crate::text::lower;
use std::path::{Component, Path, PathBuf};

/// Returns a disk path as text (`PathToUtf8`). A name that isn't Unicode loses
/// what can't be shown.
pub fn path_to_utf8(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Returns a disk path from text (`PathFromUtf8`), given as a game string: the
/// bytes of the name, each as a char. Where the system's names are bytes, they
/// are those bytes. Elsewhere, what isn't UTF-8 in them is replaced.
pub fn path_from_utf8(text: &str) -> PathBuf {
    let bytes = crate::text::to_game_bytes(text);
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        PathBuf::from(std::ffi::OsString::from_vec(bytes))
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// Orders two disk paths as `std::filesystem::path` compares them: by their
/// drive, then a rooted path after an unrooted one, then name by name as text
/// ("." and ".." are names too).
pub fn compare_paths(a: &Path, b: &Path) -> std::cmp::Ordering {
    let split = |p: &Path| {
        let mut prefix = std::ffi::OsString::new();
        let mut names = Vec::new();
        for part in p.components() {
            match part {
                Component::Prefix(drive) => prefix = drive.as_os_str().to_os_string(),
                Component::RootDir => {}
                other => names.push(other.as_os_str().to_os_string()),
            }
        }
        (prefix, p.has_root(), names)
    };
    split(a).cmp(&split(b))
}

/// `std::filesystem::path::lexically_normal`: the path without "." and with
/// "name/.." taken out, by its text alone.
pub fn lexically_normal(path: &Path) -> PathBuf {
    let mut out: Vec<Component> = Vec::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => match out.last() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir) => {} // "/.." is "/"
                _ => out.push(part),
            },
            _ => out.push(part),
        }
    }
    if out.is_empty() {
        return PathBuf::from(".");
    }
    out.iter().collect()
}

/// `std::filesystem::path::lexically_relative`: `path` as seen from `base`, by
/// their text alone. Empty when there is no such path (one is absolute and the
/// other isn't, different drives, or a base that climbs out with "..").
pub fn lexically_relative(path: &Path, base: &Path) -> PathBuf {
    let prefix = |p: &Path| match p.components().next() {
        Some(Component::Prefix(prefix)) => Some(prefix.as_os_str().to_os_string()),
        _ => None,
    };
    if prefix(path) != prefix(base)
        || path.is_absolute() != base.is_absolute()
        || (!path.has_root() && base.has_root())
    {
        return PathBuf::new();
    }
    let ours: Vec<Component> = path.components().collect();
    let theirs: Vec<Component> = base.components().collect();
    let mut same = 0;
    while same < ours.len() && same < theirs.len() && ours[same] == theirs[same] {
        same += 1;
    }
    if same == ours.len() && same == theirs.len() {
        return PathBuf::from(".");
    }
    let mut up = 0i64;
    for part in &theirs[same..] {
        match part {
            Component::ParentDir => up -= 1,
            Component::CurDir => {}
            _ => up += 1,
        }
    }
    if up < 0 {
        return PathBuf::new();
    }
    if up == 0 && same == ours.len() {
        return PathBuf::from(".");
    }
    let mut out = PathBuf::new();
    for _ in 0..up {
        out.push("..");
    }
    for part in &ours[same..] {
        out.push(part);
    }
    out
}

/// Lower-cases and converts '/' to '\\', as the games name their files.
pub fn normalize_game_path(path: &str) -> String {
    lower(path).replace('/', "\\")
}

/// A wildcard match in any case, supporting '*' and '?'. '*' also matches '\\'.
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

    #[test]
    fn paths_by_their_text() {
        assert_eq!(lexically_normal(Path::new("a/./b/../c")), Path::new("a/c"));
        assert_eq!(lexically_normal(Path::new("/../a")), Path::new("/a"));
        assert_eq!(lexically_normal(Path::new("../a")), Path::new("../a"));
        assert_eq!(lexically_normal(Path::new("a/..")), Path::new("."));
        use std::cmp::Ordering::{Equal, Less};
        // By name, not by character.
        assert_eq!(compare_paths(Path::new("a/b"), Path::new("a-b/c")), Less);
        assert_eq!(compare_paths(Path::new("a"), Path::new("/a")), Less);
        assert_eq!(compare_paths(Path::new("x/-y"), Path::new("x/..")), Less);
        assert_eq!(compare_paths(Path::new("a//b/"), Path::new("a/b")), Equal);
        assert_eq!(
            lexically_relative(Path::new("/a/b/c"), Path::new("/a")),
            Path::new("b/c")
        );
        assert_eq!(
            lexically_relative(Path::new("/a/d"), Path::new("/a/b/c")),
            Path::new("../../d")
        );
        assert_eq!(
            lexically_relative(Path::new("/a"), Path::new("/a")),
            Path::new(".")
        );
        assert_eq!(
            lexically_relative(Path::new("a"), Path::new("/a")),
            Path::new("")
        );
        assert_eq!(
            lexically_relative(Path::new("a"), Path::new("../..")),
            Path::new("")
        );
        assert_eq!(
            lexically_relative(Path::new("a"), Path::new("../b")),
            Path::new("a")
        ); // as the standard has it
    }
}
