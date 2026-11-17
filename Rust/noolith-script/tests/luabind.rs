//! The Rust engine against luabind itself. Each `tests/*.lua` report was run
//! through the C++ engine (real luabind) to make its `.expected` file
//! (`Rust/parity-lua.sh` does that and compares). Here the Rust engine has to
//! produce the same report.

#![cfg(has_luajit)]

use noolith_script::Value;

fn report(name: &str) -> (String, String) {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/");
    let code = std::fs::read(format!("{folder}{name}.lua")).expect("the report's Lua file");
    let expected = std::fs::read_to_string(format!("{folder}{name}.expected"))
        .expect("the report's expected file");
    // The engine with no game under it, as the reports use no game data.
    let mut engine = noolith_script::Engine::new(
        Box::new(noolith_script::engine::DiskHost::default()),
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/no game"),
    );
    let values = engine
        .lua()
        .run(&code, "=console")
        .expect("the report runs");
    let Some(Value::Str(text)) = values.into_iter().next() else {
        panic!("the report returns its text")
    };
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

#[test]
fn the_planners_classes_behave_as_the_cpp_engines() {
    same("exports_planner");
}

#[test]
fn the_sounds_and_particle_effects_behave_as_the_cpp_engines() {
    same("exports_effects");
}

#[test]
fn the_task_classes_behave_as_the_cpp_engines() {
    same("exports_tasks");
}
