//! `Ini` (X-Ray's `CInifile`, `noolith_data::ini`) through the C interface:
//! `NoolithIni`.

use crate::{Kept, NoolithBuffer, NoolithEachStr, NoolithStr, each_text, guard};
use noolith_data::ini::{DiskFiles, Ini, IniFiles};
use noolith_data::text::from_game_bytes;
use std::ffi::c_void;

/// A config, with the text it last gave out.
pub struct NoolithIni {
    pub(crate) ini: Ini,
    kept: Kept,
}

impl NoolithIni {
    pub(crate) fn new(ini: Ini) -> *mut NoolithIni {
        Box::into_raw(Box::new(NoolithIni {
            ini,
            kept: Kept::default(),
        }))
    }
}

/// Where a config's `#include`s are read from: the host's files.
#[repr(C)]
pub struct NoolithFiles {
    pub user: *mut c_void,
    /// Puts a file's bytes into `out` with `noolith_buffer_set`. Returns false if
    /// there is no such file. Paths use '/'.
    pub read: Option<
        unsafe extern "C" fn(user: *mut c_void, path: NoolithStr, out: *mut NoolithBuffer) -> bool,
    >,
    /// Gives each name of the files in a folder that match a wildcard (`*.ltx`) to
    /// `each`.
    pub list: Option<
        unsafe extern "C" fn(
            user: *mut c_void,
            folder: NoolithStr,
            mask: NoolithStr,
            each: NoolithEachStr,
            each_user: *mut c_void,
        ),
    >,
}

pub(crate) struct HostFiles<'a>(pub(crate) &'a NoolithFiles);

unsafe extern "C" fn push_name(user: *mut c_void, text: NoolithStr) {
    // SAFETY: the callers pass the host's own function and its `user`.
    unsafe {
        let names = &mut *(user as *mut Vec<String>);
        names.push(text.game());
    }
}

impl IniFiles for HostFiles<'_> {
    fn read(&self, path: &str) -> Option<String> {
        let read = self.0.read?;
        let mut buffer = NoolithBuffer {
            bytes: Vec::new(),
            set: false,
        };
        let path = noolith_data::text::to_game_bytes(path);
        // SAFETY: one of the host's functions, given its own `user` and arguments that
        // outlive the call.
        let found = unsafe { read(self.0.user, NoolithStr::of(&path), &mut buffer) };
        (found).then(|| from_game_bytes(&buffer.bytes))
    }
    fn list(&self, folder: &str, mask: &str) -> Vec<String> {
        let Some(list) = self.0.list else {
            return Vec::new();
        };
        let mut names: Vec<String> = Vec::new();
        let (folder, mask) = (
            noolith_data::text::to_game_bytes(folder),
            noolith_data::text::to_game_bytes(mask),
        );
        // SAFETY: one of the host's functions, given its own `user` and arguments that
        // outlive the call.
        unsafe {
            list(
                self.0.user,
                NoolithStr::of(&folder),
                NoolithStr::of(&mask),
                Some(push_name),
                (&mut names as *mut Vec<String>).cast(),
            )
        };
        names
    }
}

unsafe fn ini<'a>(ini: *const NoolithIni) -> Result<&'a NoolithIni, String> {
    // SAFETY: the callers pass null or a live handle, as noolith.h asks.
    unsafe { ini.as_ref().ok_or_else(|| "no ini".to_string()) }
}

unsafe fn ini_mut<'a>(ini: *mut NoolithIni) -> Result<&'a mut NoolithIni, String> {
    // SAFETY: the callers pass null or a live handle, as noolith.h asks.
    unsafe { ini.as_mut().ok_or_else(|| "no ini".to_string()) }
}

/// Opens a config file on disk. As in X-Ray, a missing file gives an empty
/// config. `path` is UTF-8.
///
/// # Safety
/// Every pointer of the interface is either null or valid, as the header says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_open_disk(path: NoolithStr) -> *mut NoolithIni {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            Ok(NoolithIni::new(Ini::load(&path.path(), &DiskFiles)))
        })
    }
}

/// Opens a config file through the host's files. With a null `files` there are
/// none, so includes find nothing.
///
/// # Safety
/// As [`noolith_ini_open_disk`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_open(
    path: NoolithStr,
    files: *const NoolithFiles,
) -> *mut NoolithIni {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let ini = match files.as_ref() {
                Some(files) => Ini::load(&path.game(), &HostFiles(files)),
                None => Ini::load(&path.game(), &noolith_data::ini::NoFiles),
            };
            Ok(NoolithIni::new(ini))
        })
    }
}

/// Parses a config from text, with its `#include`s relative to `folder`, read
/// from disk (`files` null) or through the host's files.
///
/// # Safety
/// As [`noolith_ini_open_disk`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_parse(
    text: NoolithStr,
    folder: NoolithStr,
    files: *const NoolithFiles,
) -> *mut NoolithIni {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let ini = match files.as_ref() {
                Some(files) => Ini::parse(&text.game(), &folder.game(), &HostFiles(files)),
                None => Ini::parse(&text.game(), &folder.path(), &DiskFiles),
            };
            Ok(NoolithIni::new(ini))
        })
    }
}

/// Makes an empty config.
#[unsafe(no_mangle)]
pub extern "C" fn noolith_ini_new() -> *mut NoolithIni {
    guard(std::ptr::null_mut(), || Ok(NoolithIni::new(Ini::new())))
}

