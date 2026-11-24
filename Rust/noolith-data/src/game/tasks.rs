//! X-Ray's tasks. The port of `Converter/NoolithData/src/Game/Tasks.cpp`
//! (OpenXRay xrGame: `SGameTaskObjective`, `CGameTask` and `CGameTaskManager`).
//!
//! It has a task with its title, description, icon, map location and
//! objectives, the conditions that complete or fail it (info portions and
//! script functions), and what its completion or failure does; and the tasks
//! the actor has, the active one of each type, and their update each frame.
//! Tasks come from gameplay\game_tasks.xml by id (Shadow of Chernobyl, Clear
//! Sky), or are built by the scripts (all three games). What the game and its
//! scripts answer comes through [`TaskHost`].
//!
//! Where the C++ differs in shape:
//! - A task is shared as a [`TaskRef`] (`Rc<RefCell<GameTask>>`), as the C++'s
//!   `shared_ptr<GameTask>` is between the manager and the scripts. The C++
//!   `GameTask` is a `TaskObjective` (the root), and its objectives point back
//!   at it. Here the task has its own objective as `root`, an objective has no
//!   way back, and what an objective does that needs its task is a function of
//!   the task and the objective's place in it (0 for the task itself, n for its
//!   nth objective, as `GameTask::objective` counts).
//! - The manager is handed the host at each call, where the C++ keeps a
//!   reference to it. No task is borrowed while the host is called, so a host
//!   may look at or change the task it is told about.
//! - The states and types are numbers with names, since the scripts set any
//!   number as a type.

use crate::cpp::{f64_to_i32, f64_to_u32};
use crate::json::{Json, json_escape, parse_json};
use crate::text::{atof, format_g, strtol};
use crate::ui::xml::{XmlNode, XmlReader};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// `ETaskState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskState(pub u32);

impl TaskState {
    pub const FAIL: TaskState = TaskState(0);
    pub const IN_PROGRESS: TaskState = TaskState(1);
    pub const COMPLETED: TaskState = TaskState(2);
    pub const DUMMY: TaskState = TaskState(0xFFFF);
}

/// `ETaskType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskType(pub u32);

impl TaskType {
    pub const STORYLINE: TaskType = TaskType(0);
    pub const ADDITIONAL: TaskType = TaskType(1);
    pub const INSIGNIFICANT: TaskType = TaskType(2);
    pub const COUNT: u32 = 3;
    pub const DUMMY: TaskType = TaskType(0xFFFF);
}

/// The task itself.
pub const ROOT_OBJECTIVE: u16 = 0;
pub const NO_TASK_OBJECT: u16 = 0xFFFF;

pub type TaskRef = Rc<RefCell<GameTask>>;

/// Reads a file relative to the configs folder, such as
/// "gameplay/game_tasks.xml".
pub type ReadConfig<'a> = dyn Fn(&str) -> Option<String> + 'a;

/// What the tasks ask of the game and its scripts.
pub trait TaskHost {
    /// `Level().GetGameTime()`: the game time in milliseconds.
    fn game_time(&mut self) -> u64;
    /// Returns whether the actor has an info portion.
    fn has_info(&mut self, info: &str) -> bool;
    fn give_info(&mut self, info: &str);
    /// A condition `function(task id, objective idx)`. One that can't be found doesn't hold.
    fn check(&mut self, function: &str, task_id: &str, objective_idx: u16) -> bool;
    /// A `function(task id, objective idx)` run as the task completes or fails.
    fn call(&mut self, function: &str, task_id: &str, objective_idx: u16);
    /// `CMapManager::AddMapLocation` for a task (kept across saves), and its
    /// removal.
    fn add_map_location(&mut self, kind: &str, object_id: u16, hint: &str, task_id: &str);
    fn remove_map_location(&mut self, kind: &str, object_id: u16);
    /// The actor's task callback: (task, objective, state) for a task with
    /// objectives of its own (objective `Some(0)`, the task itself) or one of those
    /// objectives (its place in the task), and (task, state) with objective `None`
    /// for a task without.
    fn state_changed(&mut self, task: &TaskRef, objective: Option<u16>, state: TaskState);
    /// Returns the object a story id's name stands for (the scripts' `story_ids`
    /// table), or `NO_TASK_OBJECT` if there is none.
    fn story_object(&mut self, story_name: &str) -> u16;
    fn error(&mut self, _message: &str) {}
}

/// `SGameTaskObjective`: a task's objective. The task itself is its own first
/// one (the root).
#[derive(Clone, Debug, PartialEq)]
pub struct TaskObjective {
    pub idx: u16,
    pub state: TaskState,
    pub kind: TaskType,
    pub title: String,
    pub description: String,
    pub article_id: String,
    pub article_key: String,
    pub icon_texture: String,
    /// x, y, width and height on the icon texture, or all 0 for the texture's own.
    pub icon_rect: [f32; 4],
    pub map_hint: String,
    pub map_location: String,
    pub map_object_id: u16,
    pub def_location_enabled: bool,
    /// True when its map location is on the map (`m_linked_map_location`).
    pub on_map: bool,
    pub receive_time: u64,
    pub finish_time: u64,
    pub time_to_complete: u64,
    pub timer_finish: u64,
    pub complete_infos: Vec<String>,
    pub fail_infos: Vec<String>,
    pub infos_on_complete: Vec<String>,
    pub infos_on_fail: Vec<String>,
    pub complete_functions: Vec<String>,
    pub fail_functions: Vec<String>,
    pub functions_on_complete: Vec<String>,
    pub functions_on_fail: Vec<String>,
}

impl Default for TaskObjective {
    fn default() -> TaskObjective {
        TaskObjective::new(i32::from(ROOT_OBJECTIVE))
    }
}

/// `CheckInfo`: there are some, and the actor knows them all.
fn knows_all(host: &mut dyn TaskHost, infos: &[String]) -> bool {
    let mut result = false;
    for info in infos {
        result = host.has_info(info);
        if !result {
            break;
        }
    }
    result
}

