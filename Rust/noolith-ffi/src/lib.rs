//! The game core's C interface (`include/noolith.h`), which Unreal links as a
//! static library. See docs/RUST_REWRITE.md, "Stage 7: the C interface".
//!
//! Every part keeps these conventions:
//! - Plain C functions named `noolith_<part>_<what>` work over opaque handles.
//!   A handle is given back with its `_free`, and a handle handed out by
//!   another keeps what it needs alive.
//! - Text is bytes ([`NoolithStr`]), as the games have it. Text coming out
//!   lives in the handle it came from until that handle's next call that gives
//!   text. Text handed to a callback lives for that call.
//! - A function that can fail returns `false` or a null handle, and
//!   [`noolith_last_error`] says why. No panic crosses into C.

// One of the two crates (with noolith-script) where unsafe code is allowed, as
// this is where Rust meets C. Every unsafe block says why it is sound, and
// every unsafe function what its callers have to keep to.
#![deny(clippy::undocumented_unsafe_blocks, clippy::missing_safety_doc)]

pub mod combat;
pub mod convert;
pub mod details;
#[cfg(has_luajit)]
pub mod game;
pub mod game_graph;
pub mod hud;
pub mod ini;
pub mod level_spawn;
pub mod light_animations;
pub mod particles;
pub mod particles_gpu;
pub mod saved_game;
#[cfg(has_luajit)]
pub mod script;
pub mod sound;
pub mod texture;
pub mod video;
pub mod weather;
pub mod zone;

use std::cell::RefCell;
use std::ffi::{c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Bytes: text as the games have it, or a file's contents. `data` may be null
/// when `size` is 0.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NoolithStr {
    pub data: *const c_char,
    pub size: usize,
}

impl NoolithStr {
    pub const EMPTY: NoolithStr = NoolithStr {
        data: std::ptr::null(),
        size: 0,
    };

    pub fn of(bytes: &[u8]) -> NoolithStr {
        NoolithStr {
            data: bytes.as_ptr().cast(),
            size: bytes.len(),
        }
    }

    /// Returns the bytes (none for a null pointer).
    ///
    /// # Safety
    /// `data` must point at `size` readable bytes that outlive the slice.
    pub unsafe fn bytes<'a>(self) -> &'a [u8] {
        // SAFETY: the callers keep to the `# Safety` section above.
        unsafe {
            if self.data.is_null() || self.size == 0 {
                &[]
            } else {
                std::slice::from_raw_parts(self.data.cast(), self.size)
            }
        }
    }

    /// Returns the bytes as a game string, each byte one char.
    ///
    /// # Safety
    /// As [`NoolithStr::bytes`].
    pub unsafe fn game(self) -> String {
        // SAFETY: the callers keep to the `# Safety` section above.
        unsafe { noolith_data::text::from_game_bytes(self.bytes()) }
    }

    /// Returns the bytes as a path on disk: UTF-8 (Unreal's paths), or else a game
    /// string.
    ///
    /// # Safety
    /// As [`NoolithStr::bytes`].
    pub unsafe fn path(self) -> String {
        // SAFETY: the callers keep to the `# Safety` section above.
        unsafe {
            let bytes = self.bytes();
            match std::str::from_utf8(bytes) {
                Ok(text) => text.to_string(),
                Err(_) => noolith_data::text::from_game_bytes(bytes),
            }
        }
    }
}

/// A place the core gives the host for bytes, such as a file's contents the
/// host reads for it.
pub struct NoolithBuffer {
    pub(crate) bytes: Vec<u8>,
    pub(crate) set: bool,
}

/// Lets the host put bytes into a buffer the core gave it. The bytes are
/// copied.
///
/// # Safety
/// `buffer` must be the buffer the core passed; `bytes` as
/// [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_buffer_set(buffer: *mut NoolithBuffer, bytes: NoolithStr) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if let Some(buffer) = buffer.as_mut() {
            buffer.bytes.clear();
            buffer.bytes.extend_from_slice(bytes.bytes());
            buffer.set = true;
        }
    }
}

/// A list handed out one item at a time. The text lives for the call.
pub type NoolithEachStr = Option<unsafe extern "C" fn(user: *mut c_void, text: NoolithStr)>;

thread_local! {
    static LAST_ERROR: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn set_error(text: &str) {
    LAST_ERROR.with(|e| *e.borrow_mut() = noolith_data::text::to_game_bytes(text));
}

/// Returns why the last call on this thread that failed did so (empty if none
/// has). The text lives until the next failure on this thread.
#[unsafe(no_mangle)]
pub extern "C" fn noolith_last_error() -> NoolithStr {
    LAST_ERROR.with(|e| NoolithStr::of(&e.borrow()))
}

/// Returns the interface's version, which changes when a function or struct of
/// the header changes.
#[unsafe(no_mangle)]
pub extern "C" fn noolith_version() -> u32 {
    VERSION
}

pub const VERSION: u32 = 2;

/// Runs a call of the interface, turning its error or any panic into the call's
/// failure.
pub(crate) fn guard<T>(failed: T, call: impl FnOnce() -> Result<T, String>) -> T {
    match catch_unwind(AssertUnwindSafe(call)) {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => {
            set_error(&error);
            failed
        }
        Err(panic) => {
            let text = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "a panic".to_string());
            set_error(&format!("internal error: {text}"));
            failed
        }
    }
}

/// Text a handle gives out, kept until the handle's next call that gives text.
#[derive(Default)]
pub(crate) struct Kept(RefCell<Vec<Vec<u8>>>);

impl Kept {
    /// Keeps these game strings, replacing what was kept, and gives them as bytes.
    pub(crate) fn keep<const N: usize>(&self, texts: [&str; N]) -> [NoolithStr; N] {
        let mut kept = self.0.borrow_mut();
        kept.clear();
        kept.extend(texts.iter().map(|t| noolith_data::text::to_game_bytes(t)));
        std::array::from_fn(|i| NoolithStr::of(&kept[i]))
    }

    /// Keeps these byte strings as they are, replacing what was kept, and gives
    /// them.
    pub(crate) fn keep_all<const N: usize>(&self, all: [Vec<u8>; N]) -> [NoolithStr; N] {
        let mut kept = self.0.borrow_mut();
        kept.clear();
        kept.extend(all);
        std::array::from_fn(|i| NoolithStr::of(&kept[i]))
    }

    /// Keeps these bytes as they are, replacing what was kept, and gives them.
    pub(crate) fn keep_bytes(&self, bytes: Vec<u8>) -> NoolithStr {
        let mut kept = self.0.borrow_mut();
        kept.clear();
        kept.push(bytes);
        NoolithStr::of(&kept[0])
    }
}

/// Hands a game string to a callback.
pub(crate) unsafe fn each_text(each: NoolithEachStr, user: *mut c_void, text: &str) {
    // SAFETY: the callers pass the host's own function and its `user`.
    unsafe {
        if let Some(each) = each {
            let bytes = noolith_data::text::to_game_bytes(text);
            each(user, NoolithStr::of(&bytes));
        }
    }
}
