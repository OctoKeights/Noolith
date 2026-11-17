//! The action planner's script classes, the exports of `ScriptPlanner.cpp`
//! (OpenXRay xrGame: action_planner_script.cpp, action_base_script.cpp,
//! property_evaluator_script.cpp, action_planner_action_script.cpp and
//! property_storage_script.cpp; xrAICore: script_world_property_script.cpp and
//! script_world_state_script.cpp).
//!
//! They are `world_property`, `world_state`, `property_storage`,
//! `property_evaluator`, `property_evaluator_const`, `action_base`,
//! `action_planner`, `planner_action` and `cast_planner`, so that the scripts'
//! classes override what X-Ray lets them. The planner itself is in `planner`.

use crate::engine::{Core, core_of};
use crate::engine_class::{ClassBuilder, ScriptClass};
use crate::exports::{QUIET, quiet};
use crate::exports_alife::script_error;
use crate::exports_objects::ObjectHandle;
use crate::ffi::*;
use crate::game_object::ObjectRef;
use crate::planner::{
    EvaluatorKind, Level, ScriptAction, ScriptEvaluator, ScriptPlanner, StorageRef,
};
use crate::state::{Lua, Stack, Value};
use noolith_data::action_planner::{PropertyStorage, WorldProperty, WorldState};
use noolith_data::cpp::f64_to_u32;
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::Rc;

impl ScriptClass for WorldProperty {}
impl ScriptClass for WorldState {}

/// `property_storage` (`CPropertyStorage`): a planner's, or one a script made.
pub struct StorageHandle(pub StorageRef);

impl ScriptClass for StorageHandle {}

/// `property_evaluator`.
pub struct EvaluatorHandle(pub Rc<ScriptEvaluator>);

impl ScriptClass for EvaluatorHandle {}

/// `property_evaluator_const`.
pub struct ConstEvaluatorHandle(EvaluatorHandle);

impl ScriptClass for ConstEvaluatorHandle {
    fn base_ref(&self, wanted: TypeId) -> Option<&dyn Any> {
        (wanted == TypeId::of::<EvaluatorHandle>()).then_some(&self.0 as &dyn Any)
    }
    fn base_mut(&mut self, wanted: TypeId) -> Option<&mut dyn Any> {
        (wanted == TypeId::of::<EvaluatorHandle>()).then_some(&mut self.0 as &mut dyn Any)
    }
}

/// `action_base`.
pub struct ActionHandle(pub Rc<ScriptAction>);

impl ScriptClass for ActionHandle {}

/// `action_planner`.
pub struct PlannerHandle(pub Rc<ScriptPlanner>);

impl ScriptClass for PlannerHandle {}

/// `planner_action`: an `action_planner` and an `action_base`.
pub struct PlannerActionHandle {
    action: ActionHandle,
    planner: PlannerHandle,
}

impl ScriptClass for PlannerActionHandle {
    fn base_ref(&self, wanted: TypeId) -> Option<&dyn Any> {
        if wanted == TypeId::of::<ActionHandle>() {
            Some(&self.action)
        } else if wanted == TypeId::of::<PlannerHandle>() {
            Some(&self.planner)
        } else {
            None
        }
    }
    fn base_mut(&mut self, wanted: TypeId) -> Option<&mut dyn Any> {
        if wanted == TypeId::of::<ActionHandle>() {
            Some(&mut self.action)
        } else if wanted == TypeId::of::<PlannerHandle>() {
            Some(&mut self.planner)
        } else {
            None
        }
    }
}

fn q<T>(_: T) -> String {
    QUIET.to_string()
}

/// Returns the engine a function was called from, not tied to the stack's
/// borrow, as the engine outlives the call.
pub(crate) fn core<'a>(stack: &Stack) -> Result<&'a Core, String> {
    // SAFETY: the state that called this function, live while the function runs.
    unsafe { core_of(stack.l) }.ok_or_else(|| QUIET.to_string())
}

fn uint(stack: &Stack, index: i32) -> u32 {
    f64_to_u32(stack.number_lenient(index))
}

fn boolean(stack: &mut Stack, value: bool) -> Result<i32, String> {
    stack.push_bool(value);
    Ok(1)
}

fn nil(stack: &mut Stack) -> Result<i32, String> {
    stack.push(&Value::Nil);
    Ok(1)
}

fn object_at(stack: &Stack, index: i32) -> Option<ObjectRef> {
    stack.with(index, |h: &ObjectHandle| h.0.clone()).ok()
}

