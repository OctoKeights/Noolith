//! The action planner for the scripts, the port of `ScriptPlanner.h`,
//! `ScriptPlanner.cpp`, `StalkerPlanner.h` and `StalkerPlanner.cpp` (OpenXRay
//! xrGame: action_planner*.h, action_base*.h, property_evaluator*.h,
//! action_planner_action*.h, stalker_planner.cpp, stalker_death_planner.cpp,
//! stalker_alife_planner.cpp and stalker_property_evaluators.cpp). It has the
//! evaluators, actions and planners the scripts build their people's logic of,
//! and a person's own motivation planner as far as the engine's is ported. What
//! the scripts see of them is in `exports_planner`.
//!
//! A script's evaluator or action runs inside its planner's update and calls
//! back into that planner (its current action, another evaluator, the storage),
//! so the planner here keeps its state behind cells and holds none of it while
//! a script runs. The search itself is the data crate's
//! (`action_planner::find_plan`), given the actions as they were when it began.
//!
//! An evaluator or action is the engine's own or a script's. One a script made
//! and a planner adopted has its script object, and what X-Ray's wrappers call
//! through luabind (`evaluate`, `setup`, `initialize`, `execute`, `finalize`,
//! `weight`) is called on that object by name, which finds the script's version
//! or the engine's.

use crate::alife::{Arg, Given, Wanted};
use crate::engine::{Core, LogLevel};
use crate::ffi::*;
use crate::game_object::{GameObject, ObjectRef};
use crate::server_objects::Kind;
use crate::state::Stack;
use noolith_data::action_planner::{
    PropertyStorage, SearchAction, WorldProperty, WorldState, find_plan,
};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::c_int;
use std::rc::{Rc, Weak};

/// A planner's storage as its actions and evaluators share it
/// (`CPropertyStorage`).
pub type StorageRef = Rc<RefCell<PropertyStorage>>;

/// The object a planner, action or evaluator works for. It is not held (the C++
/// has a pointer), so a script that keeps one of them doesn't keep the object.
type ObjectWeak = Weak<RefCell<GameObject>>;

fn weak(object: Option<&ObjectRef>) -> ObjectWeak {
    object.map(Rc::downgrade).unwrap_or_default()
}

/// `CActionPlanner`'s "no action".
pub const NO_ACTION: u32 = 0xFFFF_FFFF;

/// What an evaluator of the engine's own gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EvaluatorKind {
    /// `CPropertyEvaluator` itself (and what a script's class is built on): false.
    Base,
    /// `CPropertyEvaluatorConst`.
    Const(bool),
    /// `CStalkerPropertyEvaluatorAlive`.
    Alive,
    /// `CStalkerPropertyEvaluatorALife`: the simulator runs.
    ALife,
    /// `CStalkerPropertyEvaluatorSmartTerrainTask`: its server object has a smart
    /// terrain.
    SmartTerrainTask,
    /// `CStalkerPropertyEvaluatorMember`: a value in the planner's storage.
    Storage(u32),
    /// `CStalkerPropertyEvaluatorEnemies`: `best_enemy() != nil`.
    Enemy,
    /// `CStalkerPropertyEvaluatorDangers`: `best_danger() != nil`.
    Danger,
}

/// `CScriptPropertyEvaluator`.
pub struct ScriptEvaluator {
    object: RefCell<ObjectWeak>,
    pub storage: RefCell<Option<StorageRef>>,
    pub name: String,
    kind: EvaluatorKind,
    /// The script object, once a planner has adopted it (held in the state's
    /// registry).
    script: Cell<Option<c_int>>,
}

/// What an action of the engine's own does besides `CScriptActionBase`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ActionKind {
    Base,
    /// `CStalkerActionDead`'s part that's ported: once it's run, the person is dead
    /// to the planner (the property is set in the storage).
    Dying(u32),
    /// `CStalkerDeathPlanner`.
    Death,
    /// `CStalkerALifePlanner`.
    ALife,
    /// `CStalkerCombatPlanner`.
    CombatPlanner,
    /// Engine combat action inside `CStalkerCombatPlanner`.
    CombatAttack,
    /// `CStalkerDangerPlanner`.
    DangerPlanner,
    /// Engine danger action inside `CStalkerDangerPlanner`.
    DangerReact,
}

/// The class a function of an action is asked of. The scripts reach a class's
/// own version by name (`action_base.execute(self)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    /// `CScriptActionBase`.
    Action,
    /// `CScriptActionPlannerAction`.
    PlannerAction,
    /// The object's own class.
    Own,
}

/// `CScriptActionBase`, and with a planner of its own,
/// `CScriptActionPlannerAction` (`planner_action`).
pub struct ScriptAction {
    object: RefCell<ObjectWeak>,
    pub storage: RefCell<Option<StorageRef>>,
    pub name: String,
    pub conditions: RefCell<WorldState>,
    pub effects: RefCell<WorldState>,
    weight: Cell<u16>,
    /// `CActionBase::first_time`: initialized, and not executed yet.
    first_time: Cell<bool>,
    kind: ActionKind,
    /// True if a script made it (the C++'s wrapper classes): its functions asked of
    /// a class are that class's own. The engine's own actions answer with what they
    /// are.
    wrapped: bool,
    /// `planner_action`: the planner it also is.
    pub planner: Option<Rc<ScriptPlanner>>,
    script: Cell<Option<c_int>>,
}

/// `CScriptActionPlanner` (over `CActionPlanner` and `CProblemSolver`).
pub struct ScriptPlanner {
    object: RefCell<ObjectWeak>,
    pub storage: StorageRef,
    actions: RefCell<BTreeMap<u32, Rc<ScriptAction>>>,
    evaluators: RefCell<BTreeMap<u32, Rc<ScriptEvaluator>>>,
    solution: RefCell<Vec<u32>>,
    target: RefCell<WorldState>,
    current: RefCell<WorldState>,
    current_action: Cell<u32>,
    initialized: Cell<bool>,
    actuality: Cell<bool>,
    solution_changed: Cell<bool>,
    failed: Cell<bool>,
    /// The state the script objects are held in, set with the first one adopted.
    state: Cell<*mut lua_State>,
}

impl Drop for ScriptPlanner {
    fn drop(&mut self) {
        // The script objects it adopted are let go of (`luabind_delete` in the C++).
        let l = self.state.get();
        if l.is_null() {
            return;
        }
        for action in self.actions.borrow().values() {
            if let Some(script) = action.script.take() {
                // SAFETY: the engine's own state, and a reference it took in that state's
                // registry.
                unsafe { luaL_unref(l, LUA_REGISTRYINDEX, script) };
            }
        }
        for evaluator in self.evaluators.borrow().values() {
            if let Some(script) = evaluator.script.take() {
                // SAFETY: the engine's own state, and a reference it took in that state's
                // registry.
                unsafe { luaL_unref(l, LUA_REGISTRYINDEX, script) };
            }
        }
    }
}