/// Copies a config into its own handle.
///
/// # Safety
/// As [`noolith_ini_open_disk`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_copy(source: *const NoolithIni) -> *mut NoolithIni {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            Ok(NoolithIni::new(ini(source)?.ini.clone()))
        })
    }
}

/// # Safety
/// `ini` is null or a handle not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_free(ini: *mut NoolithIni) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !ini.is_null() {
            drop(Box::from_raw(ini));
        }
    }
}

/// # Safety
/// As [`noolith_ini_open_disk`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_file_name(handle: *const NoolithIni) -> NoolithStr {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(NoolithStr::EMPTY, || {
            let handle = ini(handle)?;
            Ok(handle.kept.keep([handle.ini.file_name()])[0])
        })
    }
}

/// # Safety
/// As [`noolith_ini_open_disk`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_section_exist(
    handle: *const NoolithIni,
    section: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            Ok(ini(handle)?.ini.section_exist(&section.game()))
        })
    }
}

/// # Safety
/// As [`noolith_ini_open_disk`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_line_exist(
    handle: *const NoolithIni,
    section: NoolithStr,
    line: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            Ok(ini(handle)?.ini.line_exist(&section.game(), &line.game()))
        })
    }
}

/// Returns how many lines a section has (0 if there is no such section).
///
/// # Safety
/// As [`noolith_ini_open_disk`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_line_count(
    handle: *const NoolithIni,
    section: NoolithStr,
) -> u32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { guard(0, || Ok(ini(handle)?.ini.line_count(&section.game()))) }
}

/// # Safety
/// As [`noolith_ini_open_disk`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_section_count(handle: *const NoolithIni) -> u32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { guard(0, || Ok(ini(handle)?.ini.sections().len() as u32)) }
}

/// Gives the sections' names to `each`, sorted and in lower case.
///
/// # Safety
/// As [`noolith_ini_open_disk`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_each_section(
    handle: *const NoolithIni,
    each: NoolithEachStr,
    user: *mut c_void,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            for section in ini(handle)?.ini.sections() {
                each_text(each, user, &section.name);
            }
            Ok(true)
        })
    }
}

/// A line handed out: its name and value. A line without one has an empty value
/// and `has_value` false, which the scripts see as nil.
pub type NoolithEachLine = Option<
    unsafe extern "C" fn(user: *mut c_void, name: NoolithStr, value: NoolithStr, has_value: bool),
>;

/// Gives a section's lines to `each` in order (sorted by name). Returns false
/// if there is no such section.
///
/// # Safety
/// As [`noolith_ini_open_disk`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_each_line(
    handle: *const NoolithIni,
    section: NoolithStr,
    each: NoolithEachLine,
    user: *mut c_void,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let Some(found) = ini(handle)?.ini.find_section(&section.game()) else {
                return Ok(false);
            };
            if let Some(each) = each {
                for item in &found.data {
                    let (name, value) = (
                        noolith_data::text::to_game_bytes(&item.name),
                        noolith_data::text::to_game_bytes(&item.value),
                    );
                    each(
                        user,
                        NoolithStr::of(&name),
                        NoolithStr::of(&value),
                        item.has_value,
                    );
                }
            }
            Ok(true)
        })
    }
}

/// Writes a line's value into `value`. Returns false if the section or line
/// isn't there or the line has no value.
///
/// # Safety
/// As [`noolith_ini_open_disk`]; `value` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_read_string(
    handle: *const NoolithIni,
    section: NoolithStr,
    line: NoolithStr,
    value: *mut NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let handle = ini(handle)?;
            let Some(text) = handle.ini.read_string(&section.game(), &line.game()) else {
                return Ok(false);
            };
            let [kept] = handle.kept.keep([text]);
            if let Some(value) = value.as_mut() {
                *value = kept;
            }
            Ok(true)
        })
    }
}

/// Gives the line at `index` of a section, in order: its name, its value and
/// whether it has one. Returns false if there is none.
///
/// # Safety
/// As [`noolith_ini_open_disk`]; the out pointers may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_read_line(
    handle: *const NoolithIni,
    section: NoolithStr,
    index: i32,
    name: *mut NoolithStr,
    value: *mut NoolithStr,
    has_value: *mut bool,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let handle = ini(handle)?;
            let Some(item) = handle.ini.read_line(&section.game(), index) else {
                return Ok(false);
            };
            let [n, v] = handle.kept.keep([&item.name, &item.value]);
            if let Some(name) = name.as_mut() {
                *name = n;
            }
            if let Some(value) = value.as_mut() {
                *value = v;
            }
            if let Some(has_value) = has_value.as_mut() {
                *has_value = item.has_value;
            }
            Ok(true)
        })
    }
}

/// Sets a line, making the section if need be.
///
/// # Safety
/// As [`noolith_ini_open_disk`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_write_string(
    handle: *mut NoolithIni,
    section: NoolithStr,
    line: NoolithStr,
    value: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            ini_mut(handle)?
                .ini
                .write_string(&section.game(), &line.game(), &value.game());
            Ok(true)
        })
    }
}

/// # Safety
/// As [`noolith_ini_open_disk`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_remove_line(
    handle: *mut NoolithIni,
    section: NoolithStr,
    line: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            ini_mut(handle)?
                .ini
                .remove_line(&section.game(), &line.game());
            Ok(true)
        })
    }
}

/// X-Ray's test for a true value: "on", "yes", "true" or "1", in any case.
///
/// # Safety
/// As [`noolith_ini_open_disk`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_ini_is_bool(value: NoolithStr) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { guard(false, || Ok(Ini::is_bool(&value.game()))) }
}