fn push_object_or_nil(stack: &mut Stack, object: Option<ObjectRef>) -> Result<i32, String> {
    match object {
        Some(object) => stack.push_object(ObjectHandle(object))?,
        None => stack.push(&Value::Nil),
    }
    Ok(1)
}

fn push_storage_or_nil(stack: &mut Stack, storage: Option<StorageRef>) -> Result<i32, String> {
    match storage {
        Some(storage) => stack.push_object(StorageHandle(storage))?,
        None => stack.push(&Value::Nil),
    }
    Ok(1)
}

fn evaluator_of(stack: &Stack) -> Result<Rc<ScriptEvaluator>, String> {
    stack.with(1, |h: &EvaluatorHandle| h.0.clone()).map_err(q)
}

fn action_of(stack: &Stack) -> Result<Rc<ScriptAction>, String> {
    stack.with(1, |h: &ActionHandle| h.0.clone()).map_err(q)
}

fn planner_of(stack: &Stack) -> Result<Rc<ScriptPlanner>, String> {
    stack.with(1, |h: &PlannerHandle| h.0.clone()).map_err(q)
}

/// Pushes an action for the scripts: a script's own object if a script made it,
/// or else the engine's as the class luabind finds for it (a `planner_action`
/// or an `action_base`; with `as_planner`, the `action_planner` a death or
/// ALife planner is).
fn push_action(
    stack: &mut Stack,
    action: Option<Rc<ScriptAction>>,
    as_planner: bool,
) -> Result<i32, String> {
    let Some(action) = action else {
        return nil(stack);
    };
    if as_planner && action.planner.is_none() {
        return nil(stack);
    }
    if let Some(script) = action.script() {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { lua_rawgeti(stack.l, LUA_REGISTRYINDEX, script) };
        return Ok(1);
    }
    match action.planner.clone() {
        Some(planner) if action.plain() => stack.push_object(PlannerActionHandle {
            action: ActionHandle(action),
            planner: PlannerHandle(planner),
        })?,
        Some(planner) if as_planner => stack.push_object(PlannerHandle(planner))?,
        _ => stack.push_object(ActionHandle(action))?,
    }
    Ok(1)
}

fn push_evaluator(
    stack: &mut Stack,
    evaluator: Option<Rc<ScriptEvaluator>>,
) -> Result<i32, String> {
    let Some(evaluator) = evaluator else {
        return nil(stack);
    };
    if let Some(script) = evaluator.script() {
        // SAFETY: the state that called this function, live while the function runs.
        unsafe { lua_rawgeti(stack.l, LUA_REGISTRYINDEX, script) };
        return Ok(1);
    }
    if evaluator.constant() {
        stack.push_object(ConstEvaluatorHandle(EvaluatorHandle(evaluator)))?;
    } else {
        stack.push_object(EvaluatorHandle(evaluator))?;
    }
    Ok(1)
}

/// Holds the value at `index` in the state's registry (what luabind's `adopt`
/// keeps).
fn keep(stack: &Stack, index: i32) -> i32 {
    // SAFETY: the state that called this function, live while the function runs.
    unsafe {
        lua_pushvalue(stack.l, index);
        luaL_ref(stack.l, LUA_REGISTRYINDEX)
    }
}

macro_rules! f {
    ($body:expr_2021) => {
        |s: &mut Stack| -> Result<i32, String> {
            let body: fn(&mut Stack) -> Result<i32, String> = $body;
            quiet(body(s))
        }
    };
}

fn action_setup(stack: &mut Stack, level: Level) -> Result<i32, String> {
    let action = action_of(stack)?;
    let core = core(stack)?;
    let storage = stack.with(3, |h: &StorageHandle| h.0.clone()).ok();
    action
        .setup_at(core, action.asked(level), object_at(stack, 2), storage)
        .map_err(script_error)?;
    Ok(0)
}

fn action_initialize(stack: &mut Stack, level: Level) -> Result<i32, String> {
    let action = action_of(stack)?;
    action.initialize_at(action.asked(level));
    Ok(0)
}

fn action_execute(stack: &mut Stack, level: Level) -> Result<i32, String> {
    let action = action_of(stack)?;
    action
        .execute_at(core(stack)?, action.asked(level))
        .map_err(script_error)?;
    Ok(0)
}

fn action_finalize(stack: &mut Stack, level: Level) -> Result<i32, String> {
    let action = action_of(stack)?;
    action
        .finalize_at(core(stack)?, action.asked(level))
        .map_err(script_error)?;
    Ok(0)
}