impl ScriptEvaluator {
    pub fn new(object: Option<ObjectRef>, name: &str, kind: EvaluatorKind) -> Rc<ScriptEvaluator> {
        Rc::new(ScriptEvaluator {
            object: RefCell::new(weak(object.as_ref())),
            storage: RefCell::new(None),
            name: name.to_string(),
            kind,
            script: Cell::new(None),
        })
    }

    pub fn object(&self) -> Option<ObjectRef> {
        self.object.borrow().upgrade()
    }

    /// Returns the script object, if a script made the evaluator and a planner
    /// holds it.
    pub fn script(&self) -> Option<c_int> {
        self.script.get()
    }

    /// Returns the value of a `property_evaluator_const`.
    pub fn constant(&self) -> bool {
        matches!(self.kind, EvaluatorKind::Const(_))
    }

    /// `CPropertyEvaluator::setup`, the engine's.
    pub fn setup_own(&self, object: Option<ObjectRef>, storage: Option<StorageRef>) {
        *self.object.borrow_mut() = weak(object.as_ref());
        *self.storage.borrow_mut() = storage;
    }

    /// `evaluate`, the engine's (a class's own).
    pub fn evaluate_own(&self, core: &Core) -> bool {
        match self.kind {
            EvaluatorKind::Base => false,
            EvaluatorKind::Const(value) => value,
            EvaluatorKind::Alive => self
                .object()
                .is_some_and(|object| core.object_alive(&object.borrow())),
            EvaluatorKind::ALife => self.object().is_some() && core.alife().is_some(),
            EvaluatorKind::SmartTerrainTask => {
                let id = self.object().map(|object| object.borrow().desc.id);
                id.and_then(|id| core.alife()?.object(id))
                    .is_some_and(|server| {
                        let s = server.borrow();
                        s.kind.is(Kind::Monster) && s.smart_terrain_id != 0xFFFF
                    })
            }
            EvaluatorKind::Storage(property) => self
                .storage
                .borrow()
                .as_ref()
                .is_some_and(|storage| storage.borrow().get(property)),
            EvaluatorKind::Enemy => self
                .object()
                .is_some_and(|object| core.best_enemy_of(&object).is_some()),
            EvaluatorKind::Danger => self
                .object()
                .is_some_and(|object| core.has_active_danger(&object)),
        }
    }

    /// `setup` as the planner calls it: the script's, if a script made the
    /// evaluator.
    fn setup(
        &self,
        core: &Core,
        object: Option<&ObjectRef>,
        storage: &StorageRef,
    ) -> Result<(), String> {
        match self.script.get() {
            Some(script) => core
                .call_member(
                    // SAFETY: the engine's own state, and a reference kept in that state's
                    // registry.
                    &|| unsafe { lua_rawgeti(core.state(), LUA_REGISTRYINDEX, script) },
                    "setup",
                    &[
                        Arg::GameObject(object),
                        Arg::Push(&|| core.push_storage(storage)),
                    ],
                    Wanted::Nothing,
                )
                .map(|_| ()),
            None => {
                self.setup_own(object.cloned(), Some(storage.clone()));
                Ok(())
            }
        }
    }

    /// `evaluate` as the planner calls it.
    pub fn evaluate(&self, core: &Core) -> Result<bool, String> {
        match self.script.get() {
            Some(script) => match core.call_member(
                // SAFETY: the engine's own state, and a reference kept in that state's
                // registry.
                &|| unsafe { lua_rawgeti(core.state(), LUA_REGISTRYINDEX, script) },
                "evaluate",
                &[],
                Wanted::Bool,
            )? {
                Given::Bool(value) => Ok(value),
                _ => Ok(false),
            },
            None => Ok(self.evaluate_own(core)),
        }
    }
}

impl ScriptAction {
    pub fn new(
        object: Option<ObjectRef>,
        name: &str,
        kind: ActionKind,
        planner: Option<Rc<ScriptPlanner>>,
    ) -> Rc<ScriptAction> {
        Rc::new(ScriptAction {
            object: RefCell::new(weak(object.as_ref())),
            storage: RefCell::new(None),
            name: name.to_string(),
            conditions: RefCell::new(WorldState::default()),
            effects: RefCell::new(WorldState::default()),
            weight: Cell::new(1),
            first_time: Cell::new(false),
            kind,
            wrapped: false,
            planner,
            script: Cell::new(None),
        })
    }

    /// Makes an action for a script (`action_base`'s constructors, and with a
    /// planner, `planner_action`'s).
    pub fn scripted(
        object: Option<ObjectRef>,
        name: &str,
        planner: Option<Rc<ScriptPlanner>>,
    ) -> Rc<ScriptAction> {
        let mut action = ScriptAction::new(object, name, ActionKind::Base, planner);
        if let Some(action) = Rc::get_mut(&mut action) {
            action.wrapped = true;
        }
        action
    }

    pub fn object(&self) -> Option<ObjectRef> {
        self.object.borrow().upgrade()
    }

    /// Returns the class that a function asked of the class `level` is answered as:
    /// a script's object as that class, and the engine's own as what it is.
    pub fn asked(&self, level: Level) -> Level {
        if self.wrapped { level } else { Level::Own }
    }

    pub fn script(&self) -> Option<c_int> {
        self.script.get()
    }

    /// Returns whether it is nothing but the class it is of (an engine's
    /// `planner_action` the scripts fill).
    pub fn plain(&self) -> bool {
        matches!(
            self.kind,
            ActionKind::Base | ActionKind::CombatPlanner | ActionKind::DangerPlanner
        )
    }

    pub fn set_weight(&self, value: u16) {
        self.weight.set(value);
    }

    pub fn first_time(&self) -> bool {
        self.first_time.get()
    }

    pub fn condition(&self, property: u32, value: bool) {
        self.conditions
            .borrow_mut()
            .add(WorldProperty::new(property, value));
    }

    pub fn effect(&self, property: u32, value: bool) {
        self.effects
            .borrow_mut()
            .add(WorldProperty::new(property, value));
    }

    /// Returns the class the object's own functions are: a `planner_action`'s, or
    /// else an action's.
    fn own(&self, level: Level) -> Level {
        match level {
            Level::Own if self.planner.is_some() => Level::PlannerAction,
            Level::Own => Level::Action,
            other => other,
        }
    }

