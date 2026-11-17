//! The engine's script API as the game itself lists it, the port of
//! `Source/NoolithScript/Private/Core/Catalogue.cpp`.
//! gamedata\scripts\lua_help.script, written by the original engine, names
//! every class, constant and function it exports to Lua.
//!
//! Whatever isn't ported yet becomes a placeholder: classes the scripts can
//! derive from and create, their constants with the game's values, and
//! functions that report themselves by name when called (`Core::missing_api`)
//! and return nil. As the port grows, real exports replace them.

use crate::engine::{Core, LogLevel};
use crate::state::{Lua, Stack};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CatalogueClass {
    pub name: String,
    pub bases: Vec<String>,
    pub constants: Vec<(String, String)>,
    pub methods: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalogue {
    pub classes: Vec<CatalogueClass>,
    /// "" for the global functions.
    pub namespaces: BTreeMap<String, Vec<String>>,
}

/// C's `isspace`.
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r')
}

fn trim(s: &str) -> &str {
    s.trim_matches(is_space)
}

fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Returns the name of a `function name(...)` line.
fn function_name(t: &str) -> &str {
    let rest = &t[9..];
    trim(rest.find('(').map_or(rest, |paren| &rest[..paren]))
}

pub fn parse(text: &str) -> Catalogue {
    let mut out = Catalogue::default();
    let mut current: Option<usize> = None;
    let mut ns_stack: Vec<String> = Vec::new();
    let mut in_namespaces = false;
    for line in text.split('\n') {
        let t = trim(line);
        // The original games write "C++ class x : y {" ... "};", and Anomaly's file
        // "class x : y {" ... "}".
        let cpp_class = t.starts_with("C++ class ");
        if cpp_class || (current.is_none() && t.starts_with("class ") && t.contains('{')) {
            let mut head = &t[if cpp_class { 10 } else { 6 }..];
            if let Some(brace) = head.find('{') {
                head = &head[..brace];
            }
            let mut c = CatalogueClass::default();
            let colon = head.find(':');
            c.name = trim(colon.map_or(head, |colon| &head[..colon])).to_string();
            if let Some(colon) = colon {
                for base in head[colon + 1..].split(',') {
                    if is_identifier(trim(base)) {
                        c.bases.push(trim(base).to_string());
                    }
                }
            }
            if is_identifier(&c.name) {
                out.classes.push(c);
                current = Some(out.classes.len() - 1);
            }
            continue;
        }
        // The original games have the global functions in "namespace {", with the
        // others nested in it. Anomaly's file has "global {", and each namespace on its
        // own.
        let global = t.starts_with("global");
        if t.starts_with("namespace") || (current.is_none() && global && trim(&t[6..]) == "{") {
            in_namespaces = true;
            let mut name = if global { "" } else { trim(&t[9..]) };
            if let Some(without) = name.strip_suffix('{') {
                name = without;
            }
            ns_stack.push(trim(name).to_string());
            continue;
        }
        if t == "};" || t == "}" {
            if current.is_some() {
                current = None;
            } else {
                ns_stack.pop();
            }
            continue;
        }
        if let Some(current) = current {
            let class = &mut out.classes[current];
            if t.starts_with("const ") {
                if let Some(eq) = t.find('=') {
                    let name = trim(&t[6.min(eq)..eq]);
                    let mut value = trim(&t[eq + 1..]);
                    if let Some(without) = value.strip_suffix(';') {
                        value = without;
                    }
                    if is_identifier(name) {
                        class
                            .constants
                            .push((name.to_string(), trim(value).to_string()));
                    }
                }
            } else if t.starts_with("function ") {
                let name = function_name(t);
                if is_identifier(name) {
                    class.methods.push(name.to_string());
                }
            }
            continue;
        }
        if in_namespaces && t.starts_with("function ") && !ns_stack.is_empty() {
            let name = function_name(t);
            let ns = ns_stack
                .iter()
                .filter(|part| !part.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join(".");
            if is_identifier(name) {
                out.namespaces.entry(ns).or_default().push(name.to_string());
            }
        }
    }
    out
}

fn quote(s: &str) -> String {
    format!("\"{s}\"")
}

/// Classes the engine exports that Call of Pripyat's lua_help.script (made
/// before them) leaves out, with their bases as OpenXRay exports them.
const SUPPLEMENT: [[&str; 2]; 13] = [
    ["CGameObject", ""],
    // Shadow of Chernobyl's lua_help.script leaves it out, and its class
    // registrator names it.
    ["CPhysicObject", "CGameObject"],
    ["CHelmet", "CGameObject"],
    ["CSimpleDetector", "CGameObject"],
    ["CAdvancedDetector", "CGameObject"],
    ["CEliteDetector", "CGameObject"],
    ["CScientificDetector", "CGameObject"],
    ["CWeaponMagazined", "CGameObject"],
    ["CWeaponStatMgun", "CGameObject"],
    ["attachable_item", "CGameObject"],
    ["cse_alife_item_helmet", "cse_alife_item"],
    ["CUIListItemEx", "CUIListBoxItem"],
    ["game_sv_Deathmatch", ""],
];

/// `__noolith_has_member(class, name)`: whether a class has the member (an
/// engine method or a script one).
fn has_member(stack: &mut Stack) -> Result<i32, String> {
    // SAFETY: the state that called this function, live while the function runs.
    let has = unsafe { crate::class::has_member(stack.l) };
    stack.push_bool(has);
    Ok(1)
}

/// `__noolith_add_constant(class, name, value)`: gives a ported class one of
/// the game's constants (`game_object.enemy`) it doesn't have yet.
fn add_constant(stack: &mut Stack) -> Result<i32, String> {
    // SAFETY: the state that called this function, live while the function runs.
    unsafe { crate::class::add_constant(stack.l) };
    Ok(0)
}

/// Registers the two functions the placeholders' Lua uses.
pub(crate) fn register_helpers(lua: &mut Lua) {
    lua.register("__noolith_has_member", has_member);
    lua.register("__noolith_add_constant", add_constant);
}

struct Writer<'a> {
    core: &'a Core,
    by_name: BTreeMap<&'a str, &'a CatalogueClass>,
    done: BTreeSet<String>,
    lua: String,
}

