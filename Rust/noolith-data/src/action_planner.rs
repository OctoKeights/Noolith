//! X-Ray's action planner, the GOAP planner that its people's AI and the
//! scripts' logic schemes run on. It is the port of
//! `Converter/NoolithData/src/ActionPlanner.cpp` (OpenXRay xrAICore's
//! `CProblemSolver`, `COperatorAbstract` and `CConditionState`, and xrGame's
//! `CActionPlanner`, `CActionBase`, `CPropertyEvaluator` and
//! `CPropertyStorage`).
//!
//! A world state is a set of properties (an id and a bool) sorted by id. The
//! planner's evaluators give the current value of each property, its actions
//! have preconditions and effects, and A* finds the cheapest chain of actions
//! from the world as it is to the goal. As in X-Ray, a property is evaluated
//! only when the search asks for it, the search's states keep only what differs
//! from the world as it is, and a plan is kept while every property it was made
//! from evaluates the same.
//!
//! Where the C++ has classes to derive from, this has traits:
//! [`PlannerEvaluator`] and [`ActionBehaviour`]. Where an evaluator or an
//! action of the C++ throws (a script's error), these give an `Err`, which
//! comes out of the planner's call the same way.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// The graph engine's limit for the problem solver (`CSolverBaseParameters`:
/// 8000 vertices visited).
const MAX_VISITED: usize = 8000;

/// `GraphEngineSpace::CWorldProperty`, ordered by id, then value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct WorldProperty {
    pub condition: u32,
    pub value: bool,
}

impl WorldProperty {
    pub fn new(condition: u32, value: bool) -> WorldProperty {
        WorldProperty { condition, value }
    }
}

/// `GraphEngineSpace::CWorldState` (`CConditionState`): properties sorted by
/// id, one per id.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct WorldState {
    properties: Vec<WorldProperty>,
}

impl WorldState {
    fn position(&self, condition: u32) -> Result<usize, usize> {
        self.properties
            .binary_search_by(|p| p.condition.cmp(&condition))
    }

    /// Adds the property, or sets its value when its id is there already.
    pub fn add(&mut self, property: WorldProperty) {
        match self.position(property.condition) {
            Ok(at) => self.properties[at].value = property.value,
            Err(at) => self.properties.insert(at, property),
        }
    }

    pub fn remove(&mut self, condition: u32) {
        if let Ok(at) = self.position(condition) {
            self.properties.remove(at);
        }
    }

    pub fn clear(&mut self) {
        self.properties.clear();
    }

    /// Returns the property with this id, if there is one.
    pub fn property(&self, condition: u32) -> Option<&WorldProperty> {
        self.position(condition).ok().map(|at| &self.properties[at])
    }

    /// Returns whether every property of `other` is here with the same value.
    pub fn includes(&self, other: &WorldState) -> bool {
        other.properties.iter().all(|p| {
            self.property(p.condition)
                .is_some_and(|mine| mine.value == p.value)
        })
    }

    pub fn properties(&self) -> &[WorldProperty] {
        &self.properties
    }

    pub fn is_empty(&self) -> bool {
        self.properties.is_empty()
    }
}

/// `CPropertyStorage`: values the actions set for the evaluators to read
/// (`property_storage`).
#[derive(Clone, Debug, Default)]
pub struct PropertyStorage {
    values: Vec<WorldProperty>,
}

impl PropertyStorage {
    pub fn set(&mut self, condition: u32, value: bool) {
        match self.values.iter_mut().find(|p| p.condition == condition) {
            Some(p) => p.value = value,
            None => self.values.push(WorldProperty::new(condition, value)),
        }
    }

    /// Returns the value set, or false if none was.
    pub fn get(&self, condition: u32) -> bool {
        self.values
            .iter()
            .find(|p| p.condition == condition)
            .is_some_and(|p| p.value)
    }

    pub fn has(&self, condition: u32) -> bool {
        self.values.iter().any(|p| p.condition == condition)
    }