    /// `setup`, the engine's, as the class `level` has it.
    pub fn setup_at(
        &self,
        core: &Core,
        level: Level,
        object: Option<ObjectRef>,
        storage: Option<StorageRef>,
    ) -> Result<(), String> {
        let own = level == Level::Own;
        if let (Level::PlannerAction, Some(planner)) = (self.own(level), &self.planner) {
            // `CScriptActionPlannerAction::setup`: the planner's, then the action's, and
            // the goal is what the action brings about.
            planner.setup(object.clone());
            *self.object.borrow_mut() = weak(object.as_ref());
            *self.storage.borrow_mut() = storage;
            planner.set_target(&self.effects.borrow());
            if own {
                match self.kind {
                    ActionKind::Death => death_planner(core, planner, object.as_ref())?,
                    ActionKind::ALife => alife_planner(core, planner, object.as_ref())?,
                    ActionKind::CombatPlanner => combat_planner(core, planner, object.as_ref())?,
                    ActionKind::DangerPlanner => danger_planner(core, planner, object.as_ref())?,
                    _ => {}
                }
            }
            return Ok(());
        }
        *self.object.borrow_mut() = weak(object.as_ref());
        *self.storage.borrow_mut() = storage;
        Ok(())
    }

    pub fn initialize_at(&self, _level: Level) {
        self.first_time.set(true);
    }