/// `CheckFunctions`: there are some, and they all hold.
fn all_hold(
    host: &mut dyn TaskHost,
    functions: &[String],
    task_id: &str,
    objective_idx: u16,
) -> bool {
    let mut result = false;
    for function in functions {
        result = !function.is_empty() && host.check(function, task_id, objective_idx);
        if !result {
            break;
        }
    }
    result
}

fn type_index(kind: TaskType) -> usize {
    if kind.0 < TaskType::COUNT {
        kind.0 as usize
    } else {
        0
    }
}

impl TaskObjective {
    pub fn new(idx: i32) -> TaskObjective {
        TaskObjective {
            idx: idx as u16,
            state: TaskState::DUMMY,
            kind: TaskType::DUMMY,
            title: String::new(),
            description: String::new(),
            article_id: String::new(),
            article_key: String::new(),
            icon_texture: String::new(),
            icon_rect: [0.0; 4],
            map_hint: String::new(),
            map_location: String::new(),
            map_object_id: 0,
            def_location_enabled: false,
            on_map: false,
            receive_time: 0,
            finish_time: 0,
            time_to_complete: 0,
            timer_finish: 0,
            complete_infos: Vec::new(),
            fail_infos: Vec::new(),
            infos_on_complete: Vec::new(),
            infos_on_fail: Vec::new(),
            complete_functions: Vec::new(),
            fail_functions: Vec::new(),
            functions_on_complete: Vec::new(),
            functions_on_fail: Vec::new(),
        }
    }

    /// Returns what its conditions say now: failed, completed, or the state it has.
    /// `task_id` is its task's id (empty for an objective of no task).
    pub fn update_state(&self, host: &mut dyn TaskHost, task_id: &str) -> TaskState {
        // A task with a time limit fails when it runs out.
        if self.idx == ROOT_OBJECTIVE
            && self.receive_time != self.time_to_complete
            && host.game_time() > self.time_to_complete
        {
            return TaskState::FAIL;
        }
        if knows_all(host, &self.fail_infos)
            || all_hold(host, &self.fail_functions, task_id, self.idx)
        {
            return TaskState::FAIL;
        }
        if knows_all(host, &self.complete_infos)
            || all_hold(host, &self.complete_functions, task_id, self.idx)
        {
            return TaskState::COMPLETED;
        }
        self.state
    }
}

/// `CGameTask`.
#[derive(Clone, Debug, PartialEq)]
pub struct GameTask {
    /// The task as its own first objective (what the C++ task is by inheritance).
    pub root: TaskObjective,
    pub id: String,
    pub priority: u32,
    pub read: bool,
    pub from_xml: bool,
    objectives: Vec<TaskObjective>,
    active_objective: u16,
}

impl Default for GameTask {
    fn default() -> GameTask {
        GameTask::new()
    }
}

impl GameTask {
    pub fn new() -> GameTask {
        GameTask {
            root: TaskObjective::new(i32::from(ROOT_OBJECTIVE)),
            id: String::new(),
            priority: 0,
            read: false,
            from_xml: false,
            objectives: Vec::new(),
            active_objective: ROOT_OBJECTIVE,
        }
    }

    /// Makes a new task, shared as the manager and the scripts hold it.
    pub fn new_ref() -> TaskRef {
        Rc::new(RefCell::new(GameTask::new()))
    }

    /// Returns the place `objective_idx` stands for: 0 (the task itself) for the
    /// root, and for any number past the last objective.
    fn place(&self, objective_idx: u16) -> u16 {
        if objective_idx == ROOT_OBJECTIVE || usize::from(objective_idx) > self.objectives.len() {
            ROOT_OBJECTIVE
        } else {
            objective_idx
        }
    }

    pub fn objective(&self, objective_idx: u16) -> &TaskObjective {
        match self.place(objective_idx) {
            ROOT_OBJECTIVE => &self.root,
            place => &self.objectives[usize::from(place) - 1],
        }
    }

    pub fn objective_mut(&mut self, objective_idx: u16) -> &mut TaskObjective {
        match self.place(objective_idx) {
            ROOT_OBJECTIVE => &mut self.root,
            place => &mut self.objectives[usize::from(place) - 1],
        }
    }

    /// Returns the objectives, with the task itself counted as the first unless
    /// `without_root`.
    pub fn objective_count(&self, without_root: bool) -> u16 {
        (self.objectives.len() + usize::from(!without_root)) as u16
    }

    pub fn active_objective(&self) -> u16 {
        self.active_objective
    }

    pub fn set_active_objective(&mut self, objective_idx: u16) {
        self.active_objective = if objective_idx == ROOT_OBJECTIVE && !self.objectives.is_empty() {
            1
        } else {
            objective_idx
        };
    }

    pub fn has_objective_in_progress(&self) -> bool {
        self.objectives
            .iter()
            .any(|objective| objective.state == TaskState::IN_PROGRESS)
    }

    /// Returns the objective whose map location the task points at: the active
    /// one's.
    pub fn linked_objective(&self) -> &TaskObjective {
        self.objective(self.active_objective)
    }

    /// `add_objective`: a copy of it, as the task's next objective.
    pub fn add_objective(&mut self, objective: &TaskObjective) {
        self.objectives.push(objective.clone());
    }

    /// Returns the sub-objectives after the root objective, for saving.
    pub fn objectives_slice(&self) -> &[TaskObjective] {
        &self.objectives
    }

    /// Restores the sub-objectives and active objective index from a saved game.
    pub fn set_objectives_from_save(&mut self, objectives: Vec<TaskObjective>, active: u16) {
        self.objectives = objectives;
        self.active_objective = active;
    }

    /// `TaskObjective::ChangeStateCallback`: the actor's task callback for the
    /// objective.
    pub fn change_state_callback(task: &TaskRef, objective_idx: u16, host: &mut dyn TaskHost) {
        let (place, state) = {
            let t = task.borrow();
            let place = t.place(objective_idx);
            (place, t.objective(place).state)
        };
        if place == ROOT_OBJECTIVE {
            GameTask::change_task_state_callback(task, host);
        } else {
            host.state_changed(task, Some(place), state);
        }
    }