impl Writer<'_> {
    /// Defines a class, bases first. A script class derives from one base: the
    /// first that exists.
    fn define(&mut self, c: &CatalogueClass) {
        if !self.done.insert(c.name.clone()) {
            return;
        }
        if c.name == "clsid" || self.core.script_exists(&c.name) {
            return;
        }
        let methods: BTreeSet<&String> = c.methods.iter().collect();
        if self.core.global_defined(&c.name) {
            // A ported class: the methods it doesn't have yet become placeholders, and it
            // gets the game's constants it doesn't have.
            self.lua += &format!("do local c = {}\n", c.name);
            for (name, value) in &c.constants {
                self.lua += &format!("  __noolith_add_constant(c, {}, {})\n", quote(name), value);
            }
            for m in methods {
                self.lua += &format!(
                    "  if not __noolith_has_member(c, {}) then c[{}] = function(self, ...) missing({}) end end\n",
                    quote(m),
                    quote(m),
                    quote(&format!("{}:{}", c.name, m))
                );
            }
            self.lua += "end\n";
            return;
        }
        let mut base = String::new();
        for b in &c.bases {
            if let Some(known) = self.by_name.get(b.as_str()).copied() {
                self.define(known);
            }
            if base.is_empty() && (self.core.global_defined(b) || self.done.contains(b)) {
                base = b.clone();
            }
        }
        self.lua += &format!("class {}", quote(&c.name));
        if !base.is_empty() {
            self.lua += &format!(" ({base})");
        }
        self.lua += &format!("\ndo local c = {}\n", c.name);
        // The constructor isn't ported, so the base's runs, and an engine base (such as
        // the server objects' `cse_alife_dynamic_object`) is made with the arguments.
        self.lua += &format!(
            "  function c:__init(...) missing({})",
            quote(&format!("{}()", c.name))
        );
        if !base.is_empty() {
            self.lua += &format!(" {base}.__init(self, ...)");
        }
        self.lua += " end\n";
        for (name, value) in &c.constants {
            self.lua += &format!("  c[{}] = {}\n", quote(name), value);
        }
        for m in methods {
            // Members the base has already (copied into the class) stay.
            if m != "__init" {
                self.lua += &format!(
                    "  if not __noolith_has_member(c, {}) then c[{}] = function(self, ...) missing({}) end end\n",
                    quote(m),
                    quote(m),
                    quote(&format!("{}:{}", c.name, m))
                );
            }
        }
        self.lua += "end\n";
    }
}

