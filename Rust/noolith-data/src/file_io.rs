//! File system helpers shared by the converter steps. The port of
//! `Converter/NoolithData/include/NoolithData/FileIo.h`.

use crate::paths::path_to_utf8;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Writes a file through a temporary file next to it and a rename, so that
/// neither a reader nor an interrupted run is left with a half-written file.
pub fn write_file_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| {
                format!("cannot write {}: {}", path_to_utf8(path), message(&error))
            })?;
        }
    }
    let mut temp = path.as_os_str().to_os_string();
    temp.push(format!(".tmp{}", COUNTER.fetch_add(1, Ordering::Relaxed)));
    let temp = PathBuf::from(temp);
    if fs::write(&temp, data).is_err() {
        let _ = fs::remove_file(&temp);
        return Err(format!("cannot write {}", path_to_utf8(path)));
    }
    // This replaces an existing file.
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!(
            "cannot write {}: {}",
            path_to_utf8(path),
            message(&error)
        ));
    }
    Ok(())
}

/// Returns the system's text for an error, as C++'s `error_code::message` gives
/// it (Rust adds " (os error N)").
pub fn message(error: &io::Error) -> String {
    let text = error.to_string();
    match text.rfind(" (os error ") {
        Some(at) if text.ends_with(')') => text[..at].to_string(),
        _ => text,
    }
}

/// Calls `f` with the path of every entry of `dir`, going into subfolders if
/// asked, and skipping folders that may not be read. A folder is given before
/// what is in it, and a link to a folder is given but not followed. Returns
/// `Err` if the listing stopped early. A missing `dir` lists nothing and is an
/// error.
pub fn for_each_directory_entry(
    dir: &Path,
    recursive: bool,
    f: &mut dyn FnMut(&Path),
) -> Result<(), io::Error> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        f(&path);
        if recursive && entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            for_each_directory_entry(&path, true, f)?;
        }
    }
    Ok(())
}

/// Returns true if the path is a file (through a link too).
pub fn is_regular_file(path: &Path) -> bool {
    fs::metadata(path)
        .map(|data| data.is_file())
        .unwrap_or(false)
}

/// Returns true if the path is a folder (through a link too).
pub fn is_directory(path: &Path) -> bool {
    fs::metadata(path)
        .map(|data| data.is_dir())
        .unwrap_or(false)
}

/// Makes a new, empty folder for a test, under the system's temporary folder.
#[cfg(test)]
pub(crate) fn test_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("noolith_rust_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_and_listing() {
        let root = test_folder("file_io");
        write_file_atomic(&root.join("a").join("b.txt"), b"one").unwrap();
        write_file_atomic(&root.join("a").join("b.txt"), b"two").unwrap();
        write_file_atomic(&root.join("c.txt"), b"").unwrap();
        assert_eq!(fs::read(root.join("a").join("b.txt")).unwrap(), b"two");

        let mut flat = Vec::new();
        for_each_directory_entry(&root, false, &mut |path| {
            flat.push(path.file_name().unwrap().to_string_lossy().into_owned())
        })
        .unwrap();
        flat.sort();
        assert_eq!(flat, ["a", "c.txt"]); // no temporary files left behind

        let mut deep = Vec::new();
        for_each_directory_entry(&root, true, &mut |path| {
            deep.push(path.strip_prefix(&root).unwrap().to_path_buf())
        })
        .unwrap();
        // A folder comes before what's in it.
        let folder = deep.iter().position(|p| p == Path::new("a")).unwrap();
        let inside = deep
            .iter()
            .position(|p| p == &Path::new("a").join("b.txt"))
            .unwrap();
        assert!(deep.len() == 3 && folder < inside);

        assert!(for_each_directory_entry(&root.join("missing"), true, &mut |_| ()).is_err());
        assert!(
            is_regular_file(&root.join("c.txt"))
                && is_directory(&root.join("a"))
                && !is_regular_file(&root.join("a"))
        );
        let _ = fs::remove_dir_all(&root);
    }
}
