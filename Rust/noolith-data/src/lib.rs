//! X-Ray's behaviour (formats, configs, game rules) in plain Rust: the port of the C++
//! `Converter/NoolithData`. Nothing here knows a renderer or an engine; a front end (Unreal
//! through the C interface, the harness, a test) feeds it and draws what it says.
//!
//! Each module names the C++ file it is a port of, and through it the OpenXRay class or
//! function. `docs/RUST_REWRITE.md` has the order of the port and how each piece is checked
//! against the C++ on the games' own data.

pub mod archive;
pub mod compression;
pub mod ini;
pub mod paths;
pub mod text;

pub use ini::{get_item, item_count, Ini, IniFiles, Item, Section};