fn action_weight(stack: &mut Stack) -> Result<i32, String> {
    let weight = action_of(stack)?.weight_own();
    stack.push_number(f64::from(weight));
    Ok(1)
}

/// `action_base`'s members but the functions the scripts override.
/// `planner_action` has them too: the classes here have one base, and its other
/// one is `action_planner`.
fn action_members<T: ScriptClass>(class: ClassBuilder<'_, T>) -> ClassBuilder<'_, T> {
    class
        .function(
            "add_precondition",
            f!(|s| {
                let (action, property) = (action_of(s)?, s.get::<WorldProperty>(2).map_err(q)?);
                action.conditions.borrow_mut().add(property);
                Ok(0)
            }),
        )
        .function(
            "add_effect",
            f!(|s| {
                let (action, property) = (action_of(s)?, s.get::<WorldProperty>(2).map_err(q)?);
                action.effects.borrow_mut().add(property);
                Ok(0)
            }),
        )
        .function(
            "remove_precondition",
            f!(|s| {
                action_of(s)?.conditions.borrow_mut().remove(uint(s, 2));
                Ok(0)
            }),
        )
        .function(
            "remove_effect",
            f!(|s| {
                action_of(s)?.effects.borrow_mut().remove(uint(s, 2));
                Ok(0)
            }),
        )
        .function(
            "set_weight",
            f!(|s| {
                action_of(s)?.set_weight(uint(s, 2) as u16);
                Ok(0)
            }),
        )
        .virtual_function("weight", f!(action_weight))
}

fn planner_setup(stack: &mut Stack) -> Result<i32, String> {
    planner_of(stack)?.setup(object_at(stack, 2));
    Ok(0)
}

fn planner_update(stack: &mut Stack) -> Result<i32, String> {
    planner_of(stack)?
        .update(core(stack)?)
        .map_err(script_error)?;
    Ok(0)
}

/// Registers the planner's classes (`ExportPlanner`).
pub fn register_planner(lua: &mut Lua) -> Result<(), String> {
    lua.class::<WorldProperty>("world_property")
        .constructor(|s| Ok(WorldProperty::new(uint(s, 2), s.boolean(3))))
        .function(
            "condition",
            f!(|s| {
                let p = s.get::<WorldProperty>(1).map_err(q)?;
                s.push_number(f64::from(p.condition));
                Ok(1)
            }),
        )
        .function(
            "value",
            f!(|s| {
                let p = s.get::<WorldProperty>(1).map_err(q)?;
                boolean(s, p.value)
            }),
        )
        .function(
            "__lt",
            f!(|s| {
                let (a, b) = (
                    s.get::<WorldProperty>(1).map_err(q)?,
                    s.get::<WorldProperty>(2).map_err(q)?,
                );
                boolean(s, a < b)
            }),
        )
        .function(
            "__eq",
            f!(|s| {
                let (a, b) = (
                    s.get::<WorldProperty>(1).map_err(q)?,
                    s.get::<WorldProperty>(2).map_err(q)?,
                );
                boolean(s, a == b)
            }),
        )
        .register()?;

    lua.class::<WorldState>("world_state")
        .constructor(|s| Ok(s.get::<WorldState>(2).unwrap_or_default()))
        .function(
            "add_property",
            f!(|s| {
                let p = s.get::<WorldProperty>(2).map_err(q)?;
                s.with_mut(1, |w: &mut WorldState| w.add(p)).map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "remove_property",
            f!(|s| {
                let c = uint(s, 2);
                s.with_mut(1, |w: &mut WorldState| w.remove(c)).map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "clear",
            f!(|s| {
                s.with_mut(1, WorldState::clear).map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "includes",
            f!(|s| {
                let (a, b) = (
                    s.get::<WorldState>(1).map_err(q)?,
                    s.get::<WorldState>(2).map_err(q)?,
                );
                boolean(s, a.includes(&b))
            }),
        )
        .function(
            "property",
            f!(|s| {
                let c = uint(s, 2);
                match s
                    .with(1, |w: &WorldState| w.property(c).copied())
                    .map_err(q)?
                {
                    Some(property) => s.push_object(property)?,
                    None => s.push(&Value::Nil),
                }
                Ok(1)
            }),
        )
        .function(
            "__lt",
            f!(|s| {
                let (a, b) = (
                    s.get::<WorldState>(1).map_err(q)?,
                    s.get::<WorldState>(2).map_err(q)?,
                );
                boolean(s, a < b)
            }),
        )
        .function(
            "__eq",
            f!(|s| {
                let (a, b) = (
                    s.get::<WorldState>(1).map_err(q)?,
                    s.get::<WorldState>(2).map_err(q)?,
                );
                boolean(s, a == b)
            }),
        )
        .register()?;

    lua.class::<StorageHandle>("property_storage")
        .constructor(|_| {
            Ok(StorageHandle(Rc::new(RefCell::new(
                PropertyStorage::default(),
            ))))
        })
        .function(
            "set_property",
            f!(|s| {
                let storage = s.with(1, |h: &StorageHandle| h.0.clone()).map_err(q)?;
                storage.borrow_mut().set(uint(s, 2), s.boolean(3));
                Ok(0)
            }),
        )
        .function(
            "property",
            f!(|s| {
                let storage = s.with(1, |h: &StorageHandle| h.0.clone()).map_err(q)?;
                let v = storage.borrow().get(uint(s, 2));
                boolean(s, v)
            }),
        )
        .register()?;

    lua.class::<EvaluatorHandle>("property_evaluator")
        .property(
            "object",
            f!(|s| {
                let o = evaluator_of(s)?.object();
                push_object_or_nil(s, o)
            }),
            None,
        )
        .property(
            "storage",
            f!(|s| {
                let st = evaluator_of(s)?.storage.borrow().clone();
                push_storage_or_nil(s, st)
            }),
            None,
        )
        .constructor(|s| {
            Ok(EvaluatorHandle(ScriptEvaluator::new(
                object_at(s, 2),
                &if s.top() >= 3 {
                    s.string_lenient(3)
                } else {
                    String::new()
                },
                EvaluatorKind::Base,
            )))
        })
        .virtual_function(
            "setup",
            f!(|s| {
                let storage = s.with(3, |h: &StorageHandle| h.0.clone()).ok();
                evaluator_of(s)?.setup_own(object_at(s, 2), storage);
                Ok(0)
            }),
        )
        .virtual_function(
            "evaluate",
            f!(|s| {
                let v = evaluator_of(s)?.evaluate_own(core(s)?);
                boolean(s, v)
            }),
        )
        .register()?;

    lua.class::<ConstEvaluatorHandle>("property_evaluator_const")
        .base::<EvaluatorHandle>()
        .constructor(|s| {
            Ok(ConstEvaluatorHandle(EvaluatorHandle(ScriptEvaluator::new(
                None,
                "",
                EvaluatorKind::Const(s.boolean(2)),
            ))))
        })
        .register()?;

    action_members(
        lua.class::<ActionHandle>("action_base")
            .property(
                "object",
                f!(|s| {
                    let o = action_of(s)?.object();
                    push_object_or_nil(s, o)
                }),
                None,
            )
            .property(
                "storage",
                f!(|s| {
                    let st = action_of(s)?.storage.borrow().clone();
                    push_storage_or_nil(s, st)
                }),
                None,
            )
            .constructor(|s| {
                Ok(ActionHandle(ScriptAction::scripted(
                    object_at(s, 2),
                    &if s.top() >= 3 {
                        s.string_lenient(3)
                    } else {
                        String::new()
                    },
                    None,
                )))
            }),
    )
    .virtual_function("setup", f!(|s| action_setup(s, Level::Action)))
    .virtual_function("initialize", f!(|s| action_initialize(s, Level::Action)))
    .virtual_function("execute", f!(|s| action_execute(s, Level::Action)))
    .virtual_function("finalize", f!(|s| action_finalize(s, Level::Action)))
    .register()?;

    lua.class::<PlannerHandle>("action_planner")
        .property(
            "object",
            f!(|s| {
                let o = planner_of(s)?.object();
                push_object_or_nil(s, o)
            }),
            None,
        )
        .property(
            "storage",
            f!(|s| {
                let st = planner_of(s)?.storage.clone();
                push_storage_or_nil(s, Some(st))
            }),
            None,
        )
        .constructor(|_| Ok(PlannerHandle(ScriptPlanner::new())))
        .function(
            "actual",
            f!(|s| {
                let v = planner_of(s)?.actual(core(s)?).map_err(script_error)?;
                boolean(s, v)
            }),
        )
        .virtual_function("setup", f!(planner_setup))
        .virtual_function("update", f!(planner_update))
        .function(
            "add_action",
            f!(|s| {
                // `adopt`: the planner keeps the script's object.
                let planner = planner_of(s)?;
                let action = s.with(3, |h: &ActionHandle| h.0.clone()).map_err(q)?;
                planner
                    .add_action(core(s)?, uint(s, 2), action, Some(keep(s, 3)))
                    .map_err(script_error)?;
                Ok(0)
            }),
        )
        .function(
            "remove_action",
            f!(|s| {
                planner_of(s)?.remove_action(core(s)?, uint(s, 2));
                Ok(0)
            }),
        )
        .function(
            "action",
            f!(|s| {
                let a = planner_of(s)?.action(uint(s, 2));
                push_action(s, a, false)
            }),
        )
        .function(
            "add_evaluator",
            f!(|s| {
                let planner = planner_of(s)?;
                let evaluator = s.with(3, |h: &EvaluatorHandle| h.0.clone()).map_err(q)?;
                planner
                    .add_evaluator(core(s)?, uint(s, 2), evaluator, Some(keep(s, 3)))
                    .map_err(script_error)?;
                Ok(0)
            }),
        )
        .function(
            "remove_evaluator",
            f!(|s| {
                planner_of(s)?.remove_evaluator(core(s)?, uint(s, 2));
                Ok(0)
            }),
        )
        .function(
            "evaluator",
            f!(|s| {
                let e = planner_of(s)?.evaluator(uint(s, 2));
                push_evaluator(s, e)
            }),
        )
        .function(
            "current_action_id",
            f!(|s| {
                let id = planner_of(s)?.current_action_id();
                s.push_number(f64::from(id));
                Ok(1)
            }),
        )
        .function(
            "current_action",
            f!(|s| {
                let planner = planner_of(s)?;
                let a = planner.action(planner.current_action_id());
                push_action(s, a, false)
            }),
        )
        .function(
            "initialized",
            f!(|s| {
                let v = planner_of(s)?.initialized();
                boolean(s, v)
            }),
        )
        .function(
            "set_goal_world_state",
            f!(|s| {
                let planner = planner_of(s)?;
                if let Ok(state) = s.get::<WorldState>(2) {
                    planner.set_target(&state);
                }
                Ok(0)
            }),
        )
        .function(
            "clear",
            f!(|s| {
                planner_of(s)?.clear(core(s)?);
                Ok(0)
            }),
        )
        // `LOG_ACTION`'s debug listing.
        .function(
            "show",
            f!(|s| {
                planner_of(s)?;
                Ok(0)
            }),
        )
        .register()?;

    action_members(
        lua.class::<PlannerActionHandle>("planner_action")
            .base::<PlannerHandle>()
            .constructor(|s| {
                let planner = ScriptPlanner::new();
                let action = ScriptAction::scripted(
                    object_at(s, 2),
                    &if s.top() >= 3 {
                        s.string_lenient(3)
                    } else {
                        String::new()
                    },
                    Some(planner.clone()),
                );
                Ok(PlannerActionHandle {
                    action: ActionHandle(action),
                    planner: PlannerHandle(planner),
                })
            }),
    )
    .property(
        "object",
        f!(|s| {
            let o = action_of(s)?.object();
            push_object_or_nil(s, o)
        }),
        None,
    )
    // `setup(object)` is `action_planner`'s, and `setup(object, storage)` the
    // action's.
    .virtual_function(
        "setup",
        f!(|s| if s.top() < 3 {
            planner_setup(s)
        } else {
            action_setup(s, Level::PlannerAction)
        }),
    )
    .virtual_function(
        "initialize",
        f!(|s| action_initialize(s, Level::PlannerAction)),
    )
    .virtual_function("execute", f!(|s| action_execute(s, Level::PlannerAction)))
    .virtual_function("finalize", f!(|s| action_finalize(s, Level::PlannerAction)))
    .register()?;

    lua.register(
        "cast_planner",
        f!(|s| {
            if s.is::<PlannerHandle>(1) && s.is::<ActionHandle>(1) {
                s.push_copy(1); // a planner_action is the planner it is asked for
                return Ok(1);
            }
            let action = s.with(1, |h: &ActionHandle| h.0.clone()).ok();
            push_action(s, action, true)
        }),
    );
    Ok(())
}

/// `game_object:motivation_action_manager()`: a person's planner.
pub(crate) fn motivation_action_manager(stack: &mut Stack) -> Result<i32, String> {
    let object = stack.with(1, |h: &ObjectHandle| h.0.clone()).map_err(q)?;
    let planner = object.try_borrow().map_err(q)?.motivation.clone();
    match planner {
        Some(planner) => stack.push_object(PlannerHandle(planner))?,
        None => stack.push(&Value::Nil),
    }
    Ok(1)
}
