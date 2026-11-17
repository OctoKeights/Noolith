//! X-Ray's `CObjectFactory` as far as the scripts see it, the port of
//! `Source/NoolithScript/Private/Core/ObjectFactory.cpp` (OpenXRay
//! xrServerEntities/object_factory*.cpp): the engine's classes, the script
//! classes the class registrators add, and the clsid table (each class's index
//! in clsid order).

use crate::clsid_table::ENGINE_CLASSES;
use crate::engine::{Core, LogLevel};
use crate::engine_class::ScriptClass;
use crate::ffi::*;
use crate::state::{Lua, LuaRef, Stack, Value};
use noolith_data::text::to_game_bytes;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// `TEXT2CLSID`: 8 characters, padded with spaces.
pub fn make_clsid(text: &str) -> u64 {
    let bytes = to_game_bytes(text);
    (0..8).fold(0u64, |id, i| {
        (id << 8) | u64::from(bytes.get(i).copied().unwrap_or(b' '))
    })
}

pub fn clsid_text(clsid: u64) -> String {
    let bytes: Vec<u8> = (0..8).map(|i| (clsid >> (8 * (7 - i))) as u8).collect();
    noolith_data::text::from_game_bytes(&bytes)
        .trim_end_matches(' ')
        .to_string()
}

#[derive(Clone, Default)]
pub struct FactoryItem {
    pub clsid: u64,
    /// Such as "stalker" or "script_stalker".
    pub script_clsid: String,
    /// Script classes only, such as "se_stalker.se_stalker".
    pub client_class: String,
    pub server_class: String,
    /// Script classes only: the classes themselves, kept in the state's registry.
    pub client: Option<Rc<LuaRef>>,
    pub server: Option<Rc<LuaRef>>,
    pub script: bool,
}

pub struct ObjectFactory {
    items: RefCell<Vec<FactoryItem>>,
    actual: Cell<bool>,
}

impl Default for ObjectFactory {
    fn default() -> ObjectFactory {
        // `CObjectFactory::register_classes`.
        let items = ENGINE_CLASSES
            .iter()
            .map(|(clsid, script)| FactoryItem {
                clsid: make_clsid(clsid),
                script_clsid: script.to_string(),
                ..FactoryItem::default()
            })
            .collect();
        ObjectFactory {
            items: RefCell::new(items),
            actual: Cell::new(false),
        }
    }
}

impl ObjectFactory {
    fn actualize(&self) {
        if !self.actual.replace(true) {
            self.items.borrow_mut().sort_by_key(|item| item.clsid);
        }
    }

    fn add(&self, item: FactoryItem) {
        self.items.borrow_mut().push(item);
        self.actual.set(false);
    }

    /// Returns the script clsid (index in clsid order) of a class id, or -1 if it
    /// is unknown.
    pub fn script_clsid(&self, clsid: u64) -> i32 {
        self.actualize();
        let items = self.items.borrow();
        let at = items.partition_point(|item| item.clsid < clsid);
        if at < items.len() && items[at].clsid == clsid {
            at as i32
        } else {
            -1
        }
    }

    pub fn find(&self, clsid: u64) -> Option<FactoryItem> {
        let index = self.script_clsid(clsid);
        (index >= 0).then(|| self.items.borrow()[index as usize].clone())
    }

    /// Returns the classes in clsid order.
    pub fn items(&self) -> Vec<FactoryItem> {
        self.actualize();
        self.items.borrow().clone()
    }
}