    pub fn execute_at(&self, core: &Core, level: Level) -> Result<(), String> {
        self.first_time.set(false);
        if let (Level::PlannerAction, Some(planner)) = (self.own(level), &self.planner) {
            return planner.update(core);
        }
        if level == Level::Own {
            match self.kind {
                ActionKind::Dying(dead) => {
                    if let Some(storage) = self.storage.borrow().as_ref() {
                        storage.borrow_mut().set(dead, true);
                    }
                }
                ActionKind::CombatAttack => {
                    if let Some(npc) = self.object()
                        && let Some(enemy) = core.best_enemy_of(&npc)
                    {
                        let (enemy_id, enemy_pos, enemy_lvid) = {
                            let e = enemy.borrow();
                            (e.desc.id, e.position(), core.object_level_vertex(&e))
                        };
                        let dist = npc.borrow().position().distance_to(enemy_pos);
                        let mut o = npc.borrow_mut();
                        o.person.mental_state = 0; // anim.danger
                        o.person.sight_type = 9; // eSightTypeFireObject
                        o.person.sight_object = enemy_id;
                        o.person.sight_torso = true;
                        o.person.item_action = 6; // object.fire1
                        if dist > 22.0 && enemy_lvid != 0xFFFF_FFFF {
                            o.person.path_type = 1; // game_object.level_path
                            o.person.dest_level_vertex = enemy_lvid;
                            o.person.desired_position = Some(enemy_pos);
                            o.person.body_state = 1; // stand
                            o.person.movement_type = 1; // run
                            o.person.movement_enabled = true;
                            o.person.path_completed = false;
                        } else {
                            o.person.body_state = 0; // crouch
                            o.person.movement_type = 2; // stand still and fire
                        }
                    }
                }
                ActionKind::DangerReact => {
                    if let Some(npc) = self.object() {
                        let mut o = npc.borrow_mut();
                        let dir = (o.person.danger_pos - o.position()).normalize_safe();
                        o.person.mental_state = 0; // anim.danger
                        o.person.body_state = 0; // crouch
                        o.person.movement_type = 2; // stand
                        o.person.sight_type = 2; // look.direction
                        o.person.sight_object = 0xFFFF;
                        o.person.sight_vector = dir;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn finalize_at(&self, core: &Core, level: Level) -> Result<(), String> {
        if let (Level::PlannerAction, Some(planner)) = (self.own(level), &self.planner) {
            return planner.finalize(core);
        }
        if level == Level::Own
            && matches!(
                self.kind,
                ActionKind::CombatAttack | ActionKind::DangerReact
            )
            && let Some(npc) = self.object()
            && let Ok(mut o) = npc.try_borrow_mut()
        {
            if o.person.item_action == 6 {
                o.person.item_action = 9; // object.idle
            }
            o.person.sight_object = 0xFFFF;
            o.person.body_state = 1;
            o.person.mental_state = 1;
        }
        Ok(())
    }

    /// `CActionBase::weight`: the weight set for it.
    pub fn weight_own(&self) -> u16 {
        self.weight.get()
    }

    fn call(
        &self,
        core: &Core,
        script: c_int,
        name: &str,
        arguments: &[Arg],
        wanted: Wanted,
    ) -> Result<Given, String> {
        core.call_member(
            // SAFETY: the engine's own state, and a reference kept in that state's
            // registry.
            &|| unsafe { lua_rawgeti(core.state(), LUA_REGISTRYINDEX, script) },
            name,
            arguments,
            wanted,
        )
    }

    fn setup(
        &self,
        core: &Core,
        object: Option<&ObjectRef>,
        storage: &StorageRef,
    ) -> Result<(), String> {
        match self.script.get() {
            Some(script) => self
                .call(
                    core,
                    script,
                    "setup",
                    &[
                        Arg::GameObject(object),
                        Arg::Push(&|| core.push_storage(storage)),
                    ],
                    Wanted::Nothing,
                )
                .map(|_| ()),
            None => self.setup_at(core, Level::Own, object.cloned(), Some(storage.clone())),
        }
    }

    fn initialize(&self, core: &Core) -> Result<(), String> {
        match self.script.get() {
            Some(script) => self
                .call(core, script, "initialize", &[], Wanted::Nothing)
                .map(|_| ()),
            None => {
                self.initialize_at(Level::Own);
                Ok(())
            }
        }
    }

    fn execute(&self, core: &Core) -> Result<(), String> {
        match self.script.get() {
            Some(script) => self
                .call(core, script, "execute", &[], Wanted::Nothing)
                .map(|_| ()),
            None => self.execute_at(core, Level::Own),
        }
    }

    fn finalize(&self, core: &Core) -> Result<(), String> {
        match self.script.get() {
            Some(script) => self
                .call(core, script, "finalize", &[], Wanted::Nothing)
                .map(|_| ()),
            None => self.finalize_at(core, Level::Own),
        }
    }

    fn weight(&self, core: &Core, to: &WorldState, from: &WorldState) -> Result<u16, String> {
        match self.script.get() {
            Some(script) => match self.call(
                core,
                script,
                "weight",
                &[
                    Arg::Push(&|| core.push_world_state(to)),
                    Arg::Push(&|| core.push_world_state(from)),
                ],
                Wanted::Number,
            )? {
                Given::Number(value) => Ok(noolith_data::cpp::f64_to_i32(value) as u16),
                _ => Ok(0),
            },
            None => Ok(self.weight_own()),
        }
    }
}

impl Default for ScriptPlanner {
    fn default() -> ScriptPlanner {
        ScriptPlanner {
            object: RefCell::new(Weak::new()),
            storage: Rc::new(RefCell::new(PropertyStorage::default())),
            actions: RefCell::new(BTreeMap::new()),
            evaluators: RefCell::new(BTreeMap::new()),
            solution: RefCell::new(Vec::new()),
            target: RefCell::new(WorldState::default()),
            current: RefCell::new(WorldState::default()),
            current_action: Cell::new(NO_ACTION),
            initialized: Cell::new(false),
            actuality: Cell::new(false),
            solution_changed: Cell::new(false),
            failed: Cell::new(false),
            state: Cell::new(std::ptr::null_mut()),
        }
    }
}

impl ScriptPlanner {
    pub fn new() -> Rc<ScriptPlanner> {
        Rc::new(ScriptPlanner::default())
    }

    /// `CActionPlanner::setup`: no plan, no current action and the storage empty
    /// (the actions and evaluators stay), for this object.
    pub fn setup(&self, object: Option<ObjectRef>) {
        self.target.borrow_mut().clear();
        self.current.borrow_mut().clear();
        self.solution.borrow_mut().clear();
        self.solution_changed.set(false);
        self.actuality.set(true);
        self.failed.set(false);
        self.current_action.set(NO_ACTION);
        self.storage.borrow_mut().clear();
        self.initialized.set(false);
        *self.object.borrow_mut() = weak(object.as_ref());
    }

    pub fn object(&self) -> Option<ObjectRef> {
        self.object.borrow().upgrade()
    }

    pub fn current_action_id(&self) -> u32 {
        self.current_action.get()
    }

    pub fn initialized(&self) -> bool {
        self.initialized.get()
    }

    pub fn action(&self, id: u32) -> Option<Rc<ScriptAction>> {
        self.actions.borrow().get(&id).cloned()
    }

    pub fn evaluator(&self, id: u32) -> Option<Rc<ScriptEvaluator>> {
        self.evaluators.borrow().get(&id).cloned()
    }

    pub fn solution(&self) -> Vec<u32> {
        self.solution.borrow().clone()
    }

    /// `set_goal_world_state`: the plan is made again when the goal changes.
    pub fn set_target(&self, state: &WorldState) {
        let same = *self.target.borrow() == *state;
        self.actuality.set(self.actuality.get() && same);
        *self.target.borrow_mut() = state.clone();
    }

    fn release(&self, core: &Core, script: Option<c_int>) {
        if let Some(script) = script {
            // SAFETY: the engine's own state, and a reference it took in that state's
            // registry.
            unsafe { luaL_unref(core.state(), LUA_REGISTRYINDEX, script) };
        }
    }

    /// `add_action`: adopted (`script` is its script object, for a script's), then
    /// set up with the planner's object and storage. An id that is taken is
    /// refused.
    pub fn add_action(
        &self,
        core: &Core,
        id: u32,
        action: Rc<ScriptAction>,
        script: Option<c_int>,
    ) -> Result<(), String> {
        self.state.set(core.state());
        if self.actions.borrow().contains_key(&id) {
            core.log(
                LogLevel::Error,
                &format!(
                    "action_planner:add_action: the id {id} is taken ({})",
                    action.name
                ),
            );
            self.release(core, script);
            return Ok(());
        }
        action.script.set(script);
        self.actions.borrow_mut().insert(id, action.clone());
        self.actuality.set(false);
        let object = self.object();
        action.setup(core, object.as_ref(), &self.storage)
    }

    pub fn add_evaluator(
        &self,
        core: &Core,
        id: u32,
        evaluator: Rc<ScriptEvaluator>,
        script: Option<c_int>,
    ) -> Result<(), String> {
        self.state.set(core.state());
        if self.evaluators.borrow().contains_key(&id) {
            core.log(
                LogLevel::Error,
                &format!(
                    "action_planner:add_evaluator: the id {id} is taken ({})",
                    evaluator.name
                ),
            );
            self.release(core, script);
            return Ok(());
        }
        evaluator.script.set(script);
        self.evaluators.borrow_mut().insert(id, evaluator.clone());
        let object = self.object();
        evaluator.setup(core, object.as_ref(), &self.storage)
    }

    pub fn remove_action(&self, core: &Core, id: u32) {
        let removed = self.actions.borrow_mut().remove(&id);
        if let Some(action) = removed {
            self.actuality.set(false);
            self.release(core, action.script.take());
        }
    }

    pub fn remove_evaluator(&self, core: &Core, id: u32) {
        let removed = self.evaluators.borrow_mut().remove(&id);
        if let Some(evaluator) = removed {
            self.actuality.set(false);
            self.release(core, evaluator.script.take());
        }
    }

    /// Removes every action and evaluator (`CProblemSolver::clear`: the last ones
    /// first).
    pub fn clear(&self, core: &Core) {
        loop {
            let Some(id) = self.actions.borrow().keys().next_back().copied() else {
                break;
            };
            self.remove_action(core, id);
        }
        loop {
            let Some(id) = self.evaluators.borrow().keys().next_back().copied() else {
                break;
            };
            self.remove_evaluator(core, id);
        }
    }

    /// Returns the world's value of a property, evaluated the first time a search
    /// asks for it. A property no evaluator gives counts as false, and is reported
    /// once per property.
    fn world_value(&self, core: &Core, condition: u32) -> Result<bool, String> {
        if let Some(known) = self.current.borrow().property(condition) {
            return Ok(known.value);
        }
        let value = match self.evaluator(condition) {
            Some(evaluator) => evaluator.evaluate(core)?,
            None => {
                // X-Ray stops at a property no evaluator gives (a script's mistake). Here it
                // counts as false.
                if core.planner_missing.borrow_mut().insert(condition) {
                    core.log(
                        LogLevel::Detail,
                        &format!("action_planner: no evaluator for the property {condition}"),
                    );
                }
                false
            }
        };
        self.current
            .borrow_mut()
            .add(WorldProperty::new(condition, value));
        Ok(value)
    }

    /// Returns whether the plan still holds: nothing changed, and every property it
    /// was made from evaluates the same.
    pub fn actual(&self, core: &Core) -> Result<bool, String> {
        if !self.actuality.get() {
            return Ok(false);
        }
        let properties: Vec<WorldProperty> = self.current.borrow().properties().to_vec();
        for p in properties {
            let Some(evaluator) = self.evaluator(p.condition) else {
                return Ok(false);
            };
            if evaluator.evaluate(core)? != p.value {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// `CProblemSolver::solve`: a new plan, only when the old one doesn't hold any
    /// more.
    fn solve(&self, core: &Core) -> Result<(), String> {
        self.solution_changed.set(false);
        if self.actual(core)? {
            return Ok(());
        }
        self.actuality.set(true);
        self.solution_changed.set(true);
        self.current.borrow_mut().clear();
        // The actions as they are now, as a script may change the planner while it is
        // asked.
        let actions: Vec<(u32, Rc<ScriptAction>, WorldState, WorldState)> = self
            .actions
            .borrow()
            .iter()
            .map(|(id, action)| {
                (
                    *id,
                    action.clone(),
                    action.conditions.borrow().clone(),
                    action.effects.borrow().clone(),
                )
            })
            .collect();
        let list: Vec<SearchAction> = actions
            .iter()
            .map(|(id, _, conditions, effects)| SearchAction {
                id: *id,
                conditions,
                effects,
            })
            .collect();
        let target = self.target.borrow().clone();
        let mut world = |condition: u32| self.world_value(core, condition);
        let mut weight = |id: u32, to: &WorldState, from: &WorldState| match actions
            .iter()
            .find(|(have, ..)| *have == id)
        {
            Some((_, action, ..)) => action.weight(core, to, from),
            None => Ok(0),
        };
        match find_plan(&list, &target, &mut world, &mut weight) {
            Ok(Some(path)) => {
                *self.solution.borrow_mut() = path;
                self.failed.set(false);
                Ok(())
            }
            Ok(None) => {
                self.failed.set(true);
                Ok(())
            }
            Err(error) => {
                self.actuality.set(false); // an evaluator failed: plan again next time
                Err(error)
            }
        }
    }

    /// `CActionPlanner::update`: plans again unless the plan is still good, then
    /// runs the plan's first action. When the action changed, the one before it is
    /// finalized and this one initialized, then it is executed.
    pub fn update(&self, core: &Core) -> Result<(), String> {
        self.solve(core)?;
        let Some(first) = self.solution.borrow().first().copied() else {
            return Ok(());
        };
        let Some(action) = self.action(first) else {
            return Ok(());
        };
        if !self.initialized.get() || self.current_action.get() != first {
            if self.initialized.get()
                && let Some(before) = self.action(self.current_action.get())
            {
                before.finalize(core)?;
            }
            self.initialized.set(true);
            self.current_action.set(first);
            action.initialize(core)?;
        }
        action.execute(core)
    }

    /// Runs the current action's `finalize`. The planner starts again on its next
    /// update.
    pub fn finalize(&self, core: &Core) -> Result<(), String> {
        if self.initialized.get()
            && let Some(action) = self.action(self.current_action.get())
        {
            action.finalize(core)?;
        }
        self.initialized.set(false);
        Ok(())
    }
}

/// The game's `stalker_ids` (Call of Pripyat's numbers when a game's scripts
/// have none).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StalkerIds {
    pub property_alive: u32,
    pub property_dead: u32,
    pub property_already_dead: u32,
    pub property_alife: u32,
    pub property_puzzle_solved: u32,
    pub property_smart_terrain_task: u32,
    pub property_items: u32,
    pub property_enemy: u32,
    pub property_danger: u32,
    pub property_anomaly: u32,
    pub action_dead: u32,
    pub action_dying: u32,
    pub action_gather_items: u32,
    pub action_no_alife: u32,
    pub action_smart_terrain_task: u32,
    pub action_solve_zone_puzzle: u32,
    pub action_death_planner: u32,
    pub action_alife_planner: u32,
    pub action_combat_planner: u32,
    pub action_anomaly_planner: u32,
    pub action_danger_planner: u32,
}

impl Default for StalkerIds {
    fn default() -> StalkerIds {
        StalkerIds {
            property_alive: 0,
            property_dead: 1,
            property_already_dead: 2,
            property_alife: 3,
            property_puzzle_solved: 4,
            property_smart_terrain_task: 5,
            property_items: 6,
            property_enemy: 7,
            property_danger: 8,
            property_anomaly: 46,
            action_dead: 0,
            action_dying: 1,
            action_gather_items: 2,
            action_no_alife: 3,
            action_smart_terrain_task: 4,
            action_solve_zone_puzzle: 5,
            action_death_planner: 87,
            action_alife_planner: 88,
            action_combat_planner: 89,
            action_anomaly_planner: 90,
            action_danger_planner: 91,
        }
    }
}

/// `table[name]` for a protected call.
unsafe extern "C-unwind" fn protected_field(l: *mut lua_State) -> c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_gettable(l, 1);
        1
    }
}

impl Core {
    /// Returns a number of the scripts' `stalker_ids` table, or `fallback` if it
    /// has none.
    fn stalker_id(&self, name: &str, fallback: u32) -> u32 {
        let l = self.state();
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let top = lua_gettop(l);
            lua_getglobal(l, c"stalker_ids".as_ptr());
            let kind = lua_type(l, -1);
            let mut id = fallback;
            if kind == LUA_TTABLE || kind == LUA_TUSERDATA {
                lua_pushcclosure(l, protected_field, 0);
                lua_pushvalue(l, -2);
                let bytes = noolith_data::text::to_game_bytes(name);
                lua_pushlstring(l, bytes.as_ptr().cast(), bytes.len());
                if lua_pcall(l, 2, 1, 0) == 0 && lua_type(l, -1) == LUA_TNUMBER {
                    id = noolith_data::cpp::f64_to_u32(lua_tonumber(l, -1));
                }
            }
            lua_settop(l, top);
            id
        }
    }

    /// Returns the game's `stalker_ids`, read once.
    pub fn stalker_ids(&self) -> StalkerIds {
        if let Some(ids) = self.stalker_ids.get() {
            return ids;
        }
        let d = StalkerIds::default();
        let ids = StalkerIds {
            property_alive: self.stalker_id("property_alive", d.property_alive),
            property_dead: self.stalker_id("property_dead", d.property_dead),
            property_already_dead: self
                .stalker_id("property_already_dead", d.property_already_dead),
            property_alife: self.stalker_id("property_alife", d.property_alife),
            property_puzzle_solved: self
                .stalker_id("property_puzzle_solved", d.property_puzzle_solved),
            property_smart_terrain_task: self
                .stalker_id("property_smart_terrain_task", d.property_smart_terrain_task),
            property_items: self.stalker_id("property_items", d.property_items),
            property_enemy: self.stalker_id("property_enemy", d.property_enemy),
            property_danger: self.stalker_id("property_danger", d.property_danger),
            property_anomaly: self.stalker_id("property_anomaly", d.property_anomaly),
            action_dead: self.stalker_id("action_dead", d.action_dead),
            action_dying: self.stalker_id("action_dying", d.action_dying),
            action_gather_items: self.stalker_id("action_gather_items", d.action_gather_items),
            action_no_alife: self.stalker_id("action_no_alife", d.action_no_alife),
            action_smart_terrain_task: self
                .stalker_id("action_smart_terrain_task", d.action_smart_terrain_task),
            action_solve_zone_puzzle: self
                .stalker_id("action_solve_zone_puzzle", d.action_solve_zone_puzzle),
            action_death_planner: self.stalker_id("action_death_planner", d.action_death_planner),
            action_alife_planner: self.stalker_id("action_alife_planner", d.action_alife_planner),
            action_combat_planner: self
                .stalker_id("action_combat_planner", d.action_combat_planner),
            action_anomaly_planner: self
                .stalker_id("action_anomaly_planner", d.action_anomaly_planner),
            action_danger_planner: self
                .stalker_id("action_danger_planner", d.action_danger_planner),
        };
        self.stalker_ids.set(Some(ids));
        ids
    }

    /// Returns whether the engine makes a person of a section (`CAI_Stalker`: class
    /// `AI_STL_S`).
    pub fn is_stalker_section(&self, section: &str) -> bool {
        self.system_ini().borrow().read_string(section, "class") == Some("AI_STL_S")
    }

    /// Makes a person's motivation planner (`CStalkerPlanner::setup`): its
    /// evaluators and actions as X-Ray adds them, with the zone's puzzle solved as
    /// the goal.
    pub fn stalker_planner(&self, object: &ObjectRef) -> Result<Rc<ScriptPlanner>, String> {
        let planner = ScriptPlanner::new();
        let who = Some(object.clone());
        planner.setup(who.clone());
        planner.clear(self);
        let ids = self.stalker_ids();
        // `add_evaluators`.
        let constant = |value: bool| ScriptEvaluator::new(None, "", EvaluatorKind::Const(value));
        planner.add_evaluator(self, ids.property_already_dead, constant(false), None)?;
        planner.add_evaluator(self, ids.property_puzzle_solved, constant(false), None)?;
        planner.add_evaluator(
            self,
            ids.property_alive,
            ScriptEvaluator::new(who.clone(), "is_alive", EvaluatorKind::Alive),
            None,
        )?;
        planner.add_evaluator(
            self,
            ids.property_enemy,
            ScriptEvaluator::new(who.clone(), "is_there_enemy", EvaluatorKind::Enemy),
            None,
        )?;
        planner.add_evaluator(
            self,
            ids.property_danger,
            ScriptEvaluator::new(who.clone(), "is_there_danger", EvaluatorKind::Danger),
            None,
        )?;
        planner.add_evaluator(self, ids.property_anomaly, constant(false), None)?;
        planner.add_evaluator(self, ids.property_items, constant(false), None)?;
        // `add_actions`.
        let action = ScriptAction::new(
            who.clone(),
            "death_planner",
            ActionKind::Death,
            Some(ScriptPlanner::new()),
        );
        action.condition(ids.property_alive, false);
        action.condition(ids.property_puzzle_solved, false);
        action.effect(ids.property_puzzle_solved, true);
        planner.add_action(self, ids.action_death_planner, action, None)?;
        let action = ScriptAction::new(
            who.clone(),
            "alife_planner",
            ActionKind::ALife,
            Some(ScriptPlanner::new()),
        );
        action.condition(ids.property_alive, true);
        action.condition(ids.property_enemy, false);
        action.condition(ids.property_anomaly, false);
        action.condition(ids.property_danger, false);
        action.condition(ids.property_items, false);
        action.condition(ids.property_puzzle_solved, false);
        action.effect(ids.property_puzzle_solved, true);
        planner.add_action(self, ids.action_alife_planner, action, None)?;
        let action = ScriptAction::new(
            who.clone(),
            "combat_planner",
            ActionKind::CombatPlanner,
            Some(ScriptPlanner::new()),
        );
        action.condition(ids.property_alive, true);
        action.condition(ids.property_anomaly, false);
        action.condition(ids.property_enemy, true);
        action.effect(ids.property_enemy, false);
        planner.add_action(self, ids.action_combat_planner, action, None)?;
        let action = ScriptAction::new(
            who.clone(),
            "danger_planner",
            ActionKind::DangerPlanner,
            Some(ScriptPlanner::new()),
        );
        action.condition(ids.property_alive, true);
        action.condition(ids.property_enemy, false);
        action.condition(ids.property_anomaly, false);
        action.condition(ids.property_danger, true);
        action.effect(ids.property_danger, false);
        planner.add_action(self, ids.action_danger_planner, action, None)?;
        let action = ScriptAction::new(
            who.clone(),
            "anomaly_planner",
            ActionKind::Base,
            Some(ScriptPlanner::new()),
        );
        action.condition(ids.property_alive, true);
        action.condition(ids.property_anomaly, true);
        action.effect(ids.property_anomaly, false);
        planner.add_action(self, ids.action_anomaly_planner, action, None)?;
        let action = ScriptAction::new(who, "gather_items", ActionKind::Base, None);
        action.condition(ids.property_alive, true);
        action.condition(ids.property_enemy, false);
        action.condition(ids.property_anomaly, false);
        action.condition(ids.property_danger, false);
        action.condition(ids.property_items, true);
        action.effect(ids.property_items, false);
        planner.add_action(self, ids.action_gather_items, action, None)?;
        let mut goal = WorldState::default();
        goal.add(WorldProperty::new(ids.property_puzzle_solved, true));
        planner.set_target(&goal);
        Ok(planner)
    }
}

/// `CStalkerDeathPlanner`'s own setup.
fn death_planner(
    core: &Core,
    planner: &Rc<ScriptPlanner>,
    object: Option<&ObjectRef>,
) -> Result<(), String> {
    let ids = core.stalker_ids();
    planner.clear(core);
    planner.add_evaluator(
        core,
        ids.property_puzzle_solved,
        ScriptEvaluator::new(None, "", EvaluatorKind::Const(false)),
        None,
    )?;
    planner.add_evaluator(
        core,
        ids.property_dead,
        ScriptEvaluator::new(None, "is_dead", EvaluatorKind::Storage(ids.property_dead)),
        None,
    )?;
    let dying = ScriptAction::new(
        object.cloned(),
        "dying",
        ActionKind::Dying(ids.property_dead),
        None,
    );
    dying.condition(ids.property_dead, false);
    dying.effect(ids.property_dead, true);
    planner.add_action(core, ids.action_dying, dying, None)?;
    let dead = ScriptAction::new(object.cloned(), "dead", ActionKind::Base, None);
    dead.condition(ids.property_dead, true);
    dead.effect(ids.property_puzzle_solved, true);
    planner.add_action(core, ids.action_dead, dead, None)
}

/// `CStalkerALifePlanner`'s own setup. Its actions don't move the person yet:
/// the simulator walks it to its smart terrain's job until the scripts' logic
/// takes it over.
fn alife_planner(
    core: &Core,
    planner: &Rc<ScriptPlanner>,
    object: Option<&ObjectRef>,
) -> Result<(), String> {
    let ids = core.stalker_ids();
    planner.clear(core);
    planner.add_evaluator(
        core,
        ids.property_puzzle_solved,
        ScriptEvaluator::new(None, "", EvaluatorKind::Const(false)),
        None,
    )?;
    planner.add_evaluator(
        core,
        ids.property_smart_terrain_task,
        ScriptEvaluator::new(
            object.cloned(),
            "under smart terrain",
            EvaluatorKind::SmartTerrainTask,
        ),
        None,
    )?;
    planner.add_evaluator(
        core,
        ids.property_alife,
        ScriptEvaluator::new(object.cloned(), "ALife Simulator", EvaluatorKind::ALife),
        None,
    )?;
    let action = ScriptAction::new(object.cloned(), "free_no_alife", ActionKind::Base, None);
    action.condition(ids.property_alife, false);
    action.condition(ids.property_puzzle_solved, false);
    action.effect(ids.property_puzzle_solved, true);
    planner.add_action(core, ids.action_no_alife, action, None)?;
    let action = ScriptAction::new(
        object.cloned(),
        "smart terrain : get task location",
        ActionKind::Base,
        None,
    );
    action.condition(ids.property_alife, true);
    action.condition(ids.property_smart_terrain_task, true);
    action.effect(ids.property_smart_terrain_task, false);
    planner.add_action(core, ids.action_smart_terrain_task, action, None)?;
    let action = ScriptAction::new(object.cloned(), "solve_zone_puzzle", ActionKind::Base, None);
    action.condition(ids.property_alife, true);
    action.condition(ids.property_smart_terrain_task, false);
    action.condition(ids.property_puzzle_solved, false);
    action.effect(ids.property_puzzle_solved, true);
    planner.add_action(core, ids.action_solve_zone_puzzle, action, None)
}

/// `CStalkerCombatPlanner`'s default setup: engages `best_enemy` whenever
/// engine combat is active (`script_combat == false`).
fn combat_planner(
    core: &Core,
    planner: &Rc<ScriptPlanner>,
    object: Option<&ObjectRef>,
) -> Result<(), String> {
    let ids = core.stalker_ids();
    planner.clear(core);
    planner.add_evaluator(
        core,
        ids.property_enemy,
        ScriptEvaluator::new(object.cloned(), "is_there_enemy", EvaluatorKind::Enemy),
        None,
    )?;
    let attack = ScriptAction::new(
        object.cloned(),
        "kill_enemy",
        ActionKind::CombatAttack,
        None,
    );
    attack.condition(ids.property_enemy, true);
    attack.effect(ids.property_enemy, false);
    planner.add_action(core, 0, attack, None)
}

/// `CStalkerDangerPlanner`'s default setup: crouches and looks toward
/// `best_danger` while `property_danger` holds.
fn danger_planner(
    core: &Core,
    planner: &Rc<ScriptPlanner>,
    object: Option<&ObjectRef>,
) -> Result<(), String> {
    let ids = core.stalker_ids();
    planner.clear(core);
    planner.add_evaluator(
        core,
        ids.property_danger,
        ScriptEvaluator::new(object.cloned(), "is_there_danger", EvaluatorKind::Danger),
        None,
    )?;
    let react = ScriptAction::new(
        object.cloned(),
        "danger_look_around",
        ActionKind::DangerReact,
        None,
    );
    react.condition(ids.property_danger, true);
    react.effect(ids.property_danger, false);
    planner.add_action(core, 0, react, None)
}

impl Core {
    /// Pushes a planner's storage for the scripts (a `property_storage`).
    pub(crate) fn push_storage(&self, storage: &StorageRef) {
        let mut stack = Stack { l: self.state() };
        if stack
            .push_object(crate::exports_planner::StorageHandle(storage.clone()))
            .is_err()
        {
            // SAFETY: the engine's own Lua state, which lives as long as the engine does.
            unsafe { lua_pushnil(self.state()) };
        }
    }

    /// Pushes a world state for the scripts: a copy, as luabind's is of a
    /// reference.
    pub(crate) fn push_world_state(&self, state: &WorldState) {
        let mut stack = Stack { l: self.state() };
        if stack.push_object(state.clone()).is_err() {
            // SAFETY: the engine's own Lua state, which lives as long as the engine does.
            unsafe { lua_pushnil(self.state()) };
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::engine::tests::engine;
    use crate::game_object::ObjectSpawn;
    use crate::state::Value;
    use std::cell::RefCell;
    use std::rc::Rc;

    const SYSTEM: &str = "[actor]\nclass = O_ACTOR\n[stalker]\nclass = AI_STL_S\nscript_binding = logic.bind\n[dog]\nclass = AI_DOG_R\nscript_binding = logic.bind\n";
    // The game's own number for the ALife planner, and the rest are the engine's. A
    // person's class is the scripts' own, as in the games: `AI_STL_S` isn't an
    // engine class.
    const GLOBALS: &str = "stalker_ids = { action_alife_planner = 60 } function start_game_callback() end
        class 'se_stalker' (cse_alife_human_stalker) function se_stalker:__init(section) super(section) end";
    const LOGIC: &str = "trace = {}
        wanted = false
        class 'wants' (property_evaluator)
        function wants:__init() super(nil, 'wants') end
        function wants:evaluate() if wanted == 'error' then error('no idea') end return wanted end
        class 'answer' (action_base)
        function answer:__init() super(nil, 'answer') end
        function answer:initialize() action_base.initialize(self) trace[#trace + 1] = 'begin ' .. self.object:name() end
        function answer:execute() action_base.execute(self) trace[#trace + 1] = 'answer' end
        function answer:finalize() action_base.finalize(self) trace[#trace + 1] = 'end' end
        class 'binder' (object_binder)
        function binder:__init(object) super(object) end
        function binder:reinit()
            object_binder.reinit(self)
            local manager = self.object:motivation_action_manager()
            if not manager then return end
            -- The scripts' way in: a property of their own, an action for it, and the engine's
            -- ALife planner made to wait for it.
            manager:add_evaluator(100, wants())
            local action = answer()
            action:add_precondition(world_property(0, true))
            action:add_precondition(world_property(100, true))
            action:add_effect(world_property(100, false))
            manager:add_action(200, action)
            manager:action(60):add_precondition(world_property(100, false))
        end
        function bind(object) object:bind_object(binder(object)) end";

    fn game() -> (crate::Engine, Rc<RefCell<Vec<String>>>) {
        let (mut engine, log) = engine(&[
            ("configs/system.ltx", SYSTEM),
            ("configs/alife.ltx", "[alife]\n"),
            (
                "configs/script.ltx",
                "[common]\nclass_registrators = registrator.register\n",
            ),
            ("scripts/_g.script", GLOBALS),
            (
                "scripts/registrator.script",
                "function register(factory) factory:register('vector', '_G.se_stalker', 'AI_STL_S', 'script_stalker') end",
            ),
            ("scripts/logic.script", LOGIC),
        ]);
        engine.start();
        assert_eq!(engine.start_game(), Ok(()), "{:?}", log.borrow());
        let made = engine.lua().run_str("return alife():create('stalker', vector():set(3, 0, 4), 0, 0).id, alife():create('dog', vector():set(3, 0, 4), 0, 0).id").unwrap();
        assert_eq!(made, vec![Value::Number(1.0), Value::Number(2.0)]);
        engine
            .spawn_object(ObjectSpawn {
                id: 0,
                name: "actor".into(),
                section: "actor".into(),
                ..ObjectSpawn::default()
            })
            .unwrap();
        engine
            .spawn_object(ObjectSpawn {
                id: 1,
                name: "wolf".into(),
                section: "stalker".into(),
                ..ObjectSpawn::default()
            })
            .unwrap();
        engine
            .spawn_object(ObjectSpawn {
                id: 2,
                name: "rex".into(),
                section: "dog".into(),
                position: [0.0, 0.0, -10.0],
                ..ObjectSpawn::default()
            })
            .unwrap();
        (engine, log)
    }

    fn run(engine: &mut crate::Engine, code: &str) -> Vec<Value> {
        engine.lua().run_str(&format!("local npc = level.object_by_id(1) local manager = npc:motivation_action_manager() {code}")).unwrap()
    }

    fn numbers(values: Vec<Value>) -> Vec<f64> {
        values
            .into_iter()
            .map(|v| {
                if let Value::Number(n) = v {
                    n
                } else {
                    f64::NAN
                }
            })
            .collect()
    }

    fn took(engine: &mut crate::Engine) -> String {
        match &engine
            .lua()
            .run_str("local text = table.concat(logic.trace, '; ') logic.trace = {} return text")
            .unwrap()[0]
        {
            Value::Str(text) => text.clone(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_person_comes_in_with_the_engines_planner() {
        let (mut engine, _) = game();
        // A person has one, set up for it and not run yet. A monster and the actor have
        // none.
        let seen = run(
            &mut engine,
            "return manager.object:id(), manager:initialized(), manager:current_action_id(), level.object_by_id(2):motivation_action_manager(), level.object_by_id(0):motivation_action_manager()",
        );
        assert_eq!(
            seen,
            vec![
                Value::Number(1.0),
                Value::Bool(false),
                Value::Number(4294967295.0),
                Value::Nil,
                Value::Nil
            ]
        );
        // The engine's actions by the game's numbers, each the class luabind finds for
        // it. The death and ALife planners are `action_base` to the scripts and
        // planners when cast, and the combat planner is a `planner_action`.
        let seen = run(
            &mut engine,
            "local death, alife, combat, items = manager:action(87), manager:action(60), manager:action(89), manager:action(2)
             return manager:action(88), death.set_goal_world_state, cast_planner(death).set_goal_world_state ~= nil, cast_planner(death).add_precondition,
                 combat.set_goal_world_state ~= nil, combat.add_precondition ~= nil, cast_planner(combat) ~= nil, cast_planner(items),
                 manager:evaluator(0):evaluate(), manager:evaluator(4):evaluate(), alife.object:id()",
        );
        assert_eq!(
            seen,
            vec![
                Value::Nil,
                Value::Nil,
                Value::Bool(true),
                Value::Nil,
                Value::Bool(true),
                Value::Bool(true),
                Value::Bool(true),
                Value::Nil,
                Value::Bool(true),
                Value::Bool(false),
                Value::Number(1.0)
            ]
        );
    }

    #[test]
    fn the_engine_runs_a_persons_planner_after_its_binder() {
        let (mut engine, log) = game();
        // Alive and with nothing else to do: the ALife planner, and in it the zone's
        // puzzle (the person is in no smart terrain).
        engine.core().scheduled_update(1, 100);
        assert_eq!(
            numbers(run(
                &mut engine,
                "return manager:current_action_id(), cast_planner(manager:action(60)):current_action_id()"
            )),
            vec![60.0, 5.0]
        );
        assert_eq!(took(&mut engine), "");
        // The scripts' property comes true: their action runs, as long as it is.
        engine.lua().run_str("logic.wanted = true").unwrap();
        engine.core().scheduled_update(1, 100);
        engine.core().scheduled_update(1, 100);
        assert_eq!(took(&mut engine), "begin wolf; answer; answer");
        assert_eq!(
            numbers(run(
                &mut engine,
                "return manager:current_action_id(), cast_planner(manager:action(60)):current_action_id()"
            )),
            vec![200.0, 5.0]
        );
        engine.lua().run_str("logic.wanted = false").unwrap();
        engine.core().scheduled_update(1, 100);
        assert_eq!(took(&mut engine), "end");
        // Hostile monster enters line of sight: combat planner engages, then clears.
        engine
            .core()
            .find_object(2)
            .unwrap()
            .borrow_mut()
            .desc
            .position = [0.0, 0.0, 8.0];
        engine.core().scheduled_update(1, 100);
        assert_eq!(
            numbers(run(
                &mut engine,
                "return manager:current_action_id(), cast_planner(manager:action(89)):current_action_id()"
            )),
            vec![89.0, 0.0]
        );
        engine
            .core()
            .find_object(2)
            .unwrap()
            .borrow_mut()
            .desc
            .position = [0.0, 0.0, -10.0];
        engine.core().scheduled_update(1, 100);
        assert_eq!(
            numbers(run(&mut engine, "return manager:current_action_id()")),
            vec![60.0]
        );
        // Dead: the death planner, dying and then dead.
        engine.core().level_object_died(1, 0xFFFF);
        engine.core().scheduled_update(1, 100);
        assert_eq!(
            numbers(run(
                &mut engine,
                "return manager:current_action_id(), cast_planner(manager:action(87)):current_action_id()"
            )),
            vec![87.0, 1.0]
        );
        engine.core().scheduled_update(1, 100);
        assert_eq!(
            numbers(run(
                &mut engine,
                "return manager:current_action_id(), cast_planner(manager:action(87)):current_action_id()"
            )),
            vec![87.0, 0.0]
        );
        assert!(
            log.borrow().iter().all(|line| !line.contains("stopped")),
            "{:?}",
            log.borrow()
        );
    }

    #[test]
    fn a_scripts_error_stops_the_logic_and_the_planner_goes_with_its_person() {
        let (mut engine, log) = game();
        engine.lua().run_str("logic.wanted = 'error'").unwrap();
        engine.core().scheduled_update(1, 100);
        assert!(log.borrow().iter().any(|line| line.contains("The logic of wolf stopped:") && line.contains("no idea")), "{:?}", log.borrow());
        let npc = engine.core().find_object(1).unwrap();
        assert!(npc.borrow().planner_failed);
        // It isn't run again.
        engine.lua().run_str("logic.wanted = true").unwrap();
        engine.core().scheduled_update(1, 100);
        assert_eq!(took(&mut engine), "");
        // The person goes: what the scripts keep of its planner is empty, and the
        // scripts' evaluator and action are let go of.
        engine.lua().run_str("kept = level.object_by_id(1):motivation_action_manager() weak = setmetatable({ kept:action(200), kept:evaluator(100) }, { __mode = 'v' })").unwrap();
        engine.core().destroy_object(&npc);
        drop(npc);
        let seen = engine.lua().run_str("collectgarbage('collect') collectgarbage('collect') return kept:action(200), kept:evaluator(100), kept:action(87), kept.object, weak[1], weak[2]").unwrap();
        assert_eq!(seen, vec![Value::Nil; 6]);
    }
}