    pub fn change_task_state_callback(task: &TaskRef, host: &mut dyn TaskHost) {
        let (objective, state) = {
            let t = task.borrow();
            (
                if t.objectives.is_empty() && !t.from_xml {
                    None
                } else {
                    Some(ROOT_OBJECTIVE)
                },
                t.root.state,
            )
        };
        host.state_changed(task, objective, state);
    }

    /// `TaskObjective::SetTaskState`: completing or failing takes its map location
    /// off, gives its info portions and calls its functions.
    pub fn set_task_state(
        task: &TaskRef,
        objective_idx: u16,
        host: &mut dyn TaskHost,
        new_state: TaskState,
    ) {
        let place = task.borrow().place(objective_idx);
        task.borrow_mut().objective_mut(place).state = new_state;
        if new_state == TaskState::FAIL || new_state == TaskState::COMPLETED {
            GameTask::remove_map_locations(task, place, host, false);
            let time = host.game_time();
            // Copies, as what they do may well change the task.
            let (task_id, infos, functions) = {
                let mut t = task.borrow_mut();
                let task_id = t.id.clone();
                let objective = t.objective_mut(place);
                objective.finish_time = time;
                if objective.state == TaskState::FAIL {
                    (
                        task_id,
                        objective.infos_on_fail.clone(),
                        objective.functions_on_fail.clone(),
                    )
                } else {
                    (
                        task_id,
                        objective.infos_on_complete.clone(),
                        objective.functions_on_complete.clone(),
                    )
                }
            };
            for info in &infos {
                host.give_info(info);
            }
            for function in functions.iter().filter(|function| !function.is_empty()) {
                host.call(function, &task_id, place);
            }
        }
        GameTask::change_state_callback(task, place, host);
    }

    /// `TaskObjective::CreateMapLocation`.
    pub fn create_map_location(
        task: &TaskRef,
        objective_idx: u16,
        host: &mut dyn TaskHost,
        on_load: bool,
    ) {
        let (place, location, object_id, hint, task_id) = {
            let t = task.borrow();
            let place = t.place(objective_idx);
            let objective = t.objective(place);
            (
                place,
                objective.map_location.clone(),
                objective.map_object_id,
                objective.map_hint.clone(),
                t.id.clone(),
            )
        };
        if object_id == NO_TASK_OBJECT || location.is_empty() {
            return;
        }
        if !on_load {
            host.add_map_location(&location, object_id, &hint, &task_id);
        }
        task.borrow_mut().objective_mut(place).on_map = true;
    }

    /// `TaskObjective::RemoveMapLocations`.
    pub fn remove_map_locations(
        task: &TaskRef,
        objective_idx: u16,
        host: &mut dyn TaskHost,
        notify: bool,
    ) {
        let (place, on_map, location, object_id) = {
            let t = task.borrow();
            let place = t.place(objective_idx);
            let objective = t.objective(place);
            (
                place,
                objective.on_map,
                objective.map_location.clone(),
                objective.map_object_id,
            )
        };
        if on_map && !notify {
            host.remove_map_location(&location, object_id);
        }
        let mut t = task.borrow_mut();
        let objective = t.objective_mut(place);
        objective.map_location.clear();
        objective.on_map = false;
        objective.map_object_id = NO_TASK_OBJECT;
    }

    /// `TaskObjective::ChangeMapLocation`.
    pub fn change_map_location(
        task: &TaskRef,
        objective_idx: u16,
        host: &mut dyn TaskHost,
        new_location: &str,
        new_object_id: u16,
    ) {
        let place = task.borrow().place(objective_idx);
        GameTask::remove_map_locations(task, place, host, false);
        {
            let mut t = task.borrow_mut();
            let objective = t.objective_mut(place);
            objective.map_location = new_location.to_string();
            objective.map_object_id = new_object_id;
            objective.state = TaskState::IN_PROGRESS;
        }
        GameTask::create_map_location(task, place, host, false);
    }

    /// Sets the objective's state. The task's own state also goes to its objectives
    /// still in progress.
    pub fn set_objective_state(
        task: &TaskRef,
        host: &mut dyn TaskHost,
        new_state: TaskState,
        objective_idx: u16,
    ) {
        GameTask::set_task_state(task, objective_idx, host, new_state);
        if objective_idx == ROOT_OBJECTIVE {
            // By index, as the callbacks may add objectives.
            let mut i = 0;
            loop {
                let in_progress = {
                    let t = task.borrow();
                    match t.objectives.get(i) {
                        Some(objective) => objective.state == TaskState::IN_PROGRESS,
                        None => break,
                    }
                };
                if in_progress {
                    GameTask::set_task_state(task, (i + 1) as u16, host, new_state);
                }
                i += 1;
            }
        }
    }

    /// The actor receives it: in progress with its objectives, and its map location
    /// made.
    pub fn on_arrived(task: &TaskRef, host: &mut dyn TaskHost) {
        {
            let mut t = task.borrow_mut();
            t.set_active_objective(ROOT_OBJECTIVE);
            t.root.state = TaskState::IN_PROGRESS;
            if t.root.kind == TaskType::DUMMY {
                t.root.kind = TaskType::STORYLINE;
            }
            for objective in &mut t.objectives {
                objective.state = TaskState::IN_PROGRESS;
                if objective.kind == TaskType::DUMMY {
                    objective.kind = TaskType::STORYLINE;
                }
            }
            t.read = false;
        }
        GameTask::create_map_location(task, ROOT_OBJECTIVE, host, false);
        // Shadow of Chernobyl's objectives have map locations of their own, shown
        // unless hidden.
        let mut i = 0;
        loop {
            let enabled = match task.borrow().objectives.get(i) {
                Some(objective) => objective.def_location_enabled,
                None => break,
            };
            if enabled {
                GameTask::create_map_location(task, (i + 1) as u16, host, false);
            }
            i += 1;
        }
    }
}

