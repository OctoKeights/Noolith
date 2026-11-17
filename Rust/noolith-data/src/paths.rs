//! Game paths (the port of the path helpers in `VirtualFileSystem.cpp`), and
//! what the C++ used of `std::filesystem::path` and `NoolithData/Paths.h` for
//! the paths of the player's disk.

use crate::text::lower;
use std::cmp::Ordering;
use std::ffi::OsStr;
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

/// Returns a path's drive (its Windows prefix), or empty if it has none.
fn drive(path: &Path) -> &OsStr {
    match path.components().next() {
        Some(Component::Prefix(prefix)) => prefix.as_os_str(),
        _ => OsStr::new(""),
    }
}

/// Orders two disk paths as `std::filesystem::path` compares them: by their
/// drive, then a rooted path after an unrooted one, then name by name as text
/// ("." and ".." are names too).
pub fn compare_paths(a: &Path, b: &Path) -> Ordering {
    fn names(path: &Path) -> impl Iterator<Item = &OsStr> {
        path.components()
            .filter(|part| !matches!(part, Component::Prefix(_) | Component::RootDir))
            .map(Component::as_os_str)
    }
    drive(a)
        .cmp(drive(b))
        .then(a.has_root().cmp(&b.has_root()))
        .then_with(|| names(a).cmp(names(b)))
}

/// `std::filesystem::path::lexically_normal`: the path without "." and with
/// "name/.." taken out, by its text alone.
pub fn lexically_normal(path: &Path) -> PathBuf {
    let mut out: Vec<Component> = Vec::new();
    for part in path.components() {
        match (part, out.last()) {
            (Component::CurDir, _) => {}
            (Component::ParentDir, Some(Component::Normal(_))) => {
                out.pop();
            }
            (Component::ParentDir, Some(Component::RootDir)) => {} // "/.." is "/"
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
    if drive(path) != drive(base)
        || path.is_absolute() != base.is_absolute()
        || (!path.has_root() && base.has_root())
    {
        return PathBuf::new();
    }
    let ours: Vec<Component> = path.components().collect();
    let theirs: Vec<Component> = base.components().collect();
    let same = ours
        .iter()
        .zip(&theirs)
        .take_while(|(our, their)| our == their)
        .count();
    if same == ours.len() && same == theirs.len() {
        return PathBuf::from(".");
    }
    // How many folders the rest of the base goes down, which is how many ".." it
    // takes to come back.
    let depth = theirs[same..].iter().fold(0i64, |depth, part| match part {
        Component::ParentDir => depth - 1,
        Component::CurDir => depth,
        _ => depth + 1,
    });
    let Ok(up) = usize::try_from(depth) else {
        return PathBuf::new();
    };
    if up == 0 && same == ours.len() {
        return PathBuf::from(".");
    }
    let mut out: PathBuf = std::iter::repeat_n(Component::ParentDir, up).collect();
    out.extend(&ours[same..]);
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
    // Where the pattern and the text are, and the last '*' with where it began
    // to match: on a mismatch the '*' takes one more character.
    let (mut p, mut t) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while let Some(&character) = text.get(t) {
        match pattern.get(p) {
            Some(&wanted) if wanted == '?' || wanted == character => {
                p += 1;
                t += 1;
            }
            Some('*') => {
                star = Some((p, t));
                p += 1;
            }
            _ => {
                let Some((star_at, matched_from)) = star else {
                    return false;
                };
                star = Some((star_at, matched_from + 1));
                p = star_at + 1;
                t = matched_from + 1;
            }
        }
    }
    pattern[p..].iter().all(|&wanted| wanted == '*')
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
