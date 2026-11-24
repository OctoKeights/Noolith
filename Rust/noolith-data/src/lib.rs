//! X-Ray's behaviour (formats, configs, game rules) in plain Rust: the port of
//! the C++ `Converter/NoolithData`. Nothing here knows a renderer or an engine.
//! A front end (Unreal through the C interface, the harness, a test) feeds it
//! and draws what it says.
//!
//! Each module names the C++ file it is a port of, and through it the OpenXRay
//! class or function. `docs/RUST_REWRITE.md` has the order of the port, and how
//! each piece is checked against the C++ on the games' own data.

#![forbid(unsafe_code)]

pub mod action_planner;
pub mod ai_graph;
pub mod animation;
pub mod anm;
pub mod archive;
pub mod chunks;
pub mod compression;
pub mod console;
pub mod conversion;
pub mod cpp;
pub mod details;
pub mod file_io;
pub mod game;
pub mod game_install;
pub mod game_materials;
pub mod ini;
pub mod json;
pub mod level;
pub mod level_spawn;
pub mod light_animations;
pub mod ltx;
pub mod mesh;
pub mod occlusion;
pub mod ogf;
pub mod parallel;
pub mod particles;
pub mod particles_gpu;
pub mod paths;
pub mod saved_game;
pub mod scheduler;
pub mod sound;
pub mod sound_environment;
pub mod text;
pub mod texture;
pub mod texture_conversion;
pub mod texture_enhance;
pub mod ui;
pub mod vfs;
pub mod video;
pub mod weather;

pub use game_install::{Edition, Game, GameInstall, Store, find_installs, identify_install};
pub use ini::{Ini, IniFiles, Item, Section, get_item, item_count};
pub use vfs::{Vfs, VfsFile, VfsSource};