fn child_text(node: &XmlNode, name: &str) -> String {
    node.child(name, 0)
        .map_or_else(String::new, |child| child.text.clone())
}

fn sequence(node: &XmlNode, name: &str) -> Vec<String> {
    node.children
        .iter()
        .filter(|child| child.name == name)
        .map(|child| child.text.clone())
        .collect()
}

fn attribute_float(node: &XmlNode, name: &str) -> f32 {
    node.attribute(name).map_or(0.0, |a| atof(a) as f32)
}

/// `CGameTaskManager`: the actor's tasks.
///
/// What a task's functions do (the host's `check`, `call` and `state_changed`:
/// the game's scripts) comes back to the manager that is asking them, as a task
/// completed gives the next one. So the manager is used through `&self`, with
/// its parts behind cells that nothing holds while the host is asked.
#[derive(Debug)]
pub struct TaskManager {
    definitions: RefCell<Option<XmlReader>>,
    /// A task's id to its node among the root's children.
    definition_nodes: RefCell<BTreeMap<String, usize>>,
    tasks: RefCell<Vec<TaskRef>>,
    active_task_id: RefCell<[String; 3]>,
    multiple_tasks: Cell<bool>,
    changed: Cell<bool>,
    pda_changed: Cell<bool>,
}

impl Default for TaskManager {
    fn default() -> TaskManager {
        TaskManager::new()
    }
}

fn same_task(a: &Option<TaskRef>, b: &TaskRef) -> bool {
    a.as_ref().is_some_and(|a| Rc::ptr_eq(a, b))
}

impl TaskManager {
    pub fn new() -> TaskManager {
        TaskManager {
            definitions: RefCell::new(None),
            definition_nodes: RefCell::new(BTreeMap::new()),
            tasks: RefCell::new(Vec::new()),
            active_task_id: RefCell::default(),
            multiple_tasks: Cell::new(false),
            changed: Cell::new(true),
            pda_changed: Cell::new(false),
        }
    }

    /// Reads gameplay\game_tasks.xml (`read` reads a file relative to the configs
    /// folder). Returns false if the game has none.
    pub fn load_definitions(&self, read: &ReadConfig) -> bool {
        let mut nodes = BTreeMap::new();
        let mut definitions = XmlReader::new();
        let xml_read = |path: &str| read(path.strip_prefix("configs/").unwrap_or(path));
        if !definitions.load(&xml_read, "gameplay", "game_tasks", false) {
            self.definition_nodes.borrow_mut().clear();
            *self.definitions.borrow_mut() = None;
            return false;
        }
        if let Some(root) = definitions.root() {
            for (index, node) in root.children.iter().enumerate() {
                if node.name == "game_task"
                    && let Some(id) = node.attribute("id")
                {
                    // The first with an id.
                    nodes.entry(id.to_string()).or_insert(index);
                }
            }
        }
        let any = !nodes.is_empty();
        *self.definition_nodes.borrow_mut() = nodes;
        *self.definitions.borrow_mut() = Some(definitions);
        any
    }

    pub fn has_definition(&self, id: &str) -> bool {
        self.definition_nodes.borrow().contains_key(id)
    }

    pub fn definition_ids(&self) -> Vec<String> {
        self.definition_nodes.borrow().keys().cloned().collect()
    }

    /// `CGameTask::Load`: fills the task from its definition. Returns false if
    /// there is none.
    pub fn load_task(&self, host: &mut dyn TaskHost, task: &mut GameTask, id: &str) -> bool {
        task.id = id.to_string();
        // A copy of its node, as the host is asked while it is read.
        let index = self.definition_nodes.borrow().get(id).copied();
        let node = index.and_then(|index| {
            self.definitions
                .borrow()
                .as_ref()
                .and_then(|definitions| definitions.root())
                .and_then(|root| root.children.get(index))
                .cloned()
        });
        let Some(node) = &node else {
            host.error(&format!("there is no game task {id}"));
            return false;
        };
        task.from_xml = true;
        task.root.title = child_text(node, "title");
        task.priority = node
            .attribute("prio")
            .map_or(0xFFFF_FFFF, |prio| strtol(prio).0 as u32);

        for (number, o) in (0..).zip(
            node.children
                .iter()
                .filter(|child| child.name == "objective"),
        ) {
            let mut made = TaskObjective::new(number);
            let objective = if number == 0 {
                &mut task.root
            } else {
                &mut made
            };
            objective.description = child_text(o, "text");
            let article = child_text(o, "article");
            if !article.is_empty() {
                objective.article_id = article;
            }
            if let Some(key) = o.attribute("key") {
                objective.article_key = key.to_string();
            }
            if number == 0 {
                objective.icon_texture = child_text(o, "icon");
                // An icon cut from the tasks' icon sheet names its rectangle, and any other is
                // a texture of its own.
                if let Some(icon) = o.child("icon", 0).filter(|_| {
                    objective
                        .icon_texture
                        .eq_ignore_ascii_case("ui\\ui_icons_task")
                }) {
                    objective.icon_rect = [
                        attribute_float(icon, "x"),
                        attribute_float(icon, "y"),
                        attribute_float(icon, "width"),
                        attribute_float(icon, "height"),
                    ];
                }
            }
            objective.map_location = child_text(o, "map_location_type");
            let story_name = child_text(o, "object_story_id");
            objective.def_location_enabled = strtol(&child_text(o, "map_location_hidden")).0 == 0;
            objective.map_object_id = NO_TASK_OBJECT;
            if let Some(hint) = o
                .child("map_location_type", 0)
                .and_then(|location| location.attribute("hint"))
            {
                objective.map_hint = hint.to_string();
            }
            if !story_name.is_empty() {
                objective.map_object_id = host.story_object(&story_name);
            }
            objective.complete_infos = sequence(o, "infoportion_complete");
            objective.fail_infos = sequence(o, "infoportion_fail");
            objective.infos_on_complete = sequence(o, "infoportion_set_complete");
            objective.infos_on_fail = sequence(o, "infoportion_set_fail");
            objective.complete_functions = sequence(o, "function_complete");
            objective.fail_functions = sequence(o, "function_fail");
            objective.functions_on_complete = sequence(o, "function_call_complete");
            objective.functions_on_fail = sequence(o, "function_call_fail");
            if number != 0 {
                task.add_objective(&made);
            }
        }
        true
    }

