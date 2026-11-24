//! The games' script engine in Rust: LuaJIT through its C interface, with
//! nothing between, the port of `Converter/ScriptCore`, begun. The
//! games' scripts are LuaJIT's Lua 5.1 and rely on luabind's class system,
//! which is written here rather than taken from a crate
//! (`docs/RUST_REWRITE.md`, stage 2).
//!
//! It is built only when LuaJIT is to hand (`NOOLITH_LUAJIT_LIB_DIR`, see
//! `build.rs`).

// The only crate in the workspace where unsafe code is allowed, as this is
// where Rust meets LuaJIT's C API. Every unsafe block says why it is sound, and
// every unsafe function what its callers have to keep to.
#![deny(clippy::undocumented_unsafe_blocks, clippy::missing_safety_doc)]

#[cfg(has_luajit)]
pub mod alife;
#[cfg(has_luajit)]
pub mod catalogue;
#[cfg(has_luajit)]
pub mod class;
pub mod clsid_table;
#[cfg(has_luajit)]
pub mod dialogs;
#[cfg(has_luajit)]
pub mod effects;
#[cfg(has_luajit)]
pub mod engine;
#[cfg(has_luajit)]
pub mod engine_class;
#[cfg(has_luajit)]
pub mod exports;
#[cfg(has_luajit)]
pub mod exports_ai;
#[cfg(has_luajit)]
pub mod exports_alife;
#[cfg(has_luajit)]
pub mod exports_anomaly;
#[cfg(has_luajit)]
pub mod exports_game;
#[cfg(has_luajit)]
pub mod exports_ini;
#[cfg(has_luajit)]
pub mod exports_level;
#[cfg(has_luajit)]
pub mod exports_math;
#[cfg(has_luajit)]
pub mod exports_objects;
#[cfg(has_luajit)]
pub mod exports_patrol;
#[cfg(has_luajit)]
pub mod exports_people;
#[cfg(has_luajit)]
pub mod exports_planner;
#[cfg(has_luajit)]
pub mod exports_server;
#[cfg(has_luajit)]
pub mod exports_ui;
#[cfg(has_luajit)]
pub mod exports_world;
#[cfg(has_luajit)]
pub mod factory;
#[cfg(has_luajit)]
pub mod ffi;
#[cfg(has_luajit)]
pub mod game_host;
#[cfg(has_luajit)]
pub mod game_object;
pub mod game_time;
#[cfg(has_luajit)]
pub mod inventory;
#[cfg(has_luajit)]
pub mod lfs;
#[cfg(has_luajit)]
pub mod lua_extensions;
#[cfg(has_luajit)]
pub mod marshal;
pub mod math;
#[cfg(has_luajit)]
pub mod net_packet;
#[cfg(has_luajit)]
pub mod planner;
#[cfg(has_luajit)]
pub mod player;
#[cfg(has_luajit)]
pub mod profile;
#[cfg(has_luajit)]
pub mod server_objects;
#[cfg(has_luajit)]
pub mod state;
#[cfg(has_luajit)]
pub mod tasks;
#[cfg(has_luajit)]
pub mod trade;
#[cfg(has_luajit)]
pub mod ui;

#[cfg(has_luajit)]
pub use engine::{Core, Engine, Host, LogLevel};
#[cfg(has_luajit)]
pub use engine_class::{ClassBuilder, ScriptClass};
#[cfg(has_luajit)]
pub use state::{Lua, LuaRef, Stack, Value};