impl Core {
    /// `Engine::RegisterCatalogue`: the placeholders for what the game's
    /// lua_help.script lists and the engine doesn't have yet.
    pub fn register_catalogue(&self) {
        let Some(text) = self
            .host()
            .read_file(&format!("{}/lua_help.script", self.scripts_dir()))
        else {
            self.log(LogLevel::Warning, "No lua_help.script in the game's scripts: the engine functions not ported yet are missing.");
            return;
        };
        let mut catalogue = parse(&noolith_data::text::from_game_bytes(&text));
        for extra in SUPPLEMENT {
            if !catalogue.classes.iter().any(|c| c.name == extra[0]) {
                catalogue.classes.push(CatalogueClass {
                    name: extra[0].to_string(),
                    bases: if extra[1].is_empty() {
                        Vec::new()
                    } else {
                        vec![extra[1].to_string()]
                    },
                    ..CatalogueClass::default()
                });
            }
        }
        let mut writer = Writer {
            core: self,
            by_name: catalogue
                .classes
                .iter()
                .map(|c| (c.name.as_str(), c))
                .collect(),
            done: BTreeSet::new(),
            lua: String::from("local missing = __noolith_missing\n"),
        };
        for c in &catalogue.classes {
            writer.define(c);
        }
        let mut lua = writer.lua;
        // Functions: global ones, and namespaces (level, game, relation_registry, ...).
        for (ns, functions) in &catalogue.namespaces {
            let mut table = "_G".to_string();
            if !ns.is_empty() {
                let root = ns.split('.').next().unwrap_or("");
                if self.script_exists(root) {
                    continue;
                }
                lua += &format!(
                    "rawset(_G, {}, rawget(_G, {}) or {{}})\n",
                    quote(ns),
                    quote(ns)
                );
                table = format!("rawget(_G, {})", quote(ns));
            }
            lua += &format!("do local t = {table}\n");
            for f in functions {
                let full = if ns.is_empty() {
                    f.clone()
                } else {
                    format!("{ns}.{f}")
                };
                if ns.is_empty() && (self.global_defined(f) || self.script_exists(f)) {
                    continue;
                }
                lua += &format!(
                    "  if rawget(t, {}) == nil then rawset(t, {}, function(...) missing({}) end) end\n",
                    quote(f),
                    quote(f),
                    quote(&full)
                );
            }
            lua += "end\n";
        }
        if let Err(error) = self.run_chunk(&noolith_data::text::to_game_bytes(&lua), "=lua_help") {
            self.log(
                LogLevel::Error,
                &format!("Engine function placeholders: {error}"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_list_of_the_engines_api_is_read() {
        let catalogue = parse(
            "List of the classes exported to LUA\r\n\r\nC++ class CSightParams {\r\n    const eSightTypeAnimationDirection = 11;\r\n    const eSightTypeCurrentDirection = 0;\r\n\r\n    property m_object;\r\n\r\n    CSightParams ();\r\n\r\n};\r\n\
             C++ class cse_alife_trader : cse_alife_dynamic_object_visual,cse_alife_trader_abstract {\r\n    property angle;\r\n    cse_alife_trader (string);\r\n    function clsid() const;\r\n    function can_switch_online(boolean);\r\n    function bad name(x);\r\n};\r\n\
             C++ class 9lives {\r\n    function meow();\r\n};\r\n\
             List of the namespaces exported to LUA\r\n\r\nnamespace  {\r\n    function log(string);\r\n    namespace level {\r\n        function name();\r\n        function iterate_sounds(string, number, function<void>);\r\n    };\r\n    namespace ActorMenu {\r\n        function get_pda_menu();\r\n    };\r\n    function time_global();\r\n};\r\n",
        );
        assert_eq!(catalogue.classes.len(), 2);
        assert_eq!(
            catalogue.classes[0],
            CatalogueClass {
                name: "CSightParams".to_string(),
                bases: Vec::new(),
                constants: vec![
                    ("eSightTypeAnimationDirection".to_string(), "11".to_string()),
                    ("eSightTypeCurrentDirection".to_string(), "0".to_string())
                ],
                methods: Vec::new()
            }
        );
        assert!(
            catalogue.classes[1].name == "cse_alife_trader"
                && catalogue.classes[1].bases
                    == [
                        "cse_alife_dynamic_object_visual",
                        "cse_alife_trader_abstract"
                    ]
                && catalogue.classes[1].methods == ["clsid", "can_switch_online"]
        );
        assert_eq!(
            catalogue.namespaces.keys().collect::<Vec<_>>(),
            ["", "ActorMenu", "level"]
        );
        assert!(
            catalogue.namespaces[""] == ["log", "time_global"]
                && catalogue.namespaces["level"] == ["name", "iterate_sounds"]
        );
        // Anomaly's form.
        let anomaly = parse(
            "class Fbox {\n    property max;\n    function __init();\n}\nglobal {\n    function bit_and(number, number);\n}\nnamespace game {\n    function time();\n}\n",
        );
        assert!(
            anomaly.classes.len() == 1
                && anomaly.classes[0].methods == ["__init"]
                && anomaly.namespaces[""] == ["bit_and"]
                && anomaly.namespaces["game"] == ["time"]
        );
    }
}