    /// The PDA shows a second, additional task beside the storyline one (its layout
    /// decides).
    pub fn allow_multiple_tasks(&self, allow: bool) {
        self.multiple_tasks.set(allow);
    }

    fn sort(&self) {
        self.tasks
            .borrow_mut()
            .sort_by_key(|task| std::cmp::Reverse(task.borrow().priority));
    }

    /// Returns the first task with the id, or with `only_in_progress`, one still in
    /// progress.
    pub fn has(&self, id: &str, only_in_progress: bool) -> Option<TaskRef> {
        self.tasks
            .borrow()
            .iter()
            .find(|task| {
                let t = task.borrow();
                t.id == id && (!only_in_progress || t.root.state == TaskState::IN_PROGRESS)
            })
            .cloned()
    }

    /// `GiveGameTaskToActor` by id (from the definitions). Returns `None` if the
    /// actor has had it already (`check_existing`).
    pub fn give_by_id(
        &self,
        host: &mut dyn TaskHost,
        id: &str,
        time_to_complete_seconds: u32,
        check_existing: bool,
        timer_seconds: u32,
    ) -> Option<TaskRef> {
        if check_existing && self.has(id, false).is_some() {
            return None;
        }
        let mut task = GameTask::new();
        if !self.load_task(host, &mut task, id) {
            return None;
        }
        self.give(
            host,
            Rc::new(RefCell::new(task)),
            time_to_complete_seconds,
            timer_seconds,
        )
    }

    /// `GiveGameTaskToActor`: the manager keeps the task. Returns `None` if one
    /// with its id is in progress.
    pub fn give(
        &self,
        host: &mut dyn TaskHost,
        task: TaskRef,
        time_to_complete_seconds: u32,
        timer_seconds: u32,
    ) -> Option<TaskRef> {
        let id = task.borrow().id.clone();
        if self.has(&id, true).is_some() {
            host.error(&format!("task [{id}] already inprocess"));
            return None;
        }
        self.changed.set(true);
        self.tasks.borrow_mut().push(task.clone());
        let time = host.game_time();
        {
            let mut t = task.borrow_mut();
            t.root.receive_time = time;
            t.root.time_to_complete = time.wrapping_add(u64::from(time_to_complete_seconds) * 1000);
            t.root.timer_finish = time.wrapping_add(u64::from(timer_seconds) * 1000);
        }
        self.sort();
        GameTask::on_arrived(&task, host);

        let (kind, priority) = {
            let t = task.borrow();
            (t.root.kind, t.priority)
        };
        if !self.multiple_tasks.get() {
            self.set_active_task(&task);
        } else if kind == TaskType::STORYLINE || kind == TaskType::ADDITIONAL {
            let active = self.active_task(kind);
            if active.is_none_or(|active| active.borrow().priority > priority) {
                self.set_active_task(&task);
            }
        }
        self.pda_changed.set(true);
        GameTask::change_task_state_callback(&task, host);
        Some(task)
    }

    pub fn set_state(
        &self,
        host: &mut dyn TaskHost,
        task: &TaskRef,
        state: TaskState,
        objective_idx: u16,
    ) {
        self.changed.set(true);
        let kind = if self.multiple_tasks.get() {
            task.borrow().root.kind
        } else {
            TaskType::STORYLINE
        };
        GameTask::set_objective_state(task, host, state, objective_idx);

        let is_root = objective_idx == ROOT_OBJECTIVE;
        let (is_active_objective, in_progress, last) = {
            let t = task.borrow();
            (
                t.active_objective() == objective_idx,
                t.has_objective_in_progress(),
                t.objective_count(true),
            )
        };
        if (is_root || !in_progress) && same_task(&self.active_task(TaskType::STORYLINE), task) {
            self.active_task_id.borrow_mut()[type_index(kind)].clear();
        } else if !is_root && is_active_objective && objective_idx != last {
            // On to the next objective.
            task.borrow_mut()
                .set_active_objective(objective_idx.wrapping_add(1));
        }
        self.pda_changed.set(true);
    }

    pub fn set_state_by_id(
        &self,
        host: &mut dyn TaskHost,
        id: &str,
        state: TaskState,
        objective_idx: u16,
    ) {
        let objective_specified = objective_idx != ROOT_OBJECTIVE;
        let Some(task) = self.has(id, objective_specified) else {
            host.error(&format!(
                "actor does not has task [{id}]{}",
                if objective_specified {
                    ""
                } else {
                    " or it is completed"
                }
            ));
            return;
        };
        if objective_idx >= task.borrow().objective_count(false) {
            host.error(&format!("task [{id}] has no objective {objective_idx}"));
            return;
        }
        self.set_state(host, &task, state, objective_idx);
    }

    /// `UpdateTasks`: every task and objective in progress is checked, and the
    /// active tasks are chosen again if need be.
    pub fn update(&self, host: &mut dyn TaskHost) {
        if self.tasks.borrow().is_empty() {
            return;
        }
        // A copy, as what a task's completion does may give or sort tasks.
        let current = self.tasks.borrow().clone();
        for task in &current {
            if task.borrow().root.state != TaskState::IN_PROGRESS {
                continue;
            }
            let mut i = 0u16;
            while i < task.borrow().objective_count(false) {
                let (objective, task_id) = {
                    let t = task.borrow();
                    (t.objective(i).clone(), t.id.clone())
                };
                if objective.state == TaskState::IN_PROGRESS {
                    let now = objective.update_state(host, &task_id);
                    if now == TaskState::FAIL || now == TaskState::COMPLETED {
                        self.set_state(host, task, now, i);
                    }
                }
                i += 1;
            }
        }
        if self.changed.get() {
            self.update_active_task();
        }
    }

