//! The Rust engine against luabind itself: each `tests/*.lua` report was run through the C++
//! engine (real luabind) to make its `.expected` file (`Rust/parity-lua.sh` does that and
//! compares); here the Rust engine has to produce the same report.

#![cfg(has_luajit)]

use noolith_script::{Lua, Value};

fn report(name: &str) -> (String, String) {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/");
    let code = std::fs::read(format!("{folder}{name}.lua")).expect("the report's Lua file");
    let expected = std::fs::read_to_string(format!("{folder}{name}.expected")).expect("the report's expected file");
    let mut lua = Lua::new();
    noolith_script::exports::register_all(&mut lua).expect("the exports register");
    let values = lua.run(&code, "=console").expect("the report runs");
    let Some(Value::Str(text)) = values.into_iter().next() else { panic!("the report returns its text") };
    (text, expected)
}

fn same(name: &str) {
    let (text, expected) = report(name);
    for (line, (got, want)) in text.lines().zip(expected.lines()).enumerate() {
        assert_eq!(got, want, "line {} of the report", line + 1);
    }
    assert_eq!(text.lines().count(), expected.lines().count());
}

#[test]
fn script_classes_behave_as_luabinds() {
    same("luabind_classes");
}

#[test]
fn the_vector_class_behaves_as_the_cpp_engines() {
    same("luabind_vector");
}

#[test]
fn the_engines_functions_and_maths_classes_behave_as_the_cpp_engines() {
    same("exports_math");
}

#[test]
fn ini_file_behaves_as_the_cpp_engines() {
    same("exports_ini");
}

#[test]
fn the_game_time_class_behaves_as_the_cpp_engines() {
    same("exports_ctime");
}

#[test]
fn net_packet_behaves_as_the_cpp_engines() {
    same("exports_net_packet");
}

#[test]
fn the_server_classes_behave_as_the_cpp_engines() {
    same("exports_server");
}