impl Core {
    /// Returns the class a registrator names, such as "se_stalker.se_stalker", and
    /// keeps it. Returns `None`, with an error in the log, if there is no such
    /// class.
    fn class_object(&self, name: &str) -> Option<Rc<LuaRef>> {
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let l = self.state();
            let top = lua_gettop(l);
            if !self.function_object(name, LUA_TUSERDATA) {
                self.log(
                    LogLevel::Error,
                    &format!(
                        "Cannot register class {}",
                        if name.is_empty() { "?" } else { name }
                    ),
                );
                lua_settop(l, top);
                return None;
            }
            let kept = LuaRef(luaL_ref(l, LUA_REGISTRYINDEX));
            lua_settop(l, top);
            Some(Rc::new(kept))
        }
    }

    /// `object_factory:register(client class, server class, clsid, script clsid)`.
    pub fn register_script_class(
        &self,
        client_class: &str,
        server_class: &str,
        clsid: &str,
        script_clsid: &str,
    ) {
        let Some(client) = self.class_object(client_class) else {
            return;
        };
        let Some(server) = self.class_object(server_class) else {
            return;
        };
        self.factory().add(FactoryItem {
            clsid: make_clsid(clsid),
            script_clsid: script_clsid.to_string(),
            client_class: client_class.to_string(),
            server_class: server_class.to_string(),
            client: Some(client),
            server: Some(server),
            script: true,
        });
    }

    /// `object_factory:register(class, clsid, script clsid)`: one class for both
    /// sides.
    pub fn register_unknown_class(&self, unknown_class: &str, clsid: &str, script_clsid: &str) {
        let Some(class) = self.class_object(unknown_class) else {
            return;
        };
        self.factory().add(FactoryItem {
            clsid: make_clsid(clsid),
            script_clsid: script_clsid.to_string(),
            client_class: unknown_class.to_string(),
            server_class: unknown_class.to_string(),
            client: Some(class.clone()),
            server: Some(class),
            script: true,
        });
    }
}

/// The scripts' `object_factory`: there is one, the engine's, handed to the
/// class registrators.
pub struct FactoryHandle;

impl ScriptClass for FactoryHandle {}

/// The scripts' `clsid` table's class.
pub struct ClsidTable;

impl ScriptClass for ClsidTable {}

fn text(stack: &Stack, index: i32) -> String {
    match stack.value(index) {
        Value::Str(s) => s,
        _ => String::new(),
    }
}

/// Registers `object_factory` (`ExportFactory`).
pub fn register_factory(lua: &mut Lua) -> Result<(), String> {
    lua.class::<FactoryHandle>("object_factory")
        .function("register", |s| {
            let Some(core) = s.core() else { return Ok(0) };
            if s.top() >= 5 {
                core.register_script_class(&text(s, 2), &text(s, 3), &text(s, 4), &text(s, 5));
            } else if s.top() == 4 {
                core.register_unknown_class(&text(s, 2), &text(s, 3), &text(s, 4));
            }
            Ok(0)
        })
        .register()
}

/// `CObjectFactory::register_script`: class "clsid", with each class's index in
/// clsid order.
pub fn export_clsid(lua: &mut Lua, factory: &ObjectFactory) -> Result<(), String> {
    let mut class = lua.class::<ClsidTable>("clsid");
    for (i, item) in factory.items().iter().enumerate() {
        class = class.constant(&item.script_clsid, i as f64);
    }
    class.register()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_ids_and_their_order() {
        assert_eq!(make_clsid("AI_STL_S"), 0x4149_5F53_544C_5F53);
        assert_eq!(make_clsid("O_ACTOR"), 0x4F5F_4143_544F_5220);
        assert!(
            clsid_text(make_clsid("O_ACTOR")) == "O_ACTOR"
                && clsid_text(make_clsid("SV_SINGL")) == "SV_SINGL"
                && make_clsid("LONGER_THAN_8") == make_clsid("LONGER_T")
        );
        let factory = ObjectFactory::default();
        let items = factory.items();
        assert!(
            items.len() == ENGINE_CLASSES.len()
                && items.windows(2).all(|pair| pair[0].clsid <= pair[1].clsid)
        );
        let actor = factory.script_clsid(make_clsid("O_ACTOR"));
        assert!(
            actor >= 0
                && items[actor as usize].script_clsid == "actor"
                && factory.find(make_clsid("O_ACTOR")).unwrap().script_clsid == "actor"
        );
        assert!(factory.script_clsid(make_clsid("NO_SUCH")) == -1 && factory.find(0).is_none());
    }
}