    pub fn clear(&mut self) {
        self.values.clear();
    }
}

/// `CPropertyEvaluator`: the current value of a property.
pub trait PlannerEvaluator {
    fn evaluate(&mut self) -> Result<bool, String>;
}

/// What an action does (`CActionBase`'s virtual half): its cost, and what
/// happens while it is the plan's first.
pub trait ActionBehaviour {
    /// `CActionBase::weight`: the cost of the action in a plan, the weight set for
    /// it unless this says otherwise. X-Ray's minimum weight is worked out once,
    /// before an action has its preconditions and effects, so it's always 0 and
    /// leaves the weight as it's set.
    fn weight(&self, set: u16, _to: &WorldState, _from: &WorldState) -> u16 {
        set
    }
    fn initialize(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn execute(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn finalize(&mut self) -> Result<(), String> {
        Ok(())
    }
}

/// An action that does nothing.
struct NoBehaviour;

impl ActionBehaviour for NoBehaviour {}

/// `COperatorAbstract` with `CActionBase`'s weight: an action's preconditions
/// and effects, and what it does while it's the plan's first.
pub struct PlannerAction {
    conditions: WorldState,
    effects: WorldState,
    weight: u16,
    pub behaviour: Box<dyn ActionBehaviour>,
}

impl Default for PlannerAction {
    fn default() -> PlannerAction {
        PlannerAction::new(Box::new(NoBehaviour))
    }
}

impl PlannerAction {
    /// Makes an action with no preconditions or effects yet, of weight 1.
    pub fn new(behaviour: Box<dyn ActionBehaviour>) -> PlannerAction {
        PlannerAction {
            conditions: WorldState::default(),
            effects: WorldState::default(),
            weight: 1,
            behaviour,
        }
    }

    pub fn conditions(&self) -> &WorldState {
        &self.conditions
    }

    pub fn effects(&self) -> &WorldState {
        &self.effects
    }

    pub fn add_condition(&mut self, condition: WorldProperty) {
        self.conditions.add(condition);
    }

    pub fn remove_condition(&mut self, condition: u32) {
        self.conditions.remove(condition);
    }

    pub fn add_effect(&mut self, effect: WorldProperty) {
        self.effects.add(effect);
    }

    pub fn remove_effect(&mut self, effect: u32) {
        self.effects.remove(effect);
    }

    /// `CActionBase::weight`.
    pub fn weight(&self, to: &WorldState, from: &WorldState) -> u16 {
        self.behaviour.weight(self.weight, to, from)
    }

    /// `CActionBase::set_weight`.
    pub fn set_weight(&mut self, value: u16) {
        self.weight = value;
    }
}

/// Returns the world's value of a property, evaluated the first time a search
/// asks for it. A property no evaluator gives counts as false, and `missing`
/// hears of it.
fn world_value(
    current: &mut WorldState,
    evaluators: &mut BTreeMap<u32, Box<dyn PlannerEvaluator>>,
    missing: &mut Option<Box<dyn FnMut(u32)>>,
    condition: u32,
) -> Result<bool, String> {
    if let Some(known) = current.property(condition) {
        return Ok(known.value);
    }
    let value = match evaluators.get_mut(&condition) {
        Some(evaluator) => evaluator.evaluate()?,
        None => {
            if let Some(missing) = missing {
                missing(condition);
            }
            false
        }
    };
    current.add(WorldProperty::new(condition, value));
    Ok(value)
}

/// `CProblemSolver::estimate_edge_weight`: the goal's properties that the state
/// doesn't give as the goal wants them (one it says nothing of counts too).
fn estimate(target: &WorldState, state: &WorldState) -> u32 {
    target
        .properties()
        .iter()
        .filter(|p| {
            state
                .property(p.condition)
                .is_none_or(|mine| mine.value != p.value)
        })
        .count() as u32
}

/// What a search needs of an action: its id, its preconditions and its effects.
pub struct SearchAction<'a> {
    pub id: u32,
    pub conditions: &'a WorldState,
    pub effects: &'a WorldState,
}

/// A state the search has reached: the cheapest way there found so far.
struct SearchNode {
    state: WorldState,
    g: u32,
    parent: usize,
    action: u32,
    closed: bool,
}

/// The start's parent.
const NO_PARENT: usize = usize::MAX;

/// A state's value of a property: the world's where the state says nothing.
fn state_value(
    state: &WorldState,
    condition: u32,
    world: &mut dyn FnMut(u32) -> Result<bool, String>,
) -> Result<bool, String> {
    match state.property(condition) {
        Some(p) => Ok(p.value),
        None => world(condition),
    }
}

/// True when every property of `wanted` has its value in the state (or the
/// world, where the state says nothing). The properties are asked in order, up
/// to the first that doesn't.
fn holds(
    state: &WorldState,
    wanted: &WorldState,
    world: &mut dyn FnMut(u32) -> Result<bool, String>,
) -> Result<bool, String> {
    for p in wanted.properties() {
        if state_value(state, p.condition, world)? != p.value {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `COperatorAbstract::apply`: the effects on top of the state, keeping only
/// what differs from the world.
fn apply_effects(
    state: &WorldState,
    effects: &WorldState,
    world: &mut dyn FnMut(u32) -> Result<bool, String>,
) -> Result<WorldState, String> {
    let mut next = state.clone();
    for p in effects.properties() {
        if world(p.condition)? == p.value {
            next.remove(p.condition);
        } else {
            next.add(*p);
        }
    }
    Ok(next)
}

/// The search's nodes, the index of their states, and its open list.
struct Search {
    nodes: Vec<SearchNode>,
    index: BTreeMap<WorldState, usize>,
    /// (f, order, node), the lowest first. No two entries are alike, so the
    /// order they come out in does not depend on how the heap is kept.
    open: BinaryHeap<Reverse<(u32, usize, usize)>>,
    order: usize,
}

impl Search {
    /// A search from the world as it is (the empty state).
    fn new(target: &WorldState) -> Search {
        let mut search = Search {
            nodes: vec![SearchNode {
                state: WorldState::default(),
                g: 0,
                parent: NO_PARENT,
                action: ActionPlanner::NO_ACTION,
                closed: false,
            }],
            index: BTreeMap::new(),
            open: BinaryHeap::new(),
            order: 0,
        };
        search.index.insert(WorldState::default(), 0);
        search.push_open(estimate(target, &search.nodes[0].state), 0);
        search
    }

    fn push_open(&mut self, f: u32, node: usize) {
        self.open.push(Reverse((f, self.order, node)));
        self.order += 1;
    }

    /// Adds `next`, reached from node `from` by `action` at cost `g`, or the
    /// cheaper way to it if it's open and this way costs less.
    fn reach(&mut self, target: &WorldState, next: WorldState, g: u32, from: usize, action: u32) {
        match self.index.get(&next).copied() {
            None => {
                let added = self.nodes.len();
                let h = estimate(target, &next);
                self.index.insert(next.clone(), added);
                self.nodes.push(SearchNode {
                    state: next,
                    g,
                    parent: from,
                    action,
                    closed: false,
                });
                self.push_open(g + h, added);
            }
            Some(known) if !self.nodes[known].closed && g < self.nodes[known].g => {
                let node = &mut self.nodes[known];
                node.g = g;
                node.parent = from;
                node.action = action;
                let f = g + estimate(target, &node.state);
                self.push_open(f, known);
            }
            Some(_) => {}
        }
    }

    /// The actions from the start to node `n`, in order.
    fn path(&self, n: usize) -> Vec<u32> {
        let mut path = Vec::new();
        let mut i = n;
        while self.nodes[i].parent != NO_PARENT {
            path.push(self.nodes[i].action);
            i = self.nodes[i].parent;
        }
        path.reverse();
        path
    }
}

/// The graph engine's A* over world states (`CProblemSolver`'s search,
/// forwards), from the world as it is (the empty state) to one that reaches the
/// goal. Returns the actions' ids in order, or `None` if there is no plan.
///
/// `actions` are in the order of their ids. `world` gives the world's value of
/// a property (asked the first time a search needs it, by whoever keeps the
/// answers), and `weight` an action's cost between two states.
pub fn find_plan(
    actions: &[SearchAction],
    target: &WorldState,
    world: &mut dyn FnMut(u32) -> Result<bool, String>,
    weight: &mut dyn FnMut(u32, &WorldState, &WorldState) -> Result<u16, String>,
) -> Result<Option<Vec<u32>>, String> {
    let mut search = Search::new(target);
    let mut visited = 0usize;
    while let Some(Reverse((f, _, n))) = search.open.pop() {
        let node = &search.nodes[n];
        if node.closed || f != node.g + estimate(target, &node.state) {
            continue; // a stale entry
        }
        search.nodes[n].closed = true;
        if holds(&search.nodes[n].state, target, world)? {
            return Ok(Some(search.path(n)));
        }
        visited += 1;
        if visited > MAX_VISITED {
            return Ok(None);
        }
        for action in actions {
            // `COperatorAbstract::applicable`: every precondition holds.
            let state = &search.nodes[n].state;
            if !holds(state, action.conditions, world)? {
                continue;
            }
            let next = apply_effects(state, action.effects, world)?;
            let g = search.nodes[n].g + u32::from(weight(action.id, &next, state)?);
            search.reach(target, next, g, n, action.id);
        }
    }
    Ok(None)
}

/// `CActionPlanner` (searching forwards, as the scripts' and the people's
/// planners do) over `CProblemSolver`. It owns its actions and evaluators, and
/// one taken out is handed back to whoever asked.
pub struct ActionPlanner {
    pub storage: PropertyStorage,
    /// Told of a precondition or goal that names a property no evaluator gives (it
    /// counts as false).
    pub missing_evaluator: Option<Box<dyn FnMut(u32)>>,
    actions: BTreeMap<u32, PlannerAction>,
    evaluators: BTreeMap<u32, Box<dyn PlannerEvaluator>>,
    solution: Vec<u32>,
    target: WorldState,
    current: WorldState,
    current_action: u32,
    initialized: bool,
    actuality: bool,
    solution_changed: bool,
    failed: bool,
}

impl Default for ActionPlanner {
    fn default() -> ActionPlanner {
        ActionPlanner {
            storage: PropertyStorage::default(),
            missing_evaluator: None,
            actions: BTreeMap::new(),
            evaluators: BTreeMap::new(),
            solution: Vec::new(),
            target: WorldState::default(),
            current: WorldState::default(),
            current_action: ActionPlanner::NO_ACTION,
            initialized: false,
            actuality: false,
            solution_changed: false,
            failed: false,
        }
    }
}

impl ActionPlanner {
    pub const NO_ACTION: u32 = 0xFFFF_FFFF;

    pub fn new() -> ActionPlanner {
        ActionPlanner::default()
    }

    /// `CActionPlanner::setup` (without the object): no plan, no current action,
    /// and the storage empty. With `CProblemSolver::setup` and
    /// `CActionPlanner::setup`, the actions and evaluators stay.
    pub fn reset(&mut self) {
        self.target.clear();
        self.current.clear();
        self.solution.clear();
        self.solution_changed = false;
        self.actuality = true;
        self.failed = false;
        self.current_action = ActionPlanner::NO_ACTION;
        self.storage.clear();
        self.initialized = false;
    }

    /// Adds an action. If the id is taken, nothing is added and the action comes
    /// back.
    pub fn add_action(&mut self, id: u32, action: PlannerAction) -> Result<(), PlannerAction> {
        if self.actions.contains_key(&id) {
            return Err(action);
        }
        self.actions.insert(id, action);
        self.actuality = false;
        Ok(())
    }

    /// Takes an action out. It is the caller's to drop or keep.
    pub fn remove_action(&mut self, id: u32) -> Option<PlannerAction> {
        let action = self.actions.remove(&id)?;
        self.actuality = false;
        Some(action)
    }

    pub fn action(&self, id: u32) -> Option<&PlannerAction> {
        self.actions.get(&id)
    }

    pub fn action_mut(&mut self, id: u32) -> Option<&mut PlannerAction> {
        self.actions.get_mut(&id)
    }

    /// Adds an evaluator. If the id is taken, nothing is added and the evaluator
    /// comes back.
    pub fn add_evaluator(
        &mut self,
        id: u32,
        evaluator: Box<dyn PlannerEvaluator>,
    ) -> Result<(), Box<dyn PlannerEvaluator>> {
        if self.evaluators.contains_key(&id) {
            return Err(evaluator);
        }
        self.evaluators.insert(id, evaluator);
        Ok(())
    }

    pub fn remove_evaluator(&mut self, id: u32) -> Option<Box<dyn PlannerEvaluator>> {
        let evaluator = self.evaluators.remove(&id)?;
        self.actuality = false;
        Some(evaluator)
    }

    pub fn has_evaluator(&self, id: u32) -> bool {
        self.evaluators.contains_key(&id)
    }

    pub fn evaluator_mut(&mut self, id: u32) -> Option<&mut (dyn PlannerEvaluator + 'static)> {
        self.evaluators
            .get_mut(&id)
            .map(|evaluator| evaluator.as_mut())
    }

    /// Removes every action and evaluator (`CProblemSolver::clear`: the last ones
    /// first).
    pub fn clear(&mut self) {
        while let Some((&id, _)) = self.actions.last_key_value() {
            self.remove_action(id);
        }
        while let Some((&id, _)) = self.evaluators.last_key_value() {
            self.remove_evaluator(id);
        }
    }

    pub fn current_action_id(&self) -> u32 {
        self.current_action
    }

    pub fn current_action(&self) -> Option<&PlannerAction> {
        self.action(self.current_action)
    }

    pub fn initialized(&self) -> bool {
        self.initialized
    }

    /// `set_goal_world_state`: the plan is made again when the goal changes.
    pub fn set_target(&mut self, state: &WorldState) {
        self.actuality = self.actuality && self.target == *state;
        self.target = state.clone();
    }

    pub fn target(&self) -> &WorldState {
        &self.target
    }

    /// Returns the properties evaluated for the last plan, as they were then.
    pub fn current(&self) -> &WorldState {
        &self.current
    }

    /// Returns whether the plan still holds: nothing changed, and every property it
    /// was made from evaluates the same.
    pub fn actual(&mut self) -> Result<bool, String> {
        if !self.actuality {
            return Ok(false);
        }
        for p in self.current.properties() {
            let Some(evaluator) = self.evaluators.get_mut(&p.condition) else {
                return Ok(false);
            };
            if evaluator.evaluate()? != p.value {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Returns the plan: action ids, with the first one running.
    pub fn solution(&self) -> &[u32] {
        &self.solution
    }

    /// Returns whether the last search found no plan (the one before is kept).
    pub fn failed(&self) -> bool {
        self.failed
    }

    pub fn solution_changed(&self) -> bool {
        self.solution_changed
    }

    pub fn actions(&self) -> &BTreeMap<u32, PlannerAction> {
        &self.actions
    }

    /// Returns the ids that have an evaluator.
    pub fn evaluator_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.evaluators.keys().copied()
    }

    /// Searches for a plan from the world as it is to the goal (`find_plan`), and
    /// keeps the plan when one is found.
    fn search(&mut self) -> Result<bool, String> {
        let ActionPlanner {
            actions,
            evaluators,
            missing_evaluator,
            target,
            current,
            solution,
            ..
        } = self;
        let list: Vec<SearchAction> = actions
            .iter()
            .map(|(&id, action)| SearchAction {
                id,
                conditions: action.conditions(),
                effects: action.effects(),
            })
            .collect();
        let mut world =
            |condition: u32| world_value(current, evaluators, missing_evaluator, condition);
        let mut weight = |id: u32, to: &WorldState, from: &WorldState| {
            Ok(actions.get(&id).map_or(0, |action| action.weight(to, from)))
        };
        match find_plan(&list, target, &mut world, &mut weight)? {
            Some(path) => {
                *solution = path;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// `CProblemSolver::solve`: a new plan, only when the old one doesn't hold any
    /// more.
    fn solve(&mut self) -> Result<(), String> {
        self.solution_changed = false;
        if self.actual()? {
            return Ok(());
        }
        self.actuality = true;
        self.solution_changed = true;
        self.current.clear();
        match self.search() {
            Ok(found) => {
                self.failed = !found;
                Ok(())
            }
            Err(error) => {
                self.actuality = false; // an evaluator failed: plan again next time
                Err(error)
            }
        }
    }

    /// `CActionPlanner::update`: plans again unless the plan is still good, then
    /// runs the plan's first action. When the action changed, the one before it is
    /// finalized and this one initialized, then it is executed.
    pub fn update(&mut self) -> Result<(), String> {
        self.solve()?;
        let Some(&first) = self.solution.first() else {
            return Ok(());
        };
        if !self.actions.contains_key(&first) {
            return Ok(());
        }
        if !self.initialized || self.current_action != first {
            if self.initialized
                && let Some(before) = self.actions.get_mut(&self.current_action)
            {
                before.behaviour.finalize()?;
            }
            self.initialized = true;
            self.current_action = first;
            if let Some(action) = self.actions.get_mut(&first) {
                action.behaviour.initialize()?;
            }
        }
        match self.actions.get_mut(&first) {
            Some(action) => action.behaviour.execute(),
            None => Ok(()),
        }
    }

    /// Runs the current action's `finalize`. The planner starts again on its next
    /// update.
    pub fn finalize(&mut self) -> Result<(), String> {
        if self.initialized
            && let Some(action) = self.actions.get_mut(&self.current_action)
        {
            action.behaviour.finalize()?;
        }
        self.initialized = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    struct Flag {
        value: Rc<Cell<bool>>,
        calls: Rc<Cell<i32>>,
    }

    impl PlannerEvaluator for Flag {
        fn evaluate(&mut self) -> Result<bool, String> {
            self.calls.set(self.calls.get() + 1);
            Ok(self.value.get())
        }
    }

    struct Step {
        log: Rc<RefCell<String>>,
        name: char,
    }

    impl ActionBehaviour for Step {
        fn initialize(&mut self) -> Result<(), String> {
            self.log.borrow_mut().push_str(&format!("+{}", self.name));
            Ok(())
        }
        fn execute(&mut self) -> Result<(), String> {
            self.log.borrow_mut().push(self.name);
            Ok(())
        }
        fn finalize(&mut self) -> Result<(), String> {
            self.log.borrow_mut().push_str(&format!("-{}", self.name));
            Ok(())
        }
    }

    #[test]
    fn planner() {
        const HAS_WEAPON: u32 = 1;
        const LOADED: u32 = 2;
        const ENEMY_DEAD: u32 = 3;
        const MISSING: u32 = 9;
        let (has_weapon, loaded, enemy_dead) = (
            Rc::new(Cell::new(false)),
            Rc::new(Cell::new(false)),
            Rc::new(Cell::new(false)),
        );
        let calls = Rc::new(Cell::new(0));
        let log = Rc::new(RefCell::new(String::new()));
        let make = |name: char, conditions: &[(u32, bool)], effects: &[(u32, bool)]| {
            let mut step = PlannerAction::new(Box::new(Step {
                log: log.clone(),
                name,
            }));
            for &(condition, value) in conditions {
                step.add_condition(WorldProperty::new(condition, value));
            }
            for &(effect, value) in effects {
                step.add_effect(WorldProperty::new(effect, value));
            }
            step
        };

        let mut planner = ActionPlanner::new();
        planner.reset();
        for (id, value) in [
            (HAS_WEAPON, &has_weapon),
            (LOADED, &loaded),
            (ENEMY_DEAD, &enemy_dead),
        ] {
            assert!(
                planner
                    .add_evaluator(
                        id,
                        Box::new(Flag {
                            value: value.clone(),
                            calls: calls.clone()
                        })
                    )
                    .is_ok()
            );
        }
        assert!(
            planner
                .add_action(
                    'p' as u32,
                    make('p', &[(HAS_WEAPON, false)], &[(HAS_WEAPON, true)])
                )
                .is_ok()
        );
        assert!(
            planner
                .add_action(
                    'r' as u32,
                    make(
                        'r',
                        &[(HAS_WEAPON, true), (LOADED, false)],
                        &[(LOADED, true)]
                    )
                )
                .is_ok()
        );
        assert!(
            planner
                .add_action(
                    's' as u32,
                    make(
                        's',
                        &[(HAS_WEAPON, true), (LOADED, true)],
                        &[(ENEMY_DEAD, true)]
                    )
                )
                .is_ok()
        );
        // An action's id is taken once.
        assert!(planner.add_action('s' as u32, make('x', &[], &[])).is_err());
        let mut goal = WorldState::default();
        goal.add(WorldProperty::new(ENEMY_DEAD, true));
        planner.set_target(&goal);

        // Pick up, reload and shoot, with the first action initialized and executed.
        planner.update().unwrap();
        assert_eq!(planner.solution(), ['p' as u32, 'r' as u32, 's' as u32]);
        assert!(*log.borrow() == "+pp" && planner.current_action_id() == 'p' as u32);
        // The plan holds while nothing changes, and only what it planned from is
        // evaluated again.
        let before = calls.get();
        planner.update().unwrap();
        assert!(!planner.solution_changed() && *log.borrow() == "+ppp");
        assert_eq!(
            (calls.get() - before) as usize,
            planner.current().properties().len()
        );

        // A property changed, so there is a new plan: the old action finalized, and the
        // new one initialized.
        has_weapon.set(true);
        planner.update().unwrap();
        assert!(planner.solution_changed() && planner.solution() == ['r' as u32, 's' as u32]);
        assert_eq!(*log.borrow(), "+ppp-p+rr");

        // A shortcut costs its weight: the cheaper way (2 against 5), then the only way
        // left.
        let mut knife = make('k', &[], &[(ENEMY_DEAD, true)]);
        knife.set_weight(5);
        assert!(planner.add_action('k' as u32, knife).is_ok());
        planner.update().unwrap();
        assert_eq!(planner.solution(), ['r' as u32, 's' as u32]);
        planner.action_mut('k' as u32).unwrap().set_weight(1);
        assert!(planner.remove_action('r' as u32).is_some());
        planner.update().unwrap();
        assert_eq!(planner.solution(), ['k' as u32]);

        // Nothing to do when the goal holds.
        enemy_dead.set(true);
        planner.update().unwrap();
        assert!(planner.solution().is_empty() && !planner.failed());

        // No plan for a property nothing gives.
        let mut impossible = WorldState::default();
        impossible.add(WorldProperty::new(MISSING, true));
        planner.set_target(&impossible);
        planner.update().unwrap();
        assert!(planner.failed());
    }

    #[test]
    fn states_and_storage() {
        // Sorted, one per id.
        let (mut a, mut b) = (WorldState::default(), WorldState::default());
        a.add(WorldProperty::new(2, true));
        a.add(WorldProperty::new(1, false));
        a.add(WorldProperty::new(2, false));
        b.add(WorldProperty::new(1, false));
        assert_eq!(
            a.properties(),
            [WorldProperty::new(1, false), WorldProperty::new(2, false)]
        );
        assert!(a.includes(&b) && !b.includes(&a) && a.property(7).is_none());
        let mut storage = PropertyStorage::default();
        storage.set(4, true);
        storage.set(4, false);
        assert!(storage.has(4) && !storage.get(4) && !storage.has(5));
    }
}