    fn update_active_task(&self) {
        self.sort();
        for i in 0..TaskType::COUNT {
            let kind = TaskType(i);
            if self.active_task(kind).is_some()
                || (kind != TaskType::STORYLINE && !self.multiple_tasks.get())
            {
                continue;
            }
            let found = self
                .tasks
                .borrow()
                .iter()
                .find(|task| {
                    let t = task.borrow();
                    t.root.state == TaskState::IN_PROGRESS && t.root.kind == kind
                })
                .cloned();
            if let Some(task) = found {
                self.set_active_task(&task);
            }
        }
        self.changed.set(false);
    }

    pub fn active_task(&self, kind: TaskType) -> Option<TaskRef> {
        if kind != TaskType::STORYLINE && !self.multiple_tasks.get() {
            return None;
        }
        let id = self.active_task_id.borrow()[type_index(kind)].clone();
        if id.is_empty() {
            None
        } else {
            self.has(&id, true)
        }
    }

    pub fn set_active_task_objective(&self, task: &TaskRef, objective_idx: u16) {
        let mut t = task.borrow_mut();
        let kind = if self.multiple_tasks.get() {
            t.root.kind
        } else {
            TaskType::STORYLINE
        };
        self.active_task_id.borrow_mut()[type_index(kind)] = t.id.clone();
        t.set_active_objective(objective_idx);
        self.changed.set(true);
        t.read = true;
    }

    pub fn set_active_task(&self, task: &TaskRef) {
        let objective_idx = task.borrow().active_objective();
        self.set_active_task_objective(task, objective_idx);
    }

    /// Returns the tasks, the highest priority value first.
    pub fn tasks(&self) -> Vec<TaskRef> {
        self.tasks.borrow().clone()
    }

    /// Returns true once after anything the PDA shows changed.
    pub fn take_pda_changed(&self) -> bool {
        self.pda_changed.replace(false)
    }

    pub fn to_json(&self) -> String {
        let write_strs = |out: &mut String, list: &[String]| {
            *out += "[";
            for (i, s) in list.iter().enumerate() {
                if i != 0 {
                    *out += ", ";
                }
                *out += &format!("\"{}\"", json_escape(s));
            }
            *out += "]";
        };
        let write_obj = |out: &mut String, obj: &TaskObjective| {
            *out += &format!(
                "{{\"idx\": {}, \"state\": {}, \"kind\": {}, \"title\": \"{}\", \"desc\": \"{}\", \"articleId\": \"{}\", \"articleKey\": \"{}\", \"icon\": \"{}\", \"rect\": [{}, {}, {}, {}], \"mapHint\": \"{}\", \"mapLoc\": \"{}\", \"mapObj\": {}, \"defLoc\": {}, \"onMap\": {}, \"recv\": {}, \"fin\": {}, \"ttc\": {}, \"timer\": {}, \"ci\": ",
                obj.idx,
                obj.state.0,
                obj.kind.0,
                json_escape(&obj.title),
                json_escape(&obj.description),
                json_escape(&obj.article_id),
                json_escape(&obj.article_key),
                json_escape(&obj.icon_texture),
                format_g(f64::from(obj.icon_rect[0]), 9),
                format_g(f64::from(obj.icon_rect[1]), 9),
                format_g(f64::from(obj.icon_rect[2]), 9),
                format_g(f64::from(obj.icon_rect[3]), 9),
                json_escape(&obj.map_hint),
                json_escape(&obj.map_location),
                obj.map_object_id,
                obj.def_location_enabled,
                obj.on_map,
                obj.receive_time,
                obj.finish_time,
                obj.time_to_complete,
                obj.timer_finish
            );
            write_strs(out, &obj.complete_infos);
            *out += ", \"fi\": ";
            write_strs(out, &obj.fail_infos);
            *out += ", \"ioc\": ";
            write_strs(out, &obj.infos_on_complete);
            *out += ", \"iof\": ";
            write_strs(out, &obj.infos_on_fail);
            *out += ", \"cf\": ";
            write_strs(out, &obj.complete_functions);
            *out += ", \"ff\": ";
            write_strs(out, &obj.fail_functions);
            *out += ", \"foc\": ";
            write_strs(out, &obj.functions_on_complete);
            *out += ", \"fof\": ";
            write_strs(out, &obj.functions_on_fail);
            *out += "}";
        };
        let active = self.active_task_id.borrow().clone();
        let mut o = format!(
            "{{\"multiple\": {}, \"active\": [\"{}\", \"{}\", \"{}\"], \"tasks\": [",
            self.multiple_tasks.get(),
            json_escape(&active[0]),
            json_escape(&active[1]),
            json_escape(&active[2]),
        );
        for (ti, task) in self.tasks.borrow().iter().enumerate() {
            if ti != 0 {
                o += ", ";
            }
            let t = task.borrow();
            o += &format!(
                "{{\"id\": \"{}\", \"prio\": {}, \"read\": {}, \"fromXml\": {}, \"activeObj\": {}, \"root\": ",
                json_escape(&t.id),
                t.priority,
                t.read,
                t.from_xml,
                t.active_objective
            );
            write_obj(&mut o, &t.root);
            o += ", \"objs\": [";
            for (oi, sub) in t.objectives.iter().enumerate() {
                if oi != 0 {
                    o += ", ";
                }
                write_obj(&mut o, sub);
            }
            o += "]}";
        }
        o += "]}";
        o
    }

    pub fn from_json(&self, json: &str) -> bool {
        let Some(root) = parse_json(json).filter(|v| v.is_object()) else {
            return false;
        };
        let read_strs = |node: &crate::json::JsonValue, key: &str| -> Vec<String> {
            match node.find(key).map(|v| &v.value) {
                Some(Json::Array(arr)) => arr.iter().map(|v| v.text().to_string()).collect(),
                _ => Vec::new(),
            }
        };
        let read_obj = |node: &crate::json::JsonValue| -> TaskObjective {
            let mut rect = [0.0f32; 4];
            if let Some(Json::Array(vals)) = node.find("rect").map(|v| &v.value) {
                for (i, val) in vals.iter().take(4).enumerate() {
                    if let Json::Number(n) = val.value {
                        rect[i] = n as f32;
                    }
                }
            }
            TaskObjective {
                idx: f64_to_i32(node.number_or("idx", 0.0)) as u16,
                state: TaskState(f64_to_u32(node.number_or("state", 1.0))),
                kind: TaskType(f64_to_u32(node.number_or("kind", 0.0))),
                title: node.string_or("title", ""),
                description: node.string_or("desc", ""),
                article_id: node.string_or("articleId", ""),
                article_key: node.string_or("articleKey", ""),
                icon_texture: node.string_or("icon", ""),
                icon_rect: rect,
                map_hint: node.string_or("mapHint", ""),
                map_location: node.string_or("mapLoc", ""),
                map_object_id: f64_to_i32(node.number_or("mapObj", f64::from(NO_TASK_OBJECT)))
                    as u16,
                def_location_enabled: node.bool_or("defLoc", true),
                on_map: node.bool_or("onMap", false),
                receive_time: node.number_or("recv", 0.0) as u64,
                finish_time: node.number_or("fin", 0.0) as u64,
                time_to_complete: node.number_or("ttc", 0.0) as u64,
                timer_finish: node.number_or("timer", 0.0) as u64,
                complete_infos: read_strs(node, "ci"),
                fail_infos: read_strs(node, "fi"),
                infos_on_complete: read_strs(node, "ioc"),
                infos_on_fail: read_strs(node, "iof"),
                complete_functions: read_strs(node, "cf"),
                fail_functions: read_strs(node, "ff"),
                functions_on_complete: read_strs(node, "foc"),
                functions_on_fail: read_strs(node, "fof"),
            }
        };
        self.multiple_tasks
            .set(root.bool_or("multiple", self.multiple_tasks.get()));
        let mut active = [String::new(), String::new(), String::new()];
        if let Some(Json::Array(arr)) = root.find("active").map(|v| &v.value) {
            for (i, item) in arr.iter().take(3).enumerate() {
                active[i] = item.text().to_string();
            }
        }
        *self.active_task_id.borrow_mut() = active;
        let mut loaded = Vec::new();
        if let Some(Json::Array(arr)) = root.find("tasks").map(|v| &v.value) {
            for item in arr {
                let root_obj = item
                    .find("root")
                    .map_or_else(TaskObjective::default, read_obj);
                let mut objs = Vec::new();
                if let Some(Json::Array(sub_arr)) = item.find("objs").map(|v| &v.value) {
                    for sub in sub_arr {
                        objs.push(read_obj(sub));
                    }
                }
                loaded.push(Rc::new(RefCell::new(GameTask {
                    root: root_obj,
                    id: item.string_or("id", ""),
                    priority: f64_to_u32(item.number_or("prio", 0.0)),
                    read: item.bool_or("read", false),
                    from_xml: item.bool_or("fromXml", false),
                    objectives: objs,
                    active_objective: f64_to_i32(item.number_or("activeObj", 0.0)) as u16,
                })));
            }
        }
        *self.tasks.borrow_mut() = loaded;
        self.sort();
        self.changed.set(false);
        self.pda_changed.set(true);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[derive(Default)]
    struct Host {
        time: u64,
        known: BTreeSet<String>,
        holding: BTreeSet<String>,
        log: Vec<String>,
        locations: Vec<String>,
    }

    impl TaskHost for Host {
        fn game_time(&mut self) -> u64 {
            self.time
        }
        fn has_info(&mut self, info: &str) -> bool {
            self.known.contains(info)
        }
        fn give_info(&mut self, info: &str) {
            self.known.insert(info.to_string());
        }
        fn check(&mut self, function: &str, _task_id: &str, _objective_idx: u16) -> bool {
            self.holding.contains(function)
        }
        fn call(&mut self, function: &str, task_id: &str, _objective_idx: u16) {
            self.log.push(format!("call {function} {task_id}"));
        }
        fn add_map_location(&mut self, kind: &str, object_id: u16, hint: &str, task_id: &str) {
            self.locations.push(format!("{kind} {object_id}"));
            self.log
                .push(format!("location {kind} {object_id} {hint} {task_id}"));
        }
        fn remove_map_location(&mut self, kind: &str, object_id: u16) {
            let name = format!("{kind} {object_id}");
            if let Some(at) = self.locations.iter().position(|l| *l == name) {
                self.locations.remove(at);
            }
        }
        fn state_changed(&mut self, task: &TaskRef, objective: Option<u16>, state: TaskState) {
            let t = task.borrow();
            let objective =
                objective.map_or_else(|| "-".to_string(), |o| t.objective(o).idx.to_string());
            self.log
                .push(format!("state {} {} {}", t.id, objective, state.0));
        }
        fn story_object(&mut self, story_name: &str) -> u16 {
            if story_name == "the_place" {
                42
            } else {
                NO_TASK_OBJECT
            }
        }
        fn error(&mut self, message: &str) {
            self.log.push(format!("error {message}"));
        }
    }

    impl Host {
        fn located(&self, name: &str) -> usize {
            self.locations.iter().filter(|l| *l == name).count()
        }
    }

    #[test]
    fn tasks() {
        let xml = "<xml><game_task id=\"find_thing\" prio=\"2\"><title>find_title</title>\
            <objective><text>find_text</text><icon x=\"50\" y=\"100\" width=\"50\" height=\"60\">ui\\ui_icons_task</icon>\
            <infoportion_complete>thing_done</infoportion_complete><infoportion_set_complete>thing_reported</infoportion_set_complete>\
            <function_call_complete>scripts.reward</function_call_complete></objective>\
            <objective><text>go_there</text><map_location_type hint=\"there_hint\">blue_location</map_location_type>\
            <object_story_id>the_place</object_story_id><infoportion_complete>been_there</infoportion_complete></objective>\
            <objective><text>take_it</text><function_complete>scripts.has_it</function_complete></objective>\
            </game_task></xml>";
        let mut host = Host {
            time: 1000,
            ..Host::default()
        };
        let manager = TaskManager::new();
        assert!(
            manager.load_definitions(
                &|path: &str| (path == "gameplay/game_tasks.xml").then(|| xml.to_string())
            ) && manager.has_definition("find_thing")
                && !manager.has_definition("nope"),
            "the task definitions load"
        );

        let task = manager
            .give_by_id(&mut host, "find_thing", 0, true, 0)
            .expect("a task given by its id");
        {
            let t = task.borrow();
            assert!(
                t.root.state == TaskState::IN_PROGRESS
                    && t.root.title == "find_title"
                    && t.root.description == "find_text"
                    && t.priority == 2
                    && t.objective_count(false) == 3
                    && t.root.icon_rect[3] == 60.0,
                "a task given by its id comes from its definition, in progress"
            );
            assert!(
                t.objective(1).map_object_id == 42
                    && t.objective(1).on_map
                    && host.located("blue_location 42") == 1
                    && host.log[0] == "location blue_location 42 there_hint find_thing",
                "an objective's map location is put on the map, on the object its story id names"
            );
            assert!(
                same_task(&manager.active_task(TaskType::STORYLINE), &task)
                    && t.active_objective() == 1
                    && host.log.last().unwrap() == "state find_thing 0 1",
                "the new task is the active one, on its first objective, and the actor's task callback hears of it"
            );
        }
        assert!(
            manager
                .give_by_id(&mut host, "find_thing", 0, true, 0)
                .is_none(),
            "a task the actor has had isn't given again"
        );

        host.known.insert("been_there".to_string());
        manager.update(&mut host);
        {
            let t = task.borrow();
            assert!(
                t.objective(1).state == TaskState::COMPLETED
                    && host.locations.is_empty()
                    && t.active_objective() == 2
                    && host.log.last().unwrap() == "state find_thing 1 2",
                "an objective completes by its info portion, leaves the map, and the next becomes the active one"
            );
        }
        host.holding.insert("scripts.has_it".to_string());
        manager.update(&mut host);
        assert!(
            task.borrow().objective(2).state == TaskState::COMPLETED
                && task.borrow().root.state == TaskState::IN_PROGRESS
                && same_task(&manager.active_task(TaskType::STORYLINE), &task),
            "an objective completes by its function; the task goes on until its own condition holds"
        );
        host.known.insert("thing_done".to_string());
        manager.update(&mut host);
        assert!(
            task.borrow().root.state == TaskState::COMPLETED
                && host.known.contains("thing_reported")
                && host
                    .log
                    .iter()
                    .any(|l| l == "call scripts.reward find_thing")
                && manager.active_task(TaskType::STORYLINE).is_none()
                && task.borrow().root.finish_time == 1000,
            "completing a task gives its info portions and calls its functions"
        );

        let timed = GameTask::new_ref();
        {
            let mut t = timed.borrow_mut();
            t.id = "timed".to_string();
            t.root.kind = TaskType::ADDITIONAL;
            t.root.title = "timed_title".to_string();
            t.root.fail_infos.push("too_late".to_string());
            t.root.map_location = "green_location".to_string();
            t.root.map_object_id = 7;
        }
        let given = manager.give(&mut host, timed.clone(), 10, 0);
        assert!(
            same_task(&given, &timed)
                && host.located("green_location 7") == 1
                && host.log.last().unwrap() == "state timed - 1"
                && same_task(&manager.active_task(TaskType::STORYLINE), &timed),
            "a task the scripts built is given as it is, and one without objectives reports itself alone"
        );
        let twin = GameTask::new_ref();
        twin.borrow_mut().id = "timed".to_string();
        assert!(
            manager.give(&mut host, twin, 0, 0).is_none()
                && host
                    .log
                    .last()
                    .unwrap()
                    .starts_with("error task [timed] already inprocess"),
            "a task whose id is in progress is refused"
        );
        GameTask::change_map_location(&timed, ROOT_OBJECTIVE, &mut host, "red_location", 9);
        assert!(
            host.located("green_location 7") == 0 && host.located("red_location 9") == 1,
            "a task's map location can be moved"
        );
        host.time += 10001;
        manager.update(&mut host);
        assert!(
            timed.borrow().root.state == TaskState::FAIL && host.locations.is_empty(),
            "a task with a time limit fails when it runs out"
        );

        manager.allow_multiple_tasks(true);
        let story = GameTask::new_ref();
        story.borrow_mut().id = "story".to_string();
        story.borrow_mut().priority = 5;
        let side = GameTask::new_ref();
        side.borrow_mut().id = "side".to_string();
        side.borrow_mut().root.kind = TaskType::ADDITIONAL;
        manager.give(&mut host, story.clone(), 0, 0);
        manager.give(&mut host, side.clone(), 0, 0);
        assert!(
            same_task(&manager.active_task(TaskType::STORYLINE), &story)
                && same_task(&manager.active_task(TaskType::ADDITIONAL), &side),
            "with two task slots, a storyline and an additional task are active side by side"
        );
        manager.set_state_by_id(&mut host, "side", TaskState::COMPLETED, ROOT_OBJECTIVE);
        manager.set_state_by_id(&mut host, "nope", TaskState::COMPLETED, ROOT_OBJECTIVE);
        assert!(
            side.borrow().root.state == TaskState::COMPLETED
                && manager.active_task(TaskType::ADDITIONAL).is_none()
                && host
                    .log
                    .last()
                    .unwrap()
                    .starts_with("error actor does not has task [nope]"),
            "the scripts set a task's state by its id"
        );
    }
}
